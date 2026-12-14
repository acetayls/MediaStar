//! Affichage de secours : mpv dessine seul dans la fenêtre de sortie (`wid`), comme avant
//! le compositeur. Sert si l'API de rendu n'est pas disponible (vieille libmpv, pilote…).
//! Un seul lecteur : pas de fondu enchaîné ; fondu au noir et mapping par shader mpv
//! (vo gpu-next) ; monitoring par capture `screenshot-raw` (coûteuse, cadence réduite).

use super::monitor::MonitorFeed;
use super::mpv::Mpv;
use super::warp;

pub struct Embedded {
    mpv: Mpv,
    shaders: warp::ShaderFiles,
    /// Le shader porte le réglage de niveau (fondu au noir possible).
    fade_ok: bool,
    level: f64,
    light: bool,
    /// Mapping 4 coins en place : le retour image le défait (voir `capture`).
    warp: Option<crate::protocol::WarpGeom>,
}

impl Embedded {
    pub fn new(mpv: Mpv, light: bool) -> Self {
        Self {
            mpv,
            shaders: warp::ShaderFiles::new(),
            fade_ok: false,
            level: 1.0,
            light,
            warp: None,
        }
    }

    pub fn deck(&self) -> &Mpv {
        &self.mpv
    }

    pub fn fade_ok(&self) -> bool {
        self.fade_ok
    }

    pub fn set_level(&mut self, v: f64) {
        self.level = v.clamp(0.0, 1.0);
        if self.fade_ok {
            let _ = self
                .mpv
                .set_property("glsl-shader-opts", &format!("fade={:.4}", self.level));
        }
    }

    /// Shader de sortie : mapping 4 coins, et réglage de niveau pour les fondus (vo gpu-next).
    pub fn set_warp(
        &mut self,
        geom: Option<&crate::protocol::WarpGeom>,
        guides: Option<&crate::protocol::WarpGuides>,
    ) -> Result<(), String> {
        let with_fade = !self.light;
        self.fade_ok = false;
        self.warp = geom.copied();
        let res = match warp::hook_shader(geom, guides, with_fade) {
            Some(src) => match self.shaders.write(&src) {
                Ok(p) => {
                    let r = self.mpv.set_property("glsl-shaders", &p.to_string_lossy());
                    self.fade_ok = with_fade && r.is_ok();
                    r
                }
                Err(e) => Err(format!("mapping 4 coins : {e}")),
            },
            None => self.mpv.set_property("glsl-shaders", ""),
        };
        if self.fade_ok {
            let v = self.level;
            self.set_level(v);
        }
        res
    }

    /// Envoie une vignette de l'image en cours (copie par mpv : bloque la lecture quelques ms).
    pub fn capture(&self, feed: &mut MonitorFeed) {
        // Rien à l'écran (lecteur à l'arrêt, son seul) : mpv rendrait encore sa dernière image.
        let idle = self.mpv.get_property("idle-active").as_deref() == Some("yes");
        if idle || self.mpv.get_property("current-tracks/video/id").is_none() {
            feed.send_black();
            return;
        }
        // Le retour image (CURRENT, Monitoring) montre l'image droite, sans le mapping. La capture
        // de la vidéo seule passe elle aussi par le shader du mapping (hook OUTPUT) : on capture
        // la fenêtre, et on défait la déformation ici.
        match (self.mpv.screenshot_rgba(true), &self.warp) {
            (Some((w, h, stride, px)), Some(g)) => {
                let (tw, th, img) = unwarp(g, w, h, stride, &px, super::monitor::THUMB_W);
                feed.send(tw, th, tw * 4, &img);
            }
            (Some((w, h, stride, px)), None) => feed.send(w, h, stride, &px),
            (None, _) => feed.send_black(),
        }
    }
}

/// Image droite retrouvée dans une capture de la sortie mappée : chaque point de l'image est
/// lu là où le mapping l'envoie sur l'écran (plus proche voisin, largeur `max_w` au plus).
pub fn unwarp(
    g: &crate::protocol::WarpGeom,
    w: usize,
    h: usize,
    stride: usize,
    px: &[u8],
    max_w: usize,
) -> (usize, usize, Vec<u8>) {
    let tw = max_w.min(w).max(1);
    let th = (h * tw / w.max(1)).max(1);
    let mut out = vec![0u8; tw * th * 4];
    for y in 0..th {
        let v = (y as f32 + 0.5) / th as f32;
        for x in 0..tw {
            let u = (x as f32 + 0.5) / tw as f32;
            let [sx, sy] = warp::forward(g, u, v);
            let o = (y * tw + x) * 4;
            if (0.0..1.0).contains(&sx) && (0.0..1.0).contains(&sy) {
                let (ix, iy) = ((sx * w as f32) as usize, (sy * h as f32) as usize);
                let i = iy * stride + ix * 4;
                if let Some(p) = px.get(i..i + 4) {
                    out[o..o + 4].copy_from_slice(p);
                    continue;
                }
            }
            out[o + 3] = 255;
        }
    }
    (tw, th, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwarp_reads_the_picture_back_from_the_mapped_screen() {
        // Écran 100 × 50 : image réduite de moitié dans le coin haut-gauche, rouge ; reste bleu.
        let (w, h) = (100usize, 50usize);
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let c = if x < 50 && y < 25 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                };
                px[(y * w + x) * 4..][..4].copy_from_slice(&c);
            }
        }
        let g = crate::protocol::WarpGeom {
            corners: [[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]],
            mesh: None,
            feather: 0.0,
        };
        let (tw, th, img) = unwarp(&g, w, h, w * 4, &px, 40);
        assert_eq!((tw, th), (40, 20));
        assert!(img.chunks(4).all(|p| p == [255, 0, 0, 255]));
    }
}
