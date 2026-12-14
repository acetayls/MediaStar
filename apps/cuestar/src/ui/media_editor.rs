//! Éditeur d'un cue de la Cuelist, comme celui d'un jingle de
//! JingleStar : volume, lecture une fois ou en boucle, fondus au noir, frise de vignettes avec
//! ses poignées d'entrée et de sortie, égaliseur de la bande son. Et l'aperçu où l'on se
//! déplace dans le média sans toucher à la sortie.

use crate::preview::Preview;
use crate::protocol::Clip;
use egui::{pos2, vec2, Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui};
use star_core::i18n::tr;
use star_core::sound::SoundSettings;
use star_ui::theme::*;
use star_ui::widgets::{waveform_editor, Markers, WaveView};
use std::path::Path;

/// Vignettes de la frise.
const STRIP_COUNT: usize = 24;

/// Fichier ou dossier caché (nom commençant par « . ») : `._photo.jpg` et `.DS_Store` laissés
/// par macOS sur une clé ou un disque partagé, par exemple.
pub fn is_hidden(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

/// Fichier qu'on peut vraiment lire : il s'ouvre, n'est pas vide et n'est pas un fichier
/// AppleDouble de macOS (métadonnées sous un nom de média).
pub fn is_readable(p: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(p) else {
        return false;
    };
    let mut head = [0u8; 4];
    f.read_exact(&mut head).is_ok() && head != [0x00, 0x05, 0x16, 0x07]
}

pub use crate::thumb::is_image;

pub fn is_audio(p: &Path) -> bool {
    p.extension()
        .map(|e| {
            ["mp3", "wav", "flac", "aac", "m4a", "ogg"]
                .contains(&e.to_string_lossy().to_lowercase().as_str())
        })
        .unwrap_or(false)
}

/// Fond de l'éditeur : vignettes de la vidéo sur la partie visible, assombries pendant les
/// fondus (le noir que verra la salle). Chaque image est dessinée une seule fois, son bord
/// gauche posé à l'instant qu'elle montre, quel que soit le zoom.
/// - Vue large : les `tiles` de la frise (n° i = image à i × durée / n) ; trop serrées, on n'en
///   garde qu'une sur k (toujours les mêmes).
/// - Zoom fort (les vignettes de la frise s'écarteraient) : comme dans un logiciel de montage,
///   des cases calées sur une grille d'images entières, chacune avec son image exacte (`detail`,
///   par instant en ms) ; au niveau de l'image, une case par image du film. Les instants à
///   demander sont rendus dans `wanted` (cases visibles seulement).
///
/// Vignettes tournées de `rot` degrés, comme l'aperçu et la sortie.
fn strip_background(
    tiles: Vec<Option<egui::TextureHandle>>,
    detail: std::collections::HashMap<u32, egui::TextureHandle>,
    duration: f64,
    fps: f64,
    rot: u16,
    wanted: std::rc::Rc<std::cell::RefCell<Option<Vec<f64>>>>,
) -> impl FnOnce(&WaveView) {
    move |w: &WaveView| {
        let p = w.painter;
        let r = w.rect;
        let n = tiles.len().max(1);
        let step_t = duration.max(1e-6) / n as f64;
        // Largeur d'une vignette : proportions de l'image, tournée comme à l'écran.
        let aspect = tiles
            .iter()
            .flatten()
            .chain(detail.values())
            .next()
            .map_or(16.0 / 9.0, |t| {
                let s = t.size_vec2();
                if rot == 90 || rot == 270 {
                    s.y / s.x.max(1.0)
                } else {
                    s.x / s.y.max(1.0)
                }
            });
        let tile_w = (r.height() * aspect).max(8.0);
        let seg_w = (w.x_of(step_t) - w.x_of(0.0)).max(1e-3);
        let tile = |clip: &egui::Painter, cell: Rect, tex: Option<&egui::TextureHandle>| match tex {
            Some(tex) => {
                clip.rect_filled(cell, CornerRadius::ZERO, Color32::BLACK);
                paint_texture(clip, tex, cell, rot);
            }
            None => {
                clip.rect_filled(cell.shrink(1.0), CornerRadius::same(2), PANEL_HI);
            }
        };
        if seg_w <= tile_w || tiles.is_empty() {
            *wanted.borrow_mut() = None;
            let k = ((tile_w / seg_w).ceil() as usize).max(1);
            let first = ((w.v0 / step_t).floor().max(0.0) as usize / k) * k;
            let mut i = first;
            while i < n {
                let x0 = w.x_of(i as f64 * step_t);
                if x0 >= r.right() {
                    break;
                }
                let x1 = w.x_of(((i + k).min(n)) as f64 * step_t).min(r.right());
                let clip = p.with_clip_rect(
                    Rect::from_x_y_ranges(x0.max(r.left())..=x1, r.y_range())
                        .intersect(p.clip_rect()),
                );
                tile(
                    &clip,
                    Rect::from_min_size(pos2(x0, r.top()), vec2(tile_w, r.height())),
                    tiles.get(i).and_then(|t| t.as_ref()),
                );
                i += k;
            }
        } else {
            // Une case par vignette, sur une grille d'images entières (stable pendant un
            // déplacement) ; au niveau de l'image, une case par image du film.
            let frame = if fps > 1.0 { 1.0 / fps } else { 1.0 / 25.0 };
            let per_tile = tile_w as f64 * (w.v1 - w.v0) / r.width().max(1.0) as f64;
            let step = (per_tile / frame).ceil().max(1.0) * frame;
            let mut i = (w.v0 / step).floor().max(0.0) as u64;
            let mut want = Vec::new();
            loop {
                let t = i as f64 * step;
                let x0 = w.x_of(t);
                if x0 >= r.right() || t >= duration || want.len() >= 60 {
                    break;
                }
                let x1 = w.x_of(t + step).min(r.right());
                let clip = p.with_clip_rect(
                    Rect::from_x_y_ranges(x0.max(r.left())..=x1, r.y_range())
                        .intersect(p.clip_rect()),
                );
                tile(
                    &clip,
                    Rect::from_min_size(pos2(x0, r.top()), vec2(tile_w, r.height())),
                    detail.get(&crate::preview::ms(t)),
                );
                if x1 - x0 > tile_w + 2.0 {
                    // Case plus large que l'image : limite de l'image du film.
                    p.vline(x0, r.y_range(), egui::Stroke::new(1.0, PANEL_HI));
                }
                want.push(t);
                i += 1;
            }
            *wanted.borrow_mut() = Some(want);
        }
        // Fondus : voile noir selon le gain, colonne par colonne.
        let step = 3.0;
        let mut x = r.left();
        while x < r.right() {
            let g = (w.fade_gain)(w.t_of(x + step / 2.0));
            if g < 0.999 {
                let a = ((1.0 - g.clamp(0.0, 1.0)) * 235.0) as u8;
                p.rect_filled(
                    Rect::from_x_y_ranges(x..=(x + step).min(r.right()), r.y_range()),
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(a),
                );
            }
            x += step;
        }
    }
}

/// Image ajustée dans `rect`, tournée de `rot` degrés (sens des aiguilles d'une montre).
pub fn paint_texture(painter: &egui::Painter, tex: &egui::TextureHandle, rect: Rect, rot: u16) {
    let ts = tex.size_vec2();
    let quarter = rot == 90 || rot == 270;
    let shown = if quarter { vec2(ts.y, ts.x) } else { ts };
    let k = (rect.width() / shown.x.max(1.0)).min(rect.height() / shown.y.max(1.0));
    let r = Rect::from_center_size(rect.center(), ts * k);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    mesh.add_rect_with_uv(
        r,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    if rot != 0 {
        mesh.rotate(
            egui::emath::Rot2::from_angle((rot as f32).to_radians()),
            rect.center(),
        );
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Image de l'aperçu, ajustée dans `rect` (16:9) et tournée comme sur la sortie, ou la vignette
/// fixe en attendant.
/// `framing` : cadrage du cue, appliqué comme sur la sortie (aperçu NEXT) ; None : image entière.
pub fn preview_image(
    ui: &mut Ui,
    preview: &mut Preview,
    path: &Path,
    rect: Rect,
    fallback: Option<&egui::TextureHandle>,
    rot: u16,
    framing: Option<&crate::protocol::Framing>,
) {
    ui.painter().rect_filled(rect, 3, Color32::BLACK);
    let ctx = ui.ctx().clone();
    let live = if preview.state.path.as_deref() == Some(path) {
        preview.texture(&ctx).cloned()
    } else {
        None
    };
    match live.as_ref().or(fallback) {
        // Image de l'aperçu : brute, la rotation du fichier s'ajoute à celle du cue.
        Some(t) => {
            let rot = if live.is_some() {
                (rot + preview.state.rotate) % 360
            } else {
                rot
            };
            match framing {
                Some(f) => super::framing::paint_framed(
                    &ui.painter_at(rect),
                    t,
                    rect,
                    t.size_vec2(),
                    Some(f),
                    crate::protocol::Fit::Contain,
                    rot,
                ),
                None => paint_texture(&ui.painter_at(rect), t, rect, rot),
            }
        }
        None => {
            let txt = if is_audio(path) {
                tr("son seul", "audio only")
            } else {
                "…"
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                txt,
                egui::FontId::proportional(14.0),
                TEXT_DIM,
            );
        }
    }
}

/// Point à caler sur l'image affichée par l'aperçu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    In(f64),
    Out(f64),
}

impl Mark {
    /// Pose le point dans les réglages de l'élément (la sortie reste après l'entrée).
    pub fn apply(self, clip: &mut Clip, duration: f64) {
        let s = &mut clip.sound;
        match self {
            Mark::In(t) => {
                s.start = t.max(0.0);
                if s.end.is_some_and(|e| e <= s.start) {
                    s.end = None;
                }
            }
            Mark::Out(t) => {
                if t > s.start {
                    s.end = if duration > 0.0 && t >= duration - 1e-3 {
                        None
                    } else {
                        Some(t)
                    };
                }
            }
        }
    }
}

/// Barre de déplacement de l'aperçu, avec les points d'entrée et de sortie de l'élément,
/// puis le temps à l'image près et les boutons lecture, image précédente et suivante.
/// `trimmed` : la barre ne couvre que la partie jouée du cue (de l'entrée à la sortie), et le
/// temps se compte depuis l'entrée ; sinon, tout le fichier.
/// Glisser : saut aux images clés (fluide) ; au relâché, position exacte.
pub fn scrub_bar(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    preview: &mut Preview,
    path: &Path,
    clip: &Clip,
    trimmed: bool,
) {
    let ctx = ui.ctx().clone();
    let len = if preview.state.path.as_deref() == Some(path) {
        preview.state.duration
    } else {
        0.0
    };
    let (st, end) = if len > 0.0 {
        let (st, _, _, end) = clip.sound.markers(len);
        (st, end)
    } else {
        (0.0, 0.0)
    };
    // Bornes de la barre.
    let (a, b) = if trimmed && end > st {
        (st, end)
    } else {
        (0.0, len)
    };
    let span = (b - a).max(1e-6);
    let mut t = if len > 0.0 {
        preview.state.time.clamp(a, b.max(a))
    } else {
        0.0
    };
    let (hit, bar) =
        ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::click_and_drag());
    let r = Rect::from_center_size(hit.center(), vec2(hit.width(), 6.0));
    let t_at = |x: f32| a + ((x - r.left()) / r.width()).clamp(0.0, 1.0) as f64 * span;
    let x_at = |t: f64| r.left() + r.width() * ((t - a) / span).clamp(0.0, 1.0) as f32;
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(3), PANEL_HI);
    if len > 0.0 {
        if let Some(pos) = bar.interact_pointer_pos() {
            let to = t_at(pos.x);
            if bar.dragged() {
                preview.seek(&ctx, to, false);
                t = to;
            }
            if bar.clicked() || bar.drag_stopped() {
                preview.seek(&ctx, to, true);
                t = to;
            }
        }
        if bar.hovered() || bar.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let p = ui.painter();
        // Partie jouée de l'élément, entre ses poignées.
        p.rect_filled(
            Rect::from_x_y_ranges(x_at(st)..=x_at(end), r.y_range()),
            CornerRadius::same(3),
            GO.gamma_multiply(0.35),
        );
        for (x, c) in [(x_at(st), GO), (x_at(end), STOP)] {
            p.line_segment(
                [pos2(x, hit.top()), pos2(x, hit.bottom())],
                Stroke::new(2.0, c),
            );
        }
        let x = x_at(t);
        p.line_segment(
            [pos2(x, hit.top()), pos2(x, hit.bottom())],
            Stroke::new(2.0, Color32::WHITE),
        );
    }
    ui.horizontal(|ui| {
        let playing = !preview.state.paused && len > 0.0;
        let small = |ui: &mut Ui, icon, salt: &str, tip: &str| {
            let (r, _) = ui.allocate_exact_size(vec2(30.0, 22.0), Sense::hover());
            star_ui::widgets::transport_button(ui, r, salt, icon, None, PANEL_HI, TEXT)
                .on_hover_text(tip)
                .clicked()
        };
        use star_ui::widgets::TransportIcon;
        let (icon, tip) = if playing {
            (
                TransportIcon::Pause,
                tr("Mettre l'aperçu en pause", "Pause the preview"),
            )
        } else {
            (
                TransportIcon::Play,
                tr(
                    "Lire l'aperçu (sans son, la sortie ne bouge pas)",
                    "Play the preview (muted, the output is not touched)",
                ),
            )
        };
        if small(ui, icon, "pv-play", tip) {
            preview.play(&ctx, !playing);
        }
        if small(
            ui,
            TransportIcon::Prev,
            "pv-back",
            tr("Image précédente", "Previous frame"),
        ) {
            preview.step(&ctx, true);
        }
        if small(
            ui,
            TransportIcon::Next,
            "pv-fwd",
            tr("Image suivante (→)", "Next frame (→)"),
        ) {
            preview.step(&ctx, false);
        }
        let fps = preview.state.fps;
        ui.label(RichText::new(fmt_tc(t - a, fps)).monospace().color(TEXT))
            .on_hover_text(if fps > 1.0 {
                format!(
                    "{} {fps:.3} {}",
                    tr(
                        "heures:minutes:secondes:image, à",
                        "hours:minutes:seconds:frame, at"
                    ),
                    tr("images/s", "fps")
                )
            } else {
                tr(
                    "Cadence inconnue : temps au centième",
                    "Unknown frame rate: time in hundredths",
                )
                .to_string()
            });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("-{}", super::timefmt::fmt((b - t).max(0.0), fps)))
                    .monospace()
                    .color(TEXT_DIM),
            );
        });
    });
    let _ = id;
}

/// Raccourcis de l'aperçu dans la fenêtre d'édition (hors saisie de texte) : ← → image par
/// image, Maj + ← → une seconde, K lecture / pause, I et O calent l'entrée et la sortie.
fn preview_keys(ui: &mut Ui, preview: &mut Preview, path: &Path) -> Option<Mark> {
    let ctx = ui.ctx().clone();
    if ctx.text_edit_focused() || !preview.shows(path) || preview.state.image {
        return None;
    }
    let len = preview.state.duration;
    let none = egui::Modifiers::NONE;
    let shift = egui::Modifiers::SHIFT;
    let (back, fwd, back_s, fwd_s, play, set_in, set_out) = ctx.input_mut(|i| {
        (
            i.count_and_consume_key(none, egui::Key::ArrowLeft),
            i.count_and_consume_key(none, egui::Key::ArrowRight),
            i.consume_key(shift, egui::Key::ArrowLeft),
            i.consume_key(shift, egui::Key::ArrowRight),
            i.consume_key(none, egui::Key::K),
            i.consume_key(none, egui::Key::I),
            i.consume_key(none, egui::Key::O),
        )
    });
    for _ in 0..back {
        preview.step(&ctx, true);
    }
    for _ in 0..fwd {
        preview.step(&ctx, false);
    }
    if back_s || fwd_s {
        let t = (preview.state.time + if back_s { -1.0 } else { 1.0 }).clamp(0.0, len.max(0.0));
        preview.seek(&ctx, t, true);
    }
    if play {
        let playing = !preview.state.paused;
        preview.play(&ctx, !playing);
    }
    let t = preview.state.time.clamp(0.0, len.max(0.0));
    if set_in {
        Some(Mark::In(t))
    } else if set_out {
        Some(Mark::Out(t))
    } else {
        None
    }
}

/// Timecode « HH:MM:SS:FF » (heures, minutes, secondes, image dans la seconde). Cadence
/// inconnue (son seul) : « HH:MM:SS.cc », au centième.
pub fn fmt_tc(t: f64, fps: f64) -> String {
    let t = t.max(0.0);
    let (per, rate, sep) = if fps > 1.0 {
        (fps.round().max(1.0) as u64, fps, ':')
    } else {
        (100, 100.0, '.')
    };
    let n = (t * rate + 1e-6).floor() as u64;
    let (secs, f) = (n / per, n % per);
    format!(
        "{:02}:{:02}:{:02}{sep}{f:02}",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    )
}

/// Instant ramené au début de l'image la plus proche (sans dépasser `duration`).
pub fn snap_frame(t: f64, fps: f64, duration: f64) -> f64 {
    if fps <= 1.0 || !t.is_finite() {
        return t;
    }
    let s = (t * fps).round() / fps;
    if duration > 0.0 && s > duration {
        duration
    } else {
        s.max(0.0)
    }
}

/// Lit un timecode saisi : « HH:MM:SS:FF » (image dans la seconde), ou « [[HH:]MM:]SS[.ss] »
/// (secondes, éventuellement décimales).
pub fn parse_tc(s: &str, fps: f64) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split([':', ';']).map(str::trim).collect();
    let (per, rate) = if fps > 1.0 {
        (fps.round().max(1.0), fps)
    } else {
        (100.0, 100.0)
    };
    let num = |x: &str| {
        if x.is_empty() {
            Some(0.0)
        } else {
            x.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
        }
    };
    if parts.len() == 4 {
        let (h, m, sec, f) = (
            num(parts[0])?,
            num(parts[1])?,
            num(parts[2])?,
            num(parts[3])?,
        );
        let n = ((h * 3600.0 + m * 60.0 + sec.floor()) * per + f.floor().min(per - 1.0)).round();
        Some(n / rate)
    } else if (1..=3).contains(&parts.len()) {
        parts
            .iter()
            .try_fold(0.0, |acc, x| Some(acc * 60.0 + num(x)?))
    } else {
        None
    }
}

/// Case de saisie d'un timecode : la valeur saisie est prise à la validation (Entrée ou clic
/// ailleurs).
fn tc_field(ui: &mut Ui, id: egui::Id, v: &mut f64, fps: f64, max: f64) {
    let buf_id = id.with("buf");
    let shown = fmt_tc(*v, fps);
    let editing = ui.memory(|m| m.has_focus(id));
    let mut buf = if editing {
        ui.data(|d| d.get_temp::<String>(buf_id)).unwrap_or(shown)
    } else {
        shown
    };
    let resp = ui.add(
        egui::TextEdit::singleline(&mut buf)
            .id(id)
            .font(egui::TextStyle::Monospace)
            .desired_width(100.0)
            .align(egui::Align2::CENTER_CENTER),
    );
    let resp = resp.on_hover_text(if fps > 1.0 {
        tr(
            "HH:MM:SS:II (heures, minutes, secondes, image). Accepte aussi MM:SS ou des secondes.",
            "HH:MM:SS:FF (hours, minutes, seconds, frame). Also accepts MM:SS or seconds.",
        )
    } else {
        tr(
            "HH:MM:SS.cc (au centième). Accepte aussi MM:SS ou des secondes.",
            "HH:MM:SS.cc (hundredths). Also accepts MM:SS or seconds.",
        )
    });
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(buf_id, buf));
    } else {
        if resp.lost_focus() {
            if let Some(t) = parse_tc(&buf, fps) {
                *v = t.clamp(0.0, max.max(0.0));
            }
        }
        ui.data_mut(|d| d.remove::<String>(buf_id));
    }
}

/// Points du cue rassemblés : entrée et son fondu, boucle, sortie et son fondu, avec les
/// boutons qui calent l'entrée ou la sortie sur l'image affichée par l'aperçu (`now`).
fn points_rows(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    s: &mut SoundSettings,
    duration: f64,
    fps: f64,
    now: f64,
) -> Option<Mark> {
    let mut mark = None;
    let (st, ls, le, end) = s.markers(duration);
    let mut mk = Markers {
        start: st,
        loop_start: ls,
        loop_end: le,
        end,
    };
    let before = mk;
    let fade_tip = tr(
        "Les fondus partent du noir et y reviennent, image et son ensemble.",
        "Fades go from and to black, picture and sound together.",
    );
    let id = |k: &str| egui::Id::unique(("cue-tc", id_salt, k.to_string()));
    egui::Grid::new(("clip-points", id_salt))
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr("Entrée", "In point")).color(GO));
            ui.horizontal(|ui| {
                tc_field(ui, id("in"), &mut mk.start, fps, duration);
                ui.label(RichText::new(tr("fondu", "fade")).color(TEXT_DIM))
                    .on_hover_text(fade_tip);
                ui.add(
                    egui::DragValue::new(&mut s.fade_in)
                        .range(0.0..=30.0)
                        .speed(0.05)
                        .suffix(" s")
                        .max_decimals(2),
                )
                .on_hover_text(fade_tip);
                if ui
                    .add(
                        egui::Button::new(RichText::new(tr("[ Entrée ici", "[ Set in")).color(GO))
                            .small(),
                    )
                    .on_hover_text(tr(
                        "Le point d'entrée se cale sur l'image affichée (touche I)",
                        "Set the in point on the frame shown (I key)",
                    ))
                    .clicked()
                {
                    mark = Some(Mark::In(now));
                }
            });
            ui.end_row();
            if s.looping {
                ui.label(RichText::new(tr("Boucle", "Loop")).color(ACCENT));
                ui.horizontal(|ui| {
                    tc_field(ui, id("loop-in"), &mut mk.loop_start, fps, duration);
                    ui.label("→");
                    tc_field(ui, id("loop-out"), &mut mk.loop_end, fps, duration);
                });
                ui.end_row();
            }
            ui.label(RichText::new(tr("Sortie", "Out point")).color(STOP));
            ui.horizontal(|ui| {
                tc_field(ui, id("out"), &mut mk.end, fps, duration);
                ui.label(RichText::new(tr("fondu", "fade")).color(TEXT_DIM))
                    .on_hover_text(fade_tip);
                ui.add(
                    egui::DragValue::new(&mut s.fade_out)
                        .range(0.0..=30.0)
                        .speed(0.05)
                        .suffix(" s")
                        .max_decimals(2),
                )
                .on_hover_text(fade_tip);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(tr("Sortie ici ]", "Set out ]")).color(STOP),
                        )
                        .small(),
                    )
                    .on_hover_text(tr(
                        "Le point de sortie se cale sur l'image affichée (touche O)",
                        "Set the out point on the frame shown (O key)",
                    ))
                    .clicked()
                {
                    mark = Some(Mark::Out(now));
                }
            });
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        tr("Durée", "Duration"),
                        fmt_tc(mk.end - mk.start, fps)
                    ))
                    .monospace()
                    .color(TEXT_DIM),
                );
                if ui
                    .small_button(tr("Réinitialiser les points", "Reset points"))
                    .on_hover_text(tr(
                        "Tout le fichier, sans boucle ni fondus",
                        "The whole file, no loop or fades",
                    ))
                    .clicked()
                {
                    mark = None;
                    mk = Markers {
                        start: 0.0,
                        loop_start: 0.0,
                        loop_end: duration,
                        end: duration,
                    };
                    s.fade_in = 0.0;
                    s.fade_out = 0.0;
                }
            });
            ui.end_row();
        });
    if mk != before {
        mk.end = mk.end.max(mk.start);
        mk.loop_start = mk.loop_start.clamp(mk.start, mk.end);
        mk.loop_end = mk.loop_end.clamp(mk.loop_start, mk.end);
        set_markers(s, &mk);
    }
    mark
}

fn set_markers(s: &mut SoundSettings, mk: &Markers) {
    s.start = mk.start;
    s.end = Some(mk.end);
    s.loop_start = Some(mk.loop_start);
    s.loop_end = Some(mk.loop_end);
}

/// Corps de l'éditeur d'un élément : rotation, aperçu centré, frise avec ses poignées et la
/// barre de déplacement dessous, points, volume, égaliseur. La lecture (une fois ou en
/// boucle) se règle avec la transition d'entrée, dans la fenêtre du cue.
/// À placer dans une fenêtre ; `clip` est modifié en place.
pub fn clip_editor(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    path: &Path,
    clip: &mut Clip,
    preview: &mut Preview,
) {
    let ctx = ui.ctx().clone();
    let image = is_image(path);
    let audio = is_audio(path);
    preview.open(&ctx, path, clip.sound.start);
    preview.poll();

    if !audio {
        egui::Grid::new(("clip-fields", id_salt))
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label(tr("Rotation", "Rotation"));
                ui.horizontal(|ui| {
                    let mut r = clip.rotation();
                    for (v, l) in [(0u16, "0°"), (90, "90°"), (180, "180°"), (270, "270°")] {
                        ui.radio_value(&mut r, v, l);
                    }
                    clip.rotate = r;
                    ui.label(
                        RichText::new(tr(
                            "sens des aiguilles d'une montre, aperçu et sortie",
                            "clockwise, preview and output",
                        ))
                        .small()
                        .color(TEXT_DIM),
                    );
                });
                ui.end_row();
                if image {
                    ui.label(tr("Affichage", "Display"));
                    ui.horizontal(|ui| {
                        let mut timed = clip.image_secs.is_some();
                        ui.radio_value(
                            &mut timed,
                            false,
                            tr("Jusqu'au média suivant", "Until the next media"),
                        );
                        ui.radio_value(&mut timed, true, tr("Pendant", "For"));
                        if timed {
                            let mut d = clip.image_secs.unwrap_or(5.0);
                            ui.add(
                                egui::DragValue::new(&mut d)
                                    .range(0.1..=3600.0)
                                    .speed(0.1)
                                    .suffix(" s")
                                    .max_decimals(1),
                            );
                            clip.image_secs = Some(d);
                        } else {
                            clip.image_secs = None;
                        }
                    });
                    ui.end_row();
                    ui.label(tr("Fondus au noir", "Fades to black"));
                    ui.horizontal(|ui| {
                        ui.label(tr("entrée", "in"));
                        ui.add(
                            egui::DragValue::new(&mut clip.sound.fade_in)
                                .range(0.0..=30.0)
                                .speed(0.05)
                                .suffix(" s")
                                .max_decimals(2),
                        );
                        ui.label(tr("sortie", "out"));
                        ui.add_enabled(
                            clip.image_secs.is_some(),
                            egui::DragValue::new(&mut clip.sound.fade_out)
                                .range(0.0..=30.0)
                                .speed(0.05)
                                .suffix(" s")
                                .max_decimals(2),
                        )
                        .on_disabled_hover_text(tr(
                            "Le fondu de sortie d'une image demande une durée d'affichage",
                            "An image's fade out needs a display time",
                        ));
                    });
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
    }

    // Volume, avant les volets (une image n'a pas de son).
    if !image {
        egui::Grid::new(("clip-volume", id_salt))
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Volume");
                ui.spacing_mut().slider_width = (ui.available_width() - 80.0).max(160.0);
                ui.add(
                    egui::Slider::new(&mut clip.sound.volume_db, -40.0..=10.0)
                        .suffix(" dB")
                        .step_by(0.5),
                );
                ui.end_row();
            });
        ui.add_space(4.0);
    }

    // Aperçu centré, dans un volet : l'image à la position de la tête de lecture.
    ui.separator();
    egui::CollapsingHeader::new(tr("Aperçu", "Preview"))
        .id_salt(("clip-preview-zone", id_salt))
        .default_open(true)
        .show(ui, |ui| {
            let w = ui.available_width().min(420.0);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover());
                preview_image(ui, preview, path, rect, None, clip.rotation(), None);
            });
            if let Some(e) = &preview.state.missing {
                ui.label(
                    RichText::new(format!(
                        "{} ({e})",
                        tr("Aperçu indisponible", "Preview unavailable")
                    ))
                    .small()
                    .color(METER_MID),
                );
            }
        });
    if image {
        return;
    }

    // Frise avec ses poignées, puis dessous la barre de déplacement (verte entre l'entrée et
    // la sortie), et les points : dans un volet qu'on peut replier, comme l'égaliseur. Les
    // raccourcis clavier restent actifs volet replié.
    ui.separator();
    let shown = preview.shows(path);
    let duration = preview.state.duration;
    let before = (clip.sound.start, clip.sound.end);
    let points_before = (
        clip.sound.start,
        clip.sound.end,
        clip.sound.loop_start,
        clip.sound.loop_end,
    );
    let mut seek_to = None;
    let mut mark = preview_keys(ui, preview, path);
    egui::CollapsingHeader::new(tr("Points d'entrée et de sortie", "In and out points")).id_salt(("clip-points-zone", id_salt)).default_open(false).show(ui, |ui| {
        if shown && duration > 0.0 {
            if !audio {
                preview.request_strip(&ctx, path, STRIP_COUNT);
            }
            let tiles: Vec<Option<egui::TextureHandle>> = if audio { Vec::new() } else { preview.strip_textures(&ctx).to_vec() };
            let rot = (clip.rotation() + preview.state.rotate) % 360;
            let playhead = Some(preview.state.time);
            let s = &mut clip.sound;
            let (st, ls, le, end) = s.markers(duration);
            let mut mk = Markers { start: st, loop_start: ls, loop_end: le, end };
            let detail = if audio { Default::default() } else { preview.detail_textures(&ctx, path).clone() };
            let wanted = std::rc::Rc::new(std::cell::RefCell::new(None));
            let bg = strip_background(tiles, detail, duration, preview.state.fps, rot, wanted.clone());
            if waveform_editor(ui, bg, duration, &mut mk, s.looping, &mut s.fade_in, &mut s.fade_out, playhead, &mut seek_to) {
                set_markers(s, &mk);
            }
            // Zoom fort : images exactes des cases visibles, demandées une fois la vue posée
            // (150 ms sans changement), pour ne pas décoder pendant un glisser.
            let wanted = wanted.borrow_mut().take();
            if let Some(times) = wanted {
                let key = egui::Id::unique(("strip-detail", id_salt));
                let now = ctx.input(|i| i.time);
                let (last, since) = ctx.data(|d| d.get_temp::<(Vec<f64>, f64)>(key)).unwrap_or_default();
                if last != times {
                    ctx.data_mut(|d| d.insert_temp(key, (times, now)));
                    ctx.request_repaint_after(std::time::Duration::from_millis(160));
                } else if now - since >= 0.15 {
                    preview.request_frames(&ctx, path, &times);
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
            }
        } else {
            ui.label(RichText::new(tr("Lecture du média…", "Reading the media…")).color(TEXT_DIM));
        }
        if let Some(t) = seek_to {
            preview.seek(&ctx, t, true);
        }
        scrub_bar(ui, ("clip-scrub", id_salt), preview, path, clip, false);
        ui.label(
            RichText::new(tr(
                "← → image par image · Maj + ← → une seconde · K lecture/pause · I entrée · O sortie",
                "← → frame by frame · Shift + ← → one second · K play/pause · I in · O out",
            ))
            .small()
            .color(TEXT_DIM),
        );

        // Points rassemblés.
        if shown && duration > 0.0 {
            ui.add_space(6.0);
            let now = preview.state.time.clamp(0.0, duration);
            let fps = preview.state.fps;
            if let Some(m) = points_rows(ui, id_salt, &mut clip.sound, duration, fps, now) {
                mark = Some(m);
            }
        }
    });
    if let Some(m) = mark {
        m.apply(clip, duration);
    }
    // Points calés sur les images : un point déplacé tombe toujours au début d'une image.
    let fps = preview.state.fps;
    let s = &mut clip.sound;
    if fps > 1.0 && (s.start, s.end, s.loop_start, s.loop_end) != points_before {
        let snap = |t: f64| snap_frame(t, fps, duration);
        s.start = snap(s.start);
        s.end = s.end.map(snap);
        s.loop_start = s.loop_start.map(snap);
        s.loop_end = s.loop_end.map(snap);
    }

    ui.separator();
    let eq = &mut clip.sound.eq;
    let eq_title = if eq.is_flat() {
        RichText::new(tr("Égaliseur", "Equalizer"))
    } else {
        RichText::new(tr("Égaliseur (actif)", "Equalizer (on)")).color(ACCENT)
    };
    let open_by_default = !eq.is_flat();
    egui::CollapsingHeader::new(eq_title)
        .id_salt(("sound-eq", ("clip", id_salt)))
        .default_open(open_by_default)
        .show(ui, |ui| {
            star_ui::eq_view::eq_editor(ui, ("sound", ("clip", id_salt)), eq, 48_000);
        });

    // Un point déplacé : l'aperçu montre l'image exacte à cet endroit, même pendant le
    // glisser (mpv ne garde que le dernier saut demandé), pour caler le point à l'image près.
    if clip.sound.start != before.0 {
        preview.seek(&ctx, clip.sound.start, true);
    } else if clip.sound.end != before.1 {
        if let Some(e) = clip.sound.end {
            preview.seek(&ctx, e, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecode_round_trip() {
        assert_eq!(fmt_tc(3723.5, 25.0), "01:02:03:12");
        assert_eq!(parse_tc("01:02:03:12", 25.0), Some(3723.48));
        assert_eq!(parse_tc("1:30", 25.0), Some(90.0));
        assert_eq!(parse_tc("12,5", 25.0), Some(12.5));
        assert_eq!(fmt_tc(61.25, 0.0), "00:01:01.25");
        let t = parse_tc("00:00:10:07", 29.97).unwrap();
        assert_eq!(fmt_tc(t, 29.97), "00:00:10:07");
        assert!(parse_tc("abc", 25.0).is_none());
        assert_eq!(snap_frame(1.019, 25.0, 10.0), 1.0);
        assert_eq!(snap_frame(1.021, 25.0, 10.0), 1.04);
        assert_eq!(snap_frame(9.999, 25.0, 9.99), 9.99);
    }

    #[test]
    fn timecode_cas_limites() {
        // Juste avant la seconde : dernière image, jamais « :25 ».
        assert_eq!(fmt_tc(59.9999, 25.0), "00:00:59:24");
        assert_eq!(fmt_tc(60.0, 25.0), "00:01:00:00");
        // Valeurs absurdes : affichées à 0, sans panique.
        assert_eq!(fmt_tc(-3.0, 25.0), "00:00:00:00");
        assert_eq!(fmt_tc(f64::NAN, 25.0), "00:00:00:00");
        // Plus de 24 h : les heures continuent.
        assert_eq!(fmt_tc(100.0 * 3600.0, 25.0), "100:00:00:00");
        // 23,976 et 59,94 i/s : aller-retour exact image par image.
        for fps in [23.976, 29.97, 50.0, 59.94] {
            for n in [0u32, 1, 23, 24, 25, 1799, 1800, 86_399] {
                let tc = fmt_tc(n as f64 / fps, fps);
                let back = parse_tc(&tc, fps).unwrap();
                assert_eq!(fmt_tc(back, fps), tc, "{fps} i/s, image {n}");
            }
        }
        // Image au-delà de la cadence : ramenée à la dernière image de la seconde.
        assert_eq!(parse_tc("00:00:01:30", 25.0), Some(1.96));
        // Saisies refusées.
        assert!(parse_tc("", 25.0).is_some_and(|v| v == 0.0));
        assert!(parse_tc("-5", 25.0).is_none());
        assert!(parse_tc("1:2:3:4:5", 25.0).is_none());
        assert!(parse_tc("inf", 25.0).is_none());
        assert!(parse_tc("NaN", 25.0).is_none());
        // Séparateur « ; » (drop frame noté à l'américaine) accepté comme « : ».
        assert_eq!(parse_tc("00;00;10;00", 25.0), Some(10.0));
    }
}
