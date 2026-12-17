//! Contrôleur : sortie audio (ouverture du périphérique), chargement des sons en
//! arrière-plan, boucle de fond (`poll`), suivi des fichiers et événements du mixeur.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crate::audio::buffer::{db_to_gain, AudioBuffer};
use crate::audio::engine::DeviceInfo;
use crate::audio::mixer::{is_playlist_slot, Command, Event, Queued, MAX_MODULES};
use crate::project::{AudioSettings, Transition};
use star_core::i18n::tr;

use super::{
    modified, sound_region, Controller, Deferred, LoadDone, LoadJob, LoadKind, MemoryStatus,
    LONG_SOUND_SECS,
};

impl Controller {
    // ---------------------------------------------------------------- audio

    /// (Ré)ouvre le périphérique selon les réglages du projet. Tout s'arrête ; l'ouverture
    /// se fait en tâche de fond (un pilote lent ne fige pas l'interface).
    pub fn open_device(&mut self) {
        self.stop_all();
        self.request_open(false);
    }

    /// `auto` : reconnexion après une perte du flux, sur le périphérique choisi seulement
    /// (jamais de bascule silencieuse sur les haut-parleurs de l'ordinateur).
    fn request_open(&mut self, auto: bool) {
        let a = self.project.audio.clone();
        let rx = self
            .engine
            .request_open(a.host, a.device, a.buffer_size, auto);
        self.opening = Some((rx, auto));
    }

    /// Ouverture en cours.
    pub fn is_opening_device(&self) -> bool {
        self.opening.as_ref().is_some_and(|(_, auto)| !auto)
    }

    /// Bouton « Reconnecter » : nouvelle tentative tout de suite.
    pub fn reconnect_now(&mut self) {
        if self.opening.is_none() {
            self.request_open(true);
        }
    }

    pub(super) fn poll_device(&mut self) {
        if let Some((rx, auto)) = &self.opening {
            let auto = *auto;
            match rx.try_recv() {
                Ok(res) => {
                    self.opening = None;
                    self.on_device_opened(res, auto);
                    self.run_deferred();
                }
                Err(crossbeam_channel::TryRecvError::Empty) => return,
                Err(crossbeam_channel::TryRecvError::Disconnected) => {
                    self.opening = None;
                    self.run_deferred();
                }
            }
        }
        while let Ok(err) = self.engine.stream_errors.try_recv() {
            star_core::log::warn(&format!("Erreur du flux audio : {err}"));
            self.device_error = Some(err);
        }
        // Flux mort : le callback audio n'est plus appelé (carte débranchée, pilote arrêté).
        let count = self
            .engine
            .telemetry
            .callbacks
            .load(std::sync::atomic::Ordering::Relaxed);
        if count != self.heartbeat.0 {
            self.heartbeat = (count, Instant::now());
        } else if self.device.is_some()
            && !self.device_lost
            && self.heartbeat.1.elapsed() > Duration::from_millis(1500)
        {
            self.device_lost = true;
            self.next_reconnect = Instant::now();
            let name = self
                .device
                .as_ref()
                .map(|d| d.name.clone())
                .unwrap_or_default();
            star_core::log::warn(&format!("Sortie audio perdue : {name}"));
            self.device_error.get_or_insert_with(|| {
                format!(
                    "{} : {name}",
                    tr("Sortie audio perdue", "Audio output lost")
                )
            });
        }
        if self.opening.is_none() && Instant::now() >= self.next_reconnect {
            // Sortie perdue : nouvel essai toutes les 2 s.
            if self.device_lost {
                self.next_reconnect = Instant::now() + Duration::from_secs(2);
                self.request_open(true);
            // Interface choisie absente au lancement : on la reprend dès qu'elle revient,
            // si rien ne joue sur la sortie de secours.
            } else if self
                .device
                .as_ref()
                .is_some_and(|d| d.wanted_missing.is_some())
                && !self.anything_playing()
            {
                self.next_reconnect = Instant::now() + Duration::from_secs(5);
                self.request_open(true);
            }
        }
    }

    fn on_device_opened(&mut self, res: Result<DeviceInfo, String>, auto: bool) {
        let old_rate = self.device.as_ref().map(|d| d.sample_rate);
        match res {
            Ok(info) => {
                if auto {
                    star_core::log::write(&format!("Sortie audio rétablie : {}", info.name));
                    if self.device_lost {
                        self.status = Some(format!(
                            "{} : {}",
                            tr("Sortie audio rétablie", "Audio output restored"),
                            info.name
                        ));
                    }
                }
                self.device = Some(info);
                self.device_error = None;
                self.device_lost = false;
                self.heartbeat = (
                    self.engine
                        .telemetry
                        .callbacks
                        .load(std::sync::atomic::Ordering::Relaxed),
                    Instant::now(),
                );
            }
            Err(e) => {
                if auto {
                    // Le périphérique n'est pas revenu : on garde l'état et on réessaie plus tard.
                    if self.device_lost {
                        self.device_error = Some(format!(
                            "{} ({e})",
                            tr(
                                "Sortie audio perdue, reconnexion…",
                                "Audio output lost, reconnecting…"
                            )
                        ));
                    }
                    return;
                }
                star_core::log::warn(&format!("Ouverture de la sortie audio impossible : {e}"));
                self.device = None;
                self.device_lost = false;
                self.device_error = Some(e);
            }
        }
        // Nouveau mixeur : plus aucun son ne joue, l'état de lecture repart de zéro.
        self.reset_playback();
        if old_rate != Some(self.rate()) {
            self.cache.clear();
            self.loading.clear();
        }
        self.apply_mixer_params_and_plugins();
        self.preload_jingles();
    }

    /// Pendant une (ré)ouverture de la sortie, garde le lancement pour plus tard : un GO n'est
    /// ni perdu ni sauté. Vrai si le lancement est gardé.
    pub(super) fn defer(&mut self, d: Deferred) -> bool {
        if self.opening.is_none() {
            return false;
        }
        if !self.deferred.contains(&d) {
            self.deferred.push(d);
        }
        true
    }

    fn run_deferred(&mut self) {
        for d in std::mem::take(&mut self.deferred) {
            match d {
                Deferred::Jingle(m, s, from) => self.play_jingle_from(m, s, from),
                Deferred::Cue(m, i, from) => self.start_cue_from(m, i, from),
                Deferred::Playlist(m, index) => self.playlist_play(m, index),
            }
        }
    }

    /// Le mixeur a été recréé : playlists et cues ne jouent plus.
    fn reset_playback(&mut self) {
        self.pending_play.clear();
        for m in 0..MAX_MODULES {
            self.reset_go_voices(m);
            let rt = &mut self.playlists[m];
            rt.generation += 1;
            rt.playing = false;
            rt.paused = false;
            rt.loading = false;
            rt.queued = None;
            rt.voice = None;
            rt.duration = None;
        }
    }

    pub fn set_audio_settings(&mut self, settings: AudioSettings) {
        self.project.audio = settings;
        self.mark_prefs_dirty();
        self.open_device();
    }

    pub(super) fn apply_mixer_params(&self) {
        for (m, cfg) in self.project.modules.iter().enumerate() {
            self.engine.send(Command::SetModuleGain {
                module: m,
                gain: db_to_gain(cfg.volume_db),
            });
            self.engine.send(Command::SetModuleOutput {
                module: m,
                pair: cfg.output_pair,
            });
            self.engine.send(Command::SetModuleEq {
                module: m,
                eq: cfg.eq.coeffs(self.rate()),
            });
        }
    }

    /// Réglages du mixeur, plus les hôtes de plugins à rebrancher sur le nouveau mixeur.
    fn apply_mixer_params_and_plugins(&mut self) {
        self.apply_mixer_params();
        self.reattach_plugins();
    }

    pub(super) fn preload_jingles(&mut self) {
        let paths: Vec<PathBuf> = self
            .project
            .modules
            .iter()
            .flat_map(|m| {
                m.jingles
                    .iter()
                    .flatten()
                    .map(|j| j.path.clone())
                    .chain(m.cues.iter().map(|c| c.path.clone()))
            })
            .collect();
        for p in paths {
            self.request_jingle_load(&p);
        }
    }

    /// Son attendu tout de suite : il passe devant les préchargements (même s'il y est déjà).
    pub(super) fn request_urgent_load(&mut self, path: &Path) {
        if self.cache.contains_key(path) || self.urgent_sent.contains(path) {
            return;
        }
        self.urgent_sent.insert(path.to_path_buf());
        self.loading.insert(path.to_path_buf());
        self.load_errors.remove(path);
        let _ = self.urgent.send(LoadJob {
            path: path.to_path_buf(),
            rate: self.rate(),
            kind: LoadKind::Jingle,
            analyze: false,
        });
    }

    pub(super) fn request_jingle_load(&mut self, path: &Path) {
        if self.cache.contains_key(path) {
            return;
        }
        self.reload(path);
    }

    /// Décode le son même s'il est déjà en mémoire : l'ancienne version reste jouable jusqu'à
    /// l'arrivée de la nouvelle, qui la remplace.
    fn reload(&mut self, path: &Path) {
        if self.loading.contains(path) {
            return;
        }
        self.loading.insert(path.to_path_buf());
        self.load_errors.remove(path);
        self.load_warnings.remove(path);
        let _ = self.jobs.send(LoadJob {
            path: path.to_path_buf(),
            rate: self.rate(),
            kind: LoadKind::Jingle,
            analyze: false,
        });
    }

    /// État du préchargement des jingles et des cues, et mémoire occupée par les sons décodés.
    pub fn memory_status(&self) -> MemoryStatus {
        let mut paths: Vec<&Path> = self
            .project
            .modules
            .iter()
            .take(self.project.module_count)
            .flat_map(|m| {
                m.jingles
                    .iter()
                    .flatten()
                    .map(|j| j.path.as_path())
                    .chain(m.cues.iter().map(|c| c.path.as_path()))
            })
            .collect();
        paths.sort();
        paths.dedup();
        let mut st = MemoryStatus {
            total: paths.len(),
            ..Default::default()
        };
        let name = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        for p in paths {
            if self.cache.contains_key(p) {
                st.ready += 1;
                if let Some(w) = self.load_warnings.get(p) {
                    st.warnings.push(format!("{} : {w}", name(p)));
                }
            } else if self.load_errors.contains_key(p) {
                st.failed.push(name(p));
            }
        }
        let size = |b: &AudioBuffer| b.memory_bytes();
        st.bytes = self.cache.values().map(|b| size(b)).sum::<usize>()
            + self
                .playlists
                .iter()
                .filter_map(|rt| rt.armed.as_ref())
                .map(|(_, _, b)| size(b))
                .sum::<usize>();
        let limit = self.project.preferences.memory_warn_mb as usize * 1_000_000;
        st.over_limit = limit > 0 && st.bytes > limit;
        st
    }

    pub fn is_loading(&self, path: &Path) -> bool {
        self.loading.contains(path)
    }

    pub fn buffer_of(&self, path: &Path) -> Option<Arc<AudioBuffer>> {
        self.cache.get(path).cloned()
    }

    pub fn duration_of(&self, path: &Path) -> Option<f64> {
        self.cache.get(path).map(|b| b.duration_secs())
    }

    /// À appeler à chaque image : résultats de chargement, événements du mixeur, sauvegarde.
    pub fn poll(&mut self) {
        while let Ok(done) = self.done.try_recv() {
            self.on_loaded(done);
        }
        while let Ok(done) = self.analysis_done.try_recv() {
            self.on_analyzed(done.path, done.result);
        }
        if self.cache_dirty && self.last_cache_save.elapsed() > Duration::from_secs(3) {
            self.save_loudness_cache();
        }
        while let Ok(ev) = self.engine.events.try_recv() {
            self.on_event(ev);
        }
        self.poll_device();
        let dropped = self.engine.take_dropped();
        if dropped > 0 {
            let msg = format!(
                "{dropped} {}",
                tr(
                    "commande(s) audio perdue(s) : la sortie audio ne répond pas",
                    "audio command(s) lost: the audio output is not responding"
                )
            );
            star_core::log::write(&msg);
            self.status = Some(msg);
        }
        let late = crate::audio::stream::take_underrun_frames();
        if late > 0 {
            let msg = format!(
                "{} : {:.0} ms {}",
                tr("Lecture disque en retard", "Disk playback late"),
                late as f64 * 1000.0 / self.rate().max(1) as f64,
                tr(
                    "de silence (disque lent ou débranché ?)",
                    "of silence (slow or unplugged drive?)"
                )
            );
            star_core::log::write(&msg);
            self.status = Some(msg);
        }
        for m in 0..self.project.module_count {
            self.ensure_armed(m);
        }
        self.poll_plugins();
        self.poll_osc();
        self.poll_remote();
        self.update_keep_awake();
        if self.file_dates.is_none() && self.last_file_check.elapsed() > Duration::from_secs(5) {
            self.last_file_check = Instant::now();
            self.start_file_check();
        }
        if let Some(dates) = self.file_dates.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.file_dates = None;
            self.check_files(&dates);
        }
        if self.dirty && self.last_change.elapsed() > Duration::from_millis(800) {
            self.dirty = false;
            if let Some(p) = self.autosave.clone() {
                if let Err(e) = self.save_session(&p) {
                    let msg = format!(
                        "{} : {e}",
                        tr("Sauvegarde automatique impossible", "Autosave failed")
                    );
                    star_core::log::write(&msg);
                    self.status = Some(msg);
                }
            }
        }
    }

    /// Sons introuvables revenus (disque rebranché) ou fichiers illisibles remplacés : nouvel
    /// essai. Sons modifiés sur le disque : relus. Un son en train de jouer garde sa version.
    /// Sons retirés ou remplacés dans les modules : leur mémoire est libérée (un son en train
    /// de jouer garde sa copie dans le mixeur jusqu'à la fin).
    /// Relève en tâche de fond la date des sons en mémoire et des sons illisibles.
    /// Tous les médias des modules sont relevés aussi, pour signaler ceux qui manquent.
    fn start_file_check(&mut self) {
        let mut paths: Vec<PathBuf> = self
            .cache
            .keys()
            .chain(self.load_errors.keys())
            .cloned()
            .collect();
        paths.extend(
            self.project
                .modules
                .iter()
                .take(self.project.module_count)
                .flat_map(|m| {
                    m.jingles
                        .iter()
                        .flatten()
                        .map(|j| j.path.clone())
                        .chain(m.cues.iter().map(|c| c.path.clone()))
                        .chain(m.playlist.tracks.iter().cloned())
                }),
        );
        paths.sort();
        paths.dedup();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("dates-fichiers".into())
            .spawn(move || {
                let _ = tx.send(
                    paths
                        .into_iter()
                        .map(|p| {
                            let date = modified(&p);
                            (p, date)
                        })
                        .collect(),
                );
            });
        if spawned.is_ok() {
            self.file_dates = Some(rx);
        }
    }

    fn check_files(&mut self, dates: &HashMap<PathBuf, Option<SystemTime>>) {
        self.missing = dates
            .iter()
            .filter(|(_, d)| d.is_none())
            .map(|(p, _)| p.clone())
            .collect();
        // Date relevée en tâche de fond ; un son arrivé depuis attend le relevé suivant.
        let modified = |p: &Path| dates.get(p).copied().flatten();
        let known = |p: &Path| dates.contains_key(p);
        let used: std::collections::HashSet<&Path> = self
            .project
            .modules
            .iter()
            .take(self.project.module_count)
            .flat_map(|m| {
                m.jingles
                    .iter()
                    .flatten()
                    .map(|j| j.path.as_path())
                    .chain(m.cues.iter().map(|c| c.path.as_path()))
            })
            .collect();
        self.cache.retain(|p, _| used.contains(p.as_path()));
        let back: Vec<PathBuf> = self
            .load_errors
            .keys()
            .filter(|p| known(p) && self.stamps.get(*p).is_none_or(|old| *old != modified(p)))
            .cloned()
            .collect();
        for p in back {
            self.load_errors.remove(&p);
            self.stamps.remove(&p);
            self.request_jingle_load(&p);
        }
        let changed: Vec<PathBuf> = self
            .cache
            .keys()
            .filter(|p| known(p) && self.stamps.get(*p).is_some_and(|old| *old != modified(p)))
            .cloned()
            .collect();
        for p in changed {
            // L'ancienne version reste en mémoire pendant le décodage : un jingle lancé à ce
            // moment part tout de suite (synchronisation Dropbox, NAS pendant le spectacle).
            star_core::log::write(&format!("Fichier modifié, relu : {}", p.display()));
            self.stamps.remove(&p);
            self.reload(&p);
        }
        self.update_stream_pins();
    }

    /// Sons lus depuis le disque : leurs points d'entrée et débuts de boucle restent prêts en
    /// mémoire, pour un départ instantané (le début du fichier l'est toujours).
    pub(super) fn update_stream_pins(&self) {
        let mut pins: HashMap<&Path, Vec<usize>> = HashMap::new();
        for m in self.project.modules.iter().take(self.project.module_count) {
            let sounds = m
                .jingles
                .iter()
                .flatten()
                .map(|j| (j.path.as_path(), &j.sound))
                .chain(m.cues.iter().map(|c| (c.path.as_path(), &c.sound)));
            for (path, sound) in sounds {
                if let Some(buf) = self.cache.get(path).filter(|b| b.stream.is_some()) {
                    let region = sound_region(sound, buf);
                    let p = pins.entry(path).or_default();
                    p.push(region.start);
                    p.extend(region.looping.map(|(ls, _)| ls));
                }
            }
        }
        for (path, p) in pins {
            if let Some(buf) = self.cache.get(path) {
                buf.set_pins(p);
            }
        }
    }

    /// Cherche les sons introuvables dans `folder` et ses sous-dossiers, par nom de fichier.
    pub fn relocate_files(&mut self, folder: &Path) {
        let fixed = self.project.relocate(folder);
        let left = self.project.missing_files().len();
        self.status = Some(format!(
            "{fixed} {} ; {left} {}",
            tr("fichier(s) retrouvé(s)", "file(s) found"),
            tr("encore introuvable(s)", "still missing")
        ));
        if fixed > 0 {
            self.load_errors.clear();
            self.mark_dirty();
            self.preload_jingles();
            self.analyze_playlists();
        }
    }

    fn on_loaded(&mut self, done: LoadDone) {
        if let Some(l) = done.loudness {
            self.on_analyzed(done.path.clone(), Ok(l));
        }
        if let Some(w) = &done.warning {
            star_core::log::write(&format!("{} : {w}", done.path.display()));
        }
        if done.rate != self.rate() {
            // Périphérique changé entre-temps : on relance au bon taux.
            if let LoadKind::Jingle = done.kind {
                self.loading.remove(&done.path);
                self.request_jingle_load(&done.path);
            } else if let LoadKind::Playlist {
                module,
                index,
                generation,
                start,
            } = done.kind
            {
                if generation == self.playlists[module].generation {
                    self.load_track(module, index, start);
                }
            } else if let LoadKind::Arm { module } = done.kind {
                // Le prochain passage de `poll` relance le préchargement au bon taux.
                self.playlists[module].arming = None;
            }
            return;
        }
        match done.kind {
            LoadKind::Jingle => {
                self.loading.remove(&done.path);
                self.urgent_sent.remove(&done.path);
                match done.result {
                    Ok(buf) => {
                        // Un son long est lu depuis le disque ; il ne reste entier en mémoire que si
                        // le fichier temporaire n'a pas pu être créé.
                        let long = buf.stream.is_none() && buf.duration_secs() > LONG_SOUND_SECS;
                        let warning = done.warning.clone().or_else(|| {
                            long.then(|| {
                                format!(
                                    "{} ({:.0} min) : {}",
                                    tr("son très long", "very long sound"),
                                    buf.duration_secs() / 60.0,
                                    tr(
                                        "tout le son reste en mémoire, préférez un module Playlist",
                                        "the whole sound stays in memory, prefer a Playlist module"
                                    )
                                )
                            })
                        });
                        match warning {
                            Some(w) => self.load_warnings.insert(done.path.clone(), w),
                            None => self.load_warnings.remove(&done.path),
                        };
                        self.stamps.insert(done.path.clone(), modified(&done.path));
                        self.cache.insert(done.path.clone(), buf);
                        self.update_stream_pins();
                        self.replan_all_follows();
                        self.start_pending_cues(&done.path, true);
                        let pending: Vec<_> = self.pending_play.drain().collect();
                        for ((m, s), from) in pending {
                            if self
                                .jingle(m, s)
                                .map(|j| j.path == done.path)
                                .unwrap_or(false)
                            {
                                self.play_jingle_from(m, s, from);
                            } else {
                                self.pending_play.insert((m, s), from);
                            }
                        }
                    }
                    Err(e) => {
                        // Gardé pour ne réessayer que si le fichier apparaît ou change.
                        self.stamps.insert(done.path.clone(), modified(&done.path));
                        self.start_pending_cues(&done.path, false);
                        self.pending_play.retain(|&(m, s), _| {
                            self.project.modules[m].jingles[s]
                                .as_ref()
                                .map(|j| j.path != done.path)
                                .unwrap_or(true)
                        });
                        self.load_errors.insert(done.path, e);
                    }
                }
            }
            LoadKind::Arm { module } => {
                let rt = &mut self.playlists[module];
                if rt.arming.as_ref() != Some(&done.path) {
                    return;
                }
                rt.arming = None;
                if let Ok(buf) = done.result {
                    rt.armed = Some((done.path, done.rate, buf));
                }
            }
            LoadKind::Playlist {
                module,
                index,
                generation,
                start,
            } => {
                let rt = &mut self.playlists[module];
                if generation != rt.generation {
                    return;
                }
                rt.loading = false;
                let buf = match done.result {
                    Ok(b) => {
                        rt.failures = 0;
                        b
                    }
                    Err(e) => {
                        let msg = format!(
                            "{} : {} ({e})",
                            tr("Lecture impossible", "Cannot play"),
                            done.path.file_name().unwrap_or_default().to_string_lossy()
                        );
                        star_core::log::write(&msg);
                        self.status = Some(msg);
                        let rt = &mut self.playlists[module];
                        rt.failures += 1;
                        // Tout un tour de liste sans morceau lisible (clé USB retirée…) : on
                        // s'arrête au lieu de réessayer sans fin.
                        if rt.failures >= self.project.modules[module].playlist.tracks.len().max(1)
                        {
                            rt.failures = 0;
                            if rt.voice.is_none() {
                                rt.playing = false;
                            }
                            self.status = Some(format!(
                                "{} {} : {}",
                                tr("Playlist du module", "Playlist of module"),
                                module + 1,
                                tr(
                                    "aucun morceau lisible, lecture arrêtée",
                                    "no readable track, playback stopped"
                                )
                            ));
                            return;
                        }
                        // On saute le morceau illisible.
                        if let Some(next) = self.next_index(module, index) {
                            self.load_track(
                                module,
                                next,
                                start || self.playlists[module].voice.is_none(),
                            );
                        } else if self.playlists[module].voice.is_none() {
                            self.playlists[module].playing = false;
                        }
                        return;
                    }
                };
                if !rt.playing {
                    return;
                }
                if start || self.playlists[module].voice.is_none() {
                    self.start_track_now(module, index, buf);
                } else {
                    let gain = self.track_gain(module, index).linear();
                    let looping = self.track_loops(module, index);
                    let id = self.voice_id();
                    let rt = &mut self.playlists[module];
                    rt.queued = Some((index, id));
                    let current_secs = rt.duration;
                    let pl = &self.project.modules[module].playlist;
                    let crossfade = match pl.transition {
                        Transition::Gapless => 0,
                        Transition::Crossfade => {
                            // Le fondu ne dépasse jamais la durée du morceau qui finit ni celle du
                            // suivant : sinon plusieurs morceaux courts se chevauchent.
                            let mut secs = pl.crossfade_secs.max(0.0) as f64;
                            secs = secs.min(buf.duration_secs());
                            if let Some(d) = current_secs {
                                secs = secs.min(d.max(0.0));
                            }
                            (secs * buf.sample_rate as f64) as usize
                        }
                    };
                    let next = Queued {
                        buffer: buf,
                        gain,
                        id,
                        crossfade,
                        looping,
                    };
                    self.engine.send(Command::QueueNext {
                        module,
                        next: Some(next),
                    });
                }
            }
        }
    }

    pub(super) fn on_event(&mut self, ev: Event) {
        match ev {
            Event::Ended {
                module, slot, id, ..
            } if is_playlist_slot(slot) => {
                let rt = &mut self.playlists[module];
                if rt.voice != Some(id) {
                    return;
                }
                rt.voice = None;
                rt.paused = false;
                // Si le suivant est encore en chargement, il démarrera à son arrivée.
                if !rt.loading {
                    // Fin naturelle de la liste : le prochain GO la reprend au début
                    // (après un Stop, il relance le morceau arrêté).
                    if rt.playing {
                        rt.current = Some(0);
                    }
                    rt.playing = false;
                    rt.duration = None;
                }
            }
            Event::Ended {
                module,
                slot,
                id,
                follow,
            } => self.on_cue_ended(module, slot, id, follow),
            Event::Advanced { module, id, slot } => {
                let rt = &mut self.playlists[module];
                if let Some((index, qid)) = rt.queued.take() {
                    if qid == id {
                        rt.current = Some(index);
                        rt.voice = Some(id);
                        rt.slot = slot;
                        rt.played.insert(index);
                        rt.remember(index);
                        rt.duration = None;
                        self.preload_next(module);
                    }
                }
            }
        }
    }
}
