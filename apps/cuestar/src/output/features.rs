//! Moteur de sortie : mapping, NDI, monitoring, rafraîchissement et cadence de l'écran, périphériques son.

use crate::prefs::Cadence;
use crate::protocol::Event;
use std::time::{Duration, Instant};

use super::{emit, Out, OutputApp};
use super::{monitor, ndi, refresh};

impl OutputApp {
    pub(super) fn apply_warp(&mut self) {
        let (geom, guides) = (self.warp, self.warp_guides);
        match &mut self.out {
            Some(Out::Composite(s)) => s.set_warp(geom.as_ref(), guides.as_ref()),
            Some(Out::Embedded(e)) => {
                if let Err(e) = e.set_warp(geom.as_ref(), guides.as_ref()) {
                    emit(&Event::Error { message: e });
                }
            }
            None => {}
        }
    }

    /// Met la sortie NDI en accord avec la demande de la régie. `attach` : demande changée ou
    /// fenêtre de sortie refaite ; la source est confiée au compositeur. Elle n'est recréée que
    /// si son nom change : un changement de taille ou une sortie refaite ne la font pas
    /// disparaître chez les récepteurs.
    pub(super) fn apply_ndi(&mut self, attach: bool) {
        use crate::protocol::NdiState;
        if attach {
            let keep = match (&self.ndi, &self.ndi_req, &self.out) {
                (Some(n), Some((name, _)), Some(Out::Composite(_))) => {
                    n.name == ndi::source_name(name)
                }
                _ => false,
            };
            match (keep, &self.out, &self.ndi, &self.ndi_req) {
                (true, Some(Out::Composite(s)), Some(n), Some((_, fmt))) => {
                    n.set_fixed(fmt.fps, self.refresh_hz);
                    s.ndi(Some((n.clone(), *fmt)));
                }
                _ => {
                    if let Some(Out::Composite(s)) = &self.out {
                        s.ndi(None);
                    }
                    self.ndi = None;
                }
            }
        }
        let state = match (&self.ndi_req, &self.out) {
            (None, _) => NdiState::Off,
            (Some(_), Some(Out::Embedded(_))) => NdiState::Unavailable,
            // Pas encore de fenêtre de sortie : la source naîtra avec elle.
            (Some(_), None) => NdiState::Off,
            (Some((name, fmt)), Some(Out::Composite(s))) => {
                if self.ndi.is_none() {
                    match ndi::NdiOut::start(name, self.refresh_hz) {
                        Ok(n) => {
                            n.set_fixed(fmt.fps, self.refresh_hz);
                            s.ndi(Some((n.clone(), *fmt)));
                            star_core::log::write(&format!(
                                "Sortie NDI : source « {} » ({})",
                                n.source, n.version
                            ));
                            self.ndi = Some(n);
                        }
                        Err(e) => {
                            star_core::log::warn(&format!("Sortie NDI : {e}"));
                            self.ndi_sent = NdiState::Missing { detail: e.clone() };
                            emit(&Event::Ndi {
                                state: NdiState::Missing { detail: e },
                            });
                            return;
                        }
                    }
                }
                let n = self.ndi.as_ref().expect("source NDI");
                let (w, h) = self
                    .window
                    .as_ref()
                    .map(|w| (w.inner_size().width, w.inner_size().height))
                    .unwrap_or((1920, 1080));
                let (width, height) = ndi::grab_size((w, h), fmt.size);
                NdiState::On {
                    source: n.source.clone(),
                    version: n.version.clone(),
                    width,
                    height,
                    connections: n.connections(),
                    fps: n.fps(),
                }
            }
        };
        if state != self.ndi_sent {
            self.ndi_sent = state.clone();
            emit(&Event::Ndi { state });
        }
    }

    pub(super) fn set_monitor(&mut self, on: bool) {
        self.monitor_on = on;
        if on && !self.feed.as_ref().is_some_and(|f| f.alive()) {
            self.feed = self.monitor_port.map(monitor::MonitorFeed::connect);
        }
        match &self.out {
            Some(Out::Composite(s)) => {
                // Le compositeur fabrique les vignettes lui-même (30 par seconde au plus : au-delà, la
                // copie, l'envoi et le dessin dans la régie coûtent sans se voir).
                let feed = if on { self.feed.take() } else { None };
                s.monitor(feed.map(|f| (f, Duration::from_secs_f64(1.0 / 30.0))));
                if !on {
                    self.feed = None;
                }
            }
            _ => {
                // Secours : capture par mpv, cadence réduite (elle bloque la lecture).
                self.monitor_every = on.then(|| Duration::from_millis(200));
                self.monitor_next = Instant::now();
            }
        }
    }

    /// FPS choisi dans les Préférences : l'écran de sortie passe sur cette fréquence (ou un
    /// multiple qu'il propose), avant l'ouverture des lecteurs.
    pub(super) fn force_refresh(&mut self) {
        let (Some(fps), Some(dev)) = (self.prefs.fps, self.device.clone()) else {
            return;
        };
        if (fps - self.refresh_hz).abs() < 0.5 {
            return;
        }
        // Fréquence exacte si l'écran la propose, sinon un multiple (50 Hz pour 25 i/s…).
        let exact = self.modes.is_empty() || self.modes.iter().any(|m| (m - fps).abs() < 0.5);
        let Some(hz) = (if exact {
            Some(fps)
        } else {
            refresh::best(fps, &self.modes)
        }) else {
            emit(&Event::Error {
                message: format!("l'écran de sortie ne propose pas {fps:.0} Hz"),
            });
            return;
        };
        if (hz - self.refresh_hz).abs() < 0.5 {
            return;
        }
        match refresh::set(&dev, hz) {
            Ok(()) => {
                self.refresh_changed = true;
                self.refresh_hz = refresh::current(&dev).unwrap_or(hz);
                if let Some(n) = &self.ndi {
                    n.set_rate(self.refresh_hz);
                }
            }
            Err(e) => emit(&Event::Error {
                message: format!("FPS {fps:.0} : {e}"),
            }),
        }
    }

    /// Calage des images sur l'écran, pour le fichier qui vient d'être chargé sur `deck`.
    pub(super) fn apply_cadence(&mut self, deck: usize) {
        let Some(out) = &self.out else { return };
        let m = out.deck(deck);
        let fps = m
            .get_property("container-fps")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let Some(out) = &self.out else { return };
        let m = out.deck(deck);
        let height = m
            .get_property("height")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        // Mélange d'images : seulement quand la cadence ne tombe pas juste, jamais sur une mire
        // (elle doit montrer les images telles quelles pour mesurer la synchro).
        let blend = self.prefs.cadence == Cadence::Blend
            && fps > 1.0
            && !refresh::fits(fps, self.refresh_hz);
        let interp = (self.prefs.interpolation || blend) && !self.pattern_on;
        let resample = match self.prefs.cadence {
            Cadence::Audio => false,
            Cadence::Resample => true,
            // Mesuré au banc (tools/bench-sortie) : quand l'écran tombe juste (30 i/s sur 60 Hz),
            // la synchro audio donne la même cadence sans risque ; le recalage ne sert qu'aux
            // cadences presque justes (29,97 sur 60 Hz). Au-delà de la 1440p, il perdait jusqu'à
            // 4 images par seconde en HEVC et en ProRes : synchro audio là aussi.
            Cadence::Auto | Cadence::Blend => {
                refresh::fits(fps, self.refresh_hz)
                    && !refresh::exact(fps, self.refresh_hz)
                    && height <= 1440
            }
        };
        // L'interpolation demande le calage sur l'écran.
        // macOS : la synchro sur le son fige l'image quand l'interpolation est décochée (constaté
        // sur un M1 Max, média 24 i/s, écran 144 Hz) ; le calage sur l'écran, lui, fonctionne.
        // Quand la cadence tombe juste, il ne change pas la vitesse.
        let sync = if resample || interp || cfg!(target_os = "macos") {
            "display-resample"
        } else {
            "audio"
        };
        let _ = m.set_property("video-sync", sync);
        let _ = m.set_property("interpolation", if interp { "yes" } else { "no" });
        if interp {
            let _ = m.set_property("tscale", "oversample");
        }
    }

    /// Sorties audio vues par mpv, pour le choix dans la régie.
    pub(super) fn emit_audio_devices(&self) {
        let Some(out) = &self.out else { return };
        let list = out
            .deck(0)
            .get_property("audio-device-list")
            .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|d| {
                Some((
                    d.get("name")?.as_str()?.to_string(),
                    d.get("description")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                ))
            })
            .collect();
        emit(&Event::AudioDevices { list });
    }

    pub(super) fn end_show(&mut self) {
        if self.show.take().is_some() {
            emit(&Event::Slide {
                index: 0,
                count: 0,
                path: String::new(),
            });
        }
    }
}
