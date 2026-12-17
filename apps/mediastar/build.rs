// Icône de l'exécutable Windows et version de build (hash git, date) : voir star-build.
fn main() {
    star_build::app("MediaStar", "assets/icons/mediastar.ico");

    // Pile de 8 Mo pour le thread principal sous Windows (1 Mo par défaut) : l'exe sert aussi
    // d'hôte aux plugins VST3, et certaines interfaces de plugins en demandent beaucoup.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
        }
    }
    // macOS : comme pour l'exe OldStar, ScreenCaptureKit lié en « faible » pour que MediaStar
    // démarre aussi avant macOS 12.3 (la capture d'OldStar passe alors par CGWindowListCreateImage).
    // Un build.rs ne règle que l'édition de liens de son propre paquet : à répéter ici.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-weak_framework,ScreenCaptureKit");
        // Le paquet macOS publié charge libmediastar.dylib (cdylib) : même réglage pour elle,
        // et nom d'installation relatif au @rpath des lanceurs (voir packaging/macos/launcher.c).
        println!("cargo:rustc-link-arg-cdylib=-Wl,-weak_framework,ScreenCaptureKit");
        println!("cargo:rustc-link-arg-cdylib=-Wl,-install_name,@rpath/libmediastar.dylib");
    }
}
