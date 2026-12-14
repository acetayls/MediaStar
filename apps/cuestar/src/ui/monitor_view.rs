//! Fenêtre flottante de monitoring : retour de l'image envoyée sur la sortie, à la cadence
//! de la vidéo, dans un cadre noir au format de l'écran de sortie.

use crate::link::OutputLink;
use crate::protocol::Command;
use egui::{pos2, vec2, Color32, Rect, RichText};
use star_core::i18n::tr;
use star_ui::theme::*;

/// Fenêtre du système du monitoring.
fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("cuestar-monitoring")
}

#[derive(Default)]
pub struct MonitorView {
    pub open: bool,
    texture: Option<egui::TextureHandle>,
    serial: u64,
    /// Vignette CURRENT de la Cuelist affichée : la sortie doit envoyer des images même
    /// fenêtre fermée.
    inline: bool,
    /// Posé par la Cuelist à chaque image où elle dessine la vignette CURRENT.
    pub inline_frame: bool,
    /// Fenêtre de monitoring : image montrée avec le mapping 4 coins de la sortie (le retour
    /// image arrive toujours droit ; la déformation est refaite ici). CURRENT reste droit.
    pub mapped: bool,
}

impl MonitorView {
    /// Bouton « Monitoring » : ouvre la fenêtre, ou la referme si elle est déjà ouverte.
    pub fn toggle(&mut self, out: &mut OutputLink) {
        self.open = !self.open;
        self.sync(out);
    }

    /// Dit à la sortie s'il faut envoyer des images (aussi après une relance de la sortie).
    pub fn sync(&self, out: &mut OutputLink) {
        out.send(Command::Monitor {
            on: self.open || self.inline,
        });
    }

    /// Fin d'image : la vignette CURRENT de la Cuelist vient d'apparaître ou de disparaître ?
    pub fn end_frame(&mut self, out: &mut OutputLink) {
        let want = std::mem::take(&mut self.inline_frame);
        if want != self.inline {
            self.inline = want;
            self.sync(out);
        }
    }

    /// Nouvelle image ? On remplace la texture.
    fn refresh(&mut self, ctx: &egui::Context, out: &OutputLink) {
        if let Ok(f) = out.monitor.lock() {
            if f.serial != self.serial && f.w > 0 {
                self.serial = f.serial;
                let img = egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba);
                match &mut self.texture {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => {
                        self.texture =
                            Some(ctx.load_texture("monitoring", img, egui::TextureOptions::LINEAR))
                    }
                }
            }
        }
    }

    /// Hauteur sur largeur de l'écran de sortie (16/9 par défaut).
    /// Taille de l'écran de sortie en pixels (1920 × 1080 tant qu'il n'est pas connu).
    pub fn screen_px(out: &OutputLink) -> egui::Vec2 {
        out.state
            .monitor
            .as_ref()
            .filter(|m| m.width > 0 && m.height > 0)
            .map(|m| vec2(m.width as f32, m.height as f32))
            .unwrap_or(vec2(1920.0, 1080.0))
    }

    pub fn screen_ratio(out: &OutputLink) -> f32 {
        out.state
            .monitor
            .as_ref()
            .filter(|m| m.width > 0 && m.height > 0)
            .map(|m| m.height as f32 / m.width as f32)
            .unwrap_or(9.0 / 16.0)
    }

    /// Dernière image de la sortie dans `frame` (fond noir), à son propre format.
    pub fn paint(&mut self, ui: &egui::Ui, frame: Rect, out: &OutputLink) {
        self.refresh(ui.ctx(), out);
        ui.painter().rect_filled(frame, 0, Color32::BLACK);
        if let Some(t) = &self.texture {
            let ts = t.size_vec2();
            let k = (frame.width() / ts.x).min(frame.height() / ts.y);
            let r = Rect::from_center_size(frame.center(), ts * k);
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    /// `warp` : mapping 4 coins en service sur la sortie (None : aucun).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        out: &mut OutputLink,
        warp: Option<crate::protocol::WarpGeom>,
    ) {
        if !self.open {
            return;
        }
        self.refresh(ctx, out);
        let mut open = self.open;
        // Vraie fenêtre du système : elle peut sortir de la régie (autre écran, par exemple).
        let vp = egui::ViewportBuilder::default()
            .with_title("CueStar — Monitoring")
            .with_inner_size([480.0, 300.0])
            .with_min_inner_size([160.0, 110.0]);
        let vp = star_ui::floating::placed(ctx, "monitoring", vp);
        ctx.show_viewport_immediate(viewport_id(), vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "monitoring");
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                open = false;
            }
            egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(6)).show(ui, |ui| {
                let s = &out.state;
                // Cadre noir au format de l'écran de sortie, centré dans la place disponible.
                let screen = s.monitor.as_ref().filter(|m| m.width > 0 && m.height > 0).map(|m| m.height as f32 / m.width as f32).unwrap_or(9.0 / 16.0);
                let avail = ui.available_rect_before_wrap();
                let area = Rect::from_min_max(avail.min, pos2(avail.right(), (avail.bottom() - 24.0).max(avail.top() + 20.0)));
                let w = area.width().min(area.height() / screen);
                let frame = Rect::from_center_size(area.center(), vec2(w, w * screen));
                ui.painter().rect_filled(frame, 0, Color32::BLACK);
                if let Some(t) = &self.texture {
                    // L'image garde son propre format à l'intérieur du cadre.
                    let ts = t.size_vec2();
                    let k = (frame.width() / ts.x).min(frame.height() / ts.y);
                    let r = Rect::from_center_size(frame.center(), ts * k);
                    match warp.filter(|_| self.mapped) {
                        Some(g) => ui.painter().add(warped_mesh(t, frame, &g)),
                        None => ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE),
                    };
                }
                ui.allocate_rect(area, egui::Sense::hover());
                ui.horizontal(|ui| {
                    ui.add_enabled(warp.is_some(), egui::Checkbox::new(&mut self.mapped, tr("Mapping actif", "Mapping on")))
                        .on_hover_text(tr("Montre la sortie telle qu'elle part à l'écran, avec le mapping 4 coins (l'aperçu CURRENT reste toujours droit)", "Shows the output as it goes to the screen, with the 4-corner mapping (the CURRENT preview always stays straight)"))
                        .on_disabled_hover_text(tr("Aucun mapping 4 coins en service sur la sortie", "No 4-corner mapping in use on the output"));
                    ui.separator();
                    let name = s
                        .current
                        .as_ref()
                        .filter(|p| !p.starts_with("av://"))
                        .map(super::preview::file_name)
                        .unwrap_or_else(|| "—".into());
                    let col = if s.current.is_some() { if s.paused { ACCENT } else { GO } } else { TEXT_DIM };
                    ui.label(RichText::new("●").color(col));
                    ui.add(egui::Label::new(name).truncate());
                    if s.duration > 0.0 {
                        ui.label(RichText::new(format!("{} / {}", super::timefmt::fmt(s.time, s.video_fps), super::timefmt::fmt(s.duration, s.video_fps))).monospace().color(TEXT_DIM));
                    }
                });
            });
        });
        if open != self.open {
            self.open = open;
            self.sync(out);
        }
    }
}

/// Image déformée comme sur la sortie : grille de petits quadrilatères placés par le mapping.
fn warped_mesh(t: &egui::TextureHandle, frame: Rect, g: &crate::protocol::WarpGeom) -> egui::Shape {
    const N: u32 = 24;
    let mut mesh = egui::Mesh::with_texture(t.id());
    for j in 0..=N {
        for i in 0..=N {
            let (u, v) = (i as f32 / N as f32, j as f32 / N as f32);
            let [x, y] = crate::output::warp::forward(g, u, v);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: frame.min + vec2(x * frame.width(), y * frame.height()),
                uv: pos2(u, v),
                color: Color32::WHITE,
            });
        }
    }
    for j in 0..N {
        for i in 0..N {
            let a = j * (N + 1) + i;
            let (b, c, d) = (a + 1, a + N + 1, a + N + 2);
            mesh.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    egui::Shape::mesh(mesh)
}
