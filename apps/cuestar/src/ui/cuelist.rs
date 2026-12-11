//! Module Cuelist : la conduite, le cue en cours, le cue en attente et le gros bouton GO,
//! repris du module Cuelist de JingleStar. Un cue = un média (ou du noir) envoyé sur la
//! sortie, avec sa transition, sa boucle et la suite à donner (attendre le GO ou enchaîner).
//! La conduite peut boucler en entier ; à droite, l'aperçu du cue en attente.

use crate::link::{OutputLink, Owner};
use crate::project::{CueData, CueFollow, CuelistData};
use crate::protocol::{Command, TransitionKind};
use star_core::i18n::tr;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Key, Rect, RichText, Sense, Stroke, StrokeKind};
use star_ui::theme::*;
use star_ui::widgets::{add_button, cue_progress_back, cue_progress_front, loop_icon, mode_chip, transport_button, TransportIcon};
use std::path::{Path, PathBuf};

const ROW_H: f32 = 26.0;

const EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "webm", "m4v", "mxf", "mpg", "mpeg", "ts", "wmv", "jpg", "jpeg", "png", "bmp", "gif", "tif",
    "tiff", "webp", "mp3", "wav", "flac", "aac", "m4a", "ogg",
];

/// Cue en cours de glisser pour changer l'ordre de la conduite.
struct CuePayload {
    index: usize,
    name: String,
}

#[derive(Default)]
pub struct Cuelist {
    cues: Vec<CueData>,
    standby: usize,
    /// Cue envoyé à la sortie en dernier.
    running: Option<usize>,
    seen_end: u64,
    editor: Option<usize>,
    /// « Réglages… » demandé alors que l'éditeur est déjà ouvert : le ramener au premier plan.
    raise_editor: bool,
    pending_play: Option<usize>,
    pending_go: bool,
    /// Aperçu muet de l'éditeur de cue (processus lancé à la première ouverture).
    preview: crate::preview::Preview,
    /// Fenêtres « Informations sur le fichier » ouvertes.
    infos: Vec<super::file_info::FileInfo>,
    /// Dernier cue préparé sur la sortie (chemin, boucle, réglages, génération de la sortie).
    prepared: Option<(String, bool, crate::protocol::Clip, u64)>,
    /// Reprendre au premier cue après le dernier.
    loop_all: bool,
    /// Le cue en cours est arrivé au bout (sa dernière image reste) : le GO lance le suivant.
    at_end: bool,
    /// Colonne d'aperçu (CURRENT, NEXT) masquée : commune aux trois onglets, lue par la fenêtre.
    pub hide_preview: bool,
    thumbs: crate::thumb::Thumbs,
    /// Cue en cours de renommage : index, nom saisi, premier affichage (pour le focus).
    renaming: Option<(usize, String, bool)>,
    /// Retrait du cue en cours de lecture, en attente de confirmation.
    confirm_remove: Option<usize>,
    /// Cue dont la boucle vient de changer dans la liste (à transmettre s'il passe).
    clip_changed: Option<usize>,
    /// Boîtes de choix de fichiers, ouvertes sans bloquer la régie (sous Wayland, une boîte
    /// bloquante figeait la fenêtre).
    dialogs: star_ui::dialogs::Dialogs<FilePick>,
    /// Cue Texte modifié dans ses réglages (n°, moment) : son image est refaite un court instant
    /// après la dernière frappe, et le cue à l'antenne prend la nouvelle tout de suite.
    text_dirty: Option<(usize, std::time::Instant)>,
}

/// Ce que deviennent les fichiers choisis dans une boîte de la Cuelist.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FilePick {
    AddFiles,
    AddFolder,
    /// Nouveau média du cue n°.
    Change(usize),
    /// Image de fond du cue Texte n°.
    TextBackground(usize),
}

fn media_filter() -> star_ui::dialogs::Filter {
    star_ui::dialogs::Filter::new(tr("Médias", "Media"), EXTENSIONS)
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Bouton GO, à droite du cue en attente ; éteint quand la conduite est terminée.
fn go_button(ui: &mut egui::Ui, rect: Rect, id: Id, enabled: bool) -> egui::Response {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter_at(rect.expand(1.0));
    let r = CornerRadius::same(6);
    let fill = if !enabled {
        PANEL_HI
    } else if resp.is_pointer_button_down_on() {
        GO.gamma_multiply(0.8)
    } else if resp.hovered() {
        GO.gamma_multiply(1.15)
    } else {
        GO
    };
    p.rect_filled(rect, r, fill);
    p.rect_stroke(rect, r, Stroke::new(1.0, Color32::from_black_alpha(110)), StrokeKind::Inside);
    let fg = if enabled { Color32::from_rgb(0x0c, 0x1a, 0x0e) } else { TEXT_DIM };
    let size = (rect.height() * 0.36).clamp(16.0, 32.0);
    p.text(rect.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, "GO", FontId::proportional(size), fg);
    p.text(rect.center() + vec2(0.0, size * 0.5 + 4.0), Align2::CENTER_CENTER, tr("Espace", "Space"), FontId::proportional(11.0), fg.gamma_multiply(0.7));
    resp
}

/// Flèche noire sur pastille orange (enchaîner), ou barre grise (arrêter et attendre le GO).
fn follow_icon(p: &egui::Painter, r: Rect, chained: bool, hovered: bool) {
    let c = r.center();
    if chained {
        p.rect_filled(r, CornerRadius::same(3), ACCENT);
        let ink = Color32::BLACK;
        p.line_segment([pos2(c.x, r.top() + 3.5), pos2(c.x, r.bottom() - 7.0)], Stroke::new(2.5, ink));
        p.add(egui::Shape::convex_polygon(vec![pos2(c.x - 5.0, r.bottom() - 8.0), pos2(c.x + 5.0, r.bottom() - 8.0), pos2(c.x, r.bottom() - 3.0)], ink, Stroke::NONE));
    } else {
        let col = if hovered { TEXT } else { TEXT_DIM };
        p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, col.gamma_multiply(0.6)), StrokeKind::Inside);
        p.line_segment([pos2(r.left() + 4.5, c.y), pos2(r.right() - 4.5, c.y)], Stroke::new(2.5, col));
    }
}

enum CueAction {
    Standby,
    Play,
    Remove,
    Follow(CueFollow),
    Loop(bool),
    Edit,
    Rename,
    Info,
    Go,
}

impl Cuelist {
    pub fn to_data(&self) -> CuelistData {
        CuelistData { cues: self.cues.clone(), loop_all: self.loop_all }
    }

    pub fn load_data(&mut self, d: &CuelistData) {
        self.cues = d.cues.clone();
        for c in &mut self.cues {
            super::text_cue::ensure(c);
        }
        self.loop_all = d.loop_all;
        self.standby = 0;
        self.running = None;
        self.at_end = false;
        self.editor = None;
    }

    /// Projet d'avant la suppression du Lecteur : sa playlist devient des cues enchaînés,
    /// avec sa transition, à la suite de la conduite.
    pub fn import_lecteur(&mut self, d: &crate::project::LecteurData) {
        if d.items.is_empty() {
            return;
        }
        if self.cues.is_empty() {
            self.loop_all = d.loop_all;
        }
        for it in &d.items {
            let mut c = CueData::new(it.path.clone());
            c.clip = it.clip.clone();
            c.transition = d.transition;
            c.follow = CueFollow::Continue;
            self.cues.push(c);
        }
    }

    /// Bouclage de la conduite, pour les touches qui le basculent.
    pub fn looping(&self) -> bool {
        self.loop_all
    }

    /// Cue qui suit `i` (None : fin de la conduite).
    fn next_index(&self, i: usize) -> Option<usize> {
        let n = self.cues.len();
        if i + 1 < n {
            Some(i + 1)
        } else if self.loop_all && n > 0 {
            Some(0)
        } else {
            None
        }
    }

    /// Cue qui précède `i` dans l'ordre de lecture (le dernier avant le premier si la conduite boucle).
    fn prev_index(&self, i: usize) -> Option<usize> {
        if i > 0 {
            Some(i - 1)
        } else if self.loop_all && !self.cues.is_empty() {
            Some(self.cues.len() - 1)
        } else {
            None
        }
    }

    pub fn add(&mut self, files: impl IntoIterator<Item = PathBuf>, at: Option<usize>) {
        let mut new: Vec<CueData> = Vec::new();
        for f in files {
            if f.is_dir() {
                let Ok(rd) = std::fs::read_dir(&f) else { continue };
                let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
                v.sort_by_key(|p| p.to_string_lossy().to_lowercase());
                new.extend(v.into_iter().filter(|p| is_media(p) && super::media_editor::is_readable(p)).map(CueData::new));
            } else if is_media(&f) && super::media_editor::is_readable(&f) {
                new.push(CueData::new(f));
            }
        }
        let at = at.unwrap_or(self.cues.len()).min(self.cues.len());
        self.cues.splice(at..at, new);
    }

    pub fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.add(dropped, None);
        }
    }

    /// Lance le cue `i` sur la sortie.
    fn play(&mut self, i: usize, out: &mut OutputLink) {
        // Cue Texte : son image a pu être effacée du cache (dossier temporaire vidé).
        if let Some(c) = self.cues.get_mut(i) {
            super::text_cue::ensure(c);
        }
        let Some(c) = self.cues.get(i) else { return };
        match &c.path {
            Some(p) => out.send(Command::Load {
                path: p.to_string_lossy().into_owned(),
                paused: false,
                looping: c.clip.sound.looping,
                clip: c.clip.clone(),
                // La dernière image reste jusqu'au cue suivant ; la fin est quand même
                // signalée : un cue qui enchaîne lance le suivant sans passer par le noir (même
                // réglé ainsi ou sorti de sa boucle en cours de lecture).
                hold: true,
                signal_end: true,
                transition: c.transition,
            }),
            None => out.send(Command::Stop),
        }
        out.claim(Owner::Cuelist);
        self.running = Some(i);
        self.at_end = false;
        self.seen_end = out.state.ended;
    }

    /// Nouvelle sortie : son compteur de fins repart de zéro (ce n'est pas la fin du cue).
    pub fn output_restarted(&mut self, out: &OutputLink) {
        self.seen_end = out.state.ended;
    }

    /// Sortie relancée : le cue qui passait revient, à l'endroit où il en était, en pause s'il
    /// l'était. Arrivé au bout, sa dernière image revient en pause (le GO lance le suivant).
    pub fn resume_after_restart(&mut self, out: &mut OutputLink, time: f64, paused: bool) {
        let Some(i) = self.running else { return };
        let Some(c) = self.cues.get(i) else { return };
        let Some(p) = &c.path else { return };
        let at_end = self.at_end;
        let mut clip = c.clip.clone();
        if time > 0.0 {
            clip.sound.start = if at_end { (time - 0.1).max(0.0) } else { time };
            clip.sound.fade_in = 0.0;
        }
        out.send(Command::Load {
            path: p.to_string_lossy().into_owned(),
            paused: paused || at_end,
            looping: c.clip.sound.looping,
            clip,
            hold: true,
            signal_end: true,
            transition: Default::default(),
        });
        out.claim(Owner::Cuelist);
        self.seen_end = out.state.ended;
        self.at_end = at_end;
    }

    /// GO : reprend si en pause, sinon lance le cue en attente et passe au suivant.
    fn go(&mut self, out: &mut OutputLink) {
        if !super::go_allowed() {
            return;
        }
        self.advance(out);
    }

    /// GO sans la protection contre le double appui (enchaînement automatique).
    fn advance(&mut self, out: &mut OutputLink) {
        if out.state.paused && out.state.current.is_some() && !self.at_end && self.running.is_some() {
            out.send(Command::Play);
            return;
        }
        if self.standby < self.cues.len() {
            let i = self.standby;
            self.play(i, out);
            self.standby = self.next_index(i).unwrap_or(self.cues.len());
        }
    }

    /// Le cue en attente est ouvert d'avance sur la sortie : le GO part sans attendre le fichier.
    /// Seulement pour une coupe ou un fondu enchaîné (le fondu au noir laisse le temps de charger).
    fn sync_prepare(&mut self, out: &mut OutputLink) {
        if !out.state.ready || out.state.slide.is_some() {
            return;
        }
        let Some(c) = self.cues.get(self.standby) else { return };
        let Some(p) = &c.path else { return };
        let quick = c.transition.kind != TransitionKind::Black;
        if !quick || c.clip.sound.fade_in > 0.0 {
            return;
        }
        let key = (p.to_string_lossy().into_owned(), c.clip.sound.looping, c.clip.clone(), out.generation);
        if self.prepared.as_ref() != Some(&key) {
            out.send(Command::Prepare { path: key.0.clone(), looping: key.1, clip: key.2.clone() });
            self.prepared = Some(key);
        }
    }

    /// Arrêter : la Cuelist s'arrête ; la sortie ne passe au noir que si elle passait la Cuelist.
    fn stop(&mut self, out: &mut OutputLink) {
        out.stop_if(Owner::Cuelist);
        self.running = None;
        self.at_end = false;
    }

    fn step(&mut self, d: i32) {
        let n = self.cues.len() as i32;
        if self.loop_all && n > 0 {
            self.standby = (self.standby.min(n as usize - 1) as i32 + d).rem_euclid(n) as usize;
        } else {
            self.standby = (self.standby as i32 + d).clamp(0, n) as usize;
        }
    }

    fn toggle_pause(&mut self, out: &mut OutputLink) {
        if out.state.current.is_some() {
            out.send(if out.state.paused { Command::Play } else { Command::Pause });
        }
    }

    /// Commande OSC « cuelist/… ».
    /// État publié par OSC.
    pub fn osc_state(&self) -> crate::osc::CuelistState {
        let name = |i: usize| self.cues.get(i).map(|c| c.name.clone()).unwrap_or_default();
        crate::osc::CuelistState {
            cues: self.cues.len(),
            standby: if self.standby < self.cues.len() { self.standby + 1 } else { 0 },
            standby_name: name(self.standby),
            standby_comment: self.cues.get(self.standby).map(|c| c.comment.clone()).unwrap_or_default(),
            running: self.running.map(|i| i + 1).unwrap_or(0),
            looping: self.loop_all,
            running_name: self.running.map(name).unwrap_or_default(),
        }
    }

    pub fn handle_osc(&mut self, cmd: &str, m: &crate::osc::Msg, out: &mut OutputLink) {
        match cmd {
            "go" => self.go(out),
            "stop" => self.stop(out),
            "pause" => out.send(Command::Pause),
            "play" | "resume" => out.send(Command::Play),
            "toggle" => self.toggle_pause(out),
            "next" => self.step(1),
            "prev" => self.step(-1),
            "standby" => {
                if let Some(i) = m.f64().filter(|v| *v >= 1.0) {
                    self.standby = (i as usize - 1).min(self.cues.len());
                }
            }
            // Lance tout de suite le cue n° i (ancien « lecteur/goto »).
            "goto" => {
                if let Some(i) = m.f64().filter(|v| *v >= 1.0).map(|v| v as usize - 1).filter(|i| *i < self.cues.len()) {
                    self.standby = i;
                    self.go(out);
                }
            }
            "loop" => self.loop_all = m.flag(),
            // Transition du cue en attente.
            "transition" => {
                let Some(c) = self.cues.get_mut(self.standby) else { return };
                if let Some(k) = m.text().and_then(|t| TransitionKind::from_name(&t)) {
                    c.transition.kind = k;
                }
                if let Some(rosc::OscType::Float(s)) = m.args.get(1) {
                    c.transition.secs = (*s as f64).clamp(0.1, 10.0);
                }
            }
            _ => {}
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, out: &mut OutputLink, typing: bool) {
        if !typing {
            let none = egui::Modifiers::NONE;
            let (go, pause, up, down) = ui.input_mut(|i| {
                (star_ui::widgets::consume_press(i, Key::Space), star_ui::widgets::consume_press(i, Key::P), i.consume_key(none, Key::ArrowUp), i.consume_key(none, Key::ArrowDown))
            });
            if go {
                self.go(out);
            }
            if pause {
                self.toggle_pause(out);
            }
            if up {
                self.step(-1);
            }
            if down {
                self.step(1);
            }
        }
        self.layout(ui, out);
    }

    /// Suivi de la sortie à chaque image : fin du cue en cours (enchaîner ou garder la dernière
    /// image), sortie coupée ailleurs, boucle changée pendant la lecture, cue suivant préparé.
    /// Appelé quel que soit l'onglet affiché, même fenêtre réduite.
    pub fn tick(&mut self, out: &mut OutputLink) {
        let len = self.cues.len();
        // Conduite en boucle : après le dernier cue, le premier attend.
        if self.loop_all && len > 0 && self.standby >= len {
            self.standby = 0;
        }
        // Fin du cue en cours : enchaînement s'il est réglé ainsi, sinon sa dernière image
        // reste et le prochain GO lance le cue en attente.
        if out.state.ended != self.seen_end {
            self.seen_end = out.state.ended;
            if let Some(i) = self.running.filter(|_| out.state.slide.is_none()) {
                let chained = self.cues.get(i).is_some_and(|c| c.follow == CueFollow::Continue);
                let black = self.cues.get(i).is_some_and(|c| c.end_black);
                self.at_end = true;
                if !chained && black {
                    // Réglé « passer au noir » : la dernière image ne reste pas.
                    self.stop(out);
                } else if chained {
                    if self.standby < len && self.next_index(i) == Some(self.standby) {
                        self.advance(out);
                    } else {
                        // Un cue qui enchaîne sans suite : la sortie passe au noir.
                        self.stop(out);
                    }
                }
            } else {
                self.running = None;
            }
        }
        if out.state.current.is_none() && out.state.ended == self.seen_end && self.running.is_some() && !out.state.paused {
            // Sortie coupée ailleurs (NOIR, autre module) : plus de cue en cours.
            if out.state.slide.is_some() {
                self.running = None;
            }
        }
        // Boucle ou réglages changés depuis la liste : le cue à l'antenne suit tout de suite
        // (boucle décochée : il va au bout, puis enchaîne ou s'arrête).
        if let Some(i) = self.clip_changed.take() {
            if self.running == Some(i) && out.state.current.is_some() {
                if let Some(c) = self.cues.get(i) {
                    out.send(Command::SetClip { clip: c.clip.clone() });
                }
            }
        }
        // Cue Texte : images refaites à la définition de l'écran de sortie, et après une
        // modification (le cue à l'antenne passe tout de suite au nouveau texte, sans transition).
        if let Some(m) = &out.state.monitor {
            if super::text_cue::set_output_size(m.width, m.height) {
                for c in &mut self.cues {
                    super::text_cue::ensure(c);
                }
            }
        }
        if let Some((i, at)) = self.text_dirty {
            if at.elapsed() >= std::time::Duration::from_millis(300) {
                self.text_dirty = None;
                let changed = self.cues.get_mut(i).is_some_and(super::text_cue::ensure);
                let on_air = self.running == Some(i) && out.state.current.is_some() && out.state.owner == Some(Owner::Cuelist);
                if let (true, true, Some(c)) = (changed, on_air, self.cues.get(i)) {
                    if let Some(p) = &c.path {
                        let mut clip = c.clip.clone();
                        clip.sound.fade_in = 0.0;
                        out.send(Command::Load {
                            path: p.to_string_lossy().into_owned(),
                            paused: out.state.paused,
                            looping: c.clip.sound.looping,
                            clip,
                            hold: true,
                            signal_end: true,
                            transition: Default::default(),
                        });
                    }
                }
            }
        }
        self.sync_prepare(out);
    }

    fn layout(&mut self, ui: &mut egui::Ui, out: &mut OutputLink) {
        // L'aperçu (CURRENT, NEXT) est dans la colonne de droite de la fenêtre, commune aux onglets.
        let full = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| self.main(ui, out, full));
        ui.allocate_rect(full, Sense::hover());
        self.editor_window(ui.ctx(), out);
    }

    /// La conduite : cue en cours, cue en attente, GO, transport, transition, modes et liste.
    fn main(&mut self, ui: &mut egui::Ui, out: &mut OutputLink, area: Rect) {
        let len = self.cues.len();
        self.standby = self.standby.min(len);
        let standby = self.standby;
        let s = out.state.clone();
        let running = self.running.filter(|_| s.current.is_some());
        let at_end = self.at_end && running.is_some();
        let paused = s.paused && running.is_some() && !at_end;

        egui::Frame::new().fill(PANEL).corner_radius(6).inner_margin(8).show(ui, |ui| {
            let width = area.width() - 16.0;
            ui.set_width(width);
            ui.set_min_height(area.height() - 16.0);
            ui.horizontal(|ui| {
                let add = add_button(ui, tr("Ajouter des médias", "Add media"), true);
                egui::Popup::menu(&add).show(|ui| {
                    let free = self.dialogs.open.is_none();
                    if ui.add_enabled(free, egui::Button::new(tr("Des fichiers…", "Files…"))).clicked() {
                        ui.close();
                        self.dialogs.show(ui.ctx(), FilePick::AddFiles, star_ui::dialogs::Kind::OpenMany(media_filter()));
                    }
                    if ui.add_enabled(free, egui::Button::new(tr("Un dossier…", "A folder…"))).clicked() {
                        ui.close();
                        self.dialogs.show(ui.ctx(), FilePick::AddFolder, star_ui::dialogs::Kind::Folder);
                    }
                    ui.separator();
                    if ui.button(tr("Un cue Noir", "A Black cue")).on_hover_text(tr("Coupe l'image (avec la transition du cue)", "Cuts the picture (with the cue's transition)")).clicked() {
                        ui.close();
                        self.cues.push(CueData::black());
                    }
                    if ui.button(tr("Un cue Texte", "A Text cue")).on_hover_text(tr("Un texte mis en forme sur un fond (titre, nom d'un intervenant…), réglé dans « Réglages… »", "Formatted text on a background (title, speaker's name…), set up in \"Settings…\"")).clicked() {
                        ui.close();
                        self.cues.push(super::text_cue::new_cue());
                        self.editor = Some(self.cues.len() - 1);
                        self.raise_editor = true;
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.selectable_label(!self.hide_preview, tr("Aperçu", "Preview")).on_hover_text(tr("Afficher ou masquer l'aperçu (CURRENT, NEXT)", "Show or hide the preview (CURRENT, NEXT)")).clicked() {
                        self.hide_preview = !self.hide_preview;
                    }
                    let count = if len == 1 { tr("1 cue", "1 cue").to_string() } else { format!("{len} cues") };
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(count).color(TEXT_DIM));
                    });
                });
            });

            // Média en cours, façon QLab : durée, temps écoulé, barre et temps restant (ambre en pause).
            let idle_fill = Color32::from_rgb(0x1c, 0x1c, 0x20);
            let (run_col, run_fill) = if paused {
                (ACCENT, Color32::from_rgb(0x24, 0x1e, 0x12))
            } else if running.is_some() {
                (GO, Color32::from_rgb(0x14, 0x22, 0x16))
            } else {
                (TEXT_DIM, idle_fill)
            };
            let run_title = if paused {
                tr("EN PAUSE", "PAUSED")
            } else if at_end {
                tr("FIN DU MÉDIA", "END OF MEDIA")
            } else if running.is_some() {
                tr("EN COURS", "PLAYING")
            } else {
                tr("À L'ANTENNE", "ON AIR")
            };
            let cur = running.and_then(|i| self.cues.get(i).map(|c| (i, c.name.clone(), c.clip.sound.looping)));
            // Cue coupé : temps et barre comptés entre ses points d'entrée et de sortie.
            let span = running.and_then(|i| self.cues.get(i)).map(|c| cue_span(c, s.duration)).unwrap_or((0.0, 0.0));
            let (mut t, dur) = if cur.is_some() && s.duration > 0.0 { ((s.time - span.0).clamp(0.0, span.1 - span.0), span.1 - span.0) } else { (0.0, 0.0) };
            let mut seek = None;
            egui::Frame::new().fill(run_fill).stroke(Stroke::new(1.0, run_col.gamma_multiply(0.7))).corner_radius(4).inner_margin(6).show(ui, |ui| {
                ui.set_width(width - 12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(run_title).small().strong().color(run_col));
                    if paused {
                        ui.label(RichText::new(tr("P ou GO pour reprendre", "P or GO to resume")).small().color(TEXT_DIM));
                    } else if at_end {
                        ui.label(RichText::new(tr("dernière image à l'écran, GO pour la suite", "last frame on screen, GO for the next one")).small().color(TEXT_DIM));
                    }
                    if cur.as_ref().is_some_and(|c| c.2) {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 10.0), Sense::hover());
                        loop_icon(ui.painter(), r, run_col);
                    }
                    // Temps écoulé et restant sur la ligne du titre : la carte tient en deux lignes et la barre.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let rest = if dur > 0.0 {
                            format!("-{}", super::timefmt::fmt((dur - t).max(0.0), s.video_fps))
                        } else if cur.is_some() {
                            "∞".into()
                        } else {
                            format!("-{}", super::timefmt::fmt(0.0, 0.0))
                        };
                        let tip = if dur > 0.0 { trf!("Durée {}", "Duration {}", super::timefmt::fmt(dur, s.video_fps)) } else if cur.is_some() { tr("Image fixe", "Still image").into() } else { tr("Rien à l'antenne", "Nothing on air").into() };
                        ui.label(RichText::new(rest).monospace().size(15.0).strong().color(if cur.is_some() { Color32::WHITE } else { TEXT_DIM })).on_hover_text(&tip);
                        ui.label(RichText::new(format!("{} /", super::timefmt::fmt(t, s.video_fps))).monospace().size(15.0).color(TEXT_DIM)).on_hover_text(tip);
                    });
                });
                let name = cur.as_ref().map(|(i, n, _)| format!("{}  {}", i + 1, n)).unwrap_or_else(|| tr("Rien", "Nothing").into());
                ui.add(egui::Label::new(RichText::new(name).strong().size(15.0).color(run_col)).truncate());
                // Barre de lecture : un clic ou un glisser (appliqué au relâché) déplace la lecture.
                let (hit, bar) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::click_and_drag());
                let r = Rect::from_center_size(hit.center(), vec2(hit.width(), 8.0));
                let frac_at = |x: f32| ((x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0) as f64;
                if dur > 0.0 {
                    if let Some(p) = bar.interact_pointer_pos() {
                        if bar.dragged() {
                            t = frac_at(p.x) * dur;
                        }
                        if bar.clicked() || bar.drag_stopped() {
                            seek = Some(frac_at(p.x) * dur);
                            t = frac_at(p.x) * dur;
                        }
                    }
                    if bar.hovered() || bar.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                }
                ui.painter().rect_filled(r, CornerRadius::same(3), Color32::from_black_alpha(120));
                if dur > 0.0 {
                    let w = r.width() * (t / dur).clamp(0.0, 1.0) as f32;
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w, r.height())), CornerRadius::same(3), run_col);
                    if bar.hovered() || bar.dragged() {
                        ui.painter().circle_filled(pos2(r.left() + w, r.center().y), 5.0, Color32::WHITE);
                    }
                }
            });
            if let Some(sec) = seek {
                out.send(Command::Seek { seconds: span.0 + sec });
                self.at_end = false;
            }

            // Cue en attente : ce que le prochain GO va lancer.
            let chained_from = self.prev_index(standby).filter(|_| standby < len).filter(|p| self.cues[*p].follow == CueFollow::Continue);
            let next_name = self.next_index(standby).filter(|_| standby < len).and_then(|n| self.cues.get(n).map(|c| (n, c.name.clone())));
            // GO à droite du cue en attente : on voit ce qui part et on appuie au même endroit.
            let go_w = (width * 0.28).clamp(110.0, 170.0);
            let ready = paused || standby < len;
            let go_tip = if paused { tr("Reprend le cue en pause", "Resumes the paused cue") } else { tr("Lance le cue en attente et passe au suivant (barre d'espace)", "Plays the standby cue and moves to the next one (space bar)") };
            ui.horizontal(|ui| {
                let card = egui::Frame::new()
                    .fill(idle_fill)
                    .stroke(Stroke::new(1.0, if standby < len { ACCENT.gamma_multiply(0.7) } else { BORDER }))
                    .corner_radius(4)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(width - 18.0 - go_w - ui.spacing().item_spacing.x);
                        ui.set_min_height(96.0 - 18.0);
                        // La rangée est horizontale : la carte, elle, s'empile de haut en bas.
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            let title = if chained_from.is_some() { tr("ENCHAÎNÉ", "CHAINED") } else { tr("SUIVANT", "NEXT") };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(title).small().strong().color(if standby < len { ACCENT } else { TEXT_DIM }));
                                if let Some(p) = chained_from {
                                    ui.label(RichText::new(trf!("part seul à la fin du cue {}", "starts by itself at the end of cue {}", p + 1)).small().color(TEXT_DIM));
                                }
                            });
                            match self.cues.get(standby) {
                                Some(c) => {
                                    ui.add(egui::Label::new(RichText::new(format!("{}  {}", standby + 1, c.name)).strong().size(18.0).color(ACCENT)).truncate());
                                    let next = match &next_name {
                                        Some((n, name)) if *n == 0 && standby + 1 == len => trf!("Ensuite : retour au début, {}  {}", "Then: back to the start, {}  {}", n + 1, name),
                                        Some((n, name)) => trf!("Ensuite : {}  {}", "Then: {}  {}", n + 1, name),
                                        None => tr("Dernier cue de la conduite", "Last cue of the cuelist").into(),
                                    };
                                    ui.add(egui::Label::new(RichText::new(next).small().color(TEXT_DIM)).truncate());
                                }
                                None => {
                                    let txt = if len == 0 { tr("Ajoutez des médias à la conduite", "Add media to the cuelist") } else { tr("Fin de la conduite", "End of the cuelist") };
                                    ui.label(RichText::new(txt).size(18.0).color(TEXT_DIM));
                                    ui.label(RichText::new(tr("Cliquez sur un cue pour le mettre en attente", "Click a cue to put it on standby")).small().color(TEXT_DIM));
                                }
                            }
                        });
                    });
                let (go_r, _) = ui.allocate_exact_size(vec2(go_w, card.response.rect.height()), Sense::hover());
                if go_button(ui, go_r, ui.make_persistent_id("cl-go"), ready).on_hover_text(go_tip).clicked() {
                    self.go(out);
                }
            });

            // Précédent, pause, arrêter, suivant.
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let gap = 6.0;
            let w = (row.width() - 3.0 * gap) / 4.0;
            let labels = w >= 100.0;
            let label = |t: &'static str| labels.then_some(t);
            let cell = |k: f32| Rect::from_min_size(pos2(row.left() + k * (w + gap), row.top()), vec2(w, row.height()));
            if transport_button(ui, cell(0.0), "cl-prev", TransportIcon::Prev, label(tr("Précédent", "Previous")), PANEL_HI, TEXT)
                .on_hover_text(tr("Précédent : met le cue précédent en attente, sans le lancer (flèche Haut)", "Previous: puts the previous cue on standby without playing it (Up arrow)"))
                .clicked()
            {
                self.step(-1);
            }
            let (picon, plabel, pfill, pfg) = if paused {
                (TransportIcon::Play, tr("Reprendre", "Resume"), ACCENT.gamma_multiply(0.85), Color32::BLACK)
            } else {
                (TransportIcon::Pause, "Pause", PANEL_HI, if running.is_some() { TEXT } else { TEXT_DIM })
            };
            if transport_button(ui, cell(1.0), "cl-pause", picon, label(plabel), pfill, pfg).on_hover_text(tr("Pause / reprise (P)", "Pause / resume (P)")).clicked() {
                self.toggle_pause(out);
            }
            if transport_button(ui, cell(2.0), "cl-stop", TransportIcon::Stop, label(tr("Arrêter", "Stop")), STOP.gamma_multiply(0.75), Color32::WHITE)
                .on_hover_text(tr("Arrêter : écran noir", "Stop: black screen"))
                .clicked()
            {
                self.stop(out);
            }
            if transport_button(ui, cell(3.0), "cl-next", TransportIcon::Next, label(tr("Suivant", "Next")), PANEL_HI, TEXT)
                .on_hover_text(tr("Suivant : met le cue suivant en attente, sans le lancer (flèche Bas)", "Next: puts the next cue on standby without playing it (Down arrow)"))
                .clicked()
            {
                self.step(1);
            }

            // Bouclage de la conduite.
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            if mode_chip(ui, row, "cl-loop-all", self.loop_all, tr("Boucler la conduite", "Loop the cuelist")).on_hover_text(tr("Après le dernier cue, reprendre au premier", "After the last cue, start again from the first")).clicked() {
                self.loop_all = !self.loop_all;
            }

            // Transition du cue en attente (chaque cue garde la sienne).
            let mut to_all = None;
            ui.horizontal_wrapped(|ui| {
                match self.cues.get_mut(standby) {
                    Some(c) => {
                        ui.label(RichText::new(trf!("Entrée du cue {}", "Cue {} entry", standby + 1)).color(TEXT_DIM))
                            .on_hover_text(tr("Transition jouée au lancement de ce cue (le cue en attente). Chaque cue garde la sienne : après le GO, ces boutons règlent le cue suivant.", "Transition played when this cue starts (the standby cue). Each cue keeps its own: after GO, these buttons set the next cue."));
                        super::transition::picker(ui, "cue-standby", &mut c.transition, crate::project::TRANSITION_MAX_SECS);
                        if ui.small_button(tr("À tous", "To all")).on_hover_text(tr("Donner cette transition à tous les cues de la conduite", "Give this transition to every cue in the cuelist")).clicked() {
                            to_all = Some(c.transition);
                        }
                        // Le fondu d'entrée réglé dans le cue l'emporte : il part toujours du noir.
                        if c.clip.sound.fade_in > 0.0 && c.path.is_some() {
                            ui.label(RichText::new(trf!("(fondu d'entrée du cue {:.1} s : part du noir)", "(cue fade-in {:.1} s: starts from black)", c.clip.sound.fade_in)).small().color(METER_MID))
                                .on_hover_text(tr("Ce cue a un fondu d'entrée (Réglages du cue) : il part du noir quelle que soit la transition choisie ici. Mettez son fondu d'entrée à 0 pour utiliser la transition choisie ici.", "This cue has a fade-in (Cue settings): it starts from black whatever transition is chosen here. Set its fade-in to 0 to use the transition chosen here."));
                        }
                    }
                    None => {
                        ui.label(RichText::new(tr("Transition : mettez un cue en attente pour la régler", "Transition: put a cue on standby to set it")).color(TEXT_DIM));
                    }
                }
            });
            if let Some(tr) = to_all {
                for c in &mut self.cues {
                    c.transition = tr;
                }
            }
            ui.add_space(2.0);

            self.list(ui, running, &s);
        });
    }

    /// NEXT, dans la colonne d'aperçu : le cue que le prochain GO (ou le prochain enchaînement)
    /// va lancer, cadre vert, avec son nom et ses remarques.
    /// Vignettes en cours de fabrication (journal des pertes d'images).
    pub fn thumbs_pending(&self) -> usize {
        self.thumbs.pending()
    }

    /// L'aperçu NEXT lit le cue en attente (petit lecteur à part).
    pub fn previewing(&self) -> bool {
        self.preview.state.missing.is_none() && self.cues.get(self.standby).is_some_and(|c| c.path.is_some())
    }

    pub fn next_preview(&mut self, ui: &mut egui::Ui, img: egui::Vec2) {
        let next = self.cues.get(self.standby).map(|c| (c.path.clone(), c.name.clone(), c.clip.clone()));
        {
            ui.label(RichText::new("NEXT").strong().color(GO));
            let rect = super::preview::next_frame(ui, img);
            match &next {
                Some((Some(p), name, clip)) => {
                    let ctx = ui.ctx().clone();
                    // Aperçu navigable : le cue s'ouvre sur son point d'entrée (pas pendant l'édition).
                    if self.editor.is_none() {
                        self.preview.open(&ctx, p, clip.sound.start);
                    }
                    let thumb = self.thumbs.get(&ctx, p).cloned();
                    if self.preview.state.missing.is_none() || thumb.is_some() {
                        super::media_editor::preview_image(ui, &mut self.preview, p, rect, thumb.as_ref(), clip.rotation());
                    } else {
                        let txt = if self.thumbs.failed(p) { tr("pas d'aperçu", "no preview") } else { "…" };
                        super::preview::note(ui, rect, txt);
                    }
                    if self.preview.state.missing.is_none() && !super::media_editor::is_image(p) && self.editor.is_none() {
                        // Barre de la partie jouée du cue (de son entrée à sa sortie).
                        super::media_editor::scrub_bar(ui, "cl-next-scrub", &mut self.preview, p, clip, true);
                    }
                    ui.horizontal(|ui| {
                        if clip.sound.looping {
                            let (r, _) = ui.allocate_exact_size(vec2(18.0, 10.0), Sense::hover());
                            loop_icon(ui.painter(), r, ACCENT);
                        }
                        ui.add(egui::Label::new(RichText::new(format!("{}  {}", self.standby + 1, name)).strong().size(15.0)).truncate());
                    });
                    if clip.rotation() != 0 {
                        ui.label(RichText::new(trf!("Rotation {}°", "Rotation {}°", clip.rotation())).small().color(TEXT_DIM));
                    }
                }
                Some((None, name, _)) => {
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, tr("■ Noir", "■ Black"), FontId::proportional(16.0), TEXT_DIM);
                    ui.label(RichText::new(format!("{}  {}", self.standby + 1, name)).strong().size(15.0));
                }
                None => {
                    ui.label(RichText::new(tr("Fin de la conduite", "End of the cuelist")).color(TEXT_DIM));
                }
            }
            // Volet des remarques du cue en attente : la régie les a sous les yeux avant le GO.
            if let Some(c) = self.cues.get_mut(self.standby) {
                ui.add_space(4.0);
                ui.label(RichText::new(tr("REMARQUES", "NOTES")).small().strong().color(TEXT_DIM));
                ui.add(
                    egui::TextEdit::multiline(&mut c.comment)
                        .id_salt("cl-standby-comment")
                        .hint_text(tr("Remarques sur ce cue (top, consigne, réglage…)", "Notes on this cue (cue point, instruction, setting…)"))
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
            }
        }
    }

    /// La conduite : clic = mettre en attente, double-clic = GO sur ce cue, glisser = changer l'ordre.
    fn list(&mut self, ui: &mut egui::Ui, running: Option<usize>, s: &crate::link::OutputState) {
        let standby = self.standby;
        let len = self.cues.len();
        let mut moved: Option<(usize, usize)> = None;
        let mut action: Option<(usize, CueAction)> = None;
        // Cadence des vidéos (lue avec la vignette, quelques-unes à la fois) : affichée quand
        // elle ne tombe pas juste sur la fréquence de l'écran de sortie (saccades possibles).
        let hz = s.monitor.as_ref().map(|m| m.refresh_hz).filter(|hz| *hz > 1.0).or((s.display_fps > 1.0).then_some(s.display_fps));
        let ctx = ui.ctx().clone();
        let mut pending = self.thumbs.pending();
        // (cadence, rattrapée par un recalage de vitesse de moins de 1 %).
        let odd_fps: Vec<Option<(f64, bool)>> = self
            .cues
            .iter()
            .map(|c| {
                let p = c.path.as_deref().filter(|p| !super::media_editor::is_image(p))?;
                let hz = hz?;
                if !self.thumbs.known(p) {
                    if pending >= 4 {
                        return None;
                    }
                    pending += 1;
                    self.thumbs.get(&ctx, p);
                }
                let f = self.thumbs.fps(p)?;
                // Juste à 0,05 % près, sinon affichée : en orange si elle saccade, en gris si la
                // sortie la recale (23,976 i/s sur 120 Hz : vitesse ajustée de 0,1 %).
                use crate::output::refresh::{exact, fits};
                let exactly = exact(f, hz) || exact(hz, f);
                (!exactly).then_some((f, fits(f, hz) || fits(hz, f)))
            })
            .collect();
        egui::ScrollArea::vertical().id_salt("cl-list").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut rows: Vec<Rect> = Vec::with_capacity(len);
            for (i, c) in self.cues.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                rows.push(rect);
                let row = ui.interact(rect, ui.make_persistent_id(("cl-row", i)), Sense::click_and_drag());
                let grip_r = Rect::from_min_max(rect.min, pos2(rect.left() + 38.0, rect.bottom()));
                let grip = ui
                    .interact(grip_r, ui.make_persistent_id(("cl-grip", i)), Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text(tr("Glisser pour déplacer ce cue", "Drag to move this cue"));
                let grip_hovered = grip.hovered();
                let resp = row.union(grip);
                let resp = if c.comment.trim().is_empty() { resp } else { resp.on_hover_text(c.comment.trim()) };
                let p = ui.painter_at(rect);
                let is_standby = i == standby;
                let is_running = running == Some(i);
                if is_standby {
                    p.rect_filled(rect, CornerRadius::same(3), ACCENT.gamma_multiply(0.18));
                    p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), CornerRadius::same(1), ACCENT);
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(3), PANEL_HI);
                }
                let (a, b) = cue_span(c, s.duration);
                // Avancement du cue qui passe : fond teinté derrière le nom, barre et tête de lecture
                // par-dessus (après le nom, plus bas).
                let progress = (is_running && b > a).then(|| ((s.time - a) / (b - a)).clamp(0.0, 1.0) as f32);
                if let Some(frac) = progress {
                    cue_progress_back(&p, rect, frac);
                }
                let col = if is_running { GO } else if is_standby { ACCENT } else { TEXT };
                if grip_hovered && !is_standby {
                    for dx in [10.0, 14.0] {
                        for dy in [-4.0, 0.0, 4.0] {
                            p.circle_filled(pos2(rect.left() + dx, rect.center().y + dy), 1.3, TEXT);
                        }
                    }
                } else if is_standby {
                    p.text(pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, "▶", FontId::proportional(11.0), ACCENT);
                }
                p.text(pos2(rect.left() + 34.0, rect.center().y), Align2::RIGHT_CENTER, format!("{}", i + 1), FontId::monospace(12.0), TEXT_DIM);
                let follow_r = Rect::from_center_size(pos2(rect.left() + 47.0, rect.center().y), vec2(18.0, 18.0));
                let fresp = ui.interact(follow_r, ui.make_persistent_id(("cl-follow", i)), Sense::click());
                let chained = c.follow == CueFollow::Continue;
                follow_icon(&p, follow_r, chained, fresp.hovered());
                let tip = if chained {
                    tr("Enchaîner : à la fin, le cue suivant part tout seul (clic : arrêter)", "Chain: at the end, the next cue starts by itself (click: stop)")
                } else {
                    tr("Arrêter : à la fin, on attend le prochain GO (clic : enchaîner)", "Stop: at the end, wait for the next GO (click: chain)")
                };
                if fresp.on_hover_text(tip).clicked() {
                    action = Some((i, CueAction::Follow(if chained { CueFollow::Stop } else { CueFollow::Continue })));
                }

                // À droite : temps restant s'il passe, transition, boucle.
                let mut right = rect.right() - 4.0;
                let lr = Rect::from_center_size(pos2(right - 10.0, rect.center().y), vec2(20.0, 16.0));
                let lresp = ui.interact(lr, ui.make_persistent_id(("cl-loop", i)), Sense::click());
                let lc = if c.clip.sound.looping { ACCENT } else if lresp.hovered() || resp.hovered() { TEXT_DIM } else { BORDER };
                loop_icon(&p, Rect::from_center_size(lr.center(), vec2(16.0, 9.0)), lc);
                if lresp.on_hover_text(if c.clip.sound.looping { tr("En boucle (clic : une seule fois)", "Looping (click: play once)") } else { tr("Lire ce cue en boucle", "Loop this cue") }).clicked() {
                    action = Some((i, CueAction::Loop(!c.clip.sound.looping)));
                }
                right = lr.left() - 6.0;
                if c.transition.kind != TransitionKind::Cut {
                    let txt = c.transition.short_label();
                    let g = p.layout_no_wrap(txt, FontId::proportional(11.0), TEXT_DIM);
                    p.galley(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g.clone(), TEXT_DIM);
                    right -= g.size().x + 8.0;
                }
                if let (Some((f, nearly)), Some(hz)) = (odd_fps.get(i).copied().flatten(), hz) {
                    let txt = trf!("{} i/s", "{} fps", fmt_fps(f));
                    let col = if nearly { TEXT_DIM } else { METER_MID };
                    let g = p.layout_no_wrap(txt, FontId::proportional(11.0), col);
                    let r = Rect::from_min_size(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g.size());
                    p.galley(r.min, g, col);
                    let tip = if nearly {
                        let k = (hz / f).max(f / hz);
                        let pct = ((k / k.round()) - 1.0).abs() * 100.0;
                        trf!(
                            "Ce média est à {} i/s : presque un multiple de l'écran de sortie ({hz:.2} Hz). En synchro Automatique, \
                             « Mélange d'images » ou « Sur l'écran », CueStar ajuste sa vitesse de {pct:.2} % pour que chaque image \
                             tombe juste (jusqu'à la 1440p). En synchro « Sur le son », une image est doublée de temps en temps.",
                            "This media runs at {} fps: nearly a multiple of the output screen ({hz:.2} Hz). With Automatic, \
                             “Frame blending” or “On the screen” sync, CueStar adjusts its speed by {pct:.2} % so that every frame \
                             lands exactly (up to 1440p). With “On the sound” sync, a frame is repeated now and then.",
                            fmt_fps(f)
                        )
                    } else {
                        trf!(
                            "Ce média est à {} i/s : pas un multiple de l'écran de sortie ({hz:.2} Hz). Le mouvement peut saccader ; \
                             régler « FPS de sortie » (Préférences) sur une valeur qui tombe juste, ou garder la synchro « Mélange d'images ».",
                            "This media runs at {} fps: not a multiple of the output screen ({hz:.2} Hz). Motion may judder; \
                             set “Output FPS” (Preferences) to a value that matches, or keep the “Frame blending” sync.",
                            fmt_fps(f)
                        )
                    };
                    ui.interact(r, ui.make_persistent_id(("cl-fps", i)), Sense::hover()).on_hover_text(tip);
                    right = r.left() - 8.0;
                }
                if is_running && b > a {
                    let g = p.layout_no_wrap(format!("-{}", super::timefmt::fmt((b - s.time.max(a)).max(0.0), s.video_fps)), FontId::monospace(11.0), GO);
                    p.galley(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g.clone(), GO);
                    right -= g.size().x + 8.0;
                }
                let name_r = Rect::from_min_max(pos2(rect.left() + 62.0, rect.top() + 2.0), pos2(right, rect.bottom() - 2.0));
                // Cue édité (rotation, points, fondus, volume, EQ) : repère après le nom.
                let name = if c.text.is_some() { format!("Aa  {}", c.name) } else if c.path.is_none() { format!("■ {}", c.name) } else if c.clip.is_plain() { c.name.clone() } else { format!("{}  ✎", c.name) };
                let mut job = egui::text::LayoutJob::simple_singleline(name, FontId::proportional(13.5), col);
                // Commentaire après le nom, en plus discret (le texte entier en infobulle).
                if let Some(first) = c.comment.lines().map(str::trim).find(|l| !l.is_empty()) {
                    job.append(&format!("   {first}"), 0.0, egui::TextFormat { font_id: FontId::proportional(12.0), color: TEXT_DIM, italics: true, ..Default::default() });
                }
                job.wrap = egui::text::TextWrapping::truncate_at_width(name_r.width().max(10.0));
                let g = p.layout_job(job);
                p.galley(pos2(name_r.left(), rect.center().y - g.size().y / 2.0), g, col);
                if let Some(frac) = progress {
                    cue_progress_front(&p, rect, frac);
                }

                if resp.double_clicked() {
                    action = Some((i, CueAction::Go));
                } else if resp.clicked() {
                    action = Some((i, CueAction::Standby));
                }
                resp.dnd_set_drag_payload(CuePayload { index: i, name: c.name.clone() });
                resp.context_menu(|ui| {
                    if ui.button(tr("Lancer maintenant", "Play now")).clicked() {
                        action = Some((i, CueAction::Play));
                        ui.close();
                    }
                    if ui.button(tr("Renommer…", "Rename…")).clicked() {
                        action = Some((i, CueAction::Rename));
                        ui.close();
                    }
                    if ui.button(tr("Réglages…", "Settings…")).clicked() {
                        action = Some((i, CueAction::Edit));
                        ui.close();
                    }
                    if c.path.is_some() && c.text.is_none() && ui.button(tr("Informations sur le fichier…", "File information…")).clicked() {
                        action = Some((i, CueAction::Info));
                        ui.close();
                    }
                    if ui.button(tr("Retirer de la conduite", "Remove from the cuelist")).clicked() {
                        action = Some((i, CueAction::Remove));
                        ui.close();
                    }
                });
            }
            let rest = ui.available_rect_before_wrap();
            let rest = Rect::from_min_size(rest.min, vec2(rest.width(), rest.height().max(ROW_H)));
            ui.allocate_rect(rest, Sense::hover());

            // Point de dépôt d'après la position du pointeur parmi les lignes.
            let view = ui.clip_rect();
            if egui::DragAndDrop::has_payload_of_type::<CuePayload>(ui.ctx()) {
                if let Some(pt) = ui.ctx().pointer_latest_pos().filter(|p| view.contains(*p)) {
                    let at = rows.iter().filter(|r| r.center().y < pt.y).count();
                    let y = match (rows.get(at), rows.last()) {
                        (Some(r), _) => r.top() - 0.5,
                        (None, Some(r)) => r.bottom() + 0.5,
                        (None, None) => rest.top(),
                    };
                    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(2.0, EDIT));
                    if ui.input(|i| i.pointer.any_released()) {
                        if let Some(pl) = egui::DragAndDrop::take_payload::<CuePayload>(ui.ctx()) {
                            moved = Some((pl.index, at));
                        }
                    }
                }
                // Étiquette du cue glissé.
                if let (Some(pl), Some(p)) = (egui::DragAndDrop::payload::<CuePayload>(ui.ctx()), ui.ctx().pointer_interact_pos()) {
                    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("cl-drag")));
                    let g = painter.layout_no_wrap(format!("{}  {}", pl.index + 1, pl.name), FontId::proportional(13.0), Color32::WHITE);
                    let r = Rect::from_min_size(p + vec2(12.0, 8.0), g.size() + vec2(12.0, 6.0));
                    painter.rect_filled(r, CornerRadius::same(4), EDIT.gamma_multiply(0.9));
                    painter.galley(r.min + vec2(6.0, 3.0), g, Color32::WHITE);
                }
            }
            // Le cue en attente reste visible.
            let seen_id = ui.make_persistent_id("cl-standby-seen");
            if ui.data(|d| d.get_temp::<usize>(seen_id)) != Some(standby) {
                if let Some(r) = rows.get(standby) {
                    ui.scroll_to_rect(r.expand2(vec2(0.0, ROW_H)), None);
                }
                ui.data_mut(|d| d.insert_temp(seen_id, standby));
            }
            if len == 0 {
                ui.painter().text(rest.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, tr("Glissez ici des fichiers ou des dossiers.", "Drop files or folders here."), FontId::proportional(13.0), TEXT_DIM);
            }
        });

        if let Some((from, to)) = moved {
            if from < self.cues.len() {
                let c = self.cues.remove(from);
                let to = if to > from { to - 1 } else { to }.min(self.cues.len());
                self.cues.insert(to, c);
                // Le cue en attente et celui en cours suivent leur cue.
                let fix = |k: usize| if k == from { to } else if from < k && k <= to { k - 1 } else if to <= k && k < from { k + 1 } else { k };
                self.standby = fix(self.standby).min(self.cues.len());
                self.running = self.running.map(fix);
            }
        }
        match action {
            Some((i, CueAction::Standby)) => self.standby = i,
            Some((i, CueAction::Play)) => self.pending_play = Some(i),
            // Le cue en cours de lecture : confirmation d'abord.
            Some((i, CueAction::Remove)) if running == Some(i) => self.confirm_remove = Some(i),
            Some((i, CueAction::Remove)) => self.remove_cue(i),
            Some((i, CueAction::Follow(f))) => self.cues[i].follow = f,
            Some((i, CueAction::Loop(l))) => {
                self.cues[i].clip.sound.looping = l;
                self.clip_changed = Some(i);
            }
            Some((i, CueAction::Edit)) => {
                self.raise_editor = self.editor.is_some();
                self.editor = Some(i);
            }
            Some((i, CueAction::Rename)) => self.renaming = Some((i, self.cues[i].name.clone(), true)),
            Some((i, CueAction::Info)) => {
                if let Some(p) = self.cues[i].path.clone() {
                    super::file_info::open_once(&mut self.infos, &p);
                }
            }
            Some((i, CueAction::Go)) => {
                self.standby = i;
                self.pending_go = true;
            }
            None => {}
        }
    }

    /// Petite fenêtre « Renommer » (clic droit sur un cue) : Entrée valide, Échap annule.
    fn remove_cue(&mut self, i: usize) {
        if i >= self.cues.len() {
            return;
        }
        self.cues.remove(i);
        if self.standby > i {
            self.standby -= 1;
        }
        self.running = self.running.and_then(|r| if r == i { None } else if r > i { Some(r - 1) } else { Some(r) });
        self.editor = self.editor.filter(|e| *e < i);
    }

    /// Retirer le cue qui passe à l'écran : on demande avant.
    fn confirm_remove_window(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_remove else { return };
        let Some(name) = self.cues.get(i).map(|c| c.name.clone()) else {
            self.confirm_remove = None;
            return;
        };
        let title = trf!("Retirer le cue {} « {name} » ?", "Remove cue {} “{name}”?", i + 1);
        let body = tr("Il est en cours de lecture. Il continue à l'écran, mais n'est plus dans la conduite.", "It is playing. It stays on screen, but is no longer in the cuelist.");
        match super::preview::confirm(ctx, "cl-confirm-remove", 400.0, &title, body, tr("Retirer", "Remove"), tr("Annuler", "Cancel")) {
            Some(true) => {
                self.confirm_remove = None;
                self.remove_cue(i);
            }
            Some(false) => self.confirm_remove = None,
            None => {}
        }
    }

    fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((i, name, first)) = self.renaming.as_mut() else { return };
        let i = *i;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(trf!("Renommer le cue {}", "Rename cue {}", i + 1))
            .id(Id::unique("cl-rename"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(320.0));
                if std::mem::take(first) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    ok = true;
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Renommer", "Rename")).clicked() {
                        ok = true;
                    }
                    if ui.button(tr("Annuler", "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        cancel = true;
                    }
                });
            });
        if ok {
            if let Some((i, name, _)) = self.renaming.take() {
                let name = name.trim().to_string();
                if let Some(c) = self.cues.get_mut(i).filter(|_| !name.is_empty()) {
                    c.name = name;
                }
            }
        } else if cancel || i >= self.cues.len() {
            self.renaming = None;
        }
    }

    /// Réglages d'un cue : nom, fichier, boucle, transition, suite à donner.
    fn editor_window(&mut self, ctx: &egui::Context, out: &mut OutputLink) {
        if let Some(i) = self.pending_play.take() {
            self.play(i, out);
        }
        if std::mem::take(&mut self.pending_go) {
            self.go(out);
        }
        self.preview.poll();
        self.preview.settle(ctx);
        if let Some((pick, files)) = self.dialogs.take() {
            match pick {
                FilePick::AddFiles | FilePick::AddFolder => self.add(files, None),
                FilePick::TextBackground(i) => {
                    if let Some(f) = files.into_iter().next() {
                        if let Some(t) = self.cues.get_mut(i).and_then(|c| c.text.as_mut()) {
                            t.background = Some(f);
                            self.text_dirty = Some((i, std::time::Instant::now()));
                        }
                    }
                }
                FilePick::Change(i) => {
                    if let (Some(c), Some(f)) = (self.cues.get_mut(i), files.into_iter().next()) {
                        c.path = Some(f);
                    }
                }
            }
        }
        let mut slot = 0;
        self.infos.retain_mut(|w| {
            slot += 1;
            w.show(ctx, slot)
        });
        self.rename_window(ctx);
        self.confirm_remove_window(ctx);
        let Some(i) = self.editor else { return };
        let running = self.running == Some(i) && out.state.current.is_some();
        let Some(c) = self.cues.get_mut(i) else {
            self.editor = None;
            return;
        };
        let clip_before = c.clip.clone();
        let mut text_ask = super::text_cue::EditorAsk::default();
        let mut text_changed = false;
        let mut open = true;
        let mut done = false;
        let preview = &mut self.preview;
        // Vraie fenêtre du système : elle peut sortir de la régie (autre écran, par exemple).
        let vp = egui::ViewportBuilder::default()
            .with_title(trf!("CueStar — Cue {} : {}", "CueStar — Cue {}: {}", i + 1, c.name))
            .with_inner_size([700.0, 760.0])
            .with_min_inner_size([420.0, 300.0]);
        let vp = star_ui::floating::placed(ctx, "editeur-cue", vp);
        let editor_id = egui::ViewportId::from_hash_of("cl-editor");
        if std::mem::take(&mut self.raise_editor) {
            star_ui::floating::raise(ctx, editor_id);
        }
        ctx.show_viewport_immediate(editor_id, vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "editeur-cue");
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                open = false;
            }
            egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(10)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("cl-editor-scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("cl-fields").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(tr("Nom", "Name"));
                ui.text_edit_singleline(&mut c.name);
                ui.end_row();
                ui.label(tr("Remarques", "Notes"));
                ui.add(egui::TextEdit::multiline(&mut c.comment).hint_text(tr("Commentaire pour la régie (n'apparaît pas à l'antenne)", "Comment for the operator (never shown on air)")).desired_rows(2).desired_width(f32::INFINITY));
                ui.end_row();
                if c.text.is_some() {
                    ui.label(tr("Média", "Media"));
                    ui.label(RichText::new(tr("Texte, dessiné par CueStar à la définition de la sortie", "Text, drawn by CueStar at the output resolution")).color(TEXT_DIM).small());
                } else {
                ui.label(tr("Média", "Media"));
                ui.horizontal(|ui| {
                    let txt = c.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| tr("Noir (pas de média)", "Black (no media)").into());
                    ui.label(RichText::new(txt).color(TEXT_DIM).small());
                    if ui.add_enabled(self.dialogs.open.is_none(), egui::Button::new(tr("Changer…", "Change…"))).clicked() {
                        self.dialogs.show(ui.ctx(), FilePick::Change(i), star_ui::dialogs::Kind::Open(media_filter()));
                    }
                });
                }
                ui.end_row();
                ui.label(tr("Transition d'entrée", "Entry transition")).on_hover_text(tr("Jouée au lancement de ce cue", "Played when this cue starts"));
                super::transition::picker(ui, ("cue-edit", i), &mut c.transition, crate::project::TRANSITION_MAX_SECS);
                ui.end_row();
                if c.path.as_deref().is_some_and(|p| !super::media_editor::is_image(p)) {
                    ui.label(tr("Lecture", "Playback"));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut c.clip.sound.looping, false, tr("Une fois", "Once"));
                        ui.radio_value(&mut c.clip.sound.looping, true, tr("En boucle", "Loop"));
                    });
                    ui.end_row();
                }
                ui.label(tr("À la fin", "At the end"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut c.follow, CueFollow::Stop, tr("Arrêter (attendre le GO)", "Stop (wait for GO)"));
                    ui.radio_value(&mut c.follow, CueFollow::Continue, tr("Enchaîner sur le cue suivant", "Chain to the next cue"));
                });
                ui.end_row();
                if c.follow == CueFollow::Stop {
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut c.end_black, false, tr("Garder la dernière image", "Hold the last frame")).on_hover_text(tr("La dernière image reste à l'écran jusqu'au prochain GO", "The last frame stays on screen until the next GO"));
                        ui.radio_value(&mut c.end_black, true, tr("Passer au noir", "Go to black")).on_hover_text(tr("La sortie passe au noir à la fin du cue", "The output goes to black at the end of the cue"));
                    });
                    ui.end_row();
                }
            });
            // Cue Texte : le texte et sa mise en forme.
            if let Some(t) = c.text.as_mut() {
                ui.add_space(6.0);
                ui.separator();
                let old = super::text_cue::first_line(&t.text);
                if super::text_cue::editor(ui, ("cl-texte", i), t, self.dialogs.open.is_none(), &mut text_ask) {
                    text_changed = true;
                    // Nom du cue qui suivait le texte : il continue de le suivre.
                    let new = super::text_cue::first_line(&t.text);
                    if (c.name == old || c.name == tr("Texte", "Text")) && !new.is_empty() {
                        c.name = new;
                    }
                }
            }
            // Réglages du média (rotation, points, boucle, fondus, son), comme un jingle de JingleStar.
            if let Some(path) = c.path.clone() {
                ui.add_space(6.0);
                ui.separator();
                super::media_editor::clip_editor(ui, ("cl", i), &path, &mut c.clip, preview);
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("✓ Terminé", "✓ Done")).clicked() {
                    done = true;
                }
            });
            });
            });
        });
        if text_changed {
            self.text_dirty = Some((i, std::time::Instant::now()));
        }
        if text_ask.pick_background {
            let images = star_ui::dialogs::Filter::new(tr("Images", "Images"), &["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp"]);
            self.dialogs.show(ctx, FilePick::TextBackground(i), star_ui::dialogs::Kind::Open(images));
        }
        // Cue à l'antenne : volume, EQ et fondus suivent tout de suite.
        if running && c.clip != clip_before {
            out.send(Command::SetClip { clip: c.clip.clone() });
        }
        if !open || done {
            self.editor = None;
        }
    }
}

/// Partie lue d'un cue dans son média (point d'entrée, point de sortie), en secondes.
/// « 25 », « 29,97 ».
fn fmt_fps(f: f64) -> String {
    if (f - f.round()).abs() < 0.01 { format!("{:.0}", f) } else { format!("{:.2}", f).replace('.', ",") }
}

fn cue_span(c: &CueData, duration: f64) -> (f64, f64) {
    let (a, _, _, b) = c.clip.sound.markers(duration.max(0.0));
    (a, b)
}

/// Média qu'on sait lire, d'après l'extension ; les fichiers cachés (`._…` de macOS) sont écartés.
fn is_media(p: &Path) -> bool {
    !super::media_editor::is_hidden(p) && p.extension().map(|e| EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

impl CueData {
    pub fn new(path: PathBuf) -> Self {
        Self { name: stem(&path), path: Some(path), ..Default::default() }
    }
    pub fn black() -> Self {
        Self { name: tr("Noir", "Black").into(), path: None, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    //! L'enchaînement de la conduite, sans sortie : on regarde les commandes envoyées et on
    //! simule les fins de média.
    use super::*;

    fn cue(name: &str, follow: CueFollow, looping: bool) -> CueData {
        let mut c = CueData::new(PathBuf::from(format!("/v/{name}.mp4")));
        c.follow = follow;
        c.clip.sound.looping = looping;
        c
    }

    fn list(cues: Vec<CueData>, loop_all: bool) -> Cuelist {
        let mut l = Cuelist::default();
        l.load_data(&CuelistData { cues, loop_all });
        l
    }

    /// Dernier média chargé (nom de fichier sans extension).
    fn loaded(out: &OutputLink) -> Option<String> {
        out.sent.iter().rev().find_map(|c| match c {
            Command::Load { path, .. } => Some(Path::new(path).file_stem().unwrap().to_string_lossy().into_owned()),
            _ => None,
        })
    }

    /// La sortie joue le dernier média chargé.
    fn playing(out: &mut OutputLink) {
        out.state.current = loaded(out);
        out.state.paused = false;
    }

    /// Fin du média en cours (la dernière image reste, mpv se met en pause).
    fn end(out: &mut OutputLink) {
        out.state.ended += 1;
        out.state.paused = true;
    }

    fn no_load_or_stop(cmds: &[Command]) -> bool {
        cmds.iter().all(|c| !matches!(c, Command::Load { .. } | Command::Stop))
    }

    #[test]
    fn chained_cue_starts_the_next_one_and_a_stop_cue_waits() {
        let mut out = OutputLink::new();
        let mut l = list(vec![cue("a", CueFollow::Continue, false), cue("b", CueFollow::Stop, false), cue("c", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("a"));
        // Chaque chargement signale sa fin (pour enchaîner même si le réglage change en route).
        assert!(out.sent.iter().any(|c| matches!(c, Command::Load { signal_end: true, hold: true, .. })));
        end(&mut out);
        l.tick(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("b"));
        playing(&mut out);
        // b s'arrête à la fin : il reste à l'écran, rien d'autre ne part.
        let n = out.sent.len();
        end(&mut out);
        l.tick(&mut out);
        assert!(no_load_or_stop(&out.sent[n..]));
        assert_eq!(l.running, Some(1));
        // La sortie est en pause sur la dernière image : le GO lance c (pas « reprendre »).
        l.advance(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("c"));
    }

    #[test]
    fn unchecking_the_loop_while_playing_lets_the_cue_finish_then_chain() {
        let mut out = OutputLink::new();
        let mut l = list(vec![cue("a", CueFollow::Continue, true), cue("b", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        assert!(out.sent.iter().any(|c| matches!(c, Command::Load { looping: true, .. })));
        // Boucle décochée dans la liste : la sortie la reçoit tout de suite.
        l.cues[0].clip.sound.looping = false;
        l.clip_changed = Some(0);
        l.tick(&mut out);
        assert!(out.sent.iter().any(|c| matches!(c, Command::SetClip { clip } if !clip.sound.looping)));
        // Fin du passage en cours : on enchaîne sur b.
        end(&mut out);
        l.tick(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("b"));
    }

    #[test]
    fn stop_only_cuts_the_output_when_the_cuelist_holds_it() {
        let mut out = OutputLink::new();
        let mut l = list(vec![cue("a", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        // Un diaporama prend la sortie depuis son onglet : l'Arrêter de la Cuelist ne le coupe pas.
        out.claim(Owner::Diaporama);
        let n = out.sent.len();
        l.stop(&mut out);
        assert!(no_load_or_stop(&out.sent[n..]));
        assert_eq!(l.running, None);
        // La Cuelist à l'antenne : Arrêter coupe bien l'image.
        l.standby = 0;
        l.advance(&mut out);
        l.stop(&mut out);
        assert!(matches!(out.sent.last(), Some(Command::Stop)));
    }

    #[test]
    fn stop_cue_set_to_black_cuts_the_output_at_its_end() {
        let mut out = OutputLink::new();
        let mut a = cue("a", CueFollow::Stop, false);
        a.end_black = true;
        let mut l = list(vec![a, cue("b", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        end(&mut out);
        l.tick(&mut out);
        assert!(matches!(out.sent.last(), Some(Command::Stop)));
        assert_eq!(l.running, None);
        assert_eq!(l.standby, 1);
    }

    #[test]
    fn unchecking_the_loop_of_a_stop_cue_ends_on_its_last_image() {
        let mut out = OutputLink::new();
        let mut l = list(vec![cue("a", CueFollow::Stop, true), cue("b", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        l.cues[0].clip.sound.looping = false;
        l.clip_changed = Some(0);
        l.tick(&mut out);
        let n = out.sent.len();
        end(&mut out);
        l.tick(&mut out);
        assert!(no_load_or_stop(&out.sent[n..]));
        assert!(l.at_end && l.standby == 1);
    }

    #[test]
    fn chained_last_cue_goes_to_black_or_loops_the_list() {
        // Sans boucle : le dernier cue enchaîné sans suite passe au noir.
        let mut out = OutputLink::new();
        let mut l = list(vec![cue("a", CueFollow::Continue, false), cue("b", CueFollow::Continue, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        end(&mut out);
        l.tick(&mut out);
        playing(&mut out);
        end(&mut out);
        l.tick(&mut out);
        assert!(out.sent.iter().rev().find(|c| matches!(c, Command::Load { .. } | Command::Stop)).is_some_and(|c| matches!(c, Command::Stop)));
        assert_eq!(l.running, None);

        // Conduite en boucle : après b, a repart tout seul.
        let mut out = OutputLink::new();
        let mut l = list(vec![cue("a", CueFollow::Continue, false), cue("b", CueFollow::Continue, false)], true);
        l.advance(&mut out);
        playing(&mut out);
        end(&mut out);
        l.tick(&mut out);
        playing(&mut out);
        assert_eq!(l.standby, 0);
        end(&mut out);
        l.tick(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("a"));
        assert_eq!(l.running, Some(0));
    }

    #[test]
    fn pause_resumes_and_old_lecteur_becomes_chained_cues() {
        let mut out = OutputLink::new();
        let mut l = list(vec![cue("a", CueFollow::Stop, false), cue("b", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        out.state.paused = true;
        l.advance(&mut out);
        assert!(matches!(out.sent.last(), Some(Command::Play)));

        let mut l = Cuelist::default();
        let d = crate::project::LecteurData {
            items: vec![crate::project::LecteurItem { path: "/v/x.mp4".into(), clip: Default::default() }],
            loop_all: true,
            shuffle: false,
            transition: crate::protocol::Transition::new(TransitionKind::Crossfade, 2.0),
        };
        l.import_lecteur(&d);
        assert!(l.loop_all && l.cues.len() == 1 && l.cues[0].follow == CueFollow::Continue && l.cues[0].transition.kind == TransitionKind::Crossfade);
    }
}
