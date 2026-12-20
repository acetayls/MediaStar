//! Marquage du manque : un cue dont le média est introuvable (fichier déplacé, supprimé, disque
//! débranché), ou dont l'écran ou la sortie son manque, est signalé directement dans la liste.
//!
//! Un média que la sortie n'a pas pu lire (fichier abîmé, format non pris en charge) est marqué
//! de même, jusqu'au prochain essai de le lire.
//!
//! Le disque n'est jamais lu pendant le dessin : la présence des médias est relevée en tâche de
//! fond toutes les 2 s (un disque réseau lent ne fige pas la régie).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use star_core::i18n::tr;

use crate::link::OutputState;
use crate::prefs::MachinePrefs;

const PERIOD: Duration = Duration::from_secs(2);

/// Présence des médias d'une liste, relevée en tâche de fond.
#[derive(Default)]
pub struct Presence {
    /// Chemin → présent sur le disque.
    known: HashMap<PathBuf, bool>,
    asked: Option<Instant>,
    rx: Option<mpsc::Receiver<HashMap<PathBuf, bool>>>,
}

impl Presence {
    /// Média introuvable au dernier relevé (un chemin pas encore relevé n'est pas signalé).
    pub fn missing(&self, p: &Path) -> bool {
        self.known.get(p) == Some(&false)
    }

    /// À appeler à chaque image avec les médias de la liste : relance un relevé toutes les 2 s,
    /// ou tout de suite quand un média nouveau arrive dans la liste.
    pub fn watch<'a>(&mut self, ctx: &egui::Context, paths: impl Iterator<Item = &'a Path>) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(m) => {
                    if m != self.known {
                        ctx.request_repaint();
                    }
                    self.known = m;
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.rx = None,
            }
        }
        let paths: Vec<&Path> = paths.collect();
        let new = paths.iter().any(|p| !self.known.contains_key(*p));
        if !new && self.asked.is_some_and(|t| t.elapsed() < PERIOD) {
            ctx.request_repaint_after(
                PERIOD.saturating_sub(self.asked.map(|t| t.elapsed()).unwrap_or_default()),
            );
            return;
        }
        let list: Vec<PathBuf> = paths.into_iter().map(Path::to_path_buf).collect();
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("medias-presents".into())
            .spawn(move || {
                let _ = tx.send(
                    list.into_iter()
                        .map(|p| {
                            // Une source NDI n'est pas un fichier : jamais « introuvable » ici.
                            let here = p.to_str().is_some_and(|s| s.starts_with(crate::output::ndi_in::SCHEME)) || p.exists();
                            (p, here)
                        })
                        .collect(),
                );
            });
        self.asked = Some(Instant::now());
        if spawned.is_ok() {
            self.rx = Some(rx);
        }
        ctx.request_repaint_after(PERIOD);
    }
}

/// Sorties choisies dans les Préférences mais absentes (nom de l'écran, de la sortie son).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct OutputGaps {
    pub screen: Option<String>,
    pub audio: Option<String>,
}

static GAPS: Mutex<Option<OutputGaps>> = Mutex::new(None);

/// Médias que la sortie n'a pas pu lire, tels qu'envoyés (chemin du cue).
static UNREADABLE: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// La sortie n'a pas pu lire ce média.
pub fn set_unreadable(p: &Path, bad: bool) {
    let mut g = UNREADABLE.lock().unwrap_or_else(|e| e.into_inner());
    let set = g.get_or_insert_with(HashSet::new);
    if bad {
        set.insert(p.to_path_buf());
    } else {
        set.remove(p);
    }
}

pub fn unreadable(p: &Path) -> bool {
    UNREADABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(p))
}

impl OutputGaps {
    /// Écran demandé absent de la liste des écrans, sortie son demandée absente de la liste des
    /// sorties (listes vides : la sortie ne les a pas encore données, rien n'est signalé).
    pub fn of(prefs: &MachinePrefs, s: &OutputState) -> Self {
        let screen = prefs
            .screen
            .clone()
            .filter(|n| !s.monitors.is_empty() && !s.monitors.iter().any(|m| &m.name == n));
        let audio = prefs.audio_device.clone().filter(|n| {
            !s.audio_devices.is_empty() && !s.audio_devices.iter().any(|(d, _)| d == n)
        });
        Self {
            screen: screen.map(|n| crate::display_names::label(&n)),
            audio,
        }
    }
}

/// Retenu par la fenêtre à chaque image, lu par les listes (qui n'ont pas les Préférences).
pub fn set_gaps(prefs: &MachinePrefs, s: &OutputState) {
    *GAPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(OutputGaps::of(prefs, s));
}

pub fn gaps() -> OutputGaps {
    GAPS.lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Ce qui manque à un cue, en clair (infobulle), ou None s'il est complet.
/// `media` : le fichier à lire (pour un cue Texte : son image de fond, s'il en a une) ;
/// `picture` / `sound` : le cue montre une image, fait du son.
pub fn describe(
    media: Option<&Path>,
    media_missing: bool,
    picture: bool,
    sound: bool,
    g: &OutputGaps,
) -> Option<String> {
    let mut v: Vec<String> = Vec::new();
    let p = media.map(|p| p.display().to_string()).unwrap_or_default();
    if media_missing {
        v.push(format!(
            "{}\n{p}",
            tr(
                "Média introuvable (déplacé, supprimé ou disque débranché) :",
                "Media not found (moved, deleted or drive unplugged):"
            )
        ));
    } else if media.is_some_and(unreadable) {
        v.push(format!("{}\n{p}", tr("Média illisible (fichier abîmé ou format non pris en charge) : la sortie n'a rien pu en montrer.", "Unreadable media (damaged file or unsupported format): the output could not show anything of it.")));
    }
    if picture {
        if let Some(n) = &g.screen {
            v.push(format!(
                "{} {n}",
                tr("Écran de sortie absent :", "Output screen missing:")
            ));
        }
    }
    if sound {
        if let Some(n) = &g.audio {
            v.push(format!(
                "{} {n}",
                tr("Sortie son absente :", "Audio output missing:")
            ));
        }
    }
    (!v.is_empty()).then(|| v.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_cue_has_nothing_missing() {
        assert_eq!(
            describe(
                Some(Path::new("/a.mp4")),
                false,
                true,
                true,
                &OutputGaps::default()
            ),
            None
        );
    }

    #[test]
    fn gaps_only_count_for_what_the_cue_uses() {
        let g = OutputGaps {
            screen: Some("HDMI".into()),
            audio: Some("Carte".into()),
        };
        let image = describe(Some(Path::new("/a.jpg")), false, true, false, &g).unwrap();
        assert!(image.contains("HDMI") && !image.contains("Carte"));
        let son = describe(Some(Path::new("/a.wav")), false, false, true, &g).unwrap();
        assert!(son.contains("Carte") && !son.contains("HDMI"));
        let fichier = describe(
            Some(Path::new("/x/a.wav")),
            true,
            false,
            true,
            &OutputGaps::default(),
        )
        .unwrap();
        assert!(fichier.contains("/x/a.wav"));
    }

    #[test]
    fn unreadable_media_is_reported_until_cleared() {
        // Chemin propre à ce test : la liste est commune à tous les tests.
        let p = Path::new("/essai-illisible/abime.mp4");
        assert_eq!(
            describe(Some(p), false, true, true, &OutputGaps::default()),
            None
        );
        set_unreadable(p, true);
        assert!(describe(Some(p), false, true, true, &OutputGaps::default())
            .unwrap()
            .contains("abime.mp4"));
        set_unreadable(p, false);
        assert_eq!(
            describe(Some(p), false, true, true, &OutputGaps::default()),
            None
        );
    }

    #[test]
    fn empty_lists_report_nothing() {
        let prefs = MachinePrefs {
            screen: Some("HDMI".into()),
            audio_device: Some("Carte".into()),
            ..Default::default()
        };
        assert_eq!(
            OutputGaps::of(&prefs, &OutputState::default()),
            OutputGaps::default()
        );
    }
}
