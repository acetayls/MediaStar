//! Fenêtre du serveur OldStar (egui, charte des applis Star) : adresse à taper et QR code,
//! état de la console et des appareils, journal, réglages de base. Le serveur et les clients
//! tournent dans leurs threads ; fermer la fenêtre arrête OldStar.

use egui::{Color32, RichText};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use crate::config::{Config, ConsoleKind, WirelessKind, WirelessRx, YAMAHA_MODELS};
use crate::hotspot;
use crate::hub::Hub;
use crate::journal::{self, Level};
use star_core::i18n::{set_lang, tr, Lang};
use star_ui::icons::Icon;
use star_ui::{app_bar, theme};

const AIDE_FR: &str = include_str!("../docs/aide.md");
const HELP_EN: &str = include_str!("../docs/help.md");

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Connexion,
    Micros,
    Journal,
}

pub struct OldStarUi {
    hub: Arc<Hub>,
    port: u16,
    /// Le port n'a pas pu être ouvert : message à afficher.
    server_error: Option<String>,
    addrs: Vec<(String, std::net::Ipv4Addr)>,
    selected: usize,
    /// QR codes déjà dessinés (adresse de la page, Wi-Fi du point d'accès), par texte.
    qr: Vec<(String, egui::TextureHandle)>,
    tab: Tab,
    /// Fenêtre flottante des paramètres (bouton engrenage, comme dans CueStar).
    settings_open: bool,
    /// Réglages en cours de modification (onglet Paramètres).
    edit: Config,
    saved_note: String,
    /// Fenêtre d'aide (manuel de docs/, version dans le titre et en haut à droite).
    help: star_ui::help::HelpWindow,
}

impl OldStarUi {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        hub: Arc<Hub>,
        port: u16,
        server_error: Option<String>,
    ) -> Self {
        theme::apply(&cc.egui_ctx);
        let edit = hub.cfg();
        Self {
            hub,
            port,
            server_error,
            addrs: crate::server::addresses(),
            selected: 0,
            qr: Vec::new(),
            tab: Tab::Connexion,
            settings_open: false,
            edit,
            saved_note: String::new(),
            help: star_ui::help::HelpWindow::new(AIDE_FR, HELP_EN)
                .app("OldStar")
                .version(crate::VERSION)
                .image(
                    "oldstar-installation",
                    include_bytes!("../../../docs/schemas/oldstar-installation.png"),
                )
                .image(
                    "oldstar-installation-en",
                    include_bytes!("../../../docs/schemas/oldstar-installation-en.png"),
                ),
        }
    }

    fn url(&self) -> String {
        match self.addrs.get(self.selected) {
            Some((_, ip)) => format!("http://{ip}:{}/", self.port),
            None => format!("http://localhost:{}/", self.port),
        }
    }

    /// QR code d'un texte, en texture (gardée tant que le texte ne change pas).
    fn qr_texture(&mut self, ctx: &egui::Context, text: &str) -> Option<egui::TextureHandle> {
        if let Some((_, t)) = self.qr.iter().find(|(u, _)| u == text) {
            return Some(t.clone());
        }
        let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
        let n = code.width();
        let colors = code.to_colors();
        let quiet = 4;
        let scale = 8;
        let side = (n + 2 * quiet) * scale;
        let mut img = egui::ColorImage::new([side, side], vec![Color32::WHITE; side * side]);
        for y in 0..n {
            for x in 0..n {
                if colors[y * n + x] == qrcode::Color::Dark {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            img.pixels
                                [((y + quiet) * scale + dy) * side + (x + quiet) * scale + dx] =
                                Color32::BLACK;
                        }
                    }
                }
            }
        }
        let tex = ctx.load_texture("qr", img, egui::TextureOptions::NEAREST);
        // Quelques QR gardés au plus (adresse de la page, Wi-Fi).
        if self.qr.len() >= 4 {
            let _ = self.qr.remove(0);
        }
        self.qr.push((text.to_string(), tex.clone()));
        Some(tex)
    }

    fn connexion(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = &self.server_error {
            ui.label(
                RichText::new(format!(
                    "{} {e}",
                    tr(
                        "La page ne peut pas être servie :",
                        "The page cannot be served:"
                    )
                ))
                .color(theme::STOP)
                .strong(),
            );
            ui.label(tr(
                "Changez le port dans Paramètres, puis relancez OldStar.",
                "Change the port in Settings, then restart OldStar.",
            ));
            ui.separator();
        }
        let url = self.url();
        let tex = self.qr_texture(ui.ctx(), &url);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(tr("Sur la tablette, ouvrez :", "On the tablet, open:"))
                        .color(theme::TEXT_DIM),
                );
                ui.label(RichText::new(&url).size(28.0).strong().color(theme::ACCENT));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Copier l'adresse", "Copy address")).clicked() {
                        ui.ctx().copy_text(url.clone());
                    }
                    if ui
                        .button(tr("Ouvrir la page sur ce PC", "Open the page on this PC"))
                        .clicked()
                    {
                        open_url(&format!("http://localhost:{}/", self.port));
                    }
                });
                ui.add_space(10.0);
                if self.addrs.len() > 1 {
                    ui.label(
                        RichText::new(tr("Carte réseau :", "Network adapter:"))
                            .color(theme::TEXT_DIM),
                    );
                    for (i, (name, ip)) in self.addrs.clone().iter().enumerate() {
                        ui.radio_value(&mut self.selected, i, format!("{ip}   ({name})"));
                    }
                } else if self.addrs.is_empty() {
                    ui.label(
                        RichText::new(tr(
                            "Aucune adresse réseau : le PC est-il branché au réseau ?",
                            "No network address: is the PC connected to the network?",
                        ))
                        .color(theme::STOP),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            tr("Carte réseau :", "Network adapter:"),
                            self.addrs[0].0
                        ))
                        .color(theme::TEXT_DIM),
                    );
                }
                if ui
                    .small_button(tr("Actualiser les adresses", "Refresh addresses"))
                    .clicked()
                {
                    self.addrs = crate::server::addresses();
                    self.selected = self.selected.min(self.addrs.len().saturating_sub(1));
                }
                ui.add_space(14.0);
                self.status(ui);
            });
            if let Some(tex) = tex {
                ui.add_space(16.0);
                ui.add(
                    egui::Image::new(&tex)
                        .fit_to_exact_size(egui::vec2(240.0, 240.0))
                        .corner_radius(6.0),
                );
            }
        });
        ui.add_space(12.0);
        ui.separator();
        self.hotspot(ui);
    }

    /// Point d'accès Wi-Fi du PC : état, Démarrer / Arrêter, QR code pour rejoindre le réseau.
    fn hotspot(&mut self, ui: &mut egui::Ui) {
        let cfg = self.hub.cfg().hotspot;
        ui.label(
            RichText::new(tr(
                "Point d'accès Wi-Fi de ce PC",
                "Wi-Fi hotspot from this PC",
            ))
            .strong(),
        );
        if hotspot::support() == hotspot::Support::Settings {
            ui.label(RichText::new(tr(
                "macOS ne laisse pas une appli créer un point d'accès. Réglages > Partage > Partage Internet le fait (il faut une autre connexion à partager, Ethernet par exemple).",
                "macOS does not let an app create a hotspot. Settings > Sharing > Internet Sharing does it (it needs another connection to share, Ethernet for example).",
            )).color(theme::TEXT_DIM));
            if ui
                .button(tr(
                    "Ouvrir les réglages de partage",
                    "Open Sharing settings",
                ))
                .clicked()
            {
                hotspot::open_settings();
            }
            return;
        }
        // État relu toutes les 10 s quand l'onglet est affiché.
        hotspot::refresh(10);
        let st = hotspot::status();
        let busy = hotspot::busy();
        let mut addrs_changed = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let (dot, text) = match st.state {
                    hotspot::State::On => (theme::GO, format!("{} « {} »", tr("Actif :", "On:"), cfg.ssid)),
                    hotspot::State::Starting => (theme::ACCENT, tr("Démarrage…", "Starting…").to_string()),
                    hotspot::State::Stopping => (theme::ACCENT, tr("Arrêt…", "Stopping…").to_string()),
                    hotspot::State::Off => (theme::TEXT_DIM, tr("Arrêté", "Off").to_string()),
                    hotspot::State::Unknown => (theme::TEXT_DIM, tr("État inconnu", "Unknown state").to_string()),
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("●").color(dot));
                    ui.label(text);
                    if let Some(n) = st.clients.filter(|_| st.state == hotspot::State::On) {
                        ui.label(RichText::new(format!("· {n} {}", tr("appareil(s)", "device(s)"))).color(theme::TEXT_DIM));
                    }
                });
                if !st.ip.is_empty() {
                    ui.label(RichText::new(format!("{} {}", tr("Adresse du PC sur ce réseau :", "PC address on this network:"), st.ip)).color(theme::TEXT_DIM));
                }
                if !st.error.is_empty() {
                    ui.label(RichText::new(&st.error).color(theme::STOP));
                }
                ui.horizontal(|ui| {
                    let on = matches!(st.state, hotspot::State::On | hotspot::State::Starting);
                    if !on && ui.add_enabled(!busy, egui::Button::new(tr("Démarrer le point d'accès", "Start hotspot"))).clicked() {
                        hotspot::start(cfg.clone());
                    }
                    if on && ui.add_enabled(!busy, egui::Button::new(tr("Arrêter", "Stop"))).clicked() {
                        hotspot::stop();
                    }
                    if ui.small_button(tr("Réglages du système", "System settings")).clicked() {
                        hotspot::open_settings();
                    }
                });
                ui.label(RichText::new(format!("{} {}   {} {}", tr("Réseau :", "Network:"), cfg.ssid, tr("Mot de passe :", "Password:"), cfg.password)).color(theme::TEXT_DIM));
                ui.label(RichText::new(if cfg!(windows) {
                    tr("Windows partage une connexion existante (Ethernet ou Wi-Fi), même sans Internet. Nom et mot de passe dans Paramètres (engrenage).", "Windows shares an existing connection (Ethernet or Wi-Fi), even without Internet. Name and password in Settings (gear).")
                } else {
                    tr("NetworkManager crée le réseau ; la carte Wi-Fi quitte en général son réseau actuel. Nom et mot de passe dans Paramètres (engrenage).", "NetworkManager creates the network; the Wi-Fi card usually leaves its current network. Name and password in Settings (gear).")
                }).color(theme::TEXT_DIM).small());
                // Nouvelle adresse du PC sur le point d'accès : choisie pour l'URL et le QR.
                if st.state == hotspot::State::On && !st.ip.is_empty() && !self.addrs.iter().any(|(_, ip)| ip.to_string() == st.ip) {
                    addrs_changed = true;
                }
            });
            if st.state == hotspot::State::On {
                if let Some(tex) = self.qr_texture(ui.ctx(), &hotspot::wifi_qr_text(&cfg.ssid, &cfg.password)) {
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(140.0, 140.0)).corner_radius(6.0));
                        ui.label(RichText::new(tr("Rejoindre ce Wi-Fi", "Join this Wi-Fi")).color(theme::TEXT_DIM).small());
                    });
                }
            }
        });
        if addrs_changed {
            self.addrs = crate::server::addresses();
            if let Some(i) = self
                .addrs
                .iter()
                .position(|(_, ip)| ip.to_string() == st.ip)
            {
                self.selected = i;
            }
        }
    }

    fn status(&self, ui: &mut egui::Ui) {
        let cfg = self.hub.cfg();
        let st = self.hub.yamaha_status();
        let kind = cfg.console.label();
        let (dot, text) = if cfg.console == ConsoleKind::None {
            (
                theme::TEXT_DIM,
                tr(
                    "Aucune console : onglets Applis et Fenêtres seulement",
                    "No console: Apps and Windows tabs only",
                )
                .to_string(),
            )
        } else if st.connected {
            (
                theme::GO,
                format!(
                    "{kind} {}{}",
                    tr("connectée", "connected"),
                    if st.model.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", st.model)
                    }
                ),
            )
        } else {
            (
                theme::STOP,
                format!(
                    "{kind} {}{}",
                    tr("hors ligne", "offline"),
                    if st.error.is_empty() {
                        String::new()
                    } else {
                        format!(" : {}", st.error)
                    }
                ),
            )
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("●").color(dot));
            ui.label(text);
        });
        let n = self.hub.ws_clients.load(Ordering::Relaxed) + self.hub.poll_count();
        ui.horizontal(|ui| {
            ui.label(RichText::new("●").color(if n > 0 { theme::GO } else { theme::TEXT_DIM }));
            ui.label(match n {
                0 => tr("Aucun appareil connecté", "No device connected").to_string(),
                1 => tr("1 appareil connecté", "1 device connected").to_string(),
                n => format!("{n} {}", tr("appareils connectés", "devices connected")),
            });
        });
        // Micros HF : voies reçues et alertes.
        let mics = self.hub.mics();
        if !mics.is_empty() {
            let online = mics.iter().filter(|m| m.online).count();
            let alerts: Vec<String> = mics
                .iter()
                .filter(|m| {
                    m.online
                        && m.tx
                        && m.warn.iter().any(|w| {
                            matches!(*w, "low_bat" | "low_rf" | "interference" | "encryption")
                        })
                })
                .map(|m| m.name.clone())
                .collect();
            ui.horizontal(|ui| {
                let color = if online < mics.len() || !alerts.is_empty() {
                    theme::STOP
                } else {
                    theme::GO
                };
                ui.label(RichText::new("●").color(color));
                let mut t = format!(
                    "{} : {online}/{} {}",
                    tr("Micros HF", "Wireless mics"),
                    mics.len(),
                    tr("en ligne", "online")
                );
                if !alerts.is_empty() {
                    t.push_str(&format!(
                        " · {} {}",
                        tr("alerte :", "alert:"),
                        alerts.join(", ")
                    ));
                }
                ui.label(t);
            });
        }
    }

    /// Onglet « Micros HF » : un bloc par récepteur réglé (même s'il n'a jamais répondu), avec
    /// l'état de la liaison, puis une ligne par voie reçue.
    fn micros(&mut self, ui: &mut egui::Ui) {
        let cfg = self.hub.cfg();
        let mics = self.hub.mics();
        if cfg.wireless.is_empty() {
            ui.add_space(8.0);
            ui.label(tr(
                "Aucun récepteur : ajoutez-en dans Paramètres (engrenage) > Micros HF, avec la marque et l'adresse IP.",
                "No receiver: add one in Settings (gear) > Wireless mics, with the brand and IP address.",
            ));
            return;
        }
        let mut color_change: Option<(usize, u32, String)> = None;
        let mut move_req: Option<(usize, isize)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, rx) in cfg.wireless.iter().enumerate() {
                    let st = self.hub.rx_status(i);
                    let (dot, text) = if !rx.enabled || rx.host.trim().is_empty() {
                        (theme::TEXT_DIM, tr("désactivé", "disabled").to_string())
                    } else {
                        match &st {
                            Some(s) => {
                                let age = s.since.elapsed().as_secs();
                                let ago = if age < 60 {
                                    format!("{age} s")
                                } else {
                                    format!("{} min", age / 60)
                                };
                                (
                                    if s.online { theme::GO } else { theme::STOP },
                                    format!("{} · {} {ago}", s.detail, tr("depuis", "for")),
                                )
                            }
                            None => (theme::TEXT_DIM, tr("démarrage…", "starting…").to_string()),
                        }
                    };
                    ui.group(|ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("●").color(dot));
                            ui.label(
                                RichText::new(format!(
                                    "{}  {}:{}",
                                    rx.kind.label(),
                                    rx.host.trim(),
                                    rx.port()
                                ))
                                .strong(),
                            );
                            // Ordre des récepteurs (celui de la tablette aussi).
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(
                                            i + 1 < cfg.wireless.len(),
                                            egui::Button::new("▼").small(),
                                        )
                                        .on_hover_text(tr(
                                            "Descendre ce récepteur",
                                            "Move this receiver down",
                                        ))
                                        .clicked()
                                    {
                                        move_req = Some((i, 1));
                                    }
                                    if ui
                                        .add_enabled(i > 0, egui::Button::new("▲").small())
                                        .on_hover_text(tr(
                                            "Monter ce récepteur",
                                            "Move this receiver up",
                                        ))
                                        .clicked()
                                    {
                                        move_req = Some((i, -1));
                                    }
                                },
                            );
                        });
                        ui.label(RichText::new(text).color(dot));
                        let mine: Vec<_> = mics.iter().filter(|m| m.rx == i).collect();
                        if mine.is_empty() {
                            if rx.enabled && !rx.host.trim().is_empty() {
                                ui.label(
                                    RichText::new(tr(
                                        "Aucune voie reçue pour l'instant.",
                                        "No channel received yet.",
                                    ))
                                    .color(theme::TEXT_DIM)
                                    .small(),
                                );
                            }
                            return;
                        }
                        egui::Grid::new(("micros_grid", i))
                            .num_columns(8)
                            .spacing([14.0, 4.0])
                            .striped(true)
                            .show(ui, |ui| {
                                for h in [
                                    tr("Voie", "Ch"),
                                    tr("Nom", "Name"),
                                    tr("Fréq. (MHz)", "Freq. (MHz)"),
                                    tr("Pile", "Battery"),
                                    "RF A / B",
                                    "Audio",
                                    tr("Alertes", "Alerts"),
                                    tr("Couleur", "Colour"),
                                ] {
                                    ui.label(RichText::new(h).color(theme::TEXT_DIM).small());
                                }
                                ui.end_row();
                                for m in mine {
                                    let active = m.online && m.tx;
                                    let col = if !m.online {
                                        theme::STOP
                                    } else if !m.tx {
                                        theme::TEXT_DIM
                                    } else {
                                        theme::TEXT
                                    };
                                    ui.label(RichText::new(m.ch.to_string()).color(col));
                                    let mut name = RichText::new(if m.name.is_empty() {
                                        "—"
                                    } else {
                                        &m.name
                                    })
                                    .color(col);
                                    if let Some([r, g, b]) = crate::config::parse_hex(&m.bg) {
                                        let light = (u32::from(r) * 299
                                            + u32::from(g) * 587
                                            + u32::from(b) * 114)
                                            / 1000
                                            > 140;
                                        name = name
                                            .background_color(Color32::from_rgb(r, g, b))
                                            .color(if light {
                                                Color32::BLACK
                                            } else {
                                                Color32::WHITE
                                            });
                                    }
                                    ui.label(name);
                                    ui.label(
                                        RichText::new(if m.freq > 0 {
                                            format!("{:.3}", m.freq as f64 / 1000.0)
                                        } else {
                                            "—".into()
                                        })
                                        .color(col),
                                    );
                                    let bat = match (m.bat, m.mins) {
                                        (Some(b), Some(mn)) => {
                                            format!("{b} % · {}h{:02}", mn / 60, mn % 60)
                                        }
                                        (Some(b), None) => format!("{b} %"),
                                        _ => m.bars.map_or("—".into(), |b| format!("{b}/5")),
                                    };
                                    ui.label(RichText::new(bat).color(col));
                                    let rf = |pct: u8, dbm: Option<i32>| {
                                        dbm.map_or(format!("{pct} %"), |d| format!("{d} dBm"))
                                    };
                                    ui.label(
                                        RichText::new(if active {
                                            format!(
                                                "{} / {}",
                                                rf(m.rf_a, m.dbm_a),
                                                rf(m.rf_b, m.dbm_b)
                                            )
                                        } else {
                                            "—".into()
                                        })
                                        .color(col),
                                    );
                                    ui.label(
                                        RichText::new(if active {
                                            format!(
                                                "{} %{}",
                                                m.af,
                                                if m.mute { " MUTE" } else { "" }
                                            )
                                        } else {
                                            "—".into()
                                        })
                                        .color(col),
                                    );
                                    let alerts = if !m.online {
                                        tr("hors ligne", "offline").to_string()
                                    } else if !m.tx {
                                        tr("émetteur éteint", "transmitter off").to_string()
                                    } else if m.warn.is_empty() {
                                        String::new()
                                    } else {
                                        m.warn.join(", ")
                                    };
                                    ui.label(RichText::new(alerts).color(
                                        if m.warn.is_empty() && m.online {
                                            col
                                        } else {
                                            theme::ACCENT
                                        },
                                    ));
                                    // Couleur de fond de la carte de ce micro sur la tablette.
                                    ui.horizontal(|ui| match crate::config::parse_hex(&m.bg) {
                                        Some(mut rgb) => {
                                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                color_change =
                                                    Some((i, m.ch, crate::config::to_hex(rgb)));
                                            }
                                            if ui
                                                .small_button("✕")
                                                .on_hover_text(tr(
                                                    "Retirer la couleur",
                                                    "Remove the colour",
                                                ))
                                                .clicked()
                                            {
                                                color_change = Some((i, m.ch, String::new()));
                                            }
                                        }
                                        None => {
                                            if ui
                                                .small_button("+")
                                                .on_hover_text(tr(
                                                    "Choisir une couleur pour cette voie",
                                                    "Pick a colour for this channel",
                                                ))
                                                .clicked()
                                            {
                                                color_change = Some((
                                                    i,
                                                    m.ch,
                                                    crate::config::to_hex([70, 100, 160]),
                                                ));
                                            }
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
                }
            });
        if let Some((i, delta)) = move_req {
            match self.hub.move_receiver(i, delta) {
                Ok(()) => {
                    // La fenêtre des Paramètres repart de la nouvelle liste.
                    self.edit.wireless = self.hub.cfg().wireless;
                }
                Err(e) => journal::error(&format!("Ordre des récepteurs non enregistré : {e}")),
            }
        }
        if let Some((rx, ch, hex)) = color_change {
            if let Err(e) = self.hub.set_mic_color(rx, ch, &hex) {
                journal::error(&format!("Couleur du micro non enregistrée : {e}"));
            }
        }
    }

    fn journal(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(tr("Copier", "Copy")).clicked() {
                ui.ctx().copy_text(journal::text());
            }
            if ui.button(tr("Effacer", "Clear")).clicked() {
                journal::clear();
            }
            if let Some(p) = star_core::log::log_path() {
                ui.label(
                    RichText::new(format!("{} {}", tr("Fichier :", "File:"), p.display()))
                        .color(theme::TEXT_DIM)
                        .small(),
                );
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for l in journal::lines() {
                    let color = match l.level {
                        Level::Info => theme::TEXT,
                        Level::Warn => theme::ACCENT,
                        Level::Error => theme::STOP,
                        Level::Detail => theme::TEXT_DIM,
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&l.time).monospace().color(theme::TEXT_DIM));
                        ui.label(RichText::new(&l.text).color(color));
                    });
                }
            });
    }

    fn parametres(&mut self, ui: &mut egui::Ui) {
        let e = &mut self.edit;
        egui::Grid::new("params")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label(tr("Langue", "Language"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut e.language, Lang::En, "English");
                    ui.selectable_value(&mut e.language, Lang::Fr, "Français");
                });
                ui.end_row();
                ui.label(tr("Port de la page", "Page port"));
                ui.add(egui::DragValue::new(&mut e.http_port).range(1..=65535));
                ui.end_row();
                ui.label("Console");
                egui::ComboBox::from_id_salt("console")
                    .selected_text(e.console.label())
                    .show_ui(ui, |ui| {
                        for k in [ConsoleKind::None, ConsoleKind::Yamaha, ConsoleKind::M32] {
                            ui.selectable_value(&mut e.console, k, k.label());
                        }
                    });
                ui.end_row();
                match e.console {
                    ConsoleKind::None => {}
                    ConsoleKind::Yamaha => {
                        ui.label(tr("Adresse IP de la console", "Console IP address"));
                        ui.text_edit_singleline(&mut e.yamaha.host);
                        ui.end_row();
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut e.yamaha.port).range(1..=65535));
                        ui.end_row();
                        ui.label(tr("Modèle", "Model"));
                        let shown = match e.yamaha.model.as_str() {
                            "auto" => tr("Détecté", "Detected").to_string(),
                            "custom" => tr("Personnalisé", "Custom").to_string(),
                            m => m.to_string(),
                        };
                        egui::ComboBox::from_id_salt("ymodel")
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut e.yamaha.model,
                                    "auto".to_string(),
                                    tr("Détecté", "Detected"),
                                );
                                for &(name, ch, mx) in YAMAHA_MODELS {
                                    if ui
                                        .selectable_label(
                                            e.yamaha.model == name,
                                            format!(
                                                "{name}  ({ch} {}, {mx} mix)",
                                                tr("voies", "channels")
                                            ),
                                        )
                                        .clicked()
                                    {
                                        e.yamaha.model = name.to_string();
                                        e.yamaha.channels = ch;
                                        e.yamaha.mixes = mx;
                                    }
                                }
                                ui.selectable_value(
                                    &mut e.yamaha.model,
                                    "custom".to_string(),
                                    tr("Personnalisé", "Custom"),
                                );
                            });
                        ui.end_row();
                        ui.label(tr("Voies et mix", "Channels and mixes"));
                        ui.horizontal(|ui| {
                            let custom = e.yamaha.model == "custom";
                            ui.add_enabled(
                                custom,
                                egui::DragValue::new(&mut e.yamaha.channels).range(1..=288),
                            );
                            ui.label(tr("voies", "channels"));
                            ui.add_enabled(
                                custom,
                                egui::DragValue::new(&mut e.yamaha.mixes).range(0..=72),
                            );
                            ui.label("mix");
                            if e.yamaha.model == "auto" {
                                ui.label(
                                    RichText::new(tr(
                                        "(pris du modèle annoncé par la console)",
                                        "(taken from the model the console reports)",
                                    ))
                                    .color(theme::TEXT_DIM)
                                    .small(),
                                );
                            }
                        });
                        ui.end_row();
                    }
                    ConsoleKind::M32 => {
                        ui.label(tr("Adresse IP de la console", "Console IP address"));
                        ui.text_edit_singleline(&mut e.m32.host);
                        ui.end_row();
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut e.m32.port).range(1..=65535));
                        ui.end_row();
                    }
                }
                ui.label(tr("Fenêtres du PC", "PC windows"));
                ui.checkbox(
                    &mut e.free_windows,
                    tr(
                        "La page peut afficher n'importe quelle fenêtre ouverte",
                        "The page may show any open window",
                    ),
                );
                ui.end_row();
                ui.label("Companion");
                ui.checkbox(
                    &mut e.companion.show,
                    tr(
                        "Onglet Companion sur la page (son émulateur)",
                        "Companion tab on the page (its emulator)",
                    ),
                );
                ui.end_row();
                if e.companion.show {
                    ui.label(tr("Adresse de Companion", "Companion address"));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut e.companion.host)
                                .hint_text(tr("ce PC", "this PC"))
                                .desired_width(160.0),
                        );
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut e.companion.port).range(1..=65535));
                    });
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        // Récepteurs de micros HF (onglet Micros de la tablette).
        ui.label(RichText::new(tr("Micros HF", "Wireless mics")).strong());
        let mut remove = None;
        egui::Grid::new("wireless")
            .num_columns(5)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                for (i, rx) in e.wireless.iter_mut().enumerate() {
                    ui.checkbox(&mut rx.enabled, "");
                    egui::ComboBox::from_id_salt(("wkind", i))
                        .selected_text(rx.kind.label())
                        .show_ui(ui, |ui| {
                            for k in [WirelessKind::Sennheiser, WirelessKind::Shure] {
                                ui.selectable_value(&mut rx.kind, k, k.label());
                            }
                        });
                    ui.add(
                        egui::TextEdit::singleline(&mut rx.host)
                            .hint_text(tr("adresse IP", "IP address"))
                            .desired_width(210.0),
                    );
                    ui.add(
                        egui::DragValue::new(&mut rx.port)
                            .range(0..=65535)
                            .custom_formatter(|v, _| {
                                if v == 0.0 {
                                    tr("port habituel", "default port").to_string()
                                } else {
                                    format!("{v}")
                                }
                            }),
                    );
                    if ui.small_button(tr("Retirer", "Remove")).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        if let Some(i) = remove {
            e.wireless.remove(i);
        }
        if ui
            .small_button(tr("Ajouter un récepteur", "Add a receiver"))
            .clicked()
        {
            e.wireless.push(WirelessRx::default());
        }
        ui.label(
            RichText::new(tr(
                "Sennheiser : EM 300/500 G3, EM 2000/2050 (pas l'EM 100 G3, sans réseau). Shure : Axient Digital AD4D, AD4Q.",
                "Sennheiser: EM 300/500 G3, EM 2000/2050 (not the EM 100 G3, which has no network). Shure: Axient Digital AD4D, AD4Q.",
            ))
            .color(theme::TEXT_DIM)
            .small(),
        );
        ui.add_space(12.0);
        // Point d'accès Wi-Fi du PC.
        ui.label(RichText::new(tr("Point d'accès Wi-Fi", "Wi-Fi hotspot")).strong());
        egui::Grid::new("hotspot")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                let h = &mut e.hotspot;
                ui.label(tr("Nom du réseau", "Network name"));
                ui.add(
                    egui::TextEdit::singleline(&mut h.ssid)
                        .char_limit(32)
                        .desired_width(200.0),
                );
                ui.end_row();
                ui.label(tr("Mot de passe", "Password"));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut h.password)
                            .char_limit(63)
                            .desired_width(200.0),
                    );
                    if hotspot::validate(&h.ssid, &h.password) == Err("password") {
                        ui.label(
                            RichText::new(tr("8 caractères au moins", "at least 8 characters"))
                                .color(theme::STOP)
                                .small(),
                        );
                    }
                });
                ui.end_row();
                if hotspot::support() == hotspot::Support::Native {
                    ui.label("");
                    ui.checkbox(
                        &mut h.band_24,
                        tr("2,4 GHz (vieilles tablettes)", "2.4 GHz (old tablets)"),
                    );
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(
                        &mut h.auto_start,
                        tr(
                            "Démarrer au lancement d'OldStar",
                            "Start when OldStar starts",
                        ),
                    );
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(
                        &mut h.stop_on_exit,
                        tr(
                            "Arrêter à la fermeture d'OldStar",
                            "Stop when OldStar closes",
                        ),
                    );
                    ui.end_row();
                    if cfg!(all(unix, not(target_os = "macos"))) {
                        ui.label(tr("Carte Wi-Fi", "Wi-Fi card"));
                        ui.add(
                            egui::TextEdit::singleline(&mut h.interface)
                                .hint_text(tr("automatique (ex. wlan0)", "automatic (e.g. wlan0)"))
                                .desired_width(200.0),
                        );
                        ui.end_row();
                    }
                }
            });
        ui.add_space(10.0);
        if ui.button(tr("Enregistrer", "Save")).clicked() {
            let mut cfg = self.edit.clone();
            let before = self.hub.cfg();
            // Les couleurs se règlent dans l'onglet Micros HF : on garde celles d'aujourd'hui.
            for (i, rx) in cfg.wireless.iter_mut().enumerate() {
                if let Some(old) = before
                    .wireless
                    .get(i)
                    .filter(|o| o.host == rx.host && o.kind == rx.kind)
                {
                    rx.colors = old.colors.clone();
                }
            }
            match cfg.save(&self.hub.config_path) {
                Ok(()) => {
                    let restart = before.http_port != cfg.http_port;
                    set_lang(cfg.language);
                    self.hub.replace_config(cfg);
                    journal::info("Réglages enregistrés");
                    self.saved_note = if restart {
                        tr(
                            "Enregistré. Le port prendra effet au prochain lancement.",
                            "Saved. The port takes effect at the next launch.",
                        )
                        .into()
                    } else {
                        tr("Enregistré.", "Saved.").into()
                    };
                }
                Err(err) => {
                    journal::error(&format!("Réglages non enregistrés : {err}"));
                    self.saved_note = format!("{} {err}", tr("Échec :", "Failed:"));
                }
            }
        }
        if !self.saved_note.is_empty() {
            ui.label(RichText::new(&self.saved_note).color(theme::TEXT_DIM));
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "{} {}",
                tr("Fichier de réglages :", "Settings file:"),
                self.hub.config_path.display()
            ))
            .color(theme::TEXT_DIM)
            .small(),
        );
    }
}

impl eframe::App for OldStarUi {
    /// Une panique dans l'affichage ne coupe pas les liaisons (elles ont leurs propres fils) :
    /// l'image en cours est perdue, le journal a les détails.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.ui_inner(ui)));
    }
}

impl OldStarUi {
    fn ui_inner(&mut self, ui: &mut egui::Ui) {
        // État des clients et journal : un coup d'œil toutes les demi-secondes suffit.
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        if ui.ctx().input(|i| i.key_pressed(egui::Key::F1)) {
            self.help.toggle();
        }
        // Barre commune : logo, nom, version et onglets.
        app_bar::show(ui, |ui| {
            let center_x = ui.max_rect().center().x;
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                app_bar::identity(ui, app_bar::Logo::Tablet, "OldStar", false);
                app_bar::space_to_center(
                    ui,
                    center_x,
                    app_bar::tabs_width(3, app_bar::TAB_WIDTH),
                    160.0,
                );
                app_bar::tabs(
                    ui,
                    &mut self.tab,
                    &[
                        (Tab::Connexion, tr("Connexion", "Connection")),
                        (Tab::Micros, tr("Micros HF", "Wireless")),
                        (Tab::Journal, tr("Journal", "Log")),
                    ],
                    app_bar::TAB_WIDTH,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(app_bar::text_button(tr("Quitter", "Quit"), false))
                        .clicked()
                    {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if app_bar::icon_button(
                        ui,
                        Icon::Book,
                        self.help.open,
                        tr("Aide (F1)", "Help (F1)"),
                    )
                    .clicked()
                    {
                        self.help.toggle();
                    }
                    // Paramètres en fenêtre flottante, comme les Préférences de CueStar.
                    // Un clic l'ouvre, un second clic la referme (comme l'Aide).
                    if app_bar::icon_button(
                        ui,
                        Icon::Gear,
                        self.settings_open,
                        tr(
                            "Paramètres : langue, port, console, micros HF, point d'accès Wi-Fi",
                            "Settings: language, port, console, wireless mics, Wi-Fi hotspot",
                        ),
                    )
                    .clicked()
                        && {
                            self.settings_open = !self.settings_open;
                            self.settings_open
                        }
                    {
                        // Ouverture : on part des réglages enregistrés.
                        self.edit = self.hub.cfg();
                        self.saved_note.clear();
                    }
                });
            });
        });
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Connexion => self.connexion(ui),
            Tab::Micros => self.micros(ui),
            Tab::Journal => self.journal(ui),
        });
        let ctx = ui.ctx().clone();
        self.settings_window(&ctx);
        self.help.show(&ctx);
    }
}

/// Fenêtre système des paramètres.
fn settings_viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("oldstar-parametres")
}

impl OldStarUi {
    /// Fenêtre flottante des paramètres (peut passer sur un autre écran).
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let vp = egui::ViewportBuilder::default()
            .with_title(tr("OldStar — Paramètres", "OldStar — Settings"))
            .with_inner_size([780.0, 600.0])
            .with_min_inner_size([460.0, 360.0]);
        let vp = star_ui::floating::placed(ctx, "parametres", vp);
        let mut close = false;
        ctx.show_viewport_immediate(settings_viewport(), vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "parametres");
            close = ui.ctx().input(|i| i.viewport().close_requested());
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(theme::BG).inner_margin(12))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.parametres(ui));
                });
        });
        if close {
            self.settings_open = false;
        }
    }
}

/// Ouvre une adresse dans le navigateur par défaut.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        // Sans fenêtre de console (CREATE_NO_WINDOW).
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = r {
        journal::warn(&format!("Navigateur introuvable : {e}"));
    }
}
