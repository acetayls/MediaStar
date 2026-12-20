//! Interface CueStar : messages OSC reçus et fenêtre des Télécommandes.

use egui::RichText;
use star_core::i18n::tr;
use star_ui::theme::*;

use super::{osc_viewport, CueStarApp};
use super::{preview, remote_view};

impl CueStarApp {
    /// Messages OSC reçus depuis la dernière image.
    pub(super) fn poll_osc(&mut self) {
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
                let on = if m.args.is_empty() {
                    !self.out.state.blackout
                } else {
                    m.flag()
                };
                self.out.set_blackout(on);
            } else if path == "show" {
                // Mode Show : 1 l'active, 0 le quitte (sans confirmation : la télécommande est un
                // geste voulu), sans valeur il bascule.
                let on = if m.args.is_empty() {
                    !star_core::show::is_on()
                } else {
                    m.flag()
                };
                if on != star_core::show::is_on() {
                    star_core::show::set(on);
                    star_core::log::write(&format!(
                        "Mode Show {} (OSC)",
                        if on { "activé" } else { "quitté" }
                    ));
                }
            } else if path == "output/drops/reset" {
                self.out.reset_drops();
            } else if path == "ndi/on" {
                // Sortie NDI : 1 l'allume, 0 la coupe, sans valeur elle bascule (comme la case des
                // Préférences). Refusée quand la sortie a déjà dit que la bibliothèque manque.
                let on = if m.args.is_empty() {
                    !self.prefs.ndi.enabled
                } else {
                    m.flag()
                };
                let missing = matches!(&self.out.state.ndi, crate::protocol::NdiState::Missing { detail } if detail.starts_with(crate::output::ndi::NOT_FOUND));
                if on && missing {
                    star_core::log::warn("OSC ndi/on : bibliothèque NDI introuvable, sortie NDI non allumée (installer NDI Tools puis relancer CueStar)");
                } else if on != self.prefs.ndi.enabled {
                    self.prefs.ndi.enabled = on;
                    self.prefs.save();
                    self.out.send(self.prefs.ndi.command());
                }
            } else if path.starts_with("timer/") || path.starts_with("layer/") || path.starts_with("dmx/") {
                crate::ext::osc(&path, &m, &mut self.out);
            } else if let Some(cmd) = path
                .strip_prefix("cuelist/")
                .or_else(|| path.strip_prefix("lecteur/"))
            {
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
            let (slide_next, slide_next_in) = self.diaporama.osc_next(&self.out);
            let st = &self.out.state;
            let media = st
                .current
                .as_deref()
                .or(st.slide.as_ref().map(|s| s.2.as_str()))
                .unwrap_or("");
            let snap = crate::osc::Snapshot {
                media: preview::file_name(media),
                paused: st.paused,
                time: st.time,
                duration: st.duration,
                lecteur: crate::osc::LecteurState {
                    items: self.cuelist.osc_state().cues,
                    playing: 0,
                    shuffle: false,
                    looping: self.cuelist.looping(),
                },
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
                presentation_next: self.presentation.osc_next(&self.out),
                slide_next,
                slide_next_in,
                ndi_on: self.prefs.ndi.enabled,
                show: star_core::show::is_on(),
                ndi_receivers: match &st.ndi {
                    crate::protocol::NdiState::On { connections, .. } => (*connections).max(0),
                    _ => 0,
                },
            };
            self.osc.publish(snap);
        }
    }

    /// Fenêtre flottante « Télécommandes » (OSC, MIDI, consoles…).
    pub(super) fn osc_window(&mut self, ctx: &egui::Context) {
        if !self.osc_open {
            return;
        }
        let vp = egui::ViewportBuilder::default()
            .with_title(tr("CueStar — Télécommandes", "CueStar — Remotes"))
            .with_inner_size([680.0, 560.0]);
        let vp = star_ui::floating::placed(ctx, "telecommandes", vp);
        let mut close = false;
        let mut apply = false;
        ctx.show_viewport_immediate(osc_viewport(), vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "telecommandes");
            close = ui.ctx().input(|i| i.viewport().close_requested());
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG).inner_margin(12))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for tab in remote_view::Tab::ALL {
                            if ui
                                .selectable_value(&mut self.remote_tab, tab, tab.label())
                                .clicked()
                                && tab == remote_view::Tab::Midi
                            {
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
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| match self.remote_tab {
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
                    egui::Grid::new("osc")
                        .num_columns(2)
                        .spacing([16.0, 10.0])
                        .show(ui, |ui| {
                            ui.label(tr("Commande OSC", "OSC control"));
                            ui.checkbox(&mut d.enabled, tr("Activer", "Enable"));
                            ui.end_row();
                            ui.label(tr("Accès", "Access"));
                            ui.horizontal(|ui| {
                                ui.radio_value(
                                    &mut d.network,
                                    false,
                                    tr("Local (ce PC)", "Local (this PC)"),
                                );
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
                                ui.checkbox(
                                    &mut d.oscquery,
                                    tr(
                                        "Décrire les adresses et l'état (HTTP)",
                                        "Describe addresses and state (HTTP)",
                                    ),
                                );
                                ui.add_enabled(
                                    d.oscquery,
                                    egui::DragValue::new(&mut d.oscquery_port).range(1024..=65535),
                                );
                            });
                            ui.end_row();
                            ui.label(tr("Découverte", "Discovery"));
                            ui.add_enabled(
                                d.oscquery,
                                egui::Checkbox::new(
                                    &mut d.zeroconf,
                                    tr(
                                        "Annoncer sur le réseau (mDNS / Bonjour)",
                                        "Advertise on the network (mDNS / Bonjour)",
                                    ),
                                ),
                            );
                            ui.end_row();
                            ui.label(tr("Nom annoncé", "Advertised name"));
                            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(160.0));
                            ui.end_row();
                        });
                    let changed = *d != self.osc.settings;
                    ui.horizontal(|ui| {
                        let b = egui::Button::new(
                            RichText::new(tr("Appliquer", "Apply")).color(if changed {
                                PLAYING_INK
                            } else {
                                TEXT_DIM
                            }),
                        )
                        .fill(if changed { ACCENT } else { PANEL_HI });
                        apply = ui.add_enabled(changed, b).clicked();
                        if self.osc.server.is_none() {
                            ui.label(RichText::new(tr("Désactivée", "Disabled")).color(TEXT_DIM));
                        }
                    });
                    if let Some(server) = &self.osc.server {
                        let ip = if self.osc.settings.network {
                            star_remote::osc::local_ip()
                                .map(|ip| ip.to_string())
                                .unwrap_or_else(|| "127.0.0.1".into())
                        } else {
                            "127.0.0.1".into()
                        };
                        if let Some(port) = server.udp_port {
                            ui.label(
                                RichText::new(format!(
                                    "● {} {ip}:{port}  ·  {}/…",
                                    tr("À l'écoute sur", "Listening on"),
                                    server.prefix
                                ))
                                .color(GO),
                            );
                        }
                        if let Some(port) = server.http_port {
                            ui.label(
                                RichText::new(format!("OSCQuery : http://{ip}:{port}/"))
                                    .small()
                                    .color(GO),
                            );
                        }
                        for e in &server.startup_errors {
                            ui.label(RichText::new(e).color(STOP));
                        }
                    }
                    if let Some(l) = &self.osc_last {
                        ui.label(
                            RichText::new(format!(
                                "{} : {l}",
                                tr("Dernier message", "Last message")
                            ))
                            .monospace()
                            .color(TEXT_DIM),
                        );
                    }
                });
        });
        if apply {
            self.osc_draft.save();
            let ctx2 = ctx.clone();
            // L'ancien serveur s'arrête avant que le nouveau prenne le port (remplacé par un serveur
            // coupé : celui par défaut prendrait le port 9000 et le réseau entre-temps).
            let off = crate::osc::OscSettings {
                enabled: false,
                ..Default::default()
            };
            self.osc = crate::osc::OscServer::start(&off, std::sync::Arc::new(|| {}));
            std::thread::sleep(std::time::Duration::from_millis(300));
            self.osc = crate::osc::OscServer::start(
                &self.osc_draft,
                std::sync::Arc::new(move || ctx2.request_repaint()),
            );
        }
        if close {
            self.osc_open = false;
        }
    }
}
