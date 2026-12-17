//! MediaStar : JingleStar et CueStar dans un seul exécutable.
//! - sans argument : l'accueil, qui lance chaque module dans son propre processus ;
//! - `--jingle` : JingleStar ;
//! - `--cue` : la régie CueStar ;
//! - `--old [arguments d'OldStar]` : OldStar (ex. `--old --simulateur`) ;
//! - `--output`, `--preview`, `--info`, `--thumb` : les processus que la régie CueStar relance
//!   avec `std::env::current_exe()`, donc ce même exe ; ils vont tels quels à `cuestar::run`.
//! - `--vst3-host`, `--vst3-scan` : l'hôte et le scanner de plugins VST3 que JingleStar lance
//!   de la même façon ; ils passent par `jinglestar::run`, qui les reconnaît.
//! - exécutable nommé `jinglestar`, `cuestar` ou `oldstar` (paquets des modules dans
//!   MediaStar.app/Contents/Helpers sous macOS) : ce module, même sans argument.

mod home;
mod update;

/// Options qui choisissent déjà ce que lance l'exécutable.
const OPTIONS: [&str; 9] = [
    "--jingle",
    "--cue",
    "--old",
    "--output",
    "--preview",
    "--info",
    "--thumb",
    "--vst3-host",
    "--vst3-scan",
];

/// Option du module dont l'exécutable porte le nom (copie de MediaStar dans le paquet d'un module).
fn module_option(exe: &str) -> Option<&'static str> {
    let stem = std::path::Path::new(exe)
        .file_stem()?
        .to_str()?
        .to_ascii_lowercase();
    match stem.as_str() {
        "jinglestar" => Some("--jingle"),
        "cuestar" => Some("--cue"),
        "oldstar" => Some("--old"),
        _ => None,
    }
}

/// Point d'entrée de MediaStar (accueil ou module, selon l'exécutable et les arguments).
pub fn run() {
    // `-psn_…` : numéro de processus que d'anciens macOS ajoutent au lancement par le Finder.
    let mut args: Vec<String> = std::env::args()
        .filter(|a| !a.starts_with("-psn_"))
        .collect();
    // Le Dock, le Finder ou `open` relancent le paquet d'un module (Helpers/CueStar.app…) sans
    // argument : son exécutable `cuestar` doit ouvrir CueStar, pas l'accueil de MediaStar.
    if let Some(opt) = args.first().and_then(|a| module_option(a)) {
        if !args.get(1).is_some_and(|a| OPTIONS.contains(&a.as_str())) {
            args.insert(1, opt.to_owned());
        }
    }
    match args.get(1).map(String::as_str) {
        Some("--jingle") => {
            let _ = jinglestar::run();
        }
        Some("--cue") => {
            // La régie, comme `cuestar` sans argument (les arguments suivants sont gardés).
            let mut rest = vec![args[0].clone()];
            rest.extend(args.iter().skip(2).cloned());
            cuestar::run(&rest);
        }
        Some("--old") => {
            // OldStar avec ses propres arguments (`--simulateur`, `--sans-fenetre`…).
            let mut rest = vec![args[0].clone()];
            rest.extend(args.iter().skip(2).cloned());
            oldstar::run(&rest);
        }
        Some("--output" | "--preview" | "--info" | "--thumb") => cuestar::run(&args),
        Some("--vst3-host" | "--vst3-scan") => {
            let _ = jinglestar::run();
        }
        _ => home::run(),
    }
}

/// Point d'entrée de la bibliothèque `libmediastar.dylib` (macOS) : MediaStar.app et chaque
/// paquet de module (Contents/Helpers/<Nom>.app) ont leur propre petit exécutable, qui charge
/// cette bibliothèque et l'appelle. Le Dock identifie ainsi chaque module par son paquet, sans
/// que l'exécutable complet soit copié quatre fois. L'exécutable garde son nom (`cuestar`…),
/// que `run` lit dans `argv[0]`.
#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn mediastar_main() {
    run();
}
