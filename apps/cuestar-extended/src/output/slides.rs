//! Moteur de sortie : diaporama (minutage, image en cours, ajustement, suivante).

use crate::protocol::{Event, Fit, Transition, TransitionKind};

use super::slideshow;
use super::{apply_clip, emit, set_framing, OutputApp};

impl OutputApp {
    /// Minutage du diaporama pour la régie (aperçu NEXT et barre du temps restant).
    pub(super) fn emit_slide_timer(&mut self) {
        if let Some(s) = &mut self.show {
            let next = s.peek_next();
            emit(&Event::SlideTimer {
                next,
                manual: s.manual,
                timer: s.timer(),
            });
        }
    }

    /// Envoie au lecteur actif le média courant du diaporama.
    pub(super) fn show_current(&mut self) {
        let Some(path) = self.show.as_mut().and_then(|s| {
            s.deadline = None;
            s.current().map(str::to_string)
        }) else {
            return;
        };
        let video = slideshow::is_video(&path);
        let sound = self.show.as_ref().map(|s| s.video_sound).unwrap_or(false);
        let (pos, len) = self
            .show
            .as_ref()
            .map(|s| (s.pos, s.len()))
            .unwrap_or((0, 0));
        // Transition : seulement quand c'est une photo qui part (une vidéo finie n'a plus
        // d'image à fondre) et avec le compositeur à deux lecteurs. Le fondu au noir y passe
        // par la couleur noire (le diaporama n'attend pas le noir pour charger la suite).
        let mut t = self.show.as_ref().map(|s| s.transition).unwrap_or_default();
        if t.kind == TransitionKind::Black {
            t = Transition {
                kind: TransitionKind::Dip,
                color: [0, 0, 0],
                ..t
            };
        }
        let photo_out = self
            .current
            .as_deref()
            .is_some_and(|c| !slideshow::is_video(c));
        // Le média suivant garde l'état de pause du diaporama, même s'il passe sur l'autre lecteur.
        let paused = self.m().get_property("pause").as_deref() == Some("yes");
        if t.is_composite() && photo_out && self.out().decks() > 1 && self.fade_level > 0.0 {
            self.finish_xfade();
            let from = self.active;
            self.before = None;
            self.outgoing = Some(from);
            self.active = (from + 1) % self.out().decks();
            self.fx = t;
            self.xfade_after = Some(t.secs);
            let _ = self.out().deck(self.active).set_property("volume", "0");
        } else {
            self.finish_xfade();
        }
        let a = self.active;
        self.stop_warming(a);
        let m = self.m();
        // Diaporama : une vidéo finie passe la main au média suivant.
        let _ = m.set_property("keep-open", "no");
        let _ = m.set_property("loop-file", "no");
        let _ = m.set_property("pause", if paused { "yes" } else { "no" });
        let _ = m.set_property("mute", if video && !sound { "yes" } else { "no" });
        apply_clip(m, None, false);
        let framing = self.show.as_ref().and_then(|s| s.current_framing());
        set_framing(self.m(), framing.as_ref());
        self.framing = framing;
        self.apply_crop(false);
        let r = self.load_on(a, &[&path, "replace"]);
        self.out().reveal(a);
        self.current = Some(path.clone());
        emit(&Event::Slide {
            index: pos,
            count: len,
            path,
        });
        self.emit_slide_timer();
        if let Err(e) = r {
            emit(&Event::Error { message: e });
        }
    }

    /// Ajustement de l'image courante (panscan 1 = remplir en recadrant).
    /// Ajustement de l'image : celui du diaporama, ou celui du cadrage de l'élément (Présentation).
    pub(super) fn apply_fit(&self) {
        if self.out.is_none() {
            return;
        }
        let fit = match &self.show {
            Some(s) => s.current_fit(),
            None => match self.framing.and_then(|f| f.fit) {
                Some(f) => f,
                None => return,
            },
        };
        let m = self.m();
        let fill = match fit {
            Fit::Contain => false,
            Fit::Cover => true,
            Fit::Auto => {
                let img = m
                    .get_property("video-params/aspect")
                    .and_then(|a| a.parse::<f64>().ok());
                let scr = self
                    .window
                    .as_ref()
                    .map(|w| w.inner_size())
                    .map(|z| z.width as f64 / z.height.max(1) as f64);
                matches!((img, scr), (Some(i), Some(s)) if ((i - s) / s).abs() < 0.2)
            }
        };
        let _ = m.set_property("panscan", if fill { "1" } else { "0" });
    }

    /// Fin de photo ou de vidéo : média suivant, ou fin du diaporama.
    pub(super) fn show_next(&mut self) {
        let more = self.show.as_mut().map(|s| s.advance()).unwrap_or(false);
        if more {
            self.show_current();
        } else if self.show.is_some() {
            self.end_show();
            emit(&Event::Ended);
        }
    }
}
