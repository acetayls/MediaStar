//! Accueil de MediaStar, composé comme son icône : des tuiles en grille 2 × 2 sur un fond dégradé,
//! chacune avec son bandeau de couleur et son symbole (l'étoile du centre en moins). Une tuile
//! lance son module dans son propre processus (ce même exe relancé avec `--jingle`, `--cue` ou `--old`) ;
//! l'accueil se ferme ensuite (réglage, par défaut sous macOS : une icône de moins dans le Dock)
//! ou reste ouvert pour en lancer un autre.

use eframe::egui;
use egui::{pos2, vec2, Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke};
use serde::{Deserialize, Serialize};
use star_core::i18n::{self, tr, Lang};
use star_ui::{app_bar, theme};
use std::process::{Child, Command, Stdio};

use crate::update::Updater;

/// Version de MediaStar (indépendante de celles des modules).
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Dossier de réglages de MediaStar (celui de l'accueil ; chaque module garde le sien).
static APP: star_core::app::App = star_core::app::App::new("MediaStar");

/// Réglages de l'accueil retenus d'un lancement à l'autre.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    language: Lang,
    /// Recherche d'une nouvelle version au lancement de l'accueil.
    check_updates: bool,
    /// Dernière vérification sans nouvelle version (secondes depuis 1970) : la suivante attend 12 h.
    last_update_check: u64,
    /// Fermer l'accueil une fois un module lancé (le module continue seul).
    close_after_launch: bool,
}

impl Default for Settings {
    /// Interface en anglais par défaut, vérification des mises à jour active. L'accueil se ferme
    /// après le lancement d'un module sous macOS (chaque module a déjà son icône dans le Dock) et
    /// reste ouvert sous Windows et Linux.
    fn default() -> Self {
        Self {
            language: Lang::En,
            check_updates: true,
            last_update_check: 0,
            close_after_launch: cfg!(target_os = "macos"),
        }
    }
}

/// Délai entre deux vérifications au lancement tant qu'il n'y a rien de nouveau.
const UPDATE_CHECK_EVERY: u64 = 12 * 3600;

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Vérification de mise à jour due : 12 h depuis la dernière, ou date retenue dans le futur
/// (horloge de la machine revenue en arrière), qui sinon bloquerait les vérifications.
fn update_due(now: u64, last: u64) -> bool {
    last > now || now - last >= UPDATE_CHECK_EVERY
}

fn settings_path() -> Option<std::path::PathBuf> {
    APP.config_file("accueil.json")
}

// Couleurs de l'icône (assets/logo/mediastar-icone-app.svg).
const FOND_HAUT: Color32 = Color32::from_rgb(0x2d, 0x2d, 0x34);
const FOND_BAS: Color32 = Color32::from_rgb(0x16, 0x16, 0x1a);
const TUILE: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x33);
const TUILE_SURVOL: Color32 = Color32::from_rgb(0x35, 0x35, 0x3d);
const ENCRE: Color32 = Color32::from_rgb(0x20, 0x20, 0x26);
const BLEU: Color32 = Color32::from_rgb(0x4a, 0x8f, 0xdb);
const VERT: Color32 = Color32::from_rgb(0x4f, 0xae, 0x58);
const VIOLET: Color32 = Color32::from_rgb(0x9b, 0x6b, 0xd3);

pub fn run() {
    star_core::log::init(APP);
    star_core::log::install_panic_hook(&format!("Démarrage de MediaStar {VERSION}"));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MediaStar")
            .with_inner_size([640.0, 650.0])
            .with_min_inner_size([520.0, 550.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../assets/icons/mediastar-fenetre-256.png"
                ))
                .expect("icône PNG valide"),
            ),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "MediaStar",
        options,
        Box::new(|cc| Ok(Box::new(Home::new(cc)))),
    ) {
        star_core::log::critical(&format!("Erreur au démarrage de MediaStar : {e}"));
    }
}

/// Exécutable à lancer pour un module. Sous macOS, chaque module a son propre paquet
/// (`MediaStar.app/Contents/Helpers/CueStar.app`), pour avoir son nom et son icône dans le Dock ;
/// sans lui (build de développement), c'est l'exécutable courant.
fn module_exe(exe: &std::path::Path, arg: &str) -> std::path::PathBuf {
    if cfg!(target_os = "macos") {
        let (app, bin) = match arg {
            "--jingle" => ("JingleStar", "jinglestar"),
            "--cue" => ("CueStar", "cuestar"),
            "--old" => ("OldStar", "oldstar"),
            _ => return exe.to_path_buf(),
        };
        if let Some(dir) = exe.parent() {
            let p = dir
                .join("../Helpers")
                .join(format!("{app}.app/Contents/MacOS"))
                .join(bin);
            if p.is_file() {
                return p;
            }
        }
    }
    exe.to_path_buf()
}

#[derive(Clone, Copy)]
enum Glyph {
    Casque,
    Lecture,
    Fader,
}

struct Module {
    name: &'static str,
    phrase_fr: &'static str,
    phrase_en: &'static str,
    /// `None` : pas encore disponible (« bientôt »).
    version: Option<&'static str>,
    color: Color32,
    glyph: Glyph,
    /// Argument de relance ; `None` : pas encore disponible.
    arg: Option<&'static str>,
}

const MODULES: [Module; 3] = [
    Module {
        name: "JingleStar",
        phrase_fr: "Jingles et playlists sur plusieurs sorties audio",
        phrase_en: "Jingles and playlists on several audio outputs",
        version: Some(jinglestar::VERSION),
        color: BLEU,
        glyph: Glyph::Casque,
        arg: Some("--jingle"),
    },
    Module {
        name: "CueStar",
        phrase_fr: "Diffusion vidéo : lecteur, diaporama, cuelist",
        phrase_en: "Video playback: player, slideshow, cuelist",
        version: Some(cuestar::VERSION),
        color: VERT,
        glyph: Glyph::Lecture,
        arg: Some("--cue"),
    },
    Module {
        name: "OldStar",
        phrase_fr: "Télécommande web pour « vieille » tablette : console, applis, fenêtres",
        phrase_en: "Web remote for an \"old\" tablet: console, apps, windows",
        version: Some(oldstar::VERSION),
        color: VIOLET,
        glyph: Glyph::Fader,
        arg: Some("--old"),
    },
];

struct Home {
    /// Modules lancés, gardés pour récupérer leur fin (pas de processus zombies sous Unix).
    children: Vec<Child>,
    error: Option<String>,
    settings: Settings,
    updater: Updater,
}

impl Home {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let settings: Settings = settings_path()
            .and_then(|p| star_core::prefs::load(&p))
            .unwrap_or_default();
        i18n::set_lang(settings.language);
        let mut updater = Updater::new();
        if settings.check_updates && update_due(now_secs(), settings.last_update_check) {
            updater.check(&cc.egui_ctx, true);
        }
        Self {
            children: Vec::new(),
            error: None,
            settings,
            updater,
        }
    }

    fn save_settings(&mut self) {
        if let Some(p) = settings_path() {
            if let Err(e) = star_core::prefs::save(&p, &self.settings) {
                self.error = Some(format!(
                    "{} : {e}",
                    tr("Réglages non enregistrés", "Settings not saved")
                ));
            }
        }
    }

    /// Lance un module ; vrai s'il est parti.
    fn launch(&mut self, name: &str, arg: &str) -> bool {
        let result = std::env::current_exe().and_then(|exe| {
            let mut cmd = Command::new(module_exe(&exe, arg));
            cmd.arg(arg).stdin(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW : pas de console (build de dev).
            }
            cmd.spawn()
        });
        match result {
            Ok(child) => {
                self.children.push(child);
                self.error = None;
                true
            }
            Err(e) => {
                self.error = Some(format!(
                    "{} {name} : {e}",
                    tr("Impossible de lancer", "Could not start")
                ));
                false
            }
        }
    }
}

impl eframe::App for Home {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.children
            .retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        let mut clicked = None;
        // Barre commune à la suite : logo et nom ; choix de la langue et mise à jour à droite.
        app_bar::show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                app_bar::identity(ui, app_bar::Logo::Media, "MediaStar", false);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let before = self.settings.language;
                    ui.selectable_value(&mut self.settings.language, Lang::En, "English");
                    ui.selectable_value(&mut self.settings.language, Lang::Fr, "Français");
                    if self.settings.language != before {
                        i18n::set_lang(self.settings.language);
                        self.save_settings();
                    }
                    ui.add_space(8.0);
                    // Nouvelle version : pastille jaune ; sinon un bouton discret.
                    let (label, on) = match self.updater.available() {
                        Some(v) => (
                            format!(
                                "{} {v} {}",
                                tr("Version", "Version"),
                                tr("disponible", "available")
                            ),
                            true,
                        ),
                        None => (tr("Mise à jour", "Update").to_owned(), self.updater.open),
                    };
                    if ui.add(app_bar::text_button(&label, on)).clicked() {
                        self.updater.open = !self.updater.open;
                    }
                });
            });
        });
        // Modules ouverts, lancés d'ici ou directement (verrou d'instance tenu) : l'installeur les fermerait.
        let modules_open = !self.children.is_empty()
            || (self.updater.open
                && ["JingleStar", "CueStar"]
                    .iter()
                    .any(|n| star_core::app::App::new(n).is_running()));
        let out = self
            .updater
            .ui(&ctx, &mut self.settings.check_updates, modules_open);
        if out.up_to_date {
            self.settings.last_update_check = now_secs();
        }
        if out.up_to_date || out.settings_changed {
            self.save_settings();
        }
        if out.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let full = ui.max_rect();
                gradient(ui.painter(), full);

                // Grille 2×2 : marges et écart dans les proportions de l'icône.
                // Pied : réglage de fermeture, puis version.
                let footer = 48.0;
                let margin = 28.0;
                let area = Rect::from_min_max(
                    full.min + vec2(margin, margin),
                    full.max - vec2(margin, margin + footer),
                );
                // Pixels entiers : bandeau, fond et liseré de survol tombent exactement au même endroit.
                let area = Rect::from_min_max(area.min.round(), area.max.round());
                let gap = (area.width().min(area.height()) * 0.045).max(14.0).round();
                let tile = vec2(
                    ((area.width() - gap) / 2.0).floor(),
                    ((area.height() - gap) / 2.0).floor(),
                );
                for (i, m) in MODULES.iter().enumerate() {
                    let (col, row) = ((i % 2) as f32, (i / 2) as f32);
                    // Tuile seule sur la dernière rangée : centrée.
                    let col = if i + 1 == MODULES.len() && i % 2 == 0 {
                        0.5
                    } else {
                        col
                    };
                    let x = (col * (tile.x + gap)).round();
                    let rect = Rect::from_min_size(area.min + vec2(x, row * (tile.y + gap)), tile);
                    if draw_tile(ui, rect, m) {
                        clicked = m.arg.map(|a| (m.name, a));
                    }
                }

                // Fermer l'accueil après le lancement d'un module : case centrée au-dessus de la version.
                let row = Rect::from_center_size(
                    pos2(full.center().x, full.max.y - 44.0),
                    vec2(full.width() - 2.0 * margin, 20.0),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(row)
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                    |ui| {
                        let text = egui::RichText::new(tr(
                            "Fermer l'accueil après l'ouverture d'une appli",
                            "Close this window after opening an app",
                        ))
                        .size(12.0)
                        .color(theme::TEXT_DIM);
                        if ui
                            .checkbox(&mut self.settings.close_after_launch, text)
                            .changed()
                        {
                            self.save_settings();
                        }
                    },
                );

                // Pied : erreur éventuelle, puis version de MediaStar et version de build, discrètement.
                let painter = ui.painter();
                let y = full.max.y - footer / 2.0 - 4.0;
                if let Some(e) = &self.error {
                    painter.text(
                        pos2(full.center().x, area.max.y + 4.0),
                        egui::Align2::CENTER_TOP,
                        e,
                        font(13.0),
                        theme::STOP,
                    );
                }
                painter.text(
                    pos2(full.center().x, y),
                    egui::Align2::CENTER_CENTER,
                    format!(
                        "MediaStar v{VERSION} · {} · {}",
                        env!("STAR_GIT"),
                        env!("STAR_BUILD_DATE")
                    ),
                    font(11.0),
                    theme::TEXT_DIM,
                );
            });
        if let Some((name, arg)) = clicked {
            // Module parti : l'accueil se ferme si demandé (le module tourne dans son propre processus).
            if self.launch(name, arg) && self.settings.close_after_launch {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        // Relevé régulier de la fin des modules lancés.
        if !self.children.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
    }
}

fn font(size: f32) -> egui::FontId {
    egui::FontId::proportional(size)
}

/// Fond dégradé du haut vers le bas, comme celui de l'icône.
fn gradient(painter: &egui::Painter, rect: Rect) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), FOND_HAUT);
    mesh.colored_vertex(rect.right_top(), FOND_HAUT);
    mesh.colored_vertex(rect.right_bottom(), FOND_BAS);
    mesh.colored_vertex(rect.left_bottom(), FOND_BAS);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Une tuile : bandeau de couleur avec le nom, symbole et phrase (« bientôt » en plus si pas encore
/// disponible ; la version des applis n'est plus affichée). Vrai si cliquée.
fn draw_tile(ui: &mut egui::Ui, rect: Rect, m: &Module) -> bool {
    let enabled = m.arg.is_some() && m.version.is_some();
    let id = egui::Id::unique(("accueil", m.name));
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && resp.hovered();
    // Module pas encore disponible : tuile estompée.
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.45) };
    let color = fade(m.color);
    let painter = ui.painter_at(rect);

    // Tuile et bandeau (rayon et hauteur du bandeau dans les proportions de l'icône : 50 et 52 sur 316).
    let radius = (rect.width().min(rect.height()) * 0.12).min(28.0).round();
    let corner = CornerRadius::same(radius as u8);
    let band = (rect.height() * 0.16).clamp(30.0, 44.0);
    painter.rect_filled(rect, corner, if hovered { TUILE_SURVOL } else { TUILE });
    let band_rect = Rect::from_min_size(rect.min, vec2(rect.width(), band));
    painter.rect_filled(
        band_rect,
        CornerRadius {
            nw: radius as u8,
            ne: radius as u8,
            sw: 0,
            se: 0,
        },
        color,
    );
    if hovered {
        // Même rectangle et mêmes arrondis que la tuile et son bandeau : le liseré part du haut du bandeau.
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(2.0, m.color),
            egui::StrokeKind::Inside,
        );
    }
    painter.text(
        band_rect.center(),
        egui::Align2::CENTER_CENTER,
        m.name,
        egui::FontId::new(band * 0.55, theme::logo_family()),
        if enabled {
            ENCRE
        } else {
            ENCRE.gamma_multiply(0.8)
        },
    );

    // Symbole, puis phrase en bas de la tuile (et « bientôt » sous la phrase d'une appli pas encore
    // disponible). La version de chaque appli n'est plus affichée : seule celle de MediaStar l'est,
    // en bas de l'accueil. La zone du bas garde la même hauteur partout, pour des symboles de même taille.
    let text_h = 52.0;
    let body = Rect::from_min_max(
        pos2(rect.min.x, band_rect.max.y),
        pos2(rect.max.x, rect.max.y - text_h),
    );
    let size = (body.height() * 0.78).min(body.width() * 0.5);
    let glyph_rect = Rect::from_center_size(body.center(), vec2(size, size));
    draw_glyph(&painter, glyph_rect, m.glyph, color);

    let galley = painter.layout(
        tr(m.phrase_fr, m.phrase_en).to_owned(),
        font(13.0),
        fade(theme::TEXT),
        rect.width() - 28.0,
    );
    // Appli disponible : phrase centrée dans la zone du bas ; sinon en haut, « bientôt » dessous.
    let phrase_y = if m.version.is_some() {
        rect.max.y - (text_h + galley.size().y) / 2.0
    } else {
        rect.max.y - text_h
    };
    let phrase_pos = pos2(rect.center().x - galley.size().x / 2.0, phrase_y);
    painter.galley(phrase_pos, galley, fade(theme::TEXT));
    if m.version.is_none() {
        painter.text(
            pos2(rect.center().x, rect.max.y - 12.0),
            egui::Align2::CENTER_BOTTOM,
            tr("bientôt", "coming soon"),
            font(12.0),
            m.color.gamma_multiply(0.8),
        );
    }

    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp.on_hover_text(tr("Pas encore disponible", "Not available yet"))
    };
    resp.clicked()
}

/// Symboles de l'icône, dessinés dans une grille de 100 × 100 ramenée à `rect`.
fn draw_glyph(painter: &egui::Painter, rect: Rect, glyph: Glyph, color: Color32) {
    let s = rect.width() / 100.0;
    let p = |x: f32, y: f32| rect.min + vec2(x * s, y * s);
    // Trait à bouts ronds (egui ne fait pas de bouts ronds) : ligne brisée et disques aux extrémités.
    let line = |pts: Vec<Pos2>, w: f32| {
        let w = w * s;
        if let (Some(a), Some(b)) = (pts.first().copied(), pts.last().copied()) {
            painter.circle_filled(a, w / 2.0, color);
            painter.circle_filled(b, w / 2.0, color);
        }
        for q in pts.iter().skip(1).take(pts.len().saturating_sub(2)) {
            painter.circle_filled(*q, w / 2.0, color);
        }
        painter.add(Shape::line(pts, Stroke::new(w, color)));
    };
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32| -> Vec<Pos2> {
        let n = 24;
        (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                p(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    };
    let rrect = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        painter.rect_filled(
            Rect::from_min_size(p(x, y), vec2(w * s, h * s)),
            CornerRadius::same((r * s) as u8),
            color,
        );
    };
    use std::f32::consts::PI;
    match glyph {
        Glyph::Casque => {
            let mut pts = vec![p(16.5, 62.0)];
            pts.extend(arc(50.0, 52.0, 33.5, PI, 2.0 * PI));
            pts.push(p(83.5, 62.0));
            line(pts, 13.0);
            rrect(10.0, 50.0, 25.0, 38.0, 9.0);
            rrect(65.0, 50.0, 25.0, 38.0, 9.0);
        }
        Glyph::Lecture => {
            let tri = vec![p(31.0, 19.0), p(85.0, 50.0), p(31.0, 81.0)];
            painter.add(Shape::convex_polygon(tri.clone(), color, Stroke::NONE));
            let mut closed = tri.clone();
            closed.push(tri[0]);
            line(closed, 12.0);
        }
        Glyph::Fader => {
            line(vec![p(20.0, 12.0), p(20.0, 88.0)], 8.0);
            rrect(7.0, 32.0, 26.0, 16.0, 3.5);
            painter.circle_filled(p(70.0, 80.0), 6.0 * s, color);
            for r in [15.0, 27.0, 39.0] {
                line(arc(70.0, 80.0, r, 1.25 * PI, 1.75 * PI), 10.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_check_survives_a_clock_going_back() {
        assert!(!update_due(1_000, 1_000));
        assert!(update_due(1_000 + UPDATE_CHECK_EVERY, 1_000));
        assert!(update_due(1_000, 5_000), "date retenue dans le futur");
    }
}
