//! Moteur de sortie : événements et propriétés des lecteurs mpv, échecs de chargement, fins.

use crate::protocol::Event;
use std::ffi::{c_char, c_int, CStr};
use std::time::{Duration, Instant};
use winit::event_loop::ActiveEventLoop;

use super::mpv;
use super::{
    emit, FadeAnim, Out, OutputApp, Xfade, P_DELAYED, P_DFPS, P_DROPS, P_DURATION, P_EOF, P_HWDEC,
    P_PAUSE, P_TIME, P_VFPS,
};

impl OutputApp {
    pub(super) fn mpv_events(&mut self, el: &ActiveEventLoop, deck: usize) {
        let Some(out) = self.out.take() else { return };
        // Seul le lecteur actif parle à la régie ; le lecteur qui sort et le préchauffage se taisent.
        let mine = deck == self.active;
        let mut next = false;
        // Diaporama dont aucun média n'est lisible : il s'arrête (la régie le croyait en cours).
        let mut show_dead = false;
        let mut started = false;
        let mut refit = false;
        let mut first_frame = false;
        let mut loaded = false;
        let mut audio_only = false;
        let mut idle = false;
        let mut park_after = false;
        let mut failed_prep = false;
        let mut failed_load = false;
        // Média illisible hors diaporama : son chemin, signalé une fois la sortie remise en ordre.
        let mut unreadable: Option<String> = None;
        {
            let m = out.deck(deck);
            while let Some(ev) = m.next_event() {
                // Début d'un fichier : son numéro dit de quel chargement viennent les événements suivants.
                if ev.event_id == mpv::EVENT_START_FILE {
                    if let Some(s) = self.started.get_mut(deck) {
                        *s = if ev.data.is_null() {
                            0
                        } else {
                            unsafe { &*(ev.data as *const mpv::RawStartFile) }.playlist_entry_id
                        };
                    }
                    continue;
                }
                if ev.event_id == mpv::EVENT_SHUTDOWN {
                    self.quit(el);
                    continue;
                }
                if self.warming.get(deck).copied().unwrap_or(0) > 0 {
                    // Chaque fin de média du préchauffage le rapproche de la fin.
                    if ev.event_id == mpv::EVENT_END_FILE {
                        self.warming[deck] -= 1;
                        if self.warming[deck] == 0 {
                            idle = true;
                        }
                    }
                    continue;
                }
                // Le fichier demandé en dernier est-il celui que mpv lit ? Sinon ces événements
                // viennent du fichier remplacé (silence d'attente, média préparé puis écarté) :
                // les prendre pour ceux du nouveau masquait le lecteur ou taisait une erreur.
                let want = self.entry.get(deck).map_or(0, |e| e.get());
                let live = want <= 0 || self.started.get(deck).copied().unwrap_or(0) == want;
                let ours = match ev.event_id {
                    // Une fin de fichier porte son propre numéro.
                    mpv::EVENT_END_FILE => {
                        want <= 0
                            || ev.data.is_null()
                            || unsafe { &*(ev.data as *const mpv::RawEndFile) }.playlist_entry_id
                                == want
                    }
                    // Les propriétés du lecteur (pause, décodeur…) ne dépendent pas du fichier ;
                    // celles qui en dépendent sont triées dans `property`.
                    mpv::EVENT_PROPERTY_CHANGE => true,
                    _ => live,
                };
                if !ours {
                    continue;
                }
                let prep = self.prepared.as_mut().filter(|p| p.deck == deck && !mine);
                if let Some(p) = prep {
                    // Lecteur en préparation : il se tait, on note seulement qu'il est prêt.
                    match ev.event_id {
                        mpv::EVENT_PLAYBACK_RESTART => p.ready = true,
                        // Arrivé au bout sans rien décoder (données abîmées) : illisible aussi.
                        mpv::EVENT_PROPERTY_CHANGE if ev.reply_userdata % 100 == P_EOF => {
                            let r = unsafe { &*(ev.data as *const mpv::RawProperty) };
                            if r.format == mpv::FORMAT_FLAG
                                && !r.data.is_null()
                                && unsafe { *(r.data as *const c_int) } != 0
                                && nothing_decoded(m)
                            {
                                failed_prep = true;
                            }
                        }
                        mpv::EVENT_END_FILE => {
                            let end = unsafe { &*(ev.data as *const mpv::RawEndFile) };
                            if end.reason == mpv::END_FILE_ERROR {
                                failed_prep = true;
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                match ev.event_id {
                    mpv::EVENT_FILE_LOADED if mine => {
                        loaded = true;
                        audio_only = m.get_property("current-tracks/video/id").is_none();
                        started = true;
                    }
                    mpv::EVENT_VIDEO_RECONFIG if mine => refit = true,
                    mpv::EVENT_PLAYBACK_RESTART if mine => first_frame = true,
                    mpv::EVENT_END_FILE if mine => {
                        let end = unsafe { &*(ev.data as *const mpv::RawEndFile) };
                        if end.reason == mpv::END_FILE_ERROR {
                            let path = self.current.clone().unwrap_or_default();
                            emit(&Event::Error {
                                message: format!("lecture impossible ({path})"),
                            });
                            if let Some(s) = &mut self.show {
                                emit(&Event::Unreadable {
                                    path,
                                    restored: None,
                                });
                                s.failures += 1;
                                // Un média illisible est sauté, sauf si plus rien ne passe.
                                if s.failures < s.len().max(1) {
                                    next = true;
                                } else {
                                    show_dead = true;
                                }
                            } else {
                                failed_load = true;
                                unreadable = Some(path);
                            }
                        }
                        if end.reason == mpv::END_FILE_EOF {
                            if self.show.is_some() {
                                next = true;
                            } else {
                                // Sans « garder la dernière image », l'écran passe au noir.
                                if m.get_property("keep-open").as_deref() != Some("yes") {
                                    out.show(deck, false);
                                    park_after = true;
                                }
                                emit(&Event::Ended);
                            }
                        } else if self.show.is_none() && !failed_load {
                            emit(&Event::Idle);
                        }
                    }
                    mpv::EVENT_PROPERTY_CHANGE if mine => {
                        let p = unsafe { &*(ev.data as *const mpv::RawProperty) };
                        let id = ev.reply_userdata % 100;
                        // Fichier ouvert (en-tête intact) mais données abîmées : mpv arrive au bout
                        // sans avoir décodé une image ni un son, et le garde « à l'écran » (noir)
                        // sans signaler d'erreur. C'est un média illisible.
                        let eof = id == P_EOF
                            && p.format == mpv::FORMAT_FLAG
                            && !p.data.is_null()
                            && unsafe { *(p.data as *const c_int) } != 0;
                        if eof && live && self.show.is_none() && !failed_load && nothing_decoded(m)
                        {
                            let path = self.current.clone().unwrap_or_default();
                            emit(&Event::Error {
                                message: format!("lecture impossible, fichier abîmé ({path})"),
                            });
                            failed_load = true;
                            unreadable = Some(path);
                            continue;
                        }
                        self.property(id, p, live);
                    }
                    _ => {}
                }
            }
        }
        if idle {
            // Préchauffage terminé : son ouvert, rendu prêt.
            let m = out.deck(deck);
            let _ = m.set_property("mute", "no");
            out.show(deck, false);
        }
        let paused = mine && out.deck(deck).get_property("pause").as_deref() == Some("yes");
        self.out = Some(out);
        // Lecteurs neufs : aucun rognage posé.
        self.crop_set = Default::default();
        // Contrôles liés à la position : faits ici, la sortie étant de nouveau en place (pendant
        // la lecture des événements elle est retirée, et ces contrôles ne pouvaient rien faire).
        if let Some(t) = self.time_seen.take() {
            self.check_out_fade(t);
            self.check_end_at(t);
        }
        if failed_load {
            // Ouvert puis illisible dans le même passage : il n'a jamais été à l'antenne.
            loaded = false;
            self.load_failed(deck);
            // La régie a pu recevoir `Loaded` du média illisible (fichier ouvert, puis décodage
            // impossible) : elle apprend ce qui est vraiment à l'antenne.
            if let Some(path) = unreadable {
                let restored = self.current.clone().filter(|c| *c != path);
                let back = restored.is_some();
                emit(&Event::Unreadable { path, restored });
                if back {
                    // Le lecteur abandonné a pu se dire en pause (arrivé au bout sans rien montrer).
                    let active = self.active;
                    let paused =
                        self.out().deck(active).get_property("pause").as_deref() == Some("yes");
                    emit(&Event::Paused { paused });
                }
            }
        }
        if failed_prep {
            // Média illisible : marqué dans la liste dès maintenant ; le GO le chargera
            // normalement (et signalera l'erreur).
            if let Some(p) = self.prepared.take() {
                emit(&Event::Unreadable {
                    path: p.req.path,
                    restored: None,
                });
            }
            self.park(deck);
        }
        if park_after && matches!(self.out, Some(Out::Composite(_))) {
            self.current = None;
            self.park(deck);
        }
        if loaded {
            if !self.pattern_on {
                emit(&Event::Loaded {
                    path: self.current.clone().unwrap_or_default(),
                });
            }
            if audio_only {
                self.out().show(deck, false);
            }
            self.apply_cadence(deck);
        }
        if first_frame && mine {
            // Image fixe à durée réglée : son fondu de sortie part à l'heure (sa position ne bouge pas).
            let c = &self.clips[deck.min(1)];
            if let Some(d) = c.image_secs.filter(|_| c.sound.fade_out > 0.0) {
                if self
                    .out()
                    .deck(deck)
                    .get_property("current-tracks/video/image")
                    .as_deref()
                    == Some("yes")
                {
                    self.image_fade_at = Some(
                        Instant::now() + Duration::from_secs_f64((d - c.sound.fade_out).max(0.0)),
                    );
                }
            }
        }
        if first_frame {
            // Première image du nouveau média : fondu d'ouverture, ou fondu enchaîné.
            if self.pending.is_none() {
                if let Some(secs) = self.fade_in_after.take() {
                    self.anim = Some(FadeAnim {
                        from: self.fade_level,
                        to: 1.0,
                        start: Instant::now(),
                        secs,
                        audio: std::mem::take(&mut self.fade_in_audio),
                        then_stop: false,
                    });
                }
            }
            if let (Some(secs), Some(from)) = (self.xfade_after.take(), self.outgoing) {
                if secs > 0.0 {
                    self.out().set_fx(&self.fx, deck);
                }
                self.xfade = Some(Xfade {
                    from,
                    to: deck,
                    start: Instant::now(),
                    secs,
                });
            }
        }
        if started {
            if let Some(s) = &mut self.show {
                s.started(paused);
            }
            self.emit_slide_timer();
        }
        if refit {
            self.apply_fit();
            self.apply_crop(true);
        }
        if show_dead {
            emit(&Event::Error {
                message: "diaporama arrêté : aucun média n'est lisible".into(),
            });
            self.end_show();
            emit(&Event::Idle);
        }
        if next {
            self.show_next();
        }
    }

    /// Le média demandé sur `deck` est illisible (absent, abîmé) : l'erreur est déjà signalée.
    /// Si le média précédent est encore là (il attendait la première image du nouveau), il
    /// reste à l'antenne tel quel ; sinon la sortie est au noir.
    fn load_failed(&mut self, deck: usize) {
        self.anim = None;
        self.pending = None;
        self.fade_in_after = None;
        self.fade_in_audio = false;
        self.xfade_after = None;
        self.xfade = None;
        self.set_fade(1.0);
        let composite = matches!(self.out, Some(Out::Composite(_)));
        match self.outgoing.take().filter(|p| *p != deck && composite) {
            Some(prev) => {
                self.active = prev;
                if let Some(b) = self.before.take() {
                    self.current = b.current;
                    self.signal_end = b.signal_end;
                    self.end_signaled = b.end_signaled;
                    self.end_at = b.end_at;
                    self.duration = b.duration;
                    self.out_fade_started = b.out_fade_started;
                    self.image_fade_at = b.image_fade_at;
                }
                let out = self.out();
                out.set_mix(prev as f64);
                let _ = out
                    .deck(prev)
                    .set_property("volume", &format!("{:.1}", self.volume));
                self.park(deck);
                if self.current.is_none() {
                    emit(&Event::Idle);
                }
            }
            None => {
                self.current = None;
                if composite {
                    self.park(deck);
                }
                emit(&Event::Idle);
            }
        }
        if let Some(r) = self.prepare_after.take() {
            self.prepare(r);
        }
    }

    /// Fondu de sortie d'un élément édité : il démarre quand la lecture atteint
    /// « fin − durée du fondu », et l'image (et le son) arrivent au noir pile à la fin.
    fn check_out_fade(&mut self, t: f64) {
        let c = &self.clips[self.active.min(1)].sound;
        if self.out_fade_started
            || c.fade_out <= 0.0
            || c.looping
            || self.anim.is_some()
            || self.xfade.is_some()
            || self.pending.is_some()
        {
            return;
        }
        let end = c.end.filter(|e| *e > c.start).unwrap_or(self.duration);
        if end <= 0.0 || t < end - c.fade_out || t >= end {
            return;
        }
        if !self.out.as_ref().is_some_and(Out::can_fade) {
            return;
        }
        self.out_fade_started = true;
        self.anim = Some(FadeAnim {
            from: self.fade_level,
            to: 0.0,
            start: Instant::now(),
            secs: (end - t).max(0.05),
            audio: true,
            then_stop: false,
        });
    }

    /// Point de sortie atteint après une boucle décochée : la lecture s'arrête sur cette image
    /// et la fin est signalée comme une fin de fichier.
    fn check_end_at(&mut self, t: f64) {
        let Some(e) = self.end_at else { return };
        if t < e || self.show.is_some() {
            return;
        }
        self.end_at = None;
        let _ = self.m().set_property("pause", "yes");
        if self.signal_end && !self.end_signaled {
            self.end_signaled = true;
            emit(&Event::Held);
        }
    }

    /// `live` : le fichier demandé est bien celui que mpv lit (sinon sa position, sa durée et
    /// sa fin sont celles du fichier remplacé, et ne comptent pas).
    fn property(&mut self, id: u64, p: &mpv::RawProperty, live: bool) {
        if !live && matches!(id, P_TIME | P_DURATION | P_EOF) {
            return;
        }
        let double = || {
            (p.format == mpv::FORMAT_DOUBLE && !p.data.is_null())
                .then(|| unsafe { *(p.data as *const f64) })
        };
        let int = || {
            (p.format == mpv::FORMAT_INT64 && !p.data.is_null())
                .then(|| unsafe { *(p.data as *const i64) })
        };
        match id {
            P_TIME => {
                if let Some(t) = double() {
                    // 10 positions par seconde suffisent à la régie.
                    if self.last_pos.elapsed() >= Duration::from_millis(100) {
                        self.last_pos = Instant::now();
                        emit(&Event::Position {
                            time: t,
                            duration: self.duration,
                        });
                    }
                    self.time_seen = Some(t);
                }
            }
            P_DURATION => self.duration = double().unwrap_or(0.0),
            P_EOF => {
                // Média gardé à l'écran en fin de lecture : la fin est signalée si on l'a demandé.
                let eof = p.format == mpv::FORMAT_FLAG
                    && !p.data.is_null()
                    && unsafe { *(p.data as *const c_int) } != 0;
                if eof && self.signal_end && !self.end_signaled && self.show.is_none() {
                    self.end_signaled = true;
                    emit(&Event::Held);
                }
            }
            P_VFPS | P_DFPS => {
                let v = double().unwrap_or(0.0);
                if id == P_VFPS {
                    self.fps.0 = v;
                } else {
                    self.fps.1 = v;
                }
                // Une mesure par seconde suffit (l'estimation bouge à chaque image).
                if id == P_DFPS || self.last_fps.elapsed() >= Duration::from_secs(1) {
                    self.last_fps = Instant::now();
                    emit(&Event::Fps {
                        video: self.fps.0,
                        display: self.fps.1,
                    });
                }
            }
            P_PAUSE => {
                if p.format == mpv::FORMAT_FLAG && !p.data.is_null() {
                    emit(&Event::Paused {
                        paused: unsafe { *(p.data as *const c_int) } != 0,
                    });
                }
            }
            P_HWDEC => {
                if p.format == mpv::FORMAT_STRING && !p.data.is_null() {
                    let s = unsafe { *(p.data as *const *const c_char) };
                    if !s.is_null() {
                        emit(&Event::Hwdec {
                            name: unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned(),
                        });
                    }
                }
            }
            P_DROPS | P_DELAYED => {
                if let Some(v) = int() {
                    if id == P_DROPS {
                        self.drops.0 = v;
                    } else {
                        self.drops.1 = v;
                    }
                    emit(&Event::Drops {
                        dropped: self.drops.0,
                        delayed: self.drops.1,
                        busy: self.busy_note(),
                    });
                }
            }
            _ => {}
        }
    }
}

/// Rien n'est sorti du décodeur : ni image arrivée à l'affichage, ni son décodé.
fn nothing_decoded(m: &mpv::Mpv) -> bool {
    m.get_property("video-out-params/w").is_none()
        && m.get_property("audio-params/samplerate").is_none()
}
