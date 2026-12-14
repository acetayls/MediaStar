//! Contrôleur : OSC, MIDI, consoles et assignations des télécommandes.

use std::time::{Duration, Instant};

use crate::osc::{self, OscCommand};
use crate::project::{ConsoleSettings, M32Settings, MidiSettings, ModuleMode, OscSettings};
use crate::remote::{Flag, InputEvent, Mapping};
use star_core::i18n::tr;
use star_remote::Learn;

use super::Controller;

impl Controller {
    // ------------------------------------------------------------------ OSC

    pub fn set_osc_settings(&mut self, settings: OscSettings) {
        if self.project.preferences.osc != settings {
            self.project.preferences.osc = settings;
            self.mark_prefs_dirty();
            self.restart_osc();
        }
    }

    /// (Re)démarre les serveurs OSC selon les préférences.
    pub fn restart_osc(&mut self) {
        // Libère d'abord les ports de l'ancien serveur.
        self.osc = None;
        let settings = self.project.preferences.osc.clone();
        if !settings.enabled {
            return;
        }
        let server = osc::start(settings, self.repaint.clone());
        if let Some(e) = server.startup_errors.first() {
            self.status = Some(e.clone());
        }
        server.publish(self.osc_snapshot());
        self.osc = Some(server);
    }

    pub(super) fn poll_osc(&mut self) {
        let Some(server) = self.osc.as_ref() else {
            return;
        };
        let commands: Vec<OscCommand> = server.commands.try_iter().collect();
        if let Some(e) = server.errors.try_iter().last() {
            self.status = Some(format!("OSC : {e}"));
        }
        let changed = !commands.is_empty();
        for cmd in commands {
            self.handle_command("OSC", cmd);
        }
        if changed || self.last_osc_publish.elapsed() > Duration::from_millis(100) {
            self.last_osc_publish = Instant::now();
            let snap = self.osc_snapshot();
            if let Some(server) = self.osc.as_ref() {
                if server.has_subscribers() {
                    osc::send_state(server, &snap);
                }
                server.publish(snap);
            }
        }
        // Vumètres à distance (Companion…), environ 20 fois par seconde.
        if self.last_levels_sent.elapsed() >= Duration::from_millis(45) {
            self.last_levels_sent = Instant::now();
            if let Some(server) = self.osc.as_ref().filter(|s| s.has_subscribers()) {
                osc::send_levels(server, &self.meters_db[..self.project.module_count]);
            }
        }
    }

    /// Exécute une commande reçue de l'OSC ou d'une télécommande (`source` sert aux messages).
    pub(super) fn handle_command(&mut self, source: &str, cmd: OscCommand) {
        let cmd = match self.resolve_first(cmd) {
            Ok(cmd) => cmd,
            Err(e) => {
                self.status = Some(format!("{source} : {e}"));
                return;
            }
        };
        let n = self.project.module_count;
        let mode = |c: &Self, m: usize| c.project.modules[m].mode;
        match cmd {
            OscCommand::StopAll => self.stop_all(),
            OscCommand::ModuleStop(m) if m < n => self.stop_module(m),
            OscCommand::ModuleVolume(m, db) if m < n => self.set_module_volume(m, db),
            OscCommand::Show(on) => {
                let on = on.unwrap_or(!star_core::show::is_on());
                star_core::show::set(on);
                star_core::log::write(&format!(
                    "Mode Show {} ({source})",
                    if on { "activé" } else { "quitté" }
                ));
                (self.repaint)();
            }
            // Mode Show : le type d'un module ne change pas.
            OscCommand::ModuleMode(..) if star_core::show::is_on() => {
                self.status = Some(format!(
                    "{source} : {}",
                    tr(
                        "type de module verrouillé en mode Show",
                        "module type locked in Show mode"
                    )
                ));
            }
            OscCommand::ModuleMode(m, md) if m < n => self.set_module_mode(m, md),
            OscCommand::JinglePlay(m, s) if m < n && mode(self, m) == ModuleMode::Jingle => {
                self.start_jingle(m, s)
            }
            OscCommand::JingleStop(m, s) if m < n && mode(self, m) == ModuleMode::Jingle => {
                self.stop_jingle(m, s)
            }
            OscCommand::JingleToggle(m, s) if m < n && mode(self, m) == ModuleMode::Jingle => {
                self.trigger_jingle(m, s)
            }
            OscCommand::JingleVolume(m, s, db) if m < n && mode(self, m) == ModuleMode::Jingle => {
                self.update_jingle(m, s, |j| j.sound.volume_db = db)
            }
            OscCommand::PlaylistPlay(m, track)
                if m < n && mode(self, m) == ModuleMode::Playlist =>
            {
                match track {
                    Some(i) => self.playlist_play(m, i),
                    None => self.playlist_go(m),
                }
            }
            OscCommand::PlaylistStop(m) if m < n && mode(self, m) == ModuleMode::Playlist => {
                self.playlist_stop(m)
            }
            OscCommand::PlaylistPause(m, state)
                if m < n && mode(self, m) == ModuleMode::Playlist =>
            {
                match state {
                    Some(p) => self.playlist_set_paused(m, p),
                    None => self.playlist_toggle_pause(m),
                }
            }
            OscCommand::PlaylistStep(m, d) if m < n && mode(self, m) == ModuleMode::Playlist => {
                self.playlist_step(m, d)
            }
            OscCommand::CueGo(Some(m)) if m < n && mode(self, m) == ModuleMode::Go => {
                self.cue_go(m)
            }
            OscCommand::CueGoBack(m) if m < n && mode(self, m) == ModuleMode::Go => {
                self.cue_go_back(m)
            }
            OscCommand::CueStep(m, d) if m < n && mode(self, m) == ModuleMode::Go => {
                self.cue_step(m, d)
            }
            OscCommand::CueStandby(m, i) if m < n && mode(self, m) == ModuleMode::Go => {
                self.set_standby(m, i)
            }
            OscCommand::CuePause(m, state) if m < n && mode(self, m) == ModuleMode::Go => {
                match state {
                    Some(p) => self.cue_set_paused(m, p),
                    None => self.cue_toggle_pause(m),
                }
            }
            OscCommand::PlaylistShuffle(m, on)
                if m < n && mode(self, m) == ModuleMode::Playlist =>
            {
                self.update_playlist(m, |p| p.shuffle = on)
            }
            OscCommand::PlaylistLoop(m, on) if m < n && mode(self, m) == ModuleMode::Playlist => {
                self.update_playlist(m, |p| p.looping = on)
            }
            other => {
                self.status = Some(format!(
                    "{source} : {} ({other:?})",
                    tr("commande ignorée", "command ignored")
                ))
            }
        }
    }

    /// Premier module en mode Playlist (cible de `/playlist/…` sans numéro de module).
    fn first_playlist_module(&self) -> Option<usize> {
        (0..self.project.module_count)
            .find(|&m| self.project.modules[m].mode == ModuleMode::Playlist)
    }

    /// Remplace « premier module qui convient » (`/go`, `/cue/…`, `/playlist/…`) par son numéro ;
    /// erreur claire s'il n'y en a pas, plutôt qu'une commande ignorée sans explication.
    fn resolve_first(&self, cmd: OscCommand) -> Result<OscCommand, String> {
        use OscCommand::*;
        let f = osc::FIRST;
        let go = || {
            self.first_go_module().ok_or_else(|| {
                tr("aucun module en mode Cuelist", "no module in Cuelist mode").to_string()
            })
        };
        let pl = || {
            self.first_playlist_module().ok_or_else(|| {
                tr(
                    "aucun module en mode Playlist",
                    "no module in Playlist mode",
                )
                .to_string()
            })
        };
        Ok(match cmd {
            CueGo(None) => CueGo(Some(go()?)),
            CueGoBack(m) if m == f => CueGoBack(go()?),
            CueStep(m, d) if m == f => CueStep(go()?, d),
            CueStandby(m, i) if m == f => CueStandby(go()?, i),
            CuePause(m, p) if m == f => CuePause(go()?, p),
            PlaylistPlay(m, t) if m == f => PlaylistPlay(pl()?, t),
            PlaylistStop(m) if m == f => PlaylistStop(pl()?),
            PlaylistPause(m, p) if m == f => PlaylistPause(pl()?, p),
            PlaylistStep(m, d) if m == f => PlaylistStep(pl()?, d),
            PlaylistShuffle(m, on) if m == f => PlaylistShuffle(pl()?, on),
            PlaylistLoop(m, on) if m == f => PlaylistLoop(pl()?, on),
            other => other,
        })
    }

    // ------------------------------------------------------ MIDI et console

    pub fn set_midi_settings(&mut self, settings: MidiSettings) {
        if self.project.preferences.midi != settings {
            self.project.preferences.midi = settings;
            self.mark_prefs_dirty();
            self.restart_midi();
        }
    }

    /// (Ré)ouvre le port MIDI selon les préférences.
    pub fn restart_midi(&mut self) {
        self.inputs.restart_midi(&self.project.preferences.midi);
    }

    pub fn set_console_settings(&mut self, settings: ConsoleSettings) {
        if self.project.preferences.console != settings {
            self.project.preferences.console = settings;
            self.mark_prefs_dirty();
            self.restart_console();
        }
    }

    /// (Re)lance l'écoute de la console selon les préférences.
    pub fn restart_console(&mut self) {
        self.inputs
            .restart_console(&self.project.preferences.console);
    }

    pub fn set_m32_settings(&mut self, settings: M32Settings) {
        if self.project.preferences.m32 != settings {
            self.project.preferences.m32 = settings;
            self.mark_prefs_dirty();
            self.restart_m32();
        }
    }

    /// (Re)lance l'écoute de la M32 selon les préférences.
    pub fn restart_m32(&mut self) {
        self.inputs.restart_m32(&self.project.preferences.m32);
    }

    pub fn add_mapping(&mut self, mapping: Mapping) {
        self.project.preferences.mappings.push(mapping);
        self.pickup.clear();
        self.mark_prefs_dirty();
    }

    pub fn update_mapping(&mut self, i: usize, mapping: Mapping) {
        if let Some(m) = self.project.preferences.mappings.get_mut(i) {
            if *m != mapping {
                *m = mapping;
                self.pickup.clear();
                self.mark_prefs_dirty();
            }
        }
    }

    pub fn remove_mapping(&mut self, i: usize) {
        if i < self.project.preferences.mappings.len() {
            self.project.preferences.mappings.remove(i);
            self.pickup.clear();
            self.inputs.mapping_removed(i);
            self.mark_prefs_dirty();
        }
    }

    pub(super) fn poll_remote(&mut self) {
        for (source, ev) in self.inputs.poll(&self.project.preferences.midi) {
            self.on_input(source, ev);
        }
    }

    fn on_input(&mut self, source: &str, ev: InputEvent) {
        match self.inputs.receive(source, &ev) {
            Learn::Off => {}
            Learn::Ignored => return,
            Learn::Learned(i, trigger) => {
                if let Some(m) = self.project.preferences.mappings.get(i) {
                    let learned = Mapping {
                        trigger,
                        ..m.clone()
                    };
                    self.update_mapping(i, learned);
                }
                return;
            }
        }
        let commands: Vec<(usize, OscCommand)> = self
            .project
            .preferences
            .mappings
            .iter()
            .enumerate()
            .filter(|(_, m)| m.matches(&ev))
            .filter_map(|(i, m)| {
                m.command(&ev, |module, flag| {
                    let pl = &self.project.modules[module].playlist;
                    match flag {
                        Flag::Shuffle => pl.shuffle,
                        Flag::Loop => pl.looping,
                    }
                })
                .map(|c| (i, c))
            })
            .collect();
        for (i, cmd) in commands {
            let current = match cmd {
                OscCommand::ModuleVolume(m, _) => Some(self.project.modules[m].volume_db),
                OscCommand::JingleVolume(m, s, _) => self.project.modules[m].jingles[s]
                    .as_ref()
                    .map(|j| j.sound.volume_db),
                _ => None,
            };
            let target = match cmd {
                OscCommand::ModuleVolume(_, db) | OscCommand::JingleVolume(_, _, db) => db,
                _ => 0.0,
            };
            if let Some(current) = current {
                if !self.pickup.entry(i).or_default().take(current, target) {
                    continue;
                }
            }
            self.handle_command(source, cmd);
        }
    }

    /// Volume que le fader de l'assignation `i` doit rejoindre avant d'agir.
    pub fn pickup_waiting(&self, i: usize) -> Option<f32> {
        self.pickup.get(&i).and_then(|p| p.waiting)
    }

    /// État courant, publié par OSCQuery.
    pub fn osc_snapshot(&self) -> osc::Snapshot {
        let rate = self.rate() as f64;
        let left = |(pos, len): (u64, u64)| (len.saturating_sub(pos) as f64 / rate) as f32;
        let fraction = |(pos, len): (u64, u64)| (pos as f64 / len.max(1) as f64) as f32;
        let modules = (0..self.project.module_count)
            .map(|m| {
                let cfg = &self.project.modules[m];
                let rt = &self.playlists[m];
                let running = self.cue_running(m);
                osc::ModuleState {
                    name: cfg.name.clone(),
                    mode: cfg.mode,
                    volume_db: cfg.volume_db,
                    jingles: cfg
                        .jingles
                        .iter()
                        .enumerate()
                        .map(|(s, j)| {
                            let pos = self.engine.telemetry.position(m, s);
                            j.as_ref().map(|j| osc::JingleState {
                                name: j.name.clone(),
                                volume_db: j.sound.volume_db,
                                playing: pos.is_some(),
                                color: j.color,
                                // Comme sur le bouton : jusqu'au point de fin ; aucun en boucle.
                                remaining: pos.filter(|_| !j.sound.looping).map(|(p, len)| {
                                    let (_, _, _, end) = j.sound.markers(len as f64 / rate);
                                    (end - p as f64 / rate).max(0.0) as f32
                                }),
                                progress: pos.map(|(p, len)| {
                                    let (start, _, _, end) = j.sound.markers(len as f64 / rate);
                                    ((p as f64 / rate - start) / (end - start).max(1e-6)) as f32
                                }),
                            })
                        })
                        .collect(),
                    playlist: osc::PlaylistState {
                        tracks: cfg.playlist.tracks.len(),
                        current: rt.current,
                        title: rt
                            .current
                            .and_then(|c| cfg.playlist.tracks.get(c))
                            .and_then(|p| p.file_stem())
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        remaining: self.playlist_position(m).map(left),
                        progress: self.playlist_position(m).map(fraction),
                        playing: rt.playing,
                        paused: rt.paused,
                        shuffle: cfg.playlist.shuffle,
                        looping: cfg.playlist.looping,
                    },
                    cues: osc::CueListState {
                        names: cfg.cues.iter().map(|c| c.name.clone()).collect(),
                        standby: self.gos[m].standby,
                        playing: (0..cfg.cues.len())
                            .filter(|&i| self.cue_position(m, i).is_some())
                            .count(),
                        playing_name: running
                            .and_then(|(i, ..)| cfg.cues.get(i))
                            .map(|c| c.name.clone())
                            .unwrap_or_default(),
                        remaining: running.map(|(_, pos, len)| left((pos, len))),
                        progress: running.map(|(_, pos, len)| fraction((pos, len))),
                        paused: self.gos[m].paused,
                    },
                }
            })
            .collect();
        osc::Snapshot {
            modules,
            show: star_core::show::is_on(),
        }
    }
}
