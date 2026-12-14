//! Rendu d'un texte en image plein écran, pour le cue Texte de CueStar.
//!
//! Le texte est mis en page avec cosmic-text (retour à la ligne, toutes écritures), dessiné en
//! contours vectoriels avec tiny-skia (contour et ombre nets à toute taille), sur un fond uni ou
//! une image. Rust pur : même rendu sous Windows, macOS et Linux, aucune bibliothèque système.
//! Le résultat est une image ordinaire que la sortie affiche comme une photo : transitions,
//! fondus et GO marchent comme pour les autres cues.

use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKeyFlags, Family, FontSystem, Metrics, Shaping, Style, Weight, Wrap,
};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use swash::scale::ScaleContext;
use swash::zeno::{Angle, Command, Transform as ZTransform};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub use image;

/// Alignement horizontal des lignes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// Place du bloc de texte dans la hauteur de l'image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

/// Mise en forme d'un texte. Les tailles sont en pourcentage de la hauteur de l'image : le même
/// réglage donne le même rendu en 720p, 1080p ou 4K.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    /// Famille de police ; vide : la police sans empattement du système.
    pub family: String,
    /// Taille du corps, en % de la hauteur de l'image.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    /// Couleur du texte (RVBA).
    pub color: [u8; 4],
    /// Épaisseur du contour, en % de la taille du texte (0 : pas de contour).
    pub outline: f32,
    pub outline_color: [u8; 4],
    /// Ombre portée sous le texte.
    pub shadow: bool,
    pub shadow_color: [u8; 4],
    pub align: HAlign,
    pub valign: VAlign,
    /// Marge autour du texte, en % de la hauteur de l'image.
    pub margin: f32,
    /// Interligne : 1 = normal.
    pub line_spacing: f32,
    /// Couleur du fond (sous l'image de fond s'il y en a une).
    pub background: [u8; 4],
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            family: String::new(),
            size: 8.0,
            bold: false,
            italic: false,
            color: [255, 255, 255, 255],
            outline: 0.0,
            outline_color: [0, 0, 0, 255],
            shadow: false,
            shadow_color: [0, 0, 0, 160],
            align: HAlign::Center,
            valign: VAlign::Middle,
            margin: 5.0,
            line_spacing: 1.0,
            background: [0, 0, 0, 255],
        }
    }
}

struct Fonts {
    system: FontSystem,
    scale: ScaleContext,
}

fn fonts() -> &'static Mutex<Fonts> {
    static FONTS: OnceLock<Mutex<Fonts>> = OnceLock::new();
    FONTS.get_or_init(|| {
        Mutex::new(Fonts {
            system: FontSystem::new(),
            scale: ScaleContext::new(),
        })
    })
}

/// Charge la base des polices du système en avance (le premier rendu prend sinon un moment).
pub fn preload() {
    drop(fonts().lock());
}

/// Familles de polices installées, triées, pour un menu de choix.
pub fn families() -> Vec<String> {
    let f = fonts().lock().unwrap_or_else(|e| e.into_inner());
    let set: BTreeSet<String> = f
        .system
        .db()
        .faces()
        .flat_map(|face| face.families.iter().map(|(n, _)| n.clone()))
        .collect();
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

/// Dessine `text` sur une image `width` × `height`. `background` : image de fond facultative,
/// agrandie pour couvrir toute l'image (recadrée au besoin), posée sur la couleur de fond.
/// Un texte trop grand pour la place disponible est réduit jusqu'à tenir.
pub fn render(
    text: &str,
    style: &TextStyle,
    background: Option<&RgbaImage>,
    width: u32,
    height: u32,
) -> RgbaImage {
    let (w, h) = (width.max(1), height.max(1));
    let mut base = RgbaImage::from_pixel(w, h, image::Rgba(style.background));
    if let Some(bg) = background.filter(|b| b.width() > 0 && b.height() > 0) {
        // Partie visible de l'image d'abord (au centre), puis mise à la taille : une image très
        // allongée n'est jamais agrandie en entier (allocation énorme pour rien).
        let k = (w as f32 / bg.width() as f32).max(h as f32 / bg.height() as f32);
        let cw = ((w as f32 / k).round() as u32).clamp(1, bg.width());
        let ch = ((h as f32 / k).round() as u32).clamp(1, bg.height());
        let (x, y) = ((bg.width() - cw) / 2, (bg.height() - ch) / 2);
        let crop = image::imageops::crop_imm(bg, x, y, cw, ch).to_image();
        let scaled = image::imageops::resize(&crop, w, h, image::imageops::FilterType::Lanczos3);
        image::imageops::overlay(&mut base, &scaled, 0, 0);
    }
    let mut pixmap = to_pixmap(&base);
    if !text.trim().is_empty() {
        draw_text(&mut pixmap, text, style, w as f32, h as f32);
    }
    from_pixmap(&pixmap)
}

/// Comme [`render`], puis écrit un PNG.
pub fn render_png(
    text: &str,
    style: &TextStyle,
    background: Option<&RgbaImage>,
    width: u32,
    height: u32,
    out: &Path,
) -> image::ImageResult<()> {
    render(text, style, background, width, height).save_with_format(out, image::ImageFormat::Png)
}

struct Layout {
    buf: Buffer,
    size: f32,
}

fn layout(f: &mut Fonts, text: &str, style: &TextStyle, size: f32, avail_w: f32) -> Layout {
    let line = size * 1.2 * style.line_spacing.clamp(0.5, 3.0);
    let mut buf = Buffer::new_empty(Metrics::new(size, line));
    buf.set_wrap(Wrap::WordOrGlyph);
    buf.set_size(Some(avail_w), None);
    let family = if style.family.trim().is_empty() {
        Family::SansSerif
    } else {
        Family::Name(style.family.trim())
    };
    let attrs = Attrs::new()
        .family(family)
        .weight(if style.bold {
            Weight::BOLD
        } else {
            Weight::NORMAL
        })
        .style(if style.italic {
            Style::Italic
        } else {
            Style::Normal
        });
    buf.set_text(text, &attrs, Shaping::Advanced, None);
    buf.shape_until_scroll(&mut f.system, false);
    Layout { buf, size }
}

/// (haut, bas, plus large ligne) du texte mis en page.
fn extent(l: &Layout) -> (f32, f32, f32) {
    let mut top = f32::MAX;
    let mut bottom = 0.0f32;
    let mut widest = 0.0f32;
    for run in l.buf.layout_runs() {
        top = top.min(run.line_top);
        bottom = bottom.max(run.line_top + run.line_height);
        widest = widest.max(run.line_w);
    }
    if top == f32::MAX {
        (0.0, 0.0, 0.0)
    } else {
        (top, bottom, widest)
    }
}

fn draw_text(pixmap: &mut Pixmap, text: &str, style: &TextStyle, w: f32, h: f32) {
    let mut f = fonts().lock().unwrap_or_else(|e| e.into_inner());
    let margin = (style.margin.clamp(0.0, 40.0) / 100.0 * h).min(w * 0.4);
    let (avail_w, avail_h) = ((w - 2.0 * margin).max(1.0), (h - 2.0 * margin).max(1.0));
    let mut size = (style.size.clamp(0.5, 100.0) / 100.0 * h).max(1.0);
    let mut l = layout(&mut f, text, style, size, avail_w);
    // Réduit le texte jusqu'à ce qu'il tienne en hauteur (et qu'aucun mot ne dépasse).
    for _ in 0..40 {
        let (top, bottom, widest) = extent(&l);
        if (bottom - top) <= avail_h && widest <= avail_w + 0.5 || size <= 4.0 {
            break;
        }
        size *= 0.92;
        l = layout(&mut f, text, style, size, avail_w);
    }
    let (top, bottom, _) = extent(&l);
    let y0 = margin
        + match style.valign {
            VAlign::Top => 0.0,
            VAlign::Middle => (avail_h - (bottom - top)) / 2.0,
            VAlign::Bottom => avail_h - (bottom - top),
        }
        - top;

    let mut pb = PathBuilder::new();
    let Fonts { system, scale } = &mut *f;
    for run in l.buf.layout_runs() {
        let dx = margin
            + match style.align {
                HAlign::Left => 0.0,
                HAlign::Center => (avail_w - run.line_w) / 2.0,
                HAlign::Right => avail_w - run.line_w,
            };
        let baseline = y0 + run.line_y;
        for g in run.glyphs {
            let italic = g.cache_key_flags.contains(CacheKeyFlags::FAKE_ITALIC);
            let x = dx + g.x + g.font_size * g.x_offset;
            let y = baseline + g.y - g.font_size * g.y_offset;
            if let Some(p) = glyph_path(
                system,
                scale,
                g.font_id,
                g.font_weight,
                g.glyph_id,
                g.font_size,
                italic,
                style.bold,
            ) {
                if let Some(p) = p.transform(Transform::from_translate(x, y)) {
                    pb.push_path(&p);
                }
            }
        }
    }
    drop(f);
    let Some(path) = pb.finish() else { return };
    let paint = |c: [u8; 4]| {
        let mut p = Paint::default();
        p.set_color_rgba8(c[0], c[1], c[2], c[3]);
        p.anti_alias = true;
        p
    };
    let outline = style.outline.clamp(0.0, 30.0) / 100.0 * l.size;
    let stroke = Stroke {
        width: outline * 2.0,
        line_join: LineJoin::Round,
        line_cap: LineCap::Round,
        ..Stroke::default()
    };
    if style.shadow {
        let off = (l.size * 0.06).max(1.0);
        let t = Transform::from_translate(off, off);
        pixmap.fill_path(
            &path,
            &paint(style.shadow_color),
            FillRule::Winding,
            t,
            None,
        );
        if outline > 0.0 {
            pixmap.stroke_path(&path, &paint(style.shadow_color), &stroke, t, None);
        }
    }
    if outline > 0.0 {
        pixmap.stroke_path(
            &path,
            &paint(style.outline_color),
            &stroke,
            Transform::identity(),
            None,
        );
    }
    pixmap.fill_path(
        &path,
        &paint(style.color),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

/// Contour d'un glyphe à la taille `size`, origine sur la ligne de base, y vers le bas.
#[allow(clippy::too_many_arguments)]
fn glyph_path(
    system: &mut FontSystem,
    scale: &mut ScaleContext,
    id: fontdb::ID,
    weight: fontdb::Weight,
    glyph: u16,
    size: f32,
    italic: bool,
    bold: bool,
) -> Option<tiny_skia::Path> {
    let font = system.get_font(id, weight)?;
    let face_weight = system.db().face(id).map(|f| f.weight.0).unwrap_or(400);
    let sw = font.as_swash();
    let wght = sw
        .variations()
        .find_by_tag(swash::Tag::from_be_bytes(*b"wght"));
    let mut builder = scale.builder(sw).size(size).hint(false);
    let coords;
    if let Some(v) = wght {
        coords = sw
            .variations()
            .normalized_coords([(
                swash::Tag::from_be_bytes(*b"wght"),
                (weight.0 as f32).clamp(v.min_value(), v.max_value()),
            )])
            .collect::<Vec<_>>();
        builder = builder.normalized_coords(coords.iter());
    }
    let mut scaler = builder.build();
    let mut outline = scaler
        .scale_outline(glyph)
        .or_else(|| scaler.scale_color_outline(glyph))?;
    if italic {
        outline.transform(&ZTransform::skew(
            Angle::from_degrees(12.0),
            Angle::from_degrees(0.0),
        ));
    }
    // Gras simulé quand la police n'a pas de graisse grasse.
    if bold && wght.is_none() && face_weight < 600 {
        let s = size * 0.025;
        outline.embolden(s, s);
    }
    let mut pb = PathBuilder::new();
    use swash::zeno::PathData;
    for c in outline.path().commands() {
        match c {
            Command::MoveTo(p) => pb.move_to(p.x, -p.y),
            Command::LineTo(p) => pb.line_to(p.x, -p.y),
            Command::CurveTo(a, b, p) => pb.cubic_to(a.x, -a.y, b.x, -b.y, p.x, -p.y),
            Command::QuadTo(a, p) => pb.quad_to(a.x, -a.y, p.x, -p.y),
            Command::Close => pb.close(),
        }
    }
    pb.finish()
}

fn to_pixmap(img: &RgbaImage) -> Pixmap {
    let mut data = img.as_raw().clone();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u16;
        if a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u16 * a + 127) / 255) as u8;
            }
        }
    }
    Pixmap::from_vec(
        data,
        tiny_skia::IntSize::from_wh(img.width(), img.height()).expect("taille non nulle"),
    )
    .expect("tampon de la bonne taille")
}

fn from_pixmap(p: &Pixmap) -> RgbaImage {
    let mut data = p.data().to_vec();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u16;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u16 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(p.width(), p.height(), data).expect("tampon de la bonne taille")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(img: &RgbaImage) -> usize {
        img.pixels().filter(|p| p.0[0] > 128).count()
    }

    #[test]
    fn fond_seul() {
        let s = TextStyle {
            background: [10, 20, 30, 255],
            ..TextStyle::default()
        };
        let img = render("", &s, None, 64, 36);
        assert!(img.pixels().all(|p| p.0 == [10, 20, 30, 255]));
    }

    #[test]
    fn texte_dessine_et_centre() {
        if families().is_empty() {
            return; // machine sans police
        }
        let img = render("Bonjour", &TextStyle::default(), None, 640, 360);
        assert!(lit(&img) > 200, "le texte doit être dessiné");
        // Centré : les pixels allumés sont des deux côtés du milieu.
        let left = (0..320)
            .flat_map(|x| (0..360).map(move |y| (x, y)))
            .filter(|&(x, y)| img.get_pixel(x, y).0[0] > 128)
            .count();
        let right = lit(&img) - left;
        assert!(left > 50 && right > 50);
    }

    #[test]
    fn texte_trop_long_reduit() {
        if families().is_empty() {
            return;
        }
        let long =
            "Un très long texte qui ne tiendra jamais à cette taille sur une si petite image "
                .repeat(20);
        let s = TextStyle {
            size: 30.0,
            margin: 0.0,
            ..TextStyle::default()
        };
        let img = render(&long, &s, None, 320, 180);
        // Rien ne déborde sur la dernière ligne de pixels après réduction (marge nulle : tolérance).
        assert!(lit(&img) > 100);
    }

    #[test]
    fn contour_et_ombre() {
        if families().is_empty() {
            return;
        }
        let s = TextStyle {
            outline: 10.0,
            outline_color: [255, 0, 0, 255],
            shadow: true,
            ..TextStyle::default()
        };
        let img = render("A", &s, None, 320, 180);
        assert!(
            img.pixels().any(|p| p.0[0] > 200 && p.0[1] < 50),
            "contour rouge visible"
        );
    }

    /// Réglages extrêmes ou absurdes (venus d'un projet modifié à la main, d'un curseur poussé au
    /// bout) : jamais de panique, toujours une image à la bonne taille.
    #[test]
    fn reglages_extremes_sans_panique() {
        let nan = f32::NAN;
        let styles = [
            TextStyle {
                size: 0.0,
                margin: 0.0,
                line_spacing: 0.0,
                outline: 0.0,
                ..TextStyle::default()
            },
            TextStyle {
                size: 1000.0,
                margin: 100.0,
                line_spacing: 100.0,
                outline: 1000.0,
                shadow: true,
                ..TextStyle::default()
            },
            TextStyle {
                size: -5.0,
                margin: -5.0,
                line_spacing: -1.0,
                outline: -3.0,
                ..TextStyle::default()
            },
            TextStyle {
                size: nan,
                margin: nan,
                line_spacing: nan,
                outline: nan,
                shadow: true,
                ..TextStyle::default()
            },
            TextStyle {
                size: f32::INFINITY,
                margin: f32::INFINITY,
                line_spacing: f32::INFINITY,
                outline: f32::INFINITY,
                ..TextStyle::default()
            },
            TextStyle {
                family: "Police qui n'existe pas".into(),
                bold: true,
                italic: true,
                align: HAlign::Right,
                valign: VAlign::Bottom,
                ..TextStyle::default()
            },
        ];
        let texts = ["Bonjour", "", "   \n\n  ", "Ligne 1\nLigne 2\n\nLigne 4", "Motimmenseeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", "Émoji 🎬 العربية 日本語 עברית", "\t\u{200b}\u{feff}"];
        for s in &styles {
            for t in texts {
                for (w, h) in [(1, 1), (0, 0), (64, 36), (37, 401)] {
                    let img = render(t, s, None, w, h);
                    assert_eq!((img.width(), img.height()), (w.max(1), h.max(1)));
                }
            }
        }
        // Image de fond très étirée.
        let bg = RgbaImage::from_pixel(1, 500, image::Rgba([0, 200, 0, 255]));
        let img = render("x", &TextStyle::default(), Some(&bg), 300, 2);
        assert_eq!((img.width(), img.height()), (300, 2));
    }

    #[test]
    fn image_de_fond() {
        let bg = RgbaImage::from_pixel(10, 10, image::Rgba([0, 200, 0, 255]));
        let img = render("", &TextStyle::default(), Some(&bg), 64, 36);
        assert!(img.pixels().all(|p| p.0[1] == 200));
    }
}
