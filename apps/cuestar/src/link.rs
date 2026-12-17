//! Côté régie : lance le moteur de sortie et dialogue avec lui.

use crate::prefs::MachinePrefs;
use crate::protocol::{Command, Event, Monitor};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Vignette de monitoring : largeur, hauteur, pixels RGBA, numéro d'image.
#[derive(Default)]
pub struct MonitorFrame {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    pub serial: u64,
}

/// Module de la régie qui a lancé ce qui passe sur la sortie.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Owner {
    Cuelist,
    Diaporama,
    Presentation,
    /// Mires et autres essais.
    Other,
}

/// État de la sortie tel que la régie le connaît.
#[derive(Default, Clone)]
pub struct OutputState {
    pub running: bool,
    pub ready: bool,
    pub mpv: Option<String>,
    pub mpv_missing: Option<String>,
    pub monitor: Option<Monitor>,
    pub fullscreen: bool,
    pub monitors: Vec<Monitor>,
    pub current: Option<String>,
    pub time: f64,
    pub duration: f64,
    pub paused: bool,
    /// Dernière position reçue de la sortie (elle l'envoie toutes les 100 ms) et son heure
    /// d'arrivée : entre deux, `time` avance à l'horloge pour que les barres de lecture glissent.
    pos_raw: f64,
    pos_at: Option<Instant>,
    pub hwdec: String,
    /// Sortie NDI : état envoyé par le moteur de sortie.
    pub ndi: crate::protocol::NdiState,
    /// Images perdues et retardées depuis la dernière remise à zéro, tous médias confondus.
    pub dropped: i64,
    pub delayed: i64,
    /// Compteurs bruts de mpv pour le média en cours (repartent de zéro à chaque fichier).
    pub media_dropped: i64,
    pub media_delayed: i64,
    /// Images perdues / retardées pas encore notées au journal (Debug), et heure de la dernière note.
    drops_unlogged: (i64, i64),
    drops_logged_at: Option<std::time::Instant>,
    /// Ce que faisait le moteur à la dernière perte, et charge de la machine (posée par la régie).
    drops_busy: String,
    pub machine_load: (Option<f32>, Option<f32>),
    /// Ce que fait la régie en parallèle (vignettes, rendu du PDF…), posé quand il y a des pertes à noter.
    pub regie_busy: String,
    pub last_error: Option<String>,
    /// Diaporama en cours : (index, nombre, chemin).
    pub slide: Option<(usize, usize, String)>,
    /// Minutage du diaporama en cours (aperçu NEXT, barre du temps restant).
    pub slide_timer: Option<SlideTimer>,
    /// Compteur de fins de média (le Lecteur enchaîne quand il change).
    pub ended: u64,
    pub video_fps: f64,
    /// Sorties audio vues par mpv : (nom, description).
    pub audio_devices: Vec<(String, String)>,
    pub display_fps: f64,
    /// Touches reçues de la fenêtre de sortie, pas encore traitées (module Présentation).
    pub keys: Vec<crate::protocol::RemoteKey>,
    /// Temps entre le dernier chargement envoyé et sa première image à l'écran (ms).
    pub go_latency_ms: Option<f64>,
    /// Module qui tient la sortie (None : rien lancé, ou arrêtée).
    pub owner: Option<Owner>,
    /// Calque noir (bouton NOIR) en place : la lecture continue dessous.
    pub blackout: bool,
    /// La sortie a envoyé `Closing` : sa disparition est voulue.
    pub closing: bool,
}

/// Minutage du diaporama reçu de la sortie.
#[derive(Clone, Debug)]
pub struct SlideTimer {
    /// Média suivant (None : fin du diaporama).
    pub next: Option<String>,
    pub manual: bool,
    /// Photo minutée : (durée, temps restant à la réception, décompte en marche).
    pub timer: Option<(f64, f64, bool)>,
    pub at: Instant,
}

impl SlideTimer {
    /// (durée, temps restant maintenant, décompte en marche) d'une photo minutée.
    pub fn photo_left(&self) -> Option<(f64, f64, bool)> {
        self.timer.map(|(total, left, run)| {
            (
                total,
                if run {
                    (left - self.at.elapsed().as_secs_f64()).max(0.0)
                } else {
                    left
                },
                run,
            )
        })
    }
}

/// Silence au-delà duquel une sortie ouverte est tenue pour figée.
pub const UNRESPONSIVE: std::time::Duration = std::time::Duration::from_secs(4);

pub struct OutputLink {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<Receiver<Option<(Instant, Event)>>>,
    /// Heure d'envoi du dernier chargement (pour mesurer son arrivée à l'écran).
    load_sent: Option<Instant>,
    /// Dernier événement reçu de la sortie (elle en envoie au moins un par seconde).
    last_seen: Option<Instant>,
    /// La sortie a disparu sans fermeture voulue (plantage) ; remis à false par `take_crash`.
    crashed: bool,
    /// Change à chaque commande qui peut occuper le lecteur en attente (chargement, arrêt,
    /// diaporama, mire, relance) : la préparation du cue suivant est alors à refaire.
    pub generation: u64,
    pub state: OutputState,
    /// Dernière vignette reçue de la sortie.
    pub monitor: Arc<Mutex<MonitorFrame>>,
    /// Essais : commandes envoyées.
    #[cfg(test)]
    pub sent: Vec<Command>,
}

impl OutputState {
    /// Position lissée entre deux envois de la sortie : dernière position + temps écoulé
    /// (0,3 s au plus, si la sortie tarde), sans dépasser la durée. Un léger recul (l'horloge
    /// de la régie en avance de quelques ms) est ignoré pour que la barre ne tremble pas ; un vrai
    /// saut (point d'entrée, boucle) passe tel quel.
    fn interpolate_time(&mut self) {
        let Some(at) = self.pos_at else { return };
        if self.paused || self.current.is_none() {
            return;
        }
        let mut t = self.pos_raw + at.elapsed().as_secs_f64().min(0.3);
        if self.duration > 0.0 {
            t = t.min(self.duration);
        }
        if !(t < self.time && self.time - t < 0.15) {
            self.time = t;
        }
    }

    /// Un média avance à l'écran : la régie se redessine à chaque image pour que les barres de
    /// lecture glissent.
    pub fn playing(&self) -> bool {
        self.current.is_some() && !self.paused && self.duration > 0.0 && self.pos_at.is_some()
    }
}

impl OutputLink {
    pub fn new() -> Self {
        Self {
            child: None,
            stdin: None,
            rx: None,
            load_sent: None,
            last_seen: None,
            crashed: false,
            generation: 0,
            state: OutputState::default(),
            monitor: Arc::new(Mutex::new(MonitorFrame::default())),
            #[cfg(test)]
            sent: Vec::new(),
        }
    }

    /// (Re)lance le moteur de sortie avec les préférences de la machine.
    pub fn start(&mut self, prefs: &MachinePrefs, repaint: Arc<dyn Fn() + Send + Sync>) {
        self.stop();
        self.generation += 1;
        let exe = match std::env::current_exe() {
            Ok(e) => e,
            Err(e) => {
                self.state.last_error = Some(trf!(
                    "exécutable introuvable : {e}",
                    "executable not found: {e}"
                ));
                return;
            }
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("--output")
            .arg(serde_json::to_string(prefs).unwrap_or_default());
        // Canal du monitoring : la sortie s'y connecte quand la régie demande des vignettes.
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) {
            if let Ok(addr) = listener.local_addr() {
                cmd.arg(addr.port().to_string());
                let frame = self.monitor.clone();
                let repaint = repaint.clone();
                std::thread::Builder::new()
                    .name("monitoring".into())
                    .spawn(move || monitor_reader(listener, frame, repaint))
                    .ok();
            }
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // CUESTAR_DEBUG : les statistiques du moteur de sortie s'affichent dans le terminal.
            .stderr(if std::env::var_os("CUESTAR_DEBUG").is_some() {
                Stdio::inherit()
            } else {
                Stdio::null()
            });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.state.last_error = Some(format!("lancement de la sortie impossible : {e}"));
                return;
            }
        };
        let stdout = child.stdout.take().expect("stdout piped");
        self.stdin = child.stdin.take();
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("sortie-evenements".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    if let Ok(ev) = serde_json::from_str::<Event>(&line) {
                        if tx.send(Some((Instant::now(), ev))).is_err() {
                            return;
                        }
                        repaint();
                    }
                }
                let _ = tx.send(None);
                repaint();
            })
            .ok();
        self.child = Some(child);
        self.rx = Some(rx);
        self.last_seen = Some(Instant::now());
        self.state = OutputState {
            running: true,
            ..Default::default()
        };
    }

    /// La sortie vient de planter (une seule fois par plantage).
    pub fn take_crash(&mut self) -> bool {
        std::mem::take(&mut self.crashed)
    }

    /// Sortie ouverte qui n'a rien envoyé depuis `UNRESPONSIVE` : figée (pilote graphique,
    /// lecteur bloqué). Renvoie la durée du silence.
    pub fn unresponsive(&self) -> Option<std::time::Duration> {
        let quiet = self.last_seen?.elapsed();
        (self.state.running && self.state.ready && quiet > UNRESPONSIVE).then_some(quiet)
    }

    /// Le module `o` vient de lancer quelque chose sur la sortie.
    pub fn claim(&mut self, o: Owner) {
        self.state.owner = Some(o);
    }

    /// Bouton Arrêter d'un module : la sortie n'est arrêtée que si c'est lui qui la tient
    /// (l'Arrêter de la Cuelist ne coupe pas un diaporama lancé depuis son onglet).
    pub fn stop_if(&mut self, o: Owner) {
        if self.state.owner == Some(o) {
            self.send(Command::Stop);
        }
    }

    /// Calque noir mis ou retiré.
    pub fn set_blackout(&mut self, on: bool) {
        self.send(Command::Blackout { on });
    }

    pub fn stop(&mut self) {
        self.send(Command::Quit);
        self.stdin = None;
        if let Some(mut c) = self.child.take() {
            // Laisse une seconde au moteur pour fermer proprement, puis tranche.
            for _ in 0..20 {
                if matches!(c.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            // Attente bornée après l'arrêt forcé : un moteur coincé dans le pilote graphique peut
            // mettre du temps à disparaître, la régie ne doit pas se figer à l'attendre.
            let _ = c.kill();
            for _ in 0..40 {
                if !matches!(c.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        self.rx = None;
        self.state.running = false;
        self.state.ready = false;
    }

    /// Remet à zéro le compteur d'images perdues et retardées (la sortie n'est pas touchée).
    pub fn reset_drops(&mut self) {
        self.state.dropped = 0;
        self.state.delayed = 0;
    }

    pub fn send(&mut self, mut cmd: Command) {
        // Jamais de valeur non finie : écrite « null », la commande serait illisible à l'arrivée.
        match &mut cmd {
            Command::Load {
                clip, transition, ..
            } => {
                clip.sanitize();
                transition.sanitize(crate::project::TRANSITION_MAX_SECS);
            }
            Command::SetClip { clip } => clip.sanitize(),
            Command::Seek { seconds } if !seconds.is_finite() => *seconds = 0.0,
            Command::Volume { value } => {
                *value = if value.is_finite() {
                    value.clamp(0.0, 100.0)
                } else {
                    100.0
                }
            }
            _ => {}
        }
        if let Command::Load { path, .. } = &cmd {
            // Nouvel essai (fichier peut-être remplacé) : la sortie redira s'il est illisible.
            crate::ui::missing::set_unreadable(std::path::Path::new(path), false);
        }
        #[cfg(test)]
        self.sent.push(cmd.clone());
        match &cmd {
            Command::Stop | Command::FadeStop { .. } => self.state.owner = None,
            Command::Blackout { on } => self.state.blackout = *on,
            _ => {}
        }
        let Some(stdin) = self.stdin.as_mut() else {
            return;
        };
        if matches!(cmd, Command::Load { .. }) {
            self.load_sent = Some(Instant::now());
        }
        if matches!(
            cmd,
            Command::Load { .. }
                | Command::Stop
                | Command::FadeStop { .. }
                | Command::Slideshow { .. }
                | Command::Pattern { .. }
        ) {
            self.generation += 1;
        }
        let mut line = match serde_json::to_string(&cmd) {
            Ok(l) => l,
            Err(e) => {
                self.state.last_error = Some(trf!(
                    "commande pour la sortie impossible à écrire ({e})",
                    "cannot write the command to the output ({e})"
                ));
                return;
            }
        };
        line.push('\n');
        if stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.flush())
            .is_err()
        {
            self.stdin = None;
        }
    }

    /// Lit les événements reçus depuis la dernière image.
    pub fn poll(&mut self) {
        self.log_drops();
        let Some(rx) = &self.rx else { return };
        let mut closed = false;
        while let Ok(msg) = rx.try_recv() {
            let Some((at, ev)) = msg else {
                closed = true;
                break;
            };
            self.last_seen = Some(at);
            let s = &mut self.state;
            match ev {
                Event::Alive => {}
                Event::Closing => s.closing = true,
                Event::OnScreen => {
                    if let Some(t) = self.load_sent.take() {
                        s.go_latency_ms =
                            Some(at.saturating_duration_since(t).as_secs_f64() * 1000.0);
                    }
                }
                Event::Ready {
                    mpv,
                    monitor,
                    fullscreen,
                    monitors,
                } => {
                    s.ready = true;
                    s.mpv = mpv;
                    s.monitor = Some(monitor);
                    s.fullscreen = fullscreen;
                    s.monitors = monitors;
                }
                Event::MpvMissing { detail } => s.mpv_missing = Some(detail),
                Event::Loaded { path } => {
                    s.current = Some(path);
                    s.time = 0.0;
                    s.pos_at = None;
                }
                Event::Position { time, duration } => {
                    if s.pos_at.is_none() || s.paused {
                        s.time = time;
                    }
                    s.pos_raw = time;
                    s.pos_at = Some(at);
                    s.duration = duration;
                }
                Event::Paused { paused } => {
                    s.paused = paused;
                    // Reprise : on repart de la position affichée, à l'heure de la reprise.
                    s.pos_raw = s.time;
                    s.pos_at = Some(at);
                }
                Event::Hwdec { name } => s.hwdec = name,
                Event::Drops {
                    dropped,
                    delayed,
                    busy,
                } => {
                    s.drops_busy = busy;
                    // mpv repart de zéro à chaque fichier (et chaque lecteur a ses compteurs) :
                    // un compteur qui baisse est un nouveau départ, sa valeur s'ajoute entière.
                    let step =
                        |last: i64, now: i64| if now >= last { now - last } else { now.max(0) };
                    let (d0, d1) = (
                        step(s.media_dropped, dropped),
                        step(s.media_delayed, delayed),
                    );
                    s.dropped += d0;
                    s.delayed += d1;
                    s.drops_unlogged.0 += d0;
                    s.drops_unlogged.1 += d1;
                    s.media_dropped = dropped;
                    s.media_delayed = delayed;
                }
                Event::Held => s.ended += 1,
                Event::Ended | Event::Idle => {
                    if matches!(ev, Event::Ended) {
                        s.ended += 1;
                    }
                    s.current = None;
                    s.time = 0.0;
                    s.duration = 0.0;
                    s.pos_at = None;
                }
                Event::Error { message } => s.last_error = Some(message),
                Event::Unreadable { path, restored } => {
                    let msg = trf!(
                        "Média illisible (fichier abîmé ou format non pris en charge) : {path}",
                        "Unreadable media (damaged file or unsupported format): {path}"
                    );
                    star_core::log::warn(&msg);
                    // Visible dans la barre d'état : sans cela le GO sautait le cue en silence.
                    s.last_error = Some(msg);
                    crate::ui::missing::set_unreadable(std::path::Path::new(&path), true);
                    // Le média précédent est resté à l'antenne : c'est lui qui joue, pas l'illisible.
                    if let Some(p) = restored {
                        s.current = Some(p);
                    }
                }
                Event::AudioDevices { list } => s.audio_devices = list,
                Event::Fps { video, display } => {
                    s.video_fps = video;
                    s.display_fps = display;
                }
                Event::Slide { index, count, path } => {
                    if count == 0 {
                        s.slide_timer = None;
                    }
                    s.slide = (count > 0).then_some((index, count, path));
                }
                Event::SlideTimer {
                    next,
                    manual,
                    timer,
                } => {
                    s.slide_timer = Some(SlideTimer {
                        next,
                        manual,
                        timer,
                        at: Instant::now(),
                    })
                }
                Event::Key { key } => s.keys.push(key),
                Event::Fullscreen { on } => s.fullscreen = on,
                Event::Ndi { state } => {
                    if let (
                        crate::protocol::NdiState::On { connections: a, .. },
                        crate::protocol::NdiState::On {
                            connections: b,
                            source,
                            ..
                        },
                    ) = (&s.ndi, &state)
                    {
                        if a != b {
                            star_core::log::write(&format!(
                                "Sortie NDI « {source} » : {b} récepteur(s)"
                            ));
                        }
                    }
                    s.ndi = state;
                }
            }
        }
        self.state.interpolate_time();
        if closed {
            self.rx = None;
            self.stdin = None;
            if let Some(mut c) = self.child.take() {
                let _ = c.wait();
            }
            self.crashed = !self.state.closing;
            self.state.running = false;
            self.state.ready = false;
        }
    }
}

fn monitor_reader(
    listener: TcpListener,
    frame: Arc<Mutex<MonitorFrame>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
) {
    // La sortie se reconnecte quand le monitoring est coupé puis rallumé : on accepte de nouveau.
    while let Ok((s, _)) = listener.accept() {
        // Seule la sortie, sur cette machine, envoie des vignettes.
        if s.peer_addr().is_ok_and(|a| a.ip().is_loopback()) {
            read_monitor(s, &frame, &repaint);
        }
    }
}

fn read_monitor(
    mut s: std::net::TcpStream,
    frame: &Mutex<MonitorFrame>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
) {
    use std::io::Read;
    let mut head = [0u8; 8];
    while s.read_exact(&mut head).is_ok() {
        let w = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
        let h = u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
        if w == 0 || h == 0 || w * h > 4096 * 4096 {
            return;
        }
        let mut px = vec![0u8; w * h * 4];
        if s.read_exact(&mut px).is_err() {
            return;
        }
        if let Ok(mut f) = frame.lock() {
            f.w = w;
            f.h = h;
            f.rgba = px;
            f.serial += 1;
        }
        repaint();
    }
}

impl OutputLink {
    /// Des pertes d'images attendent d'être notées au journal (la régie dit alors ce qu'elle fait).
    pub fn drops_to_log(&self) -> bool {
        self.state.drops_unlogged != (0, 0)
    }

    /// Journal (niveau Debug) des images perdues ou retardées, avec le média et l'endroit où il
    /// en était : une ligne par seconde au plus, regroupant ce qui est arrivé entre-temps.
    fn log_drops(&mut self) {
        let s = &mut self.state;
        if s.drops_unlogged == (0, 0)
            || s.drops_logged_at
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        let (d, l) = std::mem::take(&mut s.drops_unlogged);
        s.drops_logged_at = Some(Instant::now());
        let media = s
            .current
            .as_deref()
            .filter(|p| !p.starts_with("av://"))
            .map(|p| {
                std::path::Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .unwrap_or_else(|| "—".into());
        let mut parts = Vec::new();
        if d > 0 {
            parts.push(format!(
                "{d} image{} perdue{}",
                if d > 1 { "s" } else { "" },
                if d > 1 { "s" } else { "" }
            ));
        }
        if l > 0 {
            parts.push(format!(
                "{l} image{} retardée{}",
                if l > 1 { "s" } else { "" },
                if l > 1 { "s" } else { "" }
            ));
        }
        let pct = |v: Option<f32>| v.map(|v| format!("{v:.0} %")).unwrap_or_else(|| "—".into());
        let busy = [s.drops_busy.as_str(), s.regie_busy.as_str()]
            .iter()
            .filter(|t| !t.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        let busy = if busy.is_empty() {
            "rien d'autre".to_string()
        } else {
            busy
        };
        star_core::log::debug(&format!(
            "Sortie : {} — {media} à {} (total {} perdues, {} retardées) · média {} i/s, écran {} Hz · en même temps : {busy} · CPU {}, GPU {}",
            parts.join(", "),
            star_ui::widgets::fmt_time(s.time),
            s.dropped,
            s.delayed,
            if s.video_fps > 0.0 { format!("{:.3}", s.video_fps) } else { "?".into() },
            if s.display_fps > 0.0 { format!("{:.3}", s.display_fps) } else { "?".into() },
            pct(s.machine_load.0),
            pct(s.machine_load.1)
        ));
    }
}

impl Drop for OutputLink {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_glides_between_updates() {
        let mut s = OutputState {
            current: Some("a.mp4".into()),
            duration: 10.0,
            pos_raw: 2.0,
            time: 2.0,
            pos_at: Some(Instant::now() - Duration::from_millis(80)),
            ..Default::default()
        };
        s.interpolate_time();
        assert!(s.time > 2.07 && s.time < 2.2, "{}", s.time);
        // Sortie muette : pas plus de 0,3 s d'avance.
        s.pos_at = Some(Instant::now() - Duration::from_secs(5));
        s.interpolate_time();
        assert!(s.time <= 2.3 + 1e-9, "{}", s.time);
        // En pause, la position reste celle reçue.
        s.paused = true;
        s.time = 2.0;
        s.interpolate_time();
        assert_eq!(s.time, 2.0);
    }
    use std::time::Duration;

    fn link_with(events: Vec<Option<Event>>) -> OutputLink {
        let mut link = OutputLink::new();
        let (tx, rx) = channel();
        for e in events {
            tx.send(e.map(|e| (Instant::now(), e))).unwrap();
        }
        link.rx = Some(rx);
        link.state.running = true;
        link.state.ready = true;
        link
    }

    /// Une sortie qui disparaît sans « Closing » a planté ; avec, sa fermeture est voulue.
    #[test]
    fn crash_is_told_from_a_wanted_close() {
        let mut crashed = link_with(vec![Some(Event::Alive), None]);
        crashed.poll();
        assert!(crashed.take_crash());
        assert!(!crashed.take_crash(), "signalé une seule fois");
        let mut closed = link_with(vec![Some(Event::Closing), None]);
        closed.poll();
        assert!(!closed.take_crash());
        assert!(!closed.state.running);
    }

    /// Une valeur non finie ne part jamais vers la sortie (elle rendrait la commande illisible).
    #[test]
    fn non_finite_values_are_cleaned_before_sending() {
        let mut link = OutputLink::new();
        link.send(Command::Volume { value: f64::NAN });
        link.send(Command::Seek {
            seconds: f64::INFINITY,
        });
        for c in &link.sent {
            let line = serde_json::to_string(c).unwrap();
            assert!(!line.contains("null"), "{line}");
            assert!(serde_json::from_str::<Command>(&line).is_ok());
        }
    }

    #[test]
    fn silent_output_is_unresponsive() {
        let mut link = link_with(vec![Some(Event::Alive)]);
        link.poll();
        assert!(link.unresponsive().is_none());
        link.last_seen = Instant::now().checked_sub(UNRESPONSIVE + Duration::from_secs(1));
        assert!(link.unresponsive().is_some());
        link.state.ready = false;
        assert!(link.unresponsive().is_none(), "pas pendant l'ouverture");
    }
}
