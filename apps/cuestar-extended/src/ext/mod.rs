//! Fonctions propres à CueStar Extended, rangées à part pour que le code hérité de CueStar
//! reste reconnaissable : couches d'habillage et timers (`layers`), actions des cues (`action`),
//! réglages de la sortie DMX (`dmx`).

pub mod action;
pub mod dmx;
pub mod layers;
pub mod prefs;
pub mod console;

use crate::link::OutputLink;
use crate::protocol::Command;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

/// Hôte des actions : une seule instance pour la régie (la liste de cues et l'application s'en
/// servent sans se la passer).
pub fn host() -> MutexGuard<'static, action::Host> {
    static H: OnceLock<Mutex<action::Host>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(action::Host::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// À appeler à chaque image : met les couches d'accord avec le projet, envoie au moteur les
/// commandes en attente, fait avancer les actions retardées. Rend les timers arrivés à zéro.
pub fn frame(project: &layers::ExtProject, out: &mut OutputLink) -> Vec<usize> {
    let now = Instant::now();
    let mut h = host();
    if h.rt.project() != project {
        h.command(layers::Cmd::Setup(project.clone()), now);
    }
    let zeros = h.tick(now);
    for c in h.outbox.drain(..) {
        out.send(Command::Layers(c));
    }
    zeros
}

/// Sortie relancée : le nouveau moteur reçoit l'état des couches et des timers.
pub fn output_restarted(out: &mut OutputLink) {
    let h = host();
    for c in h.rt.rebuild_cmds(Instant::now()) {
        out.send(Command::Layers(c));
    }
}

/// (Re)démarre la sortie DMX d'après les réglages de la machine.
pub fn apply_dmx(cfg: &dmx::Config) {
    let mut h = host();
    match (&h.dmx, cfg.enabled) {
        (Some(d), true) => d.configure(cfg.clone()),
        (None, true) => h.dmx = Some(star_dmx::Dmx::start(cfg.clone())),
        (Some(_), false) => h.dmx = None,
        (None, false) => {}
    }
}

/// Adresses OSC propres à Extended : `timer/<n>/…`, `layer/<n>/…`, `dmx/…` (n compté depuis 1).
pub fn osc(path: &str, m: &crate::osc::Msg, out: &mut OutputLink) {
    let now = Instant::now();
    let parts: Vec<&str> = path.split('/').collect();
    let index = |s: &str| s.parse::<usize>().ok().filter(|n| *n >= 1).map(|n| n - 1);
    let secs = |k: usize| {
        m.args
            .get(k)
            .and_then(|a| match a {
                rosc::OscType::Float(v) => Some(*v as f64),
                rosc::OscType::Double(v) => Some(*v),
                rosc::OscType::Int(v) => Some(*v as f64),
                _ => None,
            })
            .filter(|v| v.is_finite())
    };
    let mut h = host();
    let cmd = match parts.as_slice() {
        ["timer", n, op] => {
            let Some(timer) = index(n) else { return };
            let op = match *op {
                "start" => layers::TimerOp::Start,
                "stop" => layers::TimerOp::Stop,
                "reset" => layers::TimerOp::Reset,
                "set" => match m.f64() {
                    Some(v) if v >= 0.0 => layers::TimerOp::Set(v as f32),
                    _ => return,
                },
                _ => return,
            };
            Some(layers::Cmd::Timer { timer, op })
        }
        ["layer", n, op] => {
            let Some(layer) = index(n) else { return };
            let fade = secs(0).map(|v| v as f32);
            match *op {
                "show" => Some(layers::Cmd::Show { layer, fade }),
                "hide" => Some(layers::Cmd::Hide { layer, fade }),
                _ => None,
            }
        }
        ["layer", n] => {
            let Some(layer) = index(n) else { return };
            Some(if m.flag() { layers::Cmd::Show { layer, fade: None } } else { layers::Cmd::Hide { layer, fade: None } })
        }
        ["dmx", "blackout"] => {
            if let Some(d) = &h.dmx {
                d.blackout(secs(0).unwrap_or(0.0).max(0.0) as f32);
            }
            None
        }
        ["dmx", u, c] => {
            if let (Ok(u), Ok(c), Some(v)) = (u.parse::<u16>(), c.parse::<u16>(), m.f64()) {
                if (1..=64).contains(&u) && (1..=512).contains(&c) {
                    if let Some(d) = &h.dmx {
                        d.look(vec![(u, c, v.clamp(0.0, 255.0).round() as u8)], secs(1).unwrap_or(0.0).max(0.0) as f32);
                    }
                }
            }
            None
        }
        _ => None,
    };
    if let Some(c) = cmd {
        h.command(c, now);
        for c in h.outbox.drain(..) {
            out.send(Command::Layers(c));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc::Msg;
    use rosc::OscType;

    fn msg(args: Vec<OscType>) -> Msg {
        Msg { path: String::new(), args }
    }

    #[test]
    fn osc_drives_timers_and_layers() {
        let mut out = OutputLink::new();
        host().command(
            layers::Cmd::Setup(layers::ExtProject {
                layers: vec![layers::LayerDef::default()],
                timers: vec![layers::TimerDef::default()],
            }),
            Instant::now(),
        );
        host().outbox.clear();
        osc("timer/1/start", &msg(vec![]), &mut out);
        assert!(host().rt.timer_running(0));
        osc("timer/1/set", &msg(vec![OscType::Float(42.0)]), &mut out);
        let v = host().rt.timer_value(0, Instant::now()).unwrap();
        assert!((41.0..=42.0).contains(&v), "{v}");
        osc("timer/1/stop", &msg(vec![]), &mut out);
        assert!(!host().rt.timer_running(0));
        osc("layer/1/show", &msg(vec![OscType::Float(0.0)]), &mut out);
        assert!(host().rt.layer_shown(0));
        osc("layer/1", &msg(vec![OscType::Int(0)]), &mut out);
        assert!(!host().rt.layer_shown(0));
        // Numéros hors liste ou adresses inconnues : ignorés sans dégât.
        osc("timer/9/start", &msg(vec![]), &mut out);
        osc("timer/0/start", &msg(vec![]), &mut out);
        osc("layer/x/show", &msg(vec![]), &mut out);
        osc("dmx/1/600", &msg(vec![OscType::Int(5)]), &mut out);
        // Les commandes sont parties vers la sortie.
        assert!(out.sent.iter().any(|c| matches!(c, Command::Layers(layers::Cmd::Timer { .. }))));
    }
}
