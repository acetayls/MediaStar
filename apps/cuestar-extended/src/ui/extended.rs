//! Fenêtre « Extended » : couches d'habillage, timers, sortie DMX et écran de retour.

use super::CueStarApp;
use crate::ext::action::{Action, ActionKind, ColorMode, DmxChan};
use crate::ext::layers::{Cmd, Dest, LayerDef, LayerKind, TimerDef, TimerMode, TimerOp};
use egui::{pos2, vec2, Color32, Rect};
use star_core::i18n::tr;
use star_ui::theme::*;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Layers,
    Timers,
    Dmx,
    Return,
}

/// État de la fenêtre (rien de tout ça n'est enregistré dans le projet).
#[derive(Default)]
pub struct ExtView {
    pub open: bool,
    tab: Tab,
    /// Écran de retour ouvert.
    pub ret_open: bool,
    ret_tex: Option<egui::TextureHandle>,
    ret_size: (u32, u32),
    test_universe: u16,
    test_channel: u16,
    test_value: u8,
    test_rgb: [u8; 3],
}

fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("cuestar-extended")
}

fn return_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("cuestar-extended-retour")
}

fn dest_label(d: Dest) -> &'static str {
    match d {
        Dest::Public => "Public",
        Dest::Return => "2ème sortie",
        Dest::Both => "Les deux",
    }
}

fn mmss(secs: f32) -> String {
    crate::ext::layers::format_timer(TimerMode::Up, secs as f64)
}

impl CueStarApp {
    /// Écran (position dans le bureau) choisi pour la 2ème sortie dans les préférences vidéo.
    fn second_screen_pos(&self) -> Option<(i32, i32)> {
        let name = crate::ext::prefs::load().second_screen?;
        self.out.state.monitors.iter().find(|m| m.name == name).map(|m| (m.x, m.y))
    }

    pub(super) fn extended_window(&mut self, ctx: &egui::Context) {
        console_window(ctx);
        self.return_window(ctx);
        if !self.ext_view.open {
            return;
        }
        let vp = egui::ViewportBuilder::default()
            .with_title("CueStar Extended — Couches, timers, DMX")
            .with_inner_size([720.0, 600.0]);
        let vp = star_ui::floating::placed(ctx, "extended", vp);
        let mut close = false;
        ctx.show_viewport_immediate(viewport_id(), vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "extended");
            close = ui.ctx().input(|i| i.viewport().close_requested());
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG).inner_margin(12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (t, l) in [
                            (Tab::Layers, tr("Couches", "Layers")),
                            (Tab::Timers, "Timers"),
                            (Tab::Dmx, "DMX"),
                            (Tab::Return, tr("2ème sortie", "2nd output")),
                        ] {
                            ui.selectable_value(&mut self.ext_view.tab, t, l);
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        match self.ext_view.tab {
                            Tab::Layers => self.layers_tab(ui),
                            Tab::Timers => self.timers_tab(ui),
                            Tab::Dmx => self.dmx_tab(ui),
                            Tab::Return => self.return_tab(ui),
                        }
                    });
                });
        });
        if close {
            self.ext_view.open = false;
        }
    }

    fn layers_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(tr(
            "Une couche se pose par-dessus l'image. Destination : écran public, écran de retour, ou les deux. Les cues les montrent et les masquent (clic droit sur un cue → Éditer → Actions).",
            "A layer sits on top of the picture. Destination: public screen, return screen, or both. Cues show and hide them (Edit → Actions).",
        ));
        let now = Instant::now();
        let mut remove = None;
        let mut cmds = Vec::new();
        let n = self.ext.layers.len();
        for i in 0..n {
            let shown = crate::ext::host().rt.layer_shown(i);
            let l = &mut self.ext.layers[i];
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{}.", i + 1));
                    ui.add(egui::TextEdit::singleline(&mut l.name).hint_text(tr("Nom", "Name")).desired_width(160.0));
                    egui::ComboBox::from_id_salt(("dest", i))
                        .selected_text(dest_label(l.dest))
                        .show_ui(ui, |ui| {
                            for d in [Dest::Public, Dest::Return, Dest::Both] {
                                ui.selectable_value(&mut l.dest, d, dest_label(d));
                            }
                        });
                    if ui.button(if shown { tr("Masquer", "Hide") } else { tr("Montrer", "Show") }).clicked() {
                        cmds.push(if shown { Cmd::Hide { layer: i, fade: None } } else { Cmd::Show { layer: i, fade: None } });
                    }
                    if ui.button("✕").on_hover_text(tr("Supprimer", "Delete")).clicked() {
                        remove = Some(i);
                    }
                });
                match &mut l.kind {
                    LayerKind::Image { path } => {
                        ui.horizontal(|ui| {
                            let mut s = path.to_string_lossy().into_owned();
                            if ui.add(egui::TextEdit::singleline(&mut s).desired_width(380.0)).changed() {
                                *path = s.into();
                            }
                            if ui.button(tr("Parcourir…", "Browse…")).clicked() {
                                if let Some(p) = rfd::FileDialog::new()
                                    .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"])
                                    .pick_file()
                                {
                                    *path = p;
                                }
                            }
                        });
                    }
                    LayerKind::Text { text, style } => {
                        ui.add(egui::TextEdit::multiline(text).desired_rows(2).desired_width(480.0));
                        style_row(ui, style);
                    }
                    LayerKind::Timer { timer, style } => {
                        ui.horizontal(|ui| {
                            ui.label("Timer");
                            ui.add(egui::DragValue::new(timer).range(0..=63).custom_formatter(|v, _| format!("{}", v as usize + 1)));
                        });
                        style_row(ui, style);
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Cadre (x, y, largeur, hauteur en %)", "Frame (x, y, w, h in %)"));
                    for k in 0..4 {
                        let mut v = l.rect[k] * 100.0;
                        if ui.add(egui::DragValue::new(&mut v).range(0.0..=100.0).speed(0.5)).changed() {
                            l.rect[k] = v / 100.0;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Opacité", "Opacity"));
                    ui.add(egui::Slider::new(&mut l.opacity, 0.0..=1.0));
                    ui.label(tr("Fondu (s)", "Fade (s)"));
                    ui.add(egui::DragValue::new(&mut l.fade).range(0.0..=30.0).speed(0.05));
                    ui.checkbox(&mut l.shown, tr("Posée à l'ouverture", "Shown on open"));
                });
            });
        }
        if let Some(i) = remove {
            self.ext.layers.remove(i);
            // Les actions des cues qui visaient une couche plus loin suivent le décalage.
            self.cuelist.shift_layer_refs(i);
        }
        ui.horizontal(|ui| {
            if ui.button(tr("+ Image / PNG", "+ Image / PNG")).clicked() {
                self.ext.layers.push(LayerDef {
                    name: format!("Image {}", n + 1),
                    kind: LayerKind::Image { path: Default::default() },
                    rect: [0.0, 0.0, 0.25, 0.25],
                    ..Default::default()
                });
            }
            if ui.button(tr("+ Texte", "+ Text")).clicked() {
                self.ext.layers.push(LayerDef {
                    name: format!("Texte {}", n + 1),
                    kind: LayerKind::Text { text: "Texte".into(), style: crate::ext::layers::transparent_style() },
                    rect: [0.0, 0.8, 1.0, 0.15],
                    ..Default::default()
                });
            }
            if ui.button("+ Timer").clicked() {
                if self.ext.timers.is_empty() {
                    self.ext.timers.push(TimerDef { name: "Timer 1".into(), ..Default::default() });
                }
                self.ext.layers.push(LayerDef {
                    name: format!("Timer {}", n + 1),
                    kind: LayerKind::Timer { timer: 0, style: crate::ext::layers::transparent_style() },
                    dest: Dest::Return,
                    rect: [0.6, 0.0, 0.4, 0.2],
                    ..Default::default()
                });
            }
        });
        let mut h = crate::ext::host();
        for c in cmds {
            h.command(c, now);
        }
    }

    fn timers_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(tr(
            "Compte à rebours, chronomètre ou heure. Un timer s'affiche avec une couche « Timer » ; les cues le lancent, l'arrêtent ou le remettent à zéro.",
            "Countdown, stopwatch or clock. A timer is shown with a Timer layer; cues start, stop or reset it.",
        ));
        let now = Instant::now();
        let mut remove = None;
        let mut cmds = Vec::new();
        for i in 0..self.ext.timers.len() {
            let (val, running) = {
                let h = crate::ext::host();
                (h.rt.timer_value(i, now), h.rt.timer_running(i))
            };
            let t = &mut self.ext.timers[i];
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{}.", i + 1));
                    ui.add(egui::TextEdit::singleline(&mut t.name).hint_text(tr("Nom", "Name")).desired_width(140.0));
                    egui::ComboBox::from_id_salt(("tmode", i))
                        .selected_text(match t.mode {
                            TimerMode::Down => tr("Compte à rebours", "Countdown"),
                            TimerMode::Up => tr("Chronomètre", "Stopwatch"),
                            TimerMode::Clock => tr("Heure", "Clock"),
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut t.mode, TimerMode::Down, tr("Compte à rebours", "Countdown"));
                            ui.selectable_value(&mut t.mode, TimerMode::Up, tr("Chronomètre", "Stopwatch"));
                            ui.selectable_value(&mut t.mode, TimerMode::Clock, tr("Heure", "Clock"));
                        });
                    if ui.button("✕").clicked() {
                        remove = Some(i);
                    }
                });
                if t.mode != TimerMode::Clock {
                    ui.horizontal(|ui| {
                        ui.label(tr("Départ (s)", "Start (s)"));
                        ui.add(egui::DragValue::new(&mut t.secs).range(0.0..=359_999.0).speed(1.0));
                        ui.label(format!("= {}", mmss(t.secs)));
                        if t.mode == TimerMode::Down {
                            ui.label(tr("Rouge sous (s)", "Red below (s)"));
                            ui.add(egui::DragValue::new(&mut t.warn_secs).range(0.0..=3600.0));
                            ui.checkbox(&mut t.go_at_zero, tr("GO à zéro", "GO at zero"))
                                .on_hover_text(tr("Lance le prochain cue quand le compte à rebours arrive à zéro", "Fires the next cue when the countdown reaches zero"));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if let Some(v) = val {
                        ui.monospace(crate::ext::layers::format_timer(t.mode, v));
                    }
                    if t.mode != TimerMode::Clock {
                        if ui.button(if running { "⏸" } else { "▶" }).clicked() {
                            cmds.push(Cmd::Timer { timer: i, op: if running { TimerOp::Stop } else { TimerOp::Start } });
                        }
                        if ui.button("⏮").on_hover_text(tr("Remettre à zéro", "Reset")).clicked() {
                            cmds.push(Cmd::Timer { timer: i, op: TimerOp::Reset });
                        }
                    }
                });
            });
        }
        if let Some(i) = remove {
            self.ext.timers.remove(i);
        }
        if ui.button("+ Timer").clicked() {
            let n = self.ext.timers.len() + 1;
            self.ext.timers.push(TimerDef { name: format!("Timer {n}"), ..Default::default() });
        }
        let mut h = crate::ext::host();
        for c in cmds {
            h.command(c, now);
        }
    }

    fn dmx_tab(&mut self, ui: &mut egui::Ui) {
        dmx_settings(ui);
        ui.separator();
        ui.strong(tr("Essai", "Test"));
        let v = &mut self.ext_view;
        v.test_universe = v.test_universe.clamp(1, 64);
        v.test_channel = v.test_channel.clamp(1, 512);
        let mut send: Option<star_dmx::Look> = None;
        ui.horizontal(|ui| {
            ui.label(tr("Univers", "Universe"));
            ui.add(egui::DragValue::new(&mut v.test_universe).range(1..=64));
            ui.label(tr("Canal", "Channel"));
            ui.add(egui::DragValue::new(&mut v.test_channel).range(1..=512));
            if ui.add(egui::Slider::new(&mut v.test_value, 0..=255)).changed() {
                send = Some(vec![(v.test_universe, v.test_channel, v.test_value)]);
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Couleur", "Colour"));
            let mut c = Color32::from_rgb(v.test_rgb[0], v.test_rgb[1], v.test_rgb[2]);
            if ui.color_edit_button_srgba(&mut c).changed() {
                v.test_rgb = [c.r(), c.g(), c.b()];
                let k = ActionKind::DmxColor { universe: v.test_universe, channel: v.test_channel, mode: ColorMode::Rgb, rgb: v.test_rgb, fade: 0.0 };
                send = k.dmx_look().map(|l| l.0);
            }
            ui.label(tr("(3 canaux à partir du canal ci-dessus)", "(3 channels from the channel above)"));
        });
        let h = crate::ext::host();
        if let Some(d) = &h.dmx {
            if let Some(l) = send {
                d.look(l, 0.0);
            }
            if ui.button(tr("Noir général", "Blackout")).clicked() {
                d.blackout(0.0);
            }
            let st = d.status();
            for e in &st.errors {
                if !e.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, e);
                }
            }
        } else {
            ui.label(tr("Sortie DMX éteinte.", "DMX output is off."));
        }
    }

    fn return_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(tr(
            "Même liste de cues, deux écrans : le public reçoit l'image et les couches « Public » ; la 2ème sortie montre la même image avec en plus les couches « 2ème sortie » (timer, texte…), invisibles du public.",
            "One cue list, two screens: the public gets the picture and the Public layers; the 2nd output shows the same picture plus the 2nd-output layers (timer, text…), invisible to the audience.",
        ));
        if ui.checkbox(&mut self.ext_view.ret_open, tr("Ouvrir la 2ème sortie", "Open the 2nd output")).changed() {}
        ui.label(tr(
            "Glissez la fenêtre de retour sur l'écran voulu, puis cliquez deux fois dedans (ou F11) pour la passer en plein écran.",
            "Drag the return window to the wanted screen, then double-click it (or F11) for full screen.",
        ));
    }

    /// Fenêtre de la 2ème sortie : l'image de la sortie, plus les couches « 2ème sortie ».
    fn return_window(&mut self, ctx: &egui::Context) {
        if !self.ext_view.ret_open {
            return;
        }
        // Le retour image de la sortie doit tourner tant que cette fenêtre existe.
        self.monitor.inline_frame = true;
        let vp = egui::ViewportBuilder::default()
            .with_title("CueStar Extended — 2ème sortie")
            .with_inner_size([640.0, 360.0]);
        let vp = star_ui::floating::placed(ctx, "extended-retour", vp);
        // Écran choisi dans les préférences vidéo : la fenêtre s'y ouvre, en plein écran.
        let vp = match self.second_screen_pos() {
            Some((x, y)) => {
                let k = ctx.pixels_per_point().max(0.5);
                vp.with_position([x as f32 / k + 40.0, y as f32 / k + 40.0]).with_fullscreen(true)
            }
            None => vp,
        };
        let mut close = false;
        let size = super::monitor_view::MonitorView::screen_px(&self.out);
        let (pw, ph) = (size.x as u32, size.y as u32);
        // Les couches « 2ème sortie » sont rendues à la taille de l'écran de sortie (bornée) puis
        // posées sur l'image.
        let scale = (960.0 / size.x).min(1.0);
        let (rw, rh) = (((size.x * scale) as u32).max(1), ((size.y * scale) as u32).max(1));
        let _ = (pw, ph);
        let composed = crate::ext::host().rt.compose(Dest::Return, rw, rh, Instant::now());
        match composed {
            Some(Some((w, h, bgra))) => {
                // BGRA prémultiplié → RGBA prémultiplié pour egui.
                let mut px = Vec::with_capacity(bgra.len() / 4);
                for p in bgra.chunks_exact(4) {
                    px.push(Color32::from_rgba_premultiplied(p[2], p[1], p[0], p[3]));
                }
                let img = egui::ColorImage { size: [w as usize, h as usize], source_size: vec2(w as f32, h as f32), pixels: px };
                match &mut self.ext_view.ret_tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => self.ext_view.ret_tex = Some(ctx.load_texture("retour", img, egui::TextureOptions::LINEAR)),
                }
                self.ext_view.ret_size = (w, h);
            }
            Some(None) => self.ext_view.ret_tex = None,
            None => {}
        }
        ctx.show_viewport_immediate(return_id(), vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "extended-retour");
            close = ui.ctx().input(|i| i.viewport().close_requested());
            egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::BLACK)).show(ui, |ui| {
                let avail = ui.available_rect_before_wrap();
                let ratio = size.y / size.x;
                let w = avail.width().min(avail.height() / ratio);
                let frame = Rect::from_center_size(avail.center(), vec2(w, w * ratio));
                self.monitor.paint(ui, frame, &self.out);
                if let Some(t) = &self.ext_view.ret_tex {
                    ui.painter().image(t.id(), frame, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                let r = ui.interact(avail, ui.make_persistent_id("retour-plein-ecran"), egui::Sense::click());
                let fs = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
                if r.double_clicked() || ui.ctx().input(|i| i.key_pressed(egui::Key::F11)) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fs));
                }
            });
        });
        // Un fondu ou un timer qui tourne : l'écran de retour se redessine.
        if crate::ext::host().rt.animating(Instant::now()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if close {
            self.ext_view.ret_open = false;
        }
    }
}

/// Réglages de la sortie DMX (Art-Net, sACN, USB) : dans les préférences et dans la fenêtre Extended.
pub fn dmx_settings(ui: &mut egui::Ui) {
    static CACHE: std::sync::Mutex<Option<star_dmx::Config>> = std::sync::Mutex::new(None);
    let cached = CACHE.lock().ok().and_then(|g| g.clone());
    let mut cfg_val: star_dmx::Config = cached.unwrap_or_else(crate::ext::dmx::load);
    let cfg = &mut cfg_val;
        let mut changed = false;
        ui.label(tr(
            "Valeurs de canaux envoyées en Art-Net, sACN (E1.31) ou par un boîtier USB (Enttec DMX USB Pro). Réglage propre à cet ordinateur.",
            "Channel values sent over Art-Net, sACN (E1.31) or a USB interface (Enttec DMX USB Pro). Setting specific to this computer.",
        ));
        changed |= ui.checkbox(&mut cfg.enabled, tr("Sortie DMX active", "DMX output enabled")).changed();
        ui.horizontal(|ui| {
            ui.label(tr("Univers des faders et des cues DMX", "Universe of the faders and DMX cues"));
            let mut p = crate::ext::prefs::load();
            let mut u = p.dmx_universe.clamp(1, 64);
            if ui.add(egui::DragValue::new(&mut u).range(1..=64)).changed() {
                p.dmx_universe = u;
                crate::ext::prefs::save(&p);
            }
        });
    ui.horizontal(|ui| {
        ui.label(tr("Univers des faders et des cues DMX", "Universe of the faders and DMX cues"));
        let mut p = crate::ext::prefs::load();
        let mut u = p.dmx_universe.clamp(1, 64);
        if ui.add(egui::DragValue::new(&mut u).range(1..=64)).changed() {
            p.dmx_universe = u;
            crate::ext::prefs::save(&p);
        }
    });
        let mut remove = None;
        for (i, o) in cfg.outputs.iter_mut().enumerate() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Univers CueStar", "CueStar universe"));
                    changed |= ui.add(egui::DragValue::new(&mut o.universe).range(1..=64)).changed();
                    egui::ComboBox::from_id_salt(("proto", i))
                        .selected_text(match o.protocol {
                            star_dmx::Protocol::ArtNet => "Art-Net",
                            star_dmx::Protocol::Sacn => "sACN",
                            star_dmx::Protocol::Usb => "USB",
                        })
                        .show_ui(ui, |ui| {
                            changed |= ui.selectable_value(&mut o.protocol, star_dmx::Protocol::ArtNet, "Art-Net").changed();
                            changed |= ui.selectable_value(&mut o.protocol, star_dmx::Protocol::Sacn, "sACN").changed();
                            changed |= ui.selectable_value(&mut o.protocol, star_dmx::Protocol::Usb, "USB").changed();
                        });
                    if ui.button("✕").clicked() {
                        remove = Some(i);
                    }
                });
                match o.protocol {
                    star_dmx::Protocol::Usb => {
                        ui.horizontal(|ui| {
                            ui.label(tr("Port série", "Serial port"));
                            changed |= ui.add(egui::TextEdit::singleline(&mut o.serial).desired_width(200.0)).changed();
                            egui::ComboBox::from_id_salt(("ser", i)).selected_text(tr("Détectés", "Detected")).show_ui(ui, |ui| {
                                for p in star_dmx::serial_ports() {
                                    if ui.selectable_label(o.serial == p, &p).clicked() {
                                        o.serial = p;
                                        changed = true;
                                    }
                                }
                            });
                        });
                    }
                    _ => {
                        ui.horizontal(|ui| {
                            ui.label(tr("Univers réseau", "Network universe"));
                            changed |= ui.add(egui::DragValue::new(&mut o.wire_universe).range(0..=63999)).changed();
                            ui.label(tr("Adresse IP (vide : diffusion)", "IP address (empty: broadcast)"));
                            changed |= ui.add(egui::TextEdit::singleline(&mut o.address).desired_width(130.0)).changed();
                        });
                    }
                }
            });
        }
        if let Some(i) = remove {
            cfg.outputs.remove(i);
            changed = true;
        }
        if ui.button(tr("+ Sortie", "+ Output")).clicked() {
            let next = cfg.outputs.iter().map(|o| o.universe).max().unwrap_or(0) + 1;
            cfg.outputs.push(star_dmx::Output { universe: next.min(64), wire_universe: next - 1, ..Default::default() });
            changed = true;
        }
        let saved = cfg.clone();
        if let Ok(mut g) = CACHE.lock() {
            *g = Some(saved.clone());
        }
        if changed {
            crate::ext::dmx::save(&saved);
            crate::ext::apply_dmx(&saved);
        }
}

fn style_row(ui: &mut egui::Ui, s: &mut star_text::TextStyle) {
    ui.horizontal(|ui| {
        ui.label(tr("Taille (% du cadre)", "Size (% of frame)"));
        ui.add(egui::DragValue::new(&mut s.size).range(1.0..=100.0));
        let mut c = Color32::from_rgba_unmultiplied(s.color[0], s.color[1], s.color[2], s.color[3]);
        if ui.color_edit_button_srgba(&mut c).changed() {
            s.color = c.to_srgba_unmultiplied();
        }
        ui.checkbox(&mut s.bold, tr("Gras", "Bold"));
    });
    ui.horizontal(|ui| {
        ui.label(tr("Cadre (fond)", "Frame (background)"));
        let mut b = Color32::from_rgba_unmultiplied(s.background[0], s.background[1], s.background[2], s.background[3]);
        if ui.color_edit_button_srgba(&mut b).changed() {
            s.background = b.to_srgba_unmultiplied();
        }
        if ui.small_button(tr("Noir", "Black")).on_hover_text(tr("Cadre noir opaque derrière le texte", "Opaque black frame behind the text")).clicked() {
            s.background = [0, 0, 0, 255];
        }
        if ui.small_button(tr("Aucun", "None")).clicked() {
            s.background = [0, 0, 0, 0];
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Contour (% du texte)", "Outline (% of text)"));
        ui.add(egui::DragValue::new(&mut s.outline).range(0.0..=30.0).speed(0.1));
        let mut o = Color32::from_rgba_unmultiplied(s.outline_color[0], s.outline_color[1], s.outline_color[2], s.outline_color[3]);
        if ui.color_edit_button_srgba(&mut o).changed() {
            s.outline_color = o.to_srgba_unmultiplied();
        }
        ui.add(egui::DragValue::new(&mut s.margin).range(0.0..=40.0).speed(0.1).prefix(tr("marge ", "margin ")));
    });
}

// ------------------------------------------------------------------ actions d'un cue

/// Éditeur des actions d'un cue (dans la fenêtre d'édition du cue).
pub fn actions_editor(ui: &mut egui::Ui, id: usize, actions: &mut Vec<Action>, ext: &crate::ext::layers::ExtProject) {
    let mut remove = None;
    for (i, a) in actions.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(tr("après", "after"));
            ui.add(egui::DragValue::new(&mut a.delay).range(0.0..=3600.0).speed(0.1).suffix(" s"));
            ui.label(a.kind.label());
            if ui.small_button("✕").clicked() {
                remove = Some(i);
            }
        });
        ui.indent(("act", id, i), |ui| action_fields(ui, (id, i), &mut a.kind, ext));
    }
    if let Some(i) = remove {
        actions.remove(i);
    }
    ui.horizontal_wrapped(|ui| {
        let add = |ui: &mut egui::Ui, label: &str, kind: ActionKind, actions: &mut Vec<Action>| {
            if ui.button(label).clicked() {
                actions.push(Action { delay: 0.0, kind });
            }
        };
        add(ui, "+ DMX", ActionKind::Dmx { look: vec![DmxChan { universe: 1, channel: 1, value: 255 }], fade: 0.0 }, actions);
        add(ui, tr("+ Couleur DMX", "+ DMX colour"), ActionKind::DmxColor { universe: 1, channel: 1, mode: ColorMode::Rgb, rgb: [255, 255, 255], fade: 0.0 }, actions);
        add(ui, tr("+ Noir DMX", "+ DMX blackout"), ActionKind::DmxBlackout { fade: 0.0 }, actions);
        add(ui, tr("+ Couche", "+ Layer"), ActionKind::Layer { layer: 0, show: true, fade: None }, actions);
        add(ui, "+ Timer", ActionKind::Timer { timer: 0, op: TimerOp::Start }, actions);
        add(ui, "+ PowerPoint", ActionKind::Ppt { op: crate::ext::action::PptOp::Next, host: "127.0.0.1".into(), port: crate::ext::action::PPT_PORT }, actions);
    });
}

fn action_fields(ui: &mut egui::Ui, id: (usize, usize), k: &mut ActionKind, ext: &crate::ext::layers::ExtProject) {
    match k {
        ActionKind::Dmx { look, fade } => {
            {
                // Console DMX reliée à cette action : ses faders et la liste restent d'accord.
                let mut c = crate::ext::console::console();
                if c.target == Some(id) {
                    if c.dirty {
                        *look = c.look();
                        c.dirty = false;
                    } else if c.look() != *look {
                        let u = crate::ext::prefs::dmx_universe();
                        c.faders = look.iter().map(|k| crate::ext::console::Fader { universe: u, channel: k.channel, value: k.value }).collect();
                    }
                }
            }
            let mut remove = None;
            for (j, c) in look.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(tr("Univers", "Universe"));
                    ui.add(egui::DragValue::new(&mut c.universe).range(1..=64));
                    ui.label(tr("Canal", "Channel"));
                    ui.add(egui::DragValue::new(&mut c.channel).range(1..=512));
                    ui.label(tr("Valeur", "Value"));
                    ui.add(egui::DragValue::new(&mut c.value).range(0..=255));
                    if ui.small_button("✕").clicked() {
                        remove = Some(j);
                    }
                });
            }
            if let Some(j) = remove {
                look.remove(j);
            }
            ui.horizontal(|ui| {
                if ui.small_button(tr("🎚 Console", "🎚 Console")).on_hover_text(tr("Ouvre une petite console avec des faders pour régler et envoyer ces valeurs", "Opens a small fader console to set and send these values")).clicked() {
                    crate::ext::console::console().open_for(id, look);
                }
                if ui.small_button(tr("+ canal", "+ channel")).clicked() {
                    let last = look.last().copied().unwrap_or(DmxChan { universe: 1, channel: 0, value: 255 });
                    look.push(DmxChan { channel: (last.channel + 1).min(512), ..last });
                }
                ui.label(tr("Fondu (s)", "Fade (s)"));
                ui.add(egui::DragValue::new(fade).range(0.0..=600.0).speed(0.1));
            });
        }
        ActionKind::DmxColor { universe, channel, mode, rgb, fade } => {
            ui.horizontal(|ui| {
                ui.label(tr("Univers", "Universe"));
                ui.add(egui::DragValue::new(universe).range(1..=64));
                ui.label(tr("Canal de départ", "First channel"));
                ui.add(egui::DragValue::new(channel).range(1..=512));
                egui::ComboBox::from_id_salt(("cmode", id)).selected_text(format!("{mode:?}")).show_ui(ui, |ui| {
                    ui.selectable_value(mode, ColorMode::Rgb, "RGB (3 canaux)");
                    ui.selectable_value(mode, ColorMode::Rgbw, "RGBW (4 canaux)");
                    ui.selectable_value(mode, ColorMode::Dimmer, tr("Gradateur (1 canal)", "Dimmer (1 channel)"));
                });
            });
            ui.horizontal(|ui| {
                let mut c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                if ui.color_edit_button_srgba(&mut c).changed() {
                    *rgb = [c.r(), c.g(), c.b()];
                }
                ui.label(tr("Fondu (s)", "Fade (s)"));
                ui.add(egui::DragValue::new(fade).range(0.0..=600.0).speed(0.1));
            });
        }
        ActionKind::Ppt { op, host, port } => ppt_fields(ui, id, op, host, port),
        ActionKind::DmxBlackout { fade } => {
            ui.horizontal(|ui| {
                ui.label(tr("Fondu (s)", "Fade (s)"));
                ui.add(egui::DragValue::new(fade).range(0.0..=600.0).speed(0.1));
            });
        }
        ActionKind::Layer { layer, show, fade } => {
            ui.horizontal(|ui| {
                let name = ext.layers.get(*layer).map(|l| l.name.clone()).unwrap_or_else(|| tr("(aucune)", "(none)").into());
                egui::ComboBox::from_id_salt(("alay", id)).selected_text(format!("{}. {}", *layer + 1, name)).show_ui(ui, |ui| {
                    for (n, l) in ext.layers.iter().enumerate() {
                        ui.selectable_value(layer, n, format!("{}. {}", n + 1, l.name));
                    }
                });
                ui.radio_value(show, true, tr("Montrer", "Show"));
                ui.radio_value(show, false, tr("Masquer", "Hide"));
                let mut own = fade.is_some();
                if ui.checkbox(&mut own, tr("Fondu", "Fade")).changed() {
                    *fade = own.then_some(0.5);
                }
                if let Some(f) = fade {
                    ui.add(egui::DragValue::new(f).range(0.0..=60.0).speed(0.05).suffix(" s"));
                }
            });
        }
        ActionKind::Timer { timer, op } => {
            ui.horizontal(|ui| {
                let name = ext.timers.get(*timer).map(|t| t.name.clone()).unwrap_or_else(|| tr("(aucun)", "(none)").into());
                egui::ComboBox::from_id_salt(("atim", id)).selected_text(format!("{}. {}", *timer + 1, name)).show_ui(ui, |ui| {
                    for (n, t) in ext.timers.iter().enumerate() {
                        ui.selectable_value(timer, n, format!("{}. {}", n + 1, t.name));
                    }
                });
                let kind = |o: &TimerOp| match o {
                    TimerOp::Start => 0,
                    TimerOp::Stop => 1,
                    TimerOp::Reset => 2,
                    TimerOp::Set(_) => 3,
                };
                let mut sel = kind(op);
                for (n, l) in [(0, tr("Lancer", "Start")), (1, tr("Arrêter", "Stop")), (2, tr("Remettre à zéro", "Reset")), (3, tr("Fixer à", "Set to"))] {
                    ui.radio_value(&mut sel, n, l);
                }
                if sel != kind(op) {
                    *op = match sel {
                        0 => TimerOp::Start,
                        1 => TimerOp::Stop,
                        2 => TimerOp::Reset,
                        _ => TimerOp::Set(60.0),
                    };
                }
                if let TimerOp::Set(v) = op {
                    ui.add(egui::DragValue::new(v).range(0.0..=359_999.0).suffix(" s"));
                }
            });
        }
    }
}

/// Réglages d'une commande pptStar : l'opération, la diapo ou le fichier, et l'adresse de pptStar.
fn ppt_fields(ui: &mut egui::Ui, id: (usize, usize), op: &mut crate::ext::action::PptOp, host: &mut String, port: &mut u16) {
    use crate::ext::action::PptOp;
    ui.horizontal(|ui| {
        let kinds: [(&str, PptOp); 8] = [
            (tr("Lancer", "Start"), PptOp::Start(0)),
            (tr("Arrêter", "Stop"), PptOp::Stop),
            (tr("Suivante", "Next"), PptOp::Next),
            (tr("Précédente", "Previous"), PptOp::Prev),
            (tr("Première", "First"), PptOp::First),
            (tr("Dernière", "Last"), PptOp::Last),
            (tr("Aller à…", "Go to…"), PptOp::Goto(1)),
            (tr("Ouvrir…", "Open…"), PptOp::Open(String::new())),
        ];
        let same = |a: &PptOp, b: &PptOp| std::mem::discriminant(a) == std::mem::discriminant(b);
        let cur = kinds.iter().find(|(_, k)| same(k, op)).map(|(l, _)| *l).unwrap_or("");
        egui::ComboBox::from_id_salt(("appt", id)).selected_text(cur).show_ui(ui, |ui| {
            for (l, k) in &kinds {
                if ui.selectable_label(same(k, op), *l).clicked() && !same(k, op) {
                    *op = k.clone();
                }
            }
        });
        match op {
            PptOp::Start(n) => {
                ui.label(tr("à la diapo", "at slide"));
                ui.add(egui::DragValue::new(n).range(0..=9999));
                ui.label(tr("(0 : début)", "(0: start)"));
            }
            PptOp::Goto(n) => {
                ui.add(egui::DragValue::new(n).range(1..=9999));
            }
            PptOp::Open(p) => {
                ui.add(egui::TextEdit::singleline(p).desired_width(260.0).hint_text(tr("chemin du .pptx sur l'ordinateur de pptStar", ".pptx path on the pptStar computer")));
            }
            _ => {}
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("pptStar sur", "pptStar at"));
        ui.add(egui::TextEdit::singleline(host).desired_width(120.0));
        ui.add(egui::DragValue::new(port).range(1..=65535));
    });
}

/// Boutons de pilotage du diaporama, pour un cue qui porte une action pptStar.
pub fn ppt_remote(ui: &mut egui::Ui, host: &str, port: u16) {
    use crate::ext::action::{send_ppt, PptOp};
    ui.label(egui::RichText::new(tr("Diaporama PowerPoint", "PowerPoint slideshow")).small().weak());
    ui.horizontal_wrapped(|ui| {
        for (l, op) in [("⏮", PptOp::First), ("◀", PptOp::Prev), ("▶", PptOp::Next), ("⏭", PptOp::Last), ("■", PptOp::Stop)] {
            if ui.button(l).clicked() {
                send_ppt(host, port, &op);
            }
        }
    });
    let id = ui.make_persistent_id("ppt-goto");
    let mut n = ui.data(|d| d.get_temp::<u32>(id)).unwrap_or(1);
    ui.horizontal(|ui| {
        ui.label(tr("Aller à la diapo", "Go to slide"));
        ui.add(egui::DragValue::new(&mut n).range(1..=9999));
        if ui.button(tr("Aller", "Go")).clicked() {
            send_ppt(host, port, &PptOp::Goto(n));
        }
    });
    ui.data_mut(|d| d.insert_temp(id, n));
}

/// Petite console DMX : des faders qu'on ajoute ou retire, envoyés en direct et repris par l'action du cue.
fn console_window(ctx: &egui::Context) {
    let mut c = crate::ext::console::console();
    if !c.open {
        return;
    }
    let mut open = true;
    let mut changed: Vec<usize> = Vec::new();
    let mut remove = None;
    let mut add = false;
    let mut black = false;
    let target = c.target;
    egui::Window::new(tr("Console DMX", "DMX console")).open(&mut open).resizable(true).default_width(420.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.checkbox(&mut c.live, tr("Envoi en direct", "Send live"));
            if ui.button(tr("+ Fader", "+ Fader")).clicked() {
                add = true;
            }
            if ui.button(tr("Noir général", "Blackout")).clicked() {
                black = true;
            }
        });
        match target {
            Some((cue, _)) => ui.label(egui::RichText::new(trf!("Relié à l'action DMX du cue {}", "Linked to the DMX action of cue {}", cue + 1)).small().weak()),
            None => ui.label(egui::RichText::new(tr("Non relié à un cue", "Not linked to a cue")).small().weak()),
        };
        ui.separator();
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for (i, f) in c.faders.iter_mut().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(64.0);
                        ui.add(egui::DragValue::new(&mut f.channel).range(1..=512).prefix("C"));
                        if ui.add(egui::Slider::new(&mut f.value, 0..=255).vertical().show_value(false)).changed() {
                            changed.push(i);
                        }
                        let mut v = f.value;
                        if ui.add(egui::DragValue::new(&mut v).range(0..=255)).changed() {
                            f.value = v;
                            changed.push(i);
                        }
                        if ui.small_button("✕").on_hover_text(tr("Retirer ce fader", "Remove this fader")).clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.separator();
                }
            });
        });
    });
    if add {
        let ch = c.faders.last().map(|f| (f.channel + 1).min(512)).unwrap_or(1);
        c.faders.push(crate::ext::console::Fader { universe: crate::ext::prefs::dmx_universe(), channel: ch, value: 0 });
        c.dirty = c.target.is_some();
    }
    if let Some(i) = remove {
        c.faders.remove(i);
        c.dirty = c.target.is_some();
    }
    if !changed.is_empty() {
        c.dirty = c.target.is_some();
        if c.live {
            let look = c.look();
            let mut h = crate::ext::host();
            h.run(&ActionKind::Dmx { look, fade: 0.0 }, Instant::now());
        }
    }
    if black {
        for f in &mut c.faders {
            f.value = 0;
        }
        c.dirty = c.target.is_some();
        let mut h = crate::ext::host();
        h.run(&ActionKind::DmxBlackout { fade: 0.0 }, Instant::now());
    }
    if !open {
        c.open = false;
    }
}
