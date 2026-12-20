//! Vignettes des médias (aperçu « Suivant » du Lecteur).
//!
//! L'extraction tourne dans un processus à part (`--thumb <média> <dossier>`) avec sa propre
//! instance de libmpv : un fichier qui fait planter le décodeur ne touche ni la régie ni la sortie.

use crate::output::mpv::{self, Mpv};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const THUMB_W: u32 = 320;
/// Fichier où le processus de vignette note la cadence de la vidéo.
const FPS_FILE: &str = "fps.txt";
/// Fichier où il note la taille de l'image (« largeur hauteur »).
const SIZE_FILE: &str = "size.txt";

/// Ce qu'on apprend du média en faisant sa vignette.
#[derive(Clone, Copy, Default)]
struct Meta {
    fps: Option<f64>,
    size: Option<[u32; 2]>,
}

/// Mode `--thumb` : écrit une image JPEG du média dans `out_dir`.
pub fn extract(media: &str, out_dir: &str) {
    let Ok(m) = Mpv::create() else { return };
    for (k, v) in [
        ("terminal", "no"),
        // Rien d'autre que le média demandé : ni scripts, ni configuration, ni youtube-dl.
        ("config", "no"),
        ("load-scripts", "no"),
        ("ytdl", "no"),
        ("vo", "image"),
        ("vo-image-format", "jpg"),
        ("vo-image-outdir", out_dir),
        ("frames", "1"),
        ("start", "10%"),
        ("aid", "no"),
        ("sid", "no"),
        ("hwdec", "no"),
        ("image-display-duration", "0"),
        ("vf", &format!("scale={THUMB_W}:-2")),
    ] {
        let _ = m.set_option(k, v);
    }
    if m.initialize().is_err() || m.command(&["loadfile", media]).is_err() {
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        match m.wait_event(0.5).map(|e| e.event_id) {
            // Cadence du fichier, pour l'alerte de la Cuelist (pas un multiple de l'écran).
            Some(mpv::EVENT_FILE_LOADED) => {
                if let Some(fps) = m
                    .get_property("container-fps")
                    .and_then(|s| s.trim().parse::<f64>().ok())
                    .filter(|f| *f > 1.0)
                {
                    let _ = std::fs::write(Path::new(out_dir).join(FPS_FILE), format!("{fps}"));
                }
                // Taille de l'image (pour le cadrage en pixels).
                let dim = |k: &str| {
                    m.get_property(k)
                        .and_then(|s| s.trim().parse::<u32>().ok())
                        .filter(|v| *v > 0)
                };
                if let (Some(w), Some(h)) = (dim("width"), dim("height")) {
                    let _ = std::fs::write(Path::new(out_dir).join(SIZE_FILE), format!("{w} {h}"));
                }
            }
            Some(mpv::EVENT_END_FILE) | Some(mpv::EVENT_SHUTDOWN) => break,
            _ => {}
        }
    }
}

enum Slot {
    Pending,
    Ready(egui::TextureHandle),
    Failed,
}

/// Cache des vignettes côté régie, remplies en tâche de fond.
pub struct Thumbs {
    slots: HashMap<PathBuf, Slot>,
    tx: Sender<(PathBuf, Option<egui::ColorImage>, Meta)>,
    rx: Receiver<(PathBuf, Option<egui::ColorImage>, Meta)>,
    /// Cadence des vidéos (images par seconde), lue en faisant la vignette.
    fps: HashMap<PathBuf, f64>,
    /// Taille d'origine de l'image (largeur, hauteur en pixels).
    sizes: HashMap<PathBuf, [u32; 2]>,
    /// Vignettes demandées, pas encore lancées : la dernière demandée part en premier (celles
    /// qu'on voit après un défilement passent devant celles qu'on a dépassées).
    queue: Vec<PathBuf>,
    /// Vignettes en cours de fabrication.
    running: usize,
}

/// Vignettes fabriquées en même temps : sans limite, un dossier de vidéos lançait un processus
/// par fichier d'un coup et la régie saccadait au défilement.
fn max_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get() / 2)
        .unwrap_or(2)
        .clamp(2, 4)
}

impl Default for Thumbs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            slots: HashMap::new(),
            tx,
            rx,
            fps: HashMap::new(),
            sizes: HashMap::new(),
            queue: Vec::new(),
            running: 0,
        }
    }
}

/// Image fixe, d'après l'extension (vignette décodée sans lancer de processus).
pub fn is_image(p: &Path) -> bool {
    p.extension()
        .map(|e| {
            ["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp"]
                .contains(&e.to_string_lossy().to_lowercase().as_str())
        })
        .unwrap_or(false)
}

fn decode(file: &Path) -> Option<egui::ColorImage> {
    let img = image::open(file).ok()?;
    let img = if img.width() > THUMB_W {
        img.resize(THUMB_W, THUMB_W * 4, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

fn make(media: &Path) -> (Option<egui::ColorImage>, Meta) {
    if is_image(media) {
        if let Some(img) = decode(media) {
            let size = image::image_dimensions(media).ok().map(|(w, h)| [w, h]);
            return (Some(img), Meta { fps: None, size });
        }
    }
    make_video(media)
}

fn make_video(media: &Path) -> (Option<egui::ColorImage>, Meta) {
    let Ok(exe) = std::env::current_exe() else {
        return (None, Meta::default());
    };
    let dir = std::env::temp_dir().join(format!("cuestar-thumb-{}-{}", std::process::id(), {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        media.hash(&mut h);
        h.finish()
    }));
    let _ = std::fs::create_dir_all(&dir);
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--thumb").arg(media).arg(&dir);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else {
        return (None, Meta::default());
    };
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    let fps = std::fs::read_to_string(dir.join(FPS_FILE))
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok());
    let size = std::fs::read_to_string(dir.join(SIZE_FILE))
        .ok()
        .and_then(|s| {
            let mut it = s.split_whitespace().filter_map(|v| v.parse::<u32>().ok());
            Some([it.next()?, it.next()?])
        });
    let file = std::fs::read_dir(&dir).ok().and_then(|rd| {
        rd.filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|p| is_image(p))
    });
    let img = file.as_deref().and_then(decode);
    let _ = std::fs::remove_dir_all(&dir);
    (img, Meta { fps, size })
}

impl Thumbs {
    /// Vignette du média, demandée en tâche de fond si besoin (None tant qu'elle n'est pas prête).
    pub fn get(&mut self, ctx: &egui::Context, media: &Path) -> Option<&egui::TextureHandle> {
        while let Ok((p, img, meta)) = self.rx.try_recv() {
            self.running = self.running.saturating_sub(1);
            if let Some(f) = meta.fps {
                self.fps.insert(p.clone(), f);
            }
            if let Some(z) = meta.size {
                self.sizes.insert(p.clone(), z);
            }
            let slot = match img {
                Some(img) => Slot::Ready(ctx.load_texture(
                    format!("thumb:{}", p.display()),
                    img,
                    egui::TextureOptions::LINEAR,
                )),
                None => Slot::Failed,
            };
            self.slots.insert(p, slot);
        }
        // Une source NDI n'est pas un fichier : pas de vignette à en tirer.
        if media.to_str().is_some_and(|s| s.starts_with(crate::output::ndi_in::SCHEME)) {
            return None;
        }
        if !self.slots.contains_key(media) {
            self.slots.insert(media.to_path_buf(), Slot::Pending);
            self.queue.push(media.to_path_buf());
        }
        while self.running < max_jobs() {
            let Some(p) = self.queue.pop() else { break };
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            let started = std::thread::Builder::new()
                .name("vignette".into())
                .spawn(move || {
                    let (img, meta) = make(&p);
                    let _ = tx.send((p, img, meta));
                    ctx.request_repaint();
                })
                .is_ok();
            if started {
                self.running += 1;
            }
        }
        match self.slots.get(media) {
            Some(Slot::Ready(t)) => Some(t),
            _ => None,
        }
    }

    /// Cadence de la vidéo, connue une fois sa vignette faite.
    pub fn fps(&self, media: &Path) -> Option<f64> {
        self.fps.get(media).copied()
    }

    /// Taille d'origine de l'image (pixels), connue une fois sa vignette faite.
    pub fn size(&self, media: &Path) -> Option<[u32; 2]> {
        self.sizes.get(media).copied()
    }

    pub fn failed(&self, media: &Path) -> bool {
        matches!(self.slots.get(media), Some(Slot::Failed))
    }

    /// Vignette déjà demandée (prête, en cours ou en échec).
    pub fn known(&self, media: &Path) -> bool {
        self.slots.contains_key(media)
    }

    /// Vignettes en cours de fabrication (pour ne pas en lancer des centaines à la fois).
    pub fn pending(&self) -> usize {
        self.slots
            .values()
            .filter(|s| matches!(s, Slot::Pending))
            .count()
    }
}
