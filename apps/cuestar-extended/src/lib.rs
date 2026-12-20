//! CueStar : un seul exécutable, deux rôles.
//! - sans argument : la régie (interface egui) ;
//! - `--output <config JSON>` : le moteur de sortie, processus séparé lancé par la régie.
//!   Il possède la fenêtre plein écran et libmpv ; si la régie rame, l'image continue.
//!
//! Bibliothèque : `run` est appelée par l'exe `cuestar` et par l'exe `mediastar`.

/// `format!` dans la langue de l'interface : `trf!("fr {x}", "en {x}", args…)`.
macro_rules! trf {
    ($fr:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if star_core::i18n::is_en() { format!($en $(, $a)*) } else { format!($fr $(, $a)*) }
    };
}

mod display_names;
mod ext;
mod link;
mod media_info;
mod mires;
mod osc;
mod output;
mod prefs;
mod preview;
mod priority;
mod project;
mod protocol;
mod remote;
mod stats;
mod thumb;
mod ui;

/// Version de CueStar (indépendante de celle de MediaStar).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn parse_output_config(json: Option<&str>) -> Result<prefs::MachinePrefs, String> {
    let json = json.ok_or_else(|| "Configuration de sortie CueStar manquante".to_owned())?;
    serde_json::from_str(json)
        .map_err(|e| format!("Configuration de sortie CueStar invalide : {e}"))
}

/// Lance CueStar selon ses arguments (`args[0]` est le chemin de l'exe, comme `std::env::args`).
/// Les rôles `--output`, `--preview`, `--info` et `--thumb` sont ceux des processus que la régie
/// relance avec `std::env::current_exe()` ; sans l'un d'eux, c'est la régie.
pub fn run(args: &[String]) {
    // Journal commun à la régie et à la sortie (cuestar.log, à côté de la session).
    star_core::log::init(project::APP);
    // macOS : les processus sans fenêtre (aperçu, infos, vignettes) n'apparaissent pas dans le
    // Dock (libmpv peut y faire apparaître chacun d'eux comme une appli de plus).
    #[cfg(target_os = "macos")]
    if matches!(
        args.get(1).map(String::as_str),
        Some("--preview" | "--info" | "--thumb")
    ) {
        hide_from_dock();
    }
    if args.get(1).map(String::as_str) == Some("--output") {
        star_core::log::install_panic_hook(&format!(
            "Démarrage de la sortie de CueStar {}",
            env!("CARGO_PKG_VERSION")
        ));
        let cfg = match parse_output_config(args.get(2).map(String::as_str)) {
            Ok(cfg) => cfg,
            Err(e) => {
                star_core::log::critical(&e);
                return;
            }
        };
        let monitor_port = args.get(3).and_then(|s| s.parse().ok());
        priority::apply(priority::Role::Output);
        output::run(cfg, monitor_port);
        return;
    }
    if args.get(1).map(String::as_str) == Some("--preview") {
        star_core::log::install_panic_hook("Démarrage de l'aperçu de CueStar");
        priority::apply(priority::Role::Preview);
        preview::run();
        return;
    }
    if args.get(1).map(String::as_str) == Some("--info") {
        priority::apply(priority::Role::Background);
        if let Some(media) = args.get(2) {
            media_info::run(media, args.get(3).map(String::as_str) == Some("complet"));
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--thumb") {
        priority::apply(priority::Role::Background);
        if let (Some(media), Some(dir)) = (args.get(2), args.get(3)) {
            thumb::extract(media, dir);
        }
        return;
    }
    // Deux régies écriraient la même session et ouvriraient deux sorties sur le même écran.
    let Ok(_instance) = project::APP.single_instance() else {
        star_ui::dialogs::already_running("CueStar Extended");
        return;
    };
    // Régie : journal neuf à chaque lancement (la session précédente reste en cuestar.old.log).
    star_core::log::start_fresh();
    star_core::log::install_panic_hook(&format!(
        "Démarrage de CueStar {}",
        env!("CARGO_PKG_VERSION")
    ));
    // Fenêtre de projet retenue à côté des autres réglages de la machine. eframe recentre une
    // fenêtre restaurée si on lui demande : le centrage est donc réservé au premier lancement.
    let window_state = project::APP.config_file("fenetre.ron");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CueStar Extended")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 560.0])
            .with_drag_and_drop(true)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../assets/icons/cuestar-fenetre-256.png"
                ))
                .expect("icône PNG valide"),
            ),
        // Premier lancement : fenêtre de projet centrée sur l'écran principal (la sortie prend
        // le premier écran secondaire). Ensuite, sa position et sa taille sont retenues
        // (ramenées sur un écran présent si celui d'avant est débranché).
        centered: !window_state.as_ref().is_some_and(|p| p.exists()),
        persist_window: true,
        persistence_path: window_state,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "CueStar Extended",
        options,
        Box::new(|cc| Ok(Box::new(ui::CueStarApp::new(cc)))),
    ) {
        star_core::log::critical(&format!("Arrêt sur erreur : {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::parse_output_config;

    #[test]
    fn output_config_is_required_and_must_be_valid_json() {
        assert!(parse_output_config(None).unwrap_err().contains("manquante"));
        assert!(parse_output_config(Some("{"))
            .unwrap_err()
            .contains("invalide"));
        assert!(parse_output_config(Some("{}")).is_ok());
    }
}

/// macOS : processus d'arrière-plan, jamais dans le Dock (NSApplicationActivationPolicyProhibited).
#[cfg(target_os = "macos")]
fn hide_from_dock() {
    use std::ffi::{c_char, c_void};
    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *const c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }
    unsafe {
        let class = objc_getClass(c"NSApplication".as_ptr());
        if class.is_null() {
            return;
        }
        let get: unsafe extern "C" fn(*const c_void, *const c_void) -> *const c_void =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let app = get(class, sel_registerName(c"sharedApplication".as_ptr()));
        if app.is_null() {
            return;
        }
        let set: unsafe extern "C" fn(*const c_void, *const c_void, isize) -> i8 =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        set(app, sel_registerName(c"setActivationPolicy:".as_ptr()), 2);
    }
}
