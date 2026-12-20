//! Entrée NDI : une source NDI du réseau (caméra, autre PC, pptStar) lue comme un média.
//!
//! mpv ne lit pas le NDI. Le pont reçoit les images avec la bibliothèque NDI et les sert à mpv
//! en vidéo brute (BGRA) sur un port local : mpv la traite alors comme n'importe quel fichier,
//! avec le cadrage, les transitions, le monitoring et la sortie NDI du moteur.
//!
//! Chaque image est envoyée dans sa taille d'origine ; si la source change de taille ou de
//! cadence, le pont s'arrête et le cue doit être relancé (mpv fixe la taille à l'ouverture).

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Format de la source, lu sur sa première image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Format {
    pub width: usize,
    pub height: usize,
    /// Images par seconde (numérateur, dénominateur).
    pub fps: (i32, i32),
    pub has_alpha: bool,
}

impl Format {
    pub fn fps_f64(&self) -> f64 {
        self.fps.0 as f64 / self.fps.1.max(1) as f64
    }
}

pub struct NdiBridge {
    pub format: Format,
    port: u16,
    stop: Arc<AtomicBool>,
    /// Images envoyées à mpv, et images reçues de NDI (pour juger la fluidité ; pas encore
    /// affichées dans la régie).
    #[allow(dead_code)]
    pub sent: Arc<AtomicU64>,
    #[allow(dead_code)]
    pub received: Arc<AtomicU64>,
}

impl NdiBridge {
    /// Se connecte à `source` (nom complet NDI) et attend sa première image (20 s au plus : le diaporama de pptStar peut mettre du temps à démarrer).
    pub fn start(source: &str) -> Result<Self, String> {
        let rx = star_ndi::Receiver::connect(source, "CueStar Extended")?;
        let t0 = Instant::now();
        let first = loop {
            if let Some(f) = rx.capture(200) {
                break f;
            }
            if t0.elapsed() > Duration::from_secs(20) {
                return Err(format!("NDI : aucune image de « {source} »"));
            }
        };
        let format = Format {
            width: first.width,
            height: first.height,
            fps: first.fps,
            has_alpha: first.has_alpha,
        };
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("pont NDI : {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let (sent, received) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(1)));
        let (s2, sent2, recv2) = (stop.clone(), sent.clone(), received.clone());
        std::thread::Builder::new()
            .name("pont-ndi".into())
            .spawn(move || serve(listener, rx, first, format, &s2, &sent2, &recv2))
            .map_err(|e| format!("pont NDI : {e}"))?;
        Ok(Self {
            format,
            port,
            stop,
            sent,
            received,
        })
    }

    /// Adresse à donner à mpv, avec les options qui disent comment lire ce flux brut.
    pub fn mpv_url(&self) -> String {
        format!("tcp://127.0.0.1:{}", self.port)
    }

    /// Options mpv (nom, valeur) à poser avant de charger [`NdiBridge::mpv_url`].
    pub fn mpv_options(&self) -> Vec<(&'static str, String)> {
        vec![
            ("demuxer", "rawvideo".into()),
            ("demuxer-rawvideo-w", self.format.width.to_string()),
            ("demuxer-rawvideo-h", self.format.height.to_string()),
            ("demuxer-rawvideo-fps", format!("{:.3}", self.format.fps_f64())),
            ("demuxer-rawvideo-mp-format", if self.format.has_alpha { "bgra" } else { "bgr0" }.into()),
            // Image en direct : ni cache ni avance, sinon la latence s'accumule.
            ("cache", "no".into()),
            ("demuxer-readahead-secs", "0".into()),
        ]
    }

    /// Les options de [`NdiBridge::mpv_options`] sous la forme « nom=valeur,… » de `loadfile` : elles
    /// ne valent que pour ce fichier, le média suivant n'hérite pas de la lecture en vidéo brute.
    pub fn loadfile_options(&self) -> String {
        self.mpv_options()
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// Début d'un chemin de cue qui désigne une source NDI : « ndi://PC (Caméra) ».
pub const SCHEME: &str = "ndi://";

/// Nom complet de la source NDI désignée par un chemin de cue, s'il en désigne une.
pub fn source_of(path: &str) -> Option<&str> {
    path.strip_prefix(SCHEME).filter(|s| !s.is_empty())
}

/// Chemin de cue pour la source NDI `source`.
pub fn path_for(source: &str) -> String {
    format!("{SCHEME}{source}")
}

impl Drop for NdiBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Réveille `accept` pour que le fil se termine.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn serve(
    listener: TcpListener,
    rx: star_ndi::Receiver,
    first: star_ndi::VideoFrame,
    fmt: Format,
    stop: &AtomicBool,
    sent: &AtomicU64,
    received: &AtomicU64,
) {
    let Ok((mut conn, _)) = listener.accept() else {
        return;
    };
    let _ = conn.set_nodelay(true);
    let mut pending = Some(first);
    while !stop.load(Ordering::Relaxed) {
        let frame = match pending.take() {
            Some(f) => f,
            None => match rx.capture(100) {
                Some(f) => {
                    received.fetch_add(1, Ordering::Relaxed);
                    f
                }
                None => continue,
            },
        };
        if (frame.width, frame.height) != (fmt.width, fmt.height) {
            return; // la source a changé de taille : le cue doit être relancé
        }
        if conn.write_all(&frame.data).is_err() {
            return; // mpv a fermé
        }
        sent.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::mpv::Mpv;

    /// Une source NDI d'essai passe par le pont jusqu'à libmpv (sans fenêtre ni son).
    /// Ignoré sans bibliothèque NDI ou sans libmpv.
    #[test]
    fn ndi_vers_mpv() {
        if star_ndi::version().is_err() {
            eprintln!("NDI absent : essai ignoré");
            return;
        }
        let Ok(mpv) = Mpv::create() else {
            eprintln!("libmpv absent : essai ignoré");
            return;
        };
        let name = format!("ndi-in-test-{}", std::process::id());
        let tx = star_ndi::Sender::new(&name).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let producer = std::thread::spawn(move || {
            let (w, h) = (320usize, 180usize);
            let mut n = 0u32;
            while !stop2.load(Ordering::Relaxed) {
                let img: Vec<u8> = (0..w * h).flat_map(|i| [(n % 256) as u8, (i % 256) as u8, 40, 255]).collect();
                tx.send_bgra(w, h, w * 4, true, (30, 1), &img);
                n += 1;
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        let finder = star_ndi::Finder::new(true).unwrap();
        let full = (0..40)
            .find_map(|_| {
                finder.wait(250);
                finder.sources().into_iter().find(|s| s.name.contains(&name))
            })
            .expect("source vue");
        let bridge = NdiBridge::start(&full.name).unwrap();
        assert_eq!((bridge.format.width, bridge.format.height), (320, 180));
        for (k, v) in [("vo", "null"), ("ao", "null"), ("terminal", "no")] {
            mpv.set_option(k, v).unwrap();
        }
        mpv.initialize().unwrap();
        // Comme le moteur : options valables pour ce fichier seulement.
        mpv.loadfile(&[&bridge.mpv_url(), "replace", "-1", &bridge.loadfile_options()]).unwrap();
        let t0 = Instant::now();
        let mut w = String::new();
        while t0.elapsed() < Duration::from_secs(8) {
            while mpv.wait_event(0.05).is_some_and(|e| e.event_id != crate::output::mpv::EVENT_NONE) {}
            w = mpv.get_property("video-params/w").unwrap_or_default();
            let frames = mpv.get_property("estimated-frame-number").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            if w == "320" && frames >= 15 {
                break;
            }
        }
        let frames = mpv.get_property("estimated-frame-number").unwrap_or_default();
        let sent = bridge.sent.load(Ordering::Relaxed);
        eprintln!("mpv : largeur {w}, images lues {frames}, envoyées par le pont {sent}");
        stop.store(true, Ordering::Relaxed);
        producer.join().unwrap();
        assert_eq!(w, "320", "mpv n'a pas ouvert le flux");
        assert!(sent >= 15, "pont : {sent} images");
    }

    #[test]
    fn chemins_ndi() {
        assert_eq!(source_of("ndi://PC (Caméra 1)"), Some("PC (Caméra 1)"));
        assert_eq!(source_of("ndi://"), None);
        assert_eq!(source_of("C:/a/b.mp4"), None);
        assert_eq!(path_for("PC (x)"), "ndi://PC (x)");
    }
}

/// Résolution d'une source NDI, mesurée en tâche de fond (une connexion brève par source).
#[derive(Clone, Debug)]
pub enum Probe {
    Pending,
    Found(String),
    Failed,
}

static PROBES: std::sync::Mutex<Option<std::collections::HashMap<String, Probe>>> = std::sync::Mutex::new(None);

/// Résolution et cadence de la source : lance la mesure au premier appel, puis rend le résultat.
pub fn probe(source: &str) -> Probe {
    let Ok(mut g) = PROBES.lock() else { return Probe::Failed };
    let map = g.get_or_insert_with(Default::default);
    if let Some(p) = map.get(source) {
        return p.clone();
    }
    map.insert(source.to_string(), Probe::Pending);
    let name = source.to_string();
    let _ = std::thread::Builder::new().name("sonde-ndi".into()).spawn(move || {
        let result = (|| {
            let rx = star_ndi::Receiver::connect(&name, "CueStar Extended (sonde)").ok()?;
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(10) {
                if let Some(f) = rx.capture(200) {
                    let fps = f.fps.0 as f64 / f.fps.1.max(1) as f64;
                    return Some(format!("{}×{} · {:.2} i/s{}", f.width, f.height, fps, if f.has_alpha { " · alpha" } else { "" }));
                }
            }
            None
        })();
        if let Ok(mut g) = PROBES.lock() {
            g.get_or_insert_with(Default::default).insert(name, result.map(Probe::Found).unwrap_or(Probe::Failed));
        }
    });
    Probe::Pending
}
