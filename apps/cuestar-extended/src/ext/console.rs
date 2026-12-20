//! Petite console DMX : des faders (univers, canal, valeur) qui envoient en direct et
//! alimentent l'action « DMX » d'un cue.

use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub struct Fader {
    pub universe: u16,
    pub channel: u16,
    pub value: u8,
}

#[derive(Default)]
pub struct Console {
    pub open: bool,
    /// Action reliée : (cue, action) ; ses valeurs sont celles des faders.
    pub target: Option<(usize, usize)>,
    pub faders: Vec<Fader>,
    /// Les faders ont changé : l'action doit les reprendre.
    pub dirty: bool,
    /// Envoi en direct à chaque mouvement.
    pub live: bool,
}

pub fn console() -> std::sync::MutexGuard<'static, Console> {
    static C: OnceLock<Mutex<Console>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Console { live: true, ..Default::default() })).lock().unwrap_or_else(|e| e.into_inner())
}

impl Console {
    /// Ouvre la console sur l'action `target` avec ses valeurs.
    pub fn open_for(&mut self, target: (usize, usize), look: &[super::action::DmxChan]) {
        self.target = Some(target);
        // Les faders n'ont qu'un canal et un niveau : l'univers est celui des préférences.
        let universe = super::prefs::dmx_universe();
        self.faders = look.iter().map(|c| Fader { universe, channel: c.channel, value: c.value }).collect();
        if self.faders.is_empty() {
            self.faders.push(Fader { universe, channel: 1, value: 0 });
        }
        self.open = true;
        self.dirty = false;
    }

    pub fn look(&self) -> Vec<super::action::DmxChan> {
        self.faders.iter().map(|f| super::action::DmxChan { universe: f.universe, channel: f.channel, value: f.value }).collect()
    }
}
