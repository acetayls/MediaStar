//! Contrôleur : contenu des playlists (dossier, ajout, retrait, ordre des morceaux).

use std::path::PathBuf;

use crate::audio::mixer::Command;

use super::{collect_audio, cues, Analysis, Controller};

impl Controller {
    // ------------------------------------------------------------- playlist

    pub fn set_playlist_folder(&mut self, m: usize, folder: PathBuf) {
        self.stop_module(m);
        let pl = &mut self.project.modules[m].playlist;
        pl.folder = Some(folder);
        pl.rescan();
        self.playlists[m].current = None;
        self.mark_dirty();
        self.analyze_playlist(m);
    }

    /// Ajoute des fichiers à la playlist ; un dossier ajoute ses fichiers audio (sous-dossiers compris).
    /// La liste devient une liste libre, sans dossier de référence.
    pub fn add_playlist_files(&mut self, m: usize, paths: Vec<PathBuf>) {
        let mut added = Vec::new();
        for p in paths {
            if p.is_dir() {
                collect_audio(&p, &mut added);
            } else if crate::audio::decode::is_playable_audio(&p) {
                added.push(p);
            }
        }
        let pl = &mut self.project.modules[m].playlist;
        pl.folder = None;
        for p in added {
            if !pl.tracks.contains(&p) {
                pl.tracks.push(p);
            }
        }
        self.mark_dirty();
        self.analyze_playlist(m);
        // Le dernier morceau a peut-être maintenant un suivant.
        self.requeue(m);
    }

    /// La liste a changé pendant la lecture : le morceau en file (et un chargement en cours)
    /// est recalculé d'après la nouvelle liste, au lieu de garder un index périmé.
    fn requeue(&mut self, m: usize) {
        let rt = &mut self.playlists[m];
        if !rt.playing {
            return;
        }
        rt.generation += 1;
        rt.queued = None;
        rt.loading = false;
        self.engine.send(Command::QueueNext {
            module: m,
            next: None,
        });
        if self.playlists[m].voice.is_some() {
            self.preload_next(m);
        } else if let Some(c) = self.playlists[m].current {
            // Le morceau de départ était encore en chargement.
            self.load_track(m, c, true);
        }
    }

    /// Recale le morceau en cours d'après son chemin après un changement de la liste.
    pub(super) fn relocate_current(&mut self, m: usize, current: Option<PathBuf>) {
        let tracks = &self.project.modules[m].playlist.tracks;
        let rt = &mut self.playlists[m];
        rt.current = current.and_then(|p| tracks.iter().position(|t| *t == p));
        rt.played.clear();
        rt.history.clear();
    }

    pub fn remove_track(&mut self, m: usize, index: usize) {
        let rt = &self.playlists[m];
        if rt.playing && rt.current == Some(index) {
            self.playlist_stop(m);
        }
        let pl = &mut self.project.modules[m].playlist;
        if index < pl.tracks.len() {
            pl.tracks.remove(index);
            pl.folder = None;
            let rt = &mut self.playlists[m];
            rt.current = rt.current.and_then(|c| match c.cmp(&index) {
                std::cmp::Ordering::Less => Some(c),
                std::cmp::Ordering::Equal => None,
                std::cmp::Ordering::Greater => Some(c - 1),
            });
            rt.played.clear();
            rt.history.clear();
            self.mark_dirty();
            self.requeue(m);
        }
    }

    /// Déplace le morceau `from` avant la place `to` (0 à la longueur de la liste : à la fin).
    /// Le morceau en cours continue ; le suivant est recalculé d'après le nouvel ordre. Une liste
    /// tirée d'un dossier devient une liste libre, comme après un retrait.
    pub fn move_track(&mut self, m: usize, from: usize, to: usize) {
        let pl = &mut self.project.modules[m].playlist;
        let len = pl.tracks.len();
        if from >= len || to > len || to == from || to == from + 1 {
            return;
        }
        let track = pl.tracks.remove(from);
        pl.tracks.insert(if to > from { to - 1 } else { to }, track);
        pl.folder = None;
        let rt = &mut self.playlists[m];
        rt.current = rt.current.map(|c| cues::moved_index(c, from, to));
        rt.played.clear();
        rt.history.clear();
        self.mark_dirty();
        self.requeue(m);
    }

    pub fn clear_playlist(&mut self, m: usize) {
        self.stop_module(m);
        let pl = &mut self.project.modules[m].playlist;
        pl.tracks.clear();
        pl.folder = None;
        self.playlists[m].current = None;
        self.mark_dirty();
    }

    pub fn rescan_playlist(&mut self, m: usize) {
        // Les fichiers ont pu changer : on revérifie les mesures (le cache disque reste valable
        // pour ceux qui n'ont pas bougé).
        for p in &self.project.modules[m].playlist.tracks {
            if !matches!(self.analysis.get(p), Some(Analysis::Pending)) {
                self.analysis.remove(p);
            }
        }
        let current = self.playlists[m]
            .current
            .and_then(|c| self.project.modules[m].playlist.tracks.get(c).cloned());
        self.project.modules[m].playlist.rescan();
        self.relocate_current(m, current);
        self.mark_dirty();
        self.analyze_playlist(m);
        self.requeue(m);
    }

    /// Modifie les options de lecture de la playlist (enchaînement, boucle, aléatoire, transition).
    pub fn update_playlist(
        &mut self,
        m: usize,
        f: impl FnOnce(&mut crate::project::PlaylistConfig),
    ) {
        let pl = &mut self.project.modules[m].playlist;
        let old_norm = pl.normalize.clone();
        f(pl);
        let norm_changed = pl.normalize != old_norm;
        self.mark_dirty();
        if norm_changed {
            self.analyze_playlist(m);
            // Le morceau en cours prend tout de suite son nouveau gain (lissé par le mixeur).
            let rt = &self.playlists[m];
            if let (Some(cur), Some(_)) = (rt.current, rt.voice) {
                let gain = self.track_gain(m, cur).linear();
                self.engine.send(Command::SetSlotGain {
                    module: m,
                    slot: rt.slot,
                    gain,
                });
            }
        }
        // Recalcule le morceau en file selon les nouvelles options.
        let rt = &mut self.playlists[m];
        if rt.playing && rt.voice.is_some() {
            rt.generation += 1;
            rt.queued = None;
            rt.loading = false;
            self.engine.send(Command::QueueNext {
                module: m,
                next: None,
            });
            self.preload_next(m);
        }
    }
}
