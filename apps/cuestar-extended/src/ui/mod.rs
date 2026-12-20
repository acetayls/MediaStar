//! Régie : barre d'outils, onglets de modules, barre d'état, préférences.

mod cuelist;
mod dialogs;
mod diaporama;
mod file_info;
mod framing;
mod log_view;
mod media_editor;
pub(crate) mod missing;
mod monitor_view;
mod notes;
mod osc_window;
mod extended;
mod output_view;
mod presentation;
mod preview;
mod project_file;
mod remote_view;
mod six25;
mod status_bar;
mod supervision;
mod text_cue;
mod timefmt;
mod toolbar;
mod transition;

use crate::link::{OutputLink, Owner};

/// Média à l'écran au moment d'une relance de la sortie.
struct Resume {
    owner: Option<Owner>,
    time: f64,
    paused: bool,
    /// Diaporama : position du média.
    slide: Option<usize>,
    blackout: bool,
    since: Instant,
}
use crate::prefs::MachinePrefs;
use crate::project::{self, Project};
use crate::protocol::{Command, PatternKind};
use dialogs::{Dialogs, Kind, Pick};
use egui::{Align, Key, Layout, RichText};
use star_core::i18n::tr;
use star_ui::app_bar;
use star_ui::project_flow::{CloseAction, CloseGuard};
use star_ui::theme::{self, *};
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

/// Fenêtre du système des Télécommandes.
fn osc_viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("cuestar-osc")
}

/// Version de build : version, commit, date (onglet Système des Préférences).
pub fn build_version() -> String {
    star_core::build_version!("CueStar Extended")
}

/// Anti double-GO (onglet Système) : délai en ms, et heure du dernier GO accepté.
static DOUBLE_GO_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(300);
static LAST_GO: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

/// Vrai si ce GO part ; faux s'il suit le précédent de moins que le délai anti double-GO.
pub(crate) fn go_allowed() -> bool {
    let ms = DOUBLE_GO_MS.load(std::sync::atomic::Ordering::Relaxed);
    let mut last = LAST_GO.lock().unwrap_or_else(|e| e.into_inner());
    if ms > 0 && last.is_some_and(|t| t.elapsed() < Duration::from_millis(ms as u64)) {
        return false;
    }
    *last = Some(Instant::now());
    true
}

const AIDE_FR: &str = include_str!("../../docs/aide.md");
const HELP_EN: &str = include_str!("../../docs/help.md");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Cuelist,
    Diaporama,
    Presentation,
}

pub struct CueStarApp {
    tab: Tab,
    /// Manuel (F1).
    help: star_ui::help::HelpWindow,
    prefs: MachinePrefs,
    out: OutputLink,
    diaporama: diaporama::Diaporama,
    presentation: presentation::Presentation,
    cuelist: cuelist::Cuelist,
    output_view: output_view::OutputView,
    monitor: monitor_view::MonitorView,
    pattern: Option<PatternKind>,
    load: std::sync::Arc<std::sync::Mutex<crate::stats::Load>>,
    ctx: egui::Context,
    // ---- projet, comme JingleStar
    /// Nom donné au projet (sinon le nom du fichier).
    project_name: String,
    project_path: Option<PathBuf>,
    /// Contenu à la dernière ouverture / sauvegarde : sert à savoir s'il y a des modifications.
    saved: Project,
    /// Contenu de la dernière session écrite (sauvegarde automatique).
    session_saved: Project,
    /// La dernière sauvegarde automatique a échoué (déjà signalé).
    autosave_failing: bool,
    autosave: Option<PathBuf>,
    modified: bool,
    last_check: Instant,
    dialogs: Dialogs,
    renaming: Option<String>,
    confirm_new: bool,
    /// Écran d'accueil (dernier projet / nouveau / ouvrir), tant qu'aucun choix n'est fait :
    /// nom du dernier projet et session non enregistrée à reprendre.
    start: Option<(Option<String>, bool)>,
    /// Sortie lancée : pas pendant l'accueil (pas d'écran noir avant d'avoir choisi un projet),
    /// ni pour un nouveau projet tant que « Plein écran » n'a pas été cliqué.
    output_started: bool,
    /// Ce qui passait à l'écran avant une relance de la sortie, remis dès qu'elle est prête.
    resume: Option<Resume>,
    /// Dernier projet ouvert ou enregistré (accueil), gardé après « Nouveau ».
    recent: Option<PathBuf>,
    /// Question « Enregistrer les modifications ? » à la fermeture.
    close: CloseGuard,
    /// « Quitter CueStar ? » affiché (projet sans modification ; sinon c'est la question
    /// « Enregistrer les modifications ? » qui sert de confirmation).
    confirm_quit: bool,
    /// Fermeture confirmée : la fenêtre peut se fermer.
    quit_ok: bool,
    /// Confirmation demandée avant de sortir la sortie du plein écran (bouton « Plein écran »).
    confirm_windowed: bool,
    /// Message bien en vue (session réparée, médias introuvables…).
    alert: Option<String>,
    /// Relances automatiques de la sortie après un plantage (les dernières minutes).
    output_restarts: Vec<Instant>,
    /// Alerte « sortie figée » affichée (retirée quand la sortie répond de nouveau).
    frozen_alert: Option<String>,
    missing: usize,
    status: Option<String>,
    /// Derniers message d'état et erreur de sortie inscrits au journal (onglet Log des Préférences).
    logged: (Option<String>, Option<String>),
    window_title: String,
    /// Anti-veille (option des Préférences).
    keep_awake: star_core::keep_awake::SleepGuard,
    // ---- commande OSC
    osc: crate::osc::OscServer,
    osc_draft: crate::osc::OscSettings,
    osc_open: bool,
    remotes: remote_view::Remotes,
    remote_tab: remote_view::Tab,
    osc_last: Option<String>,
    osc_published: std::time::Instant,
    // ---- module Texte, sur le côté
    notes: notes::NotesPanel,
    /// Couches d'habillage et timers du projet (CueStar Extended).
    ext: crate::ext::layers::ExtProject,
    ext_view: extended::ExtView,
    /// Panneau latéral « Réglage » (réglages Extended du cue) affiché.
    show_cue_panel: bool,
    /// Ordre des panneaux latéraux, du bord droit vers le centre.
    side_order: [Side; 3],
    show_notes: bool,
    // ---- mode Show
    /// « Quitter le mode Show ? » affiché.
    show_exit: bool,
    /// Mode Show et cue en attente, gardés pour une reprise après un arrêt inattendu.
    show_file: star_core::show::ShowFile,
    /// Reprise après un arrêt inattendu : la sortie s'ouvre à la première image.
    show_recovered: bool,
}

impl CueStarApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        theme::apply(&cc.egui_ctx);
        // Fenêtres flottantes rouvertes là où elles ont été fermées, d'un lancement à l'autre.
        if let Some(p) = crate::project::APP.config_file("fenetres.json") {
            star_ui::floating::remember_in(p);
        }
        let prefs = MachinePrefs::load();
        crate::ext::apply_dmx(&crate::ext::dmx::load());
        star_core::i18n::set_lang(prefs.language);
        let (show_file, recovery) = star_core::show::ShowFile::open(project::APP);
        timefmt::set_timecode(prefs.timecode);
        let mut app = Self {
            tab: Tab::Cuelist,
            prefs,
            out: OutputLink::new(),
            diaporama: Default::default(),
            presentation: Default::default(),
            cuelist: Default::default(),
            output_view: Default::default(),
            monitor: Default::default(),
            pattern: None,
            load: crate::stats::start(),
            ctx: cc.egui_ctx.clone(),
            project_name: String::new(),
            project_path: project::last_project_path(),
            saved: Project::default(),
            session_saved: Project::default(),
            autosave_failing: false,
            autosave: project::autosave_path(),
            modified: false,
            last_check: Instant::now(),
            dialogs: Dialogs::default(),
            renaming: None,
            confirm_new: false,
            start: None,
            output_started: false,
            resume: None,
            recent: recent_project_path().or_else(project::last_project_path),
            close: CloseGuard::default(),
            confirm_quit: false,
            quit_ok: false,
            confirm_windowed: false,
            alert: None,
            output_restarts: Vec::new(),
            frozen_alert: None,
            missing: 0,
            status: None,
            logged: (None, None),
            keep_awake: Default::default(),
            window_title: String::new(),
            osc: {
                let ctx = cc.egui_ctx.clone();
                crate::osc::OscServer::start(
                    &crate::osc::OscSettings::load(),
                    std::sync::Arc::new(move || ctx.request_repaint()),
                )
            },
            osc_draft: crate::osc::OscSettings::load(),
            osc_open: false,
            help: star_ui::help::HelpWindow::new(AIDE_FR, HELP_EN)
                .app("CueStar Extended")
                .version(crate::VERSION),
            remotes: {
                let ctx = cc.egui_ctx.clone();
                remote_view::Remotes::new(std::sync::Arc::new(move || ctx.request_repaint()))
            },
            remote_tab: Default::default(),
            osc_last: None,
            osc_published: std::time::Instant::now(),
            notes: Default::default(),
            ext: Default::default(),
            ext_view: Default::default(),
            show_cue_panel: true,
            side_order: [Side::Settings, Side::Text, Side::Preview],
            show_notes: true,
            show_exit: false,
            show_file,
            show_recovered: false,
        };
        // Session restaurée au lancement (copie datée gardée), comme JingleStar.
        if let Some(p) = app.autosave.clone() {
            let s = project::load_session(&p);
            if s.alert.is_none() {
                project::snapshot_session(&p);
            }
            app.alert = s.alert;
            app.apply_project(&s.project);
            app.session_saved = s.project.clone();
            // Modifié tant que la session diffère du projet enregistré.
            let file = app
                .project_path
                .as_deref()
                .and_then(|p| Project::load(p).ok());
            // Accueil : reprendre la session si elle a des modifications non enregistrées.
            let resume = match (&app.project_path, &file) {
                (Some(_), Some(f)) => app.snapshot() != *f,
                (Some(_), None) => true,
                (None, _) => s.project != Project::default(),
            };
            app.saved = file.unwrap_or_else(|| s.project.clone());
            let name = app
                .recent
                .as_deref()
                .and_then(|p| Project::load(p).ok())
                .map(|p| p.name.trim().to_string())
                .filter(|n| !n.is_empty());
            app.start = Some((name, resume));
        } else {
            app.start = Some((None, false));
        }
        // Arrêt inattendu en mode Show (option des Préférences) : pas d'accueil, la session
        // restaurée est celle du spectacle ; le cue en attente revient, rien ne joue.
        if let Some(r) = recovery.filter(|_| app.autosave.is_some()) {
            app.start = None;
            app.show_recovered = true;
            if let Some(&i) = r.standby.first() {
                app.cuelist.set_standby(i);
            }
            app.alert = Some(star_ui::show_mode::recovered_message().into());
        }
        // La sortie s'ouvre une fois le projet choisi (voir `ensure_output`).
        app
    }
}

impl CueStarApp {
    /// Une panique rattrapée : bandeau (une fois), le journal a les détails.
    fn internal_error(&mut self) {
        if self.alert.is_none() {
            self.alert = Some(tr("Erreur interne de l'affichage (détails dans le journal). La sortie et la lecture continuent ; enregistrez et relancez après le spectacle.", "Internal display error (details in the log). Output and playback go on; save and restart after the show.").into());
        }
    }

    /// Tout ce qui ne dessine rien : appelé avant chaque `ui`, et seul quand la fenêtre est
    /// réduite. La sortie, l'OSC, les enchaînements de la Cuelist et la sauvegarde de la session
    /// continuent donc régie réduite.
    fn logic_inner(&mut self, ctx: &egui::Context) {
        let had_mpv_report = self.out.state.mpv_missing.is_some();
        // Charge de la machine, pour le journal des pertes d'images (mesurée une fois par seconde).
        if let Ok(l) = self.load.lock() {
            self.out.state.machine_load = (l.cpu, l.gpu);
        }
        if self.out.drops_to_log() {
            let mut v = Vec::new();
            let thumbs = self.cuelist.thumbs_pending() + self.diaporama.thumbs_pending();
            if thumbs > 0 {
                v.push(format!("{thumbs} vignette(s) en fabrication"));
            }
            if self.presentation.rendering() {
                v.push("rendu de pages du PDF".to_string());
            }
            if self.cuelist.previewing() {
                v.push("aperçu NEXT en lecture".to_string());
            }
            self.out.state.regie_busy = v.join(", ");
        }
        self.out.poll();
        // Sans libmpv, la sortie démarre sur la mire : le bouton doit le refléter.
        if !had_mpv_report && self.out.state.mpv_missing.is_some() {
            self.pattern = Some(PatternKind::Bars);
        }

        self.watch_output();
        self.poll_osc();
        self.log_messages();
        let busy = self.out.state.current.is_some() || self.out.state.slide.is_some();
        // Média en lecture : environ 60 images par seconde (barres de lecture fluides) ; sinon
        // 20 fois par seconde pendant une lecture, 4 fois au repos.
        let every = if self.out.state.playing() {
            16
        } else if busy {
            50
        } else {
            250
        };
        ctx.request_repaint_after(Duration::from_millis(every));
        if self.start.is_some() {
            return;
        }
        if std::mem::take(&mut self.show_recovered) {
            self.ensure_output();
        }
        // Mode Show : rien de ce qui modifie le projet ne reste ouvert ; état noté pour une reprise.
        if star_core::show::is_on() {
            self.renaming = None;
            self.confirm_new = false;
            self.osc_open = false;
            self.output_view.open = false;
            self.cuelist.show_lock();
            self.diaporama.show_lock();
            self.presentation.show_lock();
        } else {
            self.show_exit = false;
        }
        self.show_file.update(vec![self.cuelist.standby()]);
        // Présentation (rendus, télécommande) et Cuelist, quel que soit l'onglet affiché.
        self.resume_output();
        self.presentation.tick(ctx, &mut self.out);
        text_cue::attach(ctx);
        self.cuelist.tick(&mut self.out);
        for t in crate::ext::frame(&self.ext, &mut self.out) {
            // Compte à rebours arrivé à zéro : le GO part si le timer est réglé ainsi.
            if self.ext.timers.get(t).is_some_and(|d| d.go_at_zero) {
                self.cuelist.go_from_timer(&mut self.out);
            }
        }
        self.track_changes();
        self.update_keep_awake();
    }

    fn ui_inner(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some((pick, files)) = self.dialogs.take() {
            self.on_picked(pick, files);
        }
        if self.start.is_some() {
            self.start_screen(ui);
            self.update_title(&ctx);
            return;
        }
        // Fermeture : modifications relevées tout de suite (sinon toutes les 500 ms).
        if ctx.input(|i| i.viewport().close_requested()) {
            self.modified = self.snapshot() != self.saved;
        }
        // Projet sans modification : on demande quand même avant de quitter (la sortie s'arrête).
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_ok && !self.modified {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_quit = true;
        }
        self.confirm_quit_dialog(&ctx);
        let name = self.display_name().unwrap_or_default();
        if let Some(CloseAction::Save) = self.close.update(&ctx, self.modified, &name) {
            // « Enregistrer » à la question de fermeture : c'est la confirmation.
            self.quit_ok = true;
            self.save(&ctx);
        }
        let typing = ctx.egui_wants_keyboard_input();
        self.presentation
            .keys(&ctx, &mut self.out, typing, self.tab == Tab::Presentation);
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help.toggle();
        }
        DOUBLE_GO_MS.store(
            self.prefs.double_go_ms,
            std::sync::atomic::Ordering::Relaxed,
        );
        // Échap ferme la confirmation « Quitter le plein écran ? » sans mettre la sortie au noir.
        // Un menu ou une liste ouverts : Échap les ferme, sans couper la sortie.
        if !typing
            && !self.confirm_windowed
            && !egui::Popup::is_any_open(&ctx)
            && self.prefs.escape_black
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.out.send(Command::Stop);
        }
        // F : sortie en plein écran ou dans une fenêtre, sans toucher à la lecture (pas pendant une
        // saisie ; pas en mode Show, où la sortie reste en plein écran).
        let locked = star_core::show::is_on();
        if !typing && !locked && ctx.input(|i| i.modifiers.is_none() && i.key_pressed(Key::F)) {
            self.out.send(Command::Fullscreen { on: None });
        }
        // Raccourcis de fichier habituels. Ctrl+Maj+S d'abord : Ctrl+S l'attraperait aussi.
        let cmd = egui::Modifiers::COMMAND;
        let (save_as, save, open, new) = ctx.input_mut(|i| {
            let save_as = i.consume_key(cmd | egui::Modifiers::SHIFT, Key::S);
            let save = i.consume_key(cmd, Key::S);
            let open = i.consume_key(cmd, Key::O);
            let new = i.consume_key(cmd, Key::N);
            (save_as, save, open, new)
        });
        // Mode Show : ni Ouvrir, ni Nouveau, ni Enregistrer sous.
        if save_as && !locked {
            self.dialogs
                .show(&ctx, Pick::SaveProject, Kind::SaveProject);
        } else if save {
            self.save(&ctx);
        }
        if open && !locked {
            self.dialogs
                .show(&ctx, Pick::OpenProject, Kind::OpenProject);
        }
        if new && !locked {
            self.confirm_new = true;
        }

        app_bar::show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| {
                // Une seule ligne, jamais repliée : un texte trop long est coupé (« … »).
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.horizontal_centered(|ui| {
                    // Version à droite d'abord : le reste de la barre s'arrête avant elle.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("CueStar {}", env!("CARGO_PKG_VERSION")))
                                    .color(TEXT_DIM),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                        ui.separator();
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                            self.output_badge(ui);
                            ui.separator();
                            self.status_bar(ui);
                        });
                    });
                });
            });
        if self.alert.is_some() || self.missing > 0 {
            egui::Panel::top("alerts")
                .frame(egui::Frame::new())
                .show_separator_line(false)
                .show(ui, |ui| self.alerts(ui));
        }
        // Barre latérale à droite : Aperçu (CURRENT, NEXT) puis Texte tout à droite. Un panneau
        // fermé laisse une languette dans une bande au bord droit, qui le rouvre.
        if self.cuelist.hide_preview || !self.show_notes || (!self.show_cue_panel && self.tab == Tab::Cuelist) {
            egui::Panel::right("languettes")
                .resizable(false)
                .exact_size(30.0)
                .frame(egui::Frame::new().fill(BG).inner_margin(2))
                .show(ui, |ui| {
                    let tab = |ui: &mut egui::Ui, text: &str, tip: &str| -> bool {
                        let label: String = text
                            .chars()
                            .filter(|c| *c != ' ')
                            .flat_map(|c| [c, '\n'])
                            .collect();
                        let b = egui::Button::new(
                            RichText::new(label.trim_end()).small().color(TEXT_DIM),
                        )
                        .fill(PANEL)
                        .corner_radius(6)
                        .min_size(egui::vec2(26.0, 100.0));
                        ui.add(b).on_hover_text(tip).clicked()
                    };
                    if self.cuelist.hide_preview
                        && tab(
                            ui,
                            tr("◀ APERÇU", "◀ PREVIEW"),
                            tr(
                                "Afficher l'aperçu (CURRENT, NEXT)",
                                "Show the preview (CURRENT, NEXT)",
                            ),
                        )
                    {
                        self.cuelist.hide_preview = false;
                    }
                    if !self.show_cue_panel
                        && self.tab == Tab::Cuelist
                        && tab(ui, tr("◀ RÉGLAGE", "◀ SETTINGS"), tr("Afficher les réglages du cue (source NDI, groupe, actions DMX…)", "Show the cue settings (NDI source, group, DMX actions…)"))
                    {
                        self.show_cue_panel = true;
                    }
                    if !self.show_notes
                        && tab(
                            ui,
                            tr("◀ TEXTE", "◀ TEXT"),
                            tr(
                                "Afficher le Texte : la conduite écrite",
                                "Show the Text: the written running order",
                            ),
                        )
                    {
                        self.show_notes = true;
                    }
                });
        }
        // Les trois panneaux latéraux se rangent dans l'ordre choisi (le premier est contre le bord
        // droit) ; on les glisse par leur poignée « ⠿ ».
        let mut moved: Option<(Side, Side)> = None;
        for side in self.side_order {
            let shown = match side {
                Side::Settings => self.show_cue_panel && self.tab == Tab::Cuelist,
                Side::Text => self.show_notes,
                Side::Preview => !self.cuelist.hide_preview,
            };
            if shown {
                self.side_panel(ui, side, &mut moved);
            }
        }
        if let Some((from, to)) = moved {
            let pf = self.side_order.iter().position(|s| *s == from);
            let pt = self.side_order.iter().position(|s| *s == to);
            if let (Some(pf), Some(pt)) = (pf, pt) {
                self.side_order.swap(pf, pt);
            }
        }
        missing::set_gaps(&self.prefs, &self.out.state);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(10))
            .show(ui, |ui| match self.tab {
                Tab::Diaporama => self.diaporama.ui(ui, &mut self.out, typing),
                Tab::Presentation => self.presentation.ui(ui, &mut self.out, typing),
                Tab::Cuelist => {
                    self.cuelist.ext_open = self.ext_view.open;
                    self.cuelist.ui(ui, &mut self.out, typing);
                    if std::mem::take(&mut self.cuelist.ext_toggle) {
                        self.ext_view.open = !self.ext_view.open;
                    }
                }
            });

        self.confirm_windowed_dialog(&ctx);
        self.monitor.end_frame(&mut self.out);
        let warp = self.prefs.warp.enabled.then(|| self.prefs.warp.geom());
        self.monitor.show(&ctx, &mut self.out, warp);
        self.help.show(&ctx);
        self.osc_window(&ctx);
        self.extended_window(&ctx);
        if let output_view::Action::Restart = self.output_view.show(
            &ctx,
            &mut self.prefs,
            &mut self.show_file,
            &mut self.out,
            &mut self.pattern,
        ) {
            self.restart_output();
        }
        if self.show_exit && star_ui::show_mode::exit_dialog(&ctx, "cuestar-show-exit").is_some() {
            self.show_exit = false;
        }
        star_ui::show_mode::paint_frame(&ctx);
        match self.tab {
            Tab::Cuelist => self.cuelist.handle_drops(&ctx),
            Tab::Diaporama | Tab::Presentation => {}
        }

        self.update_title(&ctx);
    }
}


/// Les trois panneaux latéraux.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Preview,
    Settings,
    Text,
}

/// Poignée de déplacement d'un panneau latéral : toute la ligne d'en-tête se saisit et se glisse
/// sur un autre panneau pour échanger leurs places.
fn side_grip(ui: &mut egui::Ui, side: Side) {
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 22.0));
    let r = ui
        .interact(rect, ui.make_persistent_id(("poignee", side as u8)), egui::Sense::drag())
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(tr("Glisser sur un autre panneau pour changer l'ordre", "Drag onto another panel to change the order"));
    r.dnd_set_drag_payload(side);
    ui.label(RichText::new("⠿").color(TEXT_DIM));
}

/// Pendant un glissement, le panneau survolé s'entoure ; au relâchement les deux échangent leurs places.
fn side_drop(ui: &egui::Ui, side: Side, rect: egui::Rect, moved: &mut Option<(Side, Side)>) {
    let Some(from) = egui::DragAndDrop::payload::<Side>(ui.ctx()) else { return };
    if *from == side || !ui.ctx().pointer_latest_pos().is_some_and(|p| rect.contains(p)) {
        return;
    }
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
    if ui.input(|i| i.pointer.any_released()) {
        *moved = Some((*from, side));
    }
}

impl CueStarApp {
    fn side_panel(&mut self, ui: &mut egui::Ui, side: Side, moved: &mut Option<(Side, Side)>) {
        let rect = match side {
            Side::Settings => {
            egui::Panel::right("cue-reglages")
                .resizable(true)
                .default_size(300.0)
                .min_size(220.0)
                .frame(egui::Frame::new().fill(PANEL).inner_margin(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        side_grip(ui, Side::Settings);
                        ui.label(RichText::new(tr("RÉGLAGE", "SETTINGS")).strong().color(ACCENT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("✕").on_hover_text(tr("Masquer (languette « RÉGLAGE » à droite pour le réafficher)", "Hide (“SETTINGS” tab on the right to show it again)")).clicked() {
                                self.show_cue_panel = false;
                            }
                        });
                    });
                    egui::ScrollArea::vertical().id_salt("cue-reglages-defile").auto_shrink([false, false]).show(ui, |ui| self.cuelist.inspector(ui));
                })
                .response
                .rect
            }
            Side::Text => {
            let rect = egui::Panel::right("texte")
                .resizable(true)
                .default_size(340.0)
                .min_size(220.0)
                .frame(egui::Frame::new().fill(PANEL).inner_margin(8))
                .show(ui, |ui| {
                    self.notes.current = match self.tab {
                        Tab::Cuelist => 0,
                        Tab::Diaporama => 1,
                        Tab::Presentation => 2,
                    };
                    ui.horizontal(|ui| {
                        side_grip(ui, Side::Text);
                        ui.label(RichText::new(tr("TEXTE", "TEXT")).strong().color(ACCENT));
                        ui.label(RichText::new(notes::tabs()[self.notes.current]).small().color(TEXT_DIM))
                            .on_hover_text(tr("Chaque onglet (Cuelist, Diaporama, Présentation) a son propre texte, enregistré avec le projet", "Each tab (Cuelist, Slideshow, Presentation) has its own text, saved with the project"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("✕").on_hover_text(tr("Masquer le texte (languette « TEXTE » à droite pour le réafficher)", "Hide the text (“TEXT” tab on the right to show it again)")).clicked() {
                                self.show_notes = false;
                            }
                        });
                    });
                    let area = ui.available_rect_before_wrap();
                    self.notes.ui(ui, area);
                })
                .response
                .rect;
            if std::mem::take(&mut self.notes.import_requested) {
                self.dialogs.show(&ui.ctx().clone(), Pick::NotesImport, Kind::Text);
            }
            rect
            }
            Side::Preview => {
            egui::Panel::right("apercu")
                .resizable(true)
                .default_size(380.0)
                .min_size(160.0)
                .frame(egui::Frame::new().fill(PANEL).inner_margin(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        side_grip(ui, Side::Preview);
                        ui.label(RichText::new(tr("APERÇU", "PREVIEW")).strong().color(ACCENT));
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("apercu-defile")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.side_column(ui))
                })
                .response
                .rect
            }
        };
        side_drop(ui, side, rect, moved);
    }
}

impl eframe::App for CueStarApp {
    /// Seule la fenêtre de projet est retenue d'un lancement à l'autre, pas l'état interne d'egui.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    /// Une panique ici ou dans l'affichage ne ferme pas la régie : la sortie est un autre
    /// processus et continue ; un bandeau prévient, le journal a les détails.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.logic_inner(ctx))).is_err()
        {
            self.internal_error();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.ui_inner(ui))).is_err() {
            self.internal_error();
        }
    }

    fn on_exit(&mut self) {
        // Fermé depuis l'accueil : la session restaurée reste telle quelle.
        self.flush_session();
        self.show_file.close();
        star_ui::floating::save_places();
        self.out.stop();
    }
}

#[cfg(test)]
mod manual_tests {
    /// Les liens internes des deux manuels mènent tous à un titre.
    #[test]
    fn manual_links_resolve() {
        for src in [super::AIDE_FR, super::HELP_EN] {
            let broken = star_ui::help::broken_links(src);
            assert!(broken.is_empty(), "liens sans titre : {broken:?}");
        }
    }
}

/// Dernier projet ouvert ou enregistré, proposé à l'accueil (« dernier-projet.txt » suit le
/// projet de la session et se vide après « Nouveau »).
fn recent_project_path() -> Option<PathBuf> {
    let s = std::fs::read_to_string(project::APP.config_file("projet-recent.txt")?).ok()?;
    let p = PathBuf::from(s.trim());
    (!p.as_os_str().is_empty()).then_some(p)
}

fn remember_recent(p: &std::path::Path) {
    if let Some(f) = project::APP.config_file("projet-recent.txt") {
        let _ = std::fs::write(f, p.to_string_lossy().as_bytes());
    }
}
