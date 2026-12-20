//! pptStar : agent PowerPoint (OSC en entrée, NDI en sortie). Voir `pptstar::run`.
fn main() {
    pptstar::run(&std::env::args().collect::<Vec<_>>());
}
