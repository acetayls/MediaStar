//! Fenêtre Préférences, en onglets : écran et moteur de la sortie, audio, mires de test, mapping 4 coins, journal.

use crate::link::OutputLink;
use crate::output::warp;
use crate::prefs::{
    fps_label, Cadence, Decode, DelayUnit, MachinePrefs, RenderApi, Warp, FPS_CHOICES,
};
use crate::protocol::{Command, PatternKind, WarpGuides};
use egui::{pos2, vec2, Color32, Key, Pos2, Rect, RichText, Sense, Stroke};
use star_core::i18n::tr;
use star_ui::theme::*;
use std::time::{Duration, Instant};

fn corner_names() -> [&'static str; 4] {
    [
        tr("Haut gauche", "Top left"),
        tr("Haut droit", "Top right"),
        tr("Bas droit", "Bottom right"),
        tr("Bas gauche", "Bottom left"),
    ]
}
fn mid_names() -> [&'static str; 5] {
    [
        tr("Milieu haut", "Top middle"),
        tr("Milieu droit", "Right middle"),
        tr("Milieu bas", "Bottom middle"),
        tr("Milieu gauche", "Left middle"),
        tr("Centre", "Centre"),
    ]
}

/// Onglets de la fenêtre Préférences.
#[derive(Default, Clone, Copy, PartialEq)]
enum Tab {
    #[default]
    Engine,
    Audio,
    Patterns,
    Mapping,
    Ndi,
    System,
    Log,
}

fn tabs() -> [(Tab, &'static str); 7] {
    [
        (Tab::Engine, tr("Vidéo", "Video")),
        (Tab::Audio, "Audio"),
        (Tab::Patterns, tr("Mires de test", "Test patterns")),
        (Tab::Mapping, tr("Mapping 4 coins", "4-corner mapping")),
        (Tab::Ndi, "NDI"),
        (Tab::System, tr("Système", "System")),
        (Tab::Log, tr("Journal", "Log")),
    ]
}

pub struct OutputView {
    /// Fenêtre flottante ouverte.
    pub open: bool,
    /// Réglages moteur en cours d'édition (appliqués en relançant la sortie).
    draft: Option<MachinePrefs>,
    tab: Tab,
    selected: usize,
    last_warp_send: Instant,
    warp_dirty: bool,
    /// Grille 8 × 8 avec les repères de la sortie.
    guide_grid: bool,
    /// Repères envoyés à la sortie en dernier.
    guides_sent: Option<WarpGuides>,
    /// Dernière modification refusée (image retournée), pour le message.
    refused: Option<Instant>,
    /// « Réinitialiser » cliqué : la remise à plat attend la confirmation.
    confirm_reset: bool,
    /// Positions des poignées saisies en pixels, pas encore appliquées (bouton « Appliquer »).
    px_draft: Option<Vec<[f32; 2]>>,
    log: super::log_view::LogView,
    six25: super::six25::Six25,
}

impl Default for OutputView {
    fn default() -> Self {
        Self {
            open: false,
            draft: None,
            tab: Tab::Engine,
            selected: 0,
            last_warp_send: Instant::now(),
            warp_dirty: false,
            guide_grid: false,
            guides_sent: None,
            refused: None,
            confirm_reset: false,
            px_draft: None,
            log: Default::default(),
            six25: Default::default(),
        }
    }
}

fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(4)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(16.0).strong());
            ui.add_space(6.0);
            add(ui);
        });
    ui.add_space(10.0);
}

/// Ouvre le panneau « Écrans » du système d'exploitation.
fn open_display_settings() -> Result<(), String> {
    use std::process::Command;
    #[cfg(windows)]
    let tries: &[(&str, &[&str])] = &[("explorer.exe", &["ms-settings:display"])];
    #[cfg(target_os = "macos")]
    let tries: &[(&str, &[&str])] = &[
        (
            "open",
            &["x-apple.systempreferences:com.apple.Displays-Settings.extension"],
        ),
        (
            "open",
            &["/System/Library/PreferencePanes/Displays.prefPane"],
        ),
    ];
    #[cfg(all(unix, not(target_os = "macos")))]
    let tries: &[(&str, &[&str])] = &[
        ("gnome-control-center", &["display"]),
        ("systemsettings", &["kcm_kscreen"]),
        ("kcmshell6", &["kcm_kscreen"]),
        ("xfce4-display-settings", &[]),
        ("arandr", &[]),
    ];
    for (prog, args) in tries {
        if Command::new(prog).args(*args).spawn().is_ok() {
            return Ok(());
        }
    }
    Err(tr(
        "réglages d'affichage introuvables",
        "display settings not found",
    )
    .into())
}

/// Onglet Système, comme celui de JingleStar : appliqué tout de suite, sans relancer la sortie.
fn system(ui: &mut egui::Ui, prefs: &mut MachinePrefs, show_file: &mut star_core::show::ShowFile) {
    use star_core::i18n::{tr, Lang};
    section(ui, tr("Système", "System"), |ui| {
        let before = prefs.clone();
        egui::Grid::new("system").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
            ui.label(tr("Langue", "Language"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut prefs.language, Lang::Fr, "Français");
                ui.selectable_value(&mut prefs.language, Lang::En, "English");
            });
            ui.end_row();

            ui.label(tr("Affichage des temps", "Time display"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut prefs.timecode, false, tr("min:s", "min:s")).on_hover_text(tr("Minutes et secondes : 1:23", "Minutes and seconds: 1:23"));
                ui.selectable_value(&mut prefs.timecode, true, "HH:MM:SS:FF")
                    .on_hover_text(tr("Timecode : heures, minutes, secondes et image, à la cadence du média", "Timecode: hours, minutes, seconds and frame, at the media frame rate"));
            });
            ui.end_row();

            ui.label(tr("Touche Échap", "Esc key"));
            ui.checkbox(&mut prefs.escape_black, tr("Échap met la sortie au noir", "Esc sends the output to black"))
                .on_hover_text(tr("Sinon, seul le bouton NOIR coupe l'image", "Otherwise only the BLACK button cuts the picture"));
            ui.end_row();

            ui.label(tr("Anti double-GO", "Double-GO protection"));
            ui.add(egui::DragValue::new(&mut prefs.double_go_ms).range(0..=2000).speed(10).suffix(" ms")).on_hover_text(tr(
                "Un second GO dans ce délai est ignoré (0 = désactivé)",
                "A second GO within this delay is ignored (0 = off)",
            ));
            ui.end_row();

            ui.label(tr("Veille", "Sleep"));
            ui.checkbox(&mut prefs.prevent_sleep, tr("Empêcher la mise en veille", "Prevent sleep"))
                .on_hover_text(tr("Ni l'écran ni l'ordinateur ne se mettent en veille tant que CueStar est ouvert", "Neither the screen nor the computer sleeps while CueStar is open"));
            ui.end_row();

            ui.label(tr("Mode Show", "Show mode"));
            star_ui::show_mode::resume_checkbox(ui, show_file);
            ui.end_row();
        });
        if *prefs != before {
            if prefs.language != before.language {
                star_core::i18n::set_lang(prefs.language);
            }
            super::timefmt::set_timecode(prefs.timecode);
            prefs.save();
        }
        ui.add_space(6.0);
        // Version de build, pour savoir quelle mise à jour est installée.
        let v = super::build_version();
        if ui
            .add(
                egui::Label::new(RichText::new(&v).monospace().size(10.0).color(TEXT_DIM))
                    .sense(Sense::click()),
            )
            .on_hover_text(tr(
                "Version de build (clic pour copier)",
                "Build version (click to copy)",
            ))
            .clicked()
        {
            ui.ctx().copy_text(v);
        }
    });
}

pub enum Action {
    None,
    /// Les réglages moteur ont changé : relancer la sortie.
    Restart,
}

/// Fenêtre du système des Préférences.
pub fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("cuestar-preferences")
}

impl OutputView {
    /// Bouton « Préférences » : ouvre la fenêtre, ou la referme si elle est déjà ouverte (comme
    /// sa croix : réglages moteur pas appliqués abandonnés).
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.draft = None;
        }
    }

    /// Fenêtre flottante du système (peut sortir de la régie).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        prefs: &mut MachinePrefs,
        show_file: &mut star_core::show::ShowFile,
        out: &mut OutputLink,
        pattern: &mut Option<PatternKind>,
    ) -> Action {
        if !self.open {
            self.sync_guides(prefs, out, false);
            return Action::None;
        }
        let vp = egui::ViewportBuilder::default()
            .with_title(tr("CueStar — Préférences", "CueStar — Preferences"))
            .with_inner_size([1040.0, 660.0])
            .with_min_inner_size([600.0, 400.0]);
        let vp = star_ui::floating::placed(ctx, "preferences", vp);
        let mut close = false;
        let action = ctx.show_viewport_immediate(viewport_id(), vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "preferences");
            close = ui.ctx().input(|i| i.viewport().close_requested());
            let typing = ui.ctx().egui_wants_keyboard_input();
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG).inner_margin(10))
                .show(ui, |ui| self.ui(ui, prefs, show_file, out, pattern, typing))
                .inner
        });
        if close {
            self.open = false;
            self.draft = None;
        }
        let editing = self.open && self.tab == Tab::Mapping;
        self.sync_guides(prefs, out, editing);
        action
    }

    fn ui(
        &mut self,
        ui: &mut egui::Ui,
        prefs: &mut MachinePrefs,
        show_file: &mut star_core::show::ShowFile,
        out: &mut OutputLink,
        pattern: &mut Option<PatternKind>,
        typing: bool,
    ) -> Action {
        let mut action = Action::None;
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in tabs() {
                ui.selectable_value(&mut self.tab, tab, RichText::new(label).size(15.0));
            }
        });
        ui.separator();
        if self.tab == Tab::Log {
            // Défilement propre au journal (collé en bas), pas celui des autres onglets.
            if self.log.ui(ui, &mut prefs.log_levels) {
                prefs.save();
            }
        } else {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| match self.tab {
                    Tab::Engine => {
                        if self.engine(ui, prefs, out) {
                            action = Action::Restart;
                        }
                    }
                    Tab::Audio => self.audio(ui, prefs, out),
                    Tab::Patterns => self.patterns(ui, out, pattern),
                    Tab::Mapping => self.mapping(ui, prefs, out, pattern, typing),
                    Tab::Ndi => ndi(ui, prefs, out),
                    Tab::System => system(ui, prefs, show_file),
                    Tab::Log => {}
                });
        }
        action
    }

    /// Écran et moteur. Vrai quand il faut relancer la sortie.
    fn engine(&mut self, ui: &mut egui::Ui, prefs: &mut MachinePrefs, out: &OutputLink) -> bool {
        let mut restart = false;
        let d = self.draft.get_or_insert_with(|| prefs.clone());
        section(ui, tr("Vidéo", "Video"), |ui| {
            let s = &out.state;
            if let Some(m) = &s.monitor {
                let mode = if s.fullscreen {
                    tr("plein écran", "full screen")
                } else {
                    tr("dans une fenêtre", "in a window")
                };
                ui.label(
                    RichText::new(trf!(
                        "Actuellement : {} — {}×{} @ {:.2} Hz, {mode}",
                        "Currently: {} — {}×{} @ {:.2} Hz, {mode}",
                        crate::display_names::label(&m.name),
                        m.width,
                        m.height,
                        m.refresh_hz
                    ))
                    .color(TEXT_DIM),
                );
            }
            egui::Grid::new("engine").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Écran de sortie", "Output screen"));
                let auto = tr("Auto (premier écran secondaire)", "Auto (first secondary screen)");
                let current = d.screen.as_deref().map(crate::display_names::label).unwrap_or_else(|| auto.into());
                egui::ComboBox::from_id_salt("screen").selected_text(current).width(320.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.screen, None, auto);
                    for m in &s.monitors {
                        let txt = format!("{}  {}×{} @ {:.2} Hz{}", crate::display_names::label(&m.name), m.width, m.height, m.refresh_hz, if m.primary { tr(" (principal)", " (primary)") } else { "" });
                        ui.selectable_value(&mut d.screen, Some(m.name.clone()), txt).on_hover_text(&m.name);
                    }
                });
                ui.end_row();

                ui.label(tr("2ème sortie (écran)", "2nd output (screen)"));
                {
                    let id = ui.make_persistent_id("ext-prefs");
                    let mut p: crate::ext::prefs::Prefs = ui.data_mut(|d| d.get_temp(id)).unwrap_or_else(crate::ext::prefs::load);
                    let before = p.clone();
                    let none = tr("Fenêtre libre", "Free window");
                    let cur = p.second_screen.as_deref().map(crate::display_names::label).unwrap_or_else(|| none.into());
                    egui::ComboBox::from_id_salt("second-screen").selected_text(cur).width(320.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut p.second_screen, None, none);
                        for m in &s.monitors {
                            let txt = format!("{}  {}×{}", crate::display_names::label(&m.name), m.width, m.height);
                            ui.selectable_value(&mut p.second_screen, Some(m.name.clone()), txt).on_hover_text(&m.name);
                        }
                    });
                    if p != before {
                        crate::ext::prefs::save(&p);
                    }
                    ui.data_mut(|d| d.insert_temp(id, p));
                }
                ui.end_row();

                ui.label(tr("FPS de sortie", "Output FPS"));
                if wayland_session() {
                    // Wayland ne laisse pas une application changer la fréquence de l'écran : le
                    // choix est retiré, et on dit où la régler.
                    d.fps = None;
                    ui.vertical(|ui| {
                        let hz = s.monitor.as_ref().map(|m| m.refresh_hz).filter(|hz| *hz > 0.0);
                        ui.label(RichText::new(match hz {
                            Some(hz) => trf!("Celle de l'écran ({hz:.2} Hz)", "The screen's ({hz:.2} Hz)"),
                            None => tr("Celle de l'écran", "The screen's").to_string(),
                        }));
                        ui.label(
                            RichText::new(
                                tr(
                                    "Sous Wayland, le système ne laisse pas CueStar changer la fréquence de l'écran. Réglez-la dans les paramètres d'affichage \
                                     (KDE : Configuration du système > Affichage et écran ; GNOME : Paramètres > Écrans), avec le bouton ci-dessous, \
                                     ou ouvrez une session X11 pour que CueStar la change lui-même.",
                                    "Under Wayland, the system does not let CueStar change the screen refresh rate. Set it in the display settings \
                                     (KDE: System Settings > Display and Monitor; GNOME: Settings > Displays), with the button below, \
                                     or open an X11 session so that CueStar can change it itself.",
                                ),
                            )
                            .small()
                            .color(METER_MID),
                        );
                    });
                } else {
                    // Sans choix enregistré, l'écran garde sa fréquence : c'est elle qui est affichée.
                    let shown = d.fps.or_else(|| s.monitor.as_ref().map(|m| m.refresh_hz.round()).filter(|hz| *hz > 0.0));
                    let text = shown.map(fps_label).unwrap_or_else(|| "—".into());
ui.horizontal(|ui| {
                        // Seulement les fréquences que l'écran choisi propose (liste fixe si on ne
                        // les connaît pas).
                        let screen = d.screen.as_ref().and_then(|n| s.monitors.iter().find(|m| &m.name == n)).or(s.monitor.as_ref());
                        let mut choices: Vec<f64> = screen.map(|m| m.modes.iter().map(|h| h.round()).filter(|h| *h >= 20.0).collect()).unwrap_or_default();
                        let known = !choices.is_empty();
                        if !known {
                            choices = FPS_CHOICES.to_vec();
                        }
                        choices.sort_by(f64::total_cmp);
                        choices.dedup();
                        egui::ComboBox::from_id_salt("fps").selected_text(text).width(80.0).show_ui(ui, |ui| {
                            for f in &choices {
                                ui.selectable_value(&mut d.fps, Some(*f), fps_label(*f));
                            }
                            // Valeur enregistrée que cet écran ne propose pas : gardée, signalée.
                            if let Some(f) = d.fps.filter(|f| known && !choices.iter().any(|c| (c - f).abs() < 0.5)) {
                                ui.selectable_value(&mut d.fps, Some(f), trf!("{} (pas proposé)", "{} (not offered)", fps_label(f)));
                            }
                        })
                        .response
                        .on_hover_text(tr("Images par seconde de la sortie : l'écran de sortie est passé sur cette fréquence (en Hz) à l'ouverture de la sortie, et la retrouve en quittant CueStar. Windows, macOS, Linux X11 (pas sous Wayland). Noir un instant au changement.", "Output frames per second: the output screen switches to this refresh rate (in Hz) when the output opens, and gets its own back when CueStar quits. Windows, macOS, Linux X11 (not under Wayland). Black for a moment on change."));
                        if d.fps != prefs.fps {
                            ui.label(RichText::new(tr("pas encore appliqué : « Appliquer » en bas (relance la sortie, l'image revient)", "not applied yet: “Apply” at the bottom (restarts the output, the picture comes back)")).small().color(ACCENT));
                        }
                    });
                }
                ui.end_row();

                if !wayland_session() {
                    ui.label("");
                    ui.checkbox(&mut d.keep_refresh, tr("Garder cette fréquence en fermant la sortie", "Keep this refresh rate when closing the output"))
                        .on_hover_text(tr("L'écran reste sur le FPS de sortie quand la sortie se ferme : pas de noir de resynchronisation (2 à 4 s selon l'écran). Décoché : l'écran retrouve sa fréquence d'origine.", "The screen stays at the output FPS when the output closes: no black resync (2 to 4 s depending on the screen). Unchecked: the screen gets its original refresh rate back."));
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            egui::CollapsingHeader::new(tr("Avancé", "Advanced")).id_salt("engine-advanced").show(ui, |ui| {
            egui::Grid::new("engine-adv").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Décodage", "Decoding"));
                egui::ComboBox::from_id_salt("decode").selected_text(d.decode.label()).width(320.0).show_ui(ui, |ui| {
                    for v in Decode::ALL {
                        ui.selectable_value(&mut d.decode, v, v.label());
                    }
                });
                ui.end_row();

                ui.label(tr("Rendu de secours", "Fallback rendering"));
                egui::ComboBox::from_id_salt("render").selected_text(d.render.label()).width(320.0).show_ui(ui, |ui| {
                    for v in RenderApi::available() {
                        ui.selectable_value(&mut d.render, *v, v.label());
                    }
                });
                ui.end_row();

                ui.label(tr("Petite machine", "Low-power machine"));
                ui.checkbox(&mut d.light, tr("Rendu léger", "Light rendering"));
                ui.end_row();

                ui.label(tr("Synchro de l'image", "Picture sync"));
                egui::ComboBox::from_id_salt("cadence").selected_text(d.cadence.label()).width(320.0).show_ui(ui, |ui| {
                    for v in Cadence::ALL {
                        ui.selectable_value(&mut d.cadence, v, v.label()).on_hover_text(v.help());
                    }
                })
                .response
                .on_hover_text(d.cadence.help());
                ui.end_row();

                ui.label("");
                ui.checkbox(&mut d.interpolation, tr("Interpolation (lisse le rythme, ex. 24 i/s sur 60 Hz)", "Interpolation (smooths the motion, e.g. 24 fps on 60 Hz)"))
                    .on_hover_text(tr("Fond deux images voisines quand la cadence ne tombe pas juste. Demande un peu de GPU.", "Blends two neighbouring frames when the frame rate does not match. Uses a little GPU."));
                ui.end_row();
            });
            let dec = if s.hwdec.is_empty() || s.hwdec == "no" { "CPU".to_string() } else { format!("GPU ({})", s.hwdec) };
            ui.label(RichText::new(trf!("Décodeur en cours : {dec}", "Current decoder: {dec}")).color(TEXT_DIM));
            let def = MachinePrefs::default();
            let is_def = (d.decode, d.render, d.light, d.cadence, d.interpolation) == (def.decode, def.render, def.light, def.cadence, def.interpolation);
            if ui.add_enabled(!is_def, egui::Button::new(tr("Par défaut", "Default"))).on_hover_text(tr("Remet décodage, rendu, synchro et interpolation aux réglages conseillés (« Appliquer » ensuite)", "Resets decoding, rendering, sync and interpolation to the recommended settings (then “Apply”)")).clicked() {
                d.decode = def.decode;
                d.render = def.render;
                d.light = def.light;
                d.cadence = def.cadence;
                d.interpolation = def.interpolation;
            }
            });
            if ui
                .button(tr("Réglages d'affichage du système…", "System display settings…"))
                .on_hover_text(tr("Ouvre les réglages d'écrans du système : résolution, fréquence, disposition, écran étendu", "Opens the system display settings: resolution, refresh rate, arrangement, extended display"))
                .clicked()
            {
                if let Err(e) = open_display_settings() {
                    ui.ctx().debug_text(e);
                }
            }
            let changed = !d.same_engine(prefs);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let b =
                    egui::Button::new(RichText::new(tr("Appliquer", "Apply")).color(if changed {
                        PLAYING_INK
                    } else {
                        TEXT_DIM
                    }))
                    .fill(if changed { ACCENT } else { PANEL_HI });
                if ui.add_enabled(changed, b).clicked() {
                    // La langue, le mapping, l'audio, l'onglet Système et le plein écran (bouton
                    // de la barre du haut) se règlent à chaud : le brouillon ne les remplace pas.
                    *prefs = MachinePrefs {
                        language: prefs.language,
                        windowed_if_single: prefs.windowed_if_single,
                        warp: prefs.warp,
                        audio_device: prefs.audio_device.clone(),
                        volume: prefs.volume,
                        audio_delay_ms: prefs.audio_delay_ms,
                        audio_delay_unit: prefs.audio_delay_unit,
                        prevent_sleep: prefs.prevent_sleep,
                        escape_black: prefs.escape_black,
                        double_go_ms: prefs.double_go_ms,
                        log_levels: prefs.log_levels,
                        ndi: prefs.ndi.clone(),
                        ..d.clone()
                    };
                    prefs.save();
                    restart = true;
                }
                if changed {
                    if ui.button(tr("Annuler", "Cancel")).clicked() {
                        *d = prefs.clone();
                    }
                    ui.label(
                        RichText::new(tr(
                            "Relance la sortie : noir un instant",
                            "Restarts the output: black for a moment",
                        ))
                        .color(METER_MID),
                    );
                }
            });
        });
        restart
    }

    /// Sortie audio et volume général, appliqués tout de suite (sans relancer la sortie).
    fn audio(&mut self, ui: &mut egui::Ui, prefs: &mut MachinePrefs, out: &mut OutputLink) {
        section(ui, "Audio", |ui| {
            let before = (prefs.audio_device.clone(), prefs.volume);
            let before_delay = (prefs.audio_delay_ms, prefs.audio_delay_unit);
            egui::Grid::new("audio").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Sortie audio", "Audio output"));
                let auto = tr("Par défaut du système", "System default");
                let current = prefs
                    .audio_device
                    .as_ref()
                    .map(|n| out.state.audio_devices.iter().find(|(d, _)| d == n).map(|(_, desc)| desc.clone()).unwrap_or_else(|| n.clone()))
                    .unwrap_or_else(|| auto.into());
                egui::ComboBox::from_id_salt("audio-dev").selected_text(current).width(280.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut prefs.audio_device, None, auto);
                    for (name, desc) in &out.state.audio_devices {
                        if name == "auto" {
                            continue;
                        }
                        let label = if desc.is_empty() { name.clone() } else { desc.clone() };
                        ui.selectable_value(&mut prefs.audio_device, Some(name.clone()), label).on_hover_text(name);
                    }
                });
                ui.end_row();
                ui.label("Volume");
                ui.add(egui::Slider::new(&mut prefs.volume, 0.0..=100.0).suffix(" %").step_by(1.0));
                ui.end_row();
                ui.label(tr("Délai de sortie", "Output delay"));
                ui.horizontal(|ui| {
                    // Les trois unités côte à côte : celle qu'on modifie recalcule les deux autres.
                    let fps = prefs.fps.or_else(|| out.state.monitor.as_ref().map(|m| m.refresh_hz.round()).filter(|hz| *hz > 0.0)).unwrap_or(25.0);
                    for unit in DelayUnit::ALL {
                        let mut v = unit.from_ms(prefs.audio_delay_ms, fps);
                        let (max, speed, decimals) = match unit {
                            DelayUnit::Ms => (2000.0, 1.0, 0),
                            DelayUnit::Frames => (2.0 * fps, 0.1, 1),
                            DelayUnit::Meters => (2.0 * crate::prefs::SOUND_SPEED, 0.1, 1),
                        };
                        let suffix = match unit {
                            DelayUnit::Ms => " ms".to_string(),
                            DelayUnit::Frames => trf!(" images (à {fps:.0} i/s)", " frames (at {fps:.0} fps)"),
                            DelayUnit::Meters => " m".to_string(),
                        };
                        if ui.add(egui::DragValue::new(&mut v).range(0.0..=max).speed(speed).max_decimals(decimals).suffix(suffix)).changed() {
                            prefs.audio_delay_ms = unit.to_ms(v, fps);
                            prefs.audio_delay_unit = unit;
                        }
                    }
                })
                .response
                .on_hover_text(tr("Retarde le son par rapport à l'image : pour caler un vidéoprojecteur lent, ou des enceintes loin de la scène (343 m/s)", "Delays the sound relative to the picture: to match a slow projector, or speakers far from the stage (343 m/s)"));
                ui.end_row();
            });
            if out.state.audio_devices.is_empty() {
                ui.label(
                    RichText::new(tr(
                        "La liste des sorties apparaît quand la sortie vidéo est prête.",
                        "The list of outputs appears once the video output is ready.",
                    ))
                    .color(TEXT_DIM),
                );
            }
            ui.label(RichText::new(tr("Carte son, HDMI de l'écran de sortie, interface Dante… S'applique tout de suite.", "Sound card, output screen HDMI, Dante interface… Applies at once.")).color(TEXT_DIM));
            if (prefs.audio_device.clone(), prefs.volume) != before {
                if prefs.audio_device != before.0 {
                    out.send(Command::AudioDevice {
                        name: prefs.audio_device.clone(),
                    });
                }
                if prefs.volume != before.1 {
                    out.send(Command::Volume {
                        value: prefs.volume,
                    });
                }
                prefs.save();
            }
            if (prefs.audio_delay_ms, prefs.audio_delay_unit) != before_delay {
                if prefs.audio_delay_ms != before_delay.0 {
                    out.send(Command::AudioDelay {
                        ms: prefs.audio_delay_ms,
                    });
                }
                prefs.save();
            }
        });
    }

    fn patterns(
        &mut self,
        ui: &mut egui::Ui,
        out: &mut OutputLink,
        pattern: &mut Option<PatternKind>,
    ) {
        section(ui, tr("Mires six25", "six25 patterns"), |ui| {
            self.six25.ui(ui, out, pattern)
        });
        section(ui, tr("Mires générées", "Generated patterns"), |ui| {
            // Mires rangées par usage, une ligne par famille.
            use PatternKind as P;
            let groups: [(&str, &[PatternKind]); 4] = [
                (
                    tr(
                        "Barres SMPTE et mire animée",
                        "SMPTE bars and moving pattern",
                    ),
                    &[P::Bars, P::Moving, P::Grid],
                ),
                (
                    tr("Synchro", "Sync"),
                    &[P::Sync24, P::Sync25, P::Sync30, P::Sync50, P::Sync60],
                ),
                (tr("Stéréo", "Stereo"), &[P::Stereo]),
                (
                    tr("Couleur", "Colour"),
                    &[P::White, P::Grey, P::Black, P::Red, P::Green, P::Blue],
                ),
            ];
            for (title, kinds) in groups {
                ui.label(RichText::new(title).color(TEXT));
                ui.horizontal_wrapped(|ui| {
                    for &k in kinds {
                        let sel = *pattern == Some(k);
                        let b = egui::Button::new(RichText::new(k.label()).color(if sel {
                            PLAYING_INK
                        } else {
                            TEXT
                        }))
                        .fill(if sel { ACCENT } else { PANEL_HI })
                        .min_size(vec2(110.0, 30.0));
                        if ui.add(b).clicked() {
                            *pattern = if sel { None } else { Some(k) };
                            out.send(Command::Pattern { kind: *pattern });
                        }
                    }
                });
                ui.add_space(2.0);
            }
            ui.add_space(4.0);
            if ui
                .add_enabled(
                    pattern.is_some() || self.six25.playing.is_some(),
                    egui::Button::new(tr("Retirer la mire", "Remove the pattern")),
                )
                .clicked()
            {
                if pattern.is_some() {
                    *pattern = None;
                    out.send(Command::Pattern { kind: None });
                }
                self.six25.stop(out);
            }
        });
    }

    /// Position à l'écran (fraction) de la poignée `i` : coins, puis points intermédiaires.
    fn handle_pos(w: &Warp, i: usize) -> [f32; 2] {
        if i < 4 {
            w.corners[i]
        } else {
            let n = warp::NODES[i - 4];
            warp::forward(&w.geom(), n[0], n[1])
        }
    }

    /// Déplace la poignée `i` de (dx, dy) en fraction de l'écran, dans les bords de l'écran.
    /// Un coin déplacé emmène ses points intermédiaires (leur décalage reste le même).
    fn move_handle(w: &mut Warp, i: usize, dx: f32, dy: f32) {
        if i < 4 {
            let c = &mut w.corners[i];
            c[0] = (c[0] + dx).clamp(0.0, 1.0);
            c[1] = (c[1] + dy).clamp(0.0, 1.0);
        } else {
            let p = Self::handle_pos(w, i);
            let to = [(p[0] + dx).clamp(0.0, 1.0), (p[1] + dy).clamp(0.0, 1.0)];
            let o = &mut w.mesh_offsets[i - 4];
            o[0] += to[0] - p[0];
            o[1] += to[1] - p[1];
        }
    }

    fn mapping(
        &mut self,
        ui: &mut egui::Ui,
        prefs: &mut MachinePrefs,
        out: &mut OutputLink,
        pattern: &mut Option<PatternKind>,
        typing: bool,
    ) {
        let before = prefs.warp;
        let handles = if prefs.warp.mesh { 9 } else { 4 };
        if self.selected >= handles {
            self.selected = 0;
        }
        section(ui, tr("Mapping 4 coins", "4-corner mapping"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut prefs.warp.enabled, tr("Activer", "Enable"));
                if self.confirm_reset {
                    ui.label(RichText::new(tr("Remettre l'image droite et perdre ce réglage ?", "Straighten the picture and lose this setting?")).color(METER_MID));
                    if ui.button(RichText::new(tr("Oui, réinitialiser", "Yes, reset")).color(METER_MID)).clicked() {
                        prefs.warp.corners = Warp::IDENTITY;
                        prefs.warp.mesh_offsets = [[0.0; 2]; 5];
                        self.confirm_reset = false;
                    }
                    if ui.button(tr("Annuler", "Cancel")).clicked() {
                        self.confirm_reset = false;
                    }
                } else if ui.button(tr("Réinitialiser…", "Reset…")).on_hover_text(tr("Image droite : coins aux coins de l'écran, points intermédiaires à leur place (demande confirmation)", "Straight picture: corners at the screen corners, intermediate points in place (asks for confirmation)")).clicked() {
                    self.confirm_reset = true;
                }
                ui.checkbox(&mut prefs.warp.mesh, tr("Points intermédiaires", "Intermediate points"))
                    .on_hover_text(tr("Ajoute un point au milieu de chaque bord et au centre (grille 3 × 3) pour courber l'image, comme le mesh warp de Resolume ou MadMapper", "Adds a point in the middle of each edge and in the centre (3 × 3 grid) to bend the picture, like the mesh warp in Resolume or MadMapper"));
                if prefs.warp.mesh && prefs.warp.mesh_offsets != [[0.0; 2]; 5] && ui.small_button(tr("Remettre les points au milieu", "Put the points back in the middle")).clicked() {
                    prefs.warp.mesh_offsets = [[0.0; 2]; 5];
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Bord adouci", "Soft edge"));
                ui.add(egui::DragValue::new(&mut prefs.warp.feather).range(0.0..=16.0).speed(0.05).suffix(" px").max_decimals(1))
                    .on_hover_text(tr("Fondu du contour de l'image déformée sur quelques pixels : plus de crénelage sur les bords en biais (0 : bord net)", "Feathers the edge of the warped picture over a few pixels: no more jaggies on slanted edges (0: sharp edge)"));
                ui.separator();
                ui.checkbox(&mut self.guide_grid, tr("Grille sur la sortie", "Grid on the output")).on_hover_text(tr("Avec les poignées, une grille 8 × 8 suit la déformation de l'image sur la sortie", "With the handles, an 8 × 8 grid follows the picture warp on the output"));
                let grid = *pattern == Some(PatternKind::Grid);
                if ui.selectable_label(grid, tr("Mire grille", "Grid pattern")).on_hover_text(tr("Remplace l'image par la mire grille pendant le réglage", "Replaces the picture with the grid pattern while adjusting")).clicked() {
                    *pattern = if grid { None } else { Some(PatternKind::Grid) };
                    out.send(Command::Pattern { kind: *pattern });
                }
            });
            ui.label(
                RichText::new(tr("Les poignées numérotées s'affichent sur la sortie tant que cet onglet est ouvert. Glisse-les ; flèches = 1 pixel, Maj + flèches = 10 pixels sur la poignée choisie. L'image ne peut pas se retourner ni se croiser.", "The numbered handles show on the output while this tab is open. Drag them; arrows = 1 pixel, Shift + arrows = 10 pixels on the selected handle. The picture cannot flip or cross over."))
                    .color(TEXT_DIM),
            );
            if self
                .refused
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
            {
                ui.label(
                    RichText::new(tr(
                        "Position refusée : l'image se retournerait ou se croiserait.",
                        "Position refused: the picture would flip or cross over.",
                    ))
                    .color(METER_MID),
                );
            }
            ui.add_space(6.0);

            let (mw, mh) = out
                .state
                .monitor
                .as_ref()
                .map(|m| (m.width.max(1) as f32, m.height.max(1) as f32))
                .unwrap_or((1920.0, 1080.0));
            // Quadrillage à gauche, positions en pixels à droite (en dessous si la fenêtre est étroite).
            const TABLE_W: f32 = 270.0;
            let side = ui.available_width() >= 420.0 + TABLE_W;
            let width = if side {
                ui.available_width() - TABLE_W - 12.0
            } else {
                ui.available_width()
            }
            .min(720.0);
            let mut drag_moved = false;
            let table = |ui: &mut egui::Ui, this: &mut Self, warp: &mut Warp| {
                this.pixel_table(ui, warp, handles, mw, mh)
            };
            if side {
                ui.horizontal_top(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(width, width * mh / mw), Sense::hover());
                    let w0 = prefs.warp;
                    self.editor(ui, rect, &mut prefs.warp);
                    drag_moved = prefs.warp != w0;
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_width(TABLE_W);
                        table(ui, self, &mut prefs.warp);
                    });
                });
            } else {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(width, width * mh / mw), Sense::hover());
                let w0 = prefs.warp;
                self.editor(ui, rect, &mut prefs.warp);
                drag_moved = prefs.warp != w0;
                ui.add_space(6.0);
                table(ui, self, &mut prefs.warp);
            }

            // Ajustement fin au clavier de la poignée choisie.
            if !typing {
                let (dx, dy, shift) = ui.input(|i| {
                    let mut d = (0.0f32, 0.0f32);
                    if i.key_pressed(Key::ArrowLeft) {
                        d.0 -= 1.0;
                    }
                    if i.key_pressed(Key::ArrowRight) {
                        d.0 += 1.0;
                    }
                    if i.key_pressed(Key::ArrowUp) {
                        d.1 -= 1.0;
                    }
                    if i.key_pressed(Key::ArrowDown) {
                        d.1 += 1.0;
                    }
                    (d.0, d.1, i.modifiers.shift)
                });
                if dx != 0.0 || dy != 0.0 {
                    let k = if shift { 10.0 } else { 1.0 };
                    Self::move_handle(&mut prefs.warp, self.selected, dx * k / mw, dy * k / mh);
                    drag_moved = true;
                }
            }
            // Une poignée glissée ou déplacée au clavier : la saisie en attente ne vaut plus.
            if drag_moved {
                self.px_draft = None;
            }
        });
        if prefs.warp != before {
            // Jamais d'image retournée ou croisée : la modification est refusée.
            if !warp::valid(&prefs.warp.geom()) {
                prefs.warp = before;
                self.refused = Some(Instant::now());
                return;
            }
            // Déplacer une poignée active le mapping.
            if prefs.warp.corners != before.corners
                || prefs.warp.mesh_offsets != before.mesh_offsets
            {
                prefs.warp.enabled = true;
            }
            prefs.save();
            self.warp_dirty = true;
        }
    }

    /// Positions des poignées en pixels de l'écran de sortie. La saisie attend « Appliquer »
    /// (ou Entrée) : une valeur tapée chiffre par chiffre ne déforme pas l'image en route.
    fn pixel_table(
        &mut self,
        ui: &mut egui::Ui,
        warp: &mut Warp,
        handles: usize,
        mw: f32,
        mh: f32,
    ) {
        let current: Vec<[f32; 2]> = (0..handles)
            .map(|i| Self::handle_pos(warp, i))
            .map(|p| [(p[0] * mw).round(), (p[1] * mh).round()])
            .collect();
        if self.px_draft.as_ref().is_some_and(|d| d.len() != handles) {
            self.px_draft = None;
        }
        let mut draft = self.px_draft.clone().unwrap_or_else(|| current.clone());
        let mut edited = false;
        let mut enter = false;
        ui.label(
            RichText::new(trf!(
                "Positions en pixels ({} × {})",
                "Positions in pixels ({} × {})",
                mw as u32,
                mh as u32
            ))
            .strong(),
        );
        egui::Grid::new("corners")
            .num_columns(3)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                for i in 0..handles {
                    let name = if i < 4 {
                        corner_names()[i]
                    } else {
                        mid_names()[i - 4]
                    };
                    if ui
                        .selectable_label(self.selected == i, format!("{}  {name}", i + 1))
                        .clicked()
                    {
                        self.selected = i;
                    }
                    let changed = draft[i] != current[i];
                    let col = if changed { ACCENT } else { TEXT };
                    for (k, (pre, max)) in [("x ", mw), ("y ", mh)].into_iter().enumerate() {
                        let r = ui
                            .add(
                                egui::DragValue::new(&mut draft[i][k])
                                    .range(0.0..=max)
                                    .speed(1.0)
                                    .max_decimals(0)
                                    .prefix(pre)
                                    .suffix(" px")
                                    .custom_formatter(|v, _| format!("{v:.0}")),
                            )
                            .on_hover_text(tr(
                                "Tape la valeur puis « Appliquer » (ou Entrée)",
                                "Type the value then “Apply” (or Enter)",
                            ));
                        if changed {
                            ui.painter().rect_stroke(
                                r.rect,
                                2,
                                Stroke::new(1.0, col),
                                egui::StrokeKind::Outside,
                            );
                        }
                        edited |= r.changed();
                        enter |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    }
                    ui.end_row();
                }
            });
        let pending = draft != current;
        ui.add_space(4.0);
        let mut apply = enter && pending;
        ui.horizontal(|ui| {
            apply |= ui
                .add_enabled(
                    pending,
                    egui::Button::new(RichText::new(tr("Appliquer", "Apply")).strong()),
                )
                .on_hover_text(tr(
                    "Place les poignées aux positions saisies",
                    "Moves the handles to the positions entered",
                ))
                .clicked();
            if ui
                .add_enabled(pending, egui::Button::new(tr("Annuler", "Cancel")))
                .on_hover_text(tr(
                    "Revenir aux positions actuelles",
                    "Go back to the current positions",
                ))
                .clicked()
            {
                self.px_draft = None;
                draft = current.clone();
                edited = false;
            }
        });
        if pending && !apply {
            ui.label(
                RichText::new(tr(
                    "Valeurs modifiées : pas encore appliquées",
                    "Values changed: not applied yet",
                ))
                .small()
                .color(ACCENT),
            );
        }
        if apply {
            for (i, d) in draft.iter().enumerate() {
                let p = Self::handle_pos(warp, i);
                Self::move_handle(warp, i, d[0] / mw - p[0], d[1] / mh - p[1]);
            }
            self.px_draft = None;
        } else if edited || self.px_draft.is_some() {
            self.px_draft = pending.then_some(draft);
        }
    }

    /// Aperçu de l'écran de sortie : contour, grille déformée et poignées numérotées.
    fn editor(&mut self, ui: &mut egui::Ui, rect: Rect, warp: &mut Warp) {
        let p = ui.painter_at(rect.expand(8.0));
        p.rect_filled(rect, 2, Color32::from_rgb(0x10, 0x10, 0x12));
        p.rect_stroke(rect, 2, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        let to_screen = |q: [f32; 2]| {
            pos2(
                rect.left() + q[0] * rect.width(),
                rect.top() + q[1] * rect.height(),
            )
        };
        let col = if warp.enabled { ACCENT } else { TEXT_DIM };
        let g = warp.geom();

        // Grille 16 × 9 déformée comme l'image.
        let line = |a: (f32, f32), b: (f32, f32)| -> Vec<Pos2> {
            (0..=32)
                .map(|t| {
                    let t = t as f32 / 32.0;
                    to_screen(warp::forward(
                        &g,
                        a.0 + (b.0 - a.0) * t,
                        a.1 + (b.1 - a.1) * t,
                    ))
                })
                .collect()
        };
        for i in 1..16 {
            let u = i as f32 / 16.0;
            p.add(egui::Shape::line(
                line((u, 0.0), (u, 1.0)),
                Stroke::new(1.0, col.gamma_multiply(0.3)),
            ));
        }
        for i in 1..9 {
            let v = i as f32 / 9.0;
            p.add(egui::Shape::line(
                line((0.0, v), (1.0, v)),
                Stroke::new(1.0, col.gamma_multiply(0.3)),
            ));
        }
        let mut outline = line((0.0, 0.0), (1.0, 0.0));
        outline.extend(line((1.0, 0.0), (1.0, 1.0)));
        outline.extend(line((1.0, 1.0), (0.0, 1.0)));
        outline.extend(line((0.0, 1.0), (0.0, 0.0)));
        p.add(egui::Shape::closed_line(outline, Stroke::new(2.0, col)));

        let n = if warp.mesh { 9 } else { 4 };
        for i in 0..n {
            let pos = to_screen(Self::handle_pos(warp, i));
            let id = ui.scope_id().with(("corner", i));
            let resp = ui.interact(
                Rect::from_center_size(pos, vec2(22.0, 22.0)),
                id,
                Sense::click_and_drag(),
            );
            if resp.clicked() || resp.drag_started() {
                self.selected = i;
            }
            if resp.dragged() {
                let d = resp.drag_delta();
                Self::move_handle(warp, i, d.x / rect.width(), d.y / rect.height());
            }
            let hot = resp.hovered() || resp.dragged() || self.selected == i;
            let r = if i < 4 { 6.0 } else { 5.0 };
            p.circle_filled(
                pos,
                if hot { r + 2.0 } else { r },
                if self.selected == i { ACCENT } else { TEXT },
            );
            p.circle_stroke(pos, r + 3.0, Stroke::new(1.0, PLAYING_INK));
            // Numéro vers l'intérieur de l'écran, comme sur la sortie.
            let off = vec2(
                if pos.x < rect.center().x { 12.0 } else { -12.0 },
                if pos.y < rect.center().y { 12.0 } else { -12.0 },
            );
            p.text(
                pos + off,
                egui::Align2::CENTER_CENTER,
                format!("{}", i + 1),
                egui::FontId::proportional(11.0),
                if self.selected == i { ACCENT } else { TEXT_DIM },
            );
        }
    }

    /// Repères sur la sortie : affichés tant que l'onglet Mapping est ouvert, retirés sinon.
    fn sync_guides(&mut self, prefs: &MachinePrefs, out: &mut OutputLink, visible: bool) {
        let want = visible.then_some(WarpGuides {
            selected: self.selected,
            grid: self.guide_grid,
        });
        if want != self.guides_sent {
            self.guides_sent = want;
            self.warp_dirty = true;
            self.last_warp_send = Instant::now() - Duration::from_secs(1);
        }
        // Envoi limité pendant un glisser : mpv recompile le shader à chaque envoi (affichage de secours).
        if self.warp_dirty && self.last_warp_send.elapsed() >= Duration::from_millis(40) {
            out.send(Command::Warp {
                geom: prefs.warp.active(),
                guides: self.guides_sent,
            });
            self.last_warp_send = Instant::now();
            self.warp_dirty = false;
        }
    }
}

/// Session Wayland (Linux) : la fréquence de l'écran ne peut pas être changée par l'appli.
fn wayland_session() -> bool {
    cfg!(all(unix, not(target_os = "macos")))
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("wayland")))
}

/// Onglet NDI : l'image de la sortie envoyée aussi sur le réseau, réglée à chaud.
fn ndi(ui: &mut egui::Ui, prefs: &mut MachinePrefs, out: &mut OutputLink) {
    use crate::output::ndi::NDI_URL;
    use crate::protocol::NdiState;
    section(ui, "DMX", |ui| {
        crate::ui::extended::dmx_settings(ui);
    });
    section(ui, tr("Sortie NDI", "NDI output"), |ui| {
        let mut commit = false;
        egui::Grid::new("ndi").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
            ui.label("");
            commit |= ui
                .checkbox(&mut prefs.ndi.enabled, tr("Envoyer l'image de la sortie en NDI", "Send the output picture over NDI"))
                .on_hover_text(tr("L'image de la sortie part aussi sur le réseau local : mélangeurs, OBS, vMix, moniteurs NDI la voient comme une source. Sans le son.", "The output picture is also sent on the local network: switchers, OBS, vMix, NDI monitors see it as a source. Without sound."))
                .changed();
            ui.end_row();

            ui.label(tr("Nom de la source", "Source name"));
            let r = ui.add(egui::TextEdit::singleline(&mut prefs.ndi.name).desired_width(220.0).hint_text("CueStar Extended"));
            // Nouvelle source à la fin de la saisie seulement (pas à chaque lettre).
            commit |= r.lost_focus();
            ui.end_row();

            ui.label(tr("Taille de l'image", "Picture size"));
            ui.horizontal(|ui| {
                commit |= ui.radio_value(&mut prefs.ndi.custom_size, false, tr("Celle de la sortie", "Same as the output")).changed();
                commit |= ui.radio_value(&mut prefs.ndi.custom_size, true, tr("Personnalisée", "Custom")).changed();
                ui.add_enabled_ui(prefs.ndi.custom_size, |ui| {
                    let w = ui.add(egui::DragValue::new(&mut prefs.ndi.width).range(64..=7680).speed(2.0).suffix(" px"));
                    ui.label("×");
                    let h = ui.add(egui::DragValue::new(&mut prefs.ndi.height).range(64..=7680).speed(2.0).suffix(" px"));
                    // Envoyé à la fin du réglage seulement (pas à chaque pixel).
                    for r in [w, h] {
                        commit |= r.drag_stopped() || r.lost_focus();
                    }
                    egui::ComboBox::from_id_salt("ndi-preset").selected_text(tr("Courantes", "Common")).width(90.0).show_ui(ui, |ui| {
                        for (pw, ph) in [(3840u32, 2160u32), (1920, 1080), (1280, 720), (1920, 1200), (1024, 768)] {
                            if ui.selectable_label(prefs.ndi.width == pw && prefs.ndi.height == ph, format!("{pw} × {ph}")).clicked() {
                                prefs.ndi.width = pw;
                                prefs.ndi.height = ph;
                                commit = true;
                            }
                        }
                    });
                });
            })
            .response
            .on_hover_text(tr("Celle de la sortie : l'image NDI a la définition de l'écran de sortie. Personnalisée : l'image de la sortie est mise à cette taille sans être déformée (bandes noires si les proportions diffèrent). Plus petite, elle demande moins au réseau et au processeur.", "Same as the output: the NDI picture has the output screen resolution. Custom: the output picture is scaled to this size without distortion (black bars if the proportions differ). Smaller, it is lighter on the network and the processor."));
            ui.end_row();

            ui.label(tr("Cadence", "Frame rate"));
            let screen_hz = out.state.monitor.as_ref().map(|m| m.refresh_hz).filter(|hz| *hz > 0.0);
            let auto = match screen_hz {
                Some(hz) => trf!("Celle de la sortie ({:.0} Hz, 60 i/s au plus)", "Same as the output ({:.0} Hz, 60 fps at most)", hz),
                None => tr("Celle de la sortie (60 i/s au plus)", "Same as the output (60 fps at most)").to_string(),
            };
            let shown = prefs.ndi.fps.map(crate::prefs::ndi_rate_label).unwrap_or_else(|| auto.clone());
            egui::ComboBox::from_id_salt("ndi-fps").selected_text(shown).width(260.0).show_ui(ui, |ui| {
                commit |= ui.selectable_value(&mut prefs.ndi.fps, None, auto).changed();
                for r in crate::prefs::NDI_RATES {
                    commit |= ui.selectable_value(&mut prefs.ndi.fps, Some(r), crate::prefs::ndi_rate_label(r)).changed();
                }
            })
            .response
            .on_hover_text(tr("Celle de la sortie : une image NDI par image affichée (une sur deux au-delà de 60 Hz). Cadence choisie : CueStar envoie exactement ce nombre d'images par seconde, avec la dernière image de la sortie (répétée si l'écran va moins vite). À choisir comme celle du mélangeur ou de l'enregistrement (25 ou 50 i/s en Europe).", "Same as the output: one NDI frame per displayed frame (one in two above 60 Hz). Chosen rate: CueStar sends exactly this many frames per second, with the latest output picture (repeated if the screen is slower). Pick the rate of the switcher or the recording (25 or 50 fps in Europe)."));
            ui.end_row();

            ui.label(tr("Mapping 4 coins", "4-corner mapping"));
            commit |= ui
                .checkbox(&mut prefs.ndi.mapping, tr("Appliquer le mapping à l'image NDI", "Apply the mapping to the NDI picture"))
                .on_hover_text(tr("Coché : l'image NDI est déformée comme sur l'écran de sortie (utile si un autre projecteur la reçoit). Décoché : elle part droite, comme CURRENT. Les repères du réglage n'y sont jamais.", "Checked: the NDI picture is warped like on the output screen (useful if another projector receives it). Unchecked: it is sent straight, like CURRENT. The setup guides are never in it."))
                .changed();
            ui.end_row();

            ui.label(tr("État", "Status"));
            let (text, color) = match &out.state.ndi {
                NdiState::Off if prefs.ndi.enabled && !out.state.running => (tr("démarre avec la sortie", "starts with the output").to_string(), TEXT_DIM),
                NdiState::Off => (tr("coupée", "off").to_string(), TEXT_DIM),
                NdiState::Unavailable => (tr("indisponible avec l'affichage de secours", "unavailable with the fallback display").to_string(), METER_MID),
                NdiState::Missing { detail } if detail.starts_with(crate::output::ndi::NOT_FOUND) => (tr("bibliothèque NDI introuvable", "NDI library not found").to_string(), METER_MID),
                NdiState::Missing { .. } => (tr("NDI n'a pas pu démarrer (détail au survol)", "NDI could not start (hover for details)").to_string(), METER_MID),
                NdiState::On { source, width, height, connections, fps, .. } => (
                    trf!("« {source} », {width} × {height}, {fps:.2} i/s, {connections} récepteur(s)", "“{source}”, {width} × {height}, {fps:.2} fps, {connections} receiver(s)"),
                    if *connections > 0 { ACCENT } else { TEXT },
                ),
            };
            let r = ui.label(RichText::new(text).color(color));
            match &out.state.ndi {
                NdiState::Missing { detail } => {
                    r.on_hover_text(detail);
                }
                NdiState::On { version, .. } => {
                    r.on_hover_text(version);
                }
                _ => {}
            }
            ui.end_row();
        });
        // Envoyé à chaque fin de saisie : l'état d'avant ne peut pas servir de comparaison (il est
        // relu à chaque image, le nom tapé y est donc déjà). Le moteur ignore une demande identique.
        if commit {
            prefs.save();
            out.send(prefs.ndi.command());
        }
        ui.add_space(8.0);
        ui.label(RichText::new(tr(
            "Installez NDI Tools (gratuit, ndi.video), puis relancez CueStar : la bibliothèque NDI n'est pas livrée avec CueStar. Sans elle, CueStar marche comme avant.",
            "Install NDI Tools (free, ndi.video), then restart CueStar: the NDI library does not ship with CueStar. Without it, CueStar works as before.",
        )).small().color(TEXT_DIM));
        ui.hyperlink_to("ndi.video", NDI_URL);
        ui.add_space(4.0);
        ui.label(
            RichText::new("NDI® is a registered trademark of Vizrt NDI AB.")
                .small()
                .color(TEXT_DIM),
        );
    });
}
