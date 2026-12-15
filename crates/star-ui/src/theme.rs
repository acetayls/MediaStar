//! Thème sombre des applis Star (repris de JingleStar, inspiré de QLab).

use egui::{Color32, CornerRadius, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1d);
pub const PANEL: Color32 = Color32::from_rgb(0x24, 0x24, 0x29);
pub const PANEL_HI: Color32 = Color32::from_rgb(0x2e, 0x2e, 0x35);
pub const SLOT_EMPTY: Color32 = Color32::from_rgb(0x20, 0x20, 0x24);
pub const BORDER: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x43);
pub const TEXT: Color32 = Color32::from_rgb(0xdd, 0xdd, 0xe2);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x85, 0x85, 0x90);
pub const GO: Color32 = Color32::from_rgb(0x46, 0xc8, 0x55);
pub const STOP: Color32 = Color32::from_rgb(0xd9, 0x48, 0x48);
pub const ACCENT: Color32 = Color32::from_rgb(0xf0, 0xb0, 0x30);
pub const EDIT: Color32 = Color32::from_rgb(0x4a, 0x90, 0xe2);
pub const METER_LOW: Color32 = Color32::from_rgb(0x46, 0xc8, 0x55);
pub const METER_MID: Color32 = Color32::from_rgb(0xe8, 0xc5, 0x3a);
pub const METER_HIGH: Color32 = Color32::from_rgb(0xe0, 0x45, 0x45);
/// Texte sur un fond vif (bouton en lecture).
pub const PLAYING_INK: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);

/// Famille de police du logotype (Barlow Condensed SemiBold, licence OFL).
pub fn logo_family() -> egui::FontFamily {
    egui::FontFamily::Name("logo".into())
}

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(6);
    v.extreme_bg_color = Color32::from_rgb(0x14, 0x14, 0x16);
    v.faint_bg_color = PANEL_HI;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = EDIT;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.inactive.bg_fill = PANEL_HI;
    w.inactive.weak_bg_fill = PANEL_HI;
    w.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    w.hovered.bg_fill = Color32::from_rgb(0x3a, 0x3a, 0x44);
    w.hovered.weak_bg_fill = Color32::from_rgb(0x3a, 0x3a, 0x44);
    w.active.bg_fill = Color32::from_rgb(0x45, 0x45, 0x50);
    w.active.weak_bg_fill = Color32::from_rgb(0x45, 0x45, 0x50);
    for s in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        s.corner_radius = CornerRadius::same(4);
    }
    // Toujours le thème sombre, quel que soit le réglage du système : sur un Mac en mode clair,
    // egui passait au thème clair après le démarrage (boutons et fonds de texte blancs).
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "barlow".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/BarlowCondensed-SemiBold.ttf"
        ))),
    );
    fonts.families.insert(logo_family(), vec!["barlow".into()]);
    // Flèches et symboles absents des polices d'egui (→, ↑, ★, ⚠…) : sans elle, ils venaient
    // d'une police du système, d'une autre taille et d'une autre ligne de base, ou manquaient.
    // Sous-ensemble de DejaVu Sans renommé « Star Symbols » (licence dans assets/fonts).
    fonts.font_data.insert(
        "star-symbols".into(),
        std::sync::Arc::new(
            egui::FontData::from_static(include_bytes!("../assets/fonts/StarSymbols.ttf")).tweak(
                egui::FontTweak {
                    scale: 0.85,
                    ..Default::default()
                },
            ),
        ),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("star-symbols".into());
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
    });
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
