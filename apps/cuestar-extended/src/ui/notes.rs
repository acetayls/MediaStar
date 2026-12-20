//! Panneau Texte : la conduite écrite, enregistrée avec le projet. Le panneau vient de
//! `star_ui::notes`, comme le module Texte de JingleStar. Chaque onglet (Cuelist, Diaporama,
//! Présentation) a son propre texte : le panneau montre celui de l'onglet affiché.

use egui::Rect;

/// Noms des textes, dans l'ordre de `NotesPanel::texts`.
pub fn tabs() -> [&'static str; 3] {
    [
        "Cuelist",
        star_core::i18n::tr("Diaporama", "Slideshow"),
        star_core::i18n::tr("Présentation", "Presentation"),
    ]
}

pub struct NotesPanel {
    /// Texte de chaque onglet (voir `tabs`).
    pub texts: [String; 3],
    /// Onglet affiché.
    pub current: usize,
    /// Zoom du texte, gardé le temps de la session (le format du projet ne le prévoit pas).
    pub zoom: f32,
    /// Fichier texte à importer, demandé par le bouton « Importer… », et l'onglet qui l'a demandé.
    pub import_requested: bool,
    pub import_tab: usize,
}

impl Default for NotesPanel {
    fn default() -> Self {
        Self {
            texts: Default::default(),
            current: 0,
            zoom: 1.0,
            import_requested: false,
            import_tab: 0,
        }
    }
}

impl NotesPanel {
    /// Barre de mise en forme et grand champ libre. Renvoie vrai si le champ a le clavier.
    pub fn ui(&mut self, ui: &mut egui::Ui, area: Rect) -> bool {
        let i = self.current.min(2);
        let out = star_ui::notes::notes_editor(ui, ("cuestar", i), &self.texts[i], self.zoom, area);
        if let Some(text) = out.text {
            self.texts[i] = text;
        }
        if let Some(zoom) = out.zoom {
            self.zoom = zoom;
        }
        if out.import {
            self.import_requested = true;
            self.import_tab = i;
        }
        out.focused
    }

    /// Ajoute un fichier texte (.txt, .md) à la suite du texte de l'onglet qui l'a demandé.
    /// Renvoie le message d'état.
    pub fn import(&mut self, path: &std::path::Path) -> Result<String, String> {
        let i = self.import_tab.min(2);
        let (text, status) = star_ui::notes::import(&self.texts[i], path)?;
        self.texts[i] = text;
        Ok(status)
    }
}
