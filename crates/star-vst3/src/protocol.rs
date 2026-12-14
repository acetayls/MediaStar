//! Messages échangés entre l'appli et un hôte de plugins (une ligne JSON par message).

use serde::{Deserialize, Serialize};

/// Un plugin installé, tel que le scan le décrit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginInfo {
    pub name: String,
    pub vendor: String,
    pub version: String,
    /// Sous-catégories VST3 (« Fx|Reverb », « Fx|Dynamics »…).
    pub category: String,
    /// Identifiant de classe VST3, en hexadécimal (32 caractères).
    pub cid: String,
    /// Chemin du fichier ou du dossier `.vst3`.
    pub path: String,
}

impl PluginInfo {
    pub fn to_ref(&self) -> PluginRef {
        PluginRef {
            name: self.name.clone(),
            vendor: self.vendor.clone(),
            cid: self.cid.clone(),
            path: self.path.clone(),
        }
    }
}

/// Ce qu'il faut pour recharger un plugin : l'identifiant de classe fait foi, le chemin sert
/// à le trouver vite (et le nom à le retrouver si le fichier a été déplacé).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct PluginRef {
    pub name: String,
    pub vendor: String,
    pub cid: String,
    pub path: String,
}

/// État d'un plugin (préréglage en cours), en base64 : partie audio et partie interface.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SlotState {
    pub component: String,
    pub controller: String,
}

impl SlotState {
    pub fn is_empty(&self) -> bool {
        self.component.is_empty() && self.controller.is_empty()
    }
}

/// Slots de plugins de chaque chaîne de clip.
pub const CLIP_SLOTS: usize = 2;

/// Numéro, dans l'hôte, du slot `j` de la chaîne de clip `chain` (1, 2, …), après les
/// `module_slots` slots du module.
pub fn clip_slot(module_slots: usize, chain: u32, j: usize) -> usize {
    module_slots + (chain.max(1) as usize - 1) * CLIP_SLOTS + j
}

/// Inverse de `clip_slot` : (chaîne, rang dans la chaîne), ou `None` pour un slot du module.
pub fn clip_of_slot(module_slots: usize, slot: usize) -> Option<(u32, usize)> {
    let k = slot.checked_sub(module_slots)?;
    Some(((k / CLIP_SLOTS) as u32 + 1, k % CLIP_SLOTS))
}

/// Appli → hôte.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ToHost {
    /// Met un plugin (ou rien) dans un slot, avec son état enregistré.
    Load {
        slot: usize,
        plugin: Option<PluginRef>,
        state: SlotState,
    },
    /// Ouvre (ou ramène devant) la fenêtre d'édition du plugin d'un slot.
    OpenEditor {
        slot: usize,
        title: String,
    },
    CloseEditor {
        slot: usize,
    },
    /// Contourne (ou remet) un slot de clip. Ceux du module passent par la mémoire partagée.
    Bypass {
        slot: usize,
        bypass: bool,
    },
    /// Ferme les fenêtres d'édition et quitte proprement.
    Quit,
}

/// Hôte → appli.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FromHost {
    /// L'hôte a ouvert la mémoire partagée et traite le son.
    Ready,
    /// Résultat d'un `Load` : `error` dit pourquoi le plugin n'a pas pu être chargé.
    Loaded {
        slot: usize,
        name: String,
        latency: u32,
        error: Option<String>,
    },
    /// Nouvel état d'un plugin (réglage changé dans sa fenêtre), à enregistrer dans le projet.
    State { slot: usize, state: SlotState },
    /// La fenêtre d'édition d'un slot s'est fermée (ou n'a pas pu s'ouvrir : `error`).
    EditorClosed { slot: usize, error: Option<String> },
    /// Ligne pour le journal de l'appli.
    Log { message: String },
}

/// Écrit un message sur une ligne.
pub fn write_line<T: Serialize>(out: &mut impl std::io::Write, msg: &T) -> std::io::Result<()> {
    let mut line = serde_json::to_string(msg).map_err(std::io::Error::other)?;
    line.push('\n');
    out.write_all(line.as_bytes())?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_de_clips() {
        assert_eq!(clip_slot(4, 1, 0), 4);
        assert_eq!(clip_slot(4, 3, 1), 9);
        assert_eq!(clip_of_slot(4, 9), Some((3, 1)));
        assert_eq!(clip_of_slot(4, 3), None);
    }
}
