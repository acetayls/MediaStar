//! Module Cuelist : la conduite, le cue en cours, le cue en attente et le gros bouton GO,
//! repris du module Cuelist de JingleStar. Un cue = un média (ou du noir) envoyé sur la
//! sortie, avec sa transition, sa boucle et la suite à donner (attendre le GO ou enchaîner).
//! La conduite peut boucler en entier ; à droite, l'aperçu du cue en attente.

use crate::link::{OutputLink, Owner};
use crate::project::{CueData, CueFollow, CuelistData, GroupMode};
use crate::protocol::{Command, TransitionKind};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Key, Rect, Sense, Stroke, StrokeKind,
};
use star_core::i18n::tr;
use star_ui::theme::*;
use std::path::{Path, PathBuf};

// Modules frères de l'interface, utilisés par les sous-fichiers sous la forme `super::x`.
use super::{file_info, media_editor, missing, preview, text_cue, timefmt, transition};

mod list;
mod view;
mod windows;

const ROW_H: f32 = 26.0;

const EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "webm", "m4v", "mxf", "mpg", "mpeg", "ts", "wmv", "jpg", "jpeg",
    "png", "bmp", "gif", "tif", "tiff", "webp", "mp3", "wav", "flac", "aac", "m4a", "ogg",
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
    /// Cue qui passait avant le dernier GO, et s'il était arrivé au bout : si le nouveau
    /// média est illisible, la sortie le garde à l'antenne et il redevient le cue en cours.
    before_go: Option<(usize, bool)>,
    seen_end: u64,
    editor: Option<usize>,
    /// « Réglages… » demandé alors que l'éditeur est déjà ouvert : le ramener au premier plan.
    raise_editor: bool,
    /// Extended : état de la fenêtre (copié par l'application) et clic sur le bouton « Extended ».
    pub ext_open: bool,
    pub ext_toggle: bool,
    /// Diapo où en est le diaporama du cue pptStar à l'antenne (pour le GO).
    pub slide: u32,
    slide_at: Option<std::time::Instant>,
    /// Cues dont le lancement attend leur « attente » : (heure, cue, avec média).
    delayed: Vec<(std::time::Instant, usize, bool)>,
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
    /// Rendus de cues Texte déjà vus (voir `text_cue::generation`).
    text_gen: u64,
    /// Cue Texte lancé alors que son image était encore en cours de rendu : elle part dès
    /// qu'elle est prête (la régie ne se fige pas en attendant).
    text_go: Option<usize>,
    /// Présence des médias de la conduite (marquage des cues incomplets).
    presence: missing::Presence,
    /// Cue lancé par le dernier GO (n°, média, nom) : le GO BACK l'arrête et le remet en attente.
    go_mark: Option<(usize, Option<PathBuf>, String)>,
    /// GO BACK : fin du fondu au noir ; le cue en attente n'est pas préparé avant (la sortie
    /// s'arrête au bout du fondu).
    back_until: Option<std::time::Instant>,
    /// Recherche des sources NDI du réseau, lancée à la première ouverture du menu NDI.
    ndi_finder: Option<star_ndi::Finder>,
}

/// Durée du fondu au noir du GO BACK.
pub(crate) const GO_BACK_FADE: f64 = 0.5;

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
    p.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Bouton GO, à droite du cue en attente ; éteint quand la conduite est terminée.
fn go_button(ui: &mut egui::Ui, rect: Rect, id: Id, enabled: bool) -> egui::Response {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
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
    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0, Color32::from_black_alpha(110)),
        StrokeKind::Inside,
    );
    let fg = if enabled {
        Color32::from_rgb(0x0c, 0x1a, 0x0e)
    } else {
        TEXT_DIM
    };
    let size = (rect.height() * 0.36).clamp(16.0, 32.0);
    p.text(
        rect.center() - vec2(0.0, 7.0),
        Align2::CENTER_CENTER,
        "GO",
        FontId::proportional(size),
        fg,
    );
    p.text(
        rect.center() + vec2(0.0, size * 0.5 + 4.0),
        Align2::CENTER_CENTER,
        tr("Espace", "Space"),
        FontId::proportional(11.0),
        fg.gamma_multiply(0.7),
    );
    resp
}

/// Bouton GO BACK, sous le GO : annule le dernier GO ; éteint quand il n'y a rien à annuler.
fn go_back_button(ui: &mut egui::Ui, rect: Rect, id: Id, enabled: bool) -> egui::Response {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter_at(rect.expand(1.0));
    let r = CornerRadius::same(4);
    let base = if enabled {
        ACCENT.gamma_multiply(0.85)
    } else {
        PANEL_HI
    };
    let fill = if !enabled {
        base
    } else if resp.is_pointer_button_down_on() {
        base.gamma_multiply(0.8)
    } else if resp.hovered() {
        ACCENT
    } else {
        base
    };
    p.rect_filled(rect, r, fill);
    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0, Color32::from_black_alpha(110)),
        StrokeKind::Inside,
    );
    let fg = if enabled { Color32::BLACK } else { TEXT_DIM };
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "GO BACK",
        FontId::proportional(14.0),
        fg,
    );
    resp
}

/// Flèche noire sur pastille orange (enchaîner), ou barre grise (arrêter et attendre le GO).
fn follow_icon(p: &egui::Painter, r: Rect, chained: bool, hovered: bool) {
    let c = r.center();
    if chained {
        p.rect_filled(r, CornerRadius::same(3), ACCENT);
        let ink = Color32::BLACK;
        p.line_segment(
            [pos2(c.x, r.top() + 3.5), pos2(c.x, r.bottom() - 7.0)],
            Stroke::new(2.5, ink),
        );
        p.add(egui::Shape::convex_polygon(
            vec![
                pos2(c.x - 5.0, r.bottom() - 8.0),
                pos2(c.x + 5.0, r.bottom() - 8.0),
                pos2(c.x, r.bottom() - 3.0),
            ],
            ink,
            Stroke::NONE,
        ));
    } else {
        let col = if hovered { TEXT } else { TEXT_DIM };
        p.rect_stroke(
            r,
            CornerRadius::same(3),
            Stroke::new(1.0, col.gamma_multiply(0.6)),
            StrokeKind::Inside,
        );
        p.line_segment(
            [pos2(r.left() + 4.5, c.y), pos2(r.right() - 4.5, c.y)],
            Stroke::new(2.5, col),
        );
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
        CuelistData {
            cues: self.cues.clone(),
            loop_all: self.loop_all,
        }
    }

    pub fn load_data(&mut self, d: &CuelistData) {
        self.cues = d.cues.clone();
        for c in &mut self.cues {
            super::text_cue::ensure(c);
        }
        self.loop_all = d.loop_all;
        self.standby = 0;
        self.running = None;
        self.before_go = None;
        self.at_end = false;
        self.editor = None;
        self.go_mark = None;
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

    /// En-tête du groupe qui contient le cue `i` (un en-tête n'est pas membre de lui-même).
    pub(crate) fn group_of(&self, i: usize) -> Option<usize> {
        let h = (0..i.min(self.cues.len())).rev().find(|h| self.cues[*h].group.is_some())?;
        (i <= h + self.cues[h].members as usize).then_some(h)
    }

    /// Suite du cue `i`, groupes compris : l'en-tête part avec son premier membre ; dans un
    /// groupe « ensemble » chaque membre part avec le suivant, dans un groupe « séquence » chacun
    /// enchaîne sur le suivant. Le dernier membre garde son propre réglage.
    pub(crate) fn follow_of(&self, i: usize) -> CueFollow {
        let Some(c) = self.cues.get(i) else { return CueFollow::Stop };
        if c.group.is_some() {
            return if c.members > 0 { CueFollow::WithNext } else { c.follow };
        }
        if let Some(h) = self.group_of(i) {
            let last = h + self.cues[h].members as usize;
            if i < last {
                return match self.cues[h].group.unwrap_or_default() {
                    GroupMode::Simultaneous => CueFollow::WithNext,
                    GroupMode::Sequence => CueFollow::Continue,
                };
            }
        }
        c.follow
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
                let Ok(rd) = std::fs::read_dir(&f) else {
                    continue;
                };
                let mut v: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect();
                v.sort_by_key(|p| p.to_string_lossy().to_lowercase());
                new.extend(
                    v.into_iter()
                        .filter(|p| is_media(p) && super::media_editor::is_readable(p))
                        .map(CueData::new),
                );
            } else if is_media(&f) && super::media_editor::is_readable(&f) {
                new.push(CueData::new(f));
            }
        }
        let at = at.unwrap_or(self.cues.len()).min(self.cues.len());
        // Posés à l'intérieur d'un groupe, les nouveaux cues en deviennent membres.
        let count = new.len() as u32;
        if let Some(h) = (0..at).rev().find(|h| self.cues[*h].group.is_some()) {
            if at <= h + self.cues[h].members as usize && at > h {
                self.cues[h].members += count;
            }
        }
        self.cues.splice(at..at, new);
    }

    pub fn handle_drops(&mut self, ctx: &egui::Context) {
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
        if !dropped.is_empty() {
            self.add(dropped, None);
        }
    }

    /// Lance le cue `i` sur la sortie.
    fn play(&mut self, i: usize, out: &mut OutputLink) {
        self.play_with(i, out, true);
    }

    /// Lance le cue `i`. `media` faux : le cue fait partie d'un groupe dont un cue suivant porte
    /// le média à l'antenne ; seules ses actions partent.
    fn play_with(&mut self, i: usize, out: &mut OutputLink, media: bool) {
        self.play_after(i, out, media, 0.0);
    }

    /// Comme `play_with`, après `extra` secondes de plus que l'attente du cue (suite d'un groupe).
    fn play_after(&mut self, i: usize, out: &mut OutputLink, media: bool, extra: f32) {
        let wait = self.cues.get(i).map(|c| c.prewait).unwrap_or(0.0) + extra;
        if wait > 0.0 {
            self.delayed.push((std::time::Instant::now() + std::time::Duration::from_secs_f32(wait), i, media));
            return;
        }
        self.play_now(i, out, media);
    }

    /// Lance le cue `i` tout de suite (média si `media`, actions dans tous les cas).
    fn play_now(&mut self, i: usize, out: &mut OutputLink, media: bool) {
        // Actions du cue (DMX, couches, timers) : elles partent avec le GO, média ou non.
        if let Some(c) = self.cues.get(i).filter(|c| !c.actions.is_empty()) {
            crate::ext::host().launch(&c.actions, std::time::Instant::now());
        }
        // Cue de contrôle, ou cue de groupe dont le média est laissé au dernier : l'image, la
        // sortie et le cue en cours ne bougent pas.
        if !media || self.cues.get(i).is_some_and(|c| c.control) {
            return;
        }
        // Cue Texte : son image a pu être effacée du cache (dossier temporaire vidé) ou être en
        // cours de rendu (texte modifié à l'instant) : elle partira dès qu'elle sera prête.
        self.text_go = None;
        if let Some(c) = self.cues.get_mut(i) {
            super::text_cue::ensure(c);
            if super::text_cue::waiting(c) {
                self.text_go = Some(i);
            }
        }
        if self.text_go.is_none() {
            self.send_cue(i, out);
        }
        out.claim(Owner::Cuelist);
        self.before_go = self
            .running
            .filter(|_| out.state.current.is_some())
            .map(|r| (r, self.at_end));
        self.running = Some(i);
        self.slide = self
            .cues
            .get(i)
            .filter(|c| c.go_slides)
            .map(|c| {
                c.actions
                    .iter()
                    .find_map(|a| match &a.kind {
                        crate::ext::action::ActionKind::Ppt { op: crate::ext::action::PptOp::Start(n), .. } => Some((*n).max(1)),
                        _ => None,
                    })
                    .unwrap_or(1)
            })
            .unwrap_or(0);
        self.at_end = false;
        self.seen_end = out.state.ended;
    }

    /// Envoie le cue `i` à la sortie (son média, ou l'arrêt pour un cue vide).
    fn send_cue(&self, i: usize, out: &mut OutputLink) {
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
        if super::go_allowed() {
            self.go_now(out);
        }
    }

    /// Une couche vient d'être supprimée : les actions qui la visaient disparaissent, les
    /// suivantes gardent leur cible.
    pub fn shift_layer_refs(&mut self, removed: usize) {
        use crate::ext::action::ActionKind;
        for c in &mut self.cues {
            c.actions.retain(|a| !matches!(a.kind, ActionKind::Layer { layer, .. } if layer == removed));
            for a in &mut c.actions {
                if let ActionKind::Layer { layer, .. } = &mut a.kind {
                    if *layer > removed {
                        *layer -= 1;
                    }
                }
            }
        }
    }

    /// GO déclenché par un timer arrivé à zéro (pas de protection contre le double appui).
    pub fn go_from_timer(&mut self, out: &mut OutputLink) {
        self.go_now(out);
    }

    /// GO accepté : le cue lancé est celui que le GO BACK remettra en attente.
    fn go_now(&mut self, out: &mut OutputLink) {
        if self.slide_go() {
            return;
        }
        if let Some(i) = self.advance(out) {
            self.go_mark = Some((i, self.cues[i].path.clone(), self.cues[i].name.clone()));
        }
    }

    /// Cue pptStar à l'antenne : le GO fait avancer le diaporama d'une diapo ; après la dernière,
    /// un dernier GO montre l'écran noir de fin de diaporama, puis le suivant passe au cue d'après.
    /// Le nombre de diapos vient de pptStar (retour d'état) ou, à défaut, du réglage du cue ;
    /// inconnu, le GO ne quitte jamais le cue.
    fn slide_go(&mut self) -> bool {
        use crate::ext::action::{ppt_live, send_ppt, ActionKind, PptOp};
        let Some(c) = self.running.and_then(|i| self.cues.get(i)).filter(|c| c.go_slides) else { return false };
        let Some((host, port)) = c.actions.iter().find_map(|a| match &a.kind {
            ActionKind::Ppt { host, port, .. } => Some((host.clone(), *port)),
            _ => None,
        }) else {
            return false;
        };
        let live = ppt_live(&host, port);
        let total = live.map(|l| l.total).filter(|t| *t > 0).map(|t| t as u32).unwrap_or(c.slides);
        // Un GO plus ancien d'une seconde et demie : la diapo réelle de PowerPoint fait foi.
        if let Some(l) = live.filter(|l| l.running && l.slide > 0) {
            if self.slide_at.map_or(true, |t| t.elapsed() > std::time::Duration::from_millis(1500)) && l.slide as u32 <= total.max(1) {
                self.slide = l.slide as u32;
            }
        }
        if total == 0 || self.slide > total {
            return false;
        }
        send_ppt(&host, port, &PptOp::Next);
        self.slide += 1;
        self.slide_at = Some(std::time::Instant::now());
        true
    }

    /// GO sans la protection contre le double appui (enchaînement automatique).
    fn advance(&mut self, out: &mut OutputLink) -> Option<usize> {
        if out.state.paused && out.state.current.is_some() && !self.at_end && self.running.is_some()
        {
            out.send(Command::Play);
            return None;
        }
        if self.standby < self.cues.len() {
            let first = self.standby;
            // Groupe : les cues liés « avec le suivant » partent ensemble ; seul le dernier cue
            // à média met son image à l'écran.
            let mut group = vec![first];
            // Départ de chaque cue, en secondes après le GO. Dans une séquence, un cue de
            // contrôle (sans média, donc sans fin) laisse la main au suivant après son attente.
            let mut offsets = vec![0.0f32];
            loop {
                let l = *group.last().unwrap();
                let f = self.follow_of(l);
                let in_seq = self.group_of(l).is_some_and(|h| self.cues[h].group == Some(GroupMode::Sequence));
                let control = self.cues.get(l).is_some_and(|c| c.control);
                if !(f == CueFollow::WithNext || (f == CueFollow::Continue && control && in_seq)) {
                    break;
                }
                match self.next_index(l) {
                    Some(n) if n > l && !group.contains(&n) => {
                        let off = if f == CueFollow::Continue { offsets[offsets.len() - 1] + self.cues[l].prewait } else { 0.0 };
                        group.push(n);
                        offsets.push(off);
                    }
                    _ => break,
                }
            }
            let carrier = group
                .iter()
                .rposition(|&g| self.cues.get(g).is_some_and(|c| !c.control))
                .unwrap_or(group.len() - 1);
            for (k, &g) in group.iter().enumerate() {
                self.play_after(g, out, k == carrier, offsets[k]);
            }
            let last = *group.last().unwrap();
            self.standby = self.next_index(last).unwrap_or(self.cues.len());
            return Some(first);
        }
        None
    }

    /// Cue que le GO BACK remettrait en attente (le dernier lancé par un GO), s'il est encore
    /// dans la conduite.
    fn go_back_target(&self) -> Option<usize> {
        let (i, path, name) = self.go_mark.as_ref()?;
        let same = |c: &CueData| c.path == *path && c.name == *name;
        // La conduite a pu changer depuis (cue déplacé, ajouté ou retiré avant lui).
        if self.cues.get(*i).is_some_and(same) {
            return Some(*i);
        }
        self.cues.iter().position(same)
    }

    /// GO BACK possible : un GO a lancé un cue depuis le dernier GO BACK.
    pub(crate) fn go_back_ready(&self) -> bool {
        self.go_back_target().is_some()
    }

    /// GO BACK (GO parti trop tôt) : ce que la Cuelist passe s'arrête avec un court fondu au
    /// noir, et le cue lancé par le dernier GO revient en attente. Le GO suivant le relance
    /// comme si de rien n'était.
    pub(crate) fn go_back(&mut self, out: &mut OutputLink) {
        let Some(i) = self.go_back_target() else {
            return;
        };
        self.go_mark = None;
        crate::ext::host().cancel_pending();
        self.delayed.clear();
        if self.running.is_some() && out.state.owner == Some(Owner::Cuelist) {
            out.send(Command::FadeStop { secs: GO_BACK_FADE });
            self.back_until = Some(
                std::time::Instant::now() + std::time::Duration::from_secs_f64(GO_BACK_FADE + 0.2),
            );
        }
        self.running = None;
        self.before_go = None;
        self.at_end = false;
        self.text_go = None;
        self.prepared = None;
        self.standby = i;
    }

    /// Le cue en attente est ouvert d'avance sur la sortie : le GO part sans attendre le fichier.
    /// Seulement pour une coupe ou un fondu enchaîné (le fondu au noir laisse le temps de charger).
    fn sync_prepare(&mut self, out: &mut OutputLink) {
        if !out.state.ready || out.state.slide.is_some() {
            return;
        }
        if self
            .back_until
            .is_some_and(|t| t > std::time::Instant::now())
        {
            return;
        }
        self.back_until = None;
        let Some(c) = self.cues.get(self.standby) else {
            return;
        };
        let Some(p) = &c.path else { return };
        let quick = c.transition.kind != TransitionKind::Black;
        if !quick || c.clip.sound.fade_in > 0.0 {
            return;
        }
        let key = (
            p.to_string_lossy().into_owned(),
            c.clip.sound.looping,
            c.clip.clone(),
            out.generation,
        );
        if self.prepared.as_ref() != Some(&key) {
            out.send(Command::Prepare {
                path: key.0.clone(),
                looping: key.1,
                clip: key.2.clone(),
            });
            self.prepared = Some(key);
        }
    }

    /// Arrêter : la Cuelist s'arrête ; la sortie ne passe au noir que si elle passait la Cuelist.
    fn stop(&mut self, out: &mut OutputLink) {
        self.delayed.clear();
        out.stop_if(Owner::Cuelist);
        crate::ext::host().cancel_pending();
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
            out.send(if out.state.paused {
                Command::Play
            } else {
                Command::Pause
            });
        }
    }

    /// Commande OSC « cuelist/… ».
    /// État publié par OSC.
    pub fn osc_state(&self) -> crate::osc::CuelistState {
        let name = |i: usize| self.cues.get(i).map(|c| c.name.clone()).unwrap_or_default();
        crate::osc::CuelistState {
            cues: self.cues.len(),
            standby: if self.standby < self.cues.len() {
                self.standby + 1
            } else {
                0
            },
            standby_name: name(self.standby),
            standby_comment: self
                .cues
                .get(self.standby)
                .map(|c| c.comment.clone())
                .unwrap_or_default(),
            running: self.running.map(|i| i + 1).unwrap_or(0),
            looping: self.loop_all,
            running_name: self.running.map(name).unwrap_or_default(),
        }
    }

    pub fn handle_osc(&mut self, cmd: &str, m: &crate::osc::Msg, out: &mut OutputLink) {
        match cmd {
            "go" => self.go(out),
            "goback" | "go_back" => self.go_back(out),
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
                if let Some(i) = m
                    .f64()
                    .filter(|v| *v >= 1.0)
                    .map(|v| v as usize - 1)
                    .filter(|i| *i < self.cues.len())
                {
                    self.standby = i;
                    self.go(out);
                }
            }
            "loop" => self.loop_all = m.flag(),
            // Texte du cue Texte n° i : comme une modification dans ses réglages (à l'écran tout
            // de suite s'il est à l'antenne).
            "text" => {
                let i = m.f64().filter(|v| *v >= 1.0).map(|v| v as usize - 1);
                let (Some(i), Some(new)) = (i, m.from_arg(1).and_then(|r| r.text())) else {
                    star_core::log::warn("OSC cuelist/text : il faut un n° de cue puis le texte");
                    return;
                };
                let Some(c) = self.cues.get_mut(i) else {
                    star_core::log::warn(&format!("OSC cuelist/text : pas de cue n° {}", i + 1));
                    return;
                };
                let Some(t) = c.text.as_mut() else {
                    star_core::log::warn(&format!(
                        "OSC cuelist/text : le cue n° {} n'est pas un cue Texte, ignoré",
                        i + 1
                    ));
                    return;
                };
                if t.text != new {
                    let old = text_cue::first_line(&t.text);
                    t.text = new;
                    // Nom du cue qui suivait le texte : il continue de le suivre.
                    let first = text_cue::first_line(&t.text);
                    if (c.name == old || c.name == tr("Texte", "Text")) && !first.is_empty() {
                        c.name = first;
                    }
                    // Rendu à la prochaine image de la régie, sans le délai de la saisie.
                    let now = std::time::Instant::now();
                    self.text_dirty = Some((
                        i,
                        now.checked_sub(std::time::Duration::from_millis(300))
                            .unwrap_or(now),
                    ));
                }
            }
            // Transition du cue en attente.
            "transition" => {
                let Some(c) = self.cues.get_mut(self.standby) else {
                    return;
                };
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
            let (go, pause, up, down, back) = ui.input_mut(|i| {
                (
                    star_ui::widgets::consume_press(i, Key::Space),
                    star_ui::widgets::consume_press(i, Key::P),
                    i.consume_key(none, Key::ArrowUp),
                    i.consume_key(none, Key::ArrowDown),
                    star_ui::widgets::consume_press(i, Key::Backspace),
                )
            });
            if go {
                self.go(out);
            }
            if back {
                self.go_back(out);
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
        // Cues dont l'attente est écoulée.
        if !self.delayed.is_empty() {
            let now = std::time::Instant::now();
            let due: Vec<(std::time::Instant, usize, bool)> = self.delayed.iter().filter(|d| d.0 <= now).copied().collect();
            self.delayed.retain(|d| d.0 > now);
            for (_, i, media) in due {
                if i < self.cues.len() {
                    self.play_now(i, out, media);
                }
            }
        }
        let len = self.cues.len();
        // Conduite en boucle : après le dernier cue, le premier attend.
        if self.loop_all && len > 0 && self.standby >= len {
            self.standby = 0;
        }
        // Média du cue lancé illisible (fichier abîmé) : rien de lui n'est à l'antenne. Le cue
        // d'avant, gardé par la sortie, redevient le cue en cours ; sinon plus rien ne passe.
        if let Some(p) = self
            .running
            .and_then(|i| self.cues.get(i))
            .and_then(|c| c.path.as_deref())
        {
            let on_air = out.state.current.as_deref() == Some(&*p.to_string_lossy());
            if on_air {
                self.before_go = None;
            } else if super::missing::unreadable(p) {
                let back = self
                    .before_go
                    .take()
                    .filter(|_| out.state.current.is_some());
                self.running = back.map(|b| b.0);
                self.at_end = back.is_some_and(|b| b.1);
            }
        }
        // Fin du cue en cours : enchaînement s'il est réglé ainsi, sinon sa dernière image
        // reste et le prochain GO lance le cue en attente.
        if out.state.ended != self.seen_end {
            self.seen_end = out.state.ended;
            if let Some(i) = self.running.filter(|_| out.state.slide.is_none()) {
                let chained = self.follow_of(i) == CueFollow::Continue;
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
        if out.state.current.is_none()
            && out.state.ended == self.seen_end
            && self.running.is_some()
            && !out.state.paused
        {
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
                    out.send(Command::SetClip {
                        clip: c.clip.clone(),
                    });
                }
            }
        }
        // Cue Texte : images refaites à la définition de l'écran de sortie, et après une
        // modification (le cue à l'antenne passe tout de suite au nouveau texte, sans transition).
        // Les rendus se font dans un fil à part : la Cuelist reprend les images quand elles
        // arrivent.
        let resized = out
            .state
            .monitor
            .as_ref()
            .is_some_and(|m| super::text_cue::set_output_size(m.width, m.height));
        let gen = super::text_cue::generation();
        if resized || gen != self.text_gen {
            self.text_gen = gen;
            // Le cue en cours de modification est repris plus bas (il peut être à l'antenne).
            let editing = self.text_dirty.map(|d| d.0);
            for (i, c) in self.cues.iter_mut().enumerate() {
                if Some(i) != editing {
                    super::text_cue::ensure(c);
                }
            }
        }
        // GO donné pendant le rendu : le cue part maintenant que son image est prête.
        if let Some(i) = self.text_go {
            if self.running != Some(i) {
                self.text_go = None;
            } else if !self.cues.get(i).is_some_and(super::text_cue::waiting) {
                if let Some(c) = self.cues.get_mut(i) {
                    super::text_cue::ensure(c);
                }
                if !self.cues.get(i).is_some_and(super::text_cue::waiting) {
                    self.text_go = None;
                    self.send_cue(i, out);
                }
            }
        }
        let text_due = self
            .text_dirty
            .filter(|d| d.1.elapsed() >= std::time::Duration::from_millis(300))
            .map(|d| d.0);
        if let Some(i) = text_due {
            let changed = self.cues.get_mut(i).is_some_and(super::text_cue::ensure);
            // Image encore en cours de rendu : reprise à une prochaine image de la régie.
            if changed || !self.cues.get(i).is_some_and(super::text_cue::waiting) {
                self.text_dirty = None;
                let on_air = self.running == Some(i)
                    && out.state.current.is_some()
                    && out.state.owner == Some(Owner::Cuelist);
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
}

/// Partie lue d'un cue dans son média (point d'entrée, point de sortie), en secondes.
/// « 25 », « 29,97 ».
fn fmt_fps(f: f64) -> String {
    if (f - f.round()).abs() < 0.01 {
        format!("{:.0}", f)
    } else {
        format!("{:.2}", f).replace('.', ",")
    }
}

fn cue_span(c: &CueData, duration: f64) -> (f64, f64) {
    let (a, _, _, b) = c.clip.sound.markers(duration.max(0.0));
    (a, b)
}

/// Média qu'on sait lire, d'après l'extension ; les fichiers cachés (`._…` de macOS) sont écartés.
fn is_media(p: &Path) -> bool {
    !super::media_editor::is_hidden(p)
        && p.extension()
            .map(|e| EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
            .unwrap_or(false)
}

impl CueData {
    pub fn new(path: PathBuf) -> Self {
        Self {
            name: stem(&path),
            path: Some(path),
            ..Default::default()
        }
    }
    pub fn black() -> Self {
        Self {
            name: tr("Noir", "Black").into(),
            path: None,
            ..Default::default()
        }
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
            Command::Load { path, .. } => Some(
                Path::new(path)
                    .file_stem()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            ),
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
        cmds.iter()
            .all(|c| !matches!(c, Command::Load { .. } | Command::Stop))
    }

    #[test]
    fn chained_cue_starts_the_next_one_and_a_stop_cue_waits() {
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("a", CueFollow::Continue, false),
                cue("b", CueFollow::Stop, false),
                cue("c", CueFollow::Stop, false),
            ],
            false,
        );
        l.advance(&mut out);
        playing(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("a"));
        // Chaque chargement signale sa fin (pour enchaîner même si le réglage change en route).
        assert!(out.sent.iter().any(|c| matches!(
            c,
            Command::Load {
                signal_end: true,
                hold: true,
                ..
            }
        )));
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
    fn unreadable_media_is_not_shown_as_playing() {
        // Chemins propres à ce test : la liste des médias illisibles est commune à tous les tests.
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("illisible-avant", CueFollow::Stop, false),
                cue("illisible-abime", CueFollow::Stop, false),
            ],
            false,
        );
        l.advance(&mut out);
        out.state.current = Some("/v/illisible-avant.mp4".into());
        l.tick(&mut out);
        // GO sur le média abîmé : la sortie le signale et garde le précédent à l'antenne.
        l.advance(&mut out);
        assert_eq!(l.running, Some(1));
        super::super::missing::set_unreadable(Path::new("/v/illisible-abime.mp4"), true);
        l.tick(&mut out);
        assert_eq!(l.running, Some(0));
        // Nouvel essai : la marque tombe à l'envoi, le cue est de nouveau lancé.
        l.standby = 1;
        l.advance(&mut out);
        assert!(!super::super::missing::unreadable(Path::new(
            "/v/illisible-abime.mp4"
        )));
        assert_eq!(l.running, Some(1));
        // Illisible, et plus rien avant : la sortie est au noir, aucun cue en cours.
        super::super::missing::set_unreadable(Path::new("/v/illisible-abime.mp4"), true);
        out.state.current = None;
        l.tick(&mut out);
        assert_eq!(l.running, None);
    }

    fn loads(out: &OutputLink) -> Vec<String> {
        out.sent
            .iter()
            .filter_map(|c| match c {
                Command::Load { path, .. } => Some(Path::new(path).file_stem().unwrap().to_string_lossy().into_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn group_fires_together_and_only_the_last_media_reaches_the_screen() {
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("a", CueFollow::WithNext, false),
                cue("b", CueFollow::WithNext, false),
                cue("c", CueFollow::Stop, false),
                cue("d", CueFollow::Stop, false),
            ],
            false,
        );
        let first = l.advance(&mut out);
        assert_eq!(first, Some(0));
        // Un seul média chargé : celui du dernier cue du groupe ; le suivant attend le GO.
        assert_eq!(loads(&out), vec!["c".to_string()]);
        assert_eq!(l.running, Some(2));
        assert_eq!(l.standby, 3);
        l.advance(&mut out);
        assert_eq!(loads(&out), vec!["c".to_string(), "d".to_string()]);
    }

    #[test]
    fn group_runs_the_actions_of_every_cue_at_once() {
        use crate::ext::action::{Action, ActionKind};
        use crate::ext::layers::{Cmd, ExtProject, LayerDef};
        let mut out = OutputLink::new();
        crate::ext::host().command(
            Cmd::Setup(ExtProject { layers: vec![LayerDef::default(), LayerDef::default()], timers: vec![] }),
            std::time::Instant::now(),
        );
        let mut a = cue("a", CueFollow::WithNext, false);
        a.actions = vec![Action { delay: 0.0, kind: ActionKind::Layer { layer: 0, show: true, fade: Some(0.0) } }];
        let mut b = cue("b", CueFollow::Stop, false);
        b.actions = vec![Action { delay: 0.0, kind: ActionKind::Layer { layer: 1, show: true, fade: Some(0.0) } }];
        let mut l = list(vec![a, b], false);
        l.advance(&mut out);
        let h = crate::ext::host();
        assert!(h.rt.layer_shown(0) && h.rt.layer_shown(1));
    }

    #[test]
    fn control_cue_leaves_the_picture_alone() {
        let mut out = OutputLink::new();
        let mut ctrl = cue("ctrl", CueFollow::Stop, false);
        ctrl.control = true;
        let mut l = list(vec![cue("a", CueFollow::Stop, false), ctrl, cue("b", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        playing(&mut out);
        let n = out.sent.len();
        l.advance(&mut out);
        // Rien envoyé à la sortie (ni média, ni arrêt) et « a » reste le cue en cours.
        assert_eq!(out.sent.len(), n);
        assert_eq!(l.running, Some(0));
        assert_eq!(l.standby, 2);
        l.advance(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("b"));
    }

    #[test]
    fn unchecking_the_loop_while_playing_lets_the_cue_finish_then_chain() {
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("a", CueFollow::Continue, true),
                cue("b", CueFollow::Stop, false),
            ],
            false,
        );
        l.advance(&mut out);
        playing(&mut out);
        assert!(out
            .sent
            .iter()
            .any(|c| matches!(c, Command::Load { looping: true, .. })));
        // Boucle décochée dans la liste : la sortie la reçoit tout de suite.
        l.cues[0].clip.sound.looping = false;
        l.clip_changed = Some(0);
        l.tick(&mut out);
        assert!(out
            .sent
            .iter()
            .any(|c| matches!(c, Command::SetClip { clip } if !clip.sound.looping)));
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
        let mut l = list(
            vec![
                cue("a", CueFollow::Stop, true),
                cue("b", CueFollow::Stop, false),
            ],
            false,
        );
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
        let mut l = list(
            vec![
                cue("a", CueFollow::Continue, false),
                cue("b", CueFollow::Continue, false),
            ],
            false,
        );
        l.advance(&mut out);
        playing(&mut out);
        end(&mut out);
        l.tick(&mut out);
        playing(&mut out);
        end(&mut out);
        l.tick(&mut out);
        assert!(out
            .sent
            .iter()
            .rev()
            .find(|c| matches!(c, Command::Load { .. } | Command::Stop))
            .is_some_and(|c| matches!(c, Command::Stop)));
        assert_eq!(l.running, None);

        // Conduite en boucle : après b, a repart tout seul.
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("a", CueFollow::Continue, false),
                cue("b", CueFollow::Continue, false),
            ],
            true,
        );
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
        let mut l = list(
            vec![
                cue("a", CueFollow::Stop, false),
                cue("b", CueFollow::Stop, false),
            ],
            false,
        );
        l.advance(&mut out);
        playing(&mut out);
        out.state.paused = true;
        l.advance(&mut out);
        assert!(matches!(out.sent.last(), Some(Command::Play)));

        let mut l = Cuelist::default();
        let d = crate::project::LecteurData {
            items: vec![crate::project::LecteurItem {
                path: "/v/x.mp4".into(),
                clip: Default::default(),
            }],
            loop_all: true,
            shuffle: false,
            transition: crate::protocol::Transition::new(TransitionKind::Crossfade, 2.0),
        };
        l.import_lecteur(&d);
        assert!(
            l.loop_all
                && l.cues.len() == 1
                && l.cues[0].follow == CueFollow::Continue
                && l.cues[0].transition.kind == TransitionKind::Crossfade
        );
    }
    #[test]
    fn go_back_fades_out_what_the_last_go_started_and_puts_it_back_on_standby() {
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("a", CueFollow::Stop, false),
                cue("b", CueFollow::Stop, false),
                cue("c", CueFollow::Stop, false),
            ],
            false,
        );
        assert!(!l.go_back_ready(), "rien à annuler avant le premier GO");
        l.go_now(&mut out);
        playing(&mut out);
        l.go_now(&mut out);
        playing(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("b"));
        assert_eq!(l.standby, 2);
        assert!(l.go_back_ready());
        l.go_back(&mut out);
        assert!(
            matches!(out.sent.last(), Some(Command::FadeStop { secs }) if *secs == GO_BACK_FADE)
        );
        assert_eq!(l.standby, 1, "b revient en attente");
        assert_eq!(l.running, None);
        assert_eq!(out.state.owner, None);
        // Un second GO BACK n'a plus rien à annuler.
        assert!(!l.go_back_ready());
        let n = out.sent.len();
        l.go_back(&mut out);
        assert_eq!(out.sent.len(), n);
        // Le GO suivant relance b comme si de rien n'était.
        out.state.current = None;
        l.go_now(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("b"));
        assert_eq!(l.standby, 2);
    }

    #[test]
    fn go_back_follows_its_cue_when_the_list_changes_and_targets_the_go_not_the_chain() {
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("a", CueFollow::Continue, false),
                cue("b", CueFollow::Stop, false),
                cue("c", CueFollow::Stop, false),
            ],
            false,
        );
        l.go_now(&mut out);
        playing(&mut out);
        // a enchaîne sur b tout seul : le GO BACK revient quand même sur a, le cue du GO.
        end(&mut out);
        l.tick(&mut out);
        assert_eq!(loaded(&out).as_deref(), Some("b"));
        playing(&mut out);
        // Un cue ajouté en tête décale la conduite : le GO BACK retrouve a.
        l.cues.insert(0, cue("z", CueFollow::Stop, false));
        l.running = l.running.map(|r| r + 1);
        l.go_back(&mut out);
        assert!(matches!(out.sent.last(), Some(Command::FadeStop { .. })));
        assert_eq!(l.standby, 1);
        assert_eq!(l.cues[l.standby].name, "a");
    }

    #[test]
    fn go_back_does_not_cut_another_module_and_waits_before_preparing() {
        let mut out = OutputLink::new();
        let mut l = list(
            vec![
                cue("a", CueFollow::Stop, false),
                cue("b", CueFollow::Stop, false),
            ],
            false,
        );
        l.go_now(&mut out);
        playing(&mut out);
        // La sortie est passée à un autre module (diaporama) : le GO BACK ne la coupe pas.
        out.claim(Owner::Diaporama);
        let n = out.sent.len();
        l.go_back(&mut out);
        assert!(
            no_load_or_stop(&out.sent[n..])
                && !out.sent[n..]
                    .iter()
                    .any(|c| matches!(c, Command::FadeStop { .. }))
        );
        assert_eq!(l.standby, 0);
    }

    fn names(l: &Cuelist) -> Vec<String> {
        l.cues.iter().map(|c| c.name.clone()).collect()
    }

    fn header(name: &str, mode: crate::project::GroupMode, members: u32) -> CueData {
        let mut c = cue(name, CueFollow::Stop, false);
        c.control = true;
        c.group = Some(mode);
        c.members = members;
        c
    }

    #[test]
    fn dragging_cues_into_moving_and_out_of_a_group() {
        use crate::project::GroupMode::Simultaneous;
        let mut l = list(vec![header("g", Simultaneous, 0), cue("a", CueFollow::Stop, false), cue("b", CueFollow::Stop, false)], false);
        // Milieu de la ligne de l'en-tête : le cue est ajouté à la fin du groupe.
        l.move_cue(1, 3, Some(0));
        assert_eq!((names(&l), l.cues[0].members), (vec!["g".into(), "a".into(), "b".into()], 1));
        l.move_cue(2, 3, Some(0));
        assert_eq!(l.cues[0].members, 2);
        assert_eq!(l.group_of(1), Some(0));
        assert_eq!(l.group_of(2), Some(0));
        // Un cue libre posé entre deux membres entre dans le groupe.
        l.cues.push(cue("x", CueFollow::Stop, false));
        l.move_cue(3, 2, None);
        assert_eq!((names(&l), l.cues[0].members), (vec!["g".into(), "a".into(), "x".into(), "b".into()], 3));
        // Sorti du groupe : le groupe se referme.
        l.move_cue(2, 4, None);
        assert_eq!((names(&l), l.cues[0].members), (vec!["g".into(), "a".into(), "b".into(), "x".into()], 2));
        assert_eq!(l.group_of(3), None);
        // L'en-tête emmène ses membres.
        l.move_cue(0, 4, None);
        assert_eq!(names(&l), vec!["x", "g", "a", "b"]);
        assert_eq!(l.group_of(3), Some(1));
    }

    #[test]
    fn simultaneous_group_waits_for_each_prewait_and_only_the_last_media_shows() {
        use crate::project::GroupMode::Simultaneous;
        let mut out = OutputLink::new();
        let mut b = cue("b", CueFollow::Stop, false);
        b.prewait = 0.05;
        let mut l = list(vec![header("g", Simultaneous, 2), cue("a", CueFollow::Stop, false), b, cue("d", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        assert!(loads(&out).is_empty(), "le dernier média attend son attente");
        assert_eq!(l.standby, 3);
        std::thread::sleep(std::time::Duration::from_millis(80));
        l.tick(&mut out);
        assert_eq!(loads(&out), vec!["b".to_string()]);
    }

    #[test]
    fn sequence_group_starts_each_cue_when_the_previous_one_ends() {
        use crate::project::GroupMode::Sequence;
        let mut out = OutputLink::new();
        let mut l = list(vec![header("g", Sequence, 2), cue("a", CueFollow::Stop, false), cue("b", CueFollow::Stop, false), cue("z", CueFollow::Stop, false)], false);
        l.advance(&mut out);
        assert_eq!(loads(&out), vec!["a".to_string()]);
        assert_eq!(l.standby, 2);
        playing(&mut out);
        end(&mut out);
        l.tick(&mut out);
        assert_eq!(loads(&out), vec!["a".to_string(), "b".to_string()]);
        // Le dernier membre rend la main : le cue d'après attend le GO.
        assert_eq!(l.standby, 3);
    }

    #[test]
    fn go_advances_the_slides_of_a_pptstar_cue_then_leaves() {
        use crate::ext::action::{Action, ActionKind, PptOp};
        let rx = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        let port = rx.local_addr().unwrap().port();
        let mut c = cue("ppt", CueFollow::Stop, false);
        c.go_slides = true;
        c.slides = 3;
        c.actions = vec![Action { delay: 0.0, kind: ActionKind::Ppt { op: PptOp::Start(0), host: "127.0.0.1".into(), port } }];
        let mut l = list(vec![c, cue("suite", CueFollow::Stop, false)], false);
        l.running = Some(0);
        l.slide = 1;
        assert!(l.slide_go());
        assert!(l.slide_go());
        assert_eq!(l.slide, 3);
        // Dernière diapo : un GO montre l'écran noir de fin de diaporama…
        assert!(l.slide_go());
        assert_eq!(l.slide, 4);
        // …et le suivant passe au cue d'après.
        assert!(!l.slide_go());
        // L'abonnement au retour d'état envoie aussi ses messages : on cherche le « next ».
        let mut buf = [0u8; 256];
        let mut got = false;
        for _ in 0..10 {
            let Ok(n) = rx.recv(&mut buf) else { break };
            if let Ok((_, rosc::OscPacket::Message(m))) = rosc::decoder::decode_udp(&buf[..n]) {
                if m.addr == "/pptstar/next" {
                    got = true;
                    break;
                }
            }
        }
        assert!(got, "aucun /pptstar/next reçu");
    }
}
