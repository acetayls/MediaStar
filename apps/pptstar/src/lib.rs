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

use crossbeam_channel::unbounded;
use star_remote::osc::{OscServer as Server, ServerConfig};
use std::sync::atomic::{AtomicBool, Ordering};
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
}

fn parse_args(a: &[String]) -> Result<Args, String> {
    let mut r = Args { port: 9100, name: "pptStar".into(), monitor: 0, fps: 30, local: false, ndi: true, list: false, check: false };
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
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("option inconnue : {other}")),
        }
    }
    Ok(r)
}

const USAGE: &str = "pptstar [--port 9100] [--name pptStar] [--monitor N] [--fps 30] [--local] [--no-ndi] [--list-monitors] [--check]";

pub fn run(argv: &[String]) {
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
            println!("{i} : {}x{} en ({}, {}){} {}", m.w, m.h, m.x, m.y, if m.primary { " principal" } else { "" }, m.name);
        }
        return;
    }
    if args.check {
        check(&monitors, args.monitor);
        return;
    }
    println!("pptStar {VERSION}");
    let monitor = monitors.get(args.monitor).cloned();
    match &monitor {
        Some(m) => println!("Écran {} : {}x{} en ({}, {})", args.monitor, m.w, m.h, m.x, m.y),
        None => println!("Écran {} introuvable : pas de placement ni de NDI", args.monitor),
    }

    let state: ppt::Shared = Arc::new(Mutex::new(ppt::State::default()));
    let (tx, rx) = unbounded();
    ppt::spawn(rx, state.clone(), monitor.as_ref().map(|m| (m.x, m.y, m.w, m.h)));

    let stop = Arc::new(AtomicBool::new(false));
    if args.ndi {
        if let Some(m) = monitor.clone() {
            let (name, fps, stop) = (args.name.clone(), args.fps, stop.clone());
            std::thread::Builder::new()
                .name("ndi".into())
                .spawn(move || ndi_loop(&name, &m, fps, &stop))
                .expect("fil NDI");
        }
    }

    let prefix = "/pptstar".to_string();
    let (p1, p2) = (prefix.clone(), prefix.clone());
    let server: Server<ppt::Cmd, ppt::State> = Server::start(
        ServerConfig {
            name: args.name.clone(),
            port: args.port,
            network: !args.local,
            prefix: prefix.clone(),
            oscquery_port: Some(args.port + 1),
            zeroconf: Some("pptstar.local.".into()),
        },
        Arc::new(move |m| osc::parse(&p1, m)),
        Arc::new(move |s| osc::tree(&p2, s)),
        Arc::new(|| {}),
    );
    for e in &server.startup_errors {
        eprintln!("{e}");
    }
    println!("OSC : UDP {} ({}), préfixe {prefix}", args.port, if args.local { "ce PC seulement" } else { "réseau" });

    let mut last = ppt::State::default();
    let mut last_sent = Instant::now() - Duration::from_secs(10);
    loop {
        if let Some(Err(e)) = std::iter::from_fn(|| server.errors.try_recv().ok()).last().map(Err::<(), _>) {
            eprintln!("OSC : {e}");
        }
        for cmd in server.commands.try_iter() {
            println!("→ {cmd:?}");
            let _ = tx.send(cmd);
        }
        let now = state.lock().map(|s| s.clone()).unwrap_or_default();
        if now != last {
            if now.error != last.error && !now.error.is_empty() {
                eprintln!("PowerPoint : {}", now.error);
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
        if stop.load(Ordering::Relaxed) {
            break;
        }
    }
}

/// Capture l'écran choisi et l'envoie en NDI tant que quelqu'un le regarde.
fn ndi_loop(name: &str, m: &capture::Monitor, fps: u32, stop: &AtomicBool) {
    let sender = match star_ndi::Sender::new(name) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e} (installez NDI Tools : {})", star_ndi::NDI_URL);
            return;
        }
    };
    let mut grab = match capture::Grabber::new(m) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{e}");
            return;
        }
    };
    println!("NDI : source « {name} »");
    let period = Duration::from_secs_f64(1.0 / fps as f64);
    let mut next = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if sender.connections() <= 0 {
            // Personne ne regarde : pas de capture, on guette un récepteur.
            std::thread::sleep(Duration::from_millis(200));
            next = Instant::now();
            continue;
        }
        if let Err(e) = grab.grab() {
            eprintln!("{e}");
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        sender.send_bgra(m.w as usize, m.h as usize, m.w as usize * 4, false, (fps as i32, 1), &grab.buf);
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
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
