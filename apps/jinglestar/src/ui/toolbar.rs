//! Interface JingleStar : barre du haut, titre du projet et barre d'état.

use egui::{Align, Color32, FontId, Key, Layout, RichText};

use super::dialogs::{Kind, Pick};
use super::theme::*;
use super::widgets::*;
use crate::audio::mixer::MAX_MODULES;
use star_core::i18n::tr;
use star_ui::icons::{self, Icon};

use super::{fmt_bytes, JingleStarApp};

impl JingleStarApp {
    // ------------------------------------------------------------ barre haute

    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            // Barre commune : logo, nom et version, puis le nom du projet.
            star_ui::app_bar::identity(ui, star_ui::app_bar::Logo::Jingle, "JingleStar", false);
            ui.add_space(12.0);
            self.project_title(ui);
            ui.add_space(10.0);
            // « Enregistrer » : dans le projet ouvert ; un point signale des modifications.
            let file = self.ctrl.project_path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned());
            let tip = match &file {
                Some(n) if self.ctrl.modified => format!("{} « {n} » (Ctrl+S) : {}", tr("Enregistre le projet", "Saves the project"), tr("modifications non enregistrées", "unsaved changes")),
                Some(n) => format!("{} « {n} » (Ctrl+S)", tr("Enregistre le projet", "Saves the project")),
                None => tr("Aucun projet ouvert : choisit où l'enregistrer (Ctrl+S)", "No open project: choose where to save it (Ctrl+S)").to_string(),
            };
            // En jaune quand il y a des modifications non enregistrées (barre commune).
            if star_ui::app_bar::save_button(ui, tr("Enregistrer", "Save"), self.ctrl.modified, false, &tip).clicked() {
                self.save(ui.ctx());
            }
            // Nouveau projet, après confirmation : le projet en cours est remplacé.
            if self.confirm_new {
                if ui.add(egui::Button::new(RichText::new(tr("Remplacer le projet ?", "Replace the project?")).color(Color32::WHITE)).fill(STOP)).clicked() {
                    self.confirm_new = false;
                    self.selected = None;
                    self.cue_editor = None;
                    self.edit_mode = [false; MAX_MODULES];
                    self.ctrl.new_project();
                }
                if ui.button(tr("Annuler", "Cancel")).clicked() {
                    self.confirm_new = false;
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let panic = star_ui::app_bar::red_button(tr("TOUT ARRÊTER", "STOP ALL"), 160.0);
                let panic = ui.add(panic).on_hover_text(tr("Arrête jingles et playlists", "Stops jingles and playlists"));
                if pressed(ui, &panic) {
                    self.ctrl.stop_all();
                }
                ui.add_space(8.0);
                // Mode Show : un clic y entre ; pour en sortir, une confirmation.
                if star_ui::show_mode::button(ui).clicked() {
                    self.show_exit = star_ui::show_mode::toggle_or_ask();
                }
                let locked = star_core::show::is_on();
                // Aide et Préférences : un clic les ouvre, un second clic les referme.
                // Télécommandes : un clic l'ouvre, ou la ramène devant si elle est déjà ouverte.
                // Icônes cadrées (barre commune) : le nom est dans l'infobulle.
                if star_ui::app_bar::icon_button(ui, Icon::Book, self.help.open, tr("Aide (F1)", "Help (F1)")).clicked() {
                    self.help.toggle();
                }
                let remote_tip = tr(
                    "Télécommandes : pilotage MIDI et console Yamaha, assignations et mode apprendre",
                    "Remote: MIDI and Yamaha console control, mappings and learn mode",
                );
                let remote_tip = if locked { star_ui::show_mode::locked_tip() } else { remote_tip };
                if ui.add_enabled_ui(!locked, |ui| star_ui::app_bar::icon_button(ui, Icon::Remote, self.remote.open, remote_tip)).inner.clicked() {
                    self.remote.open_or_raise(ui.ctx());
                }
                let gear_tip = if locked { star_ui::show_mode::locked_tip() } else { tr("Préférences", "Preferences") };
                if ui.add_enabled_ui(!locked, |ui| star_ui::app_bar::icon_button(ui, Icon::Gear, self.settings.is_some(), gear_tip)).inner.clicked() {
                    self.toggle_settings();
                }
                ui.add_space(8.0);
                let n = self.ctrl.project.module_count;
                ui.label(RichText::new(format!("{n}/{MAX_MODULES}")).color(TEXT_DIM));
                // Un « + » épais et orange, dessiné : le bouton se repère d'un coup d'œil.
                let can_add = n < MAX_MODULES && !locked;
                let add = add_button(ui, tr("Module", "Module"), can_add)
                    .on_hover_text(tr("Ajouter un module", "Add a module"))
                    .on_disabled_hover_text(if locked { star_ui::show_mode::locked_tip() } else { tr("4 modules au maximum", "4 modules maximum") });
                if add.clicked() {
                    self.ctrl.add_module();
                }
            });
        });
    }

    /// Nom du projet, en grand : double-clic pour le renommer
    /// (sans toucher au fichier), ▾ pour Nouveau / Ouvrir / Enregistrer sous.
    fn project_title(&mut self, ui: &mut egui::Ui) {
        // Même mise en page que la barre (centré en hauteur dans ses 56 px).
        ui.scope(|ui| {
            ui.horizontal(|ui| {
                if let Some(buf) = self.project_renaming.as_mut() {
                    // Entrée valide, Échap ou un clic ailleurs annule.
                    let id = ui.make_persistent_id("rename-project");
                    let resp = ui.add(egui::TextEdit::singleline(buf).id(id).font(FontId::proportional(17.0)).desired_width(240.0));
                    if !resp.has_focus() && !resp.lost_focus() {
                        resp.request_focus();
                    }
                    if resp.lost_focus() {
                        let enter = ui.input(|i| i.key_pressed(Key::Enter));
                        let name = buf.trim().to_string();
                        self.project_renaming = None;
                        if enter {
                            self.ctrl.rename_project(name);
                        }
                    }
                } else {
                    let name = self.project_name().unwrap_or_else(|| tr("Sans titre", "Untitled").to_string());
                    let mut tip = tr("Double-clic pour renommer le projet (le fichier garde son nom)", "Double-click to rename the project (the file keeps its name)").to_string();
                    if let Some(p) = &self.ctrl.project_path {
                        tip = format!("{tip}\n{}", p.display());
                    }
                    let resp = ui
                        .add(egui::Label::new(RichText::new(&name).strong().size(20.0).color(Color32::WHITE)).truncate().sense(egui::Sense::click()))
                        .on_hover_text(tip);
                    if resp.double_clicked() && !star_core::show::is_on() {
                        self.project_renaming = Some(name);
                    }
                    if self.ctrl.modified {
                        icons::icon_only(ui, Icon::Dot, ACCENT).on_hover_text(tr("Modifications non enregistrées", "Unsaved changes"));
                    }
                }
                ui.add_enabled_ui(!star_core::show::is_on(), |ui| ui.menu_button(icons::atom_colored(Icon::Caret, TEXT_DIM), |ui| {
                    if ui.button(tr("Nouveau (Ctrl+N)", "New (Ctrl+N)")).on_hover_text(tr(
                        "Projet vierge : un module Jingles et un module Playlist (les préférences sont gardées). Pensez à enregistrer le projet en cours.",
                        "Blank project: one Jingles module and one Playlist module (preferences are kept). Save the current project first.",
                    )).clicked() {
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
                        self.project_renaming = Some(self.project_name().unwrap_or_default());
                        ui.close();
                    }
                })
                .response
                .on_hover_text(tr("Nouveau, Ouvrir, Enregistrer sous", "New, Open, Save as")));
            });
        });
    }

    /// Charge audio (avec son pic) et plugins, à gauche de l'état de chargement :
    /// « Audio 12 % · pic 30 % · FX 3 · 8 % ». Le détail par module est au survol.
    fn load_status(&mut self, ui: &mut egui::Ui) {
        if self.ctrl.device.is_none() {
            return;
        }
        // Les mesures sont refaites deux fois par seconde.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));
        let pct = |x: f32| format!("{:.0} %", x * 100.0);
        let level = |peak: f32| {
            if peak >= 1.0 {
                STOP
            } else if peak >= 0.7 {
                ACCENT
            } else {
                TEXT_DIM
            }
        };
        let rate = self.ctrl.sample_rate().max(1) as f32;
        let p = &self.ctrl.plugins;
        let mut tip = vec![format!(
            "{} : {} ({} {} {}). {}",
            tr("Charge audio de JingleStar", "JingleStar audio load"),
            pct(p.audio.load),
            tr("pic", "peak"),
            pct(p.audio.peak),
            tr("sur 5 s", "over 5 s"),
            tr(
                "Au-delà de 100 %, le son craque.",
                "Above 100 %, sound crackles."
            ),
        )];
        let (mut fx, mut fx_load, mut fx_peak, mut hosts) = (0usize, 0f32, 0f32, false);
        for m in 0..self.ctrl.project.module_count {
            let Some(st) = p.stats(m) else { continue };
            hosts = true;
            fx += st.active;
            fx_load += st.load;
            fx_peak = fx_peak.max(st.peak);
            let ms = p.latency(m) as f32 * 1000.0 / rate;
            tip.push(format!(
                "{} : {} {} · CPU {} ({} {}) · {} {ms:.1} ms",
                self.ctrl.project.modules[m].name,
                st.active,
                tr("plugin(s) actif(s)", "active plugin(s)"),
                pct(st.load),
                tr("pic", "peak"),
                pct(st.peak),
                tr("retard", "delay"),
            ));
        }
        let tip = tip.join("\n");
        if hosts {
            ui.label(
                RichText::new(format!("FX {fx} · CPU {}", pct(fx_load)))
                    .monospace()
                    .color(level(fx_peak)),
            )
            .on_hover_text(&tip);
            ui.label(RichText::new("·").color(TEXT_DIM));
        }
        let audio = p.audio.clone();
        ui.label(
            RichText::new(format!(
                "{} {} · {} {}",
                tr("Audio", "Audio"),
                pct(audio.load),
                tr("pic", "peak"),
                pct(audio.peak)
            ))
            .monospace()
            .color(level(audio.peak)),
        )
        .on_hover_text(&tip);
        ui.add_space(8.0);
    }

    pub(super) fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            match &self.ctrl.device {
                Some(d) => {
                    icons::icon_only(ui, Icon::Dot, GO);
                    ui.label(format!("{} · {} · {} {} · {} Hz", d.host, d.name, d.channels, tr("canaux", "channels"), d.sample_rate));
                }
                None => {
                    icons::icon_only(ui, Icon::Dot, STOP);
                    ui.label(tr("Aucune sortie audio", "No audio output"));
                }
            }
            if self.ctrl.is_opening_device() {
                ui.spinner();
                ui.label(RichText::new(tr("Ouverture de la sortie audio…", "Opening audio output…")).color(TEXT_DIM));
            }
            if let Some(e) = &self.ctrl.device_error {
                icons::label(ui, Icon::Warning, STOP, RichText::new(e.to_string()).color(STOP));
            }
            if let Some(s) = &self.ctrl.status {
                // Coupé avant la partie droite (charge, chargement, mémoire) pour ne pas la recouvrir.
                let w = (ui.available_width() - 480.0).max(80.0);
                ui.allocate_ui(egui::vec2(w, ui.available_height()), |ui| {
                    ui.add(egui::Label::new(RichText::new(s).color(TEXT_DIM)).truncate()).on_hover_text(s);
                });
            }
            // À droite : tout est-il prêt pour un départ instantané ?
            let mem = self.ctrl.memory_status();
            let mut relocate = false;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mem_col = if mem.over_limit { STOP } else { TEXT_DIM };
                (if mem.over_limit {
                    icons::label(ui, Icon::Warning, mem_col, RichText::new(fmt_bytes(mem.bytes)).monospace().color(mem_col))
                } else {
                    ui.label(RichText::new(fmt_bytes(mem.bytes)).monospace().color(mem_col))
                })
                    .on_hover_text(if mem.over_limit {
                        format!(
                            "{} ({} {}). {}",
                            tr("Mémoire occupée par les sons décodés : au-delà du seuil d'alerte", "Memory used by decoded sounds: above the warning threshold"),
                            self.ctrl.project.preferences.memory_warn_mb,
                            tr("Mo", "MB"),
                            tr("Les longs morceaux vont mieux dans un module Playlist (seuls le morceau en cours et le suivant sont en mémoire).", "Long tracks belong in a Playlist module (only the current and next track are in memory)."),
                        )
                    } else {
                        tr("Mémoire occupée par les sons décodés", "Memory used by decoded sounds").to_string()
                    });
                if !mem.failed.is_empty() {
                    relocate = ui
                        .small_button(tr("Rechercher…", "Locate…"))
                        .on_hover_text(tr(
                            "Chercher les sons introuvables dans un dossier (et ses sous-dossiers), par nom de fichier",
                            "Look for missing sounds in a folder (and its subfolders), by file name",
                        ))
                        .clicked();
                }
                if !mem.warnings.is_empty() {
                    icons::label(ui, Icon::Warning, ACCENT, RichText::new(mem.warnings.len().to_string()).color(ACCENT))
                        .on_hover_text(format!("{} :\n{}", tr("Sons à vérifier", "Sounds to check"), mem.warnings.join("\n")));
                }
                let (dot, col, text) = if !mem.failed.is_empty() {
                    let n = mem.failed.len();
                    (Icon::Warning, STOP, if n == 1 { tr("1 son illisible", "1 unreadable sound").to_string() } else { format!("{n} {}", tr("sons illisibles", "unreadable sounds")) })
                } else if mem.ready < mem.total {
                    (Icon::Dot, ACCENT, format!("{} {}/{}", tr("Chargement", "Loading"), mem.ready, mem.total))
                } else {
                    (Icon::Dot, GO, tr("Tout est chargé", "All loaded").to_string())
                };
                let r = ui.label(RichText::new(text).color(col));
                icons::icon_only(ui, dot, col);
                let tip = if mem.failed.is_empty() {
                    format!("{} : {}/{}", tr("Jingles et cues prêts en mémoire", "Jingles and cues ready in memory"), mem.ready, mem.total)
                } else {
                    format!("{} :\n{}", tr("Introuvables ou illisibles", "Missing or unreadable"), mem.failed.join("\n"))
                };
                r.on_hover_text(tip);
                self.load_status(ui);
            });
            if relocate {
                self.dialogs.show(ui.ctx(), Pick::Relocate, Kind::Folder);
            }
        });
    }
}
