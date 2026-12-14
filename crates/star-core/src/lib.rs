//! Socle commun aux applis Star (JingleStar, CueStar), sans interface graphique : il sert
//! aussi bien à la régie qu'aux processus sans fenêtre (sortie vidéo de CueStar).
//!
//! Extrait du code de JingleStar. Aucune crate commune ne connaît les applis elles-mêmes.

pub mod app;
pub mod document;
pub mod eq;
pub mod i18n;
#[cfg(feature = "keep-awake")]
pub mod keep_awake;
pub mod log;
pub mod num;
pub mod osc_bytes;
pub mod prefs;
pub mod session;
pub mod show;
pub mod sound;
pub mod time;

/// « JingleStar 0.1.0 · a1b2c3d · 2026-10-24 » : version du Cargo.toml de l'appli appelante,
/// commit et date de compilation (variables posées par `star_build::app` dans son build.rs).
#[macro_export]
macro_rules! build_version {
    ($app:literal) => {
        format!(
            concat!($app, " {} · {} · {}"),
            env!("CARGO_PKG_VERSION"),
            env!("STAR_GIT"),
            env!("STAR_BUILD_DATE")
        )
    };
}
