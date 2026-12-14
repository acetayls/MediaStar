//! Mode Show commun à JingleStar et CueStar : bouton de la barre du haut, cadre rouge autour de
//! la fenêtre, et confirmation pour en sortir. L'état vit dans [`star_core::show`].
//!
//! ```ignore
//! if show_mode::button(ui).clicked() { self.show_exit_asked = show_mode::toggle_or_ask(); }
//! if self.show_exit_asked { if let Some(_) = show_mode::exit_dialog(ctx, "app-show") { self.show_exit_asked = false; } }
//! show_mode::paint_frame(ctx);
//! ```

use egui::{vec2, Align, Button, Color32, Key, Layout, Response, RichText, Stroke, Ui};
use star_core::i18n::tr;
pub use star_core::show::{is_on, set};

use crate::app_bar::{BAR_BORDER, BAR_H};
use crate::icons::{self, Icon};
use crate::theme::*;

/// Rouge du mode Show (bouton allumé, cadre de la fenêtre) : plus sombre que TOUT ARRÊTER.
pub const SHOW_RED: Color32 = Color32::from_rgb(0xb4, 0x1e, 0x2a);

/// Infobulle des commandes verrouillées.
pub fn locked_tip() -> &'static str {
    tr("Verrouillé en mode Show", "Locked in Show mode")
}

/// Bouton « SHOW » de la barre du haut, rouge plein quand le mode est actif.
pub fn button(ui: &mut Ui) -> Response {
    let on = is_on();
    let ink = if on { Color32::WHITE } else { TEXT };
    let b = Button::new((
        icons::atom_with(Icon::Lock, 14.0, Some(ink)),
        RichText::new("SHOW").strong().size(14.0).color(ink),
    ))
    .fill(if on { SHOW_RED } else { PANEL_HI })
    .stroke(Stroke::new(1.0, if on { SHOW_RED } else { BAR_BORDER }))
    .corner_radius(8.0)
    .min_size(vec2(0.0, BAR_H));
    let tip = if on {
        tr(
            "Mode Show actif : l'édition est verrouillée, seuls GO, arrêts, pause, volumes et télécommandes répondent. Clic pour en sortir (confirmation).",
            "Show mode on: editing is locked, only GO, stops, pause, levels and remotes respond. Click to leave it (confirmation).",
        )
    } else {
        tr(
            "Mode Show : verrouille l'édition pendant le spectacle (suppressions, glisser-déposer, réglages, Nouveau / Ouvrir). GO, arrêts et télécommandes restent actifs.",
            "Show mode: locks editing during the show (deletions, drag and drop, settings, New / Open). GO, stops and remotes keep working.",
        )
    };
    ui.add(b).on_hover_text(tip)
}

/// Clic sur le bouton : entre tout de suite dans le mode Show ; pour en sortir, renvoie vrai
/// (la confirmation [`exit_dialog`] doit s'afficher).
pub fn toggle_or_ask() -> bool {
    if is_on() {
        true
    } else {
        set(true);
        false
    }
}

/// « Quitter le mode Show ? ». `Some(true)` : mode quitté ; `Some(false)` : on reste (Annuler,
/// Échap, clic à côté) ; `None` : la question reste affichée. Entrée ne valide pas : il faut
/// cliquer, une touche frappée par réflexe ne déverrouille rien.
pub fn exit_dialog(ctx: &egui::Context, id: &str) -> Option<bool> {
    let mut answer = None;
    let frame = egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(20)
        .corner_radius(10);
    let modal = egui::Modal::new(egui::Id::unique(id))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(r.center(), 22.0, SHOW_RED.gamma_multiply(0.25));
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(r.center(), vec2(22.0, 22.0)),
                    Icon::Lock,
                    SHOW_RED,
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(tr("Quitter le mode Show ?", "Leave Show mode?"))
                            .size(18.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(tr(
                            "L'édition redevient possible. La lecture continue.",
                            "Editing becomes possible again. Playback goes on.",
                        ))
                        .color(TEXT_DIM),
                    );
                });
            });
            ui.add_space(18.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let leave = Button::new(
                    RichText::new(tr("Quitter le mode Show", "Leave Show mode"))
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(SHOW_RED)
                .corner_radius(6)
                .min_size(vec2(160.0, 32.0));
                if ui.add(leave).clicked() {
                    answer = Some(true);
                }
                ui.add_space(4.0);
                if ui
                    .add(
                        Button::new(tr("Rester en Show", "Stay in Show"))
                            .corner_radius(6)
                            .min_size(vec2(120.0, 32.0)),
                    )
                    .clicked()
                {
                    answer = Some(false);
                }
            });
        });
    if modal.should_close() && answer.is_none() {
        answer = Some(false);
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    }
    if answer == Some(true) {
        set(false);
    }
    answer
}

/// Cadre rouge autour de la fenêtre en mode Show : l'état se voit de loin.
pub fn paint_frame(ctx: &egui::Context) {
    if !is_on() {
        return;
    }
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("show-mode-frame"),
    ));
    painter.rect_stroke(
        rect.shrink(1.5),
        0.0,
        Stroke::new(3.0, SHOW_RED),
        egui::StrokeKind::Inside,
    );
}

/// Case des Préférences : reprendre le show après un arrêt inattendu (décochée par défaut).
pub fn resume_checkbox(ui: &mut Ui, file: &mut star_core::show::ShowFile) {
    let mut on = file.resume();
    let resp = ui.checkbox(&mut on, tr("Reprendre le show après un arrêt inattendu", "Resume the show after an unexpected shutdown")).on_hover_text(tr(
        "Si l'appli s'arrête brutalement en mode Show (plantage, coupure de courant), elle repart au lancement suivant directement sur la dernière session, en mode Show, avec le même cue en attente. Rien ne se relance tout seul.",
        "If the app stops abruptly in Show mode (crash, power cut), the next launch goes straight back to the last session, in Show mode, with the same cue on standby. Nothing restarts by itself.",
    ));
    if resp.changed() {
        file.set_resume(on);
    }
}

/// Bandeau affiché après une reprise.
pub fn recovered_message() -> &'static str {
    tr(
        "Reprise après un arrêt inattendu : session rouverte en mode Show, cue en attente retrouvé. Rien n'a été relancé.",
        "Resumed after an unexpected shutdown: session reopened in Show mode, standby cue restored. Nothing was restarted.",
    )
}
