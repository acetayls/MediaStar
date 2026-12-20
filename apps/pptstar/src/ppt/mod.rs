//! Pilotage de PowerPoint : une commande à la fois, dans un fil dédié (COM exige le même fil),
//! et un état relu régulièrement.

use crossbeam_channel::Receiver;
use std::sync::{Arc, Mutex};

#[cfg(windows)]
mod com;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
mod mac;

/// Ce que pptStar sait demander à PowerPoint.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Ouvre une présentation (chemin complet).
    Open(String),
    /// Lance le diaporama, à partir de la diapo `n` (1 : la première) ou de la première.
    Start(Option<i32>),
    Stop,
    Next,
    Prev,
    First,
    Last,
    Goto(i32),
}

/// État relu dans PowerPoint, publié en OSC.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// PowerPoint répond.
    pub connected: bool,
    /// Un diaporama est en cours.
    pub running: bool,
    /// Diapo à l'écran (0 : aucune).
    pub slide: i32,
    /// Nombre de diapos de la présentation active (0 : aucune ouverte).
    pub total: i32,
    /// Fichier de la présentation active.
    pub file: String,
    /// Dernière erreur rencontrée (vide : tout va bien).
    pub error: String,
}

pub type Shared = Arc<Mutex<State>>;

/// Rectangle (x, y, largeur, hauteur) où placer le diaporama ; modifiable à chaud (choix de
/// l'écran dans la fenêtre). `None` : PowerPoint choisit.
pub type Place = Arc<Mutex<Option<(i32, i32, i32, i32)>>>;

/// Démarre le fil de pilotage ; `monitor` : rectangle (x, y, largeur, hauteur) où placer le
/// diaporama, ou `None` pour laisser PowerPoint choisir.
pub fn spawn(rx: Receiver<Cmd>, state: Shared, rect: Place) {
    #[cfg(windows)]
    win::spawn(rx, state, rect);
    #[cfg(target_os = "macos")]
    mac::spawn(rx, state, rect);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (rx, rect);
        if let Ok(mut s) = state.lock() {
            s.error = "PowerPoint n'existe pas sur ce système".into();
        }
    }
}

/// État de PowerPoint sans le lancer, ou la raison pour laquelle on ne peut pas le lire.
pub fn probe() -> Result<State, String> {
    #[cfg(windows)]
    return win::probe();
    #[cfg(target_os = "macos")]
    return mac::probe();
    #[cfg(not(any(windows, target_os = "macos")))]
    Err("PowerPoint n'existe pas sur ce système".into())
}

/// Fenêtres de PowerPoint avant un changement d'écrans (macOS ; ailleurs : rien).
pub type WindowSnapshot = Vec<(String, i32, i32)>;

pub fn snapshot_windows() -> WindowSnapshot {
    #[cfg(target_os = "macos")]
    return mac::snapshot_windows();
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

pub fn restore_windows(snap: &WindowSnapshot) {
    #[cfg(target_os = "macos")]
    mac::restore_windows(snap);
    #[cfg(not(target_os = "macos"))]
    let _ = snap;
}
