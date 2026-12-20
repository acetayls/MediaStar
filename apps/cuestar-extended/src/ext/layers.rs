//! Couches d'habillage (image, texte, timer) posées par-dessus l'image, et timers.
//!
//! Chaque couche a une **destination** : l'écran public, l'écran de retour (moniteur de
//! l'opérateur ou de l'intervenant), ou les deux. Le même `Runtime` vit dans la régie (qui
//! dessine le retour) et dans le moteur de sortie (qui dessine le public) : les deux reçoivent les
//! mêmes commandes [`Cmd`] et restent d'accord, sans rien se renvoyer.
//!
//! `compose` rend une image BGRA à alpha prémultiplié, de la taille de l'écran visé.

use serde::{Deserialize, Serialize};
use star_text::image::{self, RgbaImage};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dest {
    /// Écran public seulement.
    #[default]
    Public,
    /// Écran de retour seulement.
    Return,
    Both,
}

impl Dest {
    /// Cette destination concerne-t-elle l'écran `screen` (Public ou Return) ?
    pub fn includes(self, screen: Dest) -> bool {
        self == Dest::Both || self == screen
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LayerKind {
    /// Image (PNG avec transparence, JPEG…), posée sans déformation dans son cadre.
    Image { path: PathBuf },
    Text { text: String, style: star_text::TextStyle },
    /// Affiche le timer n° `timer` de la liste.
    Timer { timer: usize, style: star_text::TextStyle },
}

impl Default for LayerKind {
    fn default() -> Self {
        LayerKind::Text { text: String::new(), style: transparent_style() }
    }
}

/// Style de texte sur fond transparent, pour les couches.
pub fn transparent_style() -> star_text::TextStyle {
    star_text::TextStyle {
        size: 60.0,
        background: [0, 0, 0, 0],
        outline: 4.0,
        ..Default::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerDef {
    pub name: String,
    pub kind: LayerKind,
    pub dest: Dest,
    /// Cadre : x, y, largeur, hauteur, en fraction de l'écran (0 à 1).
    pub rect: [f32; 4],
    pub opacity: f32,
    /// Durée du fondu d'apparition et de disparition quand une commande n'en donne pas.
    pub fade: f32,
    /// Posée dès l'ouverture du projet.
    pub shown: bool,
}

impl Default for LayerDef {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: LayerKind::default(),
            dest: Dest::Public,
            rect: [0.0, 0.0, 1.0, 1.0],
            opacity: 1.0,
            fade: 0.5,
            shown: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimerMode {
    /// Compte à rebours depuis `secs`.
    #[default]
    Down,
    /// Chronomètre depuis `secs`.
    Up,
    /// Heure de la journée.
    Clock,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerDef {
    pub name: String,
    pub mode: TimerMode,
    /// Durée de départ d'un compte à rebours, ou valeur de départ d'un chronomètre.
    pub secs: f32,
    /// Compte à rebours : le texte passe au rouge à partir de ce nombre de secondes (0 : jamais).
    pub warn_secs: f32,
    /// Lancer le GO (cue en attente) quand le compte à rebours arrive à zéro.
    pub go_at_zero: bool,
}

impl Default for TimerDef {
    fn default() -> Self {
        Self {
            name: String::new(),
            mode: TimerMode::Down,
            secs: 300.0,
            warn_secs: 30.0,
            go_at_zero: false,
        }
    }
}

/// Couches et timers du projet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtProject {
    pub layers: Vec<LayerDef>,
    pub timers: Vec<TimerDef>,
}

impl ExtProject {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TimerOp {
    /// Part de la valeur courante (reprend après un arrêt).
    Start,
    Stop,
    /// Revient à la valeur de départ, arrêté.
    Reset,
    /// Fixe la valeur courante (secondes restantes ou écoulées).
    Set(f32),
}

/// Commande envoyée au moteur de sortie et appliquée aussi dans la régie.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Cmd {
    /// Remplace les définitions (le projet a changé, ou le moteur vient de démarrer).
    Setup(ExtProject),
    Show { layer: usize, fade: Option<f32> },
    Hide { layer: usize, fade: Option<f32> },
    Timer { timer: usize, op: TimerOp },
}

#[derive(Clone, Copy, Debug)]
struct Anim {
    from: f32,
    to: f32,
    start: Instant,
    secs: f32,
}

impl Anim {
    fn at(&self, now: Instant) -> f32 {
        if self.secs <= 0.0 {
            return self.to;
        }
        let k = (now.saturating_duration_since(self.start).as_secs_f32() / self.secs).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * k
    }

    fn done(&self, now: Instant) -> bool {
        self.secs <= 0.0 || now.saturating_duration_since(self.start).as_secs_f32() >= self.secs
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct TimerRt {
    running: bool,
    /// Valeur (secondes) au moment `since`.
    base: f64,
    since: Option<Instant>,
    /// Le zéro a déjà été signalé depuis le dernier départ.
    zero_sent: bool,
}

/// Image dessinée d'une couche, gardée tant que ce qu'elle montre ne change pas.
struct Drawn {
    key: String,
    img: RgbaImage,
}

#[derive(Default)]
pub struct Runtime {
    project: ExtProject,
    alpha: Vec<Anim>,
    timers: Vec<TimerRt>,
    cache: HashMap<usize, Drawn>,
    /// Signature du dernier rendu, par écran (public, retour).
    last: HashMap<u8, String>,
}

fn dest_id(d: Dest) -> u8 {
    match d {
        Dest::Public => 0,
        _ => 1,
    }
}

impl Runtime {
    pub fn project(&self) -> &ExtProject {
        &self.project
    }

    pub fn apply(&mut self, cmd: &Cmd, now: Instant) {
        match cmd {
            Cmd::Setup(p) => {
                // Même définition : rien ne bouge (ni fondu, ni timer en marche).
                if *p == self.project && self.alpha.len() == p.layers.len() {
                    return;
                }
                let old_layers = std::mem::take(&mut self.project.layers);
                let old_alpha = std::mem::take(&mut self.alpha);
                self.alpha = p
                    .layers
                    .iter()
                    .enumerate()
                    .map(|(i, l)| {
                        // Une couche qui n'a pas changé garde son état.
                        match (old_layers.get(i), old_alpha.get(i)) {
                            (Some(o), Some(a)) if o == l => *a,
                            _ => Anim {
                                from: l.shown as u8 as f32,
                                to: l.shown as u8 as f32,
                                start: now,
                                secs: 0.0,
                            },
                        }
                    })
                    .collect();
                let old_timers = std::mem::take(&mut self.project.timers);
                let old_rt = std::mem::take(&mut self.timers);
                self.timers = p
                    .timers
                    .iter()
                    .enumerate()
                    .map(|(i, t)| match (old_timers.get(i), old_rt.get(i)) {
                        (Some(o), Some(rt)) if o == t => *rt,
                        _ => TimerRt { base: t.secs as f64, ..Default::default() },
                    })
                    .collect();
                self.project = p.clone();
                self.cache.clear();
                self.last.clear();
            }
            Cmd::Show { layer, fade } => self.fade_to(*layer, 1.0, *fade, now),
            Cmd::Hide { layer, fade } => self.fade_to(*layer, 0.0, *fade, now),
            Cmd::Timer { timer, op } => {
                let Some(def) = self.project.timers.get(*timer).cloned() else { return };
                let Some(t) = self.timers.get_mut(*timer) else { return };
                match op {
                    TimerOp::Start => {
                        if !t.running {
                            if def.mode == TimerMode::Down && t.base <= 0.0 {
                                t.base = def.secs as f64;
                            }
                            t.running = true;
                            t.since = Some(now);
                            t.zero_sent = false;
                        }
                    }
                    TimerOp::Stop => {
                        t.base = value_of(&def, t, now);
                        t.running = false;
                        t.since = None;
                    }
                    TimerOp::Reset => *t = TimerRt { base: def.secs as f64, ..Default::default() },
                    TimerOp::Set(v) => {
                        t.base = *v as f64;
                        if t.running {
                            t.since = Some(now);
                        }
                        t.zero_sent = false;
                    }
                }
            }
        }
    }

    fn fade_to(&mut self, layer: usize, to: f32, fade: Option<f32>, now: Instant) {
        let (Some(def), Some(a)) = (self.project.layers.get(layer), self.alpha.get_mut(layer)) else {
            return;
        };
        let secs = fade.unwrap_or(def.fade).max(0.0);
        *a = Anim { from: a.at(now), to, start: now, secs };
    }

    /// Valeur du timer (secondes) : reste d'un compte à rebours, temps écoulé d'un chronomètre,
    /// heure du jour pour l'horloge.
    pub fn timer_value(&self, i: usize, now: Instant) -> Option<f64> {
        let def = self.project.timers.get(i)?;
        let t = self.timers.get(i)?;
        Some(value_of(def, t, now))
    }

    pub fn timer_running(&self, i: usize) -> bool {
        self.timers.get(i).is_some_and(|t| t.running)
    }

    /// Couche posée (ou en train de l'être) ?
    pub fn layer_shown(&self, i: usize) -> bool {
        self.alpha.get(i).is_some_and(|a| a.to > 0.5)
    }

    /// Timers dont le compte à rebours vient d'arriver à zéro (une seule fois par départ).
    pub fn zero_reached(&mut self, now: Instant) -> Vec<usize> {
        let mut out = Vec::new();
        for (i, def) in self.project.timers.iter().enumerate() {
            let Some(t) = self.timers.get_mut(i) else { continue };
            if def.mode == TimerMode::Down && t.running && !t.zero_sent && value_of(def, t, now) <= 0.0 {
                t.zero_sent = true;
                t.running = false;
                t.base = 0.0;
                t.since = None;
                out.push(i);
            }
        }
        out
    }

    /// Commandes qui refont cet état dans un moteur neuf (sortie relancée).
    pub fn rebuild_cmds(&self, now: Instant) -> Vec<Cmd> {
        let mut v = vec![Cmd::Setup(self.project.clone())];
        for (i, a) in self.alpha.iter().enumerate() {
            let shown = a.to > 0.5;
            if shown != self.project.layers[i].shown {
                v.push(if shown {
                    Cmd::Show { layer: i, fade: Some(0.0) }
                } else {
                    Cmd::Hide { layer: i, fade: Some(0.0) }
                });
            }
        }
        for (i, t) in self.timers.iter().enumerate() {
            let def = &self.project.timers[i];
            if def.mode == TimerMode::Clock {
                continue;
            }
            v.push(Cmd::Timer { timer: i, op: TimerOp::Set(value_of(def, t, now) as f32) });
            if t.running {
                v.push(Cmd::Timer { timer: i, op: TimerOp::Start });
            }
        }
        v
    }

    /// Quelque chose bouge : un fondu en cours, ou un timer affiché (le moteur se réveille).
    pub fn animating(&self, now: Instant) -> bool {
        self.alpha.iter().any(|a| !a.done(now))
            || self.project.layers.iter().enumerate().any(|(i, l)| {
                matches!(l.kind, LayerKind::Timer { .. }) && self.alpha.get(i).is_some_and(|a| a.to > 0.0 || a.from > 0.0)
            })
    }

    /// Rend les couches de l'écran `screen` en BGRA prémultiplié `w` × `h`.
    ///
    /// - `None` : rien n'a changé depuis le dernier rendu pour cet écran ;
    /// - `Some(None)` : plus rien à montrer, l'écran doit être vidé ;
    /// - `Some(Some((w, h, pixels)))` : la nouvelle image.
    pub fn compose(&mut self, screen: Dest, w: u32, h: u32, now: Instant) -> Option<Option<(u32, u32, Vec<u8>)>> {
        let (w, h) = (w.max(1), h.max(1));
        let visible: Vec<(usize, f32)> = self
            .project
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.dest.includes(screen))
            .filter_map(|(i, l)| {
                let a = self.alpha.get(i)?.at(now) * l.opacity.clamp(0.0, 1.0);
                (a > 0.002).then_some((i, a))
            })
            .collect();
        // Signature de ce qui serait dessiné : couches, opacités (arrondies), texte du timer.
        let mut sig = format!("{w}x{h}");
        for (i, a) in &visible {
            sig.push_str(&format!("|{i}:{:.3}:{}", a, self.content_key(*i, now)));
        }
        let id = dest_id(screen);
        // Premier rendu sans rien à montrer : l'écran est déjà vide, il n'y a rien à envoyer.
        let first_empty = !self.last.contains_key(&id) && visible.is_empty();
        if self.last.get(&id) == Some(&sig) {
            return None;
        }
        self.last.insert(id, sig);
        if visible.is_empty() {
            return if first_empty { None } else { Some(None) };
        }
        let mut canvas = vec![0u8; (w * h * 4) as usize];
        for (i, a) in visible {
            self.draw_layer(i, a, w, h, now, &mut canvas);
        }
        Some(Some((w, h, canvas)))
    }

    /// Ce que la couche montre en ce moment (change quand son image doit être refaite).
    fn content_key(&self, i: usize, now: Instant) -> String {
        match &self.project.layers[i].kind {
            LayerKind::Image { path } => format!("img:{}", path.display()),
            LayerKind::Text { text, .. } => format!("txt:{text}"),
            LayerKind::Timer { timer, .. } => {
                let (s, warn) = self.timer_text(*timer, now);
                format!("tmr:{s}:{warn}")
            }
        }
    }

    /// Texte du timer et « il faut avertir » (compte à rebours sous le seuil).
    fn timer_text(&self, timer: usize, now: Instant) -> (String, bool) {
        let (Some(def), Some(v)) = (self.project.timers.get(timer), self.timer_value(timer, now)) else {
            return ("--:--".into(), false);
        };
        let warn = def.mode == TimerMode::Down && def.warn_secs > 0.0 && v <= def.warn_secs as f64;
        (format_timer(def.mode, v), warn)
    }

    fn draw_layer(&mut self, i: usize, alpha: f32, w: u32, h: u32, now: Instant, canvas: &mut [u8]) {
        let def = self.project.layers[i].clone();
        let rx = (def.rect[0].clamp(0.0, 1.0) * w as f32).round() as i64;
        let ry = (def.rect[1].clamp(0.0, 1.0) * h as f32).round() as i64;
        let rw = ((def.rect[2].clamp(0.0, 1.0) * w as f32).round() as u32).max(1);
        let rh = ((def.rect[3].clamp(0.0, 1.0) * h as f32).round() as u32).max(1);
        let key = format!("{}:{rw}x{rh}", self.content_key(i, now));
        if self.cache.get(&i).map(|d| d.key != key).unwrap_or(true) {
            let img = match &def.kind {
                LayerKind::Image { path } => load_fit(path, rw, rh),
                LayerKind::Text { text, style } => star_text::render(text, style, None, rw, rh),
                LayerKind::Timer { timer, style } => {
                    let (s, warn) = self.timer_text(*timer, now);
                    let mut st = style.clone();
                    if warn {
                        st.color = [255, 64, 64, 255];
                    }
                    star_text::render(&s, &st, None, rw, rh)
                }
            };
            self.cache.insert(i, Drawn { key, img });
        }
        let Some(d) = self.cache.get(&i) else { return };
        blend(canvas, w, h, &d.img, rx, ry, alpha);
    }
}

fn value_of(def: &TimerDef, t: &TimerRt, now: Instant) -> f64 {
    let elapsed = match (t.running, t.since) {
        (true, Some(s)) => now.saturating_duration_since(s).as_secs_f64(),
        _ => 0.0,
    };
    match def.mode {
        TimerMode::Clock => seconds_of_day(),
        TimerMode::Down => (t.base - elapsed).max(0.0),
        TimerMode::Up => t.base + elapsed,
    }
}

/// Secondes écoulées depuis minuit, heure locale.
fn seconds_of_day() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    (now + local_offset_secs()).rem_euclid(86_400.0)
}

/// Décalage de l'heure locale par rapport à UTC (secondes), donné par le système.
fn local_offset_secs() -> f64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Tzi {
            bias: i32,
            std_name: [u16; 32],
            std_date: [u16; 8],
            std_bias: i32,
            dst_name: [u16; 32],
            dst_date: [u16; 8],
            dst_bias: i32,
        }
        extern "system" {
            fn GetTimeZoneInformation(p: *mut Tzi) -> u32;
        }
        let mut z = std::mem::MaybeUninit::<Tzi>::zeroed();
        let r = unsafe { GetTimeZoneInformation(z.as_mut_ptr()) };
        let z = unsafe { z.assume_init() };
        let extra = if r == 2 { z.dst_bias } else { z.std_bias };
        // `bias` est en minutes : UTC = heure locale + bias.
        -((z.bias + extra) as f64) * 60.0
    }
    #[cfg(not(windows))]
    {
        #[repr(C)]
        struct Tm {
            sec: i32,
            min: i32,
            hour: i32,
            mday: i32,
            mon: i32,
            year: i32,
            wday: i32,
            yday: i32,
            isdst: i32,
            gmtoff: i64,
            zone: *const std::ffi::c_char,
        }
        extern "C" {
            fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
        }
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
        unsafe {
            if localtime_r(&t, tm.as_mut_ptr()).is_null() {
                return 0.0;
            }
            tm.assume_init().gmtoff as f64
        }
    }
}

/// « mm:ss », « h:mm:ss » dès une heure, « HH:MM:SS » pour l'horloge. Un compte à rebours
/// affiche le plafond de ses secondes (00:01 jusqu'à zéro), un chronomètre le plancher.
pub fn format_timer(mode: TimerMode, v: f64) -> String {
    let secs = match mode {
        TimerMode::Down => v.max(0.0).ceil() as u64,
        TimerMode::Up | TimerMode::Clock => v.max(0.0).floor() as u64,
    };
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if mode == TimerMode::Clock {
        format!("{:02}:{m:02}:{s:02}", h % 24)
    } else if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Image du disque réduite pour tenir dans `w` × `h` (sans déformation), centrée sur une image
/// transparente de cette taille.
fn load_fit(path: &std::path::Path, w: u32, h: u32) -> RgbaImage {
    let mut out = RgbaImage::new(w, h);
    let Ok(img) = image::open(path) else { return out };
    let img = img.to_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return out;
    }
    let k = (w as f32 / img.width() as f32).min(h as f32 / img.height() as f32);
    let nw = ((img.width() as f32 * k).round() as u32).clamp(1, w);
    let nh = ((img.height() as f32 * k).round() as u32).clamp(1, h);
    let scaled = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Lanczos3);
    image::imageops::overlay(&mut out, &scaled, ((w - nw) / 2) as i64, ((h - nh) / 2) as i64);
    out
}

/// Pose `src` (RGBA droit) sur `canvas` (BGRA prémultiplié) en (x, y), avec l'opacité `alpha`.
fn blend(canvas: &mut [u8], cw: u32, ch: u32, src: &RgbaImage, x: i64, y: i64, alpha: f32) {
    for sy in 0..src.height() as i64 {
        let dy = y + sy;
        if dy < 0 || dy >= ch as i64 {
            continue;
        }
        for sx in 0..src.width() as i64 {
            let dx = x + sx;
            if dx < 0 || dx >= cw as i64 {
                continue;
            }
            let p = src.get_pixel(sx as u32, sy as u32).0;
            let a = p[3] as f32 / 255.0 * alpha;
            if a <= 0.0 {
                continue;
            }
            let o = ((dy as u32 * cw + dx as u32) * 4) as usize;
            let inv = 1.0 - a;
            let (r, g, b) = (p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a);
            canvas[o] = (b + canvas[o] as f32 * inv).round().min(255.0) as u8;
            canvas[o + 1] = (g + canvas[o + 1] as f32 * inv).round().min(255.0) as u8;
            canvas[o + 2] = (r + canvas[o + 2] as f32 * inv).round().min(255.0) as u8;
            canvas[o + 3] = (a * 255.0 + canvas[o + 3] as f32 * inv).round().min(255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn project() -> ExtProject {
        ExtProject {
            layers: vec![
                LayerDef { name: "logo".into(), dest: Dest::Public, rect: [0.0, 0.0, 0.5, 0.5], ..Default::default() },
                LayerDef { name: "retour".into(), dest: Dest::Return, rect: [0.5, 0.5, 0.5, 0.5], ..Default::default() },
                LayerDef { name: "les deux".into(), dest: Dest::Both, rect: [0.0, 0.5, 0.5, 0.5], ..Default::default() },
            ],
            timers: vec![TimerDef { name: "t".into(), mode: TimerMode::Down, secs: 10.0, warn_secs: 3.0, go_at_zero: true }],
        }
    }

    fn red_square(dir: &std::path::Path) -> PathBuf {
        let p = dir.join("rouge.png");
        RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255])).save(&p).unwrap();
        p
    }

    #[test]
    fn destination() {
        assert!(Dest::Both.includes(Dest::Public) && Dest::Both.includes(Dest::Return));
        assert!(Dest::Public.includes(Dest::Public) && !Dest::Public.includes(Dest::Return));
        assert!(Dest::Return.includes(Dest::Return) && !Dest::Return.includes(Dest::Public));
    }

    #[test]
    fn formats_de_timer() {
        assert_eq!(format_timer(TimerMode::Down, 65.0), "01:05");
        assert_eq!(format_timer(TimerMode::Down, 0.2), "00:01");
        assert_eq!(format_timer(TimerMode::Down, 0.0), "00:00");
        assert_eq!(format_timer(TimerMode::Up, 3725.9), "1:02:05");
        assert_eq!(format_timer(TimerMode::Clock, 3661.0), "01:01:01");
    }

    #[test]
    fn timer_compte_a_rebours_et_zero() {
        let t0 = Instant::now();
        let mut rt = Runtime::default();
        rt.apply(&Cmd::Setup(project()), t0);
        assert_eq!(rt.timer_value(0, t0), Some(10.0));
        rt.apply(&Cmd::Timer { timer: 0, op: TimerOp::Start }, t0);
        let t4 = t0 + Duration::from_secs(4);
        assert!((rt.timer_value(0, t4).unwrap() - 6.0).abs() < 1e-6);
        // Arrêt : la valeur se fige.
        rt.apply(&Cmd::Timer { timer: 0, op: TimerOp::Stop }, t4);
        assert!((rt.timer_value(0, t4 + Duration::from_secs(9)).unwrap() - 6.0).abs() < 1e-6);
        // Reprise puis zéro : signalé une seule fois.
        rt.apply(&Cmd::Timer { timer: 0, op: TimerOp::Start }, t4);
        assert!(rt.zero_reached(t4 + Duration::from_secs(5)).is_empty());
        assert_eq!(rt.zero_reached(t4 + Duration::from_secs(7)), vec![0]);
        assert!(rt.zero_reached(t4 + Duration::from_secs(8)).is_empty());
        // Remise à zéro : revient à 10 s, arrêté.
        rt.apply(&Cmd::Timer { timer: 0, op: TimerOp::Reset }, t4);
        assert_eq!(rt.timer_value(0, t4), Some(10.0));
        assert!(!rt.timer_running(0));
    }

    #[test]
    fn fondu_et_destinations_a_l_ecran() {
        let dir = std::env::temp_dir().join(format!("ext-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = project();
        p.layers[0].kind = LayerKind::Image { path: red_square(&dir) };
        p.layers[1].kind = LayerKind::Image { path: red_square(&dir) };
        let t0 = Instant::now();
        let mut rt = Runtime::default();
        rt.apply(&Cmd::Setup(p), t0);
        // Rien de posé : rien à envoyer (l'écran est déjà vide).
        assert!(rt.compose(Dest::Public, 100, 100, t0).is_none());
        // Logo public, fondu d'une seconde : à mi-chemin, ~50 % de rouge prémultiplié.
        rt.apply(&Cmd::Show { layer: 0, fade: Some(1.0) }, t0);
        let half = t0 + Duration::from_millis(500);
        let (w, h, img) = rt.compose(Dest::Public, 100, 100, half).unwrap().unwrap();
        assert_eq!((w, h), (100, 100));
        let px = |img: &[u8], x: u32, y: u32| img[((y * 100 + x) * 4) as usize..((y * 100 + x) * 4 + 4) as usize].to_vec();
        // Cadre (0,0)-(50,50) : le carré est réduit pour tenir, centré : le centre est rouge à 50 %.
        let c = px(&img, 25, 25);
        assert!((c[2] as i32 - 127).abs() <= 3 && c[1] == 0 && c[0] == 0, "{c:?}");
        assert!((c[3] as i32 - 127).abs() <= 3, "{c:?}");
        // Hors cadre : transparent.
        assert_eq!(px(&img, 80, 80), vec![0, 0, 0, 0]);
        let _ = h;
        // Le logo public n'apparaît pas sur le retour (rien posé là-bas).
        assert!(rt.compose(Dest::Return, 100, 100, half).is_none());
        rt.apply(&Cmd::Show { layer: 1, fade: Some(0.0) }, half);
        let (_, _, ret) = rt.compose(Dest::Return, 100, 100, half).unwrap().unwrap();
        let r = px(&ret, 75, 75);
        assert_eq!((r[2], r[3]), (255, 255), "{r:?}");
        assert_eq!(px(&ret, 25, 25), vec![0, 0, 0, 0], "le logo public est absent du retour");
        // Et inversement : la couche « retour » n'est pas sur le public.
        let (_, _, pubimg) = rt.compose(Dest::Public, 100, 100, half + Duration::from_millis(1)).unwrap().unwrap();
        assert_eq!(px(&pubimg, 75, 75), vec![0, 0, 0, 0]);
        // Masquer sans fondu : le public doit être vidé.
        rt.apply(&Cmd::Hide { layer: 0, fade: Some(0.0) }, half);
        assert_eq!(rt.compose(Dest::Public, 100, 100, half).map(|o| o.is_none()), Some(true));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn timer_affiche_en_couche_et_rougit() {
        let mut p = project();
        p.layers[0].kind = LayerKind::Timer { timer: 0, style: transparent_style() };
        p.layers[0].rect = [0.0, 0.0, 1.0, 1.0];
        p.layers[0].shown = true;
        let t0 = Instant::now();
        let mut rt = Runtime::default();
        rt.apply(&Cmd::Setup(p), t0);
        rt.apply(&Cmd::Timer { timer: 0, op: TimerOp::Start }, t0);
        let some = |rt: &mut Runtime, t| rt.compose(Dest::Public, 320, 180, t).and_then(|o| o).map(|(_, _, i)| i);
        let a = some(&mut rt, t0).expect("timer dessiné");
        assert!(a.chunks(4).any(|p| p[3] > 0));
        // Même seconde : rien de neuf à envoyer.
        assert!(rt.compose(Dest::Public, 320, 180, t0 + Duration::from_millis(100)).is_none());
        // Une seconde plus tard le texte change.
        assert!(rt.compose(Dest::Public, 320, 180, t0 + Duration::from_millis(1100)).is_some());
        // Sous le seuil d'alerte : du rouge (r >> b) et plus de blanc.
        let late = t0 + Duration::from_secs(8);
        let img = some(&mut rt, late).expect("timer dessiné");
        let reds = img.chunks(4).filter(|p| p[3] > 200 && p[2] > 200 && p[0] < 120).count();
        let whites = img.chunks(4).filter(|p| p[3] > 200 && p[0] > 200 && p[1] > 200 && p[2] > 200).count();
        assert!(reds > 50 && whites == 0, "rouge {reds} blanc {whites}");
    }

    #[test]
    fn reconstruire_l_etat_pour_un_moteur_neuf() {
        let t0 = Instant::now();
        let mut rt = Runtime::default();
        rt.apply(&Cmd::Setup(project()), t0);
        rt.apply(&Cmd::Show { layer: 2, fade: Some(0.0) }, t0);
        rt.apply(&Cmd::Timer { timer: 0, op: TimerOp::Start }, t0);
        let t3 = t0 + Duration::from_secs(3);
        let cmds = rt.rebuild_cmds(t3);
        let mut fresh = Runtime::default();
        for c in &cmds {
            fresh.apply(c, t3);
        }
        assert!(fresh.layer_shown(2) && !fresh.layer_shown(0));
        assert!(fresh.timer_running(0));
        assert!((fresh.timer_value(0, t3).unwrap() - 7.0).abs() < 0.01);
    }

    #[test]
    fn setup_identique_ne_remet_rien_a_zero() {
        let t0 = Instant::now();
        let mut rt = Runtime::default();
        rt.apply(&Cmd::Setup(project()), t0);
        rt.apply(&Cmd::Timer { timer: 0, op: TimerOp::Start }, t0);
        rt.apply(&Cmd::Setup(project()), t0 + Duration::from_secs(2));
        assert!(rt.timer_running(0));
        // Un timer modifié repart de sa nouvelle valeur.
        let mut p = project();
        p.timers[0].secs = 20.0;
        rt.apply(&Cmd::Setup(p), t0 + Duration::from_secs(2));
        assert_eq!(rt.timer_value(0, t0 + Duration::from_secs(2)), Some(20.0));
        assert!(!rt.timer_running(0));
    }
}
