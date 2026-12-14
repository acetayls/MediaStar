//! Interface principale.

mod dialogs;
mod theme;

mod go_view;
mod hotkeys;
mod jingles;
mod modules;
mod notes;
mod playlist;
mod plugins;
mod remote_view;
mod settings;
mod sound_editor;
mod toolbar;
mod widgets;

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

/// Manuel de JingleStar, affiché par la fenêtre d'aide.
const AIDE_FR: &str = include_str!("../../docs/aide.md");
const HELP_EN: &str = include_str!("../../docs/help.md");

use egui::{vec2, Color32, CornerRadius, FontId, Key, Rect, RichText};

use crate::audio::engine::{host_names, list_devices, DeviceDesc};
use crate::audio::loudness::Loudness;
use crate::audio::mixer::{JINGLE_SLOTS, MAX_MODULES};
use crate::controller::{Controller, TrackGain};
use crate::project::{AudioSettings, ModuleMode};
use dialogs::{Dialogs, Kind, Pick};
use star_core::i18n::tr;
use star_ui::icons;
use star_ui::project_flow::{start_screen, CloseAction, CloseGuard, StartChoice, StartInfo};
use theme::*;
use widgets::*;

/// Largeur du bouton boucle à droite de chaque morceau de playlist.
const LOOP_W: f32 = 24.0;

/// Contrôleur partagé avec le thread de pilotage. L'interface le verrouille le temps de
/// dessiner une image ; entre deux images, le thread de pilotage traite les événements du
/// mixeur (fin de morceau, enchaînements) et les télécommandes (MIDI, OSC, consoles),
/// même si l'interface ne se dessine plus (fenêtre déplacée ou réduite).
struct SharedCtrl {
    mutex: &'static Mutex<Controller>,
    guard: Option<MutexGuard<'static, Controller>>,
}

impl SharedCtrl {
    fn new(ctrl: Controller) -> Self {
        // Un seul contrôleur pour toute la vie du programme.
        let mutex: &'static Mutex<Controller> = Box::leak(Box::new(Mutex::new(ctrl)));
        std::thread::Builder::new()
            .name("pilotage".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(5));
                // Verrou pris par l'interface : elle fait le travail elle-même à cette image.
                match mutex.try_lock() {
                    Ok(mut c) => c.poll(),
                    Err(TryLockError::Poisoned(p)) => p.into_inner().poll(),
                    Err(TryLockError::WouldBlock) => {}
                }
            })
            .expect("thread de pilotage");
        Self { mutex, guard: None }
    }

    fn lock(&mut self) {
        if self.guard.is_none() {
            self.guard = Some(self.mutex.lock().unwrap_or_else(|e| e.into_inner()));
        }
    }

    fn unlock(&mut self) {
        self.guard = None;
    }
}

impl Deref for SharedCtrl {
    type Target = Controller;
    fn deref(&self) -> &Controller {
        self.guard
            .as_deref()
            .expect("contrôleur verrouillé pendant l'image")
    }
}

impl DerefMut for SharedCtrl {
    fn deref_mut(&mut self) -> &mut Controller {
        self.guard
            .as_deref_mut()
            .expect("contrôleur verrouillé pendant l'image")
    }
}

/// Morceau de playlist en cours de glisser : vers un bouton de jingle, la conduite d'un module
/// GO, ou une autre place de sa playlist (module et index d'origine).
struct TrackPayload {
    path: PathBuf,
    module: usize,
    index: usize,
}

/// Ce qui est lâché sur `resp`, s'il est de type `P`. `Response::dnd_release_payload` retire
/// l'objet glissé avant de vérifier son type : demander un morceau perdait le jingle glissé.
fn dropped<P: std::any::Any + Send + Sync>(resp: &egui::Response) -> Option<std::sync::Arc<P>> {
    if egui::DragAndDrop::has_payload_of_type::<P>(&resp.ctx) {
        resp.dnd_release_payload::<P>()
    } else {
        None
    }
}

/// Jingle glissé vers un autre emplacement (mode édition) : module, emplacement et nom.
struct JinglePayload {
    module: usize,
    slot: usize,
    name: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum DropTarget {
    Jingle(usize, usize),
    Playlist(usize),
    Go(usize),
}

struct SettingsDraft {
    audio: AudioSettings,
    hosts: Vec<String>,
    devices: Vec<DeviceDesc>,
}

pub struct JingleStarApp {
    ctrl: SharedCtrl,
    /// Boîtes de dialogue de fichiers, dans leur propre thread.
    dialogs: Dialogs,
    edit_mode: [bool; MAX_MODULES],
    /// Jingle ouvert dans l'éditeur.
    selected: Option<(usize, usize)>,
    /// Module dont la suppression attend confirmation.
    confirm_delete: Option<usize>,
    /// Playlist dont le vidage attend confirmation.
    confirm_clear: Option<usize>,
    /// Module dont l'égaliseur est ouvert.
    module_eq: Option<usize>,
    /// Module dont la fenêtre des plugins est ouverte.
    module_plugins: Option<usize>,
    /// Choix d'un plugin pour un slot, en cours.
    plugin_pick: Option<plugins::PluginPick>,
    settings: Option<SettingsDraft>,
    help: star_ui::help::HelpWindow,
    remote: remote_view::RemoteWindow,
    /// Niveaux affichés (dB), avec retombée progressive.
    meters: [[f32; 2]; MAX_MODULES],
    last_frame: Instant,
    drop_targets: Vec<(Rect, DropTarget)>,
    /// Position du curseur pendant un glisser-déposer de fichiers.
    drag_pos: Option<egui::Pos2>,
    /// Un module Texte avait le focus à l'image précédente : Échap y arrête quand même les jingles.
    notes_focused: bool,
    /// Dernier titre envoyé à la fenêtre.
    window_title: String,
    /// Identifiant du fader de chaque module (image précédente), pour les touches + / −.
    fader_ids: [Option<egui::Id>; MAX_MODULES],
    /// Module renommé par double-clic sur son titre, avec le nom en cours de saisie.
    renaming: Option<(usize, String)>,
    /// Nom du projet en cours de saisie (double-clic sur le nom).
    project_renaming: Option<String>,
    /// Jingle dont on attend le raccourci clavier (touche suivante).
    hotkey_capture: Option<(usize, usize)>,
    /// Message de l'éditeur de jingle sur le raccourci (déjà utilisé…).
    hotkey_msg: Option<String>,
    /// Cue de la Cuelist ouvert dans l'éditeur (module, index).
    cue_editor: Option<(usize, usize)>,
    /// « Nouveau » attend sa confirmation.
    confirm_new: bool,
    /// Type de module choisi en mode édition, en attente de validation.
    mode_draft: Option<(usize, ModuleMode)>,
    /// Écran d'accueil (dernier projet / nouveau / ouvrir), tant qu'aucun choix n'est fait :
    /// nom du dernier projet et session non enregistrée à reprendre.
    start: Option<(Option<String>, bool)>,
    /// Question « Enregistrer les modifications ? » à la fermeture.
    close: CloseGuard,
    /// « Quitter JingleStar ? » quand il n'y a rien à enregistrer (la question « Enregistrer ? »
    /// ne s'affiche pas) : on demande quand même, un son peut être en cours.
    quit_ask: bool,
    /// Fermeture acceptée (ou enregistrement demandé à la fermeture) : ne plus demander.
    quit_ok: bool,
    /// « Quitter le mode Show ? » affiché.
    show_exit: bool,
    /// Mode Show et cues en attente, gardés pour une reprise après un arrêt inattendu.
    show_file: star_core::show::ShowFile,
}

impl JingleStarApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let mut ctrl = Controller::new(move || ctx.request_repaint());
        let (show_file, recovery) = star_core::show::ShowFile::open(crate::project::APP);
        // Arrêt inattendu en mode Show (option des Préférences) : pas d'accueil, la session
        // restaurée est celle du spectacle ; les cues en attente reviennent, rien ne joue.
        let start = if let Some(r) = recovery {
            for (m, &i) in r.standby.iter().enumerate().take(MAX_MODULES) {
                if ctrl.project.modules[m].mode == crate::project::ModuleMode::Go {
                    ctrl.set_standby(m, i);
                }
            }
            ctrl.alert = Some(star_ui::show_mode::recovered_message().into());
            None
        } else {
            Some(ctrl.startup_state())
        };
        Self {
            show_exit: false,
            show_file,
            start,
            close: CloseGuard::default(),
            quit_ask: false,
            quit_ok: false,
            ctrl: SharedCtrl::new(ctrl),
            dialogs: Dialogs::default(),
            edit_mode: [false; MAX_MODULES],
            selected: None,
            confirm_delete: None,
            confirm_clear: None,
            cue_editor: None,
            confirm_new: false,
            mode_draft: None,
            module_eq: None,
            module_plugins: None,
            plugin_pick: None,
            settings: None,
            help: star_ui::help::HelpWindow::new(AIDE_FR, HELP_EN)
                .app("JingleStar")
                .version(crate::VERSION),
            remote: remote_view::RemoteWindow::default(),
            meters: [[-120.0; 2]; MAX_MODULES],
            last_frame: Instant::now(),
            drop_targets: Vec::new(),
            drag_pos: None,
            notes_focused: false,
            window_title: String::new(),
            fader_ids: [None; MAX_MODULES],
            renaming: None,
            project_renaming: None,
            hotkey_capture: None,
            hotkey_msg: None,
        }
    }

    /// Ouvre les Préférences, ou les ramène au premier plan si elles sont déjà ouvertes
    /// (sans perdre les réglages en cours de saisie).
    fn open_settings(&mut self, ctx: &egui::Context) {
        if self.settings.is_some() {
            star_ui::floating::raise(ctx, settings_viewport());
            return;
        }
        self.new_settings_draft();
    }

    /// Bouton Préférences de la barre : ouvre la fenêtre, ou la referme si elle est ouverte
    /// (comme la croix : les changements non appliqués sont abandonnés).
    fn toggle_settings(&mut self) {
        if self.settings.take().is_none() {
            self.new_settings_draft();
        }
    }

    fn new_settings_draft(&mut self) {
        let audio = self.ctrl.project.audio.clone();
        let devices = list_devices(audio.host.as_deref());
        self.settings = Some(SettingsDraft {
            audio,
            hosts: host_names(),
            devices,
        });
    }

    fn update_meters(&mut self) {
        let dt = self.last_frame.elapsed().as_secs_f32();
        let fall = self.ctrl.project.preferences.meter_fall.db_per_sec();
        self.last_frame = Instant::now();
        for m in 0..MAX_MODULES {
            let peak = self.ctrl.engine.telemetry.take_peak(m);
            for c in 0..2 {
                let db = gain_to_db(peak[c]);
                self.meters[m][c] = meter_ballistics(self.meters[m][c], db, dt, fall);
            }
        }
        // Mêmes niveaux pour les vumètres à distance (OSC).
        self.ctrl.meters_db = self.meters;
    }

    /// Écran d'accueil : dernier projet, nouveau, ouvrir (ou reprendre la session non enregistrée).
    fn start_screen(&mut self, ui: &mut egui::Ui) {
        let Some((last_name, resume)) = self.start.clone() else {
            return;
        };
        let last = self.ctrl.recent_project.clone();
        let info = StartInfo {
            logo: star_ui::app_bar::Logo::Jingle,
            app: "JingleStar",
            version: crate::VERSION,
            last: last.as_deref(),
            last_name: last_name.as_deref(),
            resume,
            busy: self.dialogs.open.is_some(),
        };
        match start_screen(ui, &info) {
            Some(StartChoice::OpenLast) => {
                if let Some(p) = last {
                    self.ctrl.open_project(p);
                }
                self.start = None;
            }
            Some(StartChoice::New) => {
                self.ctrl.new_project();
                self.start = None;
            }
            Some(StartChoice::Open) => {
                self.dialogs
                    .show(ui.ctx(), Pick::OpenProject, Kind::OpenProject)
            }
            Some(StartChoice::Resume) => {
                self.ctrl.modified = true;
                self.start = None;
            }
            None => {}
        }
    }

    /// Enregistre dans le projet ouvert, sinon demande où.
    fn save(&mut self, ctx: &egui::Context) {
        if !self.ctrl.save_project() {
            self.dialogs.show(ctx, Pick::SaveProject, Kind::SaveProject);
        }
    }

    fn pick_jingle_file(&mut self, ctx: &egui::Context, m: usize, s: usize) {
        self.dialogs.show(ctx, Pick::JingleFile(m, s), Kind::Audio);
    }

    /// Réponse d'une boîte de dialogue de fichiers.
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
            Pick::SaveProject => {
                self.ctrl.save_project_as(first);
                if self.ctrl.modified {
                    self.close.abort();
                    self.quit_ok = false;
                }
            }
            Pick::OpenProject => {
                self.selected = None;
                self.cue_editor = None;
                self.ctrl.open_project(first);
                self.start = None;
            }
            Pick::JingleFile(m, s) => self.ctrl.assign_jingle(m, s, first),
            Pick::PlaylistFiles(m) | Pick::PlaylistAddFolder(m) => {
                self.ctrl.add_playlist_files(m, files)
            }
            Pick::PlaylistSetFolder(m) => self.ctrl.set_playlist_folder(m, first),
            Pick::CueFile(m, i) => self.ctrl.update_cue(m, i, |c| c.path = first),
            Pick::CueFiles(m) => self.ctrl.add_cues(m, files, None),
            Pick::Relocate => self.ctrl.relocate_files(&first),
            Pick::NotesImport(m) => self.import_notes(m, &first),
        }
    }

    /// Bandeaux d'alerte en haut de la fenêtre : sortie audio perdue (rouge), interface
    /// absente (orange), message important à lire (session réparée…).
    fn alerts(&mut self, ui: &mut egui::Ui) {
        let banner =
            |ui: &mut egui::Ui, fill: Color32, text: String, add: &mut dyn FnMut(&mut egui::Ui)| {
                egui::Frame::new()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            icons::text_with_icons(
                                ui,
                                &text,
                                |t| RichText::new(t).strong().color(Color32::WHITE),
                                Color32::WHITE,
                            );
                            add(ui);
                        });
                    });
            };
        let lost =
            self.ctrl.device_lost || (self.ctrl.device.is_none() && !self.ctrl.is_opening_device());
        if lost {
            let name = self
                .ctrl
                .project
                .audio
                .device
                .clone()
                .unwrap_or_else(|| tr("sortie par défaut", "default output").into());
            let text = if self.ctrl.device_lost {
                format!(
                    "⚠ {} ({name}) — {}",
                    tr("SORTIE AUDIO PERDUE", "AUDIO OUTPUT LOST"),
                    tr(
                        "reconnexion automatique en cours…",
                        "reconnecting automatically…"
                    )
                )
            } else {
                format!(
                    "⚠ {} ({name})",
                    tr("AUCUNE SORTIE AUDIO", "NO AUDIO OUTPUT")
                )
            };
            let mut reconnect = false;
            let mut prefs = false;
            banner(ui, STOP, text, &mut |ui| {
                reconnect |= ui.button(tr("Reconnecter", "Reconnect")).clicked();
                prefs |= !star_core::show::is_on()
                    && ui.button(tr("Préférences…", "Preferences…")).clicked();
            });
            if reconnect {
                if self.ctrl.device_lost {
                    self.ctrl.reconnect_now();
                } else {
                    self.ctrl.open_device();
                }
            }
            if prefs {
                self.open_settings(ui.ctx());
            }
        } else if let Some(missing) = self
            .ctrl
            .device
            .as_ref()
            .and_then(|d| d.wanted_missing.clone().map(|w| (w, d.name.clone())))
        {
            let text = format!(
                "⚠ {} « {} » {} « {} »",
                tr("Interface", "Interface"),
                missing.0,
                tr("absente : lecture sur", "missing: playing on"),
                missing.1
            );
            let mut prefs = false;
            banner(ui, Color32::from_rgb(0xb0, 0x62, 0x10), text, &mut |ui| {
                ui.label(
                    RichText::new(tr(
                        "(reprise automatique dès qu'elle revient)",
                        "(switches back as soon as it returns)",
                    ))
                    .color(Color32::WHITE),
                );
                prefs |= !star_core::show::is_on()
                    && ui.button(tr("Préférences…", "Preferences…")).clicked();
            });
            if prefs {
                self.open_settings(ui.ctx());
            }
        }
        if let Some(a) = self.ctrl.alert.clone() {
            let mut close = false;
            banner(ui, EDIT, format!("ⓘ {a}"), &mut |ui| {
                close |= ui.button("OK").clicked();
            });
            if close {
                self.ctrl.alert = None;
            }
        }
    }

    // ---------------------------------------------------------- glisser-déposer

    fn handle_drops(&mut self, ctx: &egui::Context) {
        // Mode Show : les fichiers lâchés sur la fenêtre sont ignorés.
        if star_core::show::is_on() {
            return;
        }
        let files: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        let pos = self.drag_pos;
        if files.is_empty() {
            return;
        }
        // Seuls les sons lisibles sont gardés : fichiers cachés de macOS (`._son.wav`,
        // `.DS_Store`), autres types ou fichiers abîmés sont écartés. Les dossiers sont triés plus loin.
        let (files, refused): (Vec<PathBuf>, Vec<PathBuf>) = files
            .into_iter()
            .partition(|p| p.is_dir() || crate::audio::decode::is_playable_audio(p));
        let refused = refused
            .iter()
            .filter(|p| !crate::audio::decode::is_hidden(p))
            .count();
        if refused > 0 {
            self.ctrl.status = Some(if refused == 1 {
                tr(
                    "1 fichier ignoré : ce n'est pas un son lisible",
                    "1 file ignored: not a playable sound",
                )
                .to_string()
            } else {
                format!(
                    "{refused} {}",
                    tr(
                        "fichiers ignorés : ce ne sont pas des sons lisibles",
                        "files ignored: not playable sounds"
                    )
                )
            });
        }
        if files.is_empty() {
            return;
        }
        let target = pos
            .and_then(|p| {
                self.drop_targets
                    .iter()
                    .find(|(r, _)| r.contains(p))
                    .map(|(_, t)| *t)
            })
            .or_else(|| self.selected.map(|(m, s)| DropTarget::Jingle(m, s)));
        match target {
            Some(DropTarget::Jingle(m, s)) => {
                // Plusieurs fichiers : on remplit les emplacements suivants.
                let audio: Vec<_> = files.into_iter().filter(|p| !p.is_dir()).collect();
                for (k, p) in audio.into_iter().enumerate() {
                    if s + k < JINGLE_SLOTS {
                        self.ctrl.assign_jingle(m, s + k, p);
                    }
                }
            }
            Some(DropTarget::Go(m)) => self.ctrl.add_cues(m, files, None),
            Some(DropTarget::Playlist(m)) => {
                // Fichiers de plusieurs dossiers ou dossiers entiers : ajoutés à la suite de la liste.
                self.ctrl.add_playlist_files(m, files);
            }
            None => {}
        }
    }
}

/// Texte, couleur et infobulle du gain d'équilibrage d'un morceau.
/// Gain d'un morceau pour l'affichage : texte, couleur, bulle d'aide, et valeur de départ d'une saisie.
fn gain_label(g: &TrackGain) -> (String, Color32, String, f32) {
    let details = |l: &Loudness| {
        let lufs = l
            .integrated
            .map(|v| format!("{v:.1} LUFS"))
            .unwrap_or_else(|| "—".into());
        format!(
            "{} : {lufs}\n{} : {:.1} dBFS\n{} : {:.1} dBTP\nRMS : {:.1} dBFS",
            tr("Sonie intégrée", "Integrated loudness"),
            tr("Crête", "Peak"),
            l.peak,
            tr("Crête vraie", "True peak"),
            l.true_peak,
            l.rms,
        )
    };
    match g {
        TrackGain::Off => (
            fmt_db(0.0, -60.0),
            TEXT_DIM.gamma_multiply(0.6),
            tr("Aucun gain appliqué", "No gain applied").into(),
            0.0,
        ),
        TrackGain::Manual(db) => (
            fmt_db(*db, -60.0),
            EDIT,
            tr(
                "Gain réglé à la main (clic droit : revenir au gain automatique)",
                "Manual gain (right-click: back to automatic gain)",
            )
            .into(),
            *db,
        ),
        TrackGain::Pending => (
            "…".into(),
            TEXT_DIM,
            tr("Mesure en cours", "Measuring").into(),
            0.0,
        ),
        TrackGain::Failed(e) => (
            "⚠".into(),
            STOP,
            format!("{} : {e}", tr("Mesure impossible", "Cannot measure")),
            0.0,
        ),
        TrackGain::Unmeasurable(l) => (
            "—".into(),
            TEXT_DIM,
            format!(
                "{}\n{}",
                tr(
                    "Son muet ou trop court : gain inchangé",
                    "Silent or too short: gain unchanged"
                ),
                details(l)
            ),
            0.0,
        ),
        TrackGain::Ready {
            db,
            limited,
            loudness,
        } => {
            let mut tip = format!(
                "{} : {}\n{}",
                tr("Gain appliqué", "Applied gain"),
                fmt_db(*db, -60.0),
                details(loudness)
            );
            if *limited {
                tip += &format!(
                    "\n{}",
                    tr(
                        "Gain réduit pour ne pas dépasser le plafond de crête vraie",
                        "Gain reduced to stay under the true peak ceiling"
                    )
                );
            }
            (
                fmt_db(*db, -60.0),
                if *limited { ACCENT } else { TEXT_DIM },
                tip,
                *db,
            )
        }
    }
}

/// Position du curseur quand des fichiers sont survolés ou déposés.
/// Sous Windows et macOS, winit ne transmet pas le mouvement de la souris pendant un
/// glisser-déposer : on lit directement la position du curseur système.
fn file_drag_pos(ctx: &egui::Context, frame: &eframe::Frame) -> Option<egui::Pos2> {
    let dragging =
        ctx.input(|i| !i.raw.hovered_files.is_empty() || !i.raw.dropped_files.is_empty());
    if !dragging {
        return None;
    }
    os_cursor_pos(ctx, frame).or_else(|| ctx.input(|i| i.pointer.latest_pos()))
}

#[cfg(windows)]
fn os_cursor_pos(ctx: &egui::Context, frame: &eframe::Frame) -> Option<egui::Pos2> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let RawWindowHandle::Win32(h) = frame.window_handle().ok()?.as_raw() else {
        return None;
    };
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY : appels Win32 simples sur la fenêtre de l'application et une structure locale.
    unsafe {
        if GetCursorPos(&mut pt) == 0 || ScreenToClient(h.hwnd.get() as _, &mut pt) == 0 {
            return None;
        }
    }
    let ppp = ctx.pixels_per_point();
    Some(egui::pos2(pt.x as f32 / ppp, pt.y as f32 / ppp))
}

/// macOS : même manque que sous Windows (pas de mouvement de souris pendant un glisser depuis le
/// Finder, la position connue est celle d'avant le glisser). Position du curseur lue par
/// CoreGraphics (points, origine en haut à gauche de l'écran principal, comme egui).
#[cfg(target_os = "macos")]
fn os_cursor_pos(ctx: &egui::Context, _frame: &eframe::Frame) -> Option<egui::Pos2> {
    use std::ffi::c_void;
    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreate(source: *const c_void) -> *mut c_void;
        fn CGEventGetLocation(event: *mut c_void) -> CGPoint;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }
    let inner = ctx.input(|i| i.viewport().inner_rect)?;
    // SAFETY : événement vide créé puis libéré ici, sans autre usage.
    let p = unsafe {
        let e = CGEventCreate(std::ptr::null());
        if e.is_null() {
            return None;
        }
        let p = CGEventGetLocation(e);
        CFRelease(e);
        p
    };
    Some(egui::pos2(
        p.x as f32 - inner.min.x,
        p.y as f32 - inner.min.y,
    ))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_cursor_pos(_ctx: &egui::Context, _frame: &eframe::Frame) -> Option<egui::Pos2> {
    None
}

/// Message à la place de la forme d'onde d'un son pas encore chargé (ou illisible).
/// « 1,2 Go », « 350 Mo ».
fn fmt_bytes(b: usize) -> String {
    let mb = b as f64 / 1_000_000.0;
    let s = if mb >= 1000.0 {
        format!("{:.1} {}", mb / 1000.0, tr("Go", "GB"))
    } else {
        format!("{mb:.0} {}", tr("Mo", "MB"))
    };
    if star_core::i18n::is_en() {
        s
    } else {
        s.replace('.', ",")
    }
}

pub(super) fn load_status(ctrl: &Controller, path: &std::path::Path) -> Option<RichText> {
    if ctrl.is_loading(path) {
        Some(RichText::new(tr(
            "Chargement de la forme d'onde…",
            "Loading waveform…",
        )))
    } else {
        ctrl.load_errors
            .get(path)
            .map(|e| RichText::new(format!("⚠ {e}")).color(STOP))
    }
}

/// « JingleStar 0.1.0 · a1b2c3d · 2026-10-24 » : version du Cargo.toml, commit et date de compilation.
pub fn build_version() -> String {
    star_core::build_version!("JingleStar")
}

impl eframe::App for JingleStarApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.ctrl.lock();
        // Une panique dans l'affichage ne coupe pas le son (le mixeur vit dans son propre fil) :
        // l'image en cours est perdue, l'appli continue avec un bandeau. Le journal a les détails.
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.frame(ui, frame))).is_err()
            && self.ctrl.alert.is_none()
        {
            self.ctrl.alert = Some(tr("Erreur interne de l'affichage (détails dans le journal). Le son et la lecture continuent ; enregistrez et relancez après le spectacle.", "Internal display error (details in the log). Sound and playback continue; save and restart after the show.").into());
        }
        self.ctrl.unlock();
    }

    fn on_exit(&mut self) {
        // Le verrou reste pris : le thread de pilotage ne touche plus à rien.
        self.ctrl.lock();
        self.ctrl.stop_all();
        self.ctrl.stop_plugins();
        self.ctrl.flush();
        self.show_file.close();
    }
}

impl JingleStarApp {
    /// Fermeture de la fenêtre sans modifications à enregistrer : « Quitter JingleStar ? ».
    /// Avec des modifications, c'est la question « Enregistrer ? » qui s'en charge.
    /// Renvoie vrai tant que la question est affichée.
    fn quit_guard(&mut self, ctx: &egui::Context) -> bool {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quit_ok
            && !self.ctrl.modified
            && !self.close.asking()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quit_ask = true;
        }
        if !self.quit_ask {
            return false;
        }
        let playing = self.ctrl.anything_playing();
        let warning = if playing {
            Some((
                tr("Un son est en cours de lecture.", "A sound is playing."),
                tr(
                    "Il sera coupé en quittant.",
                    "It will be cut off when quitting.",
                ),
            ))
        } else if star_core::show::is_on() {
            Some((
                tr("Mode Show actif.", "Show mode is on."),
                tr(
                    "Cliquez sur Quitter pour fermer JingleStar.",
                    "Click Quit to close JingleStar.",
                ),
            ))
        } else {
            None
        };
        match star_ui::project_flow::quit_dialog(
            ctx,
            "jinglestar-quit",
            tr("Quitter JingleStar ?", "Quit JingleStar?"),
            tr("Rien à enregistrer.", "Nothing to save."),
            warning,
        ) {
            Some(true) => {
                self.quit_ask = false;
                self.quit_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(false) => {
                // Annuler, Échap ou clic à côté : on reste, et Échap n'arrête pas les jingles au passage.
                self.quit_ask = false;
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
            }
            None => {}
        }
        true
    }

    fn frame(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drag_pos = file_drag_pos(&ctx, frame);
        self.ctrl.poll();
        if let Some((pick, files)) = self.dialogs.take() {
            self.on_picked(pick, files);
        }
        self.update_meters();
        self.drop_targets.clear();
        self.update_title(&ctx);
        if self.start.is_some() {
            self.start_screen(ui);
            return;
        }
        self.show_lock(&ctx);
        let name = self.project_name().unwrap_or_default();
        if let Some(CloseAction::Save) = self.close.update(&ctx, self.ctrl.modified, &name) {
            // La fenêtre se fermera seule une fois enregistré : pas de seconde question.
            self.quit_ok = true;
            self.save(&ctx);
            // Enregistrement impossible : la fenêtre reste ouverte.
            if self.ctrl.project_path.is_some() && self.ctrl.modified {
                self.close.abort();
                self.quit_ok = false;
            }
        }

        // Un champ de saisie a le clavier : espace, P et flèches vont au texte, pas au GO.
        // Dans un module Texte, Échap sort du champ et arrête quand même les jingles.
        // Choix du raccourci d'un jingle : la touche suivante lui revient, rien d'autre ne réagit.
        // Question à la fermeture affichée : aucun raccourci (espace, Échap…) ne part.
        let quitting = self.quit_guard(&ctx) || self.close.asking();
        let capturing = self.capture_hotkey(&ctx);
        let typing = ctx.egui_wants_keyboard_input() || capturing || quitting;
        let in_notes = std::mem::take(&mut self.notes_focused) && !capturing && !quitting;
        if (!typing || in_notes) && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.ctrl.escape();
        }
        // Barre d'espace : GO du premier module GO. La touche est retirée de la file
        // pour qu'un bouton qui a le focus ne la reçoive pas en plus.
        if !typing {
            if let Some(m) = self.ctrl.first_go_module() {
                if ctx.input_mut(|i| star_ui::widgets::consume_press(i, Key::Space)) {
                    self.ctrl.cue_go(m);
                }
            }
            self.go_shortcuts(&ctx);
            self.fader_keys(&ctx);
            self.jingle_hotkeys(&ctx);
        }
        // Raccourcis de fichier habituels. Ctrl+Maj+S d'abord : Ctrl+S l'attraperait aussi.
        let cmd = egui::Modifiers::COMMAND;
        let (save_as, save, open, new) = ctx.input_mut(|i| {
            let save_as = i.consume_key(cmd | egui::Modifiers::SHIFT, Key::S);
            let save = i.consume_key(cmd, Key::S);
            let open = i.consume_key(cmd, Key::O);
            let new = i.consume_key(cmd, Key::N) | i.consume_key(cmd, Key::W);
            (save_as, save, open, new)
        });
        if save_as && !star_core::show::is_on() {
            self.dialogs
                .show(&ctx, Pick::SaveProject, Kind::SaveProject);
        } else if save {
            self.save(&ctx);
        }
        // Mode Show : ni Ouvrir, ni Nouveau, ni Enregistrer sous.
        let locked = star_core::show::is_on();
        if open && !locked {
            self.dialogs
                .show(&ctx, Pick::OpenProject, Kind::OpenProject);
        }
        // Fermer / Nouveau : la confirmation « Remplacer le projet ? » s'affiche en haut.
        if new && !locked {
            self.confirm_new = true;
        }
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help.toggle();
        }

        star_ui::app_bar::show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status")
            .exact_size(26.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::top("alerts")
            .frame(egui::Frame::new())
            .show_separator_line(false)
            .show(ui, |ui| self.alerts(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(10))
            .show(ui, |ui| self.modules_grid(ui));

        // Étiquette qui suit le pointeur pendant le glisser d'un morceau.
        let dragged = egui::DragAndDrop::payload::<TrackPayload>(&ctx)
            .map(|t| {
                format!(
                    "♪ {}",
                    t.path
                        .file_stem()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                )
            })
            .or_else(|| {
                egui::DragAndDrop::payload::<go_view::CuePayload>(&ctx)
                    .map(|c| format!("{}  {}", c.index + 1, c.name))
            })
            .or_else(|| {
                egui::DragAndDrop::payload::<JinglePayload>(&ctx)
                    .map(|j| format!("{}.{}  {}", j.module + 1, j.slot + 1, j.name))
            });
        if let (Some(name), Some(p)) = (dragged, ctx.pointer_interact_pos()) {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("track-drag"),
            ));
            let galley = painter.layout_no_wrap(name, FontId::proportional(13.0), Color32::WHITE);
            let r = Rect::from_min_size(p + vec2(12.0, 8.0), galley.size() + vec2(12.0, 6.0));
            painter.rect_filled(r, CornerRadius::same(4), EDIT.gamma_multiply(0.9));
            painter.galley(r.min + vec2(6.0, 3.0), galley, Color32::WHITE);
        }
        self.jingle_editor(&ctx);
        self.cue_editor_window(&ctx);
        self.module_eq_window(&ctx);
        self.module_plugins_window(&ctx);
        self.settings_window(&ctx);
        self.help.show(&ctx);
        self.remote.show(&ctx, &mut self.ctrl);
        self.handle_drops(&ctx);
        if self.show_exit && star_ui::show_mode::exit_dialog(&ctx, "jinglestar-show-exit").is_some()
        {
            self.show_exit = false;
        }
        star_ui::show_mode::paint_frame(&ctx);

        let busy =
            self.ctrl.anything_playing() || self.meters.iter().flatten().any(|d| *d > -100.0);
        ctx.request_repaint_after(Duration::from_millis(if busy { 16 } else { 250 }));
    }
}

impl JingleStarApp {
    /// Mode Show : referme tout ce qui modifie le projet (mode édition, éditeurs, Préférences,
    /// Télécommandes, renommages, confirmations), et note l'état pour une reprise éventuelle.
    fn show_lock(&mut self, ctx: &egui::Context) {
        if star_core::show::is_on() {
            self.edit_mode = [false; MAX_MODULES];
            self.selected = None;
            self.cue_editor = None;
            self.module_eq = None;
            // Fenêtre des plugins : contournement et réglages restent possibles, pas le choix.
            self.plugin_pick = None;
            self.renaming = None;
            self.project_renaming = None;
            self.confirm_new = false;
            self.confirm_delete = None;
            self.confirm_clear = None;
            self.mode_draft = None;
            self.hotkey_capture = None;
            if self.settings.take().is_some() || self.remote.open {
                self.remote.open = false;
                ctx.request_repaint();
            }
        } else {
            self.show_exit = false;
        }
        let standby = (0..MAX_MODULES).map(|m| self.ctrl.gos[m].standby).collect();
        self.show_file.update(standby);
    }
}

/// Fenêtre du système des Préférences.
fn settings_viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("jinglestar-preferences")
}

/// Onglet « Raccourcis » des Télécommandes : la liste de toutes les touches.
fn shortcuts_page(ui: &mut egui::Ui) {
    let rows: [(&str, &str, &str, &str); 15] = [
        (
            "Espace",
            "Space",
            "GO de la première Cuelist",
            "GO of the first Cuelist",
        ),
        (
            "Retour arrière",
            "Backspace",
            "GO BACK de la première Cuelist : annule le dernier GO",
            "GO BACK of the first Cuelist: undoes the last GO",
        ),
        (
            "P",
            "P",
            "Pause / reprise de la première Cuelist",
            "Pause / resume the first Cuelist",
        ),
        (
            "↑ / ↓",
            "↑ / ↓",
            "Cue précédent / suivant en attente, sans le lancer",
            "Previous / next standby cue, without playing it",
        ),
        (
            "Échap",
            "Esc",
            "Tout arrêter (jingles, et playlists selon le réglage)",
            "Stop all (jingles, and playlists if set)",
        ),
        (
            "+ / −",
            "+ / −",
            "Volume du fader sélectionné (clic dessus), par pas de 1 dB",
            "Volume of the selected fader (click it), 1 dB steps",
        ),
        (
            "Double-clic",
            "Double-click",
            "Fader à 0 dB",
            "Fader to 0 dB",
        ),
        (
            "Ctrl+S",
            "Ctrl+S",
            "Enregistrer le projet",
            "Save the project",
        ),
        (
            "Ctrl+Maj+S",
            "Ctrl+Shift+S",
            "Enregistrer sous…",
            "Save as…",
        ),
        ("Ctrl+O", "Ctrl+O", "Ouvrir un projet", "Open a project"),
        (
            "Ctrl+W / Ctrl+N",
            "Ctrl+W / Ctrl+N",
            "Fermer le projet : projet vierge, après confirmation",
            "Close the project: blank project, after confirmation",
        ),
        ("F1", "F1", "Ouvrir ou fermer l'aide", "Open or close help"),
        ("Ctrl+B", "Ctrl+B", "Texte : gras", "Text: bold"),
        ("Ctrl+I", "Ctrl+I", "Texte : italique", "Text: italic"),
        ("Ctrl+U", "Ctrl+U", "Texte : souligné", "Text: underline"),
    ];
    egui::Grid::new("shortcuts")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for (kf, ke, af, ae) in rows {
                ui.label(RichText::new(tr(kf, ke)).monospace().strong().color(ACCENT));
                ui.label(tr(af, ae));
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    ui.label(RichText::new(tr(
        "Espace, P, les flèches et + / − ne font rien pendant la saisie d'un texte : ils vont au texte.          Échap arrête quand même tout depuis le module Texte.",
        "Space, P, the arrows and + / − do nothing while typing text: they go to the text.          Esc still stops everything from the Text module.",
    )).small().color(TEXT_DIM));
}

fn mode_label(mode: ModuleMode) -> &'static str {
    match mode {
        ModuleMode::Jingle => "Jingles",
        ModuleMode::Playlist => "Playlist",
        ModuleMode::Go => "Cuelist",
        ModuleMode::Text => tr("Texte", "Text"),
    }
}

/// Niveau affiché par un vumètre après `dt` secondes, `db` étant la crête mesurée depuis l'image
/// précédente. Montée rapide mais adoucie (constante de 10 ms, partie du bas de l'échelle pour ne
/// pas traîner depuis le silence) ; retombée de `fall` dB/s, réglée dans les Préférences.
fn meter_ballistics(shown: f32, db: f32, dt: f32, fall: f32) -> f32 {
    if db > shown {
        let from = shown.max(-70.0);
        from + (db - from) * (1.0 - (-dt / 0.010).exp())
    } else {
        (shown - fall * dt).max(db).max(-120.0)
    }
}

#[cfg(test)]
mod meter_tests {
    use super::meter_ballistics;

    #[test]
    fn rises_fast_and_falls_at_the_set_speed() {
        // Une image à 60 Hz : plus des trois quarts de la montée, depuis le silence compris.
        let up = meter_ballistics(-120.0, -10.0, 1.0 / 60.0, 12.0);
        assert!(up > -24.0 && up < -10.0, "{up}");
        // Une seconde de silence : 12 dB plus bas, pas davantage.
        let mut d = -10.0;
        for _ in 0..60 {
            d = meter_ballistics(d, -120.0, 1.0 / 60.0, 12.0);
        }
        assert!((d + 22.0).abs() < 0.1, "{d}");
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
