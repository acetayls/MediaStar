// Évite l'ouverture d'une console sous Windows en mode release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! CueStar Extended : un seul exécutable, plusieurs rôles (voir `cuestar_extended::run`).

fn main() {
    cuestar_extended::run(&std::env::args().collect::<Vec<_>>());
}
