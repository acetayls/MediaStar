//! Réglages de la sortie DMX de cette machine (fichier `dmx.json` du dossier de configuration) :
//! protocoles, adresses et univers dépendent du matériel, pas du spectacle.

pub use star_dmx::Config;

fn path() -> Option<std::path::PathBuf> {
    crate::project::APP.config_file("dmx.json")
}

pub fn load() -> Config {
    path().and_then(|p| star_core::prefs::load(&p)).unwrap_or_default()
}

pub fn save(c: &Config) {
    if let Some(p) = path() {
        let _ = star_core::prefs::save(&p, c);
    }
}
