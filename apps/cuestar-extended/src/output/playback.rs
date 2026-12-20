//! Moteur de sortie : chargement, préparation, fondus et transitions.

use super::mpv::Mpv;
use crate::protocol::Event;
use std::time::{Duration, Instant};

use super::{apply_clip, emit, set_crop, Out, OutputApp, PendingLoad, PrepareReq, Prepared, Xfade};

impl OutputApp {
    pub(super) fn out(&self) -> &Out {
        self.out.as_ref().expect("sortie ouverte")
    }

    /// `loadfile` sur le lecteur `deck` : le numéro de l'entrée est retenu, pour ne plus écouter
    /// que les événements de ce fichier (ceux du fichier remplacé arrivent encore un moment).
    pub(super) fn load_on(&self, deck: usize, args: &[&str]) -> Result<(), String> {
        // Source NDI : le pont reçoit les images et les sert à mpv en vidéo brute (voir `ndi_in`).
        // La connexion à la source prend de une à quelques secondes : elle se fait en tâche de
        // fond, le lecteur garde son image en attendant, et `poll_ndi` lance la lecture dès que
        // la première image est là.
        if let Some(src) = args.first().and_then(|a| super::ndi_in::source_of(a)) {
            let src = src.to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("connexion-ndi".into())
                .spawn(move || {
                    let _ = tx.send(super::ndi_in::NdiBridge::start(&src));
                })
                .map_err(|e| format!("NDI : {e}"))?;
            if let Ok(mut w) = self.ndi_wait.lock() {
                w.retain(|x| x.deck != deck);
                w.push(super::NdiWait {
                    deck,
                    mode: args.get(1).copied().unwrap_or("replace").to_string(),
                    opts: args.get(3).map(|s| s.to_string()).filter(|s| !s.is_empty()),
                    rx,
                });
            }
            return Ok(());
        }
        if let Ok(mut w) = self.ndi_wait.lock() {
            w.retain(|x| x.deck != deck);
        }
        if let Ok(mut m) = self.ndi_in.lock() {
            m.remove(&deck);
        }
        let id = self.out().deck(deck).loadfile(args)?;
        if let Some(e) = self.entry.get(deck) {
            e.set(id);
        }
        Ok(())
    }

    /// Sources NDI dont la connexion est finie : la lecture démarre sur leur lecteur. Rend vrai
    /// s'il reste des connexions en cours (le moteur se réveille alors régulièrement).
    pub(super) fn poll_ndi(&self) -> bool {
        let ready: Vec<(super::NdiWait, Result<super::ndi_in::NdiBridge, String>)> = {
            let Ok(mut w) = self.ndi_wait.lock() else {
                return false;
            };
            let mut ready = Vec::new();
            let mut i = 0;
            while i < w.len() {
                match w[i].rx.try_recv() {
                    Ok(r) => ready.push((w.remove(i), r)),
                    Err(std::sync::mpsc::TryRecvError::Empty) => i += 1,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        w.remove(i);
                    }
                }
            }
            ready
        };
        for (wait, result) in ready {
            match result {
                Ok(bridge) => {
                    let (url, opts) = (bridge.mpv_url(), bridge.loadfile_options());
                    let all = match &wait.opts {
                        Some(o) => format!("{o},{opts}"),
                        None => opts,
                    };
                    // Depuis mpv 0.38 (API 2.3), `loadfile` prend un rang avant les options.
                    let d = self.out().deck(wait.deck);
                    let id = if d.api_at_least(2, 3) {
                        d.loadfile(&[&url, &wait.mode, "-1", &all])
                    } else {
                        d.loadfile(&[&url, &wait.mode, &all])
                    };
                    match id {
                        Ok(id) => {
                            if let Some(e) = self.entry.get(wait.deck) {
                                e.set(id);
                            }
                            if let Ok(mut m) = self.ndi_in.lock() {
                                m.insert(wait.deck, bridge);
                            }
                        }
                        Err(e) => super::emit(&crate::protocol::Event::Error { message: e }),
                    }
                }
                Err(e) => super::emit(&crate::protocol::Event::Error { message: e }),
            }
        }
        self.ndi_wait.lock().map(|w| !w.is_empty()).unwrap_or(false)
    }

    /// Un vrai média remplace le préchauffage (dont les événements sont reconnus à leur numéro).
    pub(super) fn stop_warming(&mut self, deck: usize) {
        if self.warming.get(deck).copied().unwrap_or(0) > 0 {
            self.warming[deck] = 0;
            if let Some(out) = &self.out {
                let _ = out.deck(deck).set_property("mute", "no");
            }
        }
    }

    /// Lecteur à l'antenne.
    /// Ce que le moteur fait en ce moment, en plus d'afficher le média (journal des pertes d'images).
    pub(super) fn busy_note(&self) -> String {
        let mut v: Vec<String> = Vec::new();
        if self.xfade.is_some() || self.xfade_after.is_some() {
            v.push("fondu enchaîné / transition".into());
        }
        if self.anim.is_some() {
            v.push("fondu au noir".into());
        }
        if self.pending.is_some() {
            v.push("chargement en attente du fondu".into());
        }
        let a = self.active.min(self.entry.len().saturating_sub(1));
        if self
            .entry
            .get(a)
            .is_some_and(|e| e.get() != 0 && self.started.get(a).is_some_and(|s| *s != e.get()))
        {
            v.push("média en cours de chargement".into());
        }
        if self.outgoing.is_some() {
            v.push("deux lecteurs à l'écran".into());
        }
        match &self.prepared {
            Some(p) if !p.ready => v.push("préparation du média suivant".into()),
            Some(_) => v.push("média suivant prêt sur l'autre lecteur".into()),
            None if self.prepare_after.is_some() => {
                v.push("préparation du suivant demandée".into())
            }
            None => {}
        }
        if !self.warming.is_empty() {
            v.push("préchauffage d'un lecteur".into());
        }
        if self.monitor_every.is_some() {
            v.push("capture du retour image (affichage de secours, bloque mpv quelques ms)".into());
        } else if self.monitor_on {
            v.push("retour image (CURRENT / Monitoring)".into());
        }
        if self.show.is_some() {
            v.push("diaporama".into());
        }
        v.join(", ")
    }

    /// Rognage du cadrage en cours sur le lecteur actif (`size_known` : voir `set_crop`).
    pub(super) fn apply_crop(&mut self, size_known: bool) {
        if self.out.is_none() {
            return;
        }
        let i = self.active.min(1);
        let mut last = std::mem::take(&mut self.crop_set[i]);
        set_crop(self.m(), self.framing.as_ref(), &mut last, size_known);
        self.crop_set[i] = last;
    }

    pub(super) fn m(&self) -> &Mpv {
        self.out().deck(self.active)
    }

    /// Charge un média sur le lecteur actif. `set_volume` : volume normal tout de suite
    /// (faux pendant un fondu enchaîné, qui monte le son lui-même).
    pub(super) fn do_load(&mut self, l: PendingLoad, set_volume: bool) -> Result<(), String> {
        self.current = Some(l.path.clone());
        let a = self.active;
        if self.prepared.as_ref().is_some_and(|p| p.deck == a) {
            self.prepared = None;
        }
        self.signal_end = l.hold && l.signal_end;
        self.end_signaled = false;
        self.end_at = None;
        self.stop_warming(a);
        let vol = format!("{:.1}", self.volume);
        let m = self.m();
        // Lecteur : la dernière image reste à l'écran en fin de média.
        let _ = m.set_property("keep-open", if l.hold { "yes" } else { "no" });
        let _ = m.set_property("loop-file", if l.looping { "inf" } else { "no" });
        let _ = m.set_property("panscan", "0");
        let _ = m.set_property("mute", "no");
        if set_volume {
            let _ = m.set_property("volume", &vol);
        }
        let _ = m.set_property("pause", if l.paused { "yes" } else { "no" });
        let filters = apply_clip(m, Some(&l.clip), l.looping);
        let m_framing = l.clip.framing;
        // Fondu d'entrée de l'élément : le son part du silence avec l'image.
        if self.fade_in_audio {
            let _ = m.set_property("volume", "0");
        }
        // L'état de pause est aussi passé au fichier : un média gardé à l'écran en fin de lecture
        // (keep-open) remettait mpv en pause, et le suivant restait figé sur sa première image.
        let pause_opt = if l.paused { "pause=yes" } else { "pause=no" };
        // Depuis mpv 0.38 (API 2.3), `loadfile` prend un rang avant les options ; les versions
        // plus anciennes (paquets Linux) attendent les options juste après « replace ».
        let r = if m.api_at_least(2, 3) {
            self.load_on(a, &[&l.path, "replace", "-1", pause_opt])
        } else {
            self.load_on(a, &[&l.path, "replace", pause_opt])
        };
        let a = a.min(1);
        self.framing = m_framing;
        self.apply_crop(false);
        self.clips[a] = l.clip;
        self.filters[a] = filters;
        self.out_fade_started = false;
        self.image_fade_at = None;
        // L'image précédente reste jusqu'à la première image du nouveau média (pas de noir).
        self.out().reveal(a);
        r
    }

    /// Arrête net les fondus en cours (le lecteur actif reste seul à l'antenne).
    pub(super) fn cancel_transitions(&mut self) {
        self.anim = None;
        self.pending = None;
        self.fade_in_after = None;
        self.xfade_after = None;
        if let Some(x) = self.xfade.take() {
            self.end_outgoing(x.from);
        } else if let Some(o) = self.outgoing.take() {
            self.end_outgoing(o);
        }
        self.outgoing = None;
        let a = self.active as f64;
        if let Some(out) = &self.out {
            out.set_mix(a);
            let _ = out
                .deck(self.active)
                .set_property("volume", &format!("{:.1}", self.volume));
        }
    }

    /// Termine tout de suite un fondu enchaîné en cours (avant d'en lancer un autre).
    pub(super) fn finish_xfade(&mut self) {
        if self.xfade.is_some() || self.outgoing.is_some() {
            self.cancel_transitions();
        }
    }

    /// Le lecteur sorti s'arrête et redevient disponible.
    fn end_outgoing(&mut self, deck: usize) {
        if deck != self.active {
            self.park(deck);
            // Le lecteur est libre : la préparation demandée pendant la transition peut partir.
            if let Some(r) = self.prepare_after.take() {
                self.prepare(r);
            }
        }
    }

    /// Ouvre un média sur le lecteur en attente, en pause sur sa première image, masqué.
    pub(super) fn prepare(&mut self, r: PrepareReq) {
        if !matches!(self.out, Some(Out::Composite(_))) || self.pattern_on {
            return;
        }
        // Lecteur en attente encore occupé (transition, diaporama) : la préparation attendra.
        if self.outgoing.is_some()
            || self.xfade.is_some()
            || self.xfade_after.is_some()
            || self.pending.is_some()
            || self.show.is_some()
        {
            self.prepare_after = Some(r);
            return;
        }
        let deck = (self.active + 1) % self.out().decks();
        if self.prepared.as_ref().is_some_and(|p| {
            p.deck == deck
                && p.req.path == r.path
                && p.req.looping == r.looping
                && p.req.clip == r.clip
        }) {
            return;
        }
        self.stop_warming(deck);
        let out = self.out();
        let m = out.deck(deck);
        out.show(deck, false);
        let _ = m.set_property("pause", "yes");
        let _ = m.set_property("keep-open", "yes");
        let _ = m.set_property("loop-file", if r.looping { "inf" } else { "no" });
        let _ = m.set_property("panscan", "0");
        let _ = m.set_property("mute", "no");
        let filters = apply_clip(m, Some(&r.clip), r.looping);
        match self.load_on(deck, &[&r.path, "replace"]) {
            Ok(()) => {
                self.prepared = Some(Prepared {
                    deck,
                    req: r,
                    filters,
                    ready: false,
                })
            }
            Err(e) => {
                self.prepared = None;
                emit(&Event::Error { message: e });
            }
        }
    }

    /// GO sur un média préparé : il passe à l'antenne tout de suite (coupe), ou par un fondu
    /// enchaîné de `xfade` secondes. Faux si le média préparé ne correspond pas (chargement normal).
    pub(super) fn go_prepared(&mut self, l: &PendingLoad, xfade: Option<f64>) -> bool {
        let fits = self.prepared.as_ref().is_some_and(|p| {
            p.ready
                && p.deck != self.active
                && p.req.path == l.path
                && p.req.looping == l.looping
                && p.req.clip == l.clip
        });
        // Une transition encore en cours occupe les deux lecteurs : chargement normal.
        let busy = self.outgoing.is_some() || self.xfade.is_some() || self.xfade_after.is_some();
        if !fits || busy || self.out().decks() < 2 {
            return false;
        }
        let p = self.prepared.take().expect("préparé");
        let (from, to) = (self.active, p.deck);
        self.active = to;
        self.current = Some(l.path.clone());
        self.signal_end = l.hold && l.signal_end;
        self.end_signaled = false;
        self.end_at = None;
        let vol = format!("{:.1}", self.volume);
        {
            let m = self.out().deck(to);
            let _ = m.set_property("keep-open", if l.hold { "yes" } else { "no" });
            let _ = m.set_property("volume", if xfade.is_some() { "0" } else { &vol });
        }
        let i = to.min(1);
        self.clips[i] = l.clip.clone();
        self.filters[i] = p.filters;
        self.out_fade_started = false;
        self.image_fade_at = None;
        // L'image préparée est déjà sur la carte : elle s'affiche au prochain rafraîchissement.
        self.out().show(to, true);
        match xfade {
            Some(secs) => {
                self.outgoing = Some(from);
                self.out().set_fx(&self.fx, to);
                self.xfade = Some(Xfade {
                    from,
                    to,
                    start: Instant::now(),
                    secs,
                });
            }
            None => {
                self.out().set_mix(to as f64);
                self.end_outgoing(from);
            }
        }
        let m = self.out().deck(to);
        let _ = m.set_property("pause", if l.paused { "yes" } else { "no" });
        // Le lecteur préparé se taisait : la régie reçoit ce qu'elle aurait appris au chargement.
        let duration = m
            .get_property("duration")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0);
        let hwdec = m.get_property("hwdec-current");
        let image = m.get_property("current-tracks/video/image").as_deref() == Some("yes");
        let audio_only = m.get_property("current-tracks/video/id").is_none();
        self.duration = duration;
        emit(&Event::Loaded {
            path: l.path.clone(),
        });
        if let Some(name) = hwdec {
            emit(&Event::Hwdec { name });
        }
        if audio_only {
            self.out().show(to, false);
        }
        if let Some(d) = l
            .clip
            .image_secs
            .filter(|_| image && l.clip.sound.fade_out > 0.0)
        {
            self.image_fade_at = Some(
                Instant::now() + Duration::from_secs_f64((d - l.clip.sound.fade_out).max(0.0)),
            );
        }
        self.apply_cadence(to);
        true
    }

    /// Niveau de l'image (1 = normal, 0 = noir).
    pub(super) fn set_fade(&mut self, v: f64) {
        self.fade_level = v.clamp(0.0, 1.0);
        // Le calque noir passe par-dessus les fondus, sans changer leur niveau.
        let v = if self.blackout { 0.0 } else { self.fade_level };
        if let Some(out) = &mut self.out {
            out.set_level(v);
        }
    }

    /// Avance les fondus en cours. Vrai tant qu'il faut continuer à se réveiller.
    pub(super) fn step_anims(&mut self) -> bool {
        let mut busy = false;
        if let Some(a) = &self.anim {
            let k = if a.secs <= 0.0 {
                1.0
            } else {
                (a.start.elapsed().as_secs_f64() / a.secs).min(1.0)
            };
            let v = a.from + (a.to - a.from) * k;
            let audio = a.audio;
            let then_stop = a.then_stop;
            self.set_fade(v);
            if audio && self.xfade.is_none() {
                let _ = self
                    .m()
                    .set_property("volume", &format!("{:.1}", self.volume * v));
            }
            if k < 1.0 {
                busy = true;
            } else if then_stop {
                // GO BACK : image et son au noir, la lecture s'arrête.
                self.anim = None;
                if let Err(e) = self.stop_now() {
                    emit(&Event::Error { message: e });
                }
            } else {
                self.anim = None;
                if let Some(l) = self.pending.take() {
                    if let Err(e) = self.load_now(l) {
                        emit(&Event::Error { message: e });
                    }
                }
            }
        }
        if let Some(x) = &self.xfade {
            let k = if x.secs <= 0.0 {
                1.0
            } else {
                (x.start.elapsed().as_secs_f64() / x.secs).min(1.0)
            };
            // Courbe douce au départ et à l'arrivée.
            let s = k * k * (3.0 - 2.0 * k);
            let (from, to) = (x.from, x.to);
            if let Some(out) = &self.out {
                out.set_mix(from as f64 + (to as f64 - from as f64) * s);
                // Son : puissance constante, pas de creux au milieu.
                let a = (s * std::f64::consts::FRAC_PI_2).cos();
                let b = (s * std::f64::consts::FRAC_PI_2).sin();
                let _ = out
                    .deck(from)
                    .set_property("volume", &format!("{:.1}", self.volume * a));
                let _ = out
                    .deck(to)
                    .set_property("volume", &format!("{:.1}", self.volume * b));
            }
            if k < 1.0 {
                busy = true;
            } else {
                self.xfade = None;
                self.outgoing = None;
                self.end_outgoing(from);
            }
        }
        busy
    }
}
