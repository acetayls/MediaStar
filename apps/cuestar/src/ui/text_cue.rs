//! Cue Texte : un texte mis en forme (police, taille, couleur, contour, ombre, position) sur un
//! fond uni ou une image. Le texte est dessiné par la régie (crate `star-text`) en une image à la
//! taille de l'écran de sortie, rangée dans un cache ; le cue la lance comme une photo
//! (`Command::Load`) : transitions, fondus, durée d'affichage et GO marchent comme pour les
//! autres cues, et le moteur de sortie ne change pas. L'image est refaite quand le texte, sa
//! mise en forme ou la définition de l'écran de sortie changent.

use crate::project::{CueData, TextCue};
use egui::{Color32, RichText};
use star_core::i18n::tr;
use star_text::{HAlign, VAlign};
use star_ui::theme::*;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

/// Définition de l'écran de sortie (largeur << 32 | hauteur) ; 0 : pas encore connue.
static OUTPUT_SIZE: AtomicU64 = AtomicU64::new(0);

/// Définition du rendu : celle de l'écran de sortie, 1920 × 1080 tant qu'elle n'est pas connue.
pub fn output_size() -> (u32, u32) {
    match OUTPUT_SIZE.load(Ordering::Relaxed) {
        0 => (1920, 1080),
        v => ((v >> 32) as u32, v as u32),
    }
}

/// Retient la définition de l'écran de sortie ; vrai si elle a changé (images à refaire).
pub fn set_output_size(w: u32, h: u32) -> bool {
    if w == 0 || h == 0 {
        return false;
    }
    let v = (w as u64) << 32 | h as u64;
    OUTPUT_SIZE.swap(v, Ordering::Relaxed) != v
}

fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("cuestar-texte")
}

/// Fichier de l'image d'un texte à la définition `size` : son nom dépend de tout ce qui change
/// le rendu (texte, mise en forme, image de fond et sa date, définition).
fn image_file(t: &TextCue, size: (u32, u32)) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(t).unwrap_or_default().hash(&mut h);
    if let Some(bg) = &t.background {
        if let Ok(m) = std::fs::metadata(bg).and_then(|m| m.modified()) {
            m.hash(&mut h);
        }
    }
    size.hash(&mut h);
    cache_dir().join(format!("texte-{:016x}-{}x{}.png", h.finish(), size.0, size.1))
}

/// Cue Texte : son image existe à la définition de la sortie (dessinée au besoin) et `path` la
/// désigne. Vrai si `path` a changé. Sans effet sur les autres cues.
pub fn ensure(c: &mut CueData) -> bool {
    let Some(t) = &c.text else { return false };
    let size = output_size();
    let file = image_file(t, size);
    if !file.exists() {
        let bg = t.background.as_ref().and_then(|p| image::open(p).ok()).map(|i| i.to_rgba8());
        let _ = std::fs::create_dir_all(cache_dir());
        // Écrit à côté puis renomme : la sortie ne lit jamais une image à moitié écrite. Le
        // fichier provisoire porte un nom unique : deux rendus du même texte en même temps
        // (deux CueStar ouverts, tests en parallèle) ne se marchent pas dessus.
        static N: AtomicU64 = AtomicU64::new(0);
        let tmp = file.with_extension(format!("{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let ok = star_text::render(&t.text, &t.style, bg.as_ref(), size.0, size.1).save_with_format(&tmp, image::ImageFormat::Png).is_ok();
        let ok = ok && (std::fs::rename(&tmp, &file).is_ok() || file.exists());
        if !ok {
            let _ = std::fs::remove_file(&tmp);
            return false;
        }
        let _ = std::fs::remove_file(&tmp);
    }
    if c.path.as_ref() == Some(&file) {
        return false;
    }
    c.path = Some(file);
    true
}

/// Nouveau cue Texte, prêt à partir.
pub fn new_cue() -> CueData {
    let mut c = CueData {
        name: tr("Texte", "Text").into(),
        text: Some(TextCue { text: tr("Texte", "Text").into(), ..TextCue::default() }),
        ..CueData::default()
    };
    ensure(&mut c);
    c
}

/// Première ligne non vide d'un texte (nom proposé pour le cue).
pub fn first_line(s: &str) -> String {
    let l = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut out: String = l.chars().take(40).collect();
    if l.chars().count() > 40 {
        out.push('…');
    }
    out
}

/// Polices installées (lues une fois, en arrière-plan : la liste du système peut être longue).
fn families() -> Option<&'static [String]> {
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            let _ = LIST.set(star_text::families());
        });
    });
    LIST.get().map(Vec::as_slice)
}

fn color_edit(ui: &mut egui::Ui, c: &mut [u8; 4]) -> bool {
    let mut col = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    let changed = egui::color_picker::color_edit_button_srgba(ui, &mut col, egui::color_picker::Alpha::OnlyBlend).changed();
    if changed {
        *c = col.to_srgba_unmultiplied();
    }
    changed
}

/// Ce que l'éditeur demande à la Cuelist.
#[derive(Default)]
pub struct EditorAsk {
    /// Choisir une image de fond (boîte de fichiers de la Cuelist).
    pub pick_background: bool,
}

/// Réglages d'un cue Texte, dans la fenêtre « Réglages… » du cue. Vrai si quelque chose a changé.
pub fn editor(ui: &mut egui::Ui, id: impl Hash + std::fmt::Debug, t: &mut TextCue, dialog_free: bool, ask: &mut EditorAsk) -> bool {
    let before = t.clone();
    let id = ui.make_persistent_id(("texte-cue", id));
    ui.label(RichText::new(tr("Texte", "Text")).strong());
    ui.add(egui::TextEdit::multiline(&mut t.text).desired_rows(4).desired_width(f32::INFINITY).hint_text(tr("Le texte à afficher (Entrée : nouvelle ligne)", "Text to show (Enter: new line)")));
    ui.add_space(4.0);
    let s = &mut t.style;
    egui::Grid::new(id.with("grille")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Police", "Font"));
        ui.horizontal(|ui| {
            let shown = if s.family.is_empty() { tr("Par défaut", "Default").to_string() } else { s.family.clone() };
            egui::ComboBox::from_id_salt(id.with("police")).selected_text(shown).width(220.0).height(400.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.family, String::new(), tr("Par défaut", "Default"));
                match families() {
                    Some(list) => {
                        for f in list {
                            ui.selectable_value(&mut s.family, f.clone(), f.as_str());
                        }
                    }
                    None => {
                        ui.label(RichText::new(tr("Lecture des polices…", "Reading fonts…")).color(TEXT_DIM));
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    }
                }
            });
            ui.toggle_value(&mut s.bold, RichText::new("G").strong()).on_hover_text(tr("Gras", "Bold"));
            ui.toggle_value(&mut s.italic, RichText::new("I").italics()).on_hover_text(tr("Italique", "Italic"));
        });
        ui.end_row();
        ui.label(tr("Taille", "Size"));
        ui.add(egui::Slider::new(&mut s.size, 1.0..=40.0).step_by(0.5).suffix(" %")).on_hover_text(tr(
            "Hauteur du texte en % de la hauteur de l'écran. Un texte trop long est réduit pour tenir.",
            "Text height as a % of the screen height. Text that is too long is shrunk to fit.",
        ));
        ui.end_row();
        ui.label(tr("Couleur", "Colour"));
        color_edit(ui, &mut s.color);
        ui.end_row();
        ui.label(tr("Contour", "Outline"));
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut s.outline, 0.0..=20.0).step_by(0.5).suffix(" %")).on_hover_text(tr("Épaisseur en % de la taille du texte (0 : pas de contour)", "Thickness as a % of the text size (0: no outline)"));
            color_edit(ui, &mut s.outline_color);
        });
        ui.end_row();
        ui.label(tr("Ombre", "Shadow"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut s.shadow, "");
            if s.shadow {
                color_edit(ui, &mut s.shadow_color);
            }
        });
        ui.end_row();
        ui.label(tr("Alignement", "Alignment"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut s.align, HAlign::Left, tr("Gauche", "Left"));
            ui.selectable_value(&mut s.align, HAlign::Center, tr("Centre", "Centre"));
            ui.selectable_value(&mut s.align, HAlign::Right, tr("Droite", "Right"));
            ui.separator();
            ui.selectable_value(&mut s.valign, VAlign::Top, tr("Haut", "Top"));
            ui.selectable_value(&mut s.valign, VAlign::Middle, tr("Milieu", "Middle"));
            ui.selectable_value(&mut s.valign, VAlign::Bottom, tr("Bas", "Bottom"));
        });
        ui.end_row();
        ui.label(tr("Marge", "Margin"));
        ui.add(egui::Slider::new(&mut s.margin, 0.0..=30.0).step_by(0.5).suffix(" %"));
        ui.end_row();
        ui.label(tr("Interligne", "Line spacing"));
        ui.add(egui::Slider::new(&mut s.line_spacing, 0.6..=2.5).step_by(0.05));
        ui.end_row();
        ui.label(tr("Fond", "Background"));
        ui.horizontal(|ui| {
            color_edit(ui, &mut s.background);
            match &t.background {
                Some(p) => {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    ui.label(RichText::new(name).color(TEXT_DIM).small()).on_hover_text(p.display().to_string());
                    if ui.button(tr("Retirer l'image", "Remove image")).clicked() {
                        t.background = None;
                    }
                }
                None => {
                    if ui.add_enabled(dialog_free, egui::Button::new(tr("Image de fond…", "Background image…"))).on_hover_text(tr("Une image sous le texte, agrandie pour couvrir l'écran", "An image under the text, enlarged to cover the screen")).clicked() {
                        ask.pick_background = true;
                    }
                }
            }
        });
        ui.end_row();
    });
    if t.text.trim().is_empty() {
        ui.label(RichText::new(tr("Texte vide : le cue affiche le fond seul.", "Empty text: the cue shows the background only.")).color(TEXT_DIM));
    }
    ui.add_space(6.0);
    preview(ui, id, t);
    *t != before
}

/// Aperçu réduit du rendu, refait quand le texte change.
fn preview(ui: &mut egui::Ui, id: egui::Id, t: &TextCue) {
    let (ow, oh) = output_size();
    let w = ui.available_width().clamp(160.0, 560.0);
    let h = w * oh as f32 / ow as f32;
    let (pw, ph) = ((w * ui.ctx().pixels_per_point()).round() as u32, (h * ui.ctx().pixels_per_point()).round() as u32);
    let key = {
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(t).unwrap_or_default().hash(&mut hs);
        (pw, ph).hash(&mut hs);
        hs.finish()
    };
    let cached: Option<(u64, egui::TextureHandle)> = ui.data_mut(|d| d.get_temp(id.with("apercu")));
    let tex = match cached {
        Some((k, tex)) if k == key => tex,
        _ => {
            let bg = t.background.as_ref().and_then(|p| image::open(p).ok()).map(|i| i.to_rgba8());
            let img = star_text::render(&t.text, &t.style, bg.as_ref(), pw.max(1), ph.max(1));
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            let tex = ui.ctx().load_texture(format!("texte-apercu-{id:?}"), ci, egui::TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(id.with("apercu"), (key, tex.clone())));
            tex
        }
    };
    ui.label(RichText::new(tr("Aperçu", "Preview")).color(TEXT_DIM).small());
    ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(w, h)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_dessinee_puis_refaite_quand_le_texte_change() {
        let mut c = new_cue();
        let first = c.path.clone().expect("image du cue Texte");
        assert!(first.exists());
        assert!(!ensure(&mut c), "rien n'a changé : même image");
        c.text.as_mut().unwrap().text = "Autre texte".into();
        assert!(ensure(&mut c));
        let second = c.path.clone().unwrap();
        assert_ne!(first, second);
        let img = image::open(&second).unwrap();
        assert_eq!((img.width(), img.height()), output_size());
    }

    #[test]
    fn le_cache_n_est_pas_un_media_du_projet() {
        let mut p = crate::project::Project::default();
        let mut c = new_cue();
        p.cuelist.cues.push(c.clone());
        assert!(p.missing_files().is_empty(), "l'image dessinée n'est jamais « introuvable »");
        c.text.as_mut().unwrap().background = Some("/nulle/part/fond.jpg".into());
        p.cuelist.cues[0] = c;
        assert_eq!(p.missing_files(), vec![PathBuf::from("/nulle/part/fond.jpg")]);
        // Relu depuis le fichier projet : le texte et sa mise en forme reviennent.
        let json = serde_json::to_string(&p.cuelist).unwrap();
        let back: crate::project::CuelistData = serde_json::from_str(&json).unwrap();
        assert_eq!(back.cues[0].text, p.cuelist.cues[0].text);
    }

    #[test]
    fn rendus_simultanes_du_meme_texte() {
        // Texte propre à ce test : l'image n'est pas encore dans le cache.
        let unique = format!("Simultané {} {:?}", std::process::id(), std::time::SystemTime::now());
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let unique = unique.clone();
                std::thread::spawn(move || {
                    let mut c = CueData { text: Some(TextCue { text: unique, ..TextCue::default() }), ..CueData::default() };
                    ensure(&mut c);
                    c.path
                })
            })
            .collect();
        let paths: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let first = paths[0].clone().expect("chaque rendu a son image");
        assert!(paths.iter().all(|p| p.as_ref() == Some(&first)));
        assert!(image::open(&first).is_ok(), "image complète, lisible");
        let left = std::fs::read_dir(cache_dir()).unwrap().flatten().filter(|e| e.path().to_string_lossy().contains(&format!("{}-", std::process::id())) && e.path().extension().is_some_and(|x| x == "tmp")).count();
        assert_eq!(left, 0, "aucun fichier provisoire laissé");
    }

    #[test]
    fn premiere_ligne() {
        assert_eq!(first_line("\n  Bonjour  \nà tous"), "Bonjour");
    }
}
