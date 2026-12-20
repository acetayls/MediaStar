//! Réglage du cadrage d'une image sur la sortie : ajustement, taille, position et rognage.
//! Partagé par le Diaporama (par média) et la Présentation (toutes les diapositives).

use crate::protocol::{Fit, Framing};
use egui::RichText;
use star_core::i18n::tr;
use star_ui::theme::*;

/// Tailles pour régler le cadrage en pixels : image d'origine et écran de sortie.
#[derive(Clone, Copy)]
pub struct Pixels {
    pub image: egui::Vec2,
    pub screen: egui::Vec2,
    /// Ajustement du module, pour un élément qui n'a pas le sien.
    pub module_fit: Fit,
}

/// Taille de l'image affichée sur l'écran (rognage, ajustement, puis taille), dans l'unité de
/// `screen`. Même calcul que la sortie (mpv : `video-crop`, `panscan`, `video-zoom`).
pub fn display_size(image: egui::Vec2, screen: egui::Vec2, f: &Framing) -> egui::Vec2 {
    let [l, t, r, b] = f.crop_clamped();
    let img = egui::vec2(image.x * (1.0 - l - r), image.y * (1.0 - t - b));
    let contain = (screen.x / img.x.max(1.0)).min(screen.y / img.y.max(1.0));
    let cover = (screen.x / img.x.max(1.0)).max(screen.y / img.y.max(1.0));
    let k = match f.fit.unwrap_or(Fit::Contain) {
        Fit::Contain => contain,
        Fit::Cover => cover,
        Fit::Auto => {
            let (ia, sa) = (img.x / img.y.max(1.0), screen.x / screen.y.max(1.0));
            if ((ia - sa) / sa).abs() < 0.2 {
                cover
            } else {
                contain
            }
        }
    };
    let scale = if f.scale.is_finite() {
        f.scale.clamp(0.1, 10.0)
    } else {
        1.0
    };
    img * k * scale
}

/// Place de l'image cadrée dans `screen`, comme sur la sortie (aperçus NEXT) : rognage, rotation,
/// ajustement (`fit` si le cadrage n'a pas le sien), taille, puis décalage. `image` : taille
/// d'origine. Renvoie le rectangle à dessiner (avant rotation autour de son centre) et la zone
/// de la texture (rognage).
pub fn framed_geom(
    screen: egui::Rect,
    image: egui::Vec2,
    f: Option<&Framing>,
    fit: Fit,
    rot: u16,
) -> (egui::Rect, egui::Rect) {
    let f = f.copied().unwrap_or_default();
    let f = Framing {
        fit: Some(f.fit.unwrap_or(fit)),
        ..f
    };
    let [l, t, r, b] = f.crop_clamped();
    let quarter = rot % 180 == 90;
    let cropped = egui::vec2(image.x * (1.0 - l - r), image.y * (1.0 - t - b));
    let shown = if quarter {
        egui::vec2(cropped.y, cropped.x)
    } else {
        cropped
    };
    let size = display_size(
        shown,
        screen.size(),
        &Framing {
            crop: [0.0; 4],
            ..f
        },
    );
    let pan = f.pan.map(|v| {
        if v.is_finite() {
            v.clamp(-2.0, 2.0)
        } else {
            0.0
        }
    });
    let center = screen.center() + egui::vec2(pan[0] * size.x, pan[1] * size.y);
    let drawn = if quarter {
        egui::vec2(size.y, size.x)
    } else {
        size
    };
    let uv = egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(1.0 - r, 1.0 - b));
    (egui::Rect::from_center_size(center, drawn), uv)
}

/// Dessine l'image cadrée comme sur la sortie, coupée aux bords de `screen` (voir `framed_geom`).
pub fn paint_framed(
    painter: &egui::Painter,
    tex: &egui::TextureHandle,
    screen: egui::Rect,
    image: egui::Vec2,
    f: Option<&Framing>,
    fit: Fit,
    rot: u16,
) {
    let (rect, uv) = framed_geom(screen, image, f, fit, rot);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    mesh.add_rect_with_uv(rect, uv, egui::Color32::WHITE);
    if rot % 360 != 0 {
        mesh.rotate(
            egui::emath::Rot2::from_angle((rot as f32).to_radians()),
            rect.center(),
        );
    }
    painter
        .with_clip_rect(screen.intersect(painter.clip_rect()))
        .add(egui::Shape::mesh(mesh));
}

/// Unité choisie (pixels ou pour cent), gardée pour toutes les fenêtres de cadrage.
fn unit_px(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| *d.get_persisted_mut_or(egui::Id::unique("cuestar-framing-px"), false))
}

fn set_unit_px(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_persisted(egui::Id::unique("cuestar-framing-px"), on));
}

/// Éditeur de cadrage. `inherit` : (module, ajustement du module) proposé comme premier choix
/// (« comme le diaporama ») ; None : réglage global, un des trois ajustements est imposé.
/// `px` : tailles connues, le réglage peut se faire en pixels. Renvoie vrai si un réglage a changé.
pub fn editor(
    ui: &mut egui::Ui,
    id: &str,
    f: &mut Framing,
    inherit: Option<(&str, &str)>,
    px: Option<Pixels>,
) -> bool {
    let mut changed = false;
    let mut in_px = unit_px(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(tr("Unités", "Units"));
        let r1 = ui.selectable_label(!in_px, "%").on_hover_text(tr(
            "Position en % de l'image affichée, rognage en % de l'image",
            "Position in % of the displayed picture, crop in % of the picture",
        ));
        let r2 = ui
            .add_enabled(
                px.is_some(),
                egui::Button::selectable(in_px && px.is_some(), "px"),
            )
            .on_hover_text(tr(
                "Position en pixels de l'écran de sortie, rognage en pixels de l'image d'origine",
                "Position in output screen pixels, crop in source picture pixels",
            ))
            .on_disabled_hover_text(tr(
                "Taille de l'image pas encore connue",
                "Picture size not known yet",
            ));
        if r1.clicked() {
            in_px = false;
            set_unit_px(ui.ctx(), false);
        }
        if r2.clicked() {
            in_px = true;
            set_unit_px(ui.ctx(), true);
        }
    });
    ui.add_space(4.0);
    let px = px.filter(|_| in_px);
    egui::Grid::new(id).num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label(tr("Ajustement", "Fit"));
        ui.vertical(|ui| {
            if let Some((module, fit)) = inherit {
                changed |= ui.radio_value(&mut f.fit, None, trf!("Comme {module} ({fit})", "Same as {module} ({fit})")).changed();
            } else if f.fit.is_none() {
                f.fit = Some(Fit::Contain);
            }
            for k in Fit::ALL {
                changed |= ui.radio_value(&mut f.fit, Some(k), k.label()).changed();
            }
        });
        ui.end_row();

        ui.label(tr("Taille", "Size")).on_hover_text(tr("Agrandit ou réduit l'image, autour de son centre", "Enlarges or shrinks the picture around its centre"));
        ui.horizontal(|ui| {
            let mut pct = f.scale * 100.0;
            if ui.add(egui::Slider::new(&mut pct, 25.0..=400.0).logarithmic(true).suffix(" %").fixed_decimals(0)).changed() {
                f.scale = pct / 100.0;
                changed = true;
            }
            if let Some(p) = px {
                let d = display_size(p.image, p.screen, &with_fit(f, p.module_fit));
                ui.label(RichText::new(format!("{:.0} × {:.0} px", d.x, d.y)).small().color(TEXT_DIM));
            }
        });
        ui.end_row();

        ui.label("Position").on_hover_text(if px.is_some() { tr("Décale l'image, en pixels de l'écran de sortie", "Shifts the picture, in output screen pixels") } else { tr("Décale l'image, en % de sa taille à l'écran", "Shifts the picture, in % of its size on screen") });
        ui.vertical(|ui| match px {
            Some(p) => {
                let d = display_size(p.image, p.screen, &with_fit(f, p.module_fit));
                changed |= px_slider(ui, &mut f.pan[0], d.x, -1.0..=1.0, tr("← gauche · droite →", "← left · right →"));
                changed |= px_slider(ui, &mut f.pan[1], d.y, -1.0..=1.0, tr("↑ haut · bas ↓", "↑ up · down ↓"));
            }
            None => {
                changed |= pct_slider(ui, &mut f.pan[0], -100.0..=100.0, tr("← gauche · droite →", "← left · right →"));
                changed |= pct_slider(ui, &mut f.pan[1], -100.0..=100.0, tr("↑ haut · bas ↓", "↑ up · down ↓"));
            }
        });
        ui.end_row();

        ui.label(tr("Rognage", "Crop")).on_hover_text(if px.is_some() { tr("Coupe les bords de l'image, en pixels de l'image d'origine (45 % au plus de chaque côté)", "Cuts the picture edges, in source picture pixels (45 % at most on each side)") } else { tr("Coupe les bords de l'image (45 % au plus de chaque côté)", "Cuts the picture edges (45 % at most on each side)") });
        egui::Grid::new((id, "crop")).num_columns(4).spacing([6.0, 4.0]).show(ui, |ui| {
            for (i, name) in [tr("Gauche", "Left"), tr("Haut", "Top"), tr("Droite", "Right"), tr("Bas", "Bottom")].into_iter().enumerate() {
                ui.label(RichText::new(name).color(TEXT_DIM));
                changed |= match px {
                    Some(p) => px_slider(ui, &mut f.crop[i], if i % 2 == 0 { p.image.x } else { p.image.y }, 0.0..=0.45, ""),
                    None => pct_slider(ui, &mut f.crop[i], 0.0..=45.0, ""),
                };
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.end_row();
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !f.is_neutral(),
                egui::Button::new(tr(
                    "Réinitialiser taille, position et rognage",
                    "Reset size, position and crop",
                )),
            )
            .clicked()
        {
            *f = Framing {
                fit: f.fit,
                ..Framing::default()
            };
            changed = true;
        }
    });
    changed
}

/// Cadrage avec l'ajustement du module à la place de « comme le module ».
fn with_fit(f: &Framing, module_fit: Fit) -> Framing {
    Framing {
        fit: Some(f.fit.unwrap_or(module_fit)),
        ..*f
    }
}

/// Curseur en pixels d'une fraction de `full` pixels (bornes en fractions).
fn px_slider(
    ui: &mut egui::Ui,
    v: &mut f32,
    full: f32,
    range: std::ops::RangeInclusive<f32>,
    text: &str,
) -> bool {
    let full = full.max(1.0);
    let mut p = (*v * full).round();
    let lo = (range.start() * full).round();
    let hi = (range.end() * full).round();
    let mut s = egui::Slider::new(&mut p, lo..=hi)
        .suffix(" px")
        .fixed_decimals(0)
        .step_by(1.0);
    if !text.is_empty() {
        s = s.text(text);
    }
    let r = ui.add(s);
    if r.changed() {
        *v = p / full;
    }
    r.changed()
}

/// Curseur en pour cent d'une fraction (0,1 = 10 %).
fn pct_slider(
    ui: &mut egui::Ui,
    v: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    text: &str,
) -> bool {
    let mut p = *v * 100.0;
    let mut s = egui::Slider::new(&mut p, range)
        .suffix(" %")
        .fixed_decimals(0);
    if !text.is_empty() {
        s = s.text(text);
    }
    let r = ui.add(s);
    if r.changed() {
        *v = p / 100.0;
    }
    r.changed()
}

/// Rappel court d'un cadrage, pour une liste ou un bouton (None : rien de particulier).
pub fn short(f: &Framing) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(k) = f.fit {
        parts.push(
            match k {
                Fit::Contain => tr("image entière", "whole picture"),
                Fit::Cover => tr("remplir", "fill"),
                Fit::Auto => tr("auto", "auto"),
            }
            .to_string(),
        );
    }
    if (f.scale - 1.0).abs() >= 0.005 {
        parts.push(format!("{:.0} %", f.scale * 100.0));
    }
    if f.pan != [0.0; 2] {
        parts.push(tr("décalé", "shifted").into());
    }
    if f.has_crop() {
        parts.push(tr("rogné", "cropped").into());
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Cadrage à garder : None s'il ne change rien.
pub fn keep(f: Framing) -> Option<Framing> {
    (f.fit.is_some() || !f.is_neutral()).then_some(f)
}

/// Aperçu dans la fenêtre de cadrage : l'image de l'élément, le format de l'écran de sortie
/// (hauteur / largeur), et l'ajustement du module (pour un élément qui n'a pas le sien).
pub struct Preview {
    pub tex: egui::TextureHandle,
    pub ratio: f32,
    pub module_fit: Fit,
    /// Taille, position et rognage « Personnalisé » du module (élément sans les siens).
    pub custom: Option<Framing>,
    /// Taille d'origine de l'image (pixels), si elle est connue.
    pub image_px: Option<egui::Vec2>,
    /// Taille de l'écran de sortie (pixels).
    pub screen_px: egui::Vec2,
}

/// Fenêtre de cadrage (Diaporama : un média ; Présentation : une diapositive).
/// Renvoie (réglage changé, fenêtre encore ouverte).
pub fn window(
    ctx: &egui::Context,
    id: &str,
    title: String,
    f: &mut Framing,
    inherit: Option<(&str, &str)>,
    hint: &str,
    preview: Option<Preview>,
) -> (bool, bool) {
    let mut open = true;
    let mut changed = false;
    egui::Window::new(title)
        .id(egui::Id::unique(id))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(480.0)
        .show(ctx, |ui| {
            let px = preview.as_ref().and_then(|p| {
                p.image_px.map(|image| Pixels {
                    image,
                    screen: p.screen_px,
                    module_fit: p.module_fit,
                })
            });
            changed = editor(ui, &format!("{id}-grid"), f, inherit, px);
            ui.add_space(4.0);
            ui.label(RichText::new(hint).small().color(TEXT_DIM));
            if let Some(p) = &preview {
                ui.add_space(6.0);
                let shown = combine(Some(*f), p.custom).unwrap_or_default();
                let fit = f.fit.unwrap_or(p.module_fit);
                paint_preview(
                    ui,
                    p,
                    Framing {
                        fit: Some(fit),
                        ..shown
                    },
                );
            }
        });
    (changed, open)
}

/// Aperçu de l'image cadrée sur l'écran de sortie (même calcul que la sortie : rognage, puis
/// ajustement, puis taille et décalage autour du centre).
fn paint_preview(ui: &mut egui::Ui, p: &Preview, f: Framing) {
    let w = ui.available_width().min(440.0);
    let (outer, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), w * p.ratio),
        egui::Sense::hover(),
    );
    let screen = egui::Rect::from_center_size(outer.center(), egui::vec2(w, w * p.ratio));
    let painter = ui.painter().with_clip_rect(screen);
    painter.rect_filled(screen, 0.0, egui::Color32::BLACK);
    let [l, t, r, b] = f.crop_clamped();
    // Proportions de l'image d'origine si elles sont connues (la vignette peut être arrondie).
    let image = p.image_px.unwrap_or(p.tex.size_vec2());
    let size = display_size(image, screen.size(), &f);
    let center = screen.center() + egui::vec2(f.pan[0] * size.x, f.pan[1] * size.y);
    let uv = egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(1.0 - r, 1.0 - b));
    painter.image(
        p.tex.id(),
        egui::Rect::from_center_size(center, size),
        uv,
        egui::Color32::WHITE,
    );
    ui.painter().rect_stroke(
        screen,
        0.0,
        egui::Stroke::new(1.0, BORDER),
        egui::StrokeKind::Outside,
    );
}

/// Cadrage effectif d'un élément : son ajustement propre (ou None : celui du module), et sa
/// taille / position / rognage s'il en a, sinon ceux du réglage « Personnalisé » du module.
pub fn combine(own: Option<Framing>, custom: Option<Framing>) -> Option<Framing> {
    let geom = match own {
        Some(o) if !o.is_neutral() => o,
        _ => custom.unwrap_or_default(),
    };
    keep(Framing {
        fit: own.and_then(|o| o.fit),
        ..geom
    })
}

/// Ce que l'opérateur a choisi dans le menu global ou le clic droit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// Ajustement choisi (None : celui du module, au clic droit).
    Fit(Option<Fit>),
    /// Ouvrir la fenêtre « Personnalisé » / « Taille, position, rognage ».
    Custom,
}

/// Menu « Ajustement » d'un module (Diaporama, Présentation) : les trois ajustements, puis
/// « Personnalisé… » (taille, position, rognage pour tous les éléments).
pub fn global_combo(
    ui: &mut egui::Ui,
    id: &str,
    fit: Fit,
    custom: Option<&Framing>,
) -> Option<Pick> {
    let mut pick = None;
    let text = match custom.and_then(short_geom) {
        Some(g) => trf!("Personnalisé : {}, {g}", "Custom: {}, {g}", fit.label()),
        None => fit.label().to_string(),
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(text)
        .width(260.0)
        .show_ui(ui, |ui| {
            for f in Fit::ALL {
                if ui
                    .selectable_label(custom.is_none() && fit == f, f.label())
                    .clicked()
                {
                    pick = Some(Pick::Fit(Some(f)));
                }
            }
            ui.separator();
            if ui
                .selectable_label(
                    custom.is_some(),
                    tr(
                        "Personnalisé… (taille, position, rognage)",
                        "Custom… (size, position, crop)",
                    ),
                )
                .clicked()
            {
                pick = Some(Pick::Custom);
            }
        });
    pick
}

/// Clic droit sur un élément : ajustement propre ou celui du module, et « Taille, position, rognage… ».
pub fn item_menu(
    ui: &mut egui::Ui,
    cur: Option<Fit>,
    module: &str,
    module_fit: Fit,
) -> Option<Pick> {
    let mut pick = None;
    ui.label(
        RichText::new(tr("Cadrage", "Framing"))
            .small()
            .color(TEXT_DIM),
    );
    if ui
        .radio(
            cur.is_none(),
            trf!(
                "Comme {module} ({})",
                "Same as {module} ({})",
                module_fit.label()
            ),
        )
        .clicked()
    {
        pick = Some(Pick::Fit(None));
    }
    for f in Fit::ALL {
        if ui.radio(cur == Some(f), f.label()).clicked() {
            pick = Some(Pick::Fit(Some(f)));
        }
    }
    if ui
        .button(tr("Taille, position, rognage…", "Size, position, crop…"))
        .clicked()
    {
        pick = Some(Pick::Custom);
    }
    if pick.is_some() {
        ui.close();
    }
    pick
}

/// Fenêtre « Personnalisé » d'un module : ajustement global et taille / position / rognage
/// communs. Renvoie (réglage changé, fenêtre encore ouverte).
pub fn global_window(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    fit: &mut Fit,
    custom: &mut Option<Framing>,
    hint: &str,
    preview: Option<(egui::TextureHandle, Option<egui::Vec2>)>,
    screen_px: egui::Vec2,
) -> (bool, bool) {
    let mut f = Framing {
        fit: Some(*fit),
        ..custom.unwrap_or_default()
    };
    let ratio = screen_px.y / screen_px.x.max(1.0);
    let preview = preview.map(|(tex, image_px)| Preview {
        tex,
        ratio,
        module_fit: *fit,
        custom: None,
        image_px,
        screen_px,
    });
    let (changed, open) = window(ctx, id, title.to_string(), &mut f, None, hint, preview);
    if changed {
        *fit = f.fit.unwrap_or(Fit::Contain);
        *custom = (!f.is_neutral()).then_some(Framing { fit: None, ..f });
    }
    (changed, open)
}

/// Rappel de la taille, position et rognage seuls.
fn short_geom(f: &Framing) -> Option<String> {
    short(&Framing { fit: None, ..*f })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_framing_completes_the_module_custom_setting() {
        let custom = Framing {
            scale: 1.5,
            crop: [0.1, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        // Ajustement propre seul : la taille et le rognage du module restent.
        let own = Framing {
            fit: Some(Fit::Cover),
            ..Default::default()
        };
        assert_eq!(
            combine(Some(own), Some(custom)),
            Some(Framing {
                fit: Some(Fit::Cover),
                ..custom
            })
        );
        // Taille propre : elle remplace celle du module.
        let own = Framing {
            scale: 0.5,
            ..Default::default()
        };
        assert_eq!(combine(Some(own), Some(custom)), Some(own));
        // Rien de particulier : rien à envoyer.
        assert_eq!(combine(None, None), None);
        assert_eq!(combine(None, Some(custom)), Some(custom));
    }

    fn close(a: egui::Vec2, b: egui::Vec2) -> bool {
        (a - b).length() < 0.01
    }

    #[test]
    fn taille_affichee_comme_la_sortie() {
        let screen = egui::vec2(1920.0, 1080.0);
        let f = |fit| Framing {
            fit: Some(fit),
            ..Default::default()
        };
        // Image 4/3 sur écran 16/9 : entière = hauteur pleine, remplir = largeur pleine.
        let img = egui::vec2(1600.0, 1200.0);
        assert!(close(
            display_size(img, screen, &f(Fit::Contain)),
            egui::vec2(1440.0, 1080.0)
        ));
        assert!(close(
            display_size(img, screen, &f(Fit::Cover)),
            egui::vec2(1920.0, 1440.0)
        ));
        // Auto : format proche de l'écran (moins de 20 %) → remplir, sinon image entière.
        assert!(close(
            display_size(egui::vec2(1800.0, 1080.0), screen, &f(Fit::Auto)),
            egui::vec2(1920.0, 1152.0)
        ));
        assert!(close(
            display_size(img, screen, &f(Fit::Auto)),
            egui::vec2(1440.0, 1080.0)
        ));
        // Pas d'ajustement : image entière.
        assert!(close(
            display_size(img, screen, &Framing::default()),
            egui::vec2(1440.0, 1080.0)
        ));
        // Rognage de 25 % à gauche et à droite : l'image restante est carrée.
        let c = Framing {
            fit: Some(Fit::Contain),
            crop: [0.25, 0.0, 0.25, 0.0],
            ..Default::default()
        };
        assert!(close(
            display_size(egui::vec2(2000.0, 1000.0), screen, &c),
            egui::vec2(1080.0, 1080.0)
        ));
        // Taille à 50 %, puis bornée (0,1 à 10) ; valeur absurde : taille normale.
        let s = |scale| Framing {
            fit: Some(Fit::Contain),
            scale,
            ..Default::default()
        };
        assert!(close(
            display_size(img, screen, &s(0.5)),
            egui::vec2(720.0, 540.0)
        ));
        assert!(close(
            display_size(img, screen, &s(0.0)),
            egui::vec2(144.0, 108.0)
        ));
        assert!(close(
            display_size(img, screen, &s(f32::NAN)),
            egui::vec2(1440.0, 1080.0)
        ));
        // Image vide ou écran nul : pas de division par zéro.
        let z = display_size(egui::Vec2::ZERO, screen, &Framing::default());
        assert!(z.x.is_finite() && z.y.is_finite());
        let z = display_size(img, egui::Vec2::ZERO, &Framing::default());
        assert!(z.x.is_finite() && z.y.is_finite());
    }

    #[test]
    fn apercu_next_cadre_comme_la_sortie() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 90.0));
        // Sans cadrage : l'image 4:3 est ajustée dans l'écran 16:9, centrée.
        let (r, uv) = framed_geom(screen, egui::vec2(400.0, 300.0), None, Fit::Contain, 0);
        assert!(
            close(r.size(), egui::vec2(120.0, 90.0))
                && close(r.center().to_vec2(), egui::vec2(80.0, 45.0))
        );
        assert_eq!(
            uv,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
        );
        // Remplir, moitié de taille, décalé d'un quart de l'image à droite, rogné à gauche.
        let f = Framing {
            fit: Some(Fit::Cover),
            scale: 0.5,
            pan: [0.25, 0.0],
            crop: [0.25, 0.0, 0.0, 0.0],
        };
        let (r, uv) = framed_geom(screen, egui::vec2(400.0, 300.0), Some(&f), Fit::Contain, 0);
        // Rognée : 300 × 300, remplit 160 de large, puis moitié : 80 × 80.
        assert!(
            close(r.size(), egui::vec2(80.0, 80.0))
                && close(r.center().to_vec2(), egui::vec2(100.0, 45.0))
        );
        assert!((uv.min.x - 0.25).abs() < 1e-6);
        // Quart de tour : une image 16:9 debout, rectangle dessiné avant rotation.
        let (r, _) = framed_geom(screen, egui::vec2(160.0, 90.0), None, Fit::Contain, 90);
        assert!(close(r.size(), egui::vec2(90.0 * 90.0 / 160.0, 90.0).yx()));
    }

    #[test]
    fn rognage_borne_et_valeurs_absurdes() {
        let f = Framing {
            crop: [0.9, -0.2, f32::NAN, f32::INFINITY],
            ..Default::default()
        };
        assert_eq!(f.crop_clamped(), [0.45, 0.0, 0.0, 0.0]);
        assert!(f.has_crop());
        assert!(!Framing {
            crop: [0.0001; 4],
            ..Default::default()
        }
        .has_crop());
    }

    #[test]
    fn rappel_court_et_cadrage_garde() {
        // Langue par défaut des tests : français (ne pas la changer ici, les tests tournent en parallèle).
        assert_eq!(short(&Framing::default()), None);
        assert_eq!(keep(Framing::default()), None);
        let f = Framing {
            fit: Some(Fit::Cover),
            scale: 1.25,
            pan: [0.1, 0.0],
            crop: [0.1, 0.0, 0.0, 0.0],
        };
        assert_eq!(short(&f).as_deref(), Some("remplir, 125 %, décalé, rogné"));
        assert_eq!(keep(f), Some(f));
        // Ajustement seul : gardé (il change l'image), rappel sans la géométrie.
        let fit_only = Framing {
            fit: Some(Fit::Contain),
            ..Default::default()
        };
        assert_eq!(keep(fit_only), Some(fit_only));
        assert_eq!(short_geom(&fit_only), None);
    }
}
