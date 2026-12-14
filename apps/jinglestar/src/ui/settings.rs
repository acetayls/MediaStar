//! Interface JingleStar : fenêtre des Préférences.

use egui::RichText;

use super::theme::*;
use crate::audio::engine::{host_names, list_devices};
use star_core::i18n::{tr, Lang};

use super::{build_version, settings_viewport, JingleStarApp};

impl JingleStarApp {
    // ------------------------------------------------------------ préférences

    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(draft) = self.settings.as_mut() else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        let mut refresh = false;
        // Fenêtre système à part : elle peut sortir de la fenêtre de JingleStar (autre écran…).
        let vp = egui::ViewportBuilder::default()
            .with_title(format!("JingleStar — {}", tr("Préférences", "Preferences")))
            .with_inner_size([520.0, 560.0])
            .with_min_inner_size([420.0, 300.0]);
        ctx.show_viewport_immediate(settings_viewport(), vp, |ui, _| {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                open = false;
            }
            egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(12)).show(ui, |ui| {
              egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.heading("Audio");
                egui::Grid::new("audio-settings").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(tr("Pilote", "Driver"));
                    let host_label = draft.audio.host.clone().unwrap_or_else(|| tr("Par défaut", "Default").into());
                    egui::ComboBox::from_id_salt("host").selected_text(host_label).width(260.0).show_ui(ui, |ui| {
                        if ui.selectable_label(draft.audio.host.is_none(), tr("Par défaut", "Default")).clicked() {
                            draft.audio.host = None;
                            refresh = true;
                        }
                        for h in &draft.hosts {
                            if ui.selectable_label(draft.audio.host.as_deref() == Some(h), h).clicked() {
                                draft.audio.host = Some(h.clone());
                                draft.audio.device = None;
                                refresh = true;
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(tr("Périphérique", "Device"));
                    let dev_label = draft.audio.device.clone().unwrap_or_else(|| tr("Sortie par défaut", "Default output").into());
                    egui::ComboBox::from_id_salt("device").selected_text(dev_label).width(260.0).show_ui(ui, |ui| {
                        if ui.selectable_label(draft.audio.device.is_none(), tr("Sortie par défaut", "Default output")).clicked() {
                            draft.audio.device = None;
                        }
                        for d in &draft.devices {
                            let label = format!("{}  ({} {}){}", d.name, d.channels, tr("canaux", "channels"), if d.is_default { " ★" } else { "" });
                            if ui.selectable_label(draft.audio.device.as_deref() == Some(&d.name), label).clicked() {
                                draft.audio.device = Some(d.name.clone());
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(tr("Taille de buffer", "Buffer size"));
                    let buf_label = draft.audio.buffer_size.map(|b| format!("{b} {}", tr("échantillons", "samples"))).unwrap_or_else(|| tr("Automatique", "Automatic").into());
                    egui::ComboBox::from_id_salt("buffer").selected_text(buf_label).width(260.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut draft.audio.buffer_size, None, tr("Automatique", "Automatic"));
                        for b in [64u32, 128, 256, 512, 1024, 2048] {
                            ui.selectable_value(&mut draft.audio.buffer_size, Some(b), format!("{b} {}", tr("échantillons", "samples")));
                        }
                    });
                    ui.end_row();
                });
                if ui.small_button(tr("Rafraîchir la liste", "Refresh list")).clicked() {
                    refresh = true;
                }
                ui.add_space(4.0);
                ui.label(RichText::new(tr(
                    "Chaque module se route vers une paire de sorties (1-2, 3-4…). \
                     Avec une carte multicanal, choisissez des paires différentes pour le multipiste.",
                    "Each module is routed to an output pair (1-2, 3-4…). \
                     With a multichannel interface, pick different pairs for multitrack playback.",
                )).small().color(TEXT_DIM));

                ui.separator();
                ui.heading(tr("Système", "System"));
                let mut lang = self.ctrl.project.preferences.language;
                ui.horizontal(|ui| {
                    ui.label(tr("Langue", "Language"));
                    ui.selectable_value(&mut lang, Lang::Fr, "Français");
                    ui.selectable_value(&mut lang, Lang::En, "English");
                });
                if lang != self.ctrl.project.preferences.language {
                    self.ctrl.set_language(lang);
                }
                let mut fall = self.ctrl.project.preferences.meter_fall;
                ui.horizontal(|ui| {
                    use crate::project::MeterFall;
                    ui.label(tr("Retombée des vumètres", "Meter fall"));
                    ui.selectable_value(&mut fall, MeterFall::Fast, tr("Rapide", "Fast"))
                        .on_hover_text(tr("30 dB/s : suit bien la musique (par défaut)", "30 dB/s: follows the music closely (default)"));
                    ui.selectable_value(&mut fall, MeterFall::Normal, tr("Normale", "Normal"))
                        .on_hover_text(tr("20 dB/s : plus posé", "20 dB/s: steadier"));
                    ui.selectable_value(&mut fall, MeterFall::Slow, tr("Lente", "Slow"))
                        .on_hover_text(tr("12 dB/s, comme les crête-mètres numériques (IEC 60268-18) : calme", "12 dB/s, like digital peak meters (IEC 60268-18): calm"));
                });
                if fall != self.ctrl.project.preferences.meter_fall {
                    self.ctrl.set_meter_fall(fall);
                }
                let mut esc = self.ctrl.project.preferences.escape_stops_playlist;
                if ui
                    .checkbox(&mut esc, tr("Échap arrête aussi les playlists", "Esc also stops playlists"))
                    .on_hover_text(tr("Sinon Échap n'arrête que les jingles", "Otherwise Esc only stops jingles"))
                    .changed()
                {
                    self.ctrl.set_escape_stops_playlist(esc);
                }
                ui.horizontal(|ui| {
                    let mut ms = self.ctrl.project.preferences.double_go_ms;
                    ui.label(tr("Anti double-GO", "Double-GO protection"));
                    if ui
                        .add(egui::DragValue::new(&mut ms).range(0..=2000).speed(10).suffix(" ms"))
                        .on_hover_text(tr(
                            "Un second clic sur le même jingle dans ce délai est ignoré (0 = désactivé)",
                            "A second click on the same jingle within this delay is ignored (0 = off)",
                        ))
                        .changed()
                    {
                        self.ctrl.set_double_go_ms(ms);
                    }
                });
                star_ui::show_mode::resume_checkbox(ui, &mut self.show_file);
                let mut ps = self.ctrl.project.preferences.prevent_sleep;
                if ui.checkbox(&mut ps, tr("Empêcher la mise en veille pendant la lecture", "Prevent sleep during playback")).changed() {
                    self.ctrl.set_prevent_sleep(ps);
                }
                ui.horizontal(|ui| {
                    let mut mb = self.ctrl.project.preferences.memory_warn_mb;
                    ui.label(tr("Alerte mémoire au-delà de", "Memory warning above"));
                    if ui
                        .add(egui::DragValue::new(&mut mb).range(0..=64_000).speed(50).suffix(tr(" Mo", " MB")))
                        .on_hover_text(tr(
                            "La mémoire des sons décodés passe en rouge au-delà de ce seuil (0 = jamais)",
                            "Decoded sound memory turns red above this threshold (0 = never)",
                        ))
                        .changed()
                    {
                        self.ctrl.set_memory_warn_mb(mb);
                    }
                });

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(tr("Appliquer", "Apply")).on_hover_text(tr("Applique les réglages et ferme la fenêtre", "Applies the settings and closes the window")).clicked() {
                        apply = true;
                        close = true;
                    }
                    if ui.button(tr("Fermer", "Close")).clicked() {
                        close = true;
                    }

                });
                // Version de build, pour savoir quelle mise à jour est installée.
                let v = build_version();
                if ui
                    .add(egui::Label::new(RichText::new(&v).monospace().size(10.0).color(TEXT_DIM)).sense(egui::Sense::click()))
                    .on_hover_text(tr("Version de build (clic pour copier)", "Build version (click to copy)"))
                    .clicked()
                {
                    ui.ctx().copy_text(v);
                }
              });
            });
        });
        if refresh {
            draft.devices = list_devices(draft.audio.host.as_deref());
            draft.hosts = host_names();
        }
        if apply {
            // Ne rouvre le périphérique (et n'interrompt la lecture) que si l'audio a changé,
            // ou si la sortie ne marche pas (perdue, en erreur, ou sortie de secours).
            let a = draft.audio.clone();
            let broken = self.ctrl.device.is_none()
                || self.ctrl.device_lost
                || self.ctrl.device_error.is_some()
                || self
                    .ctrl
                    .device
                    .as_ref()
                    .is_some_and(|d| d.wanted_missing.is_some());
            if a != self.ctrl.project.audio || broken {
                self.ctrl.set_audio_settings(a);
            }
        }
        if !open || close {
            self.settings = None;
        }
    }
}
