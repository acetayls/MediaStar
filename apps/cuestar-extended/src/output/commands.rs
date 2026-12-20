//! Moteur de sortie : commandes reçues de la régie.

use super::slideshow::Show;
use crate::protocol::{Command, Event, TransitionKind};
use std::time::Instant;
use winit::event_loop::ActiveEventLoop;

use super::{
    apply_clip, apply_looping, emit, set_framing, FadeAnim, Out, OutputApp, PendingLoad, PrepareReq,
};
use super::{audio_filter, slideshow};

impl OutputApp {
    pub(super) fn command(&mut self, el: &ActiveEventLoop, cmd: Command) {
        if let Command::Quit = cmd {
            self.quit(el);
            return;
        }
        if let Command::Monitor { on } = cmd {
            self.set_monitor(on);
            return;
        }
        if let Command::Layers(c) = cmd {
            self.layers.apply(&c, Instant::now());
            self.update_overlay();
            return;
        }
        if let Command::Ndi { on, name, format } = cmd {
            let req = on.then_some((name, format));
            if req != self.ndi_req {
                self.ndi_req = req;
                self.apply_ndi(true);
            }
            return;
        }
        if let Command::Fullscreen { on } = cmd {
            self.set_fullscreen(on.unwrap_or(!self.fullscreen));
            return;
        }
        if let Command::Blackout { on } = cmd {
            self.blackout = on;
            let v = self.fade_level;
            self.set_fade(v);
            return;
        }
        if let Command::Warp { geom, guides } = cmd {
            self.warp = geom;
            self.warp_guides = guides;
            self.apply_warp();
            return;
        }
        if let Command::Pattern { kind } = cmd {
            // La mire remplace l'image : on garde le média en cours pour le relancer au retrait.
            if kind.is_some() && !self.pattern_on {
                self.before_pattern = self
                    .current
                    .is_some()
                    .then(|| self.last_load.clone())
                    .flatten();
            }
            let restore = if kind.is_none() {
                self.before_pattern.take()
            } else {
                None
            };
            self.end_show();
            self.cancel_transitions();
            self.pattern_on = kind.is_some();
            if self.out.is_some() {
                let (w, h) = self
                    .window
                    .as_ref()
                    .map(|w| (w.inner_size().width, w.inner_size().height))
                    .unwrap_or((1920, 1080));
                let a = self.active;
                self.stop_warming(a);
                let m = self.m();
                let res = if let Some(k) = kind {
                    let _ = m.set_property("panscan", "0");
                    let _ = m.set_property("loop-file", "no");
                    let _ = m.set_property("keep-open", "yes");
                    let _ = m.set_property("pause", "no");
                    apply_clip(m, None, false);
                    let r = self.load_on(a, &[&k.lavfi(w, h), "replace"]);
                    self.out().reveal(a);
                    r
                } else {
                    let r = m.command(&["stop"]);
                    self.out().show(a, false);
                    r
                };
                if let Err(e) = res {
                    emit(&Event::Error { message: e });
                }
            } else if let Some(w) = &self.window {
                w.request_redraw();
            }
            if let Some(Command::Load {
                path,
                looping,
                hold,
                clip,
                signal_end,
                ..
            }) = restore
            {
                // Retrait de la mire : le média d'avant repart (du début), en coupe.
                self.command(
                    el,
                    Command::Load {
                        path,
                        paused: false,
                        looping,
                        hold,
                        transition: Default::default(),
                        clip,
                        signal_end,
                    },
                );
            }
            return;
        }
        if self.out.is_none() {
            emit(&Event::Error {
                message: "lecture impossible : libmpv n'est pas chargé".into(),
            });
            return;
        }
        let res = match cmd {
            Command::Prepare {
                path,
                looping,
                clip,
            } => {
                self.prepare(PrepareReq {
                    path,
                    looping,
                    clip,
                });
                Ok(())
            }
            Command::Load {
                path,
                paused,
                looping,
                hold,
                transition,
                clip,
                signal_end,
            } => {
                self.last_load = Some(Command::Load {
                    path: path.clone(),
                    paused,
                    looping,
                    hold,
                    transition,
                    clip: clip.clone(),
                    signal_end,
                });
                self.before_pattern = None;
                self.end_show();
                self.pattern_on = false;
                // Un élément avec un fondu d'entrée part du noir, quelle que soit la transition.
                let item_in = (clip.sound.fade_in > 0.0)
                    .then_some(clip.sound.fade_in)
                    .filter(|_| self.out().can_fade());
                let load = PendingLoad {
                    path,
                    paused,
                    looping,
                    hold,
                    clip,
                    signal_end,
                };
                let on_air = self.current.is_some();
                // Fondu enchaîné depuis une image déjà au noir (fondu de sortie du cue précédent) :
                // c'est un fondu d'ouverture ; sinon la dernière image revenait d'un coup avant
                // de s'effacer.
                let cross = item_in.is_none()
                    && transition.is_composite()
                    && self.out().decks() > 1
                    && on_air
                    && self.fade_level > 0.0;
                if cross {
                    self.fx = transition;
                }
                let black = (item_in.is_some()
                    || transition.kind != TransitionKind::Cut && transition.secs > 0.0)
                    && self.out().can_fade()
                    && !cross;
                self.fade_in_audio = item_in.is_some();
                // Média déjà préparé : coupe ou fondu enchaîné sans attendre l'ouverture du fichier.
                let quick = !black && {
                    self.anim = None;
                    self.pending = None;
                    self.fade_in_after = None;
                    self.set_fade(1.0);
                    self.go_prepared(&load, cross.then_some(transition.secs))
                };
                if quick {
                    Ok(())
                } else if cross {
                    // Fondu enchaîné : le média part sur l'autre lecteur, le mélange commence à sa première image.
                    self.anim = None;
                    self.pending = None;
                    self.fade_in_after = None;
                    self.set_fade(1.0);
                    self.switch_load(load, transition.secs)
                } else if !black {
                    self.cancel_transitions();
                    if on_air && self.fade_level < 1.0 {
                        // Image précédente fondue (fondu de sortie) : elle ne revient pas en plein
                        // en attendant le nouveau média, qui s'affiche en plein à sa première image.
                        self.set_fade(0.0);
                        self.fade_in_after = Some(0.0);
                    } else {
                        self.set_fade(1.0);
                    }
                    self.load_now(load)
                } else {
                    self.cancel_transitions();
                    self.fade_in_audio = item_in.is_some();
                    let half = match transition.kind {
                        TransitionKind::Cut => 0.0,
                        // Fondu enchaîné impossible (déjà au noir, rien à l'écran, un seul lecteur) :
                        // ouverture sur toute la durée depuis le noir.
                        k if k.is_composite() && (!on_air || self.fade_level <= 0.0) => {
                            transition.secs
                        }
                        _ => transition.secs / 2.0,
                    };
                    let fade_in = item_in.unwrap_or(half);
                    if on_air && self.fade_level > 0.0 && half > 0.0 {
                        // Fondu sortant, puis chargement, puis fondu d'ouverture.
                        self.anim = Some(FadeAnim {
                            from: self.fade_level,
                            to: 0.0,
                            start: Instant::now(),
                            secs: half,
                            audio: false,
                            then_stop: false,
                        });
                        self.pending = Some(load);
                        self.fade_in_after = Some(fade_in);
                        Ok(())
                    } else {
                        self.set_fade(0.0);
                        self.fade_in_after = Some(fade_in);
                        self.load_now(load)
                    }
                }
            }
            Command::Play => {
                if let Some(s) = &mut self.show {
                    s.resume();
                }
                self.emit_slide_timer();
                self.m().set_property("pause", "no")
            }
            Command::Pause => {
                if let Some(s) = &mut self.show {
                    s.pause();
                }
                self.emit_slide_timer();
                self.m().set_property("pause", "yes")
            }
            Command::Stop => self.stop_now(),
            Command::FadeStop { secs } => {
                // Rien à l'écran, déjà au noir, ou fondu impossible : arrêt tout de suite.
                if !(secs > 0.0)
                    || self.current.is_none()
                    || self.fade_level <= 0.0
                    || self.show.is_some()
                    || !self.out().can_fade()
                {
                    let r = self.stop_now();
                    return self.finish(r);
                }
                // Le fondu part de l'image telle qu'elle est : fondu enchaîné terminé d'abord,
                // chargement en attente et préparation abandonnés.
                self.finish_xfade();
                self.pending = None;
                self.fade_in_after = None;
                self.prepare_after = None;
                self.end_at = None;
                self.out_fade_started = true;
                self.image_fade_at = None;
                self.anim = Some(FadeAnim {
                    from: self.fade_level,
                    to: 0.0,
                    start: Instant::now(),
                    secs,
                    audio: true,
                    then_stop: true,
                });
                Ok(())
            }
            Command::Seek { seconds } => {
                // Retour avant le fondu de sortie : l'image et le son reviennent.
                if self.out_fade_started {
                    self.out_fade_started = false;
                    if self.xfade.is_none() {
                        self.anim = None;
                        self.set_fade(1.0);
                        let _ = self
                            .m()
                            .set_property("volume", &format!("{:.1}", self.volume));
                    }
                }
                self.m()
                    .command(&["seek", &format!("{seconds:.3}"), "absolute+exact"])
            }
            Command::SetClip { clip } => {
                // Volume et EQ à chaud, sans couper le son quand les filtres restent les mêmes.
                let a = self.active.min(1);
                let stages = audio_filter::stages(&clip.sound);
                let m = self.m();
                let live = audio_filter::live_commands(&self.filters[a], &stages);
                let r = match live {
                    Some(cmds) => cmds
                        .iter()
                        .try_for_each(|[l, k, v, t]| m.command(&["af-command", l, k, v, t])),
                    None => Err(String::new()),
                };
                let res = if r.is_err() {
                    m.set_property("af", &audio_filter::af_value(&stages))
                } else {
                    Ok(())
                };
                // Rotation et boucle suivent tout de suite.
                if clip.rotation() != self.clips[a].rotation() {
                    let _ = m.set_property("video-rotate", &clip.rotation().to_string());
                }
                if clip.sound.looping != self.clips[a].sound.looping {
                    let end = apply_looping(m, &clip);
                    // Fin déjà dépassée (on était dans un passage suivant de la boucle) : on va au bout du fichier.
                    let t = m
                        .get_property("time-pos")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.0);
                    self.end_at = end.filter(|e| *e > t);
                }
                self.filters[a] = stages;
                self.clips[a] = clip;
                res
            }
            Command::Volume { value } => {
                self.volume = value;
                if self.xfade.is_some() || self.xfade_after.is_some() {
                    // Le fondu enchaîné reprend la main sur les volumes.
                    Ok(())
                } else {
                    self.m().set_property("volume", &format!("{value:.1}"))
                }
            }
            Command::Slideshow {
                items,
                photo_seconds,
                looping,
                shuffle,
                fit,
                video_sound,
                transition,
                framings,
                start,
            } => {
                if items.is_empty() {
                    Err("diaporama vide : aucun média dans le dossier".into())
                } else {
                    self.cancel_transitions();
                    self.set_fade(1.0);
                    // Le lecteur en attente peut tenir un cue préparé par la Cuelist (en pause sur
                    // sa première image) : le diaporama s'en sert pour ses transitions, il est
                    // libéré. Sinon la 2e photo arrivait sur un lecteur en pause : le diaporama
                    // se figeait et la pause ne répondait plus.
                    self.prepare_after = None;
                    for d in 0..self.out().decks() {
                        if d != self.active {
                            self.park(d);
                        }
                    }
                    let _ = self.m().set_property("pause", "no");
                    let mut show = Show::new(
                        items,
                        photo_seconds,
                        looping,
                        shuffle,
                        fit,
                        video_sound,
                        transition,
                    );
                    show.framings = framings;
                    if start > 0 && !shuffle {
                        show.goto(start);
                    }
                    self.show = Some(show);
                    self.show_current();
                    Ok(())
                }
            }
            Command::SetFraming { framing } => {
                self.framing = framing;
                if let Some(s) = &mut self.show {
                    s.set_current_framing(framing);
                }
                set_framing(self.m(), framing.as_ref());
                self.apply_crop(true);
                self.apply_fit();
                Ok(())
            }
            Command::SlideshowItems { items, framings } => {
                if items.is_empty() {
                    if self.show.is_some() {
                        self.end_show();
                        emit(&Event::Ended);
                    }
                } else if let Some(s) = &mut self.show {
                    if s.set_items(items, framings) {
                        self.show_current();
                    } else {
                        let (pos, len, path) =
                            (s.pos, s.len(), s.current().unwrap_or_default().to_string());
                        // Cadrage du média affiché peut-être changé.
                        let framing = s.current_framing();
                        emit(&Event::Slide {
                            index: pos,
                            count: len,
                            path,
                        });
                        self.emit_slide_timer();
                        self.framing = framing;
                        set_framing(self.m(), framing.as_ref());
                        self.apply_crop(true);
                        self.apply_fit();
                    }
                }
                Ok(())
            }
            Command::SlideshowSettings {
                photo_seconds,
                looping,
                shuffle,
                video_sound,
                transition,
            } => {
                if let Some(s) = &mut self.show {
                    s.update(photo_seconds, looping, shuffle, video_sound, transition);
                    let video = s.current().map(slideshow::is_video).unwrap_or(false);
                    if video {
                        let _ = self
                            .m()
                            .set_property("mute", if video_sound { "no" } else { "yes" });
                    }
                }
                self.emit_slide_timer();
                Ok(())
            }
            Command::AudioDevice { name } => {
                // Les deux lecteurs changent de sortie son (le fondu enchaîné passe de l'un à l'autre).
                let dev = name.as_deref().unwrap_or("auto").to_string();
                let out = self.out();
                (0..out.decks())
                    .map(|i| out.deck(i).set_property("audio-device", &dev))
                    .collect::<Result<Vec<_>, _>>()
                    .map(|_| ())
            }
            Command::AudioDelay { ms } => {
                let secs = format!("{:.4}", ms / 1000.0);
                let out = self.out();
                (0..out.decks())
                    .map(|i| out.deck(i).set_property("audio-delay", &secs))
                    .collect::<Result<Vec<_>, _>>()
                    .map(|_| ())
            }
            Command::SetFit { fit } => {
                if let Some(s) = &mut self.show {
                    s.fit = fit;
                }
                self.apply_fit();
                Ok(())
            }
            Command::Next => {
                if self.show.as_mut().map(|s| s.advance()).unwrap_or(false) {
                    self.show_current();
                }
                Ok(())
            }
            Command::Prev => {
                if let Some(s) = &mut self.show {
                    s.back();
                    self.show_current();
                }
                Ok(())
            }
            Command::Goto { index } => {
                if let Some(s) = &mut self.show {
                    s.goto(index);
                    self.show_current();
                }
                Ok(())
            }
            Command::Pattern { .. }
            | Command::Warp { .. }
            | Command::Monitor { .. }
            | Command::Fullscreen { .. }
            | Command::Blackout { .. }
            | Command::Ndi { .. }
            | Command::Layers(_)
            | Command::Quit => Ok(()),
        };
        self.finish(res);
    }

    fn finish(&self, res: Result<(), String>) {
        if let Err(e) = res {
            emit(&Event::Error { message: e });
        }
    }

    /// Arrête la lecture : écran noir (Stop, et fin du fondu d'un FadeStop).
    pub(super) fn stop_now(&mut self) -> Result<(), String> {
        self.prepare_after = None;
        self.end_at = None;
        self.end_show();
        self.cancel_transitions();
        self.set_fade(1.0);
        self.current = None;
        let n = self.out().decks();
        if matches!(self.out(), Out::Composite(_)) {
            for i in 0..n {
                self.park(i);
            }
            emit(&Event::Idle);
            Ok(())
        } else {
            self.stop_warming(0);
            self.m().command(&["stop"])
        }
    }
}
