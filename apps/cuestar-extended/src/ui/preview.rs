//! Morceaux communs des aperçus CURRENT / NEXT (Cuelist, Diaporama, Présentation) et des
//! petites boîtes de confirmation.

use egui::{vec2, Color32, Rect, RichText, Sense};
use star_ui::theme::*;
use std::path::Path;

/// Nom du fichier (sans dossier), vide s'il n'y en a pas.
pub fn file_name(p: impl AsRef<Path>) -> String {
    p.as_ref()
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Place d'un aperçu : toute la largeur, image `img` centrée dedans.
pub fn slot(ui: &mut egui::Ui, img: egui::Vec2) -> Rect {
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), img.y), Sense::hover());
    Rect::from_center_size(outer.center(), img)
}

/// Cadre de couleur autour d'un aperçu (rouge CURRENT, vert NEXT).
pub fn outline(ui: &egui::Ui, rect: Rect, color: Color32) {
    ui.painter().rect_stroke(
        rect.expand(1.0),
        3.0,
        egui::Stroke::new(2.0, color),
        egui::StrokeKind::Outside,
    );
}

/// Aperçu NEXT vide : fond noir, cadre vert. Renvoie la zone de l'image.
pub fn next_frame(ui: &mut egui::Ui, img: egui::Vec2) -> Rect {
    let rect = slot(ui, img);
    ui.painter().rect_filled(rect, 3.0, Color32::BLACK);
    outline(ui, rect, GO);
    rect
}

/// Titre « NEXT », avec le nom de ce qui suit à droite.
pub fn next_header(ui: &mut egui::Ui, name: Option<String>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("NEXT").strong().color(GO));
        if let Some(name) = name {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(name).small().color(TEXT_DIM)).truncate());
            });
        }
    });
}

/// Texte gris au centre d'un aperçu (« … », « Fin du diaporama »…).
pub fn note(ui: &egui::Ui, rect: Rect, text: &str) {
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(14.0),
        TEXT_DIM,
    );
}

/// Boîte de confirmation : titre, explication, bouton rouge et bouton d'annulation.
/// Some(true) : confirmé ; Some(false) : annulé (bouton, Échap ou clic à côté) ; None : en attente.
pub fn confirm(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    title: &str,
    body: &str,
    yes: &str,
    no: &str,
) -> Option<bool> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
        ui.set_max_width(width);
        ui.label(RichText::new(title).strong().size(16.0));
        ui.add_space(6.0);
        ui.label(body);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(RichText::new(yes).color(Color32::WHITE)).fill(STOP))
                .clicked()
            {
                answer = Some(true);
            }
            if ui.button(no).clicked() {
                answer = Some(false);
            }
        });
    });
    if answer.is_none() && modal.should_close() {
        answer = Some(false);
    }
    answer
}
