//! pptStar : agent qui pilote PowerPoint en OSC et envoie l'image du diaporama en NDI.
//!
//! ```text
//! pptstar [--port 9100] [--name pptStar] [--monitor N] [--fps 30] [--local] [--no-ndi] [--list-monitors]
//! ```
//! `--monitor N` : écran où PowerPoint place le diaporama, et que pptStar envoie en NDI
//! (0 : écran principal ; `--list-monitors` les numérote). Un écran virtuel (pilote d'affichage
//! virtuel) permet de ne mobiliser aucun écran physique.

pub mod capture;
pub mod osc;
pub mod ppt;
mod ui;
#[cfg(target_os = "macos")]
mod audio;
#[cfg(windows)]
#[path = "audio_win.rs"]
mod audio;
#[cfg(windows)]
pub mod idd_win;
#[cfg(target_os = "macos")]
mod sck;
#[cfg(target_os = "macos")]
mod virtual_display;

use crossbeam_channel::unbounded;
use star_remote::osc::{OscServer as Server, ServerConfig};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Args {
    port: u16,
    name: String,
    monitor: usize,
    fps: u32,
    local: bool,
    ndi: bool,
    list: bool,
    check: bool,
    /// Sans fenêtre : l'agent tourne dans le terminal.
    headless: bool,
    /// Chronomètre la capture de l'écran choisi, puis quitte.
    bench: bool,
    /// Écran virtuel à créer (largeur, hauteur), macOS seulement.
    virtual_size: Option<(u32, u32)>,
}

fn parse_args(a: &[String]) -> Result<Args, String> {
    let mut r = Args { port: 9100, name: "pptStar".into(), monitor: 0, fps: 30, local: false, ndi: true, list: false, check: false, headless: false, bench: false, virtual_size: None };
    let mut it = a.iter().skip(1);
    while let Some(k) = it.next() {
        let mut val = |what: &str| it.next().cloned().ok_or(format!("{k} : {what} attendu"));
        match k.as_str() {
            "--port" => r.port = val("port")?.parse().map_err(|_| "--port : nombre attendu")?,
            "--name" => r.name = val("nom")?,
            "--monitor" => r.monitor = val("numéro")?.parse().map_err(|_| "--monitor : nombre attendu")?,
            "--fps" => r.fps = val("images par seconde")?.parse::<u32>().map_err(|_| "--fps : nombre attendu")?.clamp(1, 60),
            "--local" => r.local = true,
            "--no-ndi" => r.ndi = false,
            "--list-monitors" => r.list = true,
            "--check" => r.check = true,
            "--sans-fenetre" | "--headless" => r.headless = true,
            "--bench" => r.bench = true,
            "--virtuel" | "--virtual" => {
                // Taille facultative : « 1920x1080 » (par défaut).
                let size = it.clone().next().and_then(|v| {
                    let (w, h) = v.split_once('x')?;
                    Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
                });
                if size.is_some() {
                    it.next();
                }
                // Sans taille : HD 1920x1080 (0x0 : la taille de l'écran principal).
                r.virtual_size = Some(size.unwrap_or((1920, 1080)));
            }
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("option inconnue : {other}")),
        }
    }
    Ok(r)
}

const USAGE: &str = "pptstar [--port 9100] [--name pptStar] [--monitor N] [--fps 30] [--local] [--no-ndi] [--list-monitors] [--check] [--sans-fenetre] [--virtuel [LxH]]";

pub fn run(argv: &[String]) {
    // Installation / retrait du pilote d'écran virtuel (lancé par l'installeur, en administrateur).
    #[cfg(windows)]
    if argv.get(1).map(String::as_str) == Some("--idd") {
        std::process::exit(idd_win::cli(&argv[2..]));
    }
    let args = match parse_args(argv) {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{e}");
            }
            eprintln!("{USAGE}");
            std::process::exit(if e.is_empty() { 0 } else { 2 });
        }
    };
    capture::dpi_aware();
    let monitors = capture::monitors();
    if args.list {
        for (i, m) in monitors.iter().enumerate() {
            println!("{i} : {}x{} en ({}, {}){} {} [{}]{}", m.w, m.h, m.x, m.y, if m.primary { " principal" } else { "" }, m.name, m.desc, if m.looks_virtual() { " (virtuel)" } else { "" });
        }
        return;
    }
    if args.check {
        check(&monitors, args.monitor);
        return;
    }
    let core = Arc::new(Core::new(&args, monitors));
    core.say(format!("pptStar {VERSION}"));
    match core.current_monitor() {
        Some(m) => core.say(format!("Écran {} : {}x{} en ({}, {})", args.monitor, m.w, m.h, m.x, m.y)),
        None => core.say(format!("Écran {} introuvable : pas de placement ni de NDI", args.monitor)),
    }
    if let Some((w, h)) = args.virtual_size {
        if let Err(e) = core.open_virtual(w, h) {
            core.warn(e);
        }
    }
    if args.bench {
        bench(&core);
        return;
    }
    core.place_on_current();
    ppt::spawn(core.rx.clone(), core.state.clone(), core.place.clone());
    if args.ndi {
        let c = core.clone();
        std::thread::Builder::new().name("ndi".into()).spawn(move || ndi_loop(&c)).expect("fil NDI");
    }
    {
        let c = core.clone();
        std::thread::Builder::new().name("apercu".into()).spawn(move || preview_loop(&c)).expect("fil aperçu");
    }
    if args.headless {
        pump(&core);
    } else {
        let c = core.clone();
        std::thread::Builder::new().name("osc".into()).spawn(move || pump(&c)).expect("fil OSC");
        ui::run(core);
    }
}

#[cfg(target_os = "macos")]
fn make_virtual(w: u32, h: u32) -> Result<u32, String> {
    let id = virtual_display::create(w, h)?;
    // L'écran met un instant à apparaître dans la liste des écrans.
    for _ in 0..30 {
        if capture::monitors().iter().any(|m| m.id == id) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(id)
}

#[cfg(target_os = "macos")]
fn close_virtual_display() {
    virtual_display::destroy();
}

#[cfg(not(target_os = "macos"))]
fn close_virtual_display() {}

#[cfg(not(any(target_os = "macos", windows)))]
fn make_virtual(_: u32, _: u32) -> Result<u32, String> {
    Err("--virtuel : écran virtuel seulement sur macOS (sous Windows, installer un pilote d'affichage virtuel)".into())
}

/// `--bench` : cadence de la capture de l'écran choisi (le diaporama doit tourner pour que
/// l'essai soit représentatif).
fn bench(core: &Core) {
    let Some(m) = core.current_monitor() else {
        eprintln!("écran introuvable");
        return;
    };
    let mut g = match capture::Grabber::new(&m) {
        Ok(g) => g,
        Err(e) => return eprintln!("{e}"),
    };
    // Première capture : démarrage de ScreenCaptureKit éventuel, non comptée.
    if let Err(e) = g.grab() {
        return eprintln!("{e}");
    }
    let n = 60;
    let t = Instant::now();
    let mut worst = Duration::ZERO;
    for _ in 0..n {
        let t1 = Instant::now();
        if let Err(e) = g.grab() {
            return eprintln!("{e}");
        }
        worst = worst.max(t1.elapsed());
    }
    let avg = t.elapsed().as_secs_f64() / n as f64;
    let (w, h) = g.size();
    println!("Capture {w}x{h} : {:.1} ms par image en moyenne, pire {:.0} ms, soit {:.1} images/s", avg * 1000.0, worst.as_secs_f64() * 1000.0, 1.0 / avg);
}

/// Image réduite de l'écran, pour l'aperçu de la fenêtre.
pub(crate) struct Frame {
    pub w: usize,
    pub h: usize,
    /// Taille réelle de l'écran capturé.
    pub full: (usize, usize),
    pub rgba: Vec<u8>,
    pub seq: u64,
}

/// Ce que partagent l'agent (OSC, PowerPoint, NDI) et la fenêtre.
pub(crate) struct Core {
    pub state: ppt::Shared,
    pub tx: crossbeam_channel::Sender<ppt::Cmd>,
    rx: crossbeam_channel::Receiver<ppt::Cmd>,
    pub place: ppt::Place,
    monitors: Mutex<Vec<capture::Monitor>>,
    /// Identifiant de l'écran virtuel ouvert par pptStar.
    pub virtual_id: Mutex<Option<u32>>,
    /// Écran choisi (NDI, aperçu, placement du diaporama).
    pub monitor: AtomicUsize,
    pub preview_on: AtomicBool,
    pub preview: Mutex<Option<Frame>>,
    /// Récepteurs NDI connectés.
    pub viewers: AtomicI32,
    /// Le son de PowerPoint part en NDI.
    pub audio_on: AtomicBool,
    pub log: Mutex<Vec<String>>,
    pub name: Mutex<String>,
    pub port: u16,
    pub local: bool,
    pub fps: u32,
    pub ndi: bool,
    pub stop: AtomicBool,
}

impl Core {
    fn new(a: &Args, monitors: Vec<capture::Monitor>) -> Self {
        let (tx, rx) = unbounded();
        Self {
            state: Arc::new(Mutex::new(ppt::State::default())),
            tx,
            rx,
            place: Arc::new(Mutex::new(None)),
            monitors: Mutex::new(monitors),
            virtual_id: Mutex::new(None),
            monitor: AtomicUsize::new(a.monitor),
            preview_on: AtomicBool::new(true),
            preview: Mutex::new(None),
            viewers: AtomicI32::new(0),
            audio_on: AtomicBool::new(false),
            log: Mutex::new(Vec::new()),
            name: Mutex::new(a.name.clone()),
            port: a.port,
            local: a.local,
            fps: a.fps,
            ndi: a.ndi,
            stop: AtomicBool::new(false),
        }
    }

    /// Trace dans le terminal et dans le journal de la fenêtre.
    pub fn say(&self, line: String) {
        println!("{line}");
        self.keep(line);
    }

    pub fn warn(&self, line: String) {
        eprintln!("{line}");
        self.keep(line);
    }

    fn keep(&self, line: String) {
        if let Ok(mut l) = self.log.lock() {
            l.push(line);
            let n = l.len();
            if n > 200 {
                l.drain(..n - 200);
            }
        }
    }

    pub fn monitors(&self) -> Vec<capture::Monitor> {
        self.monitors.lock().map(|m| m.clone()).unwrap_or_default()
    }

    /// Taille de l'écran principal, en points.
    #[cfg(not(windows))]
    pub fn primary_size(&self) -> (u32, u32) {
        self.monitors()
            .iter()
            .find(|m| m.primary)
            .map(|m| (m.w.max(640) as u32, m.h.max(360) as u32))
            .unwrap_or((1920, 1080))
    }

    pub fn monitor_at(&self, i: usize) -> Option<capture::Monitor> {
        self.monitors.lock().ok().and_then(|m| m.get(i).cloned())
    }

    pub fn current_monitor(&self) -> Option<capture::Monitor> {
        self.monitor_at(self.monitor.load(Ordering::Relaxed))
    }

    fn refresh_monitors(&self) {
        if let Ok(mut m) = self.monitors.lock() {
            *m = capture::monitors();
        }
    }

    /// Windows : choisit l'écran du pilote d'affichage virtuel (installé avec pptStar) et y place
    /// le diaporama.
    #[cfg(windows)]
    pub fn open_virtual(&self, _w: u32, _h: u32) -> Result<(), String> {
        self.refresh_monitors();
        let monitors = self.monitors();
        let Some(i) = monitors.iter().position(|m| m.looks_virtual()) else {
            let list: Vec<String> = monitors.iter().map(|m| m.desc.clone()).collect();
            return Err(if idd_win::installed() {
                format!("pilote installé mais écran virtuel introuvable (écrans vus : {})", list.join(" | "))
            } else {
                "pilote d'écran virtuel pas installé (bouton « Installer le pilote »)".into()
            });
        };
        let snap = ppt::snapshot_windows();
        self.set_monitor(i);
        std::thread::sleep(Duration::from_millis(300));
        ppt::restore_windows(&snap);
        self.say(format!("Écran virtuel {}x{} choisi (écran {i})", monitors[i].w, monitors[i].h));
        Ok(())
    }

    /// Ouvre l'écran virtuel (macOS), le choisit, et y place le diaporama.
    #[cfg(not(windows))]
    pub fn open_virtual(&self, w: u32, h: u32) -> Result<(), String> {
        // 0 : même taille que l'écran principal, pour que le diaporama (qui garde la taille
        // de l'écran où il est lancé) remplisse exactement l'écran virtuel.
        let (w, h) = if w == 0 || h == 0 { self.primary_size() } else { (w, h) };
        if self.virtual_id.lock().map(|v| v.is_some()).unwrap_or(false) {
            return Ok(());
        }
        // Ouvrir un écran fait parfois bouger les fenêtres : celles de PowerPoint reviennent
        // à leur place.
        let snap = ppt::snapshot_windows();
        let id = make_virtual(w, h)?;
        self.refresh_monitors();
        if let Ok(mut v) = self.virtual_id.lock() {
            *v = Some(id);
        }
        match self.monitors().iter().position(|m| m.id == id) {
            Some(i) => self.set_monitor(i),
            None => return Err("écran virtuel créé mais introuvable dans la liste des écrans".into()),
        }
        std::thread::sleep(Duration::from_millis(500));
        ppt::restore_windows(&snap);
        #[cfg(target_os = "macos")]
        self.say(capture::diag(id));
        self.say(format!("Écran virtuel {w}x{h} lancé"));
        Ok(())
    }

    /// Ferme l'écran virtuel : le diaporama est arrêté, on revient à l'écran principal.
    pub fn close_virtual(&self) {
        let was = self.virtual_id.lock().ok().and_then(|mut v| v.take());
        if was.is_none() {
            return;
        }
        let _ = self.tx.send(ppt::Cmd::Stop);
        std::thread::sleep(Duration::from_millis(600));
        close_virtual_display();
        std::thread::sleep(Duration::from_millis(300));
        self.refresh_monitors();
        self.set_monitor(0);
        self.say("Écran virtuel arrêté".into());
    }

    /// Le diaporama se lancera sur l'écran choisi.
    pub fn place_on_current(&self) {
        let r = self.current_monitor().map(|m| (m.x, m.y, m.w, m.h));
        if let Ok(mut p) = self.place.lock() {
            *p = r;
        }
    }

    pub fn set_monitor(&self, i: usize) {
        if i < self.monitors().len() {
            self.monitor.store(i, Ordering::Relaxed);
            self.place_on_current();
            self.say(format!("Écran {i} choisi"));
        }
    }
}

/// OSC en entrée, état publié : tourne jusqu'à l'arrêt (sur le fil principal sans fenêtre).
fn pump(core: &Core) {
    let prefix = "/pptstar".to_string();
    let (p1, p2) = (prefix.clone(), prefix.clone());
    let server: Server<ppt::Cmd, ppt::State> = Server::start(
        ServerConfig {
            name: core.name(),
            port: core.port,
            network: !core.local,
            prefix: prefix.clone(),
            oscquery_port: Some(core.port + 1),
            zeroconf: Some("pptstar.local.".into()),
        },
        Arc::new(move |m| osc::parse(&p1, m)),
        Arc::new(move |s| osc::tree(&p2, s)),
        Arc::new(|| {}),
    );
    for e in &server.startup_errors {
        core.warn(e.to_string());
    }
    core.say(format!("OSC : UDP {} ({}), préfixe {prefix}", core.port, if core.local { "ce PC seulement" } else { "réseau" }));

    let mut last = ppt::State::default();
    let mut last_sent = Instant::now() - Duration::from_secs(10);
    while !core.stop.load(Ordering::Relaxed) {
        if let Some(e) = std::iter::from_fn(|| server.errors.try_recv().ok()).last() {
            core.warn(format!("OSC : {e}"));
        }
        for cmd in server.commands.try_iter() {
            core.say(format!("→ {cmd:?}"));
            let _ = core.tx.send(cmd);
        }
        let now = core.state.lock().map(|s| s.clone()).unwrap_or_default();
        if now != last {
            if now.error != last.error && !now.error.is_empty() {
                core.warn(format!("PowerPoint : {}", now.error));
            }
            server.publish(now.clone());
            last = now.clone();
            last_sent = Instant::now();
            server.send_to_subscribers(osc::feedback(&prefix, &now));
        } else if last_sent.elapsed() > Duration::from_secs(2) && server.has_subscribers() {
            // Rappel régulier : un abonné qui arrive en cours de route reçoit l'état complet.
            server.send_to_subscribers(osc::feedback(&prefix, &now));
            last_sent = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// Capture l'écran choisi et l'envoie en NDI tant que quelqu'un le regarde. L'écran peut changer
/// à chaud.
impl Core {
    pub fn name(&self) -> String {
        self.name.lock().map(|n| n.clone()).unwrap_or_default()
    }

    /// Renomme la source NDI : la boucle NDI la recrée sous le nouveau nom.
    pub fn set_name(&self, n: &str) {
        let n = n.trim();
        if n.is_empty() {
            return;
        }
        if let Ok(mut g) = self.name.lock() {
            *g = n.to_string();
        }
    }
}

fn ndi_loop(core: &Core) {
    while !core.stop.load(Ordering::Relaxed) {
        let name = core.name();
        let sender = match star_ndi::Sender::new(&name) {
            Ok(s) => Arc::new(s),
            Err(e) => {
                core.warn(format!("{e} (installez NDI Tools : {})", star_ndi::NDI_URL));
                return;
            }
        };
        core.say(format!("NDI : source « {name} »"));
        ndi_run(core, &sender, &name);
    }
}

/// Envoie l'écran tant que le nom de la source ne change pas.
fn ndi_run(core: &Core, sender: &Arc<star_ndi::Sender>, name: &str) {
    let period = Duration::from_secs_f64(1.0 / core.fps as f64);
    let mut next = Instant::now();
    let mut grab: Option<(usize, capture::Grabber)> = None;
    let mut audio = AudioLink::default();
    let mut stat = (Instant::now(), 0u32, 0f64, 0f64);
    while !core.stop.load(Ordering::Relaxed) && core.name() == name {
        let n = sender.connections();
        core.viewers.store(n, Ordering::Relaxed);
        audio.update(core, sender, n > 0);
        if n <= 0 {
            // Personne ne regarde : pas de capture, on guette un récepteur.
            std::thread::sleep(Duration::from_millis(200));
            next = Instant::now();
            continue;
        }
        let idx = core.monitor.load(Ordering::Relaxed);
        if grab.as_ref().map(|g| g.0) != Some(idx) {
            grab = None;
            let Some(m) = core.monitor_at(idx) else {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            };
            match capture::Grabber::new(&m) {
                Ok(g) => grab = Some((idx, g)),
                Err(e) => {
                    core.warn(e);
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
            }
        }
        let g = &mut grab.as_mut().expect("capture prête").1;
        let t0 = Instant::now();
        if let Err(e) = g.grab() {
            core.warn(e);
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        let t1 = Instant::now();
        let (w, h) = g.size();
        sender.send_bgra(w, h, w * 4, false, (core.fps as i32, 1), &g.buf);
        let t2 = Instant::now();
        stat.1 += 1;
        stat.2 += (t1 - t0).as_secs_f64() * 1000.0;
        stat.3 += (t2 - t1).as_secs_f64() * 1000.0;
        if stat.0.elapsed() >= Duration::from_secs(5) {
            let k = stat.1 as f64;
            core.say(format!("NDI {w}x{h} : {:.1} img/s, capture {:.0} ms, envoi {:.0} ms", k / stat.0.elapsed().as_secs_f64(), stat.2 / k, stat.3 / k));
            stat = (Instant::now(), 0, 0.0, 0.0);
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}

/// Son de PowerPoint vers NDI : démarre quand quelqu'un regarde et que PowerPoint répond,
/// s'arrête sinon (macOS et Windows ; ailleurs, rien).
#[derive(Default)]
struct AudioLink {
    #[cfg(any(target_os = "macos", windows))]
    capture: Option<audio::AudioCapture>,
    last_try: Option<Instant>,
    said: bool,
    /// Depuis quand PowerPoint ne répond plus (un script raté ne doit pas couper le son).
    gone_since: Option<Instant>,
}

impl AudioLink {
    #[cfg(any(target_os = "macos", windows))]
    fn update(&mut self, core: &Core, sender: &Arc<star_ndi::Sender>, watched: bool) {
        let connected = core.state.lock().map(|s| s.connected).unwrap_or(false);
        if connected {
            self.gone_since = None;
        } else if self.gone_since.is_none() {
            self.gone_since = Some(Instant::now());
        }
        let gone = self.gone_since.map(|t| t.elapsed() > Duration::from_secs(5)).unwrap_or(false);
        if !watched || gone {
            if self.capture.take().is_some() {
                core.say("Son : arrêté".into());
            }
            core.audio_on.store(false, Ordering::Relaxed);
            self.said = false;
            return;
        }
        if self.capture.is_some() || (!connected && std::env::var_os("PPTSTAR_AUDIO_APP").is_none()) || self.last_try.map(|t| t.elapsed() < Duration::from_secs(3)).unwrap_or(false) {
            return;
        }
        self.last_try = Some(Instant::now());
        match audio::AudioCapture::start(sender.clone()) {
            Ok(c) => {
                self.capture = Some(c);
                core.audio_on.store(true, Ordering::Relaxed);
                core.say("Son de PowerPoint envoyé en NDI".into());
            }
            Err(e) => {
                // Une seule fois par série d'essais : on réessaie toutes les 3 secondes.
                if !self.said {
                    core.warn(e);
                    self.said = true;
                }
            }
        }
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    fn update(&mut self, _: &Core, _: &Arc<star_ndi::Sender>, _: bool) {}
}

/// Aperçu de l'écran choisi pour la fenêtre : quelques images par seconde, réduites.
fn preview_loop(core: &Core) {
    const MAX_W: usize = 640;
    let mut grab: Option<(usize, capture::Grabber)> = None;
    let mut seq = 0u64;
    let mut failed = false;
    while !core.stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
        if !core.preview_on.load(Ordering::Relaxed) {
            continue;
        }
        let idx = core.monitor.load(Ordering::Relaxed);
        if grab.as_ref().map(|g| g.0) != Some(idx) {
            grab = core.monitor_at(idx).and_then(|m| capture::Grabber::new(&m).ok()).map(|g| (idx, g));
        }
        let Some((_, g)) = grab.as_mut() else { continue };
        if let Err(e) = g.grab() {
            if !failed {
                core.warn(format!("Aperçu : {e}"));
                failed = true;
            }
            continue;
        }
        failed = false;
        let (w, h) = g.size();
        if w == 0 || h == 0 {
            continue;
        }
        let step = w.div_ceil(MAX_W).max(1);
        let (tw, th) = (w / step, h / step);
        let mut rgba = Vec::with_capacity(tw * th * 4);
        for y in 0..th {
            let row = &g.buf[y * step * w * 4..];
            for x in 0..tw {
                let p = &row[x * step * 4..x * step * 4 + 4];
                rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        seq += 1;
        if let Ok(mut f) = core.preview.lock() {
            *f = Some(Frame { w: tw, h: th, full: (w, h), rgba, seq });
        }
    }
}

/// Autodiagnostic (`--check`) : ce qui marche et ce qui manque sur cette machine, sans rien lancer.
fn check(monitors: &[capture::Monitor], index: usize) {
    println!("pptStar {VERSION}");
    println!("1. NDI : {}", match star_ndi::version() {
        Ok(v) => format!("OK ({v})"),
        Err(e) => format!("MANQUE : {e}"),
    });
    match monitors.get(index) {
        None => println!("2. Écran {index} : introuvable ({} écran(s))", monitors.len()),
        Some(m) => {
            let r = capture::Grabber::new(m).and_then(|mut g| {
                g.grab()?;
                let first = [g.buf[0], g.buf[1], g.buf[2], g.buf[3]];
                Ok(g.buf.chunks(4).any(|p| p != first))
            });
            println!("2. Capture de l'écran {index} ({}x{}) : {}", m.w, m.h, match r {
                Ok(true) => "OK".to_string(),
                Ok(false) => "image uniforme : sur Mac, autoriser pptStar (ou le Terminal) dans Réglages Système > Confidentialité > Enregistrement de l'écran".to_string(),
                Err(e) => format!("ÉCHEC : {e}"),
            });
        }
    }
    println!("3. PowerPoint : {}", match ppt::probe() {
        Ok(s) if s.total > 0 => format!("OK, {} diapos, {}{}", s.total, s.file, if s.running { format!(", diaporama en cours (diapo {})", s.slide) } else { String::new() }),
        Ok(_) => "OK, aucune présentation ouverte".to_string(),
        Err(e) => format!("NON : {e}"),
    });
}
