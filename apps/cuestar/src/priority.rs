//! Priorité des processus : la lecture passe avant tout le reste.
//!
//! Le moteur de sortie (`--output`) monte d'un cran ; les aides lancées pendant qu'on travaille
//! (vignettes, informations sur un fichier, aperçu muet) descendent, pour ne pas lui prendre le
//! processeur ni le disque pendant un import de dossier ou une recherche d'image.

/// Rôle du processus, pour sa priorité.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// Moteur de sortie : au-dessus de la normale.
    Output,
    /// Aperçu muet (on le manipule à la main) : un peu en dessous.
    Preview,
    /// Vignettes et informations : en tâche de fond (processeur et disque au plus bas).
    Background,
}

#[cfg(windows)]
pub fn apply(role: Role) {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
        BELOW_NORMAL_PRIORITY_CLASS, PROCESS_MODE_BACKGROUND_BEGIN,
    };
    let class = match role {
        Role::Output => ABOVE_NORMAL_PRIORITY_CLASS,
        Role::Preview => BELOW_NORMAL_PRIORITY_CLASS,
        // Mode « arrière-plan » : processeur, disque et mémoire en priorité basse.
        Role::Background => PROCESS_MODE_BACKGROUND_BEGIN,
    };
    // SAFETY : pseudo-handle du processus courant, toujours valide.
    if let Err(e) = unsafe { SetPriorityClass(GetCurrentProcess(), class) } {
        if role == Role::Output {
            star_core::log::warn(&format!("Priorité de la sortie non relevée : {e}"));
        }
    }
}

#[cfg(unix)]
pub fn apply(role: Role) {
    // `nice` : baisser est toujours permis ; monter demande des droits (refus sans gravité,
    // la sortie garde alors la priorité normale, au-dessus des aides baissées).
    extern "C" {
        fn setpriority(
            which: std::os::raw::c_int,
            who: u32,
            prio: std::os::raw::c_int,
        ) -> std::os::raw::c_int;
    }
    const PRIO_PROCESS: std::os::raw::c_int = 0;
    let nice = match role {
        Role::Output => -5,
        Role::Preview => 5,
        Role::Background => 15,
    };
    // SAFETY : appel système simple sur le processus courant (who = 0).
    unsafe {
        setpriority(PRIO_PROCESS, 0, nice);
    }
}

#[cfg(not(any(windows, unix)))]
pub fn apply(_role: Role) {}
