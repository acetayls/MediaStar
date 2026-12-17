// Évite l'ouverture d'une console sous Windows en mode release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Exécutable MediaStar (Windows, Linux, et macOS en développement) : tout est dans la
//! bibliothèque `mediastar` (src/lib.rs). Le paquet macOS publié n'utilise pas cet exécutable,
//! mais `libmediastar.dylib` et de petits lanceurs (packaging/macos/launcher.c).

fn main() {
    mediastar::run();
}
