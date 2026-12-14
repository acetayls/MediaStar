//! Contrôleur : modules (ajout, réglages, arrêt) et préférences liées.

use crate::audio::buffer::db_to_gain;
use crate::audio::mixer::{Command, MAX_MODULES, PLAYLIST_SLOTS};
use crate::project::{ModuleConfig, ModuleMode};
use star_core::eq::EqSettings;

use super::{clean_db, Controller, GoRuntime, PlaylistRuntime};

impl Controller {
    // -------------------------------------------------------------- modules

    /// Ajoute un module vierge à la fin. Renvoie son index.
    pub fn add_module(&mut self) -> Option<usize> {
        let n = self.project.module_count;
        if n >= MAX_MODULES {
            return None;
        }
        self.stop_module(n);
        self.project.modules[n] = ModuleConfig::numbered(n);
        self.project.module_count = n + 1;
        self.playlists[n] = PlaylistRuntime {
            slot: PLAYLIST_SLOTS[0],
            ..Default::default()
        };
        self.gos[n] = GoRuntime::default();
        self.apply_mixer_params();
        self.mark_dirty();
        Some(n)
    }

    /// Supprime un module ; les suivants remontent d'un rang.
    pub fn remove_module(&mut self, m: usize) {
        let n = self.project.module_count;
        if n <= 1 || m >= n {
            return;
        }
        // Les modules décalés changent d'index dans le mixeur : on les arrête.
        for i in m..n {
            self.stop_module(i);
        }
        self.project.modules.remove(m);
        self.project
            .modules
            .push(ModuleConfig::numbered(MAX_MODULES - 1));
        self.shift_plugins_after_remove(m);
        self.project.module_count = n - 1;
        for i in m..MAX_MODULES {
            self.playlists[i] = PlaylistRuntime {
                slot: PLAYLIST_SLOTS[0],
                generation: self.playlists[i].generation + 1,
                ..Default::default()
            };
            self.gos[i] = GoRuntime::default();
        }
        self.apply_mixer_params();
        self.mark_dirty();
    }

    pub fn set_module_volume(&mut self, m: usize, db: f32) {
        let Some(db) = clean_db(db, crate::osc::MODULE_DB) else {
            return;
        };
        self.project.modules[m].volume_db = db;
        self.engine.send(Command::SetModuleGain {
            module: m,
            gain: db_to_gain(db),
        });
        self.mark_dirty();
    }

    pub fn set_module_output(&mut self, m: usize, pair: usize) {
        self.project.modules[m].output_pair = pair;
        self.engine
            .send(Command::SetModuleOutput { module: m, pair });
        self.mark_dirty();
    }

    pub fn set_module_eq(&mut self, m: usize, eq: EqSettings) {
        self.project.modules[m].eq = eq;
        self.engine.send(Command::SetModuleEq {
            module: m,
            eq: eq.coeffs(self.rate()),
        });
        self.mark_dirty();
    }

    /// Taux utilisé pour tracer les courbes d'égaliseur.
    pub fn sample_rate(&self) -> u32 {
        self.rate()
    }

    pub fn set_module_mode(&mut self, m: usize, mode: ModuleMode) {
        if self.project.modules[m].mode != mode {
            self.stop_module(m);
            self.project.modules[m].mode = mode;
            self.mark_dirty();
        }
    }

    pub fn set_module_notes(&mut self, m: usize, notes: String) {
        self.project.modules[m].notes = notes;
        self.mark_dirty();
    }

    pub fn set_notes_zoom(&mut self, m: usize, zoom: f32) {
        self.project.modules[m].notes_zoom = zoom;
        self.mark_dirty();
    }

    pub fn rename_module(&mut self, m: usize, name: String) {
        self.project.modules[m].name = name;
        self.mark_dirty();
    }

    /// Nom du projet, indépendant du nom du fichier.
    pub fn rename_project(&mut self, name: String) {
        self.project.name = name;
        self.mark_dirty();
    }

    pub fn stop_module(&mut self, m: usize) {
        self.engine.send(Command::StopModule { module: m });
        self.pending_play.retain(|&(pm, _), _| pm != m);
        self.reset_go_voices(m);
        let rt = &mut self.playlists[m];
        rt.generation += 1;
        rt.playing = false;
        rt.paused = false;
        rt.loading = false;
        rt.queued = None;
    }

    pub fn stop_all(&mut self) {
        self.engine.send(Command::StopAll);
        for m in 0..MAX_MODULES {
            self.stop_module(m);
        }
    }

    /// Arrête tous les jingles, sans toucher aux playlists.
    pub fn stop_all_jingles(&mut self) {
        self.engine.send(Command::StopJingles);
        self.pending_play.clear();
        // Les cues arrêtés ainsi n'enchaînent pas sur le suivant.
        for m in 0..MAX_MODULES {
            self.mark_cues_stopping(m);
        }
    }

    /// Touche Échap : les jingles, et les playlists si l'option est active.
    pub fn escape(&mut self) {
        if self.project.preferences.escape_stops_playlist {
            self.stop_all();
        } else {
            self.stop_all_jingles();
        }
    }

    pub fn set_escape_stops_playlist(&mut self, on: bool) {
        self.project.preferences.escape_stops_playlist = on;
        self.mark_prefs_dirty();
    }

    pub fn set_meter_fall(&mut self, fall: crate::project::MeterFall) {
        self.project.preferences.meter_fall = fall;
        self.mark_prefs_dirty();
    }

    pub fn set_double_go_ms(&mut self, ms: u32) {
        self.project.preferences.double_go_ms = ms;
        self.mark_prefs_dirty();
    }
}
