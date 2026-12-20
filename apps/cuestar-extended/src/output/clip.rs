//! Moteur de sortie : points, boucle, filtres son et cadrage d'un élément posés sur un lecteur mpv.

use super::mpv::Mpv;
use crate::protocol::{Clip, Fit, Framing};

use super::audio_filter;

/// Points, boucle, durée d'image et filtres son d'un élément, posés sur le lecteur juste
/// avant `loadfile`. Sans réglage (`None`), le lecteur revient à la lecture brute.
/// Renvoie les filtres son posés (pour les changer ensuite à chaud).
pub(super) fn apply_clip(m: &Mpv, clip: Option<&Clip>, looping: bool) -> Vec<audio_filter::Stage> {
    let secs = |v: f64| format!("{:.3}", v.max(0.0));
    let none = "none".to_string();
    let (start, end, ab, image, stages) = match clip {
        None => (
            none.clone(),
            none.clone(),
            None,
            "inf".to_string(),
            Vec::new(),
        ),
        Some(c) => {
            let s = &c.sound;
            let start = if s.start > 0.0 {
                secs(s.start)
            } else {
                none.clone()
            };
            let end_opt = s.end.filter(|e| *e > s.start);
            // En boucle avec des traits de boucle : mpv saute de la fin de boucle à son début.
            let ab = (looping && (s.loop_start.is_some() || s.loop_end.is_some()))
                .then(|| (s.loop_start.unwrap_or(s.start), s.loop_end.or(end_opt)))
                .and_then(|(a, b)| b.filter(|b| *b > a).map(|b| (a, b)));
            // La fin coupe le média ; en boucle, c'est la fin de boucle qui compte.
            let end = if looping {
                none.clone()
            } else {
                end_opt.map(secs).unwrap_or_else(|| none.clone())
            };
            let image = c
                .image_secs
                .map(|d| format!("{d:.3}"))
                .unwrap_or_else(|| "inf".into());
            (start, end, ab, image, audio_filter::stages(s))
        }
    };
    let _ = m.set_property("start", &start);
    let _ = m.set_property("end", &end);
    match ab {
        Some((a, b)) => {
            let _ = m.set_property("loop-file", "no");
            let _ = m.set_property("ab-loop-a", &secs(a));
            let _ = m.set_property("ab-loop-b", &secs(b));
            let _ = m.set_property("ab-loop-count", "inf");
        }
        None => {
            let _ = m.set_property("ab-loop-a", "no");
            let _ = m.set_property("ab-loop-b", "no");
        }
    }
    let _ = m.set_property("image-display-duration", &image);
    let _ = m.set_property("af", &audio_filter::af_value(&stages));
    let _ = m.set_property(
        "video-rotate",
        &clip.map_or(0, |c| c.rotation()).to_string(),
    );
    let framing = clip.and_then(|c| c.framing);
    set_framing(m, framing.as_ref());
    if let Some(f) = framing.and_then(|f| f.fit) {
        let _ = m.set_property("panscan", if f == Fit::Cover { "1" } else { "0" });
    }
    stages
}

/// Taille et position de l'image (le rognage attend la taille de l'image : `set_crop`).
pub(super) fn set_framing(m: &Mpv, f: Option<&Framing>) {
    let f = f.copied().unwrap_or_default();
    let scale = if f.scale.is_finite() {
        f.scale.clamp(0.1, 10.0)
    } else {
        1.0
    } as f64;
    let _ = m.set_property("video-zoom", &format!("{:.4}", scale.log2()));
    let pan = f.pan.map(|v| {
        if v.is_finite() {
            v.clamp(-2.0, 2.0)
        } else {
            0.0
        }
    });
    let _ = m.set_property("video-pan-x", &format!("{:.4}", pan[0]));
    let _ = m.set_property("video-pan-y", &format!("{:.4}", pan[1]));
}

/// Rognage de l'image chargée. `video-crop` (mpv 0.38) rogne sur la carte graphique ; plus
/// ancien : filtre `crop`, en proportions (il ne dépend pas de la taille). `last` : rognage déjà
/// posé sur ce lecteur ; on ne repose pas le même (un changement relance la chaîne vidéo, ce qui
/// redemandait le rognage en boucle, et le filtre se recalculait sur l'image déjà rognée).
/// `size_known` : faux juste au chargement, la taille lue serait celle du média précédent.
pub(super) fn set_crop(m: &Mpv, f: Option<&Framing>, last: &mut String, size_known: bool) {
    let want = match f.filter(|f| f.has_crop()) {
        None => String::new(),
        Some(f) => {
            let [l, t, r, b] = f.crop_clamped();
            // Taille décodée (avant tout filtre ou rognage) ; arrondi au pixel pair (chroma 4:2:0).
            let dim = |k: &str| {
                m.get_property(k)
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| *v > 0.0)
            };
            let even = |v: f64| ((v / 2.0).round() * 2.0) as i64;
            let size = if size_known {
                dim("video-dec-params/w")
                    .zip(dim("video-dec-params/h"))
                    .or(dim("video-params/w").zip(dim("video-params/h")))
            } else {
                None
            };
            match size {
                Some((w, h)) => {
                    let (x, y) = (even(w * l as f64), even(h * t as f64));
                    let (cw, ch) = (
                        even(w * (1.0 - l - r) as f64).max(2),
                        even(h * (1.0 - t - b) as f64).max(2),
                    );
                    format!("crop:{cw}x{ch}+{x}+{y}")
                }
                None if size_known => format!(
                    "vf:crop=w=iw*{:.4}:h=ih*{:.4}:x=iw*{:.4}:y=ih*{:.4}",
                    1.0 - l - r,
                    1.0 - t - b,
                    l,
                    t
                ),
                // Taille pas encore connue : le rognage sera posé à l'arrivée de l'image.
                None => return,
            }
        }
    };
    if *last == want {
        return;
    }
    match want.split_once(':') {
        Some(("crop", c)) => {
            if m.set_property("video-crop", c).is_err() {
                // Pas de `video-crop` (mpv ancien) : filtre en proportions.
                if let Some(f) = f {
                    let [l, t, r, b] = f.crop_clamped();
                    let vf = format!(
                        "crop=w=iw*{:.4}:h=ih*{:.4}:x=iw*{:.4}:y=ih*{:.4}",
                        1.0 - l - r,
                        1.0 - t - b,
                        l,
                        t
                    );
                    let _ = m.set_property("vf", &vf);
                }
            } else if last.starts_with("vf:") {
                let _ = m.set_property("vf", "");
            }
        }
        Some(("vf", vf)) => {
            let _ = m.set_property("video-crop", "");
            let _ = m.set_property("vf", vf);
        }
        _ => {
            let _ = m.set_property("video-crop", "");
            if !last.is_empty() {
                let _ = m.set_property("vf", "");
            }
        }
    }
    *last = want;
}

/// Boucle cochée ou décochée pendant la lecture : posée tout de suite sur le lecteur.
/// Renvoie la fin à surveiller à la main (point de sortie), mpv ne relisant `end`
/// qu'au chargement suivant.
pub(super) fn apply_looping(m: &Mpv, c: &Clip) -> Option<f64> {
    let s = &c.sound;
    let secs = |v: f64| format!("{:.3}", v.max(0.0));
    let end_opt = s.end.filter(|e| *e > s.start);
    if s.looping {
        let ab = (s.loop_start.is_some() || s.loop_end.is_some())
            .then(|| (s.loop_start.unwrap_or(s.start), s.loop_end.or(end_opt)))
            .and_then(|(a, b)| b.filter(|b| *b > a).map(|b| (a, b)));
        match ab {
            Some((a, b)) => {
                let _ = m.set_property("loop-file", "no");
                let _ = m.set_property("ab-loop-a", &secs(a));
                let _ = m.set_property("ab-loop-b", &secs(b));
                let _ = m.set_property("ab-loop-count", "inf");
            }
            None => {
                let _ = m.set_property("loop-file", "inf");
            }
        }
        None
    } else {
        // Boucle décochée : le passage en cours va jusqu'au bout, puis la suite habituelle
        // (enchaîner ou s'arrêter), comme un média lu une seule fois.
        let _ = m.set_property("loop-file", "no");
        let _ = m.set_property("ab-loop-a", "no");
        let _ = m.set_property("ab-loop-b", "no");
        end_opt
    }
}
