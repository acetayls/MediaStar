//! Régie : barre d'outils, onglets de modules, barre d'état, préférences.

mod cuelist;
mod diaporama;
mod dialogs;
mod file_info;
mod framing;
mod timefmt;
mod preview;
mod media_editor;
mod monitor_view;
mod notes;
mod remote_view;
mod log_view;
mod output_view;
mod six25;
mod presentation;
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
use star_core::i18n::tr;
use crate::project::{self, Project};
use crate::protocol::{Command, PatternKind};
use dialogs::{Dialogs, Kind, Pick};
use star_ui::project_flow::{start_screen, CloseAction, CloseGuard, StartChoice, StartInfo};
use std::path::PathBuf;
use std::time::Instant;
use egui::{Align, Color32, Key, Layout, RichText};
use star_ui::theme::{self, *};
use star_ui::icons::Icon;
use star_ui::{app_bar, widgets};
use std::time::Duration;

/// Fenêtre du système des Télécommandes.
fn osc_viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("cuestar-osc")
}

/// Version de build : version, commit, date (onglet Système des Préférences).
pub fn build_version() -> String {
    format!("CueStar {} · {} · {}", env!("CARGO_PKG_VERSION"), env!("STAR_GIT"), env!("STAR_BUILD_DATE"))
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
    /// Anti-veille en cours (option des Préférences) ; dernier échec, pour ne pas réessayer à chaque image.
    keep_awake: Option<keepawake::KeepAwake>,
    keep_awake_failed: Option<Instant>,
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
    show_notes: bool,
}

impl CueStarApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        theme::apply(&cc.egui_ctx);
        // Fenêtres flottantes rouvertes là où elles ont été fermées, d'un lancement à l'autre.
        if let Some(p) = crate::project::APP.config_file("fenetres.json") {
            star_ui::floating::remember_in(p);
        }
        let prefs = MachinePrefs::load();
        star_core::i18n::set_lang(prefs.language);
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
            keep_awake: None,
            keep_awake_failed: None,
            window_title: String::new(),
            osc: {
                let ctx = cc.egui_ctx.clone();
                crate::osc::OscServer::start(&crate::osc::OscSettings::load(), std::sync::Arc::new(move || ctx.request_repaint()))
            },
            osc_draft: crate::osc::OscSettings::load(),
            osc_open: false,
            help: star_ui::help::HelpWindow::new(AIDE_FR, HELP_EN).app("CueStar").version(crate::VERSION),
            remotes: {
                let ctx = cc.egui_ctx.clone();
                remote_view::Remotes::new(std::sync::Arc::new(move || ctx.request_repaint()))
            },
            remote_tab: Default::default(),
            osc_last: None,
            osc_published: std::time::Instant::now(),
            notes: Default::default(),
            show_notes: true,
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
            let file = app.project_path.as_deref().and_then(|p| Project::load(p).ok());
            // Accueil : reprendre la session si elle a des modifications non enregistrées.
            let resume = match (&app.project_path, &file) {
                (Some(_), Some(f)) => app.snapshot() != *f,
                (Some(_), None) => true,
                (None, _) => s.project != Project::default(),
            };
            app.saved = file.unwrap_or_else(|| s.project.clone());
            let name = app.recent.as_deref().and_then(|p| Project::load(p).ok()).map(|p| p.name.trim().to_string()).filter(|n| !n.is_empty());
            app.start = Some((name, resume));
        } else {
            app.start = Some((None, false));
        }
        // La sortie s'ouvre une fois le projet choisi (voir `ensure_output`).
        app
    }

    // ------------------------------------------------------------ projet

    fn snapshot(&self) -> Project {
        Project { name: self.project_name.clone(), lecteur: Default::default(), diaporama: self.diaporama.to_data(), cuelist: self.cuelist.to_data(), presentation: self.presentation.to_data(), notes: self.notes.texts[0].clone(), notes_diaporama: self.notes.texts[1].clone(), notes_presentation: self.notes.texts[2].clone() }
    }

    fn apply_project(&mut self, p: &Project) {
        self.project_name = p.name.clone();
        self.diaporama.load_data(&p.diaporama);
        self.cuelist.load_data(&p.cuelist);
        self.presentation.load_data(&p.presentation);
        // Ancien projet : la playlist du Lecteur passe dans la Cuelist.
        self.cuelist.import_lecteur(&p.lecteur);
        self.notes.texts = [p.notes.clone(), p.notes_diaporama.clone(), p.notes_presentation.clone()];
        self.missing = p.clone().missing_files().len();
    }

    fn display_name(&self) -> Option<String> {
        let n = self.project_name.trim();
        if !n.is_empty() {
            return Some(n.to_string());
        }
        self.project_path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned())
    }

    fn open_project(&mut self, path: PathBuf) {
        match Project::load_checked(&path) {
            Ok((mut p, repaired)) => {
                // Projet copié depuis un autre ordinateur : médias cherchés près du fichier projet.
                let moved = p.resolve_moved(&path);
                self.out.send(Command::Stop);
                self.apply_project(&p);
                self.saved = p;
                self.modified = false;
                remember_recent(&path);
                self.recent = Some(path.clone());
                self.project_path = Some(path);
                project::remember_project_path(self.project_path.as_deref());
                let mut msg = tr("Projet ouvert", "Project opened").to_string();
                if moved > 0 {
                    msg += &trf!(" ({moved} média(s) retrouvé(s) près du projet)", " ({moved} media found next to the project)");
                }
                if repaired {
                    self.alert = Some(tr("Le projet contenait des valeurs invalides : elles ont repris leur réglage par défaut.", "The project had invalid values: they were reset to their defaults.").into());
                }
                self.status = Some(msg);
            }
            Err(e) => self.status = Some(trf!("Ouverture impossible : {e}", "Cannot open: {e}")),
        }
    }

    fn new_project(&mut self) {
        self.out.send(Command::Stop);
        let p = Project::default();
        self.apply_project(&p);
        self.saved = p;
        self.project_path = None;
        project::remember_project_path(None);
        self.status = Some(tr("Nouveau projet", "New project").into());
    }

    /// « Enregistrer » : dans le projet ouvert, sinon « Enregistrer sous… ».
    fn save(&mut self, ctx: &egui::Context) {
        match self.project_path.clone() {
            Some(p) => self.save_as(p),
            None => self.dialogs.show(ctx, Pick::SaveProject, Kind::SaveProject),
        }
    }

    fn save_as(&mut self, path: PathBuf) {
        let p = self.snapshot();
        match p.save(&path) {
            Ok(()) => {
                self.status = Some(trf!("Projet enregistré : {}", "Project saved: {}", path.display()));
                self.saved = p;
                self.modified = false;
                remember_recent(&path);
                self.recent = Some(path.clone());
                self.project_path = Some(path);
                project::remember_project_path(self.project_path.as_deref());
            }
            Err(e) => {
                self.status = Some(trf!("Enregistrement impossible : {e}", "Cannot save: {e}"));
                // Fermeture en attente de cet enregistrement : la fenêtre reste ouverte.
                self.close.abort();
                self.quit_ok = false;
            }
        }
    }

    fn on_picked(&mut self, pick: Pick, files: Vec<PathBuf>) {
        let Some(first) = files.first().cloned() else {
            // « Enregistrer sous » annulé : la fenêtre ne se ferme pas.
            if matches!(pick, Pick::SaveProject) {
                self.close.abort();
                self.quit_ok = false;
            }
            return;
        };
        match pick {
            Pick::SaveProject => self.save_as(first),
            Pick::OpenProject => {
                self.open_project(first);
                self.start = None;
                self.ensure_output();
            }
            Pick::NotesImport => match self.notes.import(&first) {
                Ok(m) | Err(m) => self.status = Some(m),
            },
            Pick::Relocate => {
                let mut p = self.snapshot();
                let fixed = p.relocate(&first);
                self.apply_project(&p);
                self.status = Some(trf!("{fixed} média(s) retrouvé(s), {} encore introuvable(s)", "{fixed} media found, {} still missing", self.missing));
            }
        }
    }

    /// Modifications et sauvegarde automatique de la session (deux fois par seconde au plus).
    fn track_changes(&mut self) {
        if self.last_check.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.last_check = Instant::now();
        let now = self.snapshot();
        self.modified = now != self.saved;
        if now != self.session_saved {
            // Écriture ratée (disque plein, fichier pris par un antivirus) : réessayée à la
            // vérification suivante, et signalée une fois.
            let res = self.autosave.as_ref().map(|p| now.save_with_backup(p));
            match res {
                Some(Err(e)) => {
                    if !self.autosave_failing {
                        self.autosave_failing = true;
                        let msg = format!("Sauvegarde automatique de la session impossible ({e}) : nouvel essai toutes les demi-secondes.");
                        star_core::log::warn(&msg);
                        self.status = Some(msg);
                    }
                }
                _ => {
                    if std::mem::take(&mut self.autosave_failing) {
                        star_core::log::write("Sauvegarde automatique de la session rétablie");
                    }
                    self.session_saved = now;
                }
            }
        }
    }

    /// Écran d'accueil : dernier projet, nouveau, ouvrir (ou reprendre la session non enregistrée).
    fn start_screen(&mut self, ui: &mut egui::Ui) {
        let Some((last_name, resume)) = self.start.clone() else { return };
        let last = self.recent.clone();
        let info = StartInfo {
            logo: app_bar::Logo::Cue,
            app: "CueStar",
            version: crate::VERSION,
            last: last.as_deref(),
            last_name: last_name.as_deref(),
            resume,
            busy: self.dialogs.open.is_some(),
        };
        match start_screen(ui, &info) {
            Some(StartChoice::OpenLast) => {
                if let Some(p) = last {
                    self.open_project(p);
                }
                self.start = None;
                self.ensure_output();
            }
            // Nouveau projet : la sortie attend le clic sur « Plein écran ».
            Some(StartChoice::New) => {
                self.new_project();
                self.start = None;
            }
            Some(StartChoice::Open) => self.dialogs.show(ui.ctx(), Pick::OpenProject, Kind::OpenProject),
            Some(StartChoice::Resume) => {
                self.start = None;
                self.ensure_output();
            }
            None => {}
        }
    }

    fn flush_session(&mut self) {
        let now = self.snapshot();
        if let Some(p) = &self.autosave {
            let _ = now.save_with_backup(p);
        }
        self.session_saved = now;
    }

    /// Empêche la mise en veille tant que CueStar est ouvert, si l'option est cochée.
    fn update_keep_awake(&mut self) {
        let want = self.prefs.prevent_sleep;
        // Après un échec (pas de D-Bus…), nouvel essai au bout de 30 s seulement : la tentative est lente.
        let may_retry = self.keep_awake_failed.is_none_or(|t| t.elapsed() > Duration::from_secs(30));
        if want && self.keep_awake.is_none() && may_retry {
            self.keep_awake_failed = Some(Instant::now());
            match keepawake::Builder::default()
                .display(true)
                .idle(true)
                .sleep(true)
                .reason(tr("Spectacle en cours", "Show in progress"))
                .app_name("CueStar")
                .app_reverse_domain("com.acetayls.CueStar")
                .create()
            {
                Ok(k) => {
                    self.keep_awake = Some(k);
                    self.keep_awake_failed = None;
                }
                Err(e) => self.status = Some(trf!("Anti-veille indisponible : {e}", "Sleep prevention unavailable: {e}")),
            }
        } else if !want {
            self.keep_awake = None;
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match self.display_name() {
            Some(n) => format!("CueStar — {n}{}", if self.modified { " ●" } else { "" }),
            None => "CueStar".to_string(),
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    fn project_title(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(buf) = self.renaming.as_mut() {
                // Entrée valide, Échap ou un clic ailleurs annule.
                let id = ui.make_persistent_id("rename-project");
                let resp = ui.add(egui::TextEdit::singleline(buf).id(id).font(egui::FontId::proportional(17.0)).desired_width(220.0));
                if !resp.has_focus() && !resp.lost_focus() {
                    resp.request_focus();
                }
                if resp.lost_focus() {
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    let name = buf.trim().to_string();
                    self.renaming = None;
                    if enter {
                        self.project_name = name;
                    }
                }
            } else {
                let name = self.display_name().unwrap_or_else(|| tr("Sans titre", "Untitled").to_string());
                let mut tip = tr("Double-clic pour renommer le projet (le fichier garde son nom)", "Double-click to rename the project (the file keeps its name)").to_string();
                if let Some(p) = &self.project_path {
                    tip = format!("{tip}\n{}", p.display());
                }
                let resp = ui
                    .add(egui::Label::new(RichText::new(&name).strong().size(20.0).color(Color32::WHITE)).truncate().sense(egui::Sense::click()))
                    .on_hover_text(tip);
                if resp.double_clicked() {
                    self.renaming = Some(name);
                }
                if self.modified {
                    ui.label(RichText::new("●").size(13.0).color(ACCENT)).on_hover_text(tr("Modifications non enregistrées", "Unsaved changes"));
                }
            }
            ui.menu_button(RichText::new("▾").color(TEXT_DIM), |ui| {
                if ui.button(tr("Nouveau (Ctrl+N)", "New (Ctrl+N)")).on_hover_text(tr("Projet vierge (les préférences de la machine sont gardées). Pensez à enregistrer le projet en cours.", "Blank project (the machine preferences are kept). Remember to save the current project.")).clicked() {
                    self.confirm_new = true;
                    ui.close();
                }
                if ui.button(tr("Ouvrir… (Ctrl+O)", "Open… (Ctrl+O)")).clicked() {
                    self.dialogs.show(ui.ctx(), Pick::OpenProject, Kind::OpenProject);
                    ui.close();
                }
                if ui.button(tr("Enregistrer sous… (Ctrl+Maj+S)", "Save as… (Ctrl+Shift+S)")).clicked() {
                    self.dialogs.show(ui.ctx(), Pick::SaveProject, Kind::SaveProject);
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Renommer le projet", "Rename the project")).clicked() {
                    self.renaming = Some(self.display_name().unwrap_or_default());
                    ui.close();
                }
                ui.separator();
                ui.horizontal(|ui| {
                    use star_core::i18n::Lang;
                    ui.label(tr("Langue", "Language"));
                    let before = self.prefs.language;
                    ui.selectable_value(&mut self.prefs.language, Lang::Fr, "Français");
                    ui.selectable_value(&mut self.prefs.language, Lang::En, "English");
                    if self.prefs.language != before {
                        star_core::i18n::set_lang(self.prefs.language);
                        self.prefs.save();
                    }
                });
            })
            .response
            .on_hover_text(tr("Nouveau, Ouvrir, Enregistrer sous", "New, Open, Save as"));
        });
    }

    /// Messages OSC reçus depuis la dernière image.
    fn poll_osc(&mut self) {
        // Télécommandes (MIDI, consoles) : mêmes commandes que l'OSC.
        let (sh, lp) = (false, self.cuelist.looping());
        let mut msgs: Vec<crate::osc::Msg> = self.remotes.poll(|f| match f {
            crate::remote::Flag::Shuffle => sh,
            crate::remote::Flag::Loop => lp,
        });
        let received = self.osc.poll();
        let changed = !received.is_empty();
        for m in received {
            self.osc_last = Some(format!("/{} {:?}", m.path, m.args));
            msgs.push(m);
        }
        for m in msgs {
            let path = m.path.clone();
            if path == "noir" || path == "black" {
                // Calque noir : 1 (ou « on ») le met, 0 (« off ») le retire, sans valeur il bascule.
                let on = if m.args.is_empty() { !self.out.state.blackout } else { m.flag() };
                self.out.set_blackout(on);
            } else if path == "output/drops/reset" {
                self.out.reset_drops();
            } else if let Some(cmd) = path.strip_prefix("cuelist/").or_else(|| path.strip_prefix("lecteur/")) {
                // « lecteur/… » : adresses de l'ancien Lecteur, servies par la Cuelist.
                self.cuelist.handle_osc(cmd, &m, &mut self.out);
            } else if let Some(cmd) = path.strip_prefix("diaporama/") {
                self.diaporama.handle_osc(cmd, &m, &mut self.out);
            } else if let Some(cmd) = path.strip_prefix("presentation/") {
                self.presentation.handle_osc(cmd, &m, &mut self.out);
            }
        }
        // État pour OSCQuery et les abonnés (Companion…), environ 10 fois par seconde.
        if changed || self.osc_published.elapsed() >= std::time::Duration::from_millis(100) {
            self.osc_published = std::time::Instant::now();
            let st = &self.out.state;
            let media = st.current.as_deref().or(st.slide.as_ref().map(|s| s.2.as_str())).unwrap_or("");
            let snap = crate::osc::Snapshot {
                media: preview::file_name(media),
                paused: st.paused,
                time: st.time,
                duration: st.duration,
                lecteur: crate::osc::LecteurState { items: self.cuelist.osc_state().cues, playing: 0, shuffle: false, looping: self.cuelist.looping() },
                cuelist: self.cuelist.osc_state(),
                slide: st.slide.as_ref().map_or((0, 0), |s| (s.0 + 1, s.1)),
                owner: match st.owner {
                    Some(crate::link::Owner::Cuelist) => "cuelist",
                    Some(crate::link::Owner::Diaporama) => "diaporama",
                    Some(crate::link::Owner::Presentation) => "presentation",
                    Some(crate::link::Owner::Other) => "autre",
                    None => "",
                }
                .into(),
                presentation: self.presentation.osc_state(&self.out),
            };
            self.osc.publish(snap);
        }
    }

    /// Fenêtre flottante « Télécommandes » (OSC, MIDI, consoles…).
    fn osc_window(&mut self, ctx: &egui::Context) {
        if !self.osc_open {
            return;
        }
        let vp = egui::ViewportBuilder::default().with_title(tr("CueStar — Télécommandes", "CueStar — Remotes")).with_inner_size([680.0, 560.0]);
        let vp = star_ui::floating::placed(ctx, "telecommandes", vp);
        let mut close = false;
        let mut apply = false;
        ctx.show_viewport_immediate(osc_viewport(), vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "telecommandes");
            close = ui.ctx().input(|i| i.viewport().close_requested());
            egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(12)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tab in remote_view::Tab::ALL {
                        if ui.selectable_value(&mut self.remote_tab, tab, tab.label()).clicked() && tab == remote_view::Tab::Midi {
                            self.remotes.refresh_ports();
                        }
                    }
                });
                ui.separator();
                // « Apprendre » ne reste pas actif dans un onglet où on ne le voit pas.
                if self.remote_tab != remote_view::Tab::Mappings {
                    self.remotes.cancel_learn();
                }
                if self.remote_tab != remote_view::Tab::Osc {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.remote_tab {
                        remote_view::Tab::Midi => self.remotes.midi_section(ui),
                        remote_view::Tab::Yamaha => self.remotes.console_section(ui),
                        remote_view::Tab::M32 => self.remotes.m32_section(ui),
                        remote_view::Tab::Mappings => self.remotes.mappings(ui),
                        remote_view::Tab::Keyboard => remote_view::shortcuts(ui),
                        remote_view::Tab::Osc => {}
                    });
                    return;
                }
                ui.heading("OSC");
                let d = &mut self.osc_draft;
                egui::Grid::new("osc").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                    ui.label(tr("Commande OSC", "OSC control"));
                    ui.checkbox(&mut d.enabled, tr("Activer", "Enable"));
                    ui.end_row();
                    ui.label(tr("Accès", "Access"));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut d.network, false, tr("Local (ce PC)", "Local (this PC)"));
                        ui.radio_value(&mut d.network, true, tr("Réseau", "Network"));
                    });
                    ui.end_row();
                    ui.label(tr("Port (UDP)", "Port (UDP)"));
                    ui.add(egui::DragValue::new(&mut d.port).range(1024..=65535));
                    ui.end_row();
                    ui.label(tr("Préfixe", "Prefix"));
                    ui.add(egui::TextEdit::singleline(&mut d.prefix).desired_width(160.0));
                    ui.end_row();
                    ui.label("OSCQuery");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut d.oscquery, tr("Décrire les adresses et l'état (HTTP)", "Describe addresses and state (HTTP)"));
                        ui.add_enabled(d.oscquery, egui::DragValue::new(&mut d.oscquery_port).range(1024..=65535));
                    });
                    ui.end_row();
                    ui.label(tr("Découverte", "Discovery"));
                    ui.add_enabled(d.oscquery, egui::Checkbox::new(&mut d.zeroconf, tr("Annoncer sur le réseau (mDNS / Bonjour)", "Advertise on the network (mDNS / Bonjour)")));
                    ui.end_row();
                    ui.label(tr("Nom annoncé", "Advertised name"));
                    ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(160.0));
                    ui.end_row();
                });
                let changed = *d != self.osc.settings;
                ui.horizontal(|ui| {
                    let b = egui::Button::new(RichText::new(tr("Appliquer", "Apply")).color(if changed { PLAYING_INK } else { TEXT_DIM })).fill(if changed { ACCENT } else { PANEL_HI });
                    apply = ui.add_enabled(changed, b).clicked();
                    if self.osc.server.is_none() {
                        ui.label(RichText::new(tr("Désactivée", "Disabled")).color(TEXT_DIM));
                    }
                });
                if let Some(server) = &self.osc.server {
                    let ip = if self.osc.settings.network {
                        star_remote::osc::local_ip().map(|ip| ip.to_string()).unwrap_or_else(|| "127.0.0.1".into())
                    } else {
                        "127.0.0.1".into()
                    };
                    if let Some(port) = server.udp_port {
                        ui.label(RichText::new(format!("● {} {ip}:{port}  ·  {}/…", tr("À l'écoute sur", "Listening on"), server.prefix)).color(GO));
                    }
                    if let Some(port) = server.http_port {
                        ui.label(RichText::new(format!("OSCQuery : http://{ip}:{port}/")).small().color(GO));
                    }
                    for e in &server.startup_errors {
                        ui.label(RichText::new(e).color(STOP));
                    }
                }
                if let Some(l) = &self.osc_last {
                    ui.label(RichText::new(format!("{} : {l}", tr("Dernier message", "Last message"))).monospace().color(TEXT_DIM));
                }
            });
        });
        if apply {
            self.osc_draft.save();
            let ctx2 = ctx.clone();
            // L'ancien serveur s'arrête avant que le nouveau prenne le port (remplacé par un serveur
            // coupé : celui par défaut prendrait le port 9000 et le réseau entre-temps).
            let off = crate::osc::OscSettings { enabled: false, ..Default::default() };
            self.osc = crate::osc::OscServer::start(&off, std::sync::Arc::new(|| {}));
            std::thread::sleep(std::time::Duration::from_millis(300));
            self.osc = crate::osc::OscServer::start(&self.osc_draft, std::sync::Arc::new(move || ctx2.request_repaint()));
        }
        if close {
            self.osc_open = false;
        }
    }

    /// Bandeau d'alerte en haut : message important, médias introuvables.
    fn alerts(&mut self, ui: &mut egui::Ui) {
        let banner = |ui: &mut egui::Ui, fill: Color32, text: String, add: &mut dyn FnMut(&mut egui::Ui)| {
            egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(text).strong().color(Color32::WHITE));
                    add(ui);
                });
            });
        };
        if let Some(a) = self.alert.clone() {
            let (mut close, mut restart) = (false, false);
            let frozen = self.frozen_alert.as_ref() == Some(&a);
            banner(ui, EDIT.gamma_multiply(0.8), a, &mut |ui| {
                if frozen {
                    restart = ui.button(tr("Relancer la sortie", "Restart the output")).clicked();
                }
                close = ui.button("OK").clicked();
            });
            if close {
                self.alert = None;
            }
            if restart {
                self.alert = None;
                self.frozen_alert = None;
                self.restart_output();
            }
        }
        if self.missing > 0 {
            let mut relocate = false;
            let mut close = false;
            banner(ui, METER_MID.gamma_multiply(0.7), trf!("⚠ {} média(s) introuvable(s)", "⚠ {} media missing", self.missing), &mut |ui| {
                relocate = ui.button(tr("Relocaliser…", "Relocate…")).on_hover_text(tr("Choisir un dossier où chercher les médias par leur nom", "Choose a folder in which to look for the media by name")).clicked();
                close = ui.button(tr("Ignorer", "Ignore")).clicked();
            });
            if relocate {
                self.dialogs.show(ui.ctx(), Pick::Relocate, Kind::Folder);
            }
            if close {
                self.missing = 0;
            }
        }
    }

    /// Sortie plantée : relancée aussitôt (trois fois par période de deux minutes au plus, au-delà
    /// le bouton « Relancer la sortie » reste à cliquer). Sortie figée : alerte bien en vue.
    fn watch_output(&mut self) {
        if self.out.take_crash() {
            self.output_restarts.retain(|t| t.elapsed() < Duration::from_secs(120));
            let msg = if self.output_restarts.len() < 3 {
                self.output_restarts.push(Instant::now());
                self.restart_output();
                tr("La sortie s'est arrêtée brutalement : elle vient d'être relancée. Le cue en cours est perdu, relancez-le.", "The output stopped abruptly and has just been restarted. The current cue was lost: play it again.")
            } else {
                tr("La sortie s'arrête sans cesse : relance automatique suspendue. Voir le journal, puis « Relancer la sortie ».", "The output keeps stopping: automatic restart suspended. Check the log, then “Restart the output”.")
            };
            star_core::log::warn(msg);
            self.alert = Some(msg.into());
        }
        match self.out.unresponsive() {
            Some(quiet) if self.frozen_alert.is_none() => {
                let msg = trf!("La sortie ne répond plus depuis {} s (image figée ?). Si elle ne revient pas : « Relancer la sortie ».", "The output has not responded for {} s (frozen picture?). If it does not come back: “Restart the output”.", quiet.as_secs());
                star_core::log::warn(&msg);
                self.alert = Some(msg.clone());
                self.frozen_alert = Some(msg);
            }
            None if self.frozen_alert.is_some() => {
                if self.alert == self.frozen_alert {
                    self.alert = None;
                }
                self.frozen_alert = None;
                star_core::log::write("La sortie répond de nouveau");
            }
            _ => {}
        }
    }

    /// « Quitter CueStar ? » : la sortie s'arrête en quittant, on ne ferme pas par mégarde.
    fn confirm_quit_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_quit {
            return;
        }
        let st = &self.out.state;
        let on_air = st
            .current
            .as_deref()
            .or(st.slide.as_ref().map(|x| x.2.as_str()))
            .filter(|p| !p.starts_with("av://"))
            .map(preview::file_name);
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("cuestar-confirm-quit")).frame(egui::Frame::new().fill(PANEL).stroke(egui::Stroke::new(1.0, BORDER)).inner_margin(20).corner_radius(10)).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                // Pastille « marche / arrêt ».
                let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                let p = ui.painter();
                p.circle_filled(r.center(), 22.0, STOP.gamma_multiply(0.18));
                p.circle_stroke(r.center(), 22.0, egui::Stroke::new(1.5, STOP.gamma_multiply(0.6)));
                let c = r.center();
                let arc: Vec<egui::Pos2> = (0..=40)
                    .map(|k| {
                        let a = (-60.0f32 + 300.0 * k as f32 / 40.0).to_radians() - std::f32::consts::FRAC_PI_2;
                        egui::pos2(c.x + 10.0 * a.cos(), c.y + 1.5 + 10.0 * a.sin())
                    })
                    .collect();
                p.add(egui::Shape::line(arc, egui::Stroke::new(2.5, STOP)));
                p.line_segment([egui::pos2(c.x, c.y - 11.0), egui::pos2(c.x, c.y - 1.0)], egui::Stroke::new(2.5, STOP));
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.label(RichText::new(tr("Quitter CueStar ?", "Quit CueStar?")).size(18.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new(tr("La fenêtre de sortie se ferme.", "The output window closes.")).color(TEXT_DIM));
                });
            });
            if let Some(name) = &on_air {
                ui.add_space(12.0);
                egui::Frame::new().fill(METER_MID.gamma_multiply(0.12)).stroke(egui::Stroke::new(1.0, METER_MID.gamma_multiply(0.5))).corner_radius(6).inner_margin(10).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                        star_ui::icons::paint(ui.painter(), r, Icon::Warning, METER_MID);
                        ui.add(egui::Label::new(RichText::new(format!("{} « {name} »", tr("À l'écran :", "On screen:"))).color(METER_MID)).truncate());
                    });
                    ui.label(RichText::new(tr("L'image s'arrêtera en quittant.", "The picture will stop when quitting.")).color(TEXT_DIM));
                });
            }
            ui.add_space(18.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let quit = ui.add(egui::Button::new(RichText::new(tr("Quitter", "Quit")).strong().color(Color32::WHITE)).fill(STOP).corner_radius(6).min_size(egui::vec2(120.0, 32.0)));
                if quit.clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    answer = Some(true);
                }
                ui.add_space(4.0);
                if ui.add(egui::Button::new(tr("Annuler", "Cancel")).corner_radius(6).min_size(egui::vec2(100.0, 32.0))).clicked() {
                    answer = Some(false);
                }
            });
        });
        // Échap ou clic à côté : on reste (Échap ne met pas la sortie au noir au passage).
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        }
        match answer {
            Some(true) => {
                self.confirm_quit = false;
                self.quit_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(false) => self.confirm_quit = false,
            None => {}
        }
    }

    /// Sortie relancée et prête : le module qui la tenait remet son média.
    fn resume_output(&mut self) {
        let Some(r) = &self.resume else { return };
        if r.since.elapsed() > Duration::from_secs(30) {
            self.resume = None;
            return;
        }
        if !self.out.state.ready {
            return;
        }
        let r = self.resume.take().unwrap();
        match r.owner {
            Some(Owner::Diaporama) => self.diaporama.resume_after_restart(&mut self.out, r.slide.unwrap_or(0), r.paused),
            Some(Owner::Cuelist) => self.cuelist.resume_after_restart(&mut self.out, r.time, r.paused),
            Some(Owner::Presentation) => self.presentation.resume_after_restart(&mut self.out),
            _ => {}
        }
        if r.blackout {
            self.out.set_blackout(true);
        }
        star_core::log::write("Sortie relancée : le média en cours est remis à l'écran");
    }

    /// Ouvre la sortie si elle ne l'est pas encore (projet ouvert depuis l'accueil).
    fn ensure_output(&mut self) {
        if !self.output_started {
            self.restart_output();
        }
    }

    fn restart_output(&mut self) {
        // Relance (bouton, réglages du moteur, sortie plantée) : on note ce qui passait, pour
        // le remettre à l'écran au lieu de laisser le noir.
        let s = &self.out.state;
        if self.output_started && self.resume.is_none() && (s.current.is_some() || s.slide.is_some()) {
            self.resume = Some(Resume { owner: s.owner, time: s.time, paused: s.paused, slide: s.slide.as_ref().map(|x| x.0), blackout: s.blackout, since: Instant::now() });
        }
        self.output_started = true;
        let ctx = self.ctx.clone();
        self.pattern = None;
        self.out.start(&self.prefs, std::sync::Arc::new(move || ctx.request_repaint()));
        self.cuelist.output_restarted(&self.out);
        self.monitor.sync(&mut self.out);
    }

    /// Colonne d'aperçu, tout à droite : CURRENT (cadre rouge), et NEXT (cadre vert) dans la
    /// Cuelist, le Diaporama et la Présentation.
    fn side_column(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        {
            self.monitor.inline_frame = true;
            let ratio = monitor_view::MonitorView::screen_ratio(&self.out);
            let cuelist = self.tab == Tab::Cuelist;
            // Vignettes sur toute la largeur de la colonne, comme dans le Diaporama ; si la
            // hauteur manque, la colonne défile.
            let img = egui::vec2(w, w * ratio);

            // CURRENT : ce qui part à l'écran.
            let mut hide = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("CURRENT").strong().color(STOP));
                let s = &self.out.state;
                let name = s
                    .current
                    .as_ref()
                    .filter(|p| !p.starts_with("av://"))
                    .map(preview::file_name)
                    .unwrap_or_default();
                let left = (s.duration > 0.0).then(|| timefmt::fmt((s.duration - s.time).max(0.0), s.video_fps));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    hide = ui.small_button("✕").on_hover_text(tr("Masquer l'aperçu (languette « APERÇU » à droite pour le réafficher)", "Hide the preview (“PREVIEW” tab on the right to show it again)")).clicked();
                    if let Some(t) = left {
                        ui.label(RichText::new(t).monospace().small().color(TEXT_DIM)).on_hover_text(tr("Temps restant", "Time left"));
                    }
                    ui.add(egui::Label::new(RichText::new(name).small().color(TEXT_DIM)).truncate());
                });
            });
            let cur = preview::slot(ui, img);
            self.monitor.paint(ui, cur, &self.out);
            preview::outline(ui, cur, STOP);
            if cuelist {
                ui.add_space(8.0);
                self.cuelist.next_preview(ui, img);
            } else if self.tab == Tab::Presentation {
                ui.add_space(8.0);
                self.presentation.next_preview(ui, img, &self.out);
            } else if self.tab == Tab::Diaporama {
                // Entre CURRENT et NEXT : le temps avant le média suivant.
                ui.add_space(6.0);
                self.diaporama.time_bar(ui, &self.out);
                ui.add_space(6.0);
                self.diaporama.next_preview(ui, img, &self.out);
            }
            if hide {
                self.cuelist.hide_preview = true;
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        // Barre en trois zones : le projet à gauche, les onglets au centre, la sortie et les
        // réglages à droite. Tout fait 40 px de haut, avec un cadre visible, pour se lire de loin.
        // Fenêtre étroite : onglets plus courts, puis Préférences, Monitoring, Télécommandes et
        // Aide regroupés dans un menu. Le bouton NOIR reste toujours visible à droite.
        let w = ui.available_width();
        // Trois largeurs : tout en clair ; puis Enregistrer en icône, la pastille sans le nom de
        // l'écran et des onglets plus courts ; enfin les quatre fenêtres regroupées dans un menu.
        let compact = w < 1500.0;
        let grouped = w < 1300.0;
        let tab_w = if compact { app_bar::TAB_WIDTH_COMPACT } else { app_bar::TAB_WIDTH };
        let center_x = ui.max_rect().center().x;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Calque noir au-dessus des médias : un clic le met, un autre fait revenir l'image
                // (la lecture continue dessous). Allumé, le bouton clignote.
                let black = self.out.state.blackout;
                let (text, fill) = if black {
                    let t = ui.input(|i| i.time);
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    (tr("■  NOIR ACTIF", "■  BLACK ON"), if (t * 2.0).fract() < 0.5 { Color32::from_rgb(230, 30, 30) } else { STOP })
                } else {
                    (tr("■  NOIR", "■  BLACK"), STOP)
                };
                let mut stop = egui::Button::new(RichText::new(text).strong().size(15.0).color(Color32::WHITE))
                    .fill(fill)
                    .corner_radius(8.0)
                    .min_size(egui::vec2(120.0, app_bar::BAR_H));
                if black {
                    stop = stop.stroke(egui::Stroke::new(2.0, Color32::WHITE));
                }
                let tip = if black {
                    tr("Noir en place : cliquer fait revenir l'image (la lecture a continué dessous)", "Black is on: click to bring the picture back (playback went on underneath)")
                } else {
                    tr("Noir par-dessus l'image : la lecture continue dessous, recliquer fait revenir l'image. (Échap, lui, arrête la lecture.)", "Black over the picture: playback goes on underneath, click again to bring the picture back. (Esc stops playback.)")
                };
                if ui.add(stop).on_hover_text(tip).clicked() {
                    self.out.set_blackout(!black);
                }
                ui.add_space(4.0);
                if grouped {
                    let menu = app_bar::text_button("Menu ▾", false);
                    egui::containers::menu::MenuButton::from_button(menu)
                        .ui(ui, |ui| {
                            // Fenêtres flottantes : un clic les ouvre, un second clic les referme.
                            if ui.selectable_label(self.output_view.open, tr("Préférences", "Preferences")).clicked() {
                                self.output_view.toggle();
                                ui.close();
                            }
                            if ui.selectable_label(self.monitor.open, "Monitoring").clicked() {
                                self.monitor.toggle(&mut self.out);
                                ui.close();
                            }
                            if ui.selectable_label(self.osc_open, tr("Télécommandes", "Remotes")).clicked() {
                                self.osc_open = !self.osc_open;
                                ui.close();
                            }
                            if ui.selectable_label(self.help.open, tr("Aide (F1)", "Help (F1)")).clicked() {
                                self.help.toggle();
                                ui.close();
                            }
                        })
                        .0
                        .on_hover_text(tr("Préférences, Monitoring, Télécommandes, Aide", "Preferences, Monitoring, Remotes, Help"));
                } else {
                    // Fenêtres flottantes : un clic les ouvre, un second clic les referme.
                    // Icônes cadrées : le nom est dans l'infobulle.
                    if app_bar::icon_button(ui, Icon::Book, self.help.open, tr("Aide (F1)", "Help (F1)")).clicked() {
                        self.help.toggle();
                    }
                    if app_bar::icon_button(ui, Icon::Gear, self.output_view.open, tr("Préférences : écran et moteur de sortie, audio, mires de test, mapping 4 coins, système", "Preferences: output screen and engine, audio, test patterns, 4-corner mapping, system")).clicked() {
                        self.output_view.toggle();
                    }
                    if app_bar::icon_button(ui, Icon::Remote, self.osc_open, tr("Télécommandes : OSC, MIDI, consoles Yamaha et Midas, correspondances, raccourcis", "Remotes: OSC, MIDI, Yamaha and Midas consoles, mappings, shortcuts")).clicked() {
                        self.osc_open = !self.osc_open;
                    }
                    if ui
                        .add(app_bar::text_button("Monitoring", self.monitor.open))
                        .on_hover_text(tr("Fenêtre flottante : retour de l'image envoyée sur la sortie", "Floating window: return of the picture sent to the output"))
                        .clicked()
                    {
                        self.monitor.toggle(&mut self.out);
                    }
                }
                self.output_pill(ui, compact);
                ui.add_space(8.0);
                // Partie gauche et onglets dans la place restante, coupés plutôt que de passer sous la droite.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                    // Barre commune : logo, nom et version (le logo seul en fenêtre étroite), puis le projet.
                    app_bar::identity(ui, app_bar::Logo::Cue, "CueStar", grouped);
                    ui.add_space(4.0);
                    ui.scope(|ui| {
                        ui.set_max_width(if grouped { 150.0 } else { 220.0 });
                        self.project_title(ui);
                    });
                    let file = self.project_path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned());
                    let tip = match &file {
                        Some(n) if self.modified => trf!("Enregistrer le projet « {n} » (Ctrl+S) : modifications non enregistrées", "Save the project “{n}” (Ctrl+S): unsaved changes"),
                        Some(n) => trf!("Enregistrer le projet « {n} » (Ctrl+S)", "Save the project “{n}” (Ctrl+S)"),
                        None => tr("Enregistrer : aucun projet ouvert, choisir où l'enregistrer (Ctrl+S)", "Save: no project open, choose where to save it (Ctrl+S)").to_string(),
                    };
                    // Icône et nom, en couleur quand il y a des modifications.
                    if app_bar::save_button(ui, tr("Enregistrer", "Save"), self.modified, compact, &tip).clicked() {
                        self.save(ui.ctx());
                    }
                    if self.confirm_new {
                        if ui.add(egui::Button::new(RichText::new(tr("Remplacer le projet ?", "Replace the project?")).color(Color32::WHITE)).fill(STOP)).clicked() {
                            self.confirm_new = false;
                            self.new_project();
                        }
                        if ui.button(tr("Annuler", "Cancel")).clicked() {
                            self.confirm_new = false;
                        }
                    }
                    // Onglets centrés dans la barre quand la place le permet, sinon juste après le projet.
                    app_bar::space_to_center(ui, center_x, app_bar::tabs_width(3, tab_w), 0.0);
                    app_bar::tabs(ui, &mut self.tab, &[(Tab::Cuelist, "Cuelist"), (Tab::Diaporama, tr("Diaporama", "Slideshow")), (Tab::Presentation, tr("Présentation", "Presentation"))], tab_w);
                });
            });
        });
    }

    /// Pastille « Sortie » : verte quand la sortie tourne (avec le nom de son écran), rouge sinon,
    /// et l'interrupteur Plein écran dedans.
    fn output_pill(&mut self, ui: &mut egui::Ui, compact: bool) {
        let s = &self.out.state;
        let (bg, line, dot, ink) = if s.ready {
            (Color32::from_rgb(0x16, 0x26, 0x1a), Color32::from_rgb(0x2f, 0x6b, 0x3c), Color32::from_rgb(0x46, 0xd4, 0x65), Color32::from_rgb(0xcf, 0xee, 0xd6))
        } else {
            (Color32::from_rgb(0x2a, 0x16, 0x16), Color32::from_rgb(0x6b, 0x2f, 0x2f), STOP, Color32::from_rgb(0xf0, 0xcf, 0xcf))
        };
        let label = match (&s.monitor, s.ready) {
            (_, false) if !self.output_started => tr("Sortie fermée", "Output closed").to_string(),
            (_, false) => tr("Sortie arrêtée", "Output stopped").to_string(),
            (_, true) if compact => tr("Sortie", "Output").to_string(),
            (Some(m), true) => trf!("Sortie : {}", "Output: {}", m.name),
            (None, true) => tr("Sortie", "Output").to_string(),
        };
        let tip = match &s.monitor {
            Some(m) if s.ready => trf!("Sortie ouverte sur {} ({} × {}, {:.0} Hz)", "Output open on {} ({} × {}, {:.0} Hz)", m.name, m.width, m.height, m.refresh_hz),
            _ if s.ready => tr("Sortie ouverte", "Output open").to_string(),
            _ => tr("Sortie pas encore ouverte, ou arrêtée", "Output not open yet, or stopped").to_string(),
        };
        egui::Frame::new()
            .fill(bg)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                // Mise en page de droite à gauche (celle de la barre) : le bouton d'abord.
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.set_height(app_bar::BAR_H - 10.0);
                self.fullscreen_button(ui, line);
                ui.add(egui::Label::new(RichText::new(label).size(13.0).color(ink)).truncate()).on_hover_text(tip);
                let (r, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.5, dot);
            });
    }

    /// Interrupteur « Plein écran » de la sortie, dans la pastille Sortie. L'activer est immédiat ;
    /// le désactiver demande une confirmation (pas de clic malheureux en plein spectacle).
    fn fullscreen_button(&mut self, ui: &mut egui::Ui, line: Color32) {
        let s = &self.out.state;
        let on = s.ready && s.fullscreen;
        let waiting = !self.output_started;
        let tip = if waiting {
            tr("Sortie pas encore ouverte. Clic : l'ouvrir en plein écran sur son écran", "Output not open yet. Click: open it full screen on its screen")
        } else if !s.ready {
            tr("Sortie pas encore ouverte", "Output not open yet")
        } else if on {
            tr("Sortie en plein écran sur son écran. Clic : la passer dans une fenêtre (confirmation demandée)", "Output full screen on its screen. Click: switch it to a window (asks for confirmation)")
        } else {
            tr("Sortie dans une fenêtre. Clic : la passer en plein écran sur son écran", "Output in a window. Click: switch it to full screen on its screen")
        };
        // Plein quand la sortie est en plein écran, seulement cadré quand elle est dans une fenêtre.
        let button = egui::Button::new(RichText::new(tr("Plein écran", "Full screen")).size(12.0).color(Color32::from_rgb(0xea, 0xfb, 0xee)))
            .fill(if on { line } else { Color32::TRANSPARENT })
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(6.0)
            .min_size(egui::vec2(0.0, 28.0));
        let resp = ui.add_enabled(s.ready || waiting, button).on_hover_text(tip).on_disabled_hover_text(tip);
        if resp.clicked() {
            if waiting {
                // Première ouverture (nouveau projet) : directement en plein écran.
                if self.prefs.windowed_if_single {
                    self.prefs.windowed_if_single = false;
                    self.prefs.save();
                }
                self.restart_output();
            } else if on {
                self.confirm_windowed = true;
            } else {
                self.set_output_fullscreen(true);
            }
        }
    }

    /// Plein écran de la sortie, retenu pour les prochains lancements (sur un seul écran, la
    /// sortie s'ouvre alors dans une fenêtre ou en plein écran comme on l'a laissée).
    fn set_output_fullscreen(&mut self, on: bool) {
        self.out.send(Command::Fullscreen { on: Some(on) });
        if self.prefs.windowed_if_single == on {
            self.prefs.windowed_if_single = !on;
            self.prefs.save();
        }
    }

    /// Boîte de confirmation avant de sortir la sortie du plein écran.
    fn confirm_windowed_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_windowed {
            return;
        }
        // Sortie déjà dans une fenêtre (touche F, Échap sur la sortie) : plus rien à confirmer.
        if !self.out.state.fullscreen {
            self.confirm_windowed = false;
            return;
        }
        // Échap ou clic à côté : on reste en plein écran.
        let body = tr("La sortie passe dans une fenêtre : le public verra le bureau autour de l'image. La lecture continue.", "The output switches to a window: the audience will see the desktop around the picture. Playback goes on.");
        if let Some(yes) = preview::confirm(ctx, "confirm_windowed", 360.0, tr("Quitter le plein écran ?", "Leave full screen?"), body, tr("Passer dans une fenêtre", "Switch to a window"), tr("Rester en plein écran", "Stay full screen")) {
            self.confirm_windowed = false;
            if yes {
                self.set_output_fullscreen(false);
            }
        }
    }

    fn output_badge(&mut self, ui: &mut egui::Ui) {
        let s = &self.out.state;
        if !self.output_started {
            widgets::status_dot(ui, TEXT_DIM, tr("Sortie pas encore ouverte (Plein écran pour l'ouvrir)", "Output not open yet (Full screen to open it)"));
        } else if !s.running {
            if ui.button(tr("Relancer la sortie", "Restart the output")).clicked() {
                self.restart_output();
            }
            widgets::status_dot(ui, STOP, tr("Sortie arrêtée", "Output stopped"));
        } else if !s.ready {
            widgets::status_dot(ui, METER_MID, tr("Ouverture de la sortie…", "Opening the output…"));
        } else {
            let m = s.monitor.clone().unwrap_or_default();
            let mode = if s.fullscreen { tr("plein écran", "full screen") } else { tr("fenêtre", "window") };
            let txt = trf!("Sortie : {}×{} @ {:.2} Hz, {mode}", "Output: {}×{} @ {:.2} Hz, {mode}", m.width, m.height, m.refresh_hz);
            let color = if s.mpv.is_some() { GO } else { METER_MID };
            widgets::status_dot(ui, color, txt).on_hover_text(m.name);
        }
    }

    /// Inscrit au journal chaque nouveau message de la barre d'état : coupée faute de place,
    /// elle ne montre pas tout, et le message suivant l'efface.
    fn log_messages(&mut self) {
        if self.status.is_some() && self.status != self.logged.0 {
            self.logged.0 = self.status.clone();
            let msg = self.status.as_deref().unwrap_or_default();
            // Les messages d'échec de la barre d'état passent en alerte.
            let low = msg.to_lowercase();
            if ["impossible", "introuvable", "indisponible", "erreur", "échec", "cannot", "not found", "unavailable", "error", "failed"].iter().any(|w| low.contains(w)) {
                star_core::log::warn(msg);
            } else {
                star_core::log::write(msg);
            }
        }
        let err = &self.out.state.last_error;
        if err.is_some() && *err != self.logged.1 {
            self.logged.1 = err.clone();
            star_core::log::warn(&format!("Sortie : {}", err.as_deref().unwrap_or_default()));
        }
    }

    /// Barre d'état, du plus utile au moins utile : quand la fenêtre est étroite, la fin est
    /// coupée (texte complet au survol, messages repris dans l'onglet Log) au lieu de se chevaucher.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let s = &self.out.state;
        let mut reset = false;
        // Détails techniques selon les niveaux cochés dans l'onglet Log : Info ajoute images
        // perdues, cadences et charge ; Debug ajoute décodage, mpv et délai du GO. Les alertes
        // (erreurs, images perdues, libmpv absent) restent toujours visibles.
        let [debug, info, ..] = self.prefs.log_levels;
        let info = info || debug;
        let mut sep = false;
        if info || s.dropped > 0 || s.delayed > 0 {
            sep = true;
            let col = if s.dropped > 0 { METER_HIGH } else { TEXT_DIM };
            let (media_dropped, media_delayed) = (s.media_dropped, s.media_delayed);
            let resp = ui
                .add(egui::Label::new(RichText::new(format!("{} {}  {} {}", tr("Images perdues :", "Dropped frames:"), s.dropped, tr("retardées :", "delayed:"), s.delayed)).color(col)).sense(egui::Sense::click()))
                .on_hover_text(format!(
                    "{}\n{} {media_dropped}, {} {media_delayed}\n{}",
                    tr("Depuis la dernière remise à zéro, tous médias confondus.", "Since the last reset, all media."),
                    tr("Média en cours : perdues", "Current media: dropped"),
                    tr("retardées", "delayed"),
                    tr("Clic droit : remettre à zéro.", "Right-click: reset.")
                ));
            resp.context_menu(|ui| {
                if ui.button(tr("Remettre à zéro", "Reset")).clicked() {
                    reset = true;
                    ui.close();
                }
            });
            if (s.dropped > 0 || s.delayed > 0) && ui.small_button("↺").on_hover_text(tr("Remettre le compteur à zéro", "Reset the counter")).clicked() {
                reset = true;
            }
        }
        if info {
            if sep {
                ui.separator();
            }
            sep = true;
            // Deux chiffres distincts : la cadence du média (fixée par le fichier) et la fréquence de
            // la sortie (réglée par « FPS de sortie »). Seule la seconde suit le réglage.
            let fps = if s.current.is_some() && s.video_fps > 0.0 { trf!("Média {:.2} i/s", "Media {:.2} fps", s.video_fps) } else { tr("Média —", "Media —").into() };
            ui.label(RichText::new(fps).color(TEXT_DIM)).on_hover_text(tr("Images par seconde du média affiché : celles du fichier, le réglage « FPS de sortie » ne les change pas", "Frames per second of the media shown: those of the file, the “Output FPS” setting does not change them"));
            let out_hz = s.monitor.as_ref().map(|m| m.refresh_hz).filter(|hz| *hz > 0.0).or((s.display_fps > 0.0).then_some(s.display_fps));
            if let Some(hz) = out_hz {
                let asked = self.prefs.fps.filter(|f| s.ready && (f - hz).abs() >= 0.5);
                let (txt, col, tip) = match asked {
                    // Multiple proposé par l'écran (25 i/s → 50 Hz) : normal, mais on le dit.
                    Some(f) if (hz / f - (hz / f).round()).abs() < 0.02 => (
                        trf!("Sortie {hz:.2} Hz (demandé {f:.0})", "Output {hz:.2} Hz (requested {f:.0})"),
                        TEXT_DIM,
                        trf!("L'écran ne propose pas {f:.0} Hz : il est passé sur {hz:.0} Hz, un multiple (chaque image est montrée {:.0} fois)", "The screen does not offer {f:.0} Hz: it switched to {hz:.0} Hz, a multiple (each frame is shown {:.0} times)", hz / f),
                    ),
                    Some(f) => (trf!("Sortie {hz:.2} Hz (demandé {f:.0})", "Output {hz:.2} Hz (requested {f:.0})"), METER_MID, trf!("Le passage à {f:.0} Hz n'a pas pu se faire (voir le journal). Sous Wayland, la fréquence se règle dans le système.", "Switching to {f:.0} Hz failed (see the log). Under Wayland, the refresh rate is set in the system.")),
                    None => (trf!("Sortie {hz:.2} Hz", "Output {hz:.2} Hz"), TEXT_DIM, tr("Fréquence de l'écran de sortie (Préférences > FPS de sortie, puis Appliquer)", "Output screen refresh rate (Preferences > Output FPS, then Apply)").to_string()),
                };
                ui.label(RichText::new(txt).color(col)).on_hover_text(tip);
            }
            let load = self.load.lock().map(|l| *l).unwrap_or_default();
            let pct = |v: Option<f32>| v.map(|v| format!("{v:.0} %")).unwrap_or_else(|| "—".into());
            let heat = |v: Option<f32>| match v {
                Some(v) if v >= 90.0 => METER_HIGH,
                Some(v) if v >= 70.0 => METER_MID,
                _ => TEXT_DIM,
            };
            ui.separator();
            ui.label(RichText::new(format!("CPU {}", pct(load.cpu))).color(heat(load.cpu))).on_hover_text(tr("Charge processeur de la machine", "Machine CPU load"));
            ui.separator();
            ui.label(RichText::new(format!("GPU {}", pct(load.gpu))).color(heat(load.gpu))).on_hover_text(tr("Charge 3D de la carte graphique la plus sollicitée", "3D load of the busiest graphics card"));
        }
        if let (true, Some(ms)) = (debug, s.go_latency_ms) {
            if sep {
                ui.separator();
            }
            sep = true;
            ui.label(RichText::new(format!("{} {ms:.0} ms", tr("GO → image :", "GO → picture:"))).color(TEXT_DIM))
                .on_hover_text(tr("Temps entre le dernier GO et sa première image sur l'écran de sortie.", "Time from the last GO to its first picture on the output screen."));
        }
        if let Some(e) = &s.last_error {
            if sep {
                ui.separator();
            }
            sep = true;
            ui.label(RichText::new(e).color(STOP)).on_hover_text(e);
        }
        if let Some(m) = &self.status {
            if sep {
                ui.separator();
            }
            sep = true;
            ui.label(RichText::new(m).color(TEXT_DIM)).on_hover_text(m);
        }
        if debug {
            if sep {
                ui.separator();
            }
            let dec = if s.hwdec.is_empty() || s.hwdec == "no" { "CPU".to_string() } else { format!("GPU ({})", s.hwdec) };
            ui.label(RichText::new(trf!("Décodage : {dec}", "Decoding: {dec}")).color(TEXT_DIM));
        }
        match (&s.mpv, &s.mpv_missing) {
            (Some(v), _) if debug => {
                ui.separator();
                ui.label(RichText::new(v).color(TEXT_DIM)).on_hover_text(v);
            }
            (None, Some(d)) => {
                if sep {
                    ui.separator();
                }
                ui.label(RichText::new(tr("libmpv absent : la sortie affiche la mire, la lecture est indisponible", "libmpv missing: the output shows the test pattern, playback is unavailable")).color(METER_MID)).on_hover_text(d);
            }
            _ => {}
        }
        if reset {
            self.out.reset_drops();
        }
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
                v.push(trf!("{thumbs} vignette(s) en fabrication", "{thumbs} thumbnail(s) being made"));
            }
            if self.presentation.rendering() {
                v.push(tr("rendu de pages du PDF", "rendering PDF pages").to_string());
            }
            if self.cuelist.previewing() {
                v.push(tr("aperçu NEXT en lecture", "NEXT preview playing").to_string());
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
        let every = if self.out.state.playing() { 16 } else if busy { 50 } else { 250 };
        ctx.request_repaint_after(Duration::from_millis(every));
        if self.start.is_some() {
            return;
        }
        // Présentation (rendus, télécommande) et Cuelist, quel que soit l'onglet affiché.
        self.resume_output();
        self.presentation.tick(ctx, &mut self.out);
        self.cuelist.tick(&mut self.out);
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
        self.presentation.keys(&ctx, &mut self.out, typing, self.tab == Tab::Presentation);
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help.toggle();
        }
        DOUBLE_GO_MS.store(self.prefs.double_go_ms, std::sync::atomic::Ordering::Relaxed);
        // Échap ferme la confirmation « Quitter le plein écran ? » sans mettre la sortie au noir.
        // Un menu ou une liste ouverts : Échap les ferme, sans couper la sortie.
        if !typing && !self.confirm_windowed && !egui::Popup::is_any_open(&ctx) && self.prefs.escape_black && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.out.send(Command::Stop);
        }
        // F : sortie en plein écran ou dans une fenêtre, sans toucher à la lecture (pas pendant une saisie).
        if !typing && ctx.input(|i| i.modifiers.is_none() && i.key_pressed(Key::F)) {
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
        if save_as {
            self.dialogs.show(&ctx, Pick::SaveProject, Kind::SaveProject);
        } else if save {
            self.save(&ctx);
        }
        if open {
            self.dialogs.show(&ctx, Pick::OpenProject, Kind::OpenProject);
        }
        if new {
            self.confirm_new = true;
        }

        app_bar::show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                // Une seule ligne, jamais repliée : un texte trop long est coupé (« … »).
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.horizontal_centered(|ui| {
                    // Version à droite d'abord : le reste de la barre s'arrête avant elle.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(format!("CueStar {}", env!("CARGO_PKG_VERSION"))).color(TEXT_DIM)).wrap_mode(egui::TextWrapMode::Extend));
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
            egui::Panel::top("alerts").frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| self.alerts(ui));
        }
        // Barre latérale à droite : Aperçu (CURRENT, NEXT) puis Texte tout à droite. Un panneau
        // fermé laisse une languette dans une bande au bord droit, qui le rouvre.
        if self.cuelist.hide_preview || !self.show_notes {
            egui::Panel::right("languettes").resizable(false).exact_size(30.0).frame(egui::Frame::new().fill(BG).inner_margin(2)).show(ui, |ui| {
                let tab = |ui: &mut egui::Ui, text: &str, tip: &str| -> bool {
                    let label: String = text.chars().filter(|c| *c != ' ').flat_map(|c| [c, '\n']).collect();
                    let b = egui::Button::new(RichText::new(label.trim_end()).small().color(TEXT_DIM)).fill(PANEL).corner_radius(6).min_size(egui::vec2(26.0, 100.0));
                    ui.add(b).on_hover_text(tip).clicked()
                };
                if self.cuelist.hide_preview && tab(ui, tr("◀ APERÇU", "◀ PREVIEW"), tr("Afficher l'aperçu (CURRENT, NEXT)", "Show the preview (CURRENT, NEXT)")) {
                    self.cuelist.hide_preview = false;
                }
                if !self.show_notes && tab(ui, tr("◀ TEXTE", "◀ TEXT"), tr("Afficher le Texte : la conduite écrite", "Show the Text: the written running order")) {
                    self.show_notes = true;
                }
            });
        }
        if self.show_notes {
            egui::Panel::right("texte")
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
                });
            if std::mem::take(&mut self.notes.import_requested) {
                self.dialogs.show(&ctx, Pick::NotesImport, Kind::Text);
            }
        }
        if !self.cuelist.hide_preview {
            egui::Panel::right("apercu")
                .resizable(true)
                .default_size(380.0)
                .min_size(160.0)
                .frame(egui::Frame::new().fill(PANEL).inner_margin(8))
                .show(ui, |ui| egui::ScrollArea::vertical().id_salt("apercu-defile").auto_shrink([false, false]).show(ui, |ui| self.side_column(ui)));
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(10)).show(ui, |ui| match self.tab {
            Tab::Diaporama => self.diaporama.ui(ui, &mut self.out, typing),
            Tab::Presentation => self.presentation.ui(ui, &mut self.out, typing),
            Tab::Cuelist => self.cuelist.ui(ui, &mut self.out, typing),
        });

        self.confirm_windowed_dialog(&ctx);
        self.monitor.end_frame(&mut self.out);
        let warp = self.prefs.warp.enabled.then(|| self.prefs.warp.geom());
        self.monitor.show(&ctx, &mut self.out, warp);
        self.help.show(&ctx);
        self.osc_window(&ctx);
        if let output_view::Action::Restart = self.output_view.show(&ctx, &mut self.prefs, &mut self.out, &mut self.pattern) {
            self.restart_output();
        }
        match self.tab {
            Tab::Cuelist => self.cuelist.handle_drops(&ctx),
            Tab::Diaporama | Tab::Presentation => {}
        }

        self.update_title(&ctx);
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
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.logic_inner(ctx))).is_err() {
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

