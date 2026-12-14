//! Module Diaporama : reprise du projet « Diaporama » (Electron) sur le moteur CueStar.
//!
//! v1 : dossier (sous-dossiers), ordre aléatoire remélangé à chaque tour, boucle, durée des
//! photos, ajustement (image entière, remplir, auto), vidéos lues en entier avec ou sans son.
//! Le minutage et l'enchaînement tournent dans le moteur de sortie.
//! Transitions entre photos : voir `ui::transition`. À venir : Ken Burns, fond flou, musique de fond, commandes OSC.

use crate::link::{OutputLink, Owner};
use crate::protocol::{Command, Fit, Framing, TransitionKind};
use egui::{vec2, Color32, Key, Rect, RichText, Sense};
use star_core::i18n::tr;
use star_ui::theme::*;
use star_ui::widgets::{mode_chip, pressed, transport_button, TransportIcon};
use std::path::{Path, PathBuf};

const MEDIA_EXT: &[&str] = &[
    "jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "mp4", "mov", "mkv", "avi",
    "webm", "m4v", "mpg", "mpeg", "ts", "wmv",
];

type Settings = crate::project::DiaporamaData;

/// Choix du clic droit sur un média.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MediaAction {
    ToggleHidden,
    /// Ajustement propre (None : celui du diaporama).
    Fit(Option<Fit>),
    /// Fenêtre « Taille, position, rognage ».
    EditFraming,
}

pub struct Diaporama {
    s: Settings,
    files: Vec<PathBuf>,
    /// Dernier dépôt : message affiché au-dessus de la liste (médias ajoutés, fichiers ignorés).
    drop_note: Option<String>,
    /// Choix du dossier, sans bloquer la régie (une boîte bloquante figeait la fenêtre sous
    /// Wayland, et un second clic la plantait).
    dialogs: star_ui::dialogs::Dialogs<()>,
    /// Vignettes de la vue en vignettes.
    thumbs: crate::thumb::Thumbs,
    /// Média dont le cadrage est en réglage (fenêtre ouverte).
    framing_edit: Option<PathBuf>,
    /// Cadrage changé pendant un glissé : la liste est renvoyée à la sortie au relâché.
    framing_dirty: bool,
    /// Fenêtre « Personnalisé » de l'ajustement global ouverte.
    global_edit: bool,
    /// Présence des médias sur le disque (marquage du manque).
    presence: super::missing::Presence,
}

impl Default for Diaporama {
    fn default() -> Self {
        Self {
            s: Settings::default(),
            files: Vec::new(),
            drop_note: None,
            dialogs: Default::default(),
            thumbs: Default::default(),
            framing_edit: None,
            framing_dirty: false,
            global_edit: false,
            presence: Default::default(),
        }
    }
}

/// Vignettes fabriquées en même temps, au plus (une vidéo lance un petit processus).
const THUMBS_AT_ONCE: usize = 4;
/// Largeur d'une vignette de la vue en vignettes (points).
const THUMB_W: f32 = 150.0;

fn is_video(p: &Path) -> bool {
    !super::media_editor::is_image(p)
        && is_media(p)
        && !p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("heic"))
}

/// Média qu'on sait lire, d'après l'extension ; les fichiers cachés (`._…` de macOS) sont écartés.
fn is_media(p: &Path) -> bool {
    !super::media_editor::is_hidden(p)
        && p.extension()
            .map(|e| MEDIA_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
            .unwrap_or(false)
}

/// « 1 média ajouté », « 3 médias ajoutés ».
/// « 3 médias ajoutés » / « 3 media added » : `word` et `tail` = (français, anglais singulier, anglais pluriel).
fn plural(n: usize, word: (&str, &str, &str), tail: (&str, &str)) -> String {
    if star_core::i18n::is_en() {
        return format!("{n} {} {}", if n > 1 { word.2 } else { word.1 }, tail.1)
            .trim_end()
            .to_string();
    }
    let (word, tail) = (word.0, tail.0);
    let s = if n > 1 { "s" } else { "" };
    format!(
        "{n} {word}{s}{}",
        if tail.is_empty() {
            String::new()
        } else {
            format!(" {tail}{s}")
        }
    )
}

fn scan(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for p in entries {
        if p.is_dir() {
            if recursive && !super::media_editor::is_hidden(&p) {
                scan(&p, true, out);
            }
        } else if is_media(&p) {
            out.push(p);
        }
    }
}

impl Diaporama {
    pub fn to_data(&self) -> Settings {
        self.s.clone()
    }

    /// Projet ouvert : réglages remplacés, dossier relu.
    pub fn load_data(&mut self, d: &Settings) {
        self.s = d.clone();
        self.rescan();
    }

    /// Commande OSC « diaporama/… » (mêmes adresses que le Diaporama d'origine).
    pub fn handle_osc(&mut self, cmd: &str, m: &crate::osc::Msg, out: &mut OutputLink) {
        let running = out.state.slide.is_some();
        match cmd {
            "play" => {
                if running {
                    out.send(Command::Play)
                } else {
                    self.start(out)
                }
            }
            "pause" => out.send(Command::Pause),
            "toggle" => {
                if !running {
                    self.start(out)
                } else {
                    out.send(if out.state.paused {
                        Command::Play
                    } else {
                        Command::Pause
                    })
                }
            }
            "stop" => out.stop_if(Owner::Diaporama),
            "next" => out.send(Command::Next),
            "prev" => out.send(Command::Prev),
            "goto" => {
                if let Some(i) = m.f64().filter(|v| *v >= 1.0) {
                    self.jump(out, i as usize - 1);
                }
            }
            // Masque ou réaffiche le média n° i de la liste (masqués compris), comme le clic
            // droit ; 1 masque, 0 réaffiche, sans 2e argument : bascule.
            "hide" => {
                let p = m
                    .f64()
                    .filter(|v| *v >= 1.0)
                    .and_then(|i| self.files.get(i as usize - 1))
                    .cloned();
                match p {
                    Some(p) => {
                        let hide = m.from_arg(1).map_or(!self.is_hidden(&p), |r| r.flag());
                        if hide != self.is_hidden(&p) {
                            self.toggle_hidden(&p, out);
                        }
                    }
                    None => star_core::log::warn(&format!(
                        "OSC diaporama/hide : pas de média n° {:?} dans le diaporama ({} médias)",
                        m.args.first(),
                        self.files.len()
                    )),
                }
            }
            "settings/shuffle" => self.s.shuffle = m.flag(),
            "settings/loop" => self.s.looping = m.flag(),
            "settings/recursive" => {
                self.s.recursive = m.flag();
                self.rescan();
            }
            "settings/video_sound" => self.s.video_sound = m.flag(),
            "settings/manual" => self.s.manual = m.flag(),
            "settings/photo_duration" => {
                if let Some(v) = m.f64() {
                    self.s.photo_seconds = v.clamp(1.0, 60.0);
                }
            }
            "settings/fit" => {
                let fit = match m.text().unwrap_or_default().to_lowercase().as_str() {
                    "contain" => Some(Fit::Contain),
                    "cover" => Some(Fit::Cover),
                    "auto" => Some(Fit::Auto),
                    _ => None,
                };
                if let Some(f) = fit {
                    self.s.fit = f;
                    if running {
                        out.send(Command::SetFit { fit: f });
                    }
                }
            }
            "settings/transition" => {
                if let Some(k) = m.text().and_then(|t| TransitionKind::from_name(&t)) {
                    self.s.transition.kind = k;
                }
                if let Some(rosc::OscType::Float(s)) = m.args.get(1) {
                    self.s.transition.secs = (*s as f64).clamp(0.1, 5.0);
                }
                if running {
                    out.send(self.settings_cmd());
                }
            }
            "settings/folder" => {
                if let Some(p) = m.text() {
                    self.s.folder = Some(p.into());
                    self.rescan();
                }
            }
            _ => {}
        }
        if running && cmd.starts_with("settings/") {
            out.send(self.settings_cmd());
        }
    }

    /// NEXT publié par OSC, comme l'aperçu NEXT et la barre de temps : nom du média suivant
    /// (vide : aucun, fin du diaporama, ordre aléatoire pas encore tiré) et secondes avant lui
    /// (-1 : passage manuel, arrêté ou inconnu).
    pub fn osc_next(&self, out: &OutputLink) -> (String, f64) {
        let st = &out.state;
        let Some((_, _, cur)) = &st.slide else {
            let first = if self.s.shuffle {
                None
            } else {
                self.files.iter().find(|p| !self.is_hidden(p))
            };
            return (
                first.map(super::preview::file_name).unwrap_or_default(),
                -1.0,
            );
        };
        let Some(t) = st.slide_timer.as_ref() else {
            return (String::new(), -1.0);
        };
        let name = t
            .next
            .as_deref()
            .map(super::preview::file_name)
            .unwrap_or_default();
        let left = if is_video(Path::new(cur)) {
            if st.duration > 0.0 {
                (st.duration - st.time).max(0.0)
            } else {
                -1.0
            }
        } else if t.manual {
            -1.0
        } else {
            t.photo_left().map_or(-1.0, |(_, left, _)| left)
        };
        (
            name,
            if left.is_finite() && left >= 0.0 {
                (left * 10.0).round() / 10.0
            } else {
                -1.0
            },
        )
    }

    /// Relit le dossier principal puis les dossiers et fichiers déposés, sans doublon.
    fn rescan(&mut self) {
        self.files.clear();
        if let Some(f) = self.s.folder.clone() {
            scan(&f, self.s.recursive, &mut self.files);
        }
        for p in &self.s.extra {
            if p.is_dir() {
                scan(p, self.s.recursive, &mut self.files);
            } else if p.is_file() && is_media(p) {
                self.files.push(p.clone());
            }
        }
        let mut seen = std::collections::HashSet::new();
        self.files
            .retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
    }

    /// Fichiers ou dossiers glissés depuis l'Explorateur : ajoutés à la liste.
    /// Un dossier déposé alors qu'aucun n'est choisi devient le dossier du diaporama.
    /// Mode Show : referme les fenêtres de cadrage.
    pub fn show_lock(&mut self) {
        self.framing_edit = None;
        self.global_edit = false;
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        // Mode Show : les fichiers lâchés sur la fenêtre sont ignorés.
        if star_core::show::is_on() {
            return;
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        let (mut kept, mut decks, mut ignored) = (0, 0, 0);
        for p in dropped {
            if (p.is_dir() && !super::media_editor::is_hidden(&p))
                || (is_media(&p) && super::media_editor::is_readable(&p))
            {
                kept += 1;
                if p.is_dir() && self.s.folder.is_none() {
                    self.s.folder = Some(p);
                } else if self.s.folder.as_ref() != Some(&p) && !self.s.extra.contains(&p) {
                    self.s.extra.push(p);
                }
            } else if !super::media_editor::is_hidden(&p)
                && p.extension()
                    .map(|e| {
                        matches!(
                            e.to_string_lossy().to_lowercase().as_str(),
                            "pptx" | "ppsx" | "pdf"
                        )
                    })
                    .unwrap_or(false)
            {
                decks += 1;
            } else {
                ignored += 1;
            }
        }
        let before = self.files.len();
        self.rescan();
        let mut parts = Vec::new();
        if kept > 0 {
            parts.push(plural(
                self.files.len().saturating_sub(before),
                ("média", "media", "media"),
                ("ajouté", "added"),
            ));
        }
        if decks > 0 {
            parts.push(
                tr(
                    "PDF : à déposer dans l'onglet Présentation (PowerPoint : exporté en PDF)",
                    "PDF: drop it in the Presentation tab (PowerPoint: export it to PDF)",
                )
                .into(),
            );
        }
        if ignored > 0 {
            parts.push(trf!(
                "{} (format non pris en charge, fichier caché ou illisible)",
                "{} (unsupported format, hidden or unreadable file)",
                plural(ignored, ("fichier", "file", "files"), ("ignoré", "ignored"))
            ));
        }
        self.drop_note = (!parts.is_empty()).then(|| parts.join(" · "));
    }

    /// Vignettes en cours de fabrication (journal des pertes d'images).
    pub fn thumbs_pending(&self) -> usize {
        self.thumbs.pending()
    }

    fn is_hidden(&self, p: &Path) -> bool {
        self.s.hidden.iter().any(|h| h == p)
    }

    /// Médias lus : ceux de la liste, sauf les masqués.
    fn items(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|p| !self.is_hidden(p))
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    /// Cadrage propre au média (None : celui du diaporama).
    fn framing_of(&self, p: &Path) -> Option<Framing> {
        self.s
            .framings
            .iter()
            .find(|(q, _)| q == p)
            .map(|(_, f)| *f)
    }

    /// Cadrages propres aux médias lus, dans l'ordre de `items`.
    fn item_framings(&self) -> Vec<Option<Framing>> {
        self.files
            .iter()
            .filter(|p| !self.is_hidden(p))
            .map(|p| self.effective(p))
            .collect()
    }

    /// Cadrage envoyé à la sortie pour ce média : le sien, complété par le réglage « Personnalisé ».
    fn effective(&self, p: &Path) -> Option<Framing> {
        super::framing::combine(self.framing_of(p), self.s.custom)
    }

    fn store_framing(&mut self, p: &Path, f: Option<Framing>) {
        self.s.framings.retain(|(q, _)| q != p);
        if let Some(f) = f.and_then(super::framing::keep) {
            self.s.framings.push((p.to_path_buf(), f));
        }
    }

    /// Liste et cadrages renvoyés au diaporama en cours.
    fn send_items(&self, out: &mut OutputLink) {
        if out.state.slide.is_some() {
            out.send(Command::SlideshowItems {
                items: self.items(),
                framings: self.item_framings(),
            });
        }
    }

    /// Clic droit « Ajustement » : propre au média, ou celui du diaporama (None).
    fn set_fit(&mut self, p: &Path, fit: Option<Fit>, out: &mut OutputLink) {
        let f = Framing {
            fit,
            ..self.framing_of(p).unwrap_or_default()
        };
        self.store_framing(p, Some(f));
        self.send_items(out);
    }

    /// Fenêtre « Cadrage » d'un média : réglage en direct s'il est à l'antenne.
    fn framing_window(&mut self, ctx: &egui::Context, out: &mut OutputLink) {
        if self.global_edit {
            let fit = self.s.fit;
            let hint = tr("Pour tous les médias qui n'ont pas leur propre cadrage (clic droit). Appliqué tout de suite.", "For every media without its own framing (right-click). Applied at once.");
            // Aperçu : le média à l'écran, sinon le premier de la liste.
            let shown = out
                .state
                .current
                .clone()
                .map(PathBuf::from)
                .filter(|p| self.files.contains(p))
                .or_else(|| self.files.iter().find(|p| !self.is_hidden(p)).cloned());
            let tex = shown.and_then(|p| {
                Some((
                    self.thumbs.get(ctx, &p).cloned()?,
                    self.thumbs.size(&p).map(|[w, h]| vec2(w as f32, h as f32)),
                ))
            });
            let screen = super::monitor_view::MonitorView::screen_px(out);
            let (changed, open) = super::framing::global_window(
                ctx,
                "dia-global-framing",
                tr(
                    "Ajustement personnalisé du diaporama",
                    "Custom slideshow fit",
                ),
                &mut self.s.fit,
                &mut self.s.custom,
                hint,
                tex,
                screen,
            );
            if changed && out.state.slide.is_some() {
                if self.s.fit != fit {
                    out.send(Command::SetFit { fit: self.s.fit });
                }
                if let Some(cur) = out.state.current.clone() {
                    out.send(Command::SetFraming {
                        framing: self.effective(Path::new(&cur)),
                    });
                }
                self.framing_dirty = true;
            }
            self.global_edit = open;
        }
        if let Some(p) = self.framing_edit.clone() {
            let mut f = self.framing_of(&p).unwrap_or_default();
            let live = out.state.current.as_deref() == Some(&*p.to_string_lossy());
            let hint = if live {
                tr(
                    "Média à l'antenne : les réglages s'appliquent tout de suite.",
                    "Media on air: settings apply at once.",
                )
            } else {
                tr(
                    "S'appliquera quand ce média passera à l'antenne.",
                    "Will apply when this media goes on air.",
                )
            };
            let title = trf!(
                "Cadrage · {}",
                "Framing · {}",
                super::preview::file_name(&p)
            );
            let screen_px = super::monitor_view::MonitorView::screen_px(out);
            let image_px = self.thumbs.size(&p).map(|[w, h]| vec2(w as f32, h as f32));
            let preview = self
                .thumbs
                .get(ctx, &p)
                .cloned()
                .map(|tex| super::framing::Preview {
                    tex,
                    ratio: screen_px.y / screen_px.x,
                    module_fit: self.s.fit,
                    custom: self.s.custom,
                    image_px,
                    screen_px,
                });
            let (changed, open) = super::framing::window(
                ctx,
                "dia-framing",
                title,
                &mut f,
                Some((tr("le diaporama", "the slideshow"), self.s.fit.label())),
                hint,
                preview,
            );
            if changed {
                self.store_framing(&p, Some(f));
                if live {
                    out.send(Command::SetFraming {
                        framing: self.effective(&p),
                    });
                }
                self.framing_dirty = true;
            }
            if !open {
                self.framing_edit = None;
            }
        }
        // La liste entière n'est renvoyée qu'au relâché du curseur.
        if self.framing_dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.framing_dirty = false;
            self.send_items(out);
        }
    }

    /// Menu du clic droit sur un média : masquer / réafficher, cadrage.
    fn media_menu(&self, ui: &mut egui::Ui, p: &Path, action: &mut Option<(PathBuf, MediaAction)>) {
        let masked = self.is_hidden(p);
        if ui
            .button(if masked {
                tr("Réafficher la diapositive", "Show the slide again")
            } else {
                tr("Masquer la diapositive", "Hide the slide")
            })
            .clicked()
        {
            *action = Some((p.to_path_buf(), MediaAction::ToggleHidden));
            ui.close();
        }
        ui.separator();
        let cur = self.framing_of(p).and_then(|f| f.fit);
        match super::framing::item_menu(ui, cur, tr("le diaporama", "the slideshow"), self.s.fit) {
            Some(super::framing::Pick::Fit(f)) => {
                *action = Some((p.to_path_buf(), MediaAction::Fit(f)))
            }
            Some(super::framing::Pick::Custom) => {
                *action = Some((p.to_path_buf(), MediaAction::EditFraming))
            }
            None => {}
        }
    }

    fn do_media_action(&mut self, a: Option<(PathBuf, MediaAction)>, out: &mut OutputLink) {
        match a {
            Some((p, MediaAction::ToggleHidden)) => self.toggle_hidden(&p, out),
            Some((p, MediaAction::Fit(f))) => self.set_fit(&p, f, out),
            Some((p, MediaAction::EditFraming)) => self.framing_edit = Some(p),
            None => {}
        }
    }

    /// Position d'un média parmi ceux qui sont lus (None : masqué).
    fn play_index(&self, i: usize) -> Option<usize> {
        let p = self.files.get(i)?;
        (!self.is_hidden(p)).then(|| {
            self.files[..i]
                .iter()
                .filter(|q| !self.is_hidden(q))
                .count()
        })
    }

    /// Clic droit « Masquer » / « Réafficher » : appliqué tout de suite au diaporama en cours.
    fn toggle_hidden(&mut self, p: &Path, out: &mut OutputLink) {
        if self.is_hidden(p) {
            self.s.hidden.retain(|h| h != p);
        } else {
            self.s.hidden.push(p.to_path_buf());
        }
        self.send_items(out);
    }

    fn start(&self, out: &mut OutputLink) {
        self.start_at(out, 0);
    }

    /// Lance le diaporama sur la sortie, à la position `start` de la lecture (hors aléatoire).
    fn start_at(&self, out: &mut OutputLink, start: usize) {
        out.claim(Owner::Diaporama);
        out.send(Command::Slideshow {
            items: self.items(),
            photo_seconds: self.photo_seconds(),
            looping: self.s.looping,
            shuffle: self.s.shuffle,
            fit: self.s.fit,
            video_sound: self.s.video_sound,
            transition: self.s.transition,
            framings: self.item_framings(),
            start,
        });
    }

    /// Saute à la position `k` de la lecture : directement si le diaporama tourne, sinon en le
    /// lançant à cette position (la Cuelist ou la Présentation pouvaient avoir la sortie).
    fn jump(&self, out: &mut OutputLink, k: usize) {
        if out.state.slide.is_some() {
            out.send(Command::Goto { index: k });
        } else {
            self.start_at(out, k);
        }
    }

    /// Sortie relancée : le diaporama repart sur le média où il en était (en pause s'il l'était).
    pub fn resume_after_restart(&self, out: &mut OutputLink, index: usize, paused: bool) {
        self.start_at(out, if self.s.shuffle { 0 } else { index });
        if paused {
            out.send(Command::Pause);
        }
    }

    /// Durée des photos envoyée à la sortie (0 : passage manuel).
    fn photo_seconds(&self) -> f64 {
        if self.s.manual {
            0.0
        } else {
            self.s.photo_seconds
        }
    }

    /// Réglages à appliquer au diaporama en cours.
    fn settings_cmd(&self) -> Command {
        Command::SlideshowSettings {
            photo_seconds: self.photo_seconds(),
            looping: self.s.looping,
            shuffle: self.s.shuffle,
            video_sound: self.s.video_sound,
            transition: self.s.transition,
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, out: &mut OutputLink, typing: bool) {
        let ctx = ui.ctx().clone();
        self.handle_drops(&ctx);
        self.framing_window(&ctx, out);
        if let Some(((), files)) = self.dialogs.take() {
            if let Some(d) = files.into_iter().next() {
                self.s.folder = Some(d);
                self.rescan();
            }
        }
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let running = out.state.slide.is_some();
        if !typing {
            if ui.input_mut(|i| star_ui::widgets::consume_press(i, Key::Space)) {
                if !running {
                    self.start(out);
                } else {
                    out.send(if out.state.paused {
                        Command::Play
                    } else {
                        Command::Pause
                    });
                }
            }
            if running
                && ui.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowDown))
            {
                out.send(Command::Next);
            }
            if running && ui.input(|i| i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp))
            {
                out.send(Command::Prev);
            }
        }

        // En cours et transport, avec les boutons de la playlist de JingleStar (comme le Lecteur).
        let width = ui.available_width().min(640.0);
        let paused = running && out.state.paused;
        egui::Frame::new()
            .fill(Color32::from_rgb(0x1c, 0x1c, 0x20))
            .corner_radius(4)
            .inner_margin(6)
            .show(ui, |ui| {
                ui.set_width(width - 12.0);
                let col = if paused {
                    ACCENT
                } else if running {
                    GO
                } else {
                    TEXT_DIM
                };
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if paused {
                            ui.label(
                                RichText::new(tr("EN PAUSE", "PAUSED"))
                                    .strong()
                                    .small()
                                    .color(ACCENT),
                            );
                        }
                        let count = match &out.state.slide {
                            Some((i, n, _)) => format!("{} / {}", i + 1, n),
                            None => trf!(
                                "{} médias",
                                "{} media",
                                self.files.len()
                                    - self.files.iter().filter(|p| self.is_hidden(p)).count()
                            ),
                        };
                        ui.label(RichText::new(count).monospace().color(TEXT_DIM));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let name = match &out.state.slide {
                                Some((_, _, p)) => Path::new(p)
                                    .file_stem()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default(),
                                None => tr("Diaporama arrêté", "Slideshow stopped").into(),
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
                // Suivant, aussi dans l'onglet (l'aperçu NEXT de droite peut être masqué).
                let next = match (&out.state.slide, out.state.slide_timer.as_ref()) {
                    (Some(_), Some(t)) => Some(match &t.next {
                        Some(p) => super::preview::file_name(p),
                        None => tr("fin du diaporama", "end of the slideshow").into(),
                    }),
                    _ => None,
                };
                if let Some(n) = next {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("NEXT").small().strong().color(GO));
                        ui.add(egui::Label::new(RichText::new(n).color(TEXT_DIM)).truncate());
                    });
                }
            });
        let (row, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
        let gap = 4.0;
        let k = ((row.width() - 4.0 * gap) / (2.0 * 40.0 + 2.0 * 48.0 + 64.0)).min(1.0);
        let (side, stop_w) = (40.0 * k, 48.0 * k);
        let go_w = row.width() - 2.0 * side - 2.0 * stop_w - 4.0 * gap;
        let mut x = row.left();
        let mut cell = |w: f32| {
            let r = Rect::from_min_size(egui::pos2(x, row.top()), vec2(w, row.height()));
            x += w + gap;
            r
        };
        let (prev_r, go_r, pause_r, stop_r, next_r) = (
            cell(side),
            cell(go_w),
            cell(stop_w),
            cell(stop_w),
            cell(side),
        );
        if transport_button(
            ui,
            prev_r,
            "dia-prev",
            TransportIcon::Prev,
            None,
            PANEL_HI,
            TEXT,
        )
        .on_hover_text(tr("Média précédent (←)", "Previous media (←)"))
        .clicked()
            && running
        {
            out.send(Command::Prev);
        }
        let go_label = if paused {
            tr("REPRENDRE", "RESUME")
        } else if running {
            tr("RELANCER", "RESTART")
        } else {
            tr("LANCER", "START")
        };
        let go = transport_button(
            ui,
            go_r,
            "dia-go",
            TransportIcon::Play,
            Some(go_label),
            GO,
            Color32::from_rgb(0x0c, 0x1a, 0x0e),
        )
        .on_hover_text(if paused {
            tr("Reprendre le diaporama", "Resume the slideshow")
        } else if running {
            tr(
                "Relancer le diaporama depuis le début",
                "Restart the slideshow from the beginning",
            )
        } else {
            tr(
                "Lancer le diaporama sur la sortie (Espace)",
                "Start the slideshow on the output (Space)",
            )
        });
        if pressed(ui, &go) {
            if paused {
                out.send(Command::Play);
            } else {
                self.start(out);
            }
        }
        let (pause_fill, pause_fg) = if paused {
            (ACCENT, Color32::BLACK)
        } else {
            (PANEL_HI, if running { TEXT } else { TEXT_DIM })
        };
        let pause = transport_button(
            ui,
            pause_r,
            "dia-pause",
            TransportIcon::Pause,
            None,
            pause_fill,
            pause_fg,
        )
        .on_hover_text(tr("Pause / reprise (Espace)", "Pause / resume (Space)"));
        if pressed(ui, &pause) && running {
            out.send(if paused {
                Command::Play
            } else {
                Command::Pause
            });
        }
        let stop = transport_button(
            ui,
            stop_r,
            "dia-stop",
            TransportIcon::Stop,
            None,
            STOP.gamma_multiply(0.75),
            Color32::WHITE,
        )
        .on_hover_text(tr(
            "Arrêter le diaporama : écran noir (Échap)",
            "Stop the slideshow: black screen (Esc)",
        ));
        if pressed(ui, &stop) {
            out.stop_if(Owner::Diaporama);
        }
        if transport_button(
            ui,
            next_r,
            "dia-next",
            TransportIcon::Next,
            None,
            PANEL_HI,
            TEXT,
        )
        .on_hover_text(tr("Média suivant (→)", "Next media (→)"))
        .clicked()
            && running
        {
            out.send(Command::Next);
        }
        // Modes, comme dans le Lecteur : aléatoire et boucle.
        let (row, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        let half = (row.width() - 4.0) / 2.0;
        let shuffle_r = Rect::from_min_size(row.min, vec2(half, row.height()));
        let loop_r = Rect::from_min_size(
            egui::pos2(row.left() + half + 4.0, row.top()),
            vec2(half, row.height()),
        );
        let mut modes_changed = false;
        if mode_chip(
            ui,
            shuffle_r,
            "dia-shuffle",
            self.s.shuffle,
            tr("Aléatoire", "Shuffle"),
        )
        .on_hover_text(tr(
            "Ordre aléatoire, remélangé à chaque tour",
            "Random order, reshuffled on every loop",
        ))
        .clicked()
        {
            self.s.shuffle = !self.s.shuffle;
            modes_changed = true;
        }
        if mode_chip(
            ui,
            loop_r,
            "dia-loop",
            self.s.looping,
            tr("Tout boucler", "Loop all"),
        )
        .on_hover_text(tr(
            "Reprendre au début à la fin du dossier",
            "Start again at the end of the folder",
        ))
        .clicked()
        {
            self.s.looping = !self.s.looping;
            modes_changed = true;
        }
        if modes_changed && running {
            out.send(self.settings_cmd());
        }
        ui.add_space(10.0);

        let before = (self.s.clone(), self.s.fit);
        egui::Frame::new().fill(PANEL).corner_radius(4).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Mode Show : dossier et réglages verrouillés (lecture, pause, suivant restent).
            if star_core::show::is_on() {
                ui.disable();
            }
            egui::Grid::new("diapo").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Dossier", "Folder"));
                ui.horizontal(|ui| {
                    let txt = self.s.folder.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "aucun".into());
                    ui.label(RichText::new(txt).color(if self.s.folder.is_some() { TEXT } else { TEXT_DIM }));
                    let picking = self.dialogs.open.is_some();
                    if ui.add_enabled(!picking, egui::Button::new(if picking { tr("Choix en cours…", "Choosing…") } else { tr("Choisir…", "Choose…") })).clicked() {
                        self.dialogs.show(ui.ctx(), (), star_ui::dialogs::Kind::Folder);
                    }
                    if ui.button(tr("Relire", "Reload")).on_hover_text(tr("Relit les dossiers (fichiers ajoutés ou retirés)", "Rescans the folders (files added or removed)")).clicked() {
                        self.rescan();
                    }
                });
                ui.end_row();

                if !self.s.extra.is_empty() {
                    ui.label(tr("Ajoutés", "Added"));
                    ui.horizontal(|ui| {
                        let dirs = self.s.extra.iter().filter(|p| p.is_dir()).count();
                        let files = self.s.extra.len() - dirs;
                        let mut parts = Vec::new();
                        if dirs > 0 {
                            parts.push(plural(dirs, ("dossier", "folder", "folders"), ("", "")));
                        }
                        if files > 0 {
                            parts.push(plural(files, ("fichier", "file", "files"), ("", "")));
                        }
                        let list = self.s.extra.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
                        ui.label(parts.join(", ")).on_hover_text(list);
                        if ui.button(tr("Retirer", "Remove")).on_hover_text(tr("Retire les dossiers et fichiers glissés (le dossier principal reste)", "Removes the dropped folders and files (the main folder stays)")).clicked() {
                            self.s.extra.clear();
                            self.drop_note = None;
                            self.rescan();
                        }
                    });
                    ui.end_row();
                }

                ui.label(tr("Lecture", "Playback"));
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut self.s.recursive, tr("Inclure les sous-dossiers", "Include subfolders")).changed() {
                        self.rescan();
                    }
                });
                ui.end_row();

                ui.label(tr("Durée des photos", "Photo duration"));
                ui.horizontal(|ui| {
                    ui.add_enabled(!self.s.manual, egui::Slider::new(&mut self.s.photo_seconds, 1.0..=60.0).suffix(" s").step_by(0.5));
                    ui.checkbox(&mut self.s.manual, tr("Passage manuel", "Manual advance")).on_hover_text(tr("Chaque photo reste affichée jusqu'à « suivant » (bouton, →, télécommande ou OSC). Les vidéos vont toujours jusqu'au bout.", "Each photo stays on screen until “next” (button, →, remote or OSC). Videos always play to the end."));
                });
                ui.end_row();

                ui.label("Transition").on_hover_text(tr("Passage d'une photo au média suivant (après une vidéo : coupe)", "From a photo to the next media (after a video: cut)"));
                let max = (self.s.photo_seconds / 2.0).clamp(0.2, 5.0);
                super::transition::picker(ui, "diaporama", &mut self.s.transition, max);
                self.s.transition.secs = self.s.transition.secs.min(max);
                ui.end_row();

                ui.label(tr("Ajustement", "Fit"));
                match super::framing::global_combo(ui, "fit", self.s.fit, self.s.custom.as_ref()) {
                    Some(super::framing::Pick::Fit(Some(f))) => {
                        self.s.fit = f;
                        if self.s.custom.take().is_some() {
                            // Plus de réglage personnalisé : cadrages renvoyés, média affiché compris.
                            self.framing_dirty = true;
                            if let Some(cur) = out.state.current.clone().filter(|_| running) {
                                out.send(Command::SetFraming { framing: self.effective(Path::new(&cur)) });
                            }
                        }
                    }
                    Some(super::framing::Pick::Custom) => self.global_edit = true,
                    _ => {}
                }
                ui.end_row();

                ui.label(tr("Vidéos", "Videos"));
                ui.checkbox(&mut self.s.video_sound, tr("Avec le son (lues en entier)", "With sound (played in full)"));
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Les changements s'appliquent tout de suite, sans relancer le diaporama.", "Changes apply at once, without restarting the slideshow.")).color(TEXT_DIM));
        });
        if self.s.fit != before.1 && running {
            out.send(Command::SetFit { fit: self.s.fit });
        }
        let b = &before.0;
        let live = (
            self.s.photo_seconds,
            self.s.manual,
            self.s.looping,
            self.s.shuffle,
            self.s.video_sound,
            self.s.transition,
        ) != (
            b.photo_seconds,
            b.manual,
            b.looping,
            b.shuffle,
            b.video_sound,
            b.transition,
        );
        if live && running {
            out.send(self.settings_cmd());
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let hidden = self.files.iter().filter(|p| self.is_hidden(p)).count();
            ui.label(RichText::new(trf!("Médias ({})", "Media ({})", self.files.len())).strong());
            if hidden > 0 {
                ui.label(RichText::new(if star_core::i18n::is_en() { format!("{hidden} hidden") } else { format!("{} masqué{}", hidden, if hidden > 1 { "s" } else { "" }) }).small().color(TEXT_DIM))
                    .on_hover_text(tr("Clic droit sur un média pour le masquer ou le réafficher : un média masqué est sauté à la lecture", "Right-click a media to hide or show it: hidden media are skipped during playback"));
            }
            if let Some(n) = &self.drop_note {
                ui.label(RichText::new(n).small().color(TEXT_DIM));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.selectable_value(&mut self.s.thumbnails, true, tr("Vignettes", "Thumbnails")).on_hover_text(tr("Afficher les médias en vignettes", "Show media as thumbnails"));
                ui.selectable_value(&mut self.s.thumbnails, false, tr("Liste", "List")).on_hover_text(tr("Afficher les médias en liste", "Show media as a list"));
            });
        });
        // Marquage du manque : média introuvable, écran ou sortie son absents.
        self.presence
            .watch(&ui.ctx().clone(), self.files.iter().map(PathBuf::as_path));
        let gaps = super::missing::gaps();
        let list = egui::Frame::new().fill(SLOT_EMPTY).corner_radius(4).inner_margin(6).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            if self.files.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(tr("Choisis un dossier, ou glisse ici des photos, des vidéos ou des dossiers", "Choose a folder, or drop photos, videos or folders here")).color(TEXT_DIM));
                });
                return;
            }
            let current = out.state.slide.as_ref().map(|s| s.2.clone());
            if self.s.thumbnails {
                self.thumb_grid(ui, current.as_deref(), out, &gaps);
                return;
            }
            let row_h = 22.0;
            let font = egui::FontId::proportional(14.0);
            let mono = egui::FontId::monospace(12.0);
            let mut action: Option<(PathBuf, MediaAction)> = None;
            let mut goto = None;
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_h, self.files.len(), |ui, range| {
                for i in range {
                    let p = &self.files[i];
                    let masked = self.is_hidden(p);
                    let live = current.as_deref() == Some(&*p.to_string_lossy());
                    let name = super::preview::file_name(p);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    let lack = self.lack(p, &gaps);
                    let resp = match &lack {
                        Some(t) => resp.on_hover_text(t),
                        None => resp,
                    };
                    let painter = ui.painter_at(r);
                    // Média à l'antenne : fond teinté et filet vert à gauche, sans pictogramme sur le nom.
                    if live {
                        painter.rect_filled(r, 3.0, GO.gamma_multiply(0.14));
                        painter.rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), 1.5, GO);
                    } else if resp.hovered() {
                        painter.rect_filled(r, 3.0, PANEL_HI);
                    }
                    if lack.is_some() {
                        painter.rect_filled(r, 3.0, STOP.gamma_multiply(0.16));
                    }
                    let mid = r.center().y;
                    painter.text(egui::pos2(r.left() + 40.0, mid), egui::Align2::RIGHT_CENTER, (i + 1).to_string(), mono.clone(), if live { GO } else { TEXT_DIM });
                    let col = if live { GO } else if lack.is_some() { STOP } else if masked { TEXT_DIM.gamma_multiply(0.6) } else { TEXT };
                    let mut name_x = r.left() + 52.0;
                    if lack.is_some() {
                        star_ui::icons::paint(&painter, Rect::from_center_size(egui::pos2(name_x + 7.0, mid), vec2(14.0, 13.0)), star_ui::icons::Icon::Warning, STOP);
                        name_x += 19.0;
                    }
                    let g = painter.text(egui::pos2(name_x, mid), egui::Align2::LEFT_CENTER, name, font.clone(), col);
                    if masked {
                        // Média masqué : nom barré et grisé, mention à droite.
                        painter.line_segment([egui::pos2(g.left(), mid), egui::pos2(g.right(), mid)], egui::Stroke::new(1.0, col));
                        painter.text(egui::pos2(r.right() - 8.0, mid), egui::Align2::RIGHT_CENTER, tr("masqué", "hidden"), egui::FontId::proportional(12.0), TEXT_DIM);
                    } else if let Some(t) = self.framing_of(p).as_ref().and_then(super::framing::short) {
                        // Cadrage propre au média : rappelé à droite.
                        painter.text(egui::pos2(r.right() - 8.0, mid), egui::Align2::RIGHT_CENTER, t, egui::FontId::proportional(12.0), ACCENT);
                    }
                    // Hors ordre aléatoire, un double-clic saute directement à ce média (et lance
                    // le diaporama s'il ne tournait pas, même si la Cuelist avait la sortie).
                    if resp.double_clicked() && !self.s.shuffle {
                        if let Some(k) = self.play_index(i) {
                            goto = Some(k);
                        }
                    }
                    if !star_core::show::is_on() {
                        resp.context_menu(|ui| self.media_menu(ui, p, &mut action));
                    }
                }
            });
            if let Some(k) = goto {
                self.jump(out, k);
            }
            self.do_media_action(action, out);
        });
        // Fichiers survolés depuis l'Explorateur : la liste s'encadre pour inviter au dépôt.
        if hovering {
            let r = list.response.rect;
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("dia-drop"),
            ));
            painter.rect_filled(r, 4.0, Color32::from_black_alpha(170));
            painter.rect_stroke(
                r.shrink(2.0),
                4.0,
                egui::Stroke::new(2.0, ACCENT),
                egui::StrokeKind::Inside,
            );
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                tr(
                    "Déposer pour ajouter au diaporama",
                    "Drop to add to the slideshow",
                ),
                egui::FontId::proportional(18.0),
                ACCENT,
            );
        }
    }

    /// Barre du temps restant avant le média suivant, entre CURRENT et NEXT : photo minutée
    /// (décompte), vidéo (jusqu'à sa fin), passage manuel (pas de décompte : barre hachurée).
    pub fn time_bar(&self, ui: &mut egui::Ui, out: &OutputLink) {
        let st = &out.state;
        let w = ui.available_width();
        let Some((_, _, cur)) = &st.slide else {
            ui.label(
                RichText::new(tr("Diaporama arrêté", "Slideshow stopped"))
                    .small()
                    .color(TEXT_DIM),
            );
            return;
        };
        let timer = st.slide_timer.as_ref();
        let last = timer.is_some_and(|t| t.next.is_none());
        let paused = st.paused;
        // (part écoulée 0..1, texte, couleur) ; None pour la part : pas de décompte.
        let (part, text, col): (Option<f32>, String, Color32) = if is_video(Path::new(cur)) {
            if st.duration > 0.0 {
                let left = (st.duration - st.time).max(0.0);
                (
                    Some((st.time / st.duration).clamp(0.0, 1.0) as f32),
                    trf!(
                        "Vidéo : encore {}",
                        "Video: {} left",
                        super::timefmt::fmt(left, st.video_fps)
                    ),
                    if paused { ACCENT } else { GO },
                )
            } else {
                (Some(0.0), tr("Vidéo", "Video").into(), TEXT_DIM)
            }
        } else if timer.is_some_and(|t| t.manual) {
            (
                None,
                tr(
                    "MANUEL : en attente de « suivant » (→)",
                    "MANUAL: waiting for “next” (→)",
                )
                .into(),
                ACCENT,
            )
        } else if let Some((total, left, _)) = timer.and_then(|t| t.photo_left()) {
            let part = if total > 0.0 {
                (1.0 - left / total).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            (
                Some(part),
                format!("{:.1} s", left).replace('.', ","),
                if paused { ACCENT } else { GO },
            )
        } else {
            (Some(0.0), tr("Chargement…", "Loading…").into(), TEXT_DIM)
        };
        ui.horizontal(|ui| {
            let head = if last {
                tr("AVANT LA FIN", "BEFORE THE END")
            } else {
                tr("AVANT LE SUIVANT", "BEFORE THE NEXT")
            };
            ui.label(RichText::new(head).small().strong().color(TEXT_DIM));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if paused {
                    ui.label(
                        RichText::new(tr("EN PAUSE", "PAUSED"))
                            .small()
                            .strong()
                            .color(ACCENT),
                    );
                }
                ui.label(RichText::new(text).monospace().small().color(col));
            });
        });
        let (r, _) = ui.allocate_exact_size(vec2(w, 10.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 3.0, SLOT_EMPTY);
        match part {
            Some(f) => {
                let fill = Rect::from_min_size(r.min, vec2(r.width() * f, r.height()));
                p.rect_filled(fill, 3.0, col);
            }
            None => {
                // Passage manuel : hachures, pour qu'on ne la prenne pas pour une barre vide.
                let clip = p.with_clip_rect(r);
                let mut x = r.left() - r.height();
                while x < r.right() {
                    clip.line_segment(
                        [
                            egui::pos2(x, r.bottom()),
                            egui::pos2(x + r.height(), r.top()),
                        ],
                        egui::Stroke::new(2.0, ACCENT.gamma_multiply(0.45)),
                    );
                    x += 8.0;
                }
            }
        }
        p.rect_stroke(
            r,
            3.0,
            egui::Stroke::new(1.0, BORDER),
            egui::StrokeKind::Inside,
        );
        if part.is_some() && !paused {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// NEXT, sous la barre : le média qui passera au prochain « suivant » (cadre vert).
    pub fn next_preview(&mut self, ui: &mut egui::Ui, img: egui::Vec2, out: &OutputLink) {
        let running = out.state.slide.is_some();
        // Arrêté : le premier média du dossier (hors aléatoire, l'ordre n'est tiré qu'au lancement).
        let (next, note): (Option<PathBuf>, &str) = if running {
            match out.state.slide_timer.as_ref() {
                Some(t) => match &t.next {
                    Some(p) => (Some(PathBuf::from(p)), ""),
                    None => (None, tr("Fin du diaporama", "End of the slideshow")),
                },
                None => (None, "…"),
            }
        } else if self.files.is_empty() {
            (None, tr("Aucun média", "No media"))
        } else if self.s.shuffle {
            (
                None,
                tr(
                    "Ordre aléatoire : tiré au lancement",
                    "Random order: drawn at start",
                ),
            )
        } else {
            match self.files.iter().find(|p| !self.is_hidden(p)) {
                Some(p) => (Some(p.clone()), ""),
                None => (
                    None,
                    tr("Tous les médias sont masqués", "All media are hidden"),
                ),
            }
        };
        super::preview::next_header(ui, next.as_ref().map(super::preview::file_name));
        let rect = super::preview::next_frame(ui, img);
        match &next {
            Some(p) => {
                let ctx = ui.ctx().clone();
                match self.thumbs.get(&ctx, p).cloned() {
                    // Cadré comme sur la sortie (taille, position, rognage, ajustement).
                    Some(t) => {
                        let image = self
                            .thumbs
                            .size(p)
                            .map(|[w, h]| vec2(w as f32, h as f32))
                            .unwrap_or(t.size_vec2());
                        super::framing::paint_framed(
                            ui.painter(),
                            &t,
                            rect,
                            image,
                            self.effective(p).as_ref(),
                            self.s.fit,
                            0,
                        );
                    }
                    None => super::preview::note(
                        ui,
                        rect,
                        if self.thumbs.failed(p) {
                            tr("pas d'aperçu", "no preview")
                        } else {
                            "…"
                        },
                    ),
                }
                if is_video(p) {
                    ui.painter().text(
                        rect.right_bottom() + vec2(-6.0, -5.0),
                        egui::Align2::RIGHT_BOTTOM,
                        tr("▶ vidéo", "▶ video"),
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                }
            }
            None => super::preview::note(ui, rect, note),
        }
    }

    /// Médias en vignettes : clic droit / survol pour le nom, double-clic pour y sauter.
    /// Ce qui manque à un média du diaporama (infobulle), ou None s'il peut passer.
    fn lack(&self, p: &Path, gaps: &super::missing::OutputGaps) -> Option<String> {
        super::missing::describe(
            Some(p),
            self.presence.missing(p),
            true,
            is_video(p) && self.s.video_sound,
            gaps,
        )
    }

    fn thumb_grid(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<&str>,
        out: &mut OutputLink,
        gaps: &super::missing::OutputGaps,
    ) {
        let ctx = ui.ctx().clone();
        let gap = 8.0;
        let (tw, th) = (THUMB_W, THUMB_W * 9.0 / 16.0);
        let cell_h = th + 18.0;
        let cols = (((ui.available_width() - 12.0) + gap) / (tw + gap))
            .floor()
            .max(1.0) as usize;
        let rows = self.files.len().div_ceil(cols);
        let mut pending = self.thumbs.pending();
        let mut goto = None;
        let mut action: Option<(PathBuf, MediaAction)> = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, cell_h + gap, rows, |ui, range| {
            for row in range {
                let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), cell_h + gap), Sense::hover());
                for col in 0..cols {
                    let i = row * cols + col;
                    let Some(p) = self.files.get(i) else { break };
                    let cell = Rect::from_min_size(egui::pos2(line.left() + col as f32 * (tw + gap), line.top()), vec2(tw, cell_h));
                    let img_r = Rect::from_min_size(cell.min, vec2(tw, th));
                    let resp = ui.interact(cell, ui.make_persistent_id(("dia-thumb", i)), Sense::click());
                    let live = current == Some(&*p.to_string_lossy());
                    let painter = ui.painter_at(cell.expand(3.0));
                    painter.rect_filled(img_r, 3.0, Color32::BLACK);
                    // Vignette demandée seulement si peu sont en cours (dossiers de centaines de photos).
                    let tex = if self.thumbs.known(p) || pending < THUMBS_AT_ONCE {
                        if !self.thumbs.known(p) {
                            pending += 1;
                        }
                        self.thumbs.get(&ctx, p).cloned()
                    } else {
                        None
                    };
                    match tex {
                        Some(t) => super::media_editor::paint_texture(&painter, &t, img_r, 0),
                        None => {
                            let txt = if self.thumbs.failed(p) { tr("pas d'aperçu", "no preview") } else { "…" };
                            painter.text(img_r.center(), egui::Align2::CENTER_CENTER, txt, egui::FontId::proportional(13.0), TEXT_DIM);
                        }
                    }
                    if is_video(p) {
                        painter.text(img_r.right_bottom() + vec2(-5.0, -4.0), egui::Align2::RIGHT_BOTTOM, "▶", egui::FontId::proportional(12.0), Color32::WHITE);
                    }
                    let lack = self.lack(p, gaps);
                    let (stroke, width) = if live { (GO, 3.0) } else if lack.is_some() { (STOP, 2.0) } else if resp.hovered() { (BORDER, 1.0) } else { (Color32::TRANSPARENT, 0.0) };
                    if width > 0.0 {
                        painter.rect_stroke(img_r, 3.0, egui::Stroke::new(width, stroke), egui::StrokeKind::Outside);
                    }
                    let name = super::preview::file_name(p);
                    let col = if live { GO } else if lack.is_some() { STOP } else { TEXT };
                    if lack.is_some() {
                        let w = Rect::from_min_size(img_r.right_top() + vec2(-22.0, 4.0), vec2(18.0, 17.0));
                        painter.rect_filled(w.expand(2.0), 3.0, Color32::from_black_alpha(170));
                        star_ui::icons::paint(&painter, w, star_ui::icons::Icon::Warning, STOP);
                    }
                    let mut job = egui::text::LayoutJob::simple_singleline(format!("{}  {name}", i + 1), egui::FontId::proportional(12.0), col);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(tw);
                    let g = painter.layout_job(job);
                    painter.galley(egui::pos2(cell.left(), img_r.bottom() + 3.0), g, col);
                    let masked = self.is_hidden(p);
                    if masked {
                        // Média masqué : vignette assombrie, mention au centre.
                        painter.rect_filled(img_r, 3.0, Color32::from_black_alpha(170));
                        painter.text(img_r.center(), egui::Align2::CENTER_CENTER, tr("masqué", "hidden"), egui::FontId::proportional(14.0), TEXT);
                    } else if let Some(t) = self.framing_of(p).as_ref().and_then(super::framing::short) {
                        painter.text(img_r.left_bottom() + vec2(5.0, -4.0), egui::Align2::LEFT_BOTTOM, t, egui::FontId::proportional(11.0), ACCENT);
                    }
                    let resp = match &lack {
                        Some(t) => resp.on_hover_text(t),
                        None => resp,
                    };
                    let resp = resp.on_hover_text(trf!("{name}\nDouble-clic : afficher ce média (hors ordre aléatoire)\nClic droit : masquer, cadrage", "{name}\nDouble-click: show this media (outside the random order)\nRight-click: hide, framing"));
                    if resp.double_clicked() && !self.s.shuffle {
                        goto = self.play_index(i);
                    }
                    if !star_core::show::is_on() {
                        resp.context_menu(|ui| self.media_menu(ui, p, &mut action));
                    }
                }
            }
        });
        if let Some(k) = goto {
            self.jump(out, k);
        }
        self.do_media_action(action, out);
    }
}
