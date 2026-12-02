//! Ouverture et fermeture communes aux applis Star qui ont des projets (JingleStar, CueStar).
//!
//! - Au lancement, [`start_screen`] propose : ouvrir le dernier projet, nouveau projet, ouvrir
//!   un projet… et, si la session précédente n'a pas été enregistrée, la reprendre.
//! - À la fermeture de la fenêtre principale, [`CloseGuard`] demande d'enregistrer le projet
//!   s'il a des modifications non enregistrées : Enregistrer, Ne pas enregistrer, Annuler.
//!
//! ```ignore
//! // À chaque image, fenêtre principale :
//! if let Some(CloseAction::Save) = self.close.update(ui.ctx(), self.modified, &name) {
//!     self.save(ui.ctx()); // l'appli enregistre comme d'habitude ; la fenêtre se ferme
//! }                        // dès que `modified` repasse à faux.
//! // Boîte « Enregistrer sous » annulée : self.close.abort();
//! ```

use std::path::Path;

use egui::{vec2, Align, Button, Color32, Layout, RichText, Ui};
use star_core::i18n::tr;

use crate::app_bar::{self, Logo};
use crate::theme::*;

/// Choix de l'écran d'accueil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartChoice {
    /// Ouvrir le dernier projet enregistré.
    OpenLast,
    /// Projet vierge.
    New,
    /// Choisir un fichier projet (l'appli ouvre sa boîte « Ouvrir »).
    Open,
    /// Garder la session restaurée (modifications non enregistrées de la dernière fois).
    Resume,
}

/// Ce que l'écran d'accueil doit montrer.
pub struct StartInfo<'a> {
    pub logo: Logo,
    /// « JingleStar », « CueStar ».
    pub app: &'a str,
    pub version: &'a str,
    /// Dernier projet enregistré, s'il y en a un.
    pub last: Option<&'a Path>,
    /// Nom affiché du dernier projet (sinon le nom du fichier).
    pub last_name: Option<&'a str>,
    /// La session restaurée diffère du dernier projet enregistré : proposer de la reprendre.
    pub resume: bool,
    /// Une boîte de fichiers est ouverte : boutons inactifs en attendant.
    pub busy: bool,
}

/// Écran d'accueil, plein cadre, à dessiner à la place de l'interface tant qu'aucun choix n'est
/// fait. Entrée = premier choix possible (dernier projet, sinon nouveau).
pub fn start_screen(ui: &mut Ui, info: &StartInfo) -> Option<StartChoice> {
    let mut choice = None;
    let last_ok = info.last.is_some_and(|p| p.exists());
    egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(24)).show(ui, |ui| {
        let width = 420.0_f32.min(ui.available_width());
        let height = if info.resume { 380.0 } else { 330.0 };
        let top = ((ui.available_height() - height) * 0.45).max(0.0);
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            ui.set_max_width(width);
            ui.horizontal(|ui| {
                // Logo et nom centrés : largeur approximative du groupe.
                ui.add_space(((width - 230.0) * 0.5).max(0.0));
                app_bar::logo(ui, info.logo, 40.0);
                ui.add_space(8.0);
                ui.label(RichText::new(info.app).size(30.0).family(logo_family()).color(Color32::WHITE));
            });
            ui.label(RichText::new(format!("v{}", info.version)).small().color(TEXT_DIM));
            ui.add_space(22.0);

            let big = |ui: &mut Ui, text: RichText, enabled: bool, primary: bool| {
                let b = Button::new(text).min_size(vec2(width, 46.0)).fill(if primary && enabled { ACCENT } else { PANEL_HI });
                ui.add_enabled(enabled && !info.busy, b)
            };

            // Dernier projet : son nom en gros, le chemin en infobulle.
            let name = info
                .last_name
                .filter(|n| !n.trim().is_empty())
                .map(str::to_string)
                .or_else(|| info.last.and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()));
            let label = match &name {
                Some(n) => format!("{} : {n}", tr("Ouvrir le dernier projet", "Open last project")),
                None => tr("Ouvrir le dernier projet", "Open last project").to_string(),
            };
            let ink = if last_ok { PLAYING_INK } else { TEXT_DIM };
            let r = big(ui, RichText::new(label).size(16.0).strong().color(ink), last_ok, true);
            let r = match info.last {
                Some(p) if last_ok => r.on_hover_text(p.display().to_string()),
                Some(p) => r.on_disabled_hover_text(format!("{} : {}", tr("Fichier introuvable", "File not found"), p.display())),
                None => r.on_disabled_hover_text(tr("Aucun projet enregistré pour l'instant", "No saved project yet")),
            };
            if r.clicked() {
                choice = Some(StartChoice::OpenLast);
            }
            ui.add_space(8.0);
            if big(ui, RichText::new(tr("Nouveau projet", "New project")).size(16.0), true, !last_ok).clicked() {
                choice = Some(StartChoice::New);
            }
            ui.add_space(8.0);
            if big(ui, RichText::new(tr("Ouvrir un projet…", "Open a project…")).size(16.0), true, false).clicked() {
                choice = Some(StartChoice::Open);
            }
            if info.resume {
                ui.add_space(16.0);
                let tip = tr(
                    "Retrouve le projet tel qu'il était à la dernière fermeture, avec ses modifications non enregistrées",
                    "Gets the project back as it was when last closed, with its unsaved changes",
                );
                if ui
                    .add_enabled(!info.busy, Button::new(RichText::new(tr("Reprendre les modifications non enregistrées", "Resume unsaved changes")).color(TEXT)).frame(false))
                    .on_hover_text(tip)
                    .clicked()
                {
                    choice = Some(StartChoice::Resume);
                }
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.label(RichText::new(tr("Entrée : premier choix", "Enter: first choice")).small().color(TEXT_DIM));
            });
        });
    });
    if choice.is_none() && !info.busy && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        choice = Some(if last_ok { StartChoice::OpenLast } else { StartChoice::New });
    }
    choice
}

/// Demande à la fermeture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// L'appli doit enregistrer le projet (« Enregistrer », ou « Enregistrer sous » s'il n'a pas
    /// de fichier). La fenêtre se ferme dès que le projet n'est plus modifié.
    Save,
}

/// Question « Enregistrer les modifications ? » à la fermeture de la fenêtre principale.
#[derive(Default)]
pub struct CloseGuard {
    asking: bool,
    /// Enregistrement demandé : fermer dès que le projet n'est plus modifié.
    saving: bool,
    /// Fermeture acceptée : on ne redemande plus.
    allowed: bool,
}

impl CloseGuard {
    /// À appeler à chaque image, dans la fenêtre principale. `name` : nom du projet affiché.
    pub fn update(&mut self, ctx: &egui::Context, modified: bool, name: &str) -> Option<CloseAction> {
        if self.saving && !modified {
            self.saving = false;
            self.close_now(ctx);
            return None;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.allowed && modified {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.asking = true;
            self.saving = false;
        }
        if !self.asking {
            return None;
        }
        let mut action = None;
        let modal = egui::Modal::new(egui::Id::unique("star-close-guard")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(tr("Enregistrer les modifications ?", "Save changes?")).size(17.0).strong().color(Color32::WHITE));
            ui.add_space(6.0);
            let what = if name.trim().is_empty() { tr("Le projet sans titre", "The untitled project").to_string() } else { format!("« {} »", name.trim()) };
            ui.label(format!("{what} {}", tr("a des modifications non enregistrées.", "has unsaved changes.")));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let save = ui.add(Button::new(RichText::new(tr("Enregistrer", "Save")).strong().color(PLAYING_INK)).fill(ACCENT).min_size(vec2(110.0, 30.0)));
                if save.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    action = Some(1);
                }
                if ui.add(Button::new(tr("Ne pas enregistrer", "Don't save")).min_size(vec2(0.0, 30.0))).clicked() {
                    action = Some(2);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Button::new(tr("Annuler", "Cancel")).min_size(vec2(0.0, 30.0))).clicked() {
                        action = Some(3);
                    }
                });
            });
        });
        if modal.should_close() && action.is_none() {
            action = Some(3); // Échap ou clic à côté : annuler.
        }
        match action {
            Some(1) => {
                self.asking = false;
                self.saving = true;
                Some(CloseAction::Save)
            }
            Some(2) => {
                self.asking = false;
                self.close_now(ctx);
                None
            }
            Some(_) => {
                self.asking = false;
                None
            }
            None => None,
        }
    }

    /// L'enregistrement demandé n'a pas eu lieu (boîte « Enregistrer sous » annulée, erreur) :
    /// la fenêtre reste ouverte.
    pub fn abort(&mut self) {
        self.saving = false;
    }

    /// La question est affichée (l'appli peut ignorer ses raccourcis en attendant).
    pub fn asking(&self) -> bool {
        self.asking
    }

    fn close_now(&mut self, ctx: &egui::Context) {
        self.allowed = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}
