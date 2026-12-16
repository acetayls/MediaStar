//! Module Présentation : diffuse un PDF sur la sortie, une page par diapositive.
//! (PowerPoint n'est plus pris en charge : sans ses animations ni ses transitions, il n'avait
//! pas d'intérêt ; il suffit d'exporter la présentation en PDF.)
//!
//! Les pages PDF sont dessinées par star-pdf (hayro, Rust pur), dans un fil d'exécution à part,
//! à la résolution de l'écran de sortie. Chaque diapositive devient
//! une image PNG dans un dossier temporaire, envoyée à la sortie comme une photo du Lecteur
//! (`Command::Load`) : le protocole ne change pas. La diapositive suivante est préparée
//! d'avance, pour un passage immédiat.
//!
//! Télécommande de présentation : ses touches (Page suivante / précédente, B ou point pour le
//! noir, F5) sont reconnues dans la fenêtre de CueStar quel que soit l'onglet, et dans la
//! fenêtre de sortie quand elle a le focus.

use crate::link::{OutputLink, Owner};
use crate::project::PresentationData;
use crate::protocol::{Clip, Command, Framing, RemoteKey};
use egui::{vec2, Color32, Key, Rect, RichText, Sense, Stroke, StrokeKind};
use star_core::i18n::tr;
use star_ui::theme::*;
use star_ui::widgets::{pressed, transport_button, TransportIcon};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

/// Actions de la télécommande et des raccourcis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Next,
    Prev,
    First,
    Last,
    Black,
    StartFirst,
    StartHere,
}

const PDF_EXT: &[&str] = &["pdf"];
/// Fichiers PowerPoint : refusés avec un message (à exporter en PDF).
const PPTX_EXT: &[&str] = &[
    "pptx", "ppsx", "potx", "pptm", "ppsm", "potm", "ppt", "pps", "key", "odp",
];
fn pptx_refused() -> &'static str {
    tr(
        "PowerPoint n'est plus pris en charge : exportez la présentation en PDF (dans PowerPoint : Fichier > Exporter > PDF), puis ouvrez le PDF.",
        "PowerPoint is no longer supported: export the presentation to PDF (in PowerPoint: File > Export > PDF), then open the PDF.",
    )
}

fn ext_in(p: &Path, list: &[&str]) -> bool {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| list.contains(&e.as_str()))
}

fn is_deck_file(p: &Path) -> bool {
    ext_in(p, PDF_EXT)
}

fn is_powerpoint(p: &Path) -> bool {
    ext_in(p, PPTX_EXT)
}

/// Présentation ouverte : un PDF, une page = une diapositive.
struct Deck(star_pdf::Document);

impl Deck {
    fn open(path: &Path) -> Result<Deck, String> {
        if is_powerpoint(path) {
            return Err(pptx_refused().into());
        }
        star_pdf::Document::open(path)
            .map(Deck)
            .map_err(|e| e.to_string())
    }

    fn slides(&self) -> Vec<SlideInfo> {
        (0..self.0.page_count())
            .map(|_| SlideInfo {
                title: None,
                hidden: false,
            })
            .collect()
    }

    fn render(&self, index: usize, w: u32, h: u32) -> Result<image::RgbaImage, String> {
        self.0.render_page(index, w, h).map_err(|e| e.to_string())
    }
}
/// Largeur des vignettes dessinées, en pixels : la plus petite qui reste nette à la taille
/// d'affichage choisie (zoom de la liste).
const THUMB_STEPS: [u32; 3] = [320, 640, 1280];
/// Largeur d'affichage des vignettes (points), réglable.
const THUMB_MIN: f32 = 120.0;
const THUMB_MAX: f32 = 900.0;

struct SlideInfo {
    title: Option<String>,
    hidden: bool,
}

// ------------------------------------------------------------------ rendu en arrière-plan

enum Job {
    Open {
        gen: u64,
        path: PathBuf,
    },
    /// Diapositive pour la sortie, dans une boîte `w × h` pixels.
    Slide {
        gen: u64,
        index: usize,
        w: u32,
        h: u32,
    },
    /// Vignette de `w` pixels de large.
    Thumb {
        gen: u64,
        index: usize,
        w: u32,
    },
}

enum Done {
    Opened {
        gen: u64,
        slides: Vec<SlideInfo>,
    },
    Failed {
        gen: u64,
        message: String,
    },
    Slide {
        gen: u64,
        index: usize,
        w: u32,
        h: u32,
        path: PathBuf,
    },
    SlideFailed {
        gen: u64,
        index: usize,
        message: String,
    },
    Thumb {
        gen: u64,
        index: usize,
        w: u32,
        image: egui::ColorImage,
    },
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    /// Génération en cours : les travaux d'un fichier précédent sont abandonnés.
    gen: u64,
    quit: bool,
}

struct Worker {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    rx: Receiver<Done>,
}

impl Worker {
    fn start(ctx: egui::Context) -> Worker {
        let queue: Arc<(Mutex<Queue>, Condvar)> = Arc::default();
        let (tx, rx) = channel();
        let q = queue.clone();
        std::thread::Builder::new()
            .name("presentation-rendu".into())
            .spawn(move || worker_loop(q, tx, ctx))
            .ok();
        Worker { queue, rx }
    }

    /// `urgent` : passe devant les vignettes.
    fn push(&self, job: Job, urgent: bool) {
        let (m, cv) = &*self.queue;
        let mut q = m.lock().unwrap_or_else(|e| e.into_inner());
        if let Job::Open { gen, .. } = &job {
            q.gen = *gen;
            q.jobs.clear();
        }
        if urgent {
            q.jobs.push_front(job);
        } else {
            q.jobs.push_back(job);
        }
        cv.notify_one();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (m, cv) = &*self.queue;
        m.lock().unwrap_or_else(|e| e.into_inner()).quit = true;
        cv.notify_one();
    }
}

fn worker_loop(queue: Arc<(Mutex<Queue>, Condvar)>, tx: Sender<Done>, ctx: egui::Context) {
    purge_old_renders();
    let mut deck: Option<(u64, Deck, PathBuf)> = None;
    loop {
        let job = {
            let (m, cv) = &*queue;
            let mut q = m.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if q.quit {
                    return;
                }
                if let Some(j) = q.jobs.pop_front() {
                    let gen = match &j {
                        Job::Open { gen, .. } | Job::Slide { gen, .. } | Job::Thumb { gen, .. } => {
                            *gen
                        }
                    };
                    if gen == q.gen {
                        break j;
                    }
                    continue;
                }
                q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let job_gen = match &job {
            Job::Open { gen, .. } | Job::Slide { gen, .. } | Job::Thumb { gen, .. } => *gen,
        };
        // Fichier reçu d'un tiers : une panique du lecteur PDF ou PPTX ne tue pas ce fil (les
        // rendus suivants resteraient sans réponse) ; le document est alors refusé.
        let rendered =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render_job(job, &mut deck)));
        let done = match rendered {
            Ok(Some(d)) => d,
            Ok(None) => continue,
            Err(_) => {
                deck = None;
                Done::Failed {
                    gen: job_gen,
                    message: tr(
                        "ce fichier fait échouer le rendu (erreur interne)",
                        "this file makes rendering fail (internal error)",
                    )
                    .into(),
                }
            }
        };
        if tx.send(done).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Un travail de rendu ; `None` : travail périmé (document changé entre-temps).
fn render_job(job: Job, deck: &mut Option<(u64, Deck, PathBuf)>) -> Option<Done> {
    Some({
        match job {
            Job::Open { gen, path } => match Deck::open(&path) {
                Ok(d) => {
                    let slides = d.slides();
                    *deck = Some((gen, d, cache_dir(&path)));
                    Done::Opened { gen, slides }
                }
                Err(message) => {
                    *deck = None;
                    Done::Failed { gen, message }
                }
            },
            Job::Slide { gen, index, w, h } => {
                let (g, p, dir) = deck.as_ref()?;
                if *g != gen {
                    return None;
                }
                match render_to_file(p, dir, index, w, h) {
                    Ok(path) => Done::Slide {
                        gen,
                        index,
                        w,
                        h,
                        path,
                    },
                    Err(message) => Done::SlideFailed {
                        gen,
                        index,
                        message,
                    },
                }
            }
            Job::Thumb { gen, index, w } => {
                let (g, p, _) = deck.as_ref()?;
                if *g != gen {
                    return None;
                }
                match p.render(index, w, w * 9 / 16) {
                    Ok(img) => {
                        let size = [img.width() as usize, img.height() as usize];
                        Done::Thumb {
                            gen,
                            index,
                            w,
                            image: egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                        }
                    }
                    Err(message) => Done::SlideFailed {
                        gen,
                        index,
                        message,
                    },
                }
            }
        }
    })
}

/// Images de présentations pas rouvertes depuis 30 jours : retirées (le cache ne grossit pas
/// sans fin d'une tournée à l'autre).
fn purge_old_renders() {
    let Ok(dirs) = std::fs::read_dir(std::env::temp_dir().join("cuestar-presentation")) else {
        return;
    };
    let month = std::time::Duration::from_secs(30 * 24 * 3600);
    for d in dirs.flatten() {
        let old = d
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > month);
        if old {
            let _ = std::fs::remove_dir_all(d.path());
        }
    }
}

/// Dossier temporaire des images d'un fichier (change si le fichier est modifié).
fn cache_dir(path: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    if let Ok(m) = std::fs::metadata(path) {
        m.len().hash(&mut h);
        m.modified().ok().hash(&mut h);
    }
    std::env::temp_dir()
        .join("cuestar-presentation")
        .join(format!("{:016x}", h.finish()))
}

fn render_to_file(p: &Deck, dir: &Path, index: usize, w: u32, h: u32) -> Result<PathBuf, String> {
    let file = dir.join(format!("diapo-{:03}-{w}x{h}.png", index + 1));
    if file.is_file() {
        return Ok(file);
    }
    let img = p.render(index, w, h)?;
    std::fs::create_dir_all(dir)
        .map_err(|e| trf!("dossier temporaire : {e}", "temporary folder: {e}"))?;
    // Écrit à côté puis renomme : la sortie ne lit jamais une image à moitié écrite.
    let tmp = file.with_extension("tmp");
    let out = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let enc = image::codecs::png::PngEncoder::new_with_quality(
        std::io::BufWriter::new(out),
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Sub,
    );
    image::ImageEncoder::write_image(
        enc,
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
    Ok(file)
}

// ------------------------------------------------------------------ module

pub struct Presentation {
    path: Option<PathBuf>,
    gen: u64,
    loading: bool,
    error: Option<String>,
    slides: Vec<SlideInfo>,
    thumbs: HashMap<usize, egui::TextureHandle>,
    /// Images prêtes pour la sortie : (diapositive, boîte) → fichier.
    rendered: HashMap<(usize, (u32, u32)), PathBuf>,
    requested: HashSet<(usize, (u32, u32))>,
    /// Diapositive demandée, en attente de son image.
    want: Option<usize>,
    /// Dernière diapositive envoyée à la sortie, et son image.
    shown: Option<(usize, PathBuf)>,
    /// Diapositive sélectionnée dans la liste (point de départ de « Lancer »).
    selected: usize,
    /// Transition entre pages et noir à la fin (enregistrés dans le projet).
    s: PresentationData,
    worker: Option<Worker>,
    /// Largeur d'affichage des vignettes (zoom de la liste, Ctrl + molette).
    thumb_w: f32,
    /// Largeur en pixels des vignettes demandées au rendu, et de celles reçues par diapositive.
    thumb_px: u32,
    thumb_got: HashMap<usize, u32>,
    /// Choix du fichier, sans bloquer la régie.
    dialogs: star_ui::dialogs::Dialogs<()>,
    /// Fenêtre « Personnalisé » de l'ajustement global ouverte.
    framing_open: bool,
    /// Diapositive dont le cadrage est en réglage (fenêtre ouverte).
    slide_edit: Option<usize>,
    /// Choix du clic droit sur une vignette, appliqué après la liste.
    menu_pick: Option<(usize, super::framing::Pick)>,
    /// Projet ouvert : PDF à rouvrir (au prochain passage, il faut le contexte egui) et
    /// diapositive à resélectionner une fois le PDF lu.
    reopen: Option<PathBuf>,
    restore_page: Option<usize>,
}

impl Default for Presentation {
    fn default() -> Self {
        Self {
            path: None,
            gen: 0,
            loading: false,
            error: None,
            slides: Vec::new(),
            thumbs: HashMap::new(),
            rendered: HashMap::new(),
            requested: HashSet::new(),
            want: None,
            shown: None,
            selected: 0,
            s: PresentationData::default(),
            worker: None,
            thumb_w: 192.0,
            thumb_px: THUMB_STEPS[0],
            thumb_got: HashMap::new(),
            dialogs: Default::default(),
            framing_open: false,
            slide_edit: None,
            menu_pick: None,
            reopen: None,
            restore_page: None,
        }
    }
}

/// Taille en pixels d'une diapositive envoyée à la sortie : la page est dessinée à la taille de
/// l'écran, en gardant ses proportions (celles de la vignette).
fn slide_px(thumb: &egui::TextureHandle, screen: egui::Vec2) -> egui::Vec2 {
    let t = thumb.size_vec2();
    let k = (screen.x / t.x.max(1.0)).min(screen.y / t.y.max(1.0));
    (t * k).round()
}

/// Image noire de fin de présentation (petite : la sortie l'agrandit, tout reste noir).
fn black_file(dir: &Path) -> Result<PathBuf, String> {
    let file = dir.join("fin-noir.png");
    if !file.is_file() {
        std::fs::create_dir_all(dir)
            .map_err(|e| trf!("dossier temporaire : {e}", "temporary folder: {e}"))?;
        let img = image::RgbaImage::from_pixel(64, 36, image::Rgba([0, 0, 0, 255]));
        let tmp = file.with_extension("tmp");
        img.save_with_format(&tmp, image::ImageFormat::Png)
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
    }
    Ok(file)
}

impl Presentation {
    pub fn to_data(&self) -> PresentationData {
        // PDF en attente de réouverture : gardé tel quel, même s'il n'est pas encore lu.
        let pdf = self.reopen.clone().or_else(|| self.path.clone());
        let page = self.restore_page.unwrap_or(self.selected);
        PresentationData {
            pdf,
            page,
            ..self.s.clone()
        }
    }

    /// Projet ouvert : réglages remplacés, PDF du projet rouvert sur sa diapositive.
    pub fn load_data(&mut self, d: &PresentationData) {
        self.s = d.clone();
        // Un PDF en attente de réouverture est remplacé par celui du projet, ou abandonné (nouveau
        // projet sans présentation) : sans cela il s'ouvrait quand même au tick suivant.
        self.reopen = None;
        if d.pdf != self.path {
            self.reopen = d.pdf.clone();
            if d.pdf.is_none() {
                self.close();
            }
        }
        self.restore_page = d.pdf.is_some().then_some(d.page);
        if d.pdf.is_some() && d.pdf == self.path && !self.loading {
            self.apply_restore_page();
        }
    }

    /// PDF fermé (projet sans présentation).
    /// Mode Show : referme les fenêtres de cadrage.
    pub fn show_lock(&mut self) {
        self.framing_open = false;
        self.slide_edit = None;
        self.menu_pick = None;
    }

    fn close(&mut self) {
        self.gen += 1;
        self.path = None;
        self.loading = false;
        self.error = None;
        self.slides.clear();
        self.thumbs.clear();
        self.thumb_got.clear();
        self.rendered.clear();
        self.requested.clear();
        self.want = None;
        self.shown = None;
        self.restore_page = None;
        self.selected = 0;
    }

    fn apply_restore_page(&mut self) {
        if let Some(p) = self.restore_page.take() {
            if p < self.slides.len() {
                self.selected = p;
            }
        }
    }

    /// Le noir de fin est à l'antenne (ou demandé) : indice juste après la dernière page.
    fn end_index(&self) -> usize {
        self.slides.len()
    }

    /// Passe au noir de fin, avec la transition.
    fn go_end_black(&mut self, out: &mut OutputLink) {
        let Some(pdf) = &self.path else { return };
        match black_file(&cache_dir(pdf)) {
            Ok(p) => {
                let i = self.end_index();
                self.send(i, p, out);
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Autre PDF choisi ou déposé : les cadrages par diapositive de l'ancien ne valent plus.
    fn open_new(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.path.as_ref() != Some(&path) {
            self.s.slide_framings.clear();
            self.slide_edit = None;
        }
        self.open(ctx, path);
    }

    fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(ctx.clone()));
        self.gen += 1;
        self.loading = true;
        self.error = None;
        self.slides.clear();
        self.thumbs.clear();
        self.thumb_got.clear();
        self.rendered.clear();
        self.requested.clear();
        self.want = None;
        self.shown = None;
        self.selected = 0;
        worker.push(
            Job::Open {
                gen: self.gen,
                path: path.clone(),
            },
            true,
        );
        self.path = Some(path);
    }

    /// Boîte de rendu : la taille de l'écran de sortie.
    fn target(out: &OutputLink) -> (u32, u32) {
        match &out.state.monitor {
            Some(m) if m.width >= 16 && m.height >= 16 => (m.width.min(7680), m.height.min(4320)),
            _ => (1920, 1080),
        }
    }

    fn request(&mut self, index: usize, size: (u32, u32), urgent: bool) {
        if index >= self.slides.len()
            || self.rendered.contains_key(&(index, size))
            || !self.requested.insert((index, size))
        {
            return;
        }
        if let Some(w) = &self.worker {
            w.push(
                Job::Slide {
                    gen: self.gen,
                    index,
                    w: size.0,
                    h: size.1,
                },
                urgent,
            );
        }
    }

    fn next_visible(&self, from: Option<usize>) -> Option<usize> {
        let start = from.map(|i| i + 1).unwrap_or(0);
        (start..self.slides.len()).find(|&i| !self.slides[i].hidden)
    }

    fn prev_visible(&self, from: usize) -> Option<usize> {
        (0..from.min(self.slides.len()))
            .rev()
            .find(|&i| !self.slides[i].hidden)
    }

    /// Met la diapositive `index` à l'antenne (dès que son image est prête).
    fn go(&mut self, index: usize, out: &mut OutputLink) {
        if index >= self.slides.len() {
            return;
        }
        let size = Self::target(out);
        self.selected = index;
        if let Some(path) = self.rendered.get(&(index, size)).cloned() {
            self.send(index, path, out);
        } else {
            self.want = Some(index);
            self.request(index, size, true);
        }
        // Les voisines sont préparées d'avance.
        if let Some(n) = self.next_visible(Some(index)) {
            self.request(n, size, true);
        }
        if let Some(p) = self.prev_visible(index) {
            self.request(p, size, false);
        }
    }

    fn send(&mut self, index: usize, path: PathBuf, out: &mut OutputLink) {
        self.want = None;
        let p = path.to_string_lossy().into_owned();
        out.send(Command::Load {
            path: p,
            paused: false,
            looping: false,
            hold: true,
            transition: self.s.transition,
            clip: Clip {
                framing: self.effective(index),
                ..Clip::default()
            },
            signal_end: false,
        });
        out.claim(Owner::Presentation);
        self.shown = Some((index, path));
    }

    /// Sortie relancée : la diapositive qui était à l'écran revient.
    pub fn resume_after_restart(&mut self, out: &mut OutputLink) {
        if let Some((i, p)) = self.shown.clone() {
            self.send(i, p, out);
        }
    }

    /// Fenêtre « Cadrage » : réglage en direct sur la diapositive à l'antenne.
    fn framing_window(&mut self, ctx: &egui::Context, out: &mut OutputLink) {
        if !self.framing_open {
            return;
        }
        let hint = tr("Pour toutes les diapositives qui n'ont pas leur propre cadrage (clic droit). Appliqué tout de suite.", "For every slide without its own framing (right-click). Applied at once.");
        // Aperçu : la diapositive à l'écran, sinon celle sélectionnée.
        let i = self.on_air(out).unwrap_or(self.selected);
        let screen = super::monitor_view::MonitorView::screen_px(out);
        let tex = self.thumbs.get(&i).cloned().map(|t| {
            let px = slide_px(&t, screen);
            (t, Some(px))
        });
        let (changed, open) = super::framing::global_window(
            ctx,
            "pres-framing",
            tr(
                "Ajustement personnalisé de la présentation",
                "Custom presentation fit",
            ),
            &mut self.s.fit,
            &mut self.s.custom,
            hint,
            tex,
            screen,
        );
        if changed {
            self.refresh_on_air(out);
        }
        self.framing_open = open;
    }

    /// Fenêtre « Cadrage » d'une diapositive.
    fn slide_window(&mut self, ctx: &egui::Context, out: &mut OutputLink) {
        let Some(i) = self.slide_edit else { return };
        let mut f = self.slide_framing(i).unwrap_or_default();
        let live = self.on_air(out) == Some(i);
        let hint = if live {
            tr(
                "Diapositive à l'antenne : les réglages s'appliquent tout de suite.",
                "Slide on air: settings apply at once.",
            )
        } else {
            tr(
                "S'appliquera quand cette diapositive passera à l'antenne.",
                "Will apply when this slide goes on air.",
            )
        };
        let screen_px = super::monitor_view::MonitorView::screen_px(out);
        let preview = self
            .thumbs
            .get(&i)
            .cloned()
            .map(|tex| super::framing::Preview {
                image_px: Some(slide_px(&tex, screen_px)),
                tex,
                ratio: screen_px.y / screen_px.x,
                module_fit: self.s.fit,
                custom: self.s.custom,
                screen_px,
            });
        let (changed, open) = super::framing::window(
            ctx,
            "pres-slide-framing",
            trf!("Cadrage · diapositive {}", "Framing · slide {}", i + 1),
            &mut f,
            Some((
                tr("la présentation", "the presentation"),
                self.s.fit.label(),
            )),
            hint,
            preview,
        );
        if changed {
            self.set_slide_framing(i, Some(f));
            self.refresh_on_air(out);
        }
        if !open {
            self.slide_edit = None;
        }
    }

    /// Pages du PDF en cours de rendu (ouverture, diapositive demandée).
    pub fn rendering(&self) -> bool {
        self.loading || self.want.is_some()
    }

    fn slide_framing(&self, i: usize) -> Option<Framing> {
        self.s
            .slide_framings
            .iter()
            .find(|(k, _)| *k == i)
            .map(|(_, f)| *f)
    }

    fn set_slide_framing(&mut self, i: usize, f: Option<Framing>) {
        self.s.slide_framings.retain(|(k, _)| *k != i);
        if let Some(f) = f.and_then(super::framing::keep) {
            self.s.slide_framings.push((i, f));
            self.s.slide_framings.sort_by_key(|(k, _)| *k);
        }
    }

    /// Cadrage envoyé à la sortie pour la diapositive `i` : le sien, complété par l'ajustement global.
    fn effective(&self, i: usize) -> Option<Framing> {
        let own = self.slide_framing(i);
        let geom = super::framing::combine(own, self.s.custom).unwrap_or_default();
        Some(Framing {
            fit: Some(own.and_then(|o| o.fit).unwrap_or(self.s.fit)),
            ..geom
        })
    }

    /// Cadrage changé : la diapositive à l'antenne le prend tout de suite.
    fn refresh_on_air(&self, out: &mut OutputLink) {
        if let Some(i) = self.on_air(out) {
            out.send(Command::SetFraming {
                framing: self.effective(i),
            });
        }
    }

    /// Choix du clic droit sur une vignette.
    fn apply_menu_pick(&mut self, out: &mut OutputLink) {
        match self.menu_pick.take() {
            Some((i, super::framing::Pick::Fit(fit))) => {
                let f = Framing {
                    fit,
                    ..self.slide_framing(i).unwrap_or_default()
                };
                self.set_slide_framing(i, Some(f));
                self.refresh_on_air(out);
            }
            Some((i, super::framing::Pick::Custom)) => self.slide_edit = Some(i),
            None => {}
        }
    }

    /// La dernière diapositive envoyée est-elle à l'écran ?
    fn on_air(&self, out: &OutputLink) -> Option<usize> {
        let (i, p) = self.shown.as_ref()?;
        (out.state.current.as_deref() == Some(&*p.to_string_lossy())).then_some(*i)
    }

    fn next(&mut self, out: &mut OutputLink) {
        let from = match self.on_air(out).or(self.shown.as_ref().map(|s| s.0)) {
            Some(i) => Some(i),
            // Rien encore à l'écran : on part de la sélection.
            None => {
                if self.selected < self.slides.len() {
                    self.go(self.selected, out);
                    return;
                }
                None
            }
        };
        if let Some(n) = self.next_visible(from) {
            self.go(n, out);
        } else if self.s.end_black && from.is_some_and(|i| i < self.end_index()) {
            self.go_end_black(out);
        }
    }

    /// NEXT, dans la colonne d'aperçu : la diapositive que « suivante » affichera (cadre vert).
    pub fn next_preview(&mut self, ui: &mut egui::Ui, img: egui::Vec2, out: &OutputLink) {
        let from = self.on_air(out).or(self.shown.as_ref().map(|s| s.0));
        let next = match from {
            None => (self.selected < self.slides.len()).then_some(self.selected),
            Some(_) => self.next_visible(from),
        };
        let end_black =
            next.is_none() && self.s.end_black && from.is_some_and(|i| i < self.end_index());
        super::preview::next_header(ui, next.map(|i| self.label(i)));
        let rect = super::preview::next_frame(ui, img);
        let note = match next {
            Some(i) => match self.thumbs.get(&i) {
                Some(t) => {
                    // Cadrée comme sur la sortie (taille, position, rognage, ajustement).
                    super::framing::paint_framed(
                        ui.painter(),
                        t,
                        rect,
                        t.size_vec2(),
                        self.effective(i).as_ref(),
                        self.s.fit,
                        0,
                    );
                    None
                }
                None => Some("…"),
            },
            None if end_black => Some(tr("■ Noir de fin", "■ End black")),
            None if self.slides.is_empty() => Some(tr("Aucune présentation", "No presentation")),
            None => Some(tr("Fin de la présentation", "End of the presentation")),
        };
        if let Some(n) = note {
            super::preview::note(ui, rect, n);
        }
    }

    fn prev(&mut self, out: &mut OutputLink) {
        if let Some((i, _)) = &self.shown {
            if let Some(p) = self.prev_visible(*i) {
                self.go(p, out);
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context, out: &mut OutputLink) {
        let Some(w) = &self.worker else { return };
        let done: Vec<Done> = w.rx.try_iter().collect();
        for d in done {
            match d {
                Done::Opened { gen, slides } if gen == self.gen => {
                    self.loading = false;
                    self.slides = slides;
                    self.selected = self.next_visible(None).unwrap_or(0);
                    self.apply_restore_page();
                    if self.slides.is_empty() {
                        self.error = Some(
                            tr(
                                "cette présentation ne contient aucune diapositive",
                                "this presentation has no slides",
                            )
                            .into(),
                        );
                    }
                    // Première diapositive prête tout de suite, puis les vignettes.
                    let size = Self::target(out);
                    let first = self.selected;
                    self.request(first, size, true);
                    if let Some(w) = &self.worker {
                        for i in 0..self.slides.len() {
                            w.push(
                                Job::Thumb {
                                    gen,
                                    index: i,
                                    w: self.thumb_px,
                                },
                                false,
                            );
                        }
                    }
                }
                Done::Failed { gen, message } if gen == self.gen => {
                    self.loading = false;
                    self.error = Some(message);
                }
                Done::Slide {
                    gen,
                    index,
                    w,
                    h,
                    path,
                } if gen == self.gen => {
                    self.rendered.insert((index, (w, h)), path.clone());
                    if self.want == Some(index) && Self::target(out) == (w, h) {
                        self.send(index, path, out);
                    }
                }
                Done::SlideFailed {
                    gen,
                    index,
                    message,
                } if gen == self.gen => {
                    if self.want == Some(index) {
                        self.want = None;
                    }
                    self.error = Some(trf!(
                        "diapositive {} : {message}",
                        "slide {}: {message}",
                        index + 1
                    ));
                }
                // Une vignette plus petite arrivée après une plus grande ne la remplace pas.
                Done::Thumb {
                    gen,
                    index,
                    w,
                    image,
                } if gen == self.gen && self.thumb_got.get(&index).is_none_or(|g| *g <= w) => {
                    let tex = ctx.load_texture(
                        format!("diapo-{gen}-{index}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.thumbs.insert(index, tex);
                    self.thumb_got.insert(index, w);
                }
                _ => {}
            }
        }
    }

    fn act(&mut self, a: Action, out: &mut OutputLink) {
        if self.slides.is_empty() {
            return;
        }
        match a {
            Action::Next => self.next(out),
            Action::Prev => self.prev(out),
            Action::First | Action::StartFirst => {
                if let Some(i) = self.next_visible(None) {
                    self.go(i, out);
                }
            }
            Action::Last => {
                if let Some(i) = self.prev_visible(self.slides.len()) {
                    self.go(i, out);
                }
            }
            Action::StartHere => {
                let i = self.selected;
                self.go(i, out);
            }
            Action::Black => self.toggle_black(out),
        }
    }

    /// Écran noir, ou retour à la diapositive si la sortie est déjà noire.
    fn toggle_black(&mut self, out: &mut OutputLink) {
        if self.on_air(out).is_some() {
            out.send(Command::Stop);
        } else if out.state.current.is_none() {
            if let Some((i, _)) = self.shown.clone() {
                self.go(i, out);
            }
        }
    }

    /// La présentation tient la sortie : diapositive à l'écran, ou noir après une diapositive.
    /// Sinon (vidéo du Lecteur à l'antenne…), seules F5 et Maj+F5 la reprennent.
    fn holds_output(&self, out: &OutputLink) -> bool {
        self.want.is_some()
            || self.on_air(out).is_some()
            || (self.shown.is_some() && out.state.current.is_none())
    }

    /// À appeler à chaque image, quel que soit l'onglet affiché, même fenêtre réduite : rendus
    /// terminés, touches de la télécommande reçues par la fenêtre de sortie.
    pub fn tick(&mut self, ctx: &egui::Context, out: &mut OutputLink) {
        if let Some(p) = self.reopen.take() {
            if p.is_file() {
                self.open(ctx, p);
            } else {
                // Introuvable : gardé dans le projet (bandeau « média introuvable », Relocaliser).
                self.close();
                self.error = Some(trf!(
                    "PDF du projet introuvable : {}",
                    "Project PDF not found: {}",
                    p.display()
                ));
                self.path = Some(p);
            }
        }
        self.poll(ctx, out);
        let keys = std::mem::take(&mut out.state.keys);
        let actions: Vec<Action> = keys
            .into_iter()
            .filter_map(|k| match k {
                RemoteKey::Next => Some(Action::Next),
                RemoteKey::Prev => Some(Action::Prev),
                RemoteKey::First => Some(Action::First),
                RemoteKey::Last => Some(Action::Last),
                RemoteKey::Black => Some(Action::Black),
                RemoteKey::StartFirst => Some(Action::StartFirst),
                RemoteKey::StartHere => Some(Action::StartHere),
                RemoteKey::Escape => {
                    out.send(Command::Stop);
                    None
                }
            })
            .collect();
        self.run_actions(actions, out);
    }

    /// Touches d'une télécommande reçues par la fenêtre de CueStar hors de l'onglet : seules
    /// celles que les autres onglets n'utilisent pas (les flèches et Espace restent au Lecteur
    /// et au Diaporama). Seulement fenêtre affichée : réduite, l'entrée est celle de la dernière image.
    pub fn keys(
        &mut self,
        ctx: &egui::Context,
        out: &mut OutputLink,
        typing: bool,
        tab_shown: bool,
    ) {
        let mut actions = Vec::new();
        if !tab_shown && !typing {
            ctx.input(|i| {
                if i.key_pressed(Key::PageDown) {
                    actions.push(Action::Next);
                }
                if i.key_pressed(Key::PageUp) {
                    actions.push(Action::Prev);
                }
                if i.key_pressed(Key::B)
                    || i.key_pressed(Key::Period)
                    || i.key_pressed(Key::W)
                    || i.key_pressed(Key::Comma)
                {
                    actions.push(Action::Black);
                }
                if i.key_pressed(Key::F5) {
                    actions.push(if i.modifiers.shift {
                        Action::StartHere
                    } else {
                        Action::StartFirst
                    });
                }
            });
        }
        self.run_actions(actions, out);
    }

    fn run_actions(&mut self, actions: Vec<Action>, out: &mut OutputLink) {
        for a in actions {
            let start = matches!(a, Action::StartFirst | Action::StartHere);
            if start || self.holds_output(out) {
                self.act(a, out);
            }
        }
    }

    /// Commande OSC « presentation/… » : comme les touches d'une télécommande de présentation
    /// (lancer reprend toujours la sortie ; les autres n'agissent que si la Présentation la tient).
    pub fn handle_osc(&mut self, cmd: &str, m: &crate::osc::Msg, out: &mut OutputLink) {
        let action = match cmd {
            "start" => Some(Action::StartFirst),
            "start_here" => Some(Action::StartHere),
            "next" => Some(Action::Next),
            "prev" => Some(Action::Prev),
            "first" => Some(Action::First),
            "last" => Some(Action::Last),
            "black" => Some(Action::Black),
            "stop" => {
                out.stop_if(Owner::Presentation);
                None
            }
            "goto" => {
                if let Some(i) = m.f64().filter(|v| *v >= 1.0).map(|v| v as usize - 1) {
                    self.go(i, out);
                }
                None
            }
            _ => None,
        };
        if let Some(a) = action {
            if matches!(a, Action::StartFirst | Action::StartHere) || self.holds_output(out) {
                self.act(a, out);
            }
        }
    }

    /// État publié par OSC : page à l'écran (à partir de 1, 0 : aucune) et nombre de pages.
    pub fn osc_state(&self, out: &OutputLink) -> (usize, usize) {
        (
            self.on_air(out)
                .filter(|i| *i < self.slides.len())
                .map_or(0, |i| i + 1),
            self.slides.len(),
        )
    }

    /// Page publiée par OSC que « suivante » affichera, comme l'aperçu NEXT (à partir de 1 ;
    /// 0 : noir de fin, fin de la présentation ou aucune présentation).
    pub fn osc_next(&self, out: &OutputLink) -> usize {
        let from = self.on_air(out).or(self.shown.as_ref().map(|s| s.0));
        let next = match from {
            None => (self.selected < self.slides.len()).then_some(self.selected),
            Some(_) => self.next_visible(from),
        };
        next.map_or(0, |i| i + 1)
    }

    /// Boîte de choix du PDF, ouverte sans bloquer la régie : sous Wayland, la boîte bloquante
    /// figeait la fenêtre, et un second clic sur « Choisir… » la plantait.
    fn pick_file(&mut self, ctx: &egui::Context) {
        self.dialogs.show(
            ctx,
            (),
            star_ui::dialogs::Kind::Open(star_ui::dialogs::Filter::new("PDF", PDF_EXT)),
        );
    }

    /// Zoom de la liste : vignettes plus nettes quand elles grandissent.
    fn set_thumb_width(&mut self, w: f32, ppp: f32) {
        self.thumb_w = w.clamp(THUMB_MIN, THUMB_MAX);
        let need = self.thumb_w * ppp;
        let px = THUMB_STEPS
            .iter()
            .copied()
            .find(|s| *s as f32 >= need * 0.9)
            .unwrap_or(THUMB_STEPS[THUMB_STEPS.len() - 1]);
        if px > self.thumb_px {
            self.thumb_px = px;
            if let Some(w) = &self.worker {
                for i in 0..self.slides.len() {
                    w.push(
                        Job::Thumb {
                            gen: self.gen,
                            index: i,
                            w: px,
                        },
                        false,
                    );
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, out: &mut OutputLink, typing: bool) {
        let ctx = ui.ctx().clone();
        self.framing_window(&ctx, out);
        self.slide_window(&ctx, out);
        if let Some(((), files)) = self.dialogs.take() {
            if let Some(p) = files.into_iter().next() {
                self.open_new(&ctx, p);
            }
        }
        // Un PDF glissé sur l'onglet est ouvert ; un PowerPoint est refusé avec un message.
        // Mode Show : les fichiers lâchés sur la fenêtre sont ignorés.
        let dropped: Vec<PathBuf> = if star_core::show::is_on() {
            Vec::new()
        } else {
            ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            })
        };
        // Les fichiers cachés (`._…` de macOS) et illisibles sont écartés.
        let dropped: Vec<PathBuf> = dropped
            .into_iter()
            .filter(|p| !super::media_editor::is_hidden(p) && super::media_editor::is_readable(p))
            .collect();
        if let Some(p) = dropped.iter().find(|p| is_deck_file(p)) {
            self.open_new(&ctx, p.clone());
        } else if dropped.iter().any(|p| is_powerpoint(p)) {
            self.error = Some(pptx_refused().into());
        }
        let on_air = self.on_air(out);
        let ready = !self.slides.is_empty();
        if !typing && ready {
            let actions = ui.input_mut(|i| {
                let mut a = Vec::new();
                if i.consume_key(egui::Modifiers::NONE, Key::Space)
                    || i.key_pressed(Key::ArrowRight)
                    || i.key_pressed(Key::ArrowDown)
                    || i.key_pressed(Key::PageDown)
                    || i.key_pressed(Key::Enter)
                {
                    a.push(Action::Next);
                }
                if i.key_pressed(Key::ArrowLeft)
                    || i.key_pressed(Key::ArrowUp)
                    || i.key_pressed(Key::PageUp)
                    || i.key_pressed(Key::Backspace)
                {
                    a.push(Action::Prev);
                }
                if i.key_pressed(Key::Home) {
                    a.push(Action::First);
                }
                if i.key_pressed(Key::End) {
                    a.push(Action::Last);
                }
                if i.key_pressed(Key::B)
                    || i.key_pressed(Key::Period)
                    || i.key_pressed(Key::W)
                    || i.key_pressed(Key::Comma)
                {
                    a.push(Action::Black);
                }
                if i.key_pressed(Key::F5) {
                    a.push(if i.modifiers.shift {
                        Action::StartHere
                    } else {
                        Action::StartFirst
                    });
                }
                a
            });
            for a in actions {
                self.act(a, out);
            }
        }

        // En cours.
        let width = ui.available_width().min(640.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(0x1c, 0x1c, 0x20))
            .corner_radius(4)
            .inner_margin(6)
            .show(ui, |ui| {
                ui.set_width(width - 12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.want.is_some() {
                            ui.label(
                                RichText::new(tr("PRÉPARATION…", "PREPARING…"))
                                    .strong()
                                    .small()
                                    .color(ACCENT),
                            );
                        }
                        let count = match (
                            on_air.or(self.shown.as_ref().map(|s| s.0)),
                            self.slides.len(),
                        ) {
                            (_, 0) => String::new(),
                            (Some(i), n) if i >= n => trf!("fin / {n}", "end / {n}"),
                            (Some(i), n) => format!("{} / {}", i + 1, n),
                            (None, n) => trf!("{n} diapositives", "{n} slides"),
                        };
                        ui.label(RichText::new(count).monospace().color(TEXT_DIM));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let (name, col) = match on_air {
                                Some(i) => (self.label(i), GO),
                                None if self.loading => (
                                    tr(
                                        "Ouverture de la présentation…",
                                        "Opening the presentation…",
                                    )
                                    .into(),
                                    TEXT_DIM,
                                ),
                                None if ready => (
                                    tr(
                                        "Présentation prête, pas à l'antenne",
                                        "Presentation ready, not on air",
                                    )
                                    .into(),
                                    TEXT_DIM,
                                ),
                                None => (
                                    tr("Aucune présentation", "No presentation").into(),
                                    TEXT_DIM,
                                ),
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(name).strong().size(15.0).color(col),
                                )
                                .truncate(),
                            );
                        });
                    });
                });
            });

        // Transport : précédente, lancer / suivante, noir, suivante.
        let (row, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
        let gap = 4.0;
        let side = 48.0f32.min(row.width() / 6.0);
        let go_w = row.width() - 3.0 * side - 3.0 * gap;
        let mut x = row.left();
        let mut cell = |w: f32| {
            let r = Rect::from_min_size(egui::pos2(x, row.top()), vec2(w, row.height()));
            x += w + gap;
            r
        };
        let (prev_r, go_r, stop_r, next_r) = (cell(side), cell(go_w), cell(side), cell(side));
        let fg = if ready { TEXT } else { TEXT_DIM };
        if transport_button(
            ui,
            prev_r,
            "pptx-prev",
            TransportIcon::Prev,
            None,
            PANEL_HI,
            fg,
        )
        .on_hover_text(tr("Diapositive précédente (←)", "Previous slide (←)"))
        .clicked()
            && ready
        {
            self.prev(out);
        }
        let go_label = if on_air.is_some() {
            tr("SUIVANTE", "NEXT")
        } else {
            tr("LANCER", "START")
        };
        let go = transport_button(
            ui,
            go_r,
            "pptx-go",
            TransportIcon::Play,
            Some(go_label),
            GO,
            Color32::from_rgb(0x0c, 0x1a, 0x0e),
        )
        .on_hover_text(if on_air.is_some() {
            tr("Diapositive suivante (Espace, →)", "Next slide (Space, →)")
        } else {
            tr(
                "Afficher la diapositive sélectionnée sur la sortie (Espace)",
                "Show the selected slide on the output (Space)",
            )
        });
        if pressed(ui, &go) && ready {
            if on_air.is_some() {
                self.next(out);
            } else {
                let i = self.selected;
                self.go(i, out);
            }
        }
        let stop = transport_button(
            ui,
            stop_r,
            "pptx-stop",
            TransportIcon::Stop,
            None,
            STOP.gamma_multiply(0.75),
            Color32::WHITE,
        )
        .on_hover_text(tr(
            "Noir (Échap, B ou point) : B ou point réaffiche la diapositive",
            "Black (Esc, B or period): B or period shows the slide again",
        ));
        if pressed(ui, &stop) {
            out.stop_if(Owner::Presentation);
        }
        if transport_button(
            ui,
            next_r,
            "pptx-next",
            TransportIcon::Next,
            None,
            PANEL_HI,
            fg,
        )
        .on_hover_text(tr("Diapositive suivante (→)", "Next slide (→)"))
        .clicked()
            && ready
        {
            self.next(out);
        }
        ui.add_space(10.0);

        // Fichier et réglages.
        egui::Frame::new().fill(PANEL).corner_radius(4).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new("pptx").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Fichier", "File"));
                ui.horizontal(|ui| {
                    // Mode Show : pas d'autre PDF.
                    if star_core::show::is_on() {
                        ui.disable();
                    }
                    let txt = self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "aucun".into());
                    ui.add(egui::Label::new(RichText::new(txt).color(if self.path.is_some() { TEXT } else { TEXT_DIM })).truncate());
                    let picking = self.dialogs.open.is_some();
                    if ui
                        .add_enabled(!picking, egui::Button::new(if picking { tr("Choix en cours…", "Choosing…") } else { tr("Choisir…", "Choose…") }))
                        .on_hover_text(tr("Ouvrir un PDF, ou le glisser ici", "Open a PDF, or drop it here"))
                        .clicked()
                    {
                        self.pick_file(&ctx);
                    }
                    if self.path.is_some() && ui.button(tr("Relire", "Reload")).on_hover_text(tr("Relit le fichier (après une modification du PDF)", "Reloads the file (after the PDF was changed)")).clicked() {
                        if let Some(p) = self.path.clone() {
                            self.open(&ctx, p);
                        }
                    }
                });
                ui.end_row();

                ui.label(tr("Aller à", "Go to"));
                ui.horizontal(|ui| {
                    let n = self.slides.len().max(1);
                    let mut num = self.selected.min(n - 1) + 1;
                    if ui.add_enabled(ready, egui::DragValue::new(&mut num).range(1..=n).speed(0.1)).changed() {
                        self.selected = num - 1;
                    }
                    ui.label(RichText::new(format!("/ {}", self.slides.len())).color(TEXT_DIM));
                    if ui.add_enabled(ready, egui::Button::new(tr("Afficher", "Show"))).on_hover_text(tr("Met cette diapositive à l'antenne (double-clic sur une vignette : pareil)", "Puts this slide on air (double-click on a thumbnail: same)")).clicked() {
                        let i = self.selected;
                        self.go(i, out);
                    }
                });
                ui.end_row();

                // Mode Show : « Aller à » reste, les réglages qui suivent sont verrouillés.
                if star_core::show::is_on() {
                    ui.disable();
                }
                ui.label("Transition").on_hover_text(tr("Passage d'une diapositive à la suivante", "From one slide to the next"));
                super::transition::picker(ui, "presentation", &mut self.s.transition, 5.0);
                ui.end_row();

                ui.label(tr("Fin", "End"));
                ui.checkbox(&mut self.s.end_black, tr("Image noire à la fin", "Black at the end"))
                    .on_hover_text(tr("Après la dernière diapositive, « suivante » passe au noir (avec la transition) ; « précédente » revient à la dernière", "After the last slide, “next” goes to black (with the transition); “previous” goes back to the last one"));
                ui.end_row();

                ui.label(tr("Ajustement", "Fit")).on_hover_text(tr("Cadrage de toutes les diapositives (clic droit sur une vignette : cadrage propre)", "Framing of every slide (right-click on a thumbnail: own framing)"));
                match super::framing::global_combo(ui, "pres-fit", self.s.fit, self.s.custom.as_ref()) {
                    Some(super::framing::Pick::Fit(Some(f))) => {
                        self.s.fit = f;
                        self.s.custom = None;
                        self.refresh_on_air(out);
                    }
                    Some(super::framing::Pick::Custom) => self.framing_open = true,
                    _ => {}
                }
                ui.end_row();
            });
            if let Some(e) = &self.error {
                ui.add_space(4.0);
                ui.label(RichText::new(e).color(STOP));
            }
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Une page du PDF = une diapositive. PowerPoint : exportez la présentation en PDF.", "One PDF page = one slide. PowerPoint: export the presentation to PDF.")).color(TEXT_DIM));
            ui.label(RichText::new(tr("Télécommande : Page suivante / précédente, B ou point pour le noir, F5 depuis le début, Maj+F5 depuis la sélection. Elle marche dans tous les onglets, et dans la fenêtre de sortie.", "Clicker: Page down / up, B or period for black, F5 from the start, Shift+F5 from the selection. It works in every tab, and in the output window.")).color(TEXT_DIM));
        });

        ui.add_space(10.0);
        let ppp = ctx.pixels_per_point();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(trf!("Diapositives ({})", "Slides ({})", self.slides.len())).strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut w = self.thumb_w;
                if ui
                    .small_button("+")
                    .on_hover_text(tr(
                        "Vignettes plus grandes (Ctrl + molette)",
                        "Larger thumbnails (Ctrl + wheel)",
                    ))
                    .clicked()
                {
                    w *= 1.25;
                }
                ui.add(
                    egui::Slider::new(&mut w, THUMB_MIN..=THUMB_MAX)
                        .show_value(false)
                        .logarithmic(true),
                )
                .on_hover_text(tr(
                    "Taille des vignettes (Ctrl + molette sur la liste)",
                    "Thumbnail size (Ctrl + wheel on the list)",
                ));
                if ui
                    .small_button("−")
                    .on_hover_text(tr(
                        "Vignettes plus petites (Ctrl + molette)",
                        "Smaller thumbnails (Ctrl + wheel)",
                    ))
                    .clicked()
                {
                    w /= 1.25;
                }
                ui.label(RichText::new(tr("Taille", "Size")).color(TEXT_DIM));
                if w != self.thumb_w {
                    self.set_thumb_width(w, ppp);
                }
            });
        });
        let frame = egui::Frame::new()
            .fill(SLOT_EMPTY)
            .corner_radius(4)
            .inner_margin(6)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                if self.slides.is_empty() {
                    ui.centered_and_justified(|ui| {
                        let msg = if self.loading {
                            tr("Ouverture…", "Opening…")
                        } else {
                            tr(
                                "Choisis un PDF, ou glisse-le ici",
                                "Choose a PDF, or drop it here",
                            )
                        };
                        ui.label(RichText::new(msg).color(TEXT_DIM));
                    });
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                            for i in 0..self.slides.len() {
                                if self.thumb_cell(ui, i, on_air) {
                                    self.go(i, out);
                                }
                            }
                        });
                    });
                self.apply_menu_pick(out);
            });
        // Ctrl + molette sur la liste : zoom des vignettes.
        if frame.response.contains_pointer() {
            let k = ctx.input(|i| {
                if i.modifiers.command {
                    i.zoom_delta()
                } else {
                    1.0
                }
            });
            if k != 1.0 {
                self.set_thumb_width(self.thumb_w * k, ppp);
            }
        }
    }

    fn label(&self, i: usize) -> String {
        if i == self.end_index() {
            return tr("Noir de fin", "End black").into();
        }
        match self.slides.get(i).and_then(|s| s.title.clone()) {
            Some(t) => format!("{} — {t}", i + 1),
            None => trf!("Diapositive {}", "Slide {}", i + 1),
        }
    }

    /// Une vignette ; vrai si elle doit passer à l'antenne (double-clic).
    fn thumb_cell(&mut self, ui: &mut egui::Ui, i: usize, on_air: Option<usize>) -> bool {
        let tw = self.thumb_w;
        let th = tw * 9.0 / 16.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(tw, th + 20.0), Sense::click());
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let p = ui.painter();
        let img_r = Rect::from_min_size(rect.min, vec2(tw, th));
        p.rect_filled(img_r, 3, Color32::BLACK);
        let hidden = self.slides[i].hidden;
        match self.thumbs.get(&i) {
            Some(tex) => {
                let [w, h] = tex.size();
                let s = (tw / w as f32).min(th / h as f32);
                let r = Rect::from_center_size(img_r.center(), vec2(w as f32 * s, h as f32 * s));
                let tint = if hidden {
                    Color32::from_gray(90)
                } else {
                    Color32::WHITE
                };
                p.image(
                    tex.id(),
                    r,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    tint,
                );
            }
            None => {
                p.text(
                    img_r.center(),
                    egui::Align2::CENTER_CENTER,
                    "…",
                    egui::FontId::proportional(18.0),
                    TEXT_DIM,
                );
            }
        }
        let (stroke, width) = if on_air == Some(i) {
            (GO, 3.0)
        } else if self.want == Some(i) {
            (ACCENT, 3.0)
        } else if self.selected == i {
            (EDIT, 2.0)
        } else if resp.hovered() {
            (BORDER, 1.0)
        } else {
            (Color32::TRANSPARENT, 0.0)
        };
        if width > 0.0 {
            p.rect_stroke(img_r, 3, Stroke::new(width, stroke), StrokeKind::Outside);
        }
        let own = self.slide_framing(i);
        if let Some(t) = own.as_ref().and_then(super::framing::short) {
            // Cadrage propre à la diapositive : rappelé sur la vignette.
            p.text(
                img_r.left_bottom() + vec2(5.0, -4.0),
                egui::Align2::LEFT_BOTTOM,
                t,
                egui::FontId::proportional(11.0),
                ACCENT,
            );
        }
        let caption = format!(
            "{}{}{}",
            i + 1,
            if hidden {
                tr(" (masquée)", " (hidden)")
            } else {
                ""
            },
            self.slides[i]
                .title
                .as_ref()
                .map(|t| format!(" · {t}"))
                .unwrap_or_default()
        );
        let col = if on_air == Some(i) {
            GO
        } else if hidden {
            TEXT_DIM
        } else {
            TEXT
        };
        let galley = ui
            .painter()
            .layout(caption, egui::FontId::proportional(12.0), col, tw);
        let clip = Rect::from_min_size(
            egui::pos2(rect.left(), img_r.bottom() + 3.0),
            vec2(tw, 16.0),
        );
        ui.painter()
            .with_clip_rect(clip)
            .galley(clip.min, galley, col);
        let resp = resp.on_hover_text(tr(
            "Clic : sélectionner · double-clic : afficher sur la sortie · clic droit : cadrage",
            "Click: select · double-click: show on the output · right-click: framing",
        ));
        if resp.clicked() {
            self.selected = i;
        }
        let (cur, fit) = (own.and_then(|o| o.fit), self.s.fit);
        if star_core::show::is_on() {
            return resp.double_clicked();
        }
        resp.context_menu(|ui| {
            if let Some(pick) =
                super::framing::item_menu(ui, cur, tr("la présentation", "the presentation"), fit)
            {
                self.menu_pick = Some((i, pick));
            }
        });
        resp.double_clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nouveau_projet_ferme_le_pdf_et_abandonne_la_reouverture() {
        let mut p = Presentation::default();
        p.path = Some(PathBuf::from("a.pdf"));
        p.slides = vec![];
        p.load_data(&PresentationData::default());
        assert!(p.path.is_none(), "path restée: {:?}", p.path);
        assert!(p.reopen.is_none(), "reopen restée: {:?}", p.reopen);
        assert!(
            p.to_data().pdf.is_none(),
            "to_data garde: {:?}",
            p.to_data().pdf
        );
        // PDF en attente de réouverture (path vide, reopen plein)
        let mut q = Presentation::default();
        q.reopen = Some(PathBuf::from("b.pdf"));
        q.load_data(&PresentationData::default());
        assert!(
            q.reopen.is_none(),
            "reopen en attente non effacée: {:?}",
            q.reopen
        );
    }

    use std::time::{Duration, Instant};

    fn wait(w: &Worker, mut f: impl FnMut(Done) -> bool) {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(60) {
            if let Ok(d) = w.rx.recv_timeout(Duration::from_millis(100)) {
                if f(d) {
                    return;
                }
            }
        }
        panic!("le rendu n'a pas répondu");
    }

    #[test]
    fn worker_opens_a_pdf_one_slide_per_page() {
        let path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../crates/star-pdf/tests/fixtures/demo.pdf"
        ));
        let w = Worker::start(egui::Context::default());
        w.push(Job::Open { gen: 1, path }, true);
        let mut count = 0;
        wait(&w, |d| match d {
            Done::Opened { slides, .. } => {
                count = slides.len();
                assert!(slides.iter().all(|s| !s.hidden && s.title.is_none()));
                true
            }
            Done::Failed { message, .. } => panic!("{message}"),
            _ => false,
        });
        assert!(count >= 8, "{count} pages");
        w.push(
            Job::Thumb {
                gen: 1,
                index: 0,
                w: 640,
            },
            false,
        );
        wait(&w, |d| {
            matches!(
                d,
                Done::Thumb {
                    index: 0,
                    w: 640,
                    ..
                }
            )
        });
        w.push(
            Job::Slide {
                gen: 1,
                index: 1,
                w: 1280,
                h: 720,
            },
            true,
        );
        wait(&w, |d| match d {
            Done::Slide { path, .. } => {
                let img = image::open(&path).unwrap();
                assert!(
                    img.height() == 720 && img.width().abs_diff(1280) <= 1,
                    "{}x{}",
                    img.width(),
                    img.height()
                );
                true
            }
            Done::SlideFailed { message, .. } => panic!("{message}"),
            _ => false,
        });
    }

    #[test]
    fn deck_files_are_recognised() {
        assert!(!is_deck_file(Path::new("a.PPTX")));
        assert!(is_powerpoint(Path::new("a.PPTX")));
        assert!(is_deck_file(Path::new("b.PDF")));
        assert!(!is_deck_file(Path::new("c.mp4")));
        assert!(Deck::open(Path::new("x.pptx")).is_err_and(|e| e.contains("PDF")));
    }
}
