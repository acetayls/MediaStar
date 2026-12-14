// Icône de l'exécutable Windows et version de build (hash git, date) : voir star-build.
fn main() {
    star_build::app("JingleStar", "assets/icons/jinglestar.ico");

    // Pile de 8 Mo pour le thread principal sous Windows (1 Mo par défaut) : l'exe sert aussi
    // d'hôte aux plugins VST3, et certaines interfaces de plugins en demandent beaucoup.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
        }
    }
}
