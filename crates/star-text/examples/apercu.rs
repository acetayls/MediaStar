//! Écrit un aperçu : cargo run -p star-text --example apercu -- sortie.png
use star_text::*;
fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "apercu-texte.png".into());
    let s = TextStyle {
        size: 9.0,
        bold: true,
        outline: 6.0,
        shadow: true,
        valign: VAlign::Bottom,
        ..TextStyle::default()
    };
    render_png(
        "Marie Dupont\nDirectrice artistique — Théâtre de l'Étoile",
        &s,
        None,
        1920,
        1080,
        out.as_ref(),
    )
    .unwrap();
}
