//! Contrôleur : lecture des playlists (ordre, préchargement, GO, pause, pas, position).

use std::sync::Arc;

use crate::audio::buffer::AudioBuffer;
use crate::audio::mixer::{Command, Region, PLAYLIST_SLOTS};
use crate::project::ModuleMode;
use star_core::eq::EqCoeffs;

use super::{Analysis, Controller, Deferred, LoadJob, LoadKind};

impl Controller {
    fn random(&mut self) -> u64 {
        // xorshift64 : suffisant pour mélanger une playlist.
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    pub(super) fn next_index(&mut self, m: usize, index: usize) -> Option<usize> {
        let pl = &self.project.modules[m].playlist;
        if pl.tracks.is_empty() {
            return None;
        }
        let (len, looping) = (pl.tracks.len(), pl.looping);
        if pl.shuffle {
            let rt = &mut self.playlists[m];
            if rt.played.len() >= len {
                if !looping {
                    return None;
                }
                rt.played.clear();
            }
            let left: Vec<usize> = (0..len)
                .filter(|i| !rt.played.contains(i) && (len == 1 || *i != index))
                .collect();
            if left.is_empty() {
                return looping.then_some(index);
            }
            let r = self.random() as usize % left.len();
            return Some(left[r]);
        }
        if index + 1 < len {
            Some(index + 1)
        } else if looping {
            Some(0)
        } else {
            None
        }
    }

    pub(super) fn load_track(&mut self, m: usize, index: usize, start: bool) {
        let Some(path) = self.project.modules[m].playlist.tracks.get(index).cloned() else {
            return;
        };
        let analyze = self.project.modules[m].playlist.normalize.enabled
            && !matches!(
                self.analysis.get(&path),
                Some(Analysis::Done(_) | Analysis::Failed(_))
            );
        let rt = &mut self.playlists[m];
        rt.loading = true;
        let kind = LoadKind::Playlist {
            module: m,
            index,
            generation: rt.generation,
            start,
        };
        // Un départ attendu passe devant les préchargements ; le suivant en file, non.
        let queue = if start { &self.urgent } else { &self.jobs };
        let _ = queue.send(LoadJob {
            path,
            rate: self.rate(),
            kind,
            analyze,
        });
    }

    /// Lance tout de suite un morceau déjà décodé, puis précharge le suivant.
    pub(super) fn start_track_now(&mut self, module: usize, index: usize, buf: Arc<AudioBuffer>) {
        let gain = self.track_gain(module, index).linear();
        let looping = self.track_loops(module, index);
        let id = self.voice_id();
        let rt = &mut self.playlists[module];
        rt.loading = false;
        rt.current = Some(index);
        rt.voice = Some(id);
        rt.played.insert(index);
        rt.remember(index);
        rt.duration = Some(buf.duration_secs());
        let mut region = Region::full(&buf);
        region.looping = looping.then_some((0, buf.frames));
        let slot = rt.slot;
        self.engine.send(Command::Play {
            module,
            slot,
            id,
            buffer: buf,
            gain,
            region,
            eq: EqCoeffs::flat(),
        });
        self.preload_next(module);
    }

    /// À l'arrêt, garde décodé en mémoire le morceau que lancera le prochain GO :
    /// le départ ne dépend plus du décodage (une demi-seconde ou plus pour un long MP3).
    pub(super) fn ensure_armed(&mut self, m: usize) {
        let rate = self.rate();
        let pl = &self.project.modules[m].playlist;
        let rt = &self.playlists[m];
        if self.project.modules[m].mode != ModuleMode::Playlist || rt.playing || rt.loading {
            return;
        }
        let Some(path) = pl.tracks.get(rt.current.unwrap_or(0)).cloned() else {
            self.playlists[m].armed = None;
            return;
        };
        if rt
            .armed
            .as_ref()
            .is_some_and(|(p, r, _)| *p == path && *r == rate)
            || rt.arming.as_ref() == Some(&path)
        {
            return;
        }
        let analyze = pl.normalize.enabled
            && !matches!(
                self.analysis.get(&path),
                Some(Analysis::Done(_) | Analysis::Failed(_))
            );
        let rt = &mut self.playlists[m];
        // On libère tout de suite l'ancien son préchargé.
        rt.armed = None;
        rt.arming = Some(path.clone());
        let _ = self.urgent.send(LoadJob {
            path,
            rate,
            kind: LoadKind::Arm { module: m },
            analyze,
        });
    }

    pub(super) fn preload_next(&mut self, m: usize) {
        if let Some(cur) = self.playlists[m].current {
            // Morceau en boucle : rien à enchaîner tant qu'il tourne.
            if self.track_loops(m, cur) {
                return;
            }
            if let Some(next) = self.next_index(m, cur) {
                self.load_track(m, next, false);
            }
        }
    }

    /// Le morceau `index` de la playlist est-il lu en boucle ?
    pub fn track_loops(&self, m: usize, index: usize) -> bool {
        let pl = &self.project.modules[m].playlist;
        pl.tracks.get(index).is_some_and(|p| pl.looped.contains(p))
    }

    /// Lecture en boucle d'un morceau, comme le bouton boucle d'un cue de CueStar. Pendant la
    /// lecture, il est pris en compte tout de suite : cochée, le morceau en cours se répète ;
    /// décochée, il va jusqu'au bout puis la playlist enchaîne comme d'habitude.
    pub fn set_track_looping(&mut self, m: usize, index: usize, on: bool) {
        let pl = &mut self.project.modules[m].playlist;
        let Some(path) = pl.tracks.get(index).cloned() else {
            return;
        };
        let changed = if on {
            pl.looped.insert(path.clone())
        } else {
            pl.looped.remove(&path)
        };
        if !changed {
            return;
        }
        self.mark_dirty();
        let rt = &self.playlists[m];
        if !rt.playing || rt.voice.is_none() {
            return;
        }
        let tracks = &self.project.modules[m].playlist.tracks;
        if rt.current.and_then(|c| tracks.get(c)) == Some(&path) {
            // Bornes ramenées à la longueur du fichier par le mixeur.
            let region = Region {
                start: 0,
                end: usize::MAX,
                looping: on.then_some((0, usize::MAX)),
                fade_in: 0,
                fade_out: 0,
            };
            self.engine.send(Command::SetRegion {
                module: m,
                slot: rt.slot,
                region,
            });
        }
        // File recalculée : rien après un morceau qui boucle, sinon le suivant habituel.
        let rt = &mut self.playlists[m];
        rt.generation += 1;
        rt.queued = None;
        rt.loading = false;
        self.engine.send(Command::QueueNext {
            module: m,
            next: None,
        });
        self.preload_next(m);
    }

    pub fn playlist_play(&mut self, m: usize, index: usize) {
        if index >= self.project.modules[m].playlist.tracks.len()
            || self.defer(Deferred::Playlist(m, index))
        {
            return;
        }
        let rt = &mut self.playlists[m];
        rt.generation += 1;
        if !rt.playing {
            rt.played.clear();
        }
        rt.playing = true;
        rt.paused = false;
        rt.queued = None;
        rt.current = Some(index);
        rt.duration = None;
        self.engine.send(Command::QueueNext {
            module: m,
            next: None,
        });
        // Morceau préchargé : départ immédiat, sans attendre le décodage.
        let rate = self.rate();
        let path = self.project.modules[m].playlist.tracks.get(index);
        let armed = self.playlists[m]
            .armed
            .take_if(|(p, r, _)| Some(&*p) == path && *r == rate);
        match armed {
            Some((_, _, buf)) => self.start_track_now(m, index, buf),
            None => {
                self.playlists[m].armed = None;
                self.load_track(m, index, true);
            }
        }
    }

    /// Lecture : reprend après une pause, sinon lance le morceau sélectionné, ou le premier.
    pub fn playlist_go(&mut self, m: usize) {
        if self.playlists[m].paused {
            self.playlist_set_paused(m, false);
            return;
        }
        let idx = self.playlists[m].current.unwrap_or(0);
        self.playlist_play(m, idx);
    }

    /// Pause ou reprise de la playlist en cours (les deux voix d'un fondu enchaîné comprises).
    pub fn playlist_set_paused(&mut self, m: usize, paused: bool) {
        let rt = &mut self.playlists[m];
        if paused == rt.paused || (paused && (!rt.playing || rt.voice.is_none())) {
            return;
        }
        rt.paused = paused;
        for slot in PLAYLIST_SLOTS {
            self.engine.send(Command::SetPaused {
                module: m,
                slot,
                paused,
            });
        }
    }

    pub fn playlist_toggle_pause(&mut self, m: usize) {
        let paused = self.playlists[m].paused;
        self.playlist_set_paused(m, !paused);
    }

    pub fn playlist_stop(&mut self, m: usize) {
        for slot in PLAYLIST_SLOTS {
            self.engine.send(Command::Stop { module: m, slot });
        }
        self.engine.send(Command::QueueNext {
            module: m,
            next: None,
        });
        let rt = &mut self.playlists[m];
        rt.generation += 1;
        rt.playing = false;
        rt.paused = false;
        rt.loading = false;
        rt.queued = None;
    }

    pub fn playlist_step(&mut self, m: usize, delta: isize) {
        let len = self.project.modules[m].playlist.tracks.len();
        if len == 0 {
            return;
        }
        let cur = self.playlists[m].current.unwrap_or(0);
        let idx = if self.project.modules[m].playlist.shuffle {
            self.shuffle_step(m, cur, delta)
        } else {
            (cur as isize + delta).rem_euclid(len as isize) as usize
        };
        if self.playlists[m].playing {
            self.playlist_play(m, idx);
        } else {
            self.playlists[m].current = Some(idx);
        }
    }

    /// Suivant ou précédent en lecture aléatoire : « suivant » prend le morceau déjà tiré
    /// au sort (celui que la fin du morceau aurait lancé), « précédent » revient sur l'historique.
    fn shuffle_step(&mut self, m: usize, cur: usize, delta: isize) -> usize {
        let rt = &mut self.playlists[m];
        if delta < 0 {
            if rt.history.last() == Some(&cur) {
                rt.history.pop();
            }
            return rt.history.pop().unwrap_or(cur);
        }
        if let Some((index, _)) = rt.queued.filter(|_| rt.playing) {
            return index;
        }
        // Fin d'un tour sans boucle : on repart sur un nouveau tirage plutôt que de rester bloqué.
        self.next_index(m, cur).unwrap_or_else(|| {
            self.playlists[m].played.clear();
            self.next_index(m, cur).unwrap_or(cur)
        })
    }

    pub fn select_track(&mut self, m: usize, index: usize) {
        if !self.playlists[m].playing {
            self.playlists[m].current = Some(index);
        }
    }

    pub fn playlist_position(&self, m: usize) -> Option<(u64, u64)> {
        let rt = &self.playlists[m];
        rt.voice
            .and_then(|_| self.engine.telemetry.position(m, rt.slot))
    }

    /// Déplace la lecture du morceau en cours à `fraction` (0..1) de sa durée, avec un micro-fondu.
    pub fn playlist_seek(&mut self, m: usize, fraction: f64) {
        if let Some((_, len)) = self.playlist_position(m) {
            let frame = (fraction.clamp(0.0, 1.0) * len as f64) as usize;
            self.engine.send(Command::Seek {
                module: m,
                slot: self.playlists[m].slot,
                frame,
            });
        }
    }

    /// Déplace la lecture d'un jingle en cours à l'image `frame`, avec un micro-fondu.
    /// Déplace la lecture du jingle ; à l'arrêt, le lance depuis cette image.
    pub fn jingle_seek(&mut self, m: usize, s: usize, frame: usize) {
        if self.is_jingle_playing(m, s) {
            self.engine.send(Command::Seek {
                module: m,
                slot: s,
                frame,
            });
        } else {
            self.pending_play.remove(&(m, s));
            self.play_jingle_from(m, s, Some(frame));
        }
    }
}
