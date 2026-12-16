//! Logique de l'application : projet, chargement des sons en arrière-plan,
//! déclenchement des jingles et enchaînement des playlists. Appelée par l'interface,
//! et par un thread de fond qui traite événements du mixeur et télécommandes même
//! quand l'interface ne dessine pas (fenêtre déplacée, réduite…).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use crossbeam_channel::{unbounded, Receiver, Sender};

use crate::audio::buffer::AudioBuffer;
use crate::audio::decode::{analyze_file, decode, Decoded};
use crate::audio::engine::{AudioEngine, DeviceInfo};
use crate::audio::loudness::{Loudness, LoudnessCache};
use crate::audio::mixer::{Region, MAX_MODULES, PLAYLIST_SLOTS};
use crate::osc::OscServer;
use crate::remote::Pickup;
use star_core::i18n::{set_lang, tr, Lang};
use star_remote::Inputs;
mod audio;
mod cues;
mod jingles;
mod loudness;
mod modules;
mod playback;
mod playlist;
mod plugins;
mod remotes;
mod session;
pub use cues::GoRuntime;
pub use plugins::{PlugAddr, SlotStatus};

use crate::project::{
    autosave_path, load_session, loudness_cache_path, snapshot_session, AudioSettings, Project,
    SoundSettings,
};

/// Sons des jingles et des cues : combien sont prêts en mémoire, lesquels sont illisibles.
#[derive(Debug, Default, Clone)]
pub struct MemoryStatus {
    pub total: usize,
    pub ready: usize,
    pub failed: Vec<String>,
    /// Sons chargés avec un avertissement (fichier abîmé ou tronqué, son très long).
    pub warnings: Vec<String>,
    /// Mémoire des sons décodés (jingles, cues et morceaux de playlist préchargés), en octets.
    pub bytes: usize,
    /// La mémoire dépasse le seuil d'alerte des préférences.
    pub over_limit: bool,
}

/// Au-delà, un jingle ou un cue est signalé : tout le son reste en mémoire.
const LONG_SOUND_SECS: f64 = 20.0 * 60.0;

#[derive(Debug, Clone, Copy)]
enum LoadKind {
    Jingle,
    /// `start` : à lancer dès que prêt ; sinon à mettre en file pour l'enchaînement.
    Playlist {
        module: usize,
        index: usize,
        generation: u64,
        start: bool,
    },
    /// Préchargement du morceau que lancera le prochain GO, pour un départ immédiat.
    Arm {
        module: usize,
    },
}

struct LoadJob {
    path: PathBuf,
    rate: u32,
    kind: LoadKind,
    /// Mesure aussi le niveau du son décodé (morceau lancé avant la fin de son analyse).
    analyze: bool,
}

struct LoadDone {
    path: PathBuf,
    rate: u32,
    kind: LoadKind,
    result: Result<Arc<AudioBuffer>, String>,
    loudness: Option<Loudness>,
    warning: Option<String>,
}

struct AnalysisDone {
    path: PathBuf,
    result: Result<Loudness, String>,
}

/// Mesure du niveau d'un morceau de playlist.
#[derive(Debug, Clone)]
pub enum Analysis {
    Pending,
    Done(Loudness),
    Failed(String),
}

/// Gain d'équilibrage d'un morceau, pour l'affichage.
#[derive(Debug, Clone)]
pub enum TrackGain {
    /// Normalisation désactivée.
    Off,
    Pending,
    /// Gain appliqué (dB), réduit ou non par la limite de crête vraie, et la mesure.
    Ready {
        db: f32,
        limited: bool,
        loudness: Loudness,
    },
    /// Son muet ou trop court : pas de gain calculable.
    Unmeasurable(Loudness),
    Failed(String),
    /// Gain réglé à la main (dB), prioritaire sur l'équilibrage.
    Manual(f32),
}

impl PlaylistRuntime {
    /// Note un morceau lancé dans l'historique (borné).
    fn remember(&mut self, index: usize) {
        if self.history.last() != Some(&index) {
            self.history.push(index);
        }
        if self.history.len() > 200 {
            self.history.remove(0);
        }
    }
}

impl TrackGain {
    /// Gain linéaire à appliquer à la lecture.
    pub fn linear(&self) -> f32 {
        match self {
            TrackGain::Ready { db, .. } | TrackGain::Manual(db) => 10f32.powf(db / 20.0),
            _ => 1.0,
        }
    }
}

/// État de lecture d'une playlist (non sauvegardé).
#[derive(Debug, Default, Clone)]
pub struct PlaylistRuntime {
    pub current: Option<usize>,
    pub playing: bool,
    /// En pause : le morceau garde sa place et reprend sans clic.
    pub paused: bool,
    /// Identifiant de la voix en cours dans le mixeur, et son emplacement.
    voice: Option<u64>,
    pub slot: usize,
    /// Morceaux déjà joués dans ce cycle (lecture aléatoire).
    played: HashSet<usize>,
    /// Morceaux lancés, du plus ancien au plus récent : « précédent » en lecture aléatoire.
    history: Vec<usize>,
    /// Morceau en file dans le mixeur (index, identifiant de voix).
    queued: Option<(usize, u64)>,
    /// Un chargement est en cours pour cette playlist.
    loading: bool,
    generation: u64,
    pub duration: Option<f64>,
    /// Morceau déjà décodé que lancera le prochain GO (chemin, taux, son).
    armed: Option<(PathBuf, u32, Arc<AudioBuffer>)>,
    /// Préchargement en cours (chemin).
    arming: Option<PathBuf>,
    /// Échecs de lecture consécutifs : au bout d'un tour de liste, la playlist s'arrête.
    failures: usize,
}

/// Lancement gardé pendant l'ouverture de la sortie audio (voir `Controller::defer`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Deferred {
    Jingle(usize, usize, Option<usize>),
    Cue(usize, usize, Option<usize>),
    Playlist(usize, usize),
}

pub struct Controller {
    pub project: Project,
    pub engine: AudioEngine,
    pub device: Option<DeviceInfo>,
    pub device_error: Option<String>,
    /// Sortie audio perdue (flux arrêté) : reconnexion automatique en cours.
    pub device_lost: bool,
    /// Ouverture du périphérique en cours, en tâche de fond ; `true` : reconnexion automatique.
    opening: Option<(Receiver<Result<DeviceInfo, String>>, bool)>,
    /// Lancements demandés pendant l'ouverture : le nouveau mixeur jetterait leurs commandes.
    /// Rejoués dès la sortie ouverte (ou son ouverture abandonnée).
    deferred: Vec<Deferred>,
    next_reconnect: Instant,
    /// Dernier compteur d'appels du callback audio vu, et quand il a bougé.
    heartbeat: (u64, Instant),
    pub status: Option<String>,
    /// Message important, affiché en bandeau jusqu'à ce qu'on le ferme (session réparée…).
    pub alert: Option<String>,
    /// Fichier de session (sauvegarde automatique) ; aucun pendant les tests.
    autosave: Option<PathBuf>,
    pub playlists: [PlaylistRuntime; MAX_MODULES],
    /// Conduites des modules GO.
    pub gos: [GoRuntime; MAX_MODULES],
    /// Sons de jingles décodés au taux du périphérique.
    cache: HashMap<PathBuf, Arc<AudioBuffer>>,
    loading: HashSet<PathBuf>,
    pub load_errors: HashMap<PathBuf, String>,
    pub load_warnings: HashMap<PathBuf, String>,
    /// Date de modification des sons chargés : un fichier remplacé sur le disque est relu.
    stamps: HashMap<PathBuf, Option<SystemTime>>,
    last_file_check: Instant,
    /// Dates des fichiers relevées en tâche de fond (un disque USB en veille ou un partage lent
    /// ne retient pas le contrôleur, donc ni le GO MIDI ni l'OSC).
    file_dates: Option<crossbeam_channel::Receiver<HashMap<PathBuf, Option<SystemTime>>>>,
    /// Médias des modules introuvables au dernier relevé (jingles, cues, morceaux) : signalés
    /// dans les listes (marquage du manque).
    pub missing: HashSet<PathBuf>,
    /// Jingles cliqués avant la fin de leur chargement.
    /// Jingles à lancer dès leur chargement, avec leur position de départ (None : le début).
    pending_play: HashMap<(usize, usize), Option<usize>>,
    jobs: Sender<LoadJob>,
    /// File prioritaire : sons attendus tout de suite (clic, GO, départ de playlist),
    /// servie avant les préchargements.
    urgent: Sender<LoadJob>,
    /// Sons déjà envoyés dans la file prioritaire.
    urgent_sent: HashSet<PathBuf>,
    done: Receiver<LoadDone>,
    next_voice: u64,
    dirty: bool,
    last_change: Instant,
    pub project_path: Option<PathBuf>,
    /// Dernier projet ouvert ou enregistré (écran d'accueil), même après « Nouveau ».
    pub recent_project: Option<PathBuf>,
    /// Modifications du projet pas encore enregistrées dans `project_path`.
    pub modified: bool,
    keep_awake: star_core::keep_awake::SleepGuard,
    rng: u64,
    repaint: Arc<dyn Fn() + Send + Sync>,
    /// Mesures de niveau des morceaux de playlist, et leur cache disque.
    analysis: HashMap<PathBuf, Analysis>,
    loudness_cache: LoudnessCache,
    cache_dirty: bool,
    last_cache_save: Instant,
    analysis_jobs: Sender<PathBuf>,
    analysis_done: Receiver<AnalysisDone>,
    /// Pilotage OSC, s'il est activé dans les préférences.
    pub osc: Option<OscServer>,
    last_osc_publish: Instant,
    /// Niveaux affichés par les vumètres (dB, G et D), envoyés aux abonnés OSC.
    pub meters_db: [[f32; 2]; MAX_MODULES],
    last_levels_sent: Instant,
    /// Télécommandes : entrée MIDI, consoles Yamaha et Midas, apprentissage.
    pub inputs: Inputs,
    /// Reprise en douceur des volumes, par assignation.
    pickup: HashMap<usize, Pickup>,
    /// Dernier déclenchement de chaque jingle, pour le délai anti double-GO.
    last_trigger: HashMap<(usize, usize), Instant>,
    /// Plugins VST3 : hôtes des modules et liste des plugins installés.
    pub plugins: plugins::PluginRack,
}

impl Controller {
    pub fn new(repaint: impl Fn() + Send + Sync + 'static) -> Self {
        let autosave = autosave_path();
        let (project, alert) = match autosave.as_deref() {
            Some(p) => {
                // Premier lancement (ni session ni copie) : Playlist, Jingles.
                let first = !p.exists() && !star_core::document::with_suffix(p, ".bak").exists();
                let s = load_session(p);
                if s.alert.is_none() {
                    snapshot_session(p);
                }
                let project = if first { Project::starter() } else { s.project };
                (project, s.alert)
            }
            None => (Project::starter(), None),
        };
        let mut project = project;
        // Préférences de la machine (carte son, télécommandes…) et dernier projet enregistré.
        let machine = autosave
            .as_deref()
            .and_then(|p| MachinePrefs::load(&machine_path(p)));
        let mut last_project = None;
        let mut recent = None;
        if let Some(m) = machine {
            project.audio = m.audio;
            project.preferences = m.preferences;
            recent = m.recent_project.or_else(|| m.project_path.clone());
            last_project = m.project_path;
        }
        let mut c = Self::with_project(project, autosave, repaint);
        c.project_path = last_project;
        c.recent_project = recent;
        c.alert = alert;
        c.open_device();
        c.restart_osc();
        c.restart_midi();
        c.restart_console();
        c.restart_m32();
        c.analyze_playlists();
        c
    }

    /// Contrôleur sans périphérique ni télécommande ouverts (tests, et base de `new`).
    fn with_project(
        project: Project,
        autosave: Option<PathBuf>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let (urgent, jobs, done) = spawn_loaders(repaint.clone());
        let (analysis_jobs, analysis_done) = spawn_analyzers(repaint.clone());
        let inputs = Inputs::new(crate::project::APP, repaint.clone());
        let mut c = Self {
            project,
            engine: AudioEngine::new(),
            device: None,
            device_error: None,
            device_lost: false,
            opening: None,
            deferred: Vec::new(),
            next_reconnect: Instant::now(),
            heartbeat: (0, Instant::now()),
            status: None,
            alert: None,
            autosave,
            playlists: Default::default(),
            gos: Default::default(),
            cache: HashMap::new(),
            loading: HashSet::new(),
            load_errors: HashMap::new(),
            load_warnings: HashMap::new(),
            stamps: HashMap::new(),
            last_file_check: Instant::now(),
            file_dates: None,
            missing: HashSet::new(),
            pending_play: HashMap::new(),
            jobs,
            urgent,
            urgent_sent: HashSet::new(),
            done,
            next_voice: 1,
            dirty: false,
            last_change: Instant::now(),
            project_path: None,
            recent_project: None,
            modified: false,
            keep_awake: Default::default(),
            rng: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64 | 1)
                .unwrap_or(0x9E37_79B9_7F4A_7C15),
            repaint,
            analysis: HashMap::new(),
            loudness_cache: loudness_cache_path()
                .map(|p| LoudnessCache::load(&p))
                .unwrap_or_default(),
            cache_dirty: false,
            last_cache_save: Instant::now(),
            analysis_jobs,
            analysis_done,
            osc: None,
            last_osc_publish: Instant::now(),
            meters_db: [[-120.0; 2]; MAX_MODULES],
            last_levels_sent: Instant::now(),
            inputs,
            pickup: HashMap::new(),
            last_trigger: HashMap::new(),
            plugins: Default::default(),
        };
        for rt in c.playlists.iter_mut() {
            rt.slot = PLAYLIST_SLOTS[0];
        }
        set_lang(c.project.preferences.language);
        c
    }

    fn rate(&self) -> u32 {
        self.device
            .as_ref()
            .map(|d| d.sample_rate)
            .unwrap_or(48_000)
    }

    pub fn output_pairs(&self) -> usize {
        self.device
            .as_ref()
            .map(|d| (d.channels / 2).max(1))
            .unwrap_or(1)
    }

    /// Défaut du média pour l'infobulle et le marquage des éléments.
    pub fn media_lack(&self, path: Option<&Path>) -> Option<String> {
        let mut v: Vec<String> = Vec::new();
        if let Some(p) = path.filter(|p| self.missing.contains(*p)) {
            v.push(format!(
                "{}\n{}",
                tr(
                    "Média introuvable (déplacé, supprimé ou disque débranché) :",
                    "Media not found (moved, deleted or drive unplugged):"
                ),
                p.display()
            ));
        } else if let Some(e) = path.and_then(|p| self.load_errors.get(p)) {
            v.push(format!(
                "{} {e}",
                tr("Fichier illisible :", "Unreadable file:")
            ));
        }
        (!v.is_empty()).then(|| v.join("\n\n"))
    }

    /// Le projet a changé : sauvegarde de la session, et projet ouvert marqué modifié.
    fn mark_dirty(&mut self) {
        self.mark_prefs_dirty();
        self.modified = true;
    }

    /// Une préférence de la machine a changé : sauvegarde de la session seulement.
    fn mark_prefs_dirty(&mut self) {
        self.dirty = true;
        self.last_change = Instant::now();
    }

    fn voice_id(&mut self) -> u64 {
        self.next_voice += 1;
        self.next_voice
    }

    pub fn anything_playing(&self) -> bool {
        (0..MAX_MODULES).any(|m| {
            (0..crate::audio::mixer::SLOTS).any(|s| self.engine.telemetry.position(m, s).is_some())
        })
    }

    pub fn set_language(&mut self, lang: Lang) {
        self.project.preferences.language = lang;
        set_lang(lang);
        self.mark_prefs_dirty();
    }

    /// Parts de largeur des modules (réglées en glissant la séparation entre deux modules).
    pub fn set_module_widths(&mut self, widths: &[f32]) {
        for (m, w) in widths.iter().enumerate().take(MAX_MODULES) {
            self.project.modules[m].width = w.clamp(0.05, 20.0);
        }
        self.mark_dirty();
    }

    pub fn set_memory_warn_mb(&mut self, mb: u32) {
        self.project.preferences.memory_warn_mb = mb;
        self.mark_prefs_dirty();
    }

    pub fn set_prevent_sleep(&mut self, on: bool) {
        self.project.preferences.prevent_sleep = on;
        self.mark_prefs_dirty();
    }

    /// Bloque la mise en veille tant qu'un son joue (si l'option est active).
    fn update_keep_awake(&mut self) {
        let want = self.project.preferences.prevent_sleep && self.anything_playing();
        if let Some(e) = self.keep_awake.update(
            want,
            tr("Lecture audio en cours", "Audio playback in progress"),
            "JingleStar",
            "com.acetayls.jinglestar",
        ) {
            self.status = Some(format!(
                "{} : {e}",
                tr("Anti-veille indisponible", "Sleep prevention unavailable")
            ));
        }
    }
}

/// Convertit les points d'un son (secondes) en zone de lecture (images).
pub fn sound_region(j: &SoundSettings, buf: &AudioBuffer) -> Region {
    let sr = buf.sample_rate as f64;
    let (start, ls, le, end) = j.markers(buf.duration_secs());
    let f = |t: f64| (t * sr).round() as usize;
    Region {
        start: f(start),
        end: f(end),
        looping: j.looping.then(|| (f(ls), f(le))),
        fade_in: f(j.fade_in.max(0.0)),
        fade_out: f(j.fade_out.max(0.0)),
    }
}

/// Fichiers audio d'un dossier et de ses sous-dossiers, triés par nom dans chaque dossier.
fn collect_audio(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    for p in entries {
        if crate::audio::decode::is_hidden(&p) {
            continue;
        }
        if p.is_dir() {
            collect_audio(&p, out);
        } else if crate::audio::decode::is_playable_audio(&p) {
            out.push(p);
        }
    }
}

/// Préférences propres à cet ordinateur, gardées à part du projet : ouvrir un projet venu
/// d'une autre machine ne change ni la carte son ni les télécommandes.
#[derive(serde::Serialize, serde::Deserialize)]
struct MachinePrefs {
    audio: AudioSettings,
    preferences: crate::project::Preferences,
    #[serde(default)]
    project_path: Option<PathBuf>,
    /// Dernier projet ouvert ou enregistré, proposé à l'accueil (gardé après « Nouveau »).
    /// Absent du fichier tant qu'il est vide : format de machine.json inchangé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recent_project: Option<PathBuf>,
}

impl MachinePrefs {
    fn load(path: &Path) -> Option<Self> {
        let mut m: Self = star_core::prefs::load(path)?;
        // Mêmes garde-fous que le projet (valeurs aberrantes).
        let mut p = Project {
            preferences: m.preferences,
            ..Project::default()
        };
        p.sanitize();
        m.preferences = p.preferences;
        Some(m)
    }

    fn save(&self, path: &Path) -> anyhow::Result<()> {
        star_core::prefs::save(path, self)
    }
}

fn machine_path(session: &Path) -> PathBuf {
    session.with_file_name("machine.json")
}

/// Exécute `f` en rattrapant une panique, rendue comme une erreur (déjà inscrite au journal).
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err(tr(
            "le décodeur a planté sur ce fichier",
            "the decoder crashed on this file",
        )
        .to_string())
    })
}

/// Volume reçu de l'extérieur (OSC, télécommande, saisie) : `None` s'il n'est pas un nombre,
/// sinon ramené dans `range`.
pub fn clean_db(db: f32, range: (f32, f32)) -> Option<f32> {
    db.is_finite().then(|| db.clamp(range.0, range.1))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Pool de threads de décodage, avec deux files : prioritaire et préchargement.
/// La mesure de niveau éventuelle (morceau lancé avant la fin de son analyse) reste faite
/// avant de rendre le son : il part ainsi tout de suite au bon niveau, sans saut de volume.
fn spawn_loaders(
    repaint: Arc<dyn Fn() + Send + Sync>,
) -> (Sender<LoadJob>, Sender<LoadJob>, Receiver<LoadDone>) {
    let (urgent_tx, urgent_rx) = unbounded::<LoadJob>();
    let (job_tx, job_rx) = unbounded::<LoadJob>();
    let (done_tx, done_rx) = unbounded::<LoadDone>();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 4);
    for i in 0..workers {
        let urgent_rx = urgent_rx.clone();
        let job_rx = job_rx.clone();
        let done_tx = done_tx.clone();
        let repaint = repaint.clone();
        std::thread::Builder::new()
            .name(format!("decoder-{i}"))
            .spawn(move || {
                loop {
                    let job = match urgent_rx.try_recv() {
                        Ok(j) => j,
                        Err(_) => crossbeam_channel::select! {
                            recv(urgent_rx) -> j => match j { Ok(j) => j, Err(_) => break },
                            recv(job_rx) -> j => match j { Ok(j) => j, Err(_) => break },
                        },
                    };
                    // Un fichier qui fait planter le décodeur donne une erreur normale :
                    // le thread continue de servir les chargements suivants.
                    let decoded = guarded(|| {
                        decode(&job.path, job.rate, job.analyze).map_err(|e| e.to_string())
                    });
                    let (result, loudness, warning) = match decoded {
                        Ok(Decoded {
                            buffer,
                            loudness,
                            warning,
                        }) => (Ok(Arc::new(buffer)), loudness, warning),
                        Err(e) => (Err(e), None, None),
                    };
                    let _ = done_tx.send(LoadDone {
                        path: job.path,
                        rate: job.rate,
                        kind: job.kind,
                        result,
                        loudness,
                        warning,
                    });
                    repaint();
                }
            })
            .expect("thread de décodage");
    }
    (urgent_tx, job_tx, done_rx)
}

/// Threads de mesure du niveau des morceaux, séparés du décodage pour ne jamais
/// retarder le chargement d'un son à jouer.
fn spawn_analyzers(
    repaint: Arc<dyn Fn() + Send + Sync>,
) -> (Sender<PathBuf>, Receiver<AnalysisDone>) {
    let (job_tx, job_rx) = unbounded::<PathBuf>();
    let (done_tx, done_rx) = unbounded::<AnalysisDone>();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get() / 2)
        .unwrap_or(1)
        .clamp(1, 2);
    for i in 0..workers {
        let job_rx = job_rx.clone();
        let done_tx = done_tx.clone();
        let repaint = repaint.clone();
        std::thread::Builder::new()
            .name(format!("loudness-{i}"))
            .spawn(move || {
                for path in job_rx {
                    let result = guarded(|| analyze_file(&path).map_err(|e| e.to_string()));
                    let _ = done_tx.send(AnalysisDone { path, result });
                    repaint();
                }
            })
            .expect("thread de mesure");
    }
    (job_tx, done_rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::buffer::AudioBuffer;
    use crate::audio::mixer::{is_playlist_slot, Event, JINGLE_SLOTS};
    use crate::osc::OscCommand;
    use crate::project::{Cue, CueFollow, JingleSlot, ModuleMode};
    use std::time::Duration;

    fn headless(project: Project) -> Controller {
        Controller::with_project(project, None, || {})
    }

    fn wait_until(c: &mut Controller, mut done: impl FnMut(&Controller) -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(10) {
            c.poll();
            if done(c) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn machine_prefs_format_is_stable() {
        let p = crate::project::golden::sample_project();
        let m = MachinePrefs {
            audio: p.audio,
            preferences: p.preferences,
            project_path: Some("/spectacles/gala.jinglestar".into()),
            recent_project: None,
        };
        crate::project::golden::check("machine-0.1.4.json", serde_json::to_value(&m).unwrap());
        let dir = std::env::temp_dir().join(format!("jinglestar-machine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = machine_path(&dir.join("session.json"));
        assert_eq!(f, dir.join("machine.json"));
        m.save(&f).unwrap();
        let back = MachinePrefs::load(&f).unwrap();
        crate::project::golden::check("machine-0.1.4.json", serde_json::to_value(&back).unwrap());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn opening_a_project_keeps_playlists_on_playlist_slots() {
        let mut c = headless(Project::default());
        assert!(c.playlists.iter().all(|rt| is_playlist_slot(rt.slot)));
        c.replace_project(Project::default(), None);
        assert!(
            c.playlists.iter().all(|rt| is_playlist_slot(rt.slot)),
            "après l'ouverture d'un projet, une playlist ne doit pas jouer sur un pad de jingle"
        );
    }

    #[test]
    fn missing_audio_output_does_not_mark_a_media_as_missing() {
        let mut c = headless(Project::default());
        c.device = Some(DeviceInfo {
            host: "test".into(),
            name: "test".into(),
            channels: 2,
            sample_rate: 48_000,
            wanted_missing: Some("interface absente".into()),
        });
        let path = std::env::temp_dir().join(format!(
            "jinglestar-media-lack-{}-{}.wav",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        std::fs::write(&path, b"present").unwrap();

        assert!(c.device.as_ref().unwrap().wanted_missing.is_some());
        assert!(c.media_lack(Some(&path)).is_none());

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn looping_playlist_of_unreadable_files_stops() {
        let mut p = Project::default();
        p.modules[0].mode = ModuleMode::Playlist;
        p.modules[0].playlist.looping = true;
        p.modules[0].playlist.tracks = vec![
            "/introuvable/a.wav".into(),
            "/introuvable/b.wav".into(),
            "/introuvable/c.wav".into(),
        ];
        let mut c = headless(p);
        c.playlist_play(0, 0);
        assert!(c.playlists[0].playing);
        assert!(
            wait_until(&mut c, |c| !c.playlists[0].playing),
            "la playlist s'arrête après un tour d'échecs"
        );
        assert!(c
            .status
            .as_deref()
            .unwrap_or("")
            .contains(tr("aucun morceau lisible", "no readable track")));
        // Plus aucun chargement ne repart tout seul.
        std::thread::sleep(Duration::from_millis(100));
        c.poll();
        assert!(!c.playlists[0].loading && !c.playlists[0].playing);
    }

    #[test]
    fn removing_a_track_keeps_the_queue_in_step() {
        let mut p = Project::default();
        p.modules[0].mode = ModuleMode::Playlist;
        p.modules[0].playlist.tracks = (0..4)
            .map(|i| PathBuf::from(format!("/m/{i}.wav")))
            .collect();
        let mut c = headless(p);
        // Morceau 2 en cours, morceau 3 en file.
        let rt = &mut c.playlists[0];
        (rt.playing, rt.current, rt.voice, rt.queued) = (true, Some(2), Some(7), Some((3, 8)));
        let generation = rt.generation;
        c.remove_track(0, 0);
        let rt = &c.playlists[0];
        assert_eq!(rt.current, Some(1), "le morceau en cours garde sa place");
        assert_eq!(rt.queued, None, "l'ancien index en file est abandonné");
        assert!(
            rt.generation > generation && rt.loading,
            "le suivant est recalculé et rechargé"
        );
        // Relecture du dossier : le morceau en cours est retrouvé par son chemin.
        c.playlists[0].current = Some(1);
        c.project.modules[0]
            .playlist
            .tracks
            .insert(0, "/m/a.wav".into());
        let cur = c.project.modules[0].playlist.tracks.get(2).cloned();
        c.relocate_current(0, cur);
        assert_eq!(c.playlists[0].current, Some(2));
    }

    #[test]
    fn moving_a_track_keeps_the_current_one() {
        let mut p = Project::default();
        p.modules[0].mode = ModuleMode::Playlist;
        p.modules[0].playlist.tracks = (0..4)
            .map(|i| PathBuf::from(format!("/m/{i}.wav")))
            .collect();
        p.modules[0].playlist.folder = Some("/m".into());
        let mut c = headless(p);
        // Morceau 1 en cours, morceau 2 en file.
        let rt = &mut c.playlists[0];
        (rt.playing, rt.current, rt.voice, rt.queued) = (true, Some(1), Some(7), Some((2, 8)));
        let generation = rt.generation;
        // Le dernier passe juste après le morceau en cours : c'est lui le suivant.
        c.move_track(0, 3, 2);
        let names: Vec<_> = c.project.modules[0]
            .playlist
            .tracks
            .iter()
            .map(|t| t.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["0", "1", "3", "2"]);
        let rt = &c.playlists[0];
        assert_eq!(rt.current, Some(1), "le morceau en cours ne bouge pas");
        assert_eq!(rt.queued, None, "l'ancien suivant est abandonné");
        assert!(
            rt.generation > generation && rt.loading,
            "le nouveau suivant est rechargé"
        );
        assert_eq!(
            c.project.modules[0].playlist.folder, None,
            "la liste devient libre"
        );
        // Le morceau en cours lui-même, tout au début.
        c.move_track(0, 1, 0);
        assert_eq!(c.playlists[0].current, Some(0));
        // Sur place : rien ne change.
        c.move_track(0, 0, 1);
        assert_eq!(c.playlists[0].current, Some(0));
    }

    #[test]
    fn looping_track_holds_the_queue() {
        let mut p = Project::default();
        p.modules[0].mode = ModuleMode::Playlist;
        p.modules[0].playlist.tracks = (0..3)
            .map(|i| PathBuf::from(format!("/m/{i}.wav")))
            .collect();
        let mut c = headless(p);
        // Morceau 1 en cours, morceau 2 en file.
        let rt = &mut c.playlists[0];
        (rt.playing, rt.current, rt.voice, rt.queued) = (true, Some(1), Some(7), Some((2, 8)));
        c.set_track_looping(0, 1, true);
        assert!(c.track_loops(0, 1) && !c.track_loops(0, 0));
        let rt = &c.playlists[0];
        assert_eq!(
            rt.queued, None,
            "plus de suivant en file derrière un morceau en boucle"
        );
        assert!(!rt.loading, "rien n'est préchargé tant qu'il boucle");
        // Boucle retirée : le suivant habituel est rechargé.
        c.set_track_looping(0, 1, false);
        assert!(!c.track_loops(0, 1));
        assert!(c.playlists[0].loading, "le suivant est rechargé");
        // La boucle suit le fichier, pas sa place dans la liste.
        c.set_track_looping(0, 2, true);
        c.remove_track(0, 0);
        assert!(c.track_loops(0, 1));
    }

    /// Un GO pendant la réouverture de la sortie part une fois la sortie ouverte : le cue
    /// n'est pas sauté (le nouveau mixeur aurait jeté son Play).
    #[test]
    fn go_during_device_reopen_is_kept() {
        let mut p = Project::default();
        p.modules[0].mode = ModuleMode::Go;
        p.modules[0].cues = (0..2)
            .map(|i| Cue::new(format!("/show/{i}.wav").into()))
            .collect();
        let mut c = headless(p);
        let (tx, rx) = crossbeam_channel::bounded(1);
        c.opening = Some((rx, true));
        c.cue_go(0);
        c.trigger_jingle(1, 0);
        assert_eq!(c.deferred, vec![Deferred::Cue(0, 0, None)]);
        assert!(!c.cues_sounding(0), "rien lancé pendant l'ouverture");
        tx.send(Err("absente".into())).unwrap();
        c.poll_device();
        assert!(c.deferred.is_empty());
        assert!(c.cues_sounding(0), "le cue part (chargement en cours)");
    }

    #[test]
    fn jingles_move_and_swap() {
        let mut c = headless(Project::default());
        let j = |n: &str| {
            Some(JingleSlot::new(
                format!("/{n}.wav").into(),
                n.into(),
                [0; 3],
            ))
        };
        c.project.modules[0].jingles[0] = j("A");
        c.project.modules[0].jingles[1] = j("B");
        let name = |c: &Controller, m: usize, s: usize| c.jingle(m, s).map(|j| j.name.clone());
        // Vers une case vide (autre module) : déplacé.
        c.move_jingle((0, 0), (1, 5));
        assert_eq!((name(&c, 0, 0), name(&c, 1, 5)), (None, Some("A".into())));
        // Vers une case occupée : échange.
        c.move_jingle((1, 5), (0, 1));
        assert_eq!(
            (name(&c, 0, 1), name(&c, 1, 5)),
            (Some("A".into()), Some("B".into()))
        );
        // Depuis une case vide : rien ne bouge.
        c.move_jingle((0, 0), (0, 1));
        assert_eq!(name(&c, 0, 1), Some("A".into()));
    }

    #[test]
    fn non_numeric_volumes_are_ignored() {
        let mut c = headless(Project::default());
        c.set_module_volume(0, -6.0);
        c.handle_command("OSC", OscCommand::ModuleVolume(0, f32::NAN));
        assert_eq!(c.project.modules[0].volume_db, -6.0);
        c.set_module_volume(0, f32::INFINITY);
        assert_eq!(c.project.modules[0].volume_db, -6.0);
        c.project.modules[0].jingles[0] =
            Some(JingleSlot::new("/a.wav".into(), "A".into(), [0; 3]));
        c.update_jingle(0, 0, |j| j.sound.volume_db = f32::NAN);
        assert_eq!(
            c.project.modules[0].jingles[0]
                .as_ref()
                .unwrap()
                .sound
                .volume_db,
            0.0
        );
    }

    #[test]
    fn decoder_panic_becomes_an_error() {
        let r: Result<(), String> = guarded(|| panic!("fichier piégé"));
        assert!(r.is_err());
    }

    #[test]
    fn mixer_follow_on_updates_the_cue_list() {
        let mut p = Project::default();
        p.modules[0].mode = ModuleMode::Go;
        p.modules[0].cues = (0..3)
            .map(|i| Cue {
                follow: CueFollow::Continue,
                ..Cue::new(format!("/show/{i}.wav").into())
            })
            .collect();
        let mut c = headless(p);
        for i in 0..3 {
            let buf = Arc::new(AudioBuffer::from_planar(
                vec![0.1; 480],
                vec![0.1; 480],
                48_000,
            ));
            c.cache.insert(format!("/show/{i}.wav").into(), buf);
        }
        c.cue_go(0);
        assert_eq!(c.gos[0].standby, 1);
        let (s0, id0) = (0..JINGLE_SLOTS)
            .find_map(|s| c.gos[0].slots[s].map(|(_, id)| (s, id)))
            .unwrap();
        let next = c.gos[0]
            .planned
            .iter()
            .find(|p| p.after_id == id0)
            .copied()
            .expect("enchaînement confié au mixeur");
        assert_eq!(next.index, 1);
        assert_ne!(next.slot, s0);
        // Le mixeur annonce la fin du cue 1 et le départ du cue 2 sur la même image.
        c.on_event(Event::Ended {
            module: 0,
            slot: s0,
            id: id0,
            follow: Some((next.slot, next.id)),
        });
        assert_eq!(c.gos[0].slots[next.slot], Some((1, next.id)));
        assert_eq!(c.gos[0].slots[s0], None);
        assert_eq!(c.gos[0].standby, 2, "le cue en attente avance");
        // Le cue 2 prévoit à son tour le cue 3, sur un autre emplacement.
        let third = c.gos[0]
            .planned
            .iter()
            .find(|p| p.after_id == next.id)
            .copied()
            .unwrap();
        assert_eq!(third.index, 2);
        assert_ne!(third.slot, next.slot);
        // Le dernier cue n'enchaîne sur rien.
        c.on_event(Event::Ended {
            module: 0,
            slot: next.slot,
            id: next.id,
            follow: Some((third.slot, third.id)),
        });
        assert!(c.gos[0].planned.iter().all(|p| p.after_id != third.id));
    }

    #[test]
    fn go_back_stops_what_the_last_go_started_and_puts_its_cue_back() {
        let mut p = Project::default();
        p.modules[0].mode = ModuleMode::Go;
        p.modules[0].cues = (0..4)
            .map(|i| Cue::new(format!("/show/{i}.wav").into()))
            .collect();
        p.modules[0].cues[1].follow = CueFollow::Continue;
        p.preferences.double_go_ms = 0;
        let mut c = headless(p);
        for i in 0..4 {
            let buf = Arc::new(AudioBuffer::from_planar(
                vec![0.1; 480],
                vec![0.1; 480],
                48_000,
            ));
            c.cache.insert(format!("/show/{i}.wav").into(), buf);
        }
        assert!(
            !c.cue_go_back_ready(0),
            "rien à annuler avant le premier GO"
        );
        c.cue_go(0);
        let (s0, _) = (0..JINGLE_SLOTS)
            .find_map(|s| c.gos[0].slots[s].map(|(i, id)| (s, (i, id))))
            .unwrap();
        // Le GO suivant, trop tôt : cue 1 (qui enchaîne sur le cue 2).
        c.cue_go(0);
        assert_eq!(c.gos[0].standby, 2);
        let s1 = (0..JINGLE_SLOTS)
            .find(|&s| c.gos[0].slots[s].is_some_and(|(i, _)| i == 1))
            .unwrap();
        let (_, id1) = c.gos[0].slots[s1].unwrap();
        let next = c.gos[0]
            .planned
            .iter()
            .find(|p| p.after_id == id1)
            .copied()
            .expect("enchaînement prévu");
        assert_eq!(c.cue_go_back_target(0), Some(1));
        c.cue_go_back(0);
        assert_eq!(c.gos[0].standby, 1, "le cue 1 revient en attente");
        assert!(c.gos[0].stopping[s1], "le cue 1 s'arrête");
        assert!(!c.gos[0].stopping[s0], "le cue 0, lancé avant, continue");
        assert!(!c.cue_go_back_ready(0), "un seul GO BACK par GO");
        // Le mixeur avait déjà lancé la suite : elle s'éteint aussi, sans faire avancer la conduite.
        c.on_event(Event::Ended {
            module: 0,
            slot: s1,
            id: id1,
            follow: Some((next.slot, next.id)),
        });
        assert!(c.gos[0].stopping[next.slot]);
        assert_eq!(c.gos[0].standby, 1);
        assert!(
            c.gos[0].planned.iter().all(|p| p.after_id != next.id),
            "pas d'enchaînement après la suite annulée"
        );
        // Le GO suivant relance le cue 1.
        c.cue_go(0);
        assert_eq!(c.gos[0].standby, 2);
        assert_eq!(c.cue_go_back_target(0), Some(1));
    }
}
