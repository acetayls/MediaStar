//! Réglages propres à une machine (JSON dans le dossier de configuration), gardés à part du
//! projet : ouvrir un projet venu d'un autre ordinateur ne change ni la carte son, ni l'écran
//! de sortie, ni les télécommandes.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;

/// Lit `path` ; `None` s'il manque ou ne se lit pas. Un fichier présent mais mal formé (retour
/// à une version antérieure, modifié à la main) est copié à côté (« <nom>.illisible-<date> »)
/// avant que les valeurs par défaut ne l'écrasent au prochain enregistrement.
pub fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let aside = path.with_file_name(format!("{name}.illisible-{}", crate::time::now(true)));
            let kept = std::fs::write(&aside, &text).is_ok();
            crate::log::warn(&format!(
                "Réglages illisibles ({e}) : {}, valeurs par défaut{}",
                path.display(),
                if kept {
                    format!(" ; fichier gardé : {}", aside.display())
                } else {
                    String::new()
                }
            ));
            None
        }
    }
}

/// Enregistre `value` dans `path` de façon sûre (fichier temporaire forcé sur le disque, puis
/// renommé) : une coupure de courant ne laisse pas un fichier vide.
pub fn save<T: Serialize>(path: &Path, value: &T) -> anyhow::Result<()> {
    crate::document::write_atomic(path, serde_json::to_string_pretty(value)?.as_bytes(), false)
}
