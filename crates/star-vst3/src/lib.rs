//! Hôte de plugins VST3 hors processus, pour les applis Star (JingleStar d'abord).
//!
//! Répartition :
//! - l'appli lance un **processus hôte par chaîne** (un par module de JingleStar), avec son
//!   propre exécutable et l'argument [`HOST_ARG`] ; un plugin qui plante n'emporte que cet hôte ;
//! - le son passe par une mémoire partagée ([`shm`]) : deux files circulaires (aller, retour),
//!   sans verrou, lues et écrites à l'image près ;
//! - les commandes (charger un plugin, ouvrir sa fenêtre…) et les réponses (état à enregistrer,
//!   erreurs) passent par l'entrée et la sortie standard de l'hôte, une ligne JSON par message
//!   ([`protocol`]) ;
//! - le scan des plugins installés se fait aussi hors processus, un plugin à la fois
//!   ([`scan`]), pour qu'un plugin défectueux ne bloque ni l'appli ni le scan des autres.
//!
//! Côté appli : [`client::PluginHost`] lance et surveille un hôte, [`client::PlugLink`] est
//! le bout audio à appeler depuis le thread audio (jamais bloquant : son direct si l'hôte
//! est en retard ou tombé).

pub mod client;
mod com;
mod crash;
mod editor;
mod host;
mod module;
mod plugin;
pub mod protocol;
pub mod scan;
pub mod shm;

pub use protocol::{PluginInfo, PluginRef, SlotState};

/// Argument qui fait d'un exécutable Star un hôte de plugins.
pub const HOST_ARG: &str = "--vst3-host";
/// Argument qui fait d'un exécutable Star un scanner d'un fichier de plugin.
pub const SCAN_ARG: &str = "--vst3-scan";

/// À appeler tout au début du `main` de l'appli : si l'exe a été lancé comme hôte ou comme
/// scanner de plugins, fait ce travail et renvoie le code de sortie ; sinon `None`.
pub fn run_child_if_requested() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    child_role(&args)
}

/// Comme [`run_child_if_requested`], avec des arguments déjà lus (exe MediaStar).
pub fn child_role(args: &[String]) -> Option<i32> {
    match args.get(1).map(String::as_str) {
        Some(HOST_ARG) => Some(host::main(&args[2..])),
        Some(SCAN_ARG) => Some(scan::child_main(&args[2..])),
        _ => None,
    }
}
