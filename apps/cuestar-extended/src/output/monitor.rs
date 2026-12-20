//! Retour image vers la régie (fenêtre de monitoring) : vignettes RGBA envoyées sur une
//! connexion TCP locale. Un fil dédié écrit ; si la régie ne suit pas, les images en trop
//! sont sautées, jamais la sortie ralentie. La plus récente part toujours : le monitoring
//! finit sur la dernière image de la sortie (noir après un arrêt, image en pause…).

use std::io::Write;
use std::net::TcpStream;
use std::sync::{Arc, Condvar, Mutex};

/// Largeur des vignettes envoyées.
pub const THUMB_W: usize = 640;

/// Image confiée au fil d'envoi.
enum Frame {
    /// Trame prête (en-tête + RGBA).
    Ready(Vec<u8>),
    /// Pixels bruts de la carte graphique, convertis par le fil d'envoi (pas par l'affichage).
    Raw {
        w: usize,
        h: usize,
        pitch: usize,
        bgra: bool,
        flip: bool,
        data: Vec<u8>,
    },
}

fn encode(w: usize, h: usize, pitch: usize, bgra: bool, flip: bool, data: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(8 + w * h * 4);
    buf.extend_from_slice(&(w as u32).to_le_bytes());
    buf.extend_from_slice(&(h as u32).to_le_bytes());
    for y in 0..h {
        let sy = if flip { h - 1 - y } else { y };
        let row = &data[sy * pitch..sy * pitch + w * 4];
        if bgra {
            for p in row.chunks_exact(4) {
                buf.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        } else {
            buf.extend_from_slice(row);
        }
    }
    buf
}

/// Boîte à une place : une nouvelle image remplace celle qui n'est pas encore partie.
struct Mailbox {
    /// (image en attente, connexion fermée par la sortie, envoi en échec).
    st: Mutex<(Option<Frame>, bool, bool)>,
    cv: Condvar,
}

pub struct MonitorFeed {
    tx: Option<Arc<Mailbox>>,
}

impl Drop for MonitorFeed {
    fn drop(&mut self) {
        if let Some(b) = &self.tx {
            if let Ok(mut g) = b.st.lock() {
                g.1 = true;
            }
            b.cv.notify_one();
        }
    }
}

impl MonitorFeed {
    pub fn connect(port: u16) -> Self {
        let tx = TcpStream::connect(("127.0.0.1", port)).ok().map(|mut s| {
            let _ = s.set_nodelay(true);
            let b = Arc::new(Mailbox {
                st: Mutex::new((None, false, false)),
                cv: Condvar::new(),
            });
            let rx = b.clone();
            std::thread::Builder::new()
                .name("sortie-monitoring".into())
                .spawn(move || loop {
                    let frame = {
                        let Ok(g) = rx.st.lock() else { return };
                        let Ok(mut g) = rx.cv.wait_while(g, |g| g.0.is_none() && !g.1) else {
                            return;
                        };
                        match g.0.take() {
                            Some(f) => f,
                            None => return,
                        }
                    };
                    let bytes = match frame {
                        Frame::Ready(b) => b,
                        Frame::Raw {
                            w,
                            h,
                            pitch,
                            bgra,
                            flip,
                            data,
                        } => encode(w, h, pitch, bgra, flip, &data),
                    };
                    if s.write_all(&bytes).is_err() {
                        if let Ok(mut g) = rx.st.lock() {
                            g.2 = true;
                        }
                        return;
                    }
                })
                .ok();
            b
        });
        Self { tx }
    }

    /// Confie l'image au fil d'envoi (elle remplace celle qui attendait encore).
    fn post(&mut self, f: Frame) {
        let Some(b) = &self.tx else { return };
        let failed = match b.st.lock() {
            Ok(mut g) => {
                g.0 = Some(f);
                g.2
            }
            Err(_) => true,
        };
        b.cv.notify_one();
        if failed {
            self.tx = None;
        }
    }

    pub fn alive(&self) -> bool {
        self.tx.is_some()
    }

    /// Réduit l'image et l'envoie (en-tête : largeur, hauteur en u32 petit-boutiste).
    pub fn send(&mut self, w: usize, h: usize, stride: usize, rgba: &[u8]) {
        if self.tx.is_none() {
            return;
        }
        let tw = THUMB_W.min(w).max(1);
        let th = (h * tw / w.max(1)).max(1);
        let mut buf = Vec::with_capacity(8 + tw * th * 4);
        buf.extend_from_slice(&(tw as u32).to_le_bytes());
        buf.extend_from_slice(&(th as u32).to_le_bytes());
        // Moyenne des pixels que couvre chaque point (au plus 4 × 4 lectures) : une image
        // réduite nette, sans le crénelage d'une lecture d'un pixel sur trois.
        for y in 0..th {
            let (y0, y1) = (y * h / th, ((y + 1) * h / th).max(y * h / th + 1).min(h));
            let ys = (y1 - y0).div_ceil(4).max(1);
            for x in 0..tw {
                let (x0, x1) = (x * w / tw, ((x + 1) * w / tw).max(x * w / tw + 1).min(w));
                let xs = (x1 - x0).div_ceil(4).max(1);
                let (mut acc, mut n) = ([0u32; 3], 0u32);
                for sy in (y0..y1).step_by(ys) {
                    let row = &rgba[sy * stride..];
                    for sx in (x0..x1).step_by(xs) {
                        let p = &row[sx * 4..sx * 4 + 3];
                        acc[0] += p[0] as u32;
                        acc[1] += p[1] as u32;
                        acc[2] += p[2] as u32;
                        n += 1;
                    }
                }
                let n = n.max(1);
                buf.extend_from_slice(&[
                    (acc[0] / n) as u8,
                    (acc[1] / n) as u8,
                    (acc[2] / n) as u8,
                    255,
                ]);
            }
        }
        self.post(Frame::Ready(buf));
    }

    /// Vignette déjà à la bonne taille, lue sur la carte graphique : la conversion des pixels
    /// (ordre BGRA, image retournée) se fait dans le fil d'envoi.
    pub fn send_raw(
        &mut self,
        w: usize,
        h: usize,
        pitch: usize,
        bgra: bool,
        flip: bool,
        data: Vec<u8>,
    ) {
        self.post(Frame::Raw {
            w,
            h,
            pitch,
            bgra,
            flip,
            data,
        });
    }

    /// Image noire (rien à l'antenne).
    pub fn send_black(&mut self) {
        let (w, h) = (160usize, 90usize);
        let px = vec![0u8; w * h * 4];
        self.send(w, h, w * 4, &px);
    }
}
