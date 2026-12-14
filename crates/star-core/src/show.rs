//! Mode Show : la régie est verrouillée pendant le spectacle. Seuls restent le GO, les arrêts,
//! la pause, les volumes et les télécommandes ; l'édition, les suppressions, le glisser-déposer,
//! Nouveau / Ouvrir et les réglages attendent la sortie du mode.
//!
//! Un drapeau par processus (chaque appli tourne dans le sien, même lancée par l'exe MediaStar),
//! et un petit fichier « show.json » dans le dossier de configuration. Si l'option « Reprendre
//! le show après un arrêt inattendu » est cochée (Préférences, décochée par défaut), après un
//! arrêt brutal en mode Show l'appli repart directement sur sa session, mode Show rétabli, cue
//! en attente retrouvé, sans rien relancer.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::app::App;

static ON: AtomicBool = AtomicBool::new(false);

/// Vrai en mode Show : tout ce qui modifie le projet est refusé.
pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Entre dans le mode Show ou en sort.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Contenu de « show.json ».
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShowState {
    /// Mode Show actif.
    #[serde(default)]
    pub show: bool,
    /// L'appli tourne : remis à faux par une fermeture normale. Encore vrai au lancement
    /// suivant : l'appli s'est arrêtée brutalement (plantage, coupure de courant).
    #[serde(default)]
    pub running: bool,
    /// Cues en attente au moment de l'arrêt, propres à chaque appli (JingleStar : un par
    /// module, CueStar : la Cuelist).
    #[serde(default)]
    pub standby: Vec<usize>,
    /// Option des Préférences : reprendre le show après un arrêt inattendu (non par défaut).
    #[serde(default)]
    pub resume: bool,
}

/// Arrêt brutal en mode Show, constaté au lancement : de quoi reprendre le spectacle.
#[derive(Debug, Clone, PartialEq)]
pub struct Recovery {
    pub standby: Vec<usize>,
}

/// Le fichier « show.json » de l'appli, réécrit seulement quand son contenu change.
pub struct ShowFile {
    path: Option<PathBuf>,
    state: ShowState,
}

impl ShowFile {
    /// Lit l'état laissé par le lancement précédent, puis note que l'appli tourne. Renvoie la
    /// reprise à faire si l'appli s'était arrêtée brutalement en mode Show ; le mode Show est
    /// alors déjà rétabli.
    pub fn open(app: App) -> (Self, Option<Recovery>) {
        Self::open_at(app.config_file("show.json"))
    }

    fn open_at(path: Option<PathBuf>) -> (Self, Option<Recovery>) {
        let previous: ShowState = path
            .as_deref()
            .and_then(crate::prefs::load)
            .unwrap_or_default();
        let recovery = (previous.running && previous.show && previous.resume).then(|| Recovery {
            standby: previous.standby.clone(),
        });
        if recovery.is_some() {
            set(true);
            crate::log::write("Reprise après un arrêt inattendu en mode Show");
        }
        let mut file = Self {
            path,
            state: ShowState {
                show: recovery.is_some(),
                running: false,
                standby: previous.standby,
                resume: previous.resume,
            },
        };
        file.write(ShowState {
            running: true,
            ..file.state.clone()
        });
        (file, recovery)
    }

    /// Note le mode Show et les cues en attente (à appeler à chaque image : n'écrit que si ça change).
    pub fn update(&mut self, standby: Vec<usize>) {
        let next = ShowState {
            show: is_on(),
            running: true,
            standby,
            resume: self.state.resume,
        };
        if next != self.state {
            self.write(next);
        }
    }

    /// Option « Reprendre le show après un arrêt inattendu ».
    pub fn resume(&self) -> bool {
        self.state.resume
    }

    pub fn set_resume(&mut self, on: bool) {
        if on != self.state.resume {
            self.write(ShowState {
                resume: on,
                ..self.state.clone()
            });
        }
    }

    /// Fermeture normale : le prochain lancement ne reprendra rien.
    pub fn close(&mut self) {
        let next = ShowState {
            running: false,
            ..self.state.clone()
        };
        self.write(next);
    }

    fn write(&mut self, state: ShowState) {
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = crate::prefs::save(p, &state) {
                crate::log::warn(&format!("Mode Show : état non enregistré ({e})"));
            }
        }
        self.state = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("star-show-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("show.json")
    }

    // Le drapeau global n'est touché que par le premier test (tests en parallèle) : les autres
    // ne regardent que le fichier.
    #[test]
    fn crash_in_show_mode_is_recovered_and_normal_exit_is_not() {
        let p = temp("crash");
        let _ = std::fs::remove_file(&p);
        // Premier lancement : rien à reprendre.
        let (mut f, rec) = ShowFile::open_at(Some(p.clone()));
        assert!(rec.is_none());
        f.state.show = false;
        f.write(ShowState {
            show: true,
            running: true,
            standby: vec![3, 0],
            resume: true,
        });
        // Arrêt brutal : `close` n'est pas appelé.
        drop(f);
        let (mut f, rec) = ShowFile::open_at(Some(p.clone()));
        assert_eq!(
            rec,
            Some(Recovery {
                standby: vec![3, 0]
            })
        );
        assert!(f.state.show && f.state.running);
        // Fermeture normale, même en mode Show : rien à reprendre ensuite.
        f.close();
        let (_, rec) = ShowFile::open_at(Some(p.clone()));
        assert!(rec.is_none());
        set(false);
    }

    #[test]
    fn crash_outside_show_mode_is_not_recovered() {
        let p = temp("normal");
        crate::prefs::save(
            &p,
            &ShowState {
                show: false,
                running: true,
                standby: vec![2],
                resume: true,
            },
        )
        .unwrap();
        let (_, rec) = ShowFile::open_at(Some(p.clone()));
        assert!(rec.is_none());
        // Option décochée (par défaut) : arrêt brutal en mode Show, rien n'est repris.
        crate::prefs::save(
            &p,
            &ShowState {
                show: true,
                running: true,
                standby: vec![2],
                resume: false,
            },
        )
        .unwrap();
        let (f, rec) = ShowFile::open_at(Some(p.clone()));
        assert!(rec.is_none());
        assert!(!f.state.show && !f.resume());
    }
}
