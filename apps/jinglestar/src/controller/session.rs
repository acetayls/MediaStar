//! Contrôleur : projet (ouvrir, nouveau, enregistrer, session et sauvegarde auto).

use std::path::{Path, PathBuf};

use crate::audio::mixer::PLAYLIST_SLOTS;
use crate::project::{ModuleMode, Project};
use star_core::i18n::{set_lang, tr};

use super::{machine_path, Controller, MachinePrefs};

impl Controller {
    // --------------------------------------------------------------- projet

    pub fn open_project(&mut self, path: PathBuf) {
        match Project::load_checked(&path) {
            Ok((mut p, repaired)) => {
                // Projet copié depuis un autre ordinateur : sons cherchés près du fichier projet.
                let moved = p.resolve_moved(&path);
                // Carte son et télécommandes restent celles de cette machine.
                p.audio = self.project.audio.clone();
                p.preferences = self.project.preferences.clone();
                self.recent_project = Some(path.clone());
                self.replace_project(p, Some(path));
                self.modified = false;
                let mut msg = tr("Projet ouvert", "Project opened").to_string();
                if moved > 0 {
                    msg += &format!(
                        " ({moved} {})",
                        tr(
                            "son(s) retrouvé(s) près du projet",
                            "sound(s) found next to the project"
                        )
                    );
                }
                if repaired {
                    self.alert = Some(tr(
                        "Le projet contenait des valeurs invalides : elles ont repris leur réglage par défaut.",
                        "The project contained invalid values: they were reset to their defaults.",
                    ).into());
                }
                self.status = Some(msg);
            }
            Err(e) => {
                self.status = Some(format!(
                    "{} : {e}",
                    tr("Ouverture impossible", "Cannot open")
                ))
            }
        }
    }

    /// Nouveau projet : un module Jingles et un module Playlist, vides. Les préférences
    /// (audio, télécommandes, langue…) sont celles de la machine et restent les mêmes.
    pub fn new_project(&mut self) {
        let p = self.blank_project();
        self.replace_project(p, None);
        self.modified = false;
        self.status = Some(tr("Nouveau projet", "New project").into());
    }

    fn blank_project(&self) -> Project {
        let mut p = Project {
            audio: self.project.audio.clone(),
            preferences: self.project.preferences.clone(),
            ..Project::default()
        };
        p.module_count = 2;
        p.modules[0].mode = ModuleMode::Jingle;
        p.modules[1].mode = ModuleMode::Playlist;
        p
    }

    /// Écran d'accueil : nom du dernier projet ouvert ou enregistré, et si la session restaurée a
    /// des modifications non enregistrées (fermeture sans enregistrer, arrêt brutal).
    pub fn startup_state(&self) -> (Option<String>, bool) {
        let load = |path: &Path| {
            Project::load_checked(path).ok().map(|(mut p, _)| {
                p.resolve_moved(path);
                p
            })
        };
        let same = |mut other: Project| {
            other.audio = self.project.audio.clone();
            other.preferences = self.project.preferences.clone();
            serde_json::to_value(&other).ok() == serde_json::to_value(&self.project).ok()
        };
        let name = self
            .recent_project
            .as_deref()
            .and_then(load)
            .map(|p| p.name.trim().to_string())
            .filter(|n| !n.is_empty());
        let unsaved = match self.project_path.as_deref().map(|p| (p, load(p))) {
            Some((_, Some(p))) => !same(p),
            // Fichier du projet disparu : la session est la seule copie.
            Some((_, None)) => true,
            // Projet sans titre : seulement s'il n'est pas vierge.
            None => !same(self.blank_project()) && !same(Project::default()),
        };
        (name, unsaved)
    }

    /// Remplace le projet en cours : tout s'arrête, puis le moteur et les télécommandes suivent.
    pub(super) fn replace_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.stop_all();
        let audio_changed = p.audio != self.project.audio;
        let osc_changed = p.preferences.osc != self.project.preferences.osc;
        let midi_changed = p.preferences.midi != self.project.preferences.midi;
        let console_changed = p.preferences.console != self.project.preferences.console;
        let m32_changed = p.preferences.m32 != self.project.preferences.m32;
        self.project = p;
        set_lang(self.project.preferences.language);
        if osc_changed {
            self.restart_osc();
        }
        if midi_changed {
            self.restart_midi();
        }
        if console_changed {
            self.restart_console();
        }
        if m32_changed {
            self.restart_m32();
        }
        // Les sons de l'ancien projet libèrent la mémoire ; ceux qui servent encore restent prêts.
        let used: std::collections::HashSet<PathBuf> = self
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
        self.cache.retain(|p, _| used.contains(p));
        self.inputs.learn = None;
        self.project_path = path;
        self.playlists = Default::default();
        // Sans cela les playlists joueraient sur l'emplacement 0 (un pad de jingle) : ni
        // enchaînement, ni arrêt, ni fin de morceau, qui n'existent que pour les emplacements de playlist.
        for rt in self.playlists.iter_mut() {
            rt.slot = PLAYLIST_SLOTS[0];
        }
        self.gos = Default::default();
        self.pending_play.clear();
        self.mark_dirty();
        if audio_changed {
            self.open_device();
        } else {
            self.apply_mixer_params();
            self.preload_jingles();
        }
        self.analyze_playlists();
    }

    /// « Enregistrer » : dans le projet ouvert. `false` s'il n'y en a pas (il faut « Enregistrer sous… »).
    pub fn save_project(&mut self) -> bool {
        match self.project_path.clone() {
            Some(p) => {
                self.save_project_as(p);
                true
            }
            None => false,
        }
    }

    pub fn save_project_as(&mut self, path: PathBuf) {
        match self.project.save(&path) {
            Ok(()) => {
                self.status = Some(format!(
                    "{} : {}",
                    tr("Projet enregistré", "Project saved"),
                    path.display()
                ));
                self.recent_project = Some(path.clone());
                self.project_path = Some(path);
                self.modified = false;
                // Le chemin du projet est retenu pour « Enregistrer » au prochain lancement.
                self.mark_prefs_dirty();
            }
            Err(e) => {
                self.status = Some(format!(
                    "{} : {e}",
                    tr("Enregistrement impossible", "Cannot save")
                ))
            }
        }
    }

    /// Sauvegarde immédiate (à la fermeture).
    /// Session et préférences de la machine.
    pub(super) fn save_session(&self, p: &Path) -> anyhow::Result<()> {
        self.project.save_with_backup(p)?;
        MachinePrefs {
            audio: self.project.audio.clone(),
            preferences: self.project.preferences.clone(),
            project_path: self.project_path.clone(),
            recent_project: self.recent_project.clone(),
        }
        .save(&machine_path(p))
    }

    pub fn flush(&mut self) {
        if let Some(p) = self.autosave.clone() {
            if let Err(e) = self.save_session(&p) {
                star_core::log::warn(&format!("Sauvegarde à la fermeture impossible : {e}"));
            }
        }
        self.dirty = false;
        if self.cache_dirty {
            self.save_loudness_cache();
        }
    }
}
