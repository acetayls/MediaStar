//! Contrôleur : jingles (déclenchement, affectation, déplacement, réglages).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::audio::buffer::db_to_gain;
use crate::audio::mixer::{Command, JINGLE_SLOTS};
use crate::project::{JingleSlot, DEFAULT_COLORS};

use super::{clean_db, sound_region, Controller, Deferred};

impl Controller {
    // -------------------------------------------------------------- jingles

    pub fn jingle(&self, m: usize, s: usize) -> Option<&JingleSlot> {
        self.project.modules[m].jingles[s].as_ref()
    }

    pub fn is_jingle_playing(&self, m: usize, s: usize) -> bool {
        self.engine.telemetry.position(m, s).is_some()
    }

    /// Clic sur un bouton : lance le son, ou l'arrête s'il joue déjà.
    pub fn trigger_jingle(&mut self, m: usize, s: usize) {
        // Anti double-GO : un second déclenchement trop rapproché est ignoré.
        let guard = Duration::from_millis(self.project.preferences.double_go_ms as u64);
        if self
            .last_trigger
            .get(&(m, s))
            .is_some_and(|t| t.elapsed() < guard)
        {
            return;
        }
        self.last_trigger.insert((m, s), Instant::now());
        if self.is_jingle_playing(m, s) {
            self.engine.send(Command::Stop { module: m, slot: s });
        } else if self.pending_play.remove(&(m, s)).is_some() {
            // Second clic pendant le chargement : on annule.
        } else {
            self.play_jingle(m, s);
        }
    }

    /// Lance le son depuis le début, même s'il joue déjà.
    pub fn start_jingle(&mut self, m: usize, s: usize) {
        self.pending_play.remove(&(m, s));
        self.play_jingle(m, s);
    }

    pub fn stop_jingle(&mut self, m: usize, s: usize) {
        self.pending_play.remove(&(m, s));
        self.engine.send(Command::Stop { module: m, slot: s });
    }

    fn play_jingle(&mut self, m: usize, s: usize) {
        self.play_jingle_from(m, s, None);
    }

    /// Lance le jingle, depuis son début ou depuis l'image `from` (bouton −4 s de l'éditeur).
    pub(super) fn play_jingle_from(&mut self, m: usize, s: usize, from: Option<usize>) {
        let Some(j) = self.jingle(m, s).cloned() else {
            return;
        };
        if self.defer(Deferred::Jingle(m, s, from)) {
            return;
        }
        if j.exclusive {
            self.stop_other_jingles(m, s);
        }
        if let Some(buf) = self.cache.get(&j.path).cloned() {
            let id = self.voice_id();
            let region = sound_region(&j.sound, &buf);
            let eq = j.sound.eq.coeffs(self.rate());
            let gain = db_to_gain(j.sound.volume_db);
            let chain = self.clip_chain(m, s);
            self.set_slot_chain(m, s, chain);
            self.engine.send(match from {
                Some(from) => Command::PlayFrom {
                    module: m,
                    slot: s,
                    id,
                    buffer: buf,
                    gain,
                    region,
                    eq,
                    from,
                },
                None => Command::Play {
                    module: m,
                    slot: s,
                    id,
                    buffer: buf,
                    gain,
                    region,
                    eq,
                },
            });
        } else {
            self.pending_play.insert((m, s), from);
            self.request_urgent_load(&j.path);
        }
    }

    /// Arrête les jingles du module `m` autres que `s`, chacun avec son fondu de sortie. Sans
    /// condition : un jingle lancé juste avant n'apparaît pas encore comme en lecture, et un
    /// arrêt sur un emplacement muet ne fait rien.
    fn stop_other_jingles(&mut self, m: usize, s: usize) {
        self.pending_play.retain(|&(pm, ps), _| pm != m || ps == s);
        for o in (0..JINGLE_SLOTS).filter(|&o| o != s) {
            self.engine.send(Command::Stop { module: m, slot: o });
        }
    }

    pub fn assign_jingle(&mut self, m: usize, s: usize, path: PathBuf) {
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let color = self.project.modules[m].jingles[s]
            .as_ref()
            .map(|j| j.color)
            .unwrap_or(DEFAULT_COLORS[s % DEFAULT_COLORS.len()]);
        self.engine.send(Command::Stop { module: m, slot: s });
        self.request_jingle_load(&path);
        self.project.modules[m].jingles[s] = Some(JingleSlot::new(path, name, color));
        self.mark_dirty();
    }

    /// Déplace le jingle de `from` vers `to` (module, emplacement) ; si `to` est occupé, les deux
    /// échangent leur place. Le son, ses réglages et son raccourci suivent le jingle ; les
    /// assignations OSC, MIDI et console restent attachées à l'emplacement.
    pub fn move_jingle(&mut self, from: (usize, usize), to: (usize, usize)) {
        if from == to || self.jingle(from.0, from.1).is_none() {
            return;
        }
        for (m, s) in [from, to] {
            self.pending_play.remove(&(m, s));
            self.engine.send(Command::Stop { module: m, slot: s });
        }
        let a = self.project.modules[from.0].jingles[from.1].take();
        let b = self.project.modules[to.0].jingles[to.1].take();
        self.project.modules[to.0].jingles[to.1] = a;
        self.project.modules[from.0].jingles[from.1] = b;
        self.mark_dirty();
    }

    pub fn clear_jingle(&mut self, m: usize, s: usize) {
        self.engine.send(Command::Stop { module: m, slot: s });
        self.project.modules[m].jingles[s] = None;
        self.mark_dirty();
    }

    pub fn update_jingle(&mut self, m: usize, s: usize, f: impl FnOnce(&mut JingleSlot)) {
        let rate = self.rate();
        if let Some(j) = self.project.modules[m].jingles[s].as_mut() {
            let old = j.sound.clone();
            f(j);
            // Valeur aberrante (NaN, infini) : le réglage précédent est gardé.
            if clean_db(j.sound.volume_db, crate::osc::JINGLE_DB).is_none() {
                j.sound.volume_db = old.volume_db;
            }
            let old_eq = old.eq;
            let gain = db_to_gain(j.sound.volume_db);
            self.engine.send(Command::SetSlotGain {
                module: m,
                slot: s,
                gain,
            });
            if j.sound.eq != old_eq {
                self.engine.send(Command::SetSlotEq {
                    module: m,
                    slot: s,
                    eq: j.sound.eq.coeffs(rate),
                });
            }
            if let Some(buf) = self.cache.get(&j.path) {
                let region = sound_region(&j.sound, buf);
                self.engine.send(Command::SetRegion {
                    module: m,
                    slot: s,
                    region,
                });
            }
            // Point d'entrée ou boucle déplacés : prêts en mémoire tout de suite.
            self.update_stream_pins();
            self.mark_dirty();
        }
    }
}
