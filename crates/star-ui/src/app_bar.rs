//! Barre du haut commune aux applis Star : même hauteur, même logo, même nom, mêmes onglets
//! et mêmes boutons partout (la version est dans l'aide). Chaque appli y ajoute ses propres boutons.
//! Style choisi le 30/11/2026 : barre de 56 px en trois zones (l'appli et le projet à gauche, les
//! onglets au centre, les réglages et le gros bouton rouge à droite), commandes de 40 px cadrées,
//! onglet actif en jaune plein, texte noir.
//!
//! ```ignore
//! app_bar::show(ui, |ui| {
//!     ui.horizontal_centered(|ui| {
//!         app_bar::identity(ui, Logo::Cue, "CueStar", false);
//!         app_bar::tabs(ui, &mut self.tab, &[(Tab::A, "A"), (Tab::B, "B")], app_bar::TAB_WIDTH);
//!     });
//! });
//! ```

use egui::text::{LayoutJob, TextFormat};
use egui::{vec2, Align, Button, Color32, FontId, Margin, Response, RichText, Stroke, Ui};

use crate::icons::{self, Icon};
use crate::theme::*;
use crate::widgets;

/// Cadre des commandes de la barre, plus visible que la bordure des panneaux.
pub const BAR_BORDER: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x54);
/// Fond du bloc d'onglets.
const TABS_BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x16);
/// Texte des onglets non choisis : clair, lisible de loin.
const TAB_INK: Color32 = Color32::from_rgb(0xd0, 0xd0, 0xd8);

/// Hauteur de la barre.
pub const HEIGHT: f32 = 56.0;
/// Hauteur commune des commandes de la barre (boutons, icônes, bloc d'onglets).
pub const BAR_H: f32 = 40.0;
/// Côté du logo.
pub const LOGO_SIZE: f32 = 26.0;
/// Taille du nom de l'appli (police du logo).
pub const NAME_SIZE: f32 = 22.0;
/// Hauteur d'un onglet dans son bloc (le bloc fait [`BAR_H`]).
pub const TAB_HEIGHT: f32 = 32.0;
/// Largeur d'un onglet.
pub const TAB_WIDTH: f32 = 120.0;
/// Largeur d'un onglet quand la fenêtre est étroite.
pub const TAB_WIDTH_COMPACT: f32 = 96.0;

/// Logo de l'appli : la petite variante de son icône.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logo {
    /// JingleStar : casque.
    Jingle,
    /// CueStar : lecture.
    Cue,
    /// OldStar : fader et signal sans fil.
    Tablet,
    /// SweepStar : réponse impulsionnelle.
    Impulse,
    /// MediaStar : les trois modules et l'étoile.
    Media,
}

/// Le panneau du haut, fond `PANEL`, marges 14 × 8, filet en bas. `add` y place le contenu.
pub fn show<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Panel::top("toolbar")
        .exact_size(HEIGHT)
        .frame(
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(Margin::symmetric(14, 8))
                .stroke(Stroke::new(1.0, BORDER)),
        )
        .show(ui, add)
        .inner
}

/// Dessine le logo seul, à la taille donnée.
pub fn logo(ui: &mut Ui, logo: Logo, size: f32) -> Response {
    match logo {
        Logo::Jingle => widgets::logo_mark(ui, size),
        Logo::Cue => widgets::logo_mark_play(ui, size),
        Logo::Tablet => widgets::logo_mark_fader(ui, size),
        Logo::Impulse => widgets::logo_mark_impulse(ui, size),
        Logo::Media => widgets::logo_mark_media(ui, size),
    }
}

/// Logo et nom (« Star » en jaune), à gauche de la barre. La version n'est pas affichée ici
/// mais dans l'aide. `compact` : le logo seul, le nom dans l'infobulle (fenêtre étroite).
pub fn identity(ui: &mut Ui, which: Logo, name: &str, compact: bool) -> Response {
    let resp = logo(ui, which, LOGO_SIZE).on_hover_text(name);
    if compact {
        return resp;
    }
    ui.add_space(6.0);
    let (head, tail) = match name.strip_suffix("Star") {
        Some(h) => (h, "Star"),
        None => (name, ""),
    };
    let font = FontId::new(NAME_SIZE, logo_family());
    let mut job = LayoutJob::default();
    job.append(
        head,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: TEXT,
            valign: Align::Center,
            ..Default::default()
        },
    );
    job.append(
        tail,
        0.0,
        TextFormat {
            font_id: font,
            color: ACCENT,
            valign: Align::Center,
            ..Default::default()
        },
    );
    ui.add(
        egui::Label::new(job)
            .wrap_mode(egui::TextWrapMode::Extend)
            .selectable(false),
    );
    resp
}

/// Largeur du bloc d'onglets dessiné par [`tabs`] pour `n` onglets.
pub fn tabs_width(n: usize, width: f32) -> f32 {
    n as f32 * width + n.saturating_sub(1) as f32 * 3.0 + 8.0
}

/// Les onglets : un bloc sombre cadré, l'onglet choisi en jaune plein, texte noir ; `width` par
/// onglet. Vrai si l'onglet choisi a changé.
pub fn tabs<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: &mut T,
    items: &[(T, &str)],
    width: f32,
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(TABS_BG)
        .stroke(Stroke::new(1.0, BAR_BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (tab, label) in items {
                let on = *current == *tab;
                let text =
                    RichText::new(*label)
                        .size(14.0)
                        .color(if on { PLAYING_INK } else { TAB_INK });
                let button = Button::new(if on { text.strong() } else { text })
                    .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(6.0)
                    .min_size(vec2(width, TAB_HEIGHT));
                if ui.add(button).clicked() && !on {
                    *current = *tab;
                    changed = true;
                }
            }
        });
    changed
}

/// Un module à bascule à côté des onglets (Texte de CueStar) : cadré de jaune quand il est
/// affiché ; renvoie sa réponse pour l'infobulle.
pub fn toggle_tab(ui: &mut Ui, on: &mut bool, label: &str, width: f32) -> Response {
    let ink = if *on {
        Color32::from_rgb(0xf0, 0xc8, 0x60)
    } else {
        TEXT
    };
    let button = Button::new(RichText::new(label).size(14.0).color(ink))
        .fill(if *on {
            Color32::from_rgba_unmultiplied(0xf0, 0xb0, 0x30, 36)
        } else {
            PANEL_HI
        })
        .stroke(Stroke::new(1.0, if *on { ACCENT } else { BAR_BORDER }))
        .corner_radius(8.0)
        .min_size(vec2(width, BAR_H));
    let resp = ui.add(button);
    if resp.clicked() {
        *on = !*on;
    }
    resp
}

/// Bouton à icône seule (Préférences, Télécommandes, Aide…), 40 × 40 cadré, en jaune quand sa
/// fenêtre est ouverte ; le nom est dans l'infobulle.
pub fn icon_button(ui: &mut Ui, icon: Icon, open: bool, tip: &str) -> Response {
    let ink = if open { PLAYING_INK } else { TEXT };
    let button = Button::new(icons::atom_with(icon, 18.0, Some(ink)))
        .fill(if open { ACCENT } else { PANEL_HI })
        .stroke(Stroke::new(1.0, BAR_BORDER))
        .corner_radius(8.0)
        .min_size(vec2(BAR_H, BAR_H));
    ui.add(button).on_hover_text(tip)
}

/// Bouton texte de la barre (Monitoring, Playlist, Quitter…), 40 px cadré, en jaune quand il est
/// allumé.
pub fn text_button<'a>(text: &str, on: bool) -> Button<'a> {
    Button::new(
        RichText::new(text)
            .size(13.0)
            .color(if on { PLAYING_INK } else { TEXT }),
    )
    .fill(if on { ACCENT } else { PANEL_HI })
    .stroke(Stroke::new(1.0, BAR_BORDER))
    .corner_radius(8.0)
    .min_size(vec2(0.0, BAR_H))
}

/// Bouton « Enregistrer » : icône et nom (l'icône seule si `compact`), en jaune quand il y a des
/// modifications non enregistrées.
pub fn save_button(ui: &mut Ui, label: &str, modified: bool, compact: bool, tip: &str) -> Response {
    let ink = if modified { PLAYING_INK } else { TEXT };
    let text = if compact {
        RichText::new("💾").size(15.0)
    } else {
        RichText::new(format!("💾  {label}")).size(13.0)
    };
    let button = Button::new(text.color(ink))
        .fill(if modified { ACCENT } else { PANEL_HI })
        .stroke(Stroke::new(1.0, BAR_BORDER))
        .corner_radius(6.0)
        .min_size(vec2(0.0, 32.0));
    ui.add(button).on_hover_text(tip)
}

/// Gros bouton rouge à droite de la barre (TOUT ARRÊTER, ARRÊTER…), 40 px de haut.
pub fn red_button<'a>(text: &str, width: f32) -> Button<'a> {
    Button::new((
        icons::atom_colored(Icon::Stop, Color32::WHITE),
        RichText::new(text)
            .strong()
            .size(15.0)
            .color(Color32::WHITE),
    ))
    .fill(STOP)
    .corner_radius(8.0)
    .min_size(vec2(width, BAR_H))
}

/// Espace à laisser pour que le bloc qui suit (`block_w` de large) soit centré sur `center_x`
/// (le milieu de la barre), sans empiéter sur les `keep_right` pixels gardés pour la droite.
pub fn space_to_center(ui: &mut Ui, center_x: f32, block_w: f32, keep_right: f32) {
    let want = center_x - block_w / 2.0 - ui.cursor().min.x;
    let room = ui.available_width() - block_w - keep_right;
    ui.add_space(want.min(room).max(12.0));
}
