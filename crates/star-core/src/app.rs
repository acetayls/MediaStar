//! Identité d'une appli Star et ses dossiers sur cette machine (config, cache), toujours
//! « com.acetayls.<Nom> » : les chemins existants ne changent pas.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct App {
    /// Nom affiché et nom de dossier : « JingleStar », « CueStar ».
    pub name: &'static str,
}

impl App {
    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }

    fn dirs(&self) -> Option<directories::ProjectDirs> {
        directories::ProjectDirs::from("com", "acetayls", self.name)
    }

    /// Fichier `file` du dossier de configuration (préférences, session, journal).
    pub fn config_file(&self, file: &str) -> Option<PathBuf> {
        self.dirs().map(|d| d.config_dir().join(file))
    }

    /// Fichier ou dossier `file` du dossier de cache.
    pub fn cache_file(&self, file: &str) -> Option<PathBuf> {
        self.dirs().map(|d| d.cache_dir().join(file))
    }

    /// Fichier de session restauré automatiquement au lancement.
    pub fn session_path(&self) -> Option<PathBuf> {
        self.config_file("session.json")
    }

    /// Journal de l'appli : « jinglestar.log », « cuestar.log ».
    pub fn log_path(&self) -> Option<PathBuf> {
        self.config_file(&format!("{}.log", self.name.to_lowercase()))
    }

    /// Une seule fenêtre de l'appli par session d'utilisateur : deux écriraient la même session.
    /// Verrou système sur « instance.lock », rendu par le système à la fin du processus (même
    /// après un plantage). `Err(AlreadyRunning)` : une autre fenêtre le tient. Sans dossier de
    /// configuration utilisable, pas de verrou : l'appli s'ouvre quand même.
    pub fn single_instance(&self) -> Result<Option<InstanceLock>, AlreadyRunning> {
        let Some(path) = self.config_file("instance.lock") else {
            return Ok(None);
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
        else {
            return Ok(None);
        };
        match file.try_lock() {
            Ok(()) => Ok(Some(InstanceLock { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Err(AlreadyRunning),
            Err(std::fs::TryLockError::Error(_)) => Ok(None),
        }
    }

    /// Une fenêtre de l'appli est ouverte (son verrou est tenu), sans rien prendre.
    pub fn is_running(&self) -> bool {
        matches!(self.single_instance(), Err(AlreadyRunning))
    }
}

/// Verrou d'instance unique : à garder jusqu'à la fin du processus.
pub struct InstanceLock {
    _file: std::fs::File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyRunning;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_follow_the_app_name() {
        let app = App::new("JingleStar");
        let d = directories::ProjectDirs::from("com", "acetayls", "JingleStar").unwrap();
        assert_eq!(
            app.session_path().unwrap(),
            d.config_dir().join("session.json")
        );
        assert_eq!(
            app.log_path().unwrap(),
            d.config_dir().join("jinglestar.log")
        );
        assert_eq!(
            app.cache_file("loudness.json").unwrap(),
            d.cache_dir().join("loudness.json")
        );
    }

    #[test]
    fn second_instance_is_refused() {
        let app = App::new("StarTestInstance");
        let first = app
            .single_instance()
            .expect("premier lancement")
            .expect("verrou pris");
        assert!(app.single_instance().is_err(), "second lancement refusé");
        assert!(app.is_running());
        drop(first);
        assert!(!app.is_running());
        assert!(app.single_instance().unwrap().is_some(), "verrou rendu");
        if let Some(dir) = app
            .config_file("")
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
