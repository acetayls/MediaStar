//! Télécommandes MIDI et consoles (Yamaha, Midas) : correspondances « déclencheur → action »,
//! reprises de JingleStar et traduites en commandes communes avec l'OSC.

use crate::osc::Msg;
use rosc::OscType;
use serde::{Deserialize, Serialize};

pub use star_remote::{ConsoleSettings, InputEvent, M32Settings, MidiSettings, Trigger};

/// Actions qu'une télécommande peut déclencher dans CueStar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    #[default]
    LecteurGo,
    LecteurPause,
    LecteurStop,
    LecteurNext,
    LecteurPrevious,
    LecteurItem,
    LecteurShuffle,
    LecteurLoop,
    DiaporamaPlay,
    DiaporamaPause,
    DiaporamaStop,
    DiaporamaNext,
    DiaporamaPrevious,
    CueGo,
    CueNext,
    CuePrevious,
    CuePause,
    CueStop,
    Black,
    ResetDrops,
    CueGoBack,
}

impl ActionKind {
    /// Actions proposées (les anciennes du Lecteur restent lues dans les réglages enregistrés).
    pub const ALL: [ActionKind; 15] = [
        ActionKind::DiaporamaPlay,
        ActionKind::DiaporamaPause,
        ActionKind::DiaporamaStop,
        ActionKind::DiaporamaNext,
        ActionKind::DiaporamaPrevious,
        ActionKind::CueGo,
        ActionKind::CueGoBack,
        ActionKind::CueNext,
        ActionKind::CuePrevious,
        ActionKind::CuePause,
        ActionKind::CueStop,
        ActionKind::LecteurItem,
        ActionKind::LecteurLoop,
        ActionKind::Black,
        ActionKind::ResetDrops,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ActionKind::LecteurGo => {
                star_core::i18n::tr("Cuelist : GO (ancien Lecteur)", "Cuelist: GO (old Player)")
            }
            ActionKind::LecteurPause => star_core::i18n::tr(
                "Cuelist : pause / reprise (ancien Lecteur)",
                "Cuelist: pause / resume (old Player)",
            ),
            ActionKind::LecteurStop => star_core::i18n::tr(
                "Cuelist : arrêt (ancien Lecteur)",
                "Cuelist: stop (old Player)",
            ),
            ActionKind::LecteurNext => star_core::i18n::tr(
                "Cuelist : cue suivant (ancien Lecteur)",
                "Cuelist: next cue (old Player)",
            ),
            ActionKind::LecteurPrevious => star_core::i18n::tr(
                "Cuelist : cue précédent (ancien Lecteur)",
                "Cuelist: previous cue (old Player)",
            ),
            ActionKind::LecteurItem => star_core::i18n::tr(
                "Cuelist : lancer le cue n° (valeur)",
                "Cuelist: play cue no. (value)",
            ),
            ActionKind::LecteurShuffle => star_core::i18n::tr(
                "Ancien Lecteur : aléatoire (sans effet)",
                "Old Player: shuffle (no effect)",
            ),
            ActionKind::LecteurLoop => {
                star_core::i18n::tr("Cuelist : boucler la conduite", "Cuelist: loop the cuelist")
            }
            ActionKind::DiaporamaPlay => star_core::i18n::tr(
                "Diaporama : lancer / reprendre",
                "Slideshow: start / resume",
            ),
            ActionKind::DiaporamaPause => {
                star_core::i18n::tr("Diaporama : pause / reprise", "Slideshow: pause / resume")
            }
            ActionKind::DiaporamaStop => {
                star_core::i18n::tr("Diaporama : arrêt", "Slideshow: stop")
            }
            ActionKind::DiaporamaNext => {
                star_core::i18n::tr("Diaporama : suivant", "Slideshow: next")
            }
            ActionKind::DiaporamaPrevious => {
                star_core::i18n::tr("Diaporama : précédent", "Slideshow: previous")
            }
            ActionKind::CueGo => star_core::i18n::tr("Cuelist : GO", "Cuelist: GO"),
            ActionKind::CueGoBack => star_core::i18n::tr(
                "Cuelist : GO BACK (annuler le dernier GO)",
                "Cuelist: GO BACK (undo the last GO)",
            ),
            ActionKind::CueNext => {
                star_core::i18n::tr("Cuelist : cue suivant", "Cuelist: next cue")
            }
            ActionKind::CuePrevious => {
                star_core::i18n::tr("Cuelist : cue précédent", "Cuelist: previous cue")
            }
            ActionKind::CuePause => {
                star_core::i18n::tr("Cuelist : pause / reprise", "Cuelist: pause / resume")
            }
            ActionKind::CueStop => star_core::i18n::tr("Cuelist : arrêt", "Cuelist: stop"),
            ActionKind::Black => {
                star_core::i18n::tr("Noir (couper la sortie)", "Black (cut the output)")
            }
            ActionKind::ResetDrops => star_core::i18n::tr(
                "Compteur d'images perdues : remise à zéro",
                "Dropped frame counter: reset",
            ),
        }
    }
}

/// Options qu'un appui bascule (aléatoire : ancien Lecteur, sans effet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Shuffle,
    Loop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Mapping {
    pub trigger: Trigger,
    pub action: ActionKind,
}

fn msg(path: &str, args: Vec<OscType>) -> Msg {
    Msg {
        path: path.into(),
        args,
    }
}

impl Mapping {
    pub fn matches(&self, ev: &InputEvent) -> bool {
        self.trigger
            .matches(ev, self.action == ActionKind::LecteurItem)
    }

    /// Commande à exécuter pour `ev`, sous forme d'adresse OSC interne (sans préfixe) ;
    /// `flag` donne l'état courant d'une option du Lecteur.
    pub fn command(&self, ev: &InputEvent, flag: impl Fn(Flag) -> bool) -> Option<Msg> {
        let press = |p: &str| ev.press().then(|| msg(p, vec![]));
        let set = |f: Flag, p: &str| {
            Some(msg(
                p,
                vec![OscType::Bool(ev.state().unwrap_or_else(|| !flag(f)))],
            ))
        };
        match self.action {
            ActionKind::LecteurGo => press("lecteur/go"),
            ActionKind::LecteurPause => press("lecteur/toggle"),
            ActionKind::LecteurStop => press("lecteur/stop"),
            ActionKind::LecteurNext => press("lecteur/next"),
            ActionKind::LecteurPrevious => press("lecteur/prev"),
            ActionKind::LecteurItem => ev
                .track()
                .map(|n| msg("lecteur/goto", vec![OscType::Int(n as i32)])),
            ActionKind::LecteurShuffle if ev.state().is_some() || ev.press() => {
                set(Flag::Shuffle, "lecteur/shuffle")
            }
            ActionKind::LecteurLoop if ev.state().is_some() || ev.press() => {
                set(Flag::Loop, "lecteur/loop")
            }
            ActionKind::DiaporamaPlay => press("diaporama/play"),
            ActionKind::DiaporamaPause => press("diaporama/toggle"),
            ActionKind::DiaporamaStop => press("diaporama/stop"),
            ActionKind::DiaporamaNext => press("diaporama/next"),
            ActionKind::DiaporamaPrevious => press("diaporama/prev"),
            ActionKind::CueGo => press("cuelist/go"),
            ActionKind::CueGoBack => press("cuelist/goback"),
            ActionKind::CueNext => press("cuelist/next"),
            ActionKind::CuePrevious => press("cuelist/prev"),
            ActionKind::CuePause => press("cuelist/toggle"),
            ActionKind::CueStop => press("cuelist/stop"),
            ActionKind::Black => press("noir"),
            ActionKind::ResetDrops => press("output/drops/reset"),
            _ => None,
        }
    }
}

/// Télécommandes de cette machine (fichier remote.json), comme les préférences de JingleStar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct RemoteSettings {
    pub midi: MidiSettings,
    pub console: ConsoleSettings,
    pub m32: M32Settings,
    pub mappings: Vec<Mapping>,
}

pub(crate) fn settings_path() -> Option<std::path::PathBuf> {
    crate::project::APP.config_file("remote.json")
}

impl RemoteSettings {
    pub fn load() -> Self {
        settings_path()
            .and_then(|p| star_core::prefs::load(&p))
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Some(p) = settings_path() {
            let _ = star_core::prefs::save(&p, self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(n: u8, v: u8) -> InputEvent {
        InputEvent::Note {
            channel: 0,
            note: n,
            velocity: v,
        }
    }

    #[test]
    fn note_go_on_press_only() {
        let m = Mapping {
            trigger: Trigger::Note {
                channel: 0,
                note: 36,
            },
            action: ActionKind::CueGo,
        };
        assert!(m.matches(&note(36, 100)));
        assert_eq!(
            m.command(&note(36, 100), |_| false).map(|c| c.path),
            Some("cuelist/go".into())
        );
        assert!(m.command(&note(36, 0), |_| false).is_none());
    }

    #[test]
    fn program_change_picks_item() {
        let m = Mapping {
            trigger: Trigger::Program {
                channel: 0,
                program: 0,
            },
            action: ActionKind::LecteurItem,
        };
        let ev = InputEvent::Program {
            channel: 0,
            program: 4,
        };
        assert!(m.matches(&ev));
        let c = m.command(&ev, |_| false).unwrap();
        assert_eq!(c.path, "lecteur/goto");
        assert_eq!(c.f64(), Some(5.0));
    }

    #[test]
    fn note_toggles_shuffle() {
        let m = Mapping {
            trigger: Trigger::Note {
                channel: 0,
                note: 1,
            },
            action: ActionKind::LecteurShuffle,
        };
        assert!(m.command(&note(1, 90), |_| false).unwrap().flag());
        assert!(!m.command(&note(1, 90), |_| true).unwrap().flag());
    }
}
