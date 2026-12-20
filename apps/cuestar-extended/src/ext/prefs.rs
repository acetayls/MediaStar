//! Réglages d'Extended propres à cette machine (fichier `extended.json`) : l'écran de la
//! 2ème sortie. Le DMX a son propre fichier (`dmx.json`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Nom système de l'écran de la 2ème sortie (vide : une fenêtre libre).
    pub second_screen: Option<String>,
}

fn path() -> Option<std::path::PathBuf> {
    crate::project::APP.config_file("extended.json")
}

pub fn load() -> Prefs {
    path().and_then(|p| star_core::prefs::load(&p)).unwrap_or_default()
}

pub fn save(p: &Prefs) {
    if let Some(f) = path() {
        let _ = star_core::prefs::save(&f, p);
    }
}
