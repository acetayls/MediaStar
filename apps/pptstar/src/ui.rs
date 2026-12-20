//! Fenêtre de pptStar (egui, charte des applis Star) : état de PowerPoint, commandes du
//! diaporama, choix de l'écran avec son aperçu (celui qui part en NDI), journal.
//! L'agent (OSC, PowerPoint, NDI) tourne dans ses fils ; fermer la fenêtre arrête pptStar.

use crate::ppt::Cmd;
use crate::Core;
use egui::{vec2, Color32, RichText};
use star_ui::dialogs::{Dialogs, Filter, Kind};
use star_ui::widgets::{self, TransportIcon};
use star_ui::{app_bar, theme};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

struct PptUi {
    core: Arc<Core>,
    dialogs: Dialogs<()>,
    texture: Option<egui::TextureHandle>,
    seq: u64,
    /// Taille réelle de l'écran capturé.
    full: (usize, usize),
    goto: i32,
    /// Résolution de l'écran virtuel (index de `RESOLUTIONS`).
    res: usize,
    name_edit: Option<String>,
}

const RESOLUTIONS: [(&str, u32, u32); 4] = [
    ("HD 1920×1080", 1920, 1080),
    ("HD 1280×720", 1280, 720),
    ("4K 3840×2160", 3840, 2160),
    ("Taille de l'écran principal", 0, 0),
];

pub fn run(core: Arc<Core>) {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("pptStar")
            .with_inner_size([460.0, 940.0])
            .with_min_inner_size([400.0, 640.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/pptstar-fenetre-256.png"))
                    .expect("icône PNG valide"),
            ),
        ..Default::default()
    };
    let c = core.clone();
    let res = eframe::run_native(
        "pptStar",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(PptUi { core: c, dialogs: Dialogs::default(), texture: None, seq: 0, full: (0, 0), goto: 1, res: 0, name_edit: None }))
        }),
    );
    if let Err(e) = res {
        eprintln!("Fenêtre impossible ({e}) : relancez avec --sans-fenetre");
        std::process::exit(1);
    }
    core.stop.store(true, Ordering::Relaxed);
    std::process::exit(0);
}

impl eframe::App for PptUi {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.ui_inner(ui)));
    }
}

impl PptUi {
    fn send(&self, c: Cmd) {
        self.core.say(format!("fenêtre → {c:?}"));
        let _ = self.core.tx.send(c);
    }

    fn ui_inner(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(Duration::from_millis(250));
        if let Some((_, files)) = self.dialogs.take() {
            if let Some(f) = files.first() {
                self.send(Cmd::Open(f.to_string_lossy().into_owned()));
            }
        }
        self.core.preview_on.store(true, Ordering::Relaxed);
        self.refresh_texture(&ctx);

        let viewers = self.core.viewers.load(Ordering::Relaxed).max(0);
        app_bar::show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                app_bar::identity(ui, app_bar::Logo::Cue, "pptStar", false);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(app_bar::text_button("Quitter", false)).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if self.core.ndi {
                        let (col, txt) = if viewers > 0 {
                            (theme::GO, format!("NDI « {} » : {viewers} récepteur(s){}", self.core.name(), if self.core.audio_on.load(Ordering::Relaxed) { ", son" } else { ", image seule" }))
                        } else {
                            (theme::TEXT_DIM, format!("NDI « {} » : aucun récepteur", self.core.name()))
                        };
                        widgets::status_dot(ui, col, txt);
                    } else {
                        widgets::status_dot(ui, theme::TEXT_DIM, "NDI désactivé");
                    }
                });
            });
        });

        egui::Panel::bottom("journal")
            .exact_size(130.0)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(8))
            .show(ui, |ui| self.journal(ui));

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                self.commandes(ui);
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                self.ecran(ui);
            });
        });
    }

    fn refresh_texture(&mut self, ctx: &egui::Context) {
        let Ok(g) = self.core.preview.lock() else { return };
        let Some(f) = g.as_ref() else { return };
        if f.seq == self.seq {
            return;
        }
        self.seq = f.seq;
        self.full = f.full;
        let img = egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba);
        match &mut self.texture {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("apercu", img, egui::TextureOptions::LINEAR)),
        }
    }

    fn commandes(&mut self, ui: &mut egui::Ui) {
        let s = self.core.state.lock().map(|s| s.clone()).unwrap_or_default();
        ui.label(RichText::new("PowerPoint").color(theme::TEXT_DIM));
        widgets::status_dot(
            ui,
            if s.connected { theme::GO } else { theme::TEXT_DIM },
            if s.connected { "PowerPoint répond" } else { "PowerPoint pas lancé" },
        );
        let file = if s.file.is_empty() {
            "aucune présentation ouverte".to_string()
        } else {
            std::path::Path::new(&s.file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(s.file.clone())
        };
        ui.label(RichText::new(file).strong()).on_hover_text(&s.file);
        let slide = if s.total > 0 { format!("{} / {}", s.slide, s.total) } else { "–".into() };
        ui.horizontal(|ui| {
            ui.label(RichText::new(slide).size(40.0).strong().color(if s.running { theme::ACCENT } else { theme::TEXT }));
            ui.label(RichText::new(if s.running { "diaporama en cours" } else { "arrêté" }).color(theme::TEXT_DIM));
        });
        if !s.error.is_empty() {
            ui.label(RichText::new(&s.error).color(theme::STOP));
        }
        ui.add_space(6.0);
        if ui.add_enabled(self.dialogs.open.is_none(), egui::Button::new("Ouvrir une présentation…")).clicked() {
            self.dialogs.show(ui.ctx(), (), Kind::Open(Filter::new("PowerPoint", &["pptx", "ppsx", "pptm", "ppt", "pps"])));
        }
        ui.add_space(6.0);

        let bw = (ui.available_width() - 6.0) / 2.0;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(bw, 44.0), egui::Sense::hover());
            if widgets::transport_button(ui, r, "start", TransportIcon::Play, Some("Lancer"), theme::GO, theme::PLAYING_INK).clicked() {
                self.send(Cmd::Start(None));
            }
            let (r, _) = ui.allocate_exact_size(vec2(bw, 44.0), egui::Sense::hover());
            if widgets::transport_button(ui, r, "stop", TransportIcon::Stop, Some("Arrêter"), theme::STOP, Color32::WHITE).clicked() {
                self.send(Cmd::Stop);
            }
        });
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(bw, 44.0), egui::Sense::hover());
            if widgets::transport_button(ui, r, "prev", TransportIcon::Prev, Some("Précédent"), theme::PANEL_HI, theme::TEXT).clicked() {
                self.send(Cmd::Prev);
            }
            let (r, _) = ui.allocate_exact_size(vec2(bw, 44.0), egui::Sense::hover());
            if widgets::transport_button(ui, r, "next", TransportIcon::Next, Some("Suivant"), theme::PANEL_HI, theme::TEXT).clicked() {
                self.send(Cmd::Next);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Première").clicked() {
                self.send(Cmd::First);
            }
            if ui.button("Dernière").clicked() {
                self.send(Cmd::Last);
            }
            ui.add(egui::DragValue::new(&mut self.goto).range(1..=s.total.max(1)));
            if ui.button("Aller à la diapo").clicked() {
                self.send(Cmd::Goto(self.goto.max(1)));
            }
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!(
                "OSC : UDP {} ({}), préfixe /pptstar",
                self.core.port,
                if self.core.local { "ce PC seulement" } else { "réseau" }
            ))
            .small()
            .color(theme::TEXT_DIM),
        );
    }

    fn ecran(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Nom de la source NDI").color(theme::TEXT_DIM));
        let cur_name = self.core.name();
        let edit = self.name_edit.get_or_insert_with(|| cur_name.clone());
        let r = ui.add(egui::TextEdit::singleline(edit).desired_width(260.0));
        if r.lost_focus() && *edit != cur_name {
            self.core.set_name(edit);
        }
        if !r.has_focus() && *edit == cur_name {
            self.name_edit = None;
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Écran du diaporama (envoyé en NDI)").color(theme::TEXT_DIM));
        let cur = self.core.monitor.load(Ordering::Relaxed);
        let monitors = self.core.monitors();
        let vid = self.core.virtual_id.lock().ok().and_then(|v| *v);
        let label = |i: usize| match monitors.get(i) {
            Some(m) => format!("Écran {i} : {}x{}{}", m.w, m.h, if m.primary { " (principal)" } else if Some(m.id) == vid { " (virtuel pptStar)" } else { "" }),
            None => format!("Écran {i} introuvable"),
        };
        let mut pick = None;
        egui::ComboBox::from_id_salt("ecran").width(260.0).selected_text(label(cur)).show_ui(ui, |ui| {
            for i in 0..monitors.len() {
                if ui.selectable_label(i == cur, label(i)).clicked() {
                    pick = Some(i);
                }
            }
        });
        if let Some(i) = pick {
            self.core.set_monitor(i);
            self.texture = None;
            self.seq = 0;
        }
        if cfg!(target_os = "macos") {
            ui.label(RichText::new("Résolution de l'écran virtuel").color(theme::TEXT_DIM));
            ui.add_enabled_ui(vid.is_none(), |ui| {
                egui::ComboBox::from_id_salt("resolution").width(260.0).selected_text(RESOLUTIONS[self.res].0).show_ui(ui, |ui| {
                    for (i, (name, ..)) in RESOLUTIONS.iter().enumerate() {
                        ui.selectable_value(&mut self.res, i, *name);
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            if cfg!(target_os = "macos") {
                if vid.is_none() {
                    if ui.button("Lancer l'écran virtuel").on_hover_text("Crée un écran à la résolution choisie que macOS voit comme un deuxième écran : le bureau reste intact, le diaporama s'y affiche.").clicked() {
                        let c = self.core.clone();
                        let (_, vw, vh) = RESOLUTIONS[self.res];
                        std::thread::spawn(move || {
                            if let Err(e) = c.open_virtual(vw, vh) {
                                c.warn(e);
                            }
                        });
                        self.texture = None;
                        self.seq = 0;
                    }
                } else if ui.button("Arrêter l'écran virtuel").clicked() {
                    let c = self.core.clone();
                    std::thread::spawn(move || c.close_virtual());
                    self.texture = None;
                    self.seq = 0;
                }
            } else {
                #[cfg(windows)]
                {
                    let has = monitors.iter().any(|m| m.looks_virtual());
                    if has {
                        if ui.button("Utiliser l'écran virtuel").on_hover_text("Envoie le diaporama sur l'écran du pilote d'affichage virtuel : aucun écran physique n'est mobilisé.").clicked() {
                            let c = self.core.clone();
                            std::thread::spawn(move || {
                                if let Err(e) = c.open_virtual(0, 0) {
                                    c.warn(e);
                                }
                            });
                            self.texture = None;
                            self.seq = 0;
                        }
                    } else if ui.button("Installer l'écran virtuel…").on_hover_text("Installe le pilote d'affichage virtuel fourni avec pptStar (Virtual Display Driver, licence MIT). Windows demande l'autorisation administrateur.").clicked() {
                        let c = self.core.clone();
                        std::thread::spawn(move || {
                            match crate::idd_win::install_elevated() {
                                Ok(()) => {
                                    std::thread::sleep(Duration::from_secs(2));
                                    if let Err(e) = c.open_virtual(0, 0) {
                                        c.warn(e);
                                    }
                                }
                                Err(e) => c.warn(e),
                            }
                        });
                    }
                }
                #[cfg(not(windows))]
                ui.label(RichText::new("Écran virtuel : pas disponible sur ce système").small().color(theme::TEXT_DIM));
            }
        });
        ui.add_space(4.0);
        let avail = vec2(ui.available_width(), 9999.0);
        match &self.texture {
            Some(t) => {
                let ar = t.size()[0] as f32 / t.size()[1].max(1) as f32;
                let mut w = avail.x.max(100.0);
                let mut h = w / ar;
                if h > avail.y.max(80.0) {
                    h = avail.y.max(80.0);
                    w = h * ar;
                }
                let (r, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
                ui.painter().rect_filled(r, 4.0, Color32::BLACK);
                ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                ui.label(RichText::new(format!("{}x{} px", self.full.0, self.full.1)).small().color(theme::TEXT_DIM));
            }
            None => {
                ui.label(RichText::new("Pas d'image : sur Mac, autoriser pptStar (ou le Terminal) dans Réglages Système > Confidentialité > Enregistrement de l'écran.").color(theme::TEXT_DIM));
            }
        }
    }

    fn journal(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            if let Ok(l) = self.core.log.lock() {
                for line in l.iter() {
                    ui.label(RichText::new(line).monospace().small().color(theme::TEXT));
                }
            }
        });
    }
}
