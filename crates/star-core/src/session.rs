//! Session restaurée au lancement : jamais perdue (copie de secours, fichier illisible mis de
//! côté) et copiée chaque jour de lancement dans « sauvegardes ». Repris de JingleStar.

use std::path::{Path, PathBuf};

use crate::document::{load, load_checked, with_suffix, Document};
use crate::i18n::tr;
use crate::log;

/// Résultat du chargement de la session au lancement.
pub struct SessionLoad<D> {
    pub project: D,
    /// Message à afficher bien en vue : session réparée, illisible, copie de secours utilisée.
    pub alert: Option<String>,
}

/// Charge la session sans jamais perdre le fichier : une session illisible est mise de côté
/// (« session-illisible-<date>.json ») au lieu d'être écrasée, et la copie `.bak` prend le relais.
pub fn load_session<D: Document>(path: &Path) -> SessionLoad<D> {
    let bak = with_suffix(path, ".bak");
    if !path.exists() {
        // Arrêt brutal entre les deux renommages de la sauvegarde : la copie est complète.
        if let Ok(p) = load::<D>(&bak) {
            return SessionLoad {
                project: p,
                alert: None,
            };
        }
        return SessionLoad {
            project: D::default(),
            alert: None,
        };
    }
    let aside = || {
        let name = format!("session-illisible-{}.json", log::now(true));
        let dest = path.with_file_name(name);
        std::fs::copy(path, &dest).ok().map(|_| dest)
    };
    // Fichier pris un instant par un autre programme (antivirus, synchronisation) : on attend
    // un peu avant de le croire illisible.
    let mut res = load_checked::<D>(path);
    for _ in 0..10 {
        if !res.as_ref().err().is_some_and(is_io_error) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        res = load_checked::<D>(path);
    }
    match res {
        Ok((p, false)) => SessionLoad {
            project: p,
            alert: None,
        },
        Ok((p, true)) => {
            let kept = aside();
            let msg = format!(
                "{}{}",
                tr(
                    "La session contenait des valeurs invalides : elles ont repris leur réglage par défaut.",
                    "The session contained invalid values: they were reset to their defaults."
                ),
                kept.map(|k| format!(" {} {}", tr("Original gardé :", "Original kept:"), k.display())).unwrap_or_default()
            );
            log::write(&msg);
            SessionLoad {
                project: p,
                alert: Some(msg),
            }
        }
        Err(e) => {
            // Illisible par le disque (pas par son contenu) : le fichier reste en place, on ne le
            // retire que s'il est mal formé et que sa copie a réussi.
            let kept = if is_io_error(&e) { None } else { aside() };
            if kept.is_some() {
                let _ = std::fs::remove_file(path);
            }
            let kept = kept
                .map(|k| format!(" {} {}", tr("Fichier gardé :", "File kept:"), k.display()))
                .unwrap_or_default();
            let (project, msg) = match load::<D>(&bak) {
                Ok(p) => (
                    p,
                    format!(
                        "{} ({e}). {}{kept}",
                        tr("Session illisible", "Unreadable session"),
                        tr(
                            "La copie de secours précédente a été chargée.",
                            "The previous backup copy was loaded."
                        )
                    ),
                ),
                Err(_) => (
                    D::default(),
                    format!(
                        "{} ({e}). {}{kept}",
                        tr("Session illisible", "Unreadable session"),
                        tr(
                            "Aucune copie de secours lisible : projet vierge.",
                            "No readable backup: blank project."
                        )
                    ),
                ),
            };
            log::write(&msg);
            SessionLoad {
                project,
                alert: Some(msg),
            }
        }
    }
}

/// Erreur de lecture du disque (fichier verrouillé, droits), et non contenu mal formé.
fn is_io_error(e: &anyhow::Error) -> bool {
    e.downcast_ref::<std::io::Error>().is_some()
}

/// Au premier lancement du jour, garde une copie datée de la session dans « sauvegardes » (les
/// 5 derniers jours de lancement ; plusieurs lancements le même jour ne font pas tourner les copies).
pub fn snapshot_session(path: &Path) {
    let Some(dir) = path.parent().map(|d| d.join("sauvegardes")) else {
        return;
    };
    if !path.exists() || std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let stamp = log::now(true);
    let today = format!("session-{}", &stamp[..8]);
    let list = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "json"))
                    .collect()
            })
            .unwrap_or_default()
    };
    if list(&dir).iter().any(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(&today))
    }) {
        return;
    }
    let _ = std::fs::copy(path, dir.join(format!("session-{stamp}.json")));
    let mut old = list(&dir);
    old.sort();
    let n = old.len().saturating_sub(5);
    for p in &old[..n] {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
    #[allow(dead_code)] // type de document des essais, jamais construit directement
    struct Doc {}

    impl Document for Doc {
        fn media_paths(&mut self) -> Vec<&mut PathBuf> {
            Vec::new()
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("star-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn one_snapshot_per_day() {
        let d = dir("snap");
        let session = d.join("session.json");
        std::fs::write(&session, "{}").unwrap();
        snapshot_session(&session);
        snapshot_session(&session);
        assert_eq!(
            std::fs::read_dir(d.join("sauvegardes")).unwrap().count(),
            1,
            "un seul par jour"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Session verrouillée par un autre programme : elle n'est ni supprimée ni mise de côté.
    #[cfg(windows)]
    #[test]
    fn locked_session_is_not_deleted() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("lock");
        let f = d.join("session.json");
        std::fs::write(&f, "{}").unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&f)
            .unwrap();
        let s = load_session::<Doc>(&f);
        assert!(s.alert.is_some());
        drop(lock);
        assert!(f.exists(), "session gardée");
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            1,
            "rien mis de côté"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn atomic_write_keeps_a_backup() {
        let d = dir("bak");
        let f = d.join("s.json");
        crate::document::write_atomic(&f, b"1", true).unwrap();
        crate::document::write_atomic(&f, b"2", true).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"2");
        assert_eq!(std::fs::read(with_suffix(&f, ".bak")).unwrap(), b"1");
        let _ = std::fs::remove_dir_all(&d);
    }
}
