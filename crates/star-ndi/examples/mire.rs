//! Source NDI d'essai : un écran uni, rouge puis vert puis bleu toutes les 3 secondes.
//! `cargo run -p star-ndi --example mire -- <nom>` ; affiche le nom complet de la source.
use std::time::{Duration, Instant};

fn main() {
    let name = std::env::args().nth(1).unwrap_or_else(|| "mire".into());
    let tx = star_ndi::Sender::new(&name).expect("NDI");
    let finder = star_ndi::Finder::new(true).expect("recherche NDI");
    for _ in 0..40 {
        finder.wait(250);
        if let Some(s) = finder.sources().into_iter().find(|s| s.name.contains(&name)) {
            println!("{}", s.name);
            break;
        }
    }
    let (w, h) = (640usize, 360usize);
    let t0 = Instant::now();
    loop {
        let phase = (t0.elapsed().as_secs() / 3) % 3;
        // BGRA : rouge, vert, bleu.
        let px: [u8; 4] = match phase {
            0 => [0, 0, 255, 255],
            1 => [0, 255, 0, 255],
            _ => [255, 0, 0, 255],
        };
        let img: Vec<u8> = px.iter().copied().cycle().take(w * h * 4).collect();
        tx.send_bgra(w, h, w * 4, false, (30, 1), &img);
        std::thread::sleep(Duration::from_millis(33));
    }
}
