//! Contrôleur : normalisation des playlists (mesure de sonie en tâche de fond, gain par morceau).

use std::path::PathBuf;
use std::time::Instant;

use crate::audio::loudness::Loudness;
use crate::audio::mixer::Command;
use crate::project::loudness_cache_path;
use star_core::i18n::tr;

use super::{Analysis, Controller, TrackGain};

impl Controller {
    // -------------------------------------------------------- normalisation

    /// Lance la mesure des morceaux de toutes les playlists dont la normalisation est active.
    pub(super) fn analyze_playlists(&mut self) {
        for m in 0..self.project.module_count {
            self.analyze_playlist(m);
        }
    }

    /// Mesure en arrière-plan les morceaux pas encore connus (cache disque d'abord).
    pub(super) fn analyze_playlist(&mut self, m: usize) {
        let pl = &self.project.modules[m].playlist;
        if !pl.normalize.enabled {
            return;
        }
        for path in pl.tracks.clone() {
            if self.analysis.contains_key(&path) {
                continue;
            }
            match self.loudness_cache.get(&path) {
                Some(l) => {
                    self.analysis.insert(path, Analysis::Done(l));
                }
                None => {
                    self.analysis.insert(path.clone(), Analysis::Pending);
                    let _ = self.analysis_jobs.send(path);
                }
            }
        }
    }

    pub(super) fn on_analyzed(&mut self, path: PathBuf, result: Result<Loudness, String>) {
        match result {
            Ok(l) => {
                self.loudness_cache.insert(&path, l);
                self.cache_dirty = true;
                self.analysis.insert(path, Analysis::Done(l));
            }
            // Une mesure déjà obtenue (au chargement du morceau) prime sur un échec.
            Err(e) => {
                if !matches!(self.analysis.get(&path), Some(Analysis::Done(_))) {
                    self.analysis.insert(path, Analysis::Failed(e));
                }
            }
        }
    }

    pub(super) fn save_loudness_cache(&mut self) {
        self.cache_dirty = false;
        self.last_cache_save = Instant::now();
        if let Some(p) = loudness_cache_path() {
            if let Err(e) = self.loudness_cache.save(&p) {
                self.status = Some(format!(
                    "{} : {e}",
                    tr(
                        "Cache des niveaux non enregistré",
                        "Loudness cache not saved"
                    )
                ));
            }
        }
    }

    /// Gain d'équilibrage du morceau `index` de la playlist du module `m`.
    pub fn track_gain(&self, m: usize, index: usize) -> TrackGain {
        let pl = &self.project.modules[m].playlist;
        let Some(path) = pl.tracks.get(index) else {
            return TrackGain::Off;
        };
        if let Some(db) = pl.manual_gains.get(path) {
            return TrackGain::Manual(*db);
        }
        if !pl.normalize.enabled {
            return TrackGain::Off;
        }
        match self.analysis.get(path) {
            None | Some(Analysis::Pending) => TrackGain::Pending,
            Some(Analysis::Failed(e)) => TrackGain::Failed(e.clone()),
            Some(Analysis::Done(l)) => match pl.normalize.gain_db(l) {
                Some((db, limited)) => TrackGain::Ready {
                    db,
                    limited,
                    loudness: *l,
                },
                None => TrackGain::Unmeasurable(*l),
            },
        }
    }

    /// Règle à la main le gain d'un morceau (`None` : retour au gain automatique).
    /// Le morceau en cours le prend tout de suite, lissé par le mixeur.
    pub fn set_track_gain(&mut self, m: usize, index: usize, db: Option<f32>) {
        let Some(path) = self.project.modules[m].playlist.tracks.get(index).cloned() else {
            return;
        };
        self.update_playlist(m, |pl| match db {
            Some(db) => {
                pl.manual_gains.insert(path, db);
            }
            None => {
                pl.manual_gains.remove(&path);
            }
        });
        let rt = &self.playlists[m];
        if let (Some(cur), Some(_)) = (rt.current, rt.voice) {
            if cur == index {
                let gain = self.track_gain(m, cur).linear();
                self.engine.send(Command::SetSlotGain {
                    module: m,
                    slot: rt.slot,
                    gain,
                });
            }
        }
    }

    /// Nombre de morceaux encore en cours de mesure dans la playlist du module `m`.
    pub fn pending_analyses(&self, m: usize) -> usize {
        let pl = &self.project.modules[m].playlist;
        if !pl.normalize.enabled {
            return 0;
        }
        pl.tracks
            .iter()
            .filter(|p| {
                !matches!(
                    self.analysis.get(*p),
                    Some(Analysis::Done(_) | Analysis::Failed(_))
                )
            })
            .count()
    }
}
