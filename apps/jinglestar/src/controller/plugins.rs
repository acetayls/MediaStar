//! Plugins VST3 des modules et des clips : un processus hôte par module qui a des plugins
//! (les siens ou ceux de ses jingles ou cues), relancé tout seul s'il tombe, avec les
//! réglages enregistrés dans le projet.
//!
//! Dans l'hôte, les slots 0 à 3 sont ceux du module ; ceux des clips suivent, deux par clip
//! (`star_vst3::protocol::clip_slot`), numérotés par la place du jingle ou du cue. Seuls les
//! clips du mode en cours (jingles ou GO) sont chargés.
//!
//! Le projet dit ce qui doit être chargé ; à chaque image, `poll_plugins` met les hôtes en
//! accord avec lui (chargement, retrait, contournement) et recopie dans le projet les
//! réglages faits dans les fenêtres des plugins.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use star_core::i18n::tr;
use star_vst3::client::{Health, PlugLink, PlugPort, PluginHost};
use star_vst3::protocol::{clip_of_slot, clip_slot, FromHost, ToHost};
use star_vst3::{PluginInfo, PluginRef, SlotState};

use super::Controller;
use crate::audio::mixer::Command;
use crate::audio::mixer::{JINGLE_SLOTS, MAX_MODULES, PLUGIN_LANES};
use crate::project::{ModuleMode, PluginSlot, CLIP_PLUGIN_SLOTS, MODULE_PLUGIN_SLOTS};

/// Où se trouve un slot de plugin dans un module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlugAddr {
    /// Slot du module (0 à 3).
    Module(usize),
    /// Slot `slot` (0 ou 1) du clip `clip` : jingle en mode jingles, cue en mode GO.
    Clip { clip: usize, slot: usize },
}

impl PlugAddr {
    /// Numéro du slot dans l'hôte.
    fn host_slot(self) -> usize {
        match self {
            PlugAddr::Module(s) => s,
            PlugAddr::Clip { clip, slot } => clip_slot(MODULE_PLUGIN_SLOTS, clip as u32 + 1, slot),
        }
    }

    fn from_host_slot(slot: usize) -> Self {
        match clip_of_slot(MODULE_PLUGIN_SLOTS, slot) {
            None => PlugAddr::Module(slot),
            Some((chain, j)) => PlugAddr::Clip {
                clip: chain as usize - 1,
                slot: j,
            },
        }
    }
}

/// Taille de bloc maximale annoncée aux plugins.
const PLUGIN_BLOCK: u32 = 2048;
/// Au-delà de 3 plantages en une minute, on arrête de relancer l'hôte du module.
const MAX_CRASHES: usize = 3;
const CRASH_WINDOW: Duration = Duration::from_secs(60);

/// Où en est un slot dans son hôte.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum SlotStatus {
    #[default]
    Empty,
    Loading,
    Ready {
        latency: u32,
    },
    /// Le plugin n'a pas pu être chargé (absent de ce PC, refusé…) : le son passe tel quel.
    Error(String),
}

/// Mesures d'un hôte de plugins, mises à jour deux fois par seconde.
#[derive(Debug, Clone, Default)]
pub struct HostStats {
    /// Charge de l'hôte : temps de calcul des plugins rapporté au temps réel (1 = 100 %).
    pub load: f32,
    /// Pic de charge sur les 5 dernières secondes.
    pub peak: f32,
    /// Plugins chargés et non contournés.
    pub active: usize,
}

/// Charge du callback audio de JingleStar (mixeur et aller-retour vers les plugins).
#[derive(Debug, Clone, Default)]
pub struct AudioLoad {
    pub load: f32,
    pub peak: f32,
    last: Option<(u64, u64)>,
    peaks: std::collections::VecDeque<f32>,
}

/// Moyenne et pic glissant (10 mesures, 5 s) à partir de compteurs (ns, images).
fn measure(
    last: &mut Option<(u64, u64)>,
    peaks: &mut std::collections::VecDeque<f32>,
    now: (u64, u64),
    peak: f32,
    rate: u32,
) -> (f32, f32) {
    let load = match *last {
        Some((ns, fr)) if now.1 > fr => {
            (now.0 - ns) as f64 / ((now.1 - fr) as f64 / rate.max(1) as f64 * 1e9)
        }
        _ => 0.0,
    };
    *last = Some(now);
    peaks.push_back(peak);
    while peaks.len() > 10 {
        peaks.pop_front();
    }
    (load as f32, peaks.iter().copied().fold(0.0, f32::max))
}

struct ModuleHost {
    stats: HostStats,
    work: Option<(u64, u64)>,
    peaks: std::collections::VecDeque<f32>,
    host: PluginHost,
    link: Arc<PlugLink>,
    rate: u32,
    /// Ce que l'hôte a chargé (ou est en train de charger), avec l'état qu'il connaît, par slot.
    loaded: HashMap<usize, (PluginRef, SlotState)>,
    status: HashMap<usize, SlotStatus>,
    editors: HashSet<usize>,
    /// Contournements des slots de clips déjà envoyés.
    bypass: HashMap<usize, bool>,
}

impl ModuleHost {
    fn open_editor(&mut self, slot: usize, title: String) {
        // Windows : l'hôte a le droit de passer sa fenêtre devant JingleStar.
        self.host.allow_foreground();
        if self.host.send(&ToHost::OpenEditor { slot, title }) {
            self.editors.insert(slot);
        }
    }
}

/// Scan des plugins installés, en tâche de fond.
#[derive(Default)]
pub struct PluginScan {
    pub plugins: Vec<PluginInfo>,
    pub failed: Vec<(PathBuf, String)>,
    pub done: bool,
    running: Option<(
        Receiver<star_vst3::scan::ScanResult>,
        Arc<(AtomicUsize, AtomicUsize)>,
    )>,
}

impl PluginScan {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// (fichiers faits, total) pendant un scan.
    pub fn progress(&self) -> Option<(usize, usize)> {
        self.running
            .as_ref()
            .map(|(_, p)| (p.0.load(Ordering::Relaxed), p.1.load(Ordering::Relaxed)))
    }
}

#[derive(Default)]
pub struct PluginRack {
    hosts: [Option<ModuleHost>; MAX_MODULES],
    /// Liens d'hôtes arrêtés, gardés quelques secondes : le thread audio ne libère jamais
    /// la mémoire partagée lui-même.
    graveyard: Vec<(Instant, Arc<PlugLink>)>,
    crashes: [Vec<Instant>; MAX_MODULES],
    /// Hôte du module abandonné après trop de plantages (relance à la main).
    pub suspended: [Option<String>; MAX_MODULES],
    /// Fenêtres à ouvrir dès que le plugin choisi est chargé (module, slot de l'hôte).
    open_when_loaded: Vec<(usize, usize)>,
    /// Chaîne de clip donnée à chaque emplacement de voix du mixeur (0 = aucune).
    chains: [[u32; JINGLE_SLOTS]; MAX_MODULES],
    /// Relances de l'hôte de chaque module depuis l'ouverture de JingleStar.
    pub restarts: [u32; MAX_MODULES],
    pub audio: AudioLoad,
    stats_at: Option<Instant>,
    pub scan: PluginScan,
}

impl PluginRack {
    pub fn status(&self, m: usize, at: PlugAddr) -> SlotStatus {
        self.hosts
            .get(m)
            .and_then(Option::as_ref)
            .and_then(|h| h.status.get(&at.host_slot()).cloned())
            .unwrap_or_default()
    }

    pub fn editor_open(&self, m: usize, at: PlugAddr) -> bool {
        self.hosts
            .get(m)
            .and_then(Option::as_ref)
            .is_some_and(|h| h.editors.contains(&at.host_slot()))
    }

    /// Le son du module passe-t-il par ses plugins en ce moment ? `None` : pas d'hôte.
    pub fn is_wet(&self, m: usize) -> Option<bool> {
        self.hosts
            .get(m)
            .and_then(Option::as_ref)
            .map(|h| h.link.is_wet())
    }

    /// Mesures de l'hôte du module, s'il tourne.
    pub fn stats(&self, m: usize) -> Option<&HostStats> {
        self.hosts.get(m).and_then(Option::as_ref).map(|h| &h.stats)
    }

    /// Retard ajouté au module par ses plugins, en images.
    pub fn latency(&self, m: usize) -> u32 {
        self.hosts
            .get(m)
            .and_then(Option::as_ref)
            .map_or(0, |h| h.link.latency())
    }
}

fn scan_cache() -> Option<PathBuf> {
    crate::project::autosave_path().and_then(|p| p.parent().map(|d| d.join("plugins-vst3.json")))
}

impl Controller {
    /// Lance le scan des plugins installés (le cache rend les scans suivants immédiats).
    pub fn scan_plugins(&mut self) {
        if self.plugins.scan.running.is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let (tx, rx) = crossbeam_channel::bounded(1);
        let progress = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        let p = progress.clone();
        let repaint = self.repaint.clone();
        std::thread::Builder::new()
            .name("vst3-scan".into())
            .spawn(move || {
                let res =
                    star_vst3::scan::scan(&exe, scan_cache().as_deref(), &[], |done, total| {
                        p.0.store(done, Ordering::Relaxed);
                        p.1.store(total, Ordering::Relaxed);
                        repaint();
                    });
                let _ = tx.send(res);
                repaint();
            })
            .ok();
        self.plugins.scan.running = Some((rx, progress));
    }

    /// Slots de plugins d'un endroit du module (ceux du module, ou ceux d'un clip du mode en cours).
    pub fn plugin_slots(&self, m: usize, at: PlugAddr) -> Option<&[PluginSlot]> {
        let cfg = self.project.modules.get(m)?;
        match at {
            PlugAddr::Module(_) => Some(&cfg.plugins),
            PlugAddr::Clip { clip, .. } => match cfg.mode {
                ModuleMode::Go => cfg.cues.get(clip).map(|c| c.plugins.as_slice()),
                ModuleMode::Jingle => cfg
                    .jingles
                    .get(clip)
                    .and_then(Option::as_ref)
                    .map(|j| j.plugins.as_slice()),
                _ => None,
            },
        }
    }

    fn plugin_slots_mut(&mut self, m: usize, at: PlugAddr) -> Option<&mut Vec<PluginSlot>> {
        let cfg = self.project.modules.get_mut(m)?;
        let (list, n) = match at {
            PlugAddr::Module(_) => (&mut cfg.plugins, MODULE_PLUGIN_SLOTS),
            PlugAddr::Clip { clip, .. } => {
                let list = match cfg.mode {
                    ModuleMode::Go => cfg.cues.get_mut(clip).map(|c| &mut c.plugins),
                    ModuleMode::Jingle => cfg
                        .jingles
                        .get_mut(clip)
                        .and_then(Option::as_mut)
                        .map(|j| &mut j.plugins),
                    _ => None,
                }?;
                (list, CLIP_PLUGIN_SLOTS)
            }
        };
        if list.len() < n {
            list.resize(n, PluginSlot::default());
        }
        Some(list)
    }

    fn plugin_slot(&self, m: usize, at: PlugAddr) -> Option<&PluginSlot> {
        let i = match at {
            PlugAddr::Module(s) | PlugAddr::Clip { slot: s, .. } => s,
        };
        self.plugin_slots(m, at)?.get(i)
    }

    fn plugin_slot_mut(&mut self, m: usize, at: PlugAddr) -> Option<&mut PluginSlot> {
        let i = match at {
            PlugAddr::Module(s) | PlugAddr::Clip { slot: s, .. } => s,
        };
        self.plugin_slots_mut(m, at)?.get_mut(i)
    }

    /// Met un plugin (ou rien) dans un slot. Ses réglages repartent de zéro.
    pub fn set_plugin(&mut self, m: usize, at: PlugAddr, plugin: Option<PluginRef>) {
        let Some(s) = self.plugin_slot_mut(m, at) else {
            return;
        };
        let chosen = plugin.is_some();
        s.plugin = plugin;
        s.state = SlotState::default();
        s.bypass = false;
        self.mark_dirty();
        // Un plugin qu'on vient de choisir s'ouvre tout de suite, au premier plan.
        let key = (m, at.host_slot());
        self.plugins.open_when_loaded.retain(|k| *k != key);
        if chosen {
            self.plugins.open_when_loaded.push(key);
        }
    }

    pub fn set_plugin_bypass(&mut self, m: usize, at: PlugAddr, bypass: bool) {
        let Some(s) = self.plugin_slot_mut(m, at) else {
            return;
        };
        if s.bypass != bypass {
            s.bypass = bypass;
            self.mark_dirty();
        }
    }

    /// Échange deux slots du même endroit (ordre de traitement).
    pub fn swap_plugins(&mut self, m: usize, a: PlugAddr, b: PlugAddr) {
        let idx = |at: PlugAddr| match at {
            PlugAddr::Module(s) | PlugAddr::Clip { slot: s, .. } => s,
        };
        let Some(list) = self.plugin_slots_mut(m, a) else {
            return;
        };
        let (a, b) = (idx(a), idx(b));
        if a < list.len() && b < list.len() && a != b {
            list.swap(a, b);
            self.mark_dirty();
        }
    }

    fn editor_title(&self, m: usize, at: PlugAddr) -> String {
        let cfg = &self.project.modules[m];
        let name = self
            .plugin_slot(m, at)
            .and_then(|s| s.plugin.as_ref())
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let place = match at {
            PlugAddr::Module(_) => cfg.name.clone(),
            PlugAddr::Clip { clip, .. } => match cfg.mode {
                ModuleMode::Go => cfg
                    .cues
                    .get(clip)
                    .map(|c| c.name.clone())
                    .unwrap_or_default(),
                _ => cfg
                    .jingles
                    .get(clip)
                    .and_then(Option::as_ref)
                    .map(|j| j.name.clone())
                    .unwrap_or_default(),
            },
        };
        format!("{name} — {place}")
    }

    /// Ouvre la fenêtre d'édition du plugin d'un slot, ou la ramène au premier plan.
    pub fn open_plugin_editor(&mut self, m: usize, at: PlugAddr) {
        let title = self.editor_title(m, at);
        if let Some(h) = self.plugins.hosts[m].as_mut() {
            h.open_editor(at.host_slot(), title);
        }
    }

    pub fn close_plugin_editor(&mut self, m: usize, at: PlugAddr) {
        if let Some(h) = self.plugins.hosts[m].as_mut() {
            let slot = at.host_slot();
            h.host.send(&ToHost::CloseEditor { slot });
            h.editors.remove(&slot);
        }
    }

    /// Chaîne de plugins du clip `clip` (place du jingle ou du cue) : 0 s'il n'en a pas.
    pub(super) fn clip_chain(&self, m: usize, clip: usize) -> u32 {
        let at = PlugAddr::Clip { clip, slot: 0 };
        let has = self
            .plugin_slots(m, at)
            .is_some_and(|l| l.iter().any(|s| s.plugin.is_some()));
        if has {
            clip as u32 + 1
        } else {
            0
        }
    }

    /// Donne à l'emplacement de voix `slot` la chaîne de clip `chain` (avant d'y lancer un son).
    pub(super) fn set_slot_chain(&mut self, m: usize, slot: usize, chain: u32) {
        if slot < JINGLE_SLOTS && self.plugins.chains[m][slot] != chain {
            self.plugins.chains[m][slot] = chain;
            self.engine.send(Command::SetSlotChain {
                module: m,
                slot,
                chain,
            });
        }
    }

    /// Relance l'hôte d'un module abandonné après plusieurs plantages.
    pub fn retry_module_plugins(&mut self, m: usize) {
        self.plugins.suspended[m] = None;
        self.plugins.crashes[m].clear();
    }

    /// Le mixeur a été recréé (ou la fréquence a changé) : rebranche les hôtes.
    pub(super) fn reattach_plugins(&mut self) {
        let rate = self.rate();
        for m in 0..MAX_MODULES {
            let same_rate = self.plugins.hosts[m]
                .as_ref()
                .is_some_and(|h| h.rate == rate);
            if same_rate {
                let link = self.plugins.hosts[m].as_ref().map(|h| h.link.clone());
                if let Some(link) = link {
                    self.engine.send(Command::SetPlug {
                        module: m,
                        port: Some(Box::new(PlugPort::new(link, rate))),
                    });
                }
            } else {
                // Les plugins sont préparés pour une fréquence : nouvel hôte.
                self.stop_module_host(m);
            }
        }
    }

    /// Le module `m` est supprimé : son hôte s'arrête, ceux des suivants remontent avec eux.
    pub(super) fn shift_plugins_after_remove(&mut self, m: usize) {
        self.stop_module_host(m);
        let rate = self.rate();
        for i in m..MAX_MODULES - 1 {
            self.plugins.hosts[i] = self.plugins.hosts[i + 1].take();
            self.plugins.crashes[i] = std::mem::take(&mut self.plugins.crashes[i + 1]);
            self.plugins.suspended[i] = self.plugins.suspended[i + 1].take();
            self.plugins.chains[i] = self.plugins.chains[i + 1];
            self.plugins.restarts[i] = self.plugins.restarts[i + 1];
            let port = self.plugins.hosts[i]
                .as_ref()
                .map(|h| Box::new(PlugPort::new(h.link.clone(), rate)));
            self.engine.send(Command::SetPlug { module: i, port });
        }
        self.engine.send(Command::SetPlug {
            module: MAX_MODULES - 1,
            port: None,
        });
        self.plugins.chains[MAX_MODULES - 1] = [0; JINGLE_SLOTS];
        // Le mixeur garde les chaînes par emplacement : on les lui redonne.
        for i in m..MAX_MODULES {
            for slot in 0..JINGLE_SLOTS {
                self.engine.send(Command::SetSlotChain {
                    module: i,
                    slot,
                    chain: self.plugins.chains[i][slot],
                });
            }
        }
    }

    fn stop_module_host(&mut self, m: usize) {
        if let Some(mut h) = self.plugins.hosts[m].take() {
            self.engine.send(Command::SetPlug {
                module: m,
                port: None,
            });
            h.host.stop();
            self.plugins
                .graveyard
                .push((Instant::now(), h.link.clone()));
        }
    }

    /// Arrête tous les hôtes (fermeture de JingleStar).
    pub fn stop_plugins(&mut self) {
        // Tous prévenus d'abord : ils se ferment en parallèle.
        for h in self.plugins.hosts.iter_mut().flatten() {
            h.host.request_stop();
        }
        for m in 0..MAX_MODULES {
            self.stop_module_host(m);
        }
    }

    /// À chaque image : scan, messages des hôtes, santé, accord avec le projet.
    pub(super) fn poll_plugins(&mut self) {
        if let Some((rx, _)) = &self.plugins.scan.running {
            if let Ok(res) = rx.try_recv() {
                self.plugins.scan.plugins = res.plugins;
                self.plugins.scan.failed = res.failed;
                self.plugins.scan.done = true;
                self.plugins.scan.running = None;
            }
        }
        self.plugins
            .graveyard
            .retain(|(t, _)| t.elapsed() < Duration::from_secs(5));
        for m in 0..MAX_MODULES {
            self.poll_module_host(m);
        }
        self.measure_load();
    }

    /// Charges du callback audio et des hôtes, deux fois par seconde.
    fn measure_load(&mut self) {
        if self
            .plugins
            .stats_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.plugins.stats_at = Some(Instant::now());
        let rate = self.rate();
        let tel = &self.engine.telemetry;
        let now = (
            tel.busy_ns.load(std::sync::atomic::Ordering::Relaxed),
            tel.frames.load(std::sync::atomic::Ordering::Relaxed),
        );
        let a = &mut self.plugins.audio;
        (a.load, a.peak) = measure(&mut a.last, &mut a.peaks, now, tel.take_peak_load(), rate);
        for h in self.plugins.hosts.iter_mut().flatten() {
            let (load, peak) = measure(
                &mut h.work,
                &mut h.peaks,
                h.link.work(),
                h.link.take_peak_load(),
                h.rate,
            );
            h.stats.load = load;
            h.stats.peak = peak;
        }
    }

    /// Ce que l'hôte du module doit avoir : slots du module puis ceux des clips du mode en cours.
    fn wanted_plugins(&self, m: usize) -> Vec<(usize, PluginSlot)> {
        let mut out = Vec::new();
        if m >= self.project.module_count {
            return out;
        }
        let cfg = &self.project.modules[m];
        if cfg.mode == ModuleMode::Text {
            return out;
        }
        out.extend(
            cfg.plugins
                .iter()
                .take(MODULE_PLUGIN_SLOTS)
                .cloned()
                .enumerate(),
        );
        let clips: Vec<&[PluginSlot]> = match cfg.mode {
            ModuleMode::Go => cfg.cues.iter().map(|c| c.plugins.as_slice()).collect(),
            ModuleMode::Jingle => cfg
                .jingles
                .iter()
                .map(|j| j.as_ref().map_or(&[][..], |j| j.plugins.as_slice()))
                .collect(),
            _ => Vec::new(),
        };
        for (clip, list) in clips.into_iter().enumerate() {
            for (j, s) in list.iter().take(CLIP_PLUGIN_SLOTS).enumerate() {
                if s.plugin.is_some() {
                    out.push((PlugAddr::Clip { clip, slot: j }.host_slot(), s.clone()));
                }
            }
        }
        out
    }

    /// Chaîne de clip de chaque emplacement de voix : fixe pour les jingles, celle du cue
    /// qui y joue en mode GO (le départ d'un cue la donne lui-même).
    fn sync_slot_chains(&mut self, m: usize) {
        let mode = self.project.modules.get(m).map(|c| c.mode);
        for slot in 0..JINGLE_SLOTS {
            let chain = match mode {
                Some(ModuleMode::Jingle) => self.clip_chain(m, slot),
                Some(ModuleMode::Go) => {
                    let playing = self.engine.telemetry.position(m, slot).is_some();
                    match self.gos[m].slots[slot] {
                        Some((i, _)) if playing => self.clip_chain(m, i),
                        _ => continue,
                    }
                }
                _ => 0,
            };
            self.set_slot_chain(m, slot, chain);
        }
    }

    fn poll_module_host(&mut self, m: usize) {
        // Messages et santé de l'hôte en place.
        if let Some(h) = self.plugins.hosts[m].as_mut() {
            let mut opens = Vec::new();
            let mut states = Vec::new();
            for msg in h.host.poll() {
                match msg {
                    FromHost::Ready => {}
                    FromHost::Loaded {
                        slot,
                        latency,
                        error,
                        name,
                    } => {
                        let status = match error {
                            Some(e) => {
                                star_core::log::warn(&format!(
                                    "Plugin « {name} » (module {}) : {e}",
                                    m + 1
                                ));
                                SlotStatus::Error(e)
                            }
                            None if !h.loaded.contains_key(&slot) => SlotStatus::Empty,
                            None => SlotStatus::Ready { latency },
                        };
                        let ready = matches!(status, SlotStatus::Ready { .. });
                        h.status.insert(slot, status);
                        if self.plugins.open_when_loaded.contains(&(m, slot)) {
                            self.plugins.open_when_loaded.retain(|k| *k != (m, slot));
                            if ready {
                                opens.push(slot);
                            }
                        }
                    }
                    FromHost::State { slot, state } => {
                        // Réglage fait dans la fenêtre du plugin : il part dans le projet.
                        if let Some((r, known)) = h.loaded.get_mut(&slot) {
                            *known = state.clone();
                            states.push((slot, r.clone(), state));
                        }
                    }
                    FromHost::EditorClosed { slot, error } => {
                        h.editors.remove(&slot);
                        if let Some(e) = error {
                            self.status = Some(format!(
                                "{} : {e}",
                                tr("Fenêtre du plugin", "Plugin window")
                            ));
                        }
                    }
                    FromHost::Log { message } => {
                        star_core::log::write(&format!("Plugins du module {} : {message}", m + 1))
                    }
                }
            }
            let dead = match h.host.health() {
                Health::Dead(why) => Some(why),
                _ => None,
            };
            for (slot, r, state) in states {
                let at = PlugAddr::from_host_slot(slot);
                if let Some(cfg) = self.plugin_slot_mut(m, at) {
                    if cfg.plugin.as_ref() == Some(&r) && cfg.state != state {
                        cfg.state = state;
                        self.modified = true;
                        self.dirty = true;
                        self.last_change = Instant::now();
                    }
                }
            }
            for slot in opens {
                let at = PlugAddr::from_host_slot(slot);
                self.open_plugin_editor(m, at);
            }
            if let Some(why) = dead {
                let name = self.project.modules[m].name.clone();
                star_core::log::warn(&format!("Hôte de plugins du module « {name} » : {why}"));
                self.plugins.restarts[m] += 1;
                let now = Instant::now();
                let crashes = &mut self.plugins.crashes[m];
                crashes.retain(|t| now.duration_since(*t) < CRASH_WINDOW);
                crashes.push(now);
                if crashes.len() >= MAX_CRASHES {
                    self.plugins.suspended[m] = Some(why.clone());
                    self.alert = Some(format!(
                        "{} « {name} » : {}",
                        tr("Plugins du module", "Plugins of module"),
                        tr(
                            "arrêtés après plusieurs plantages. Le son passe sans effets.",
                            "stopped after several crashes. Sound plays without effects."
                        )
                    ));
                } else {
                    self.status = Some(format!(
                        "{} « {name} » {} ({why})",
                        tr("Plugins du module", "Plugins of module"),
                        tr("relancés", "restarted")
                    ));
                }
                self.stop_module_host(m);
            }
        }

        // Ce que l'hôte doit avoir, lu après les réglages qui viennent d'arriver (sinon un
        // réglage fait dans la fenêtre du plugin le ferait recharger avec l'ancien état).
        let wanted = self.wanted_plugins(m);
        self.sync_slot_chains(m);
        let any = wanted.iter().any(|(_, s)| s.plugin.is_some());
        if !any || self.plugins.suspended[m].is_some() || self.device.is_none() {
            if self.plugins.hosts[m].is_some() {
                self.stop_module_host(m);
            }
            return;
        }

        // Hôte à lancer.
        if self.plugins.hosts[m].is_none() {
            let rate = self.rate();
            let repaint = self.repaint.clone();
            let notify: star_vst3::client::Notify = Arc::new(move |line: Option<&str>| {
                // Cause d'un plantage : au journal tout de suite, même si JingleStar ne se redessine pas.
                if let Some(line) = line {
                    star_core::log::write(&format!("Plugins du module {} : {line}", m + 1));
                }
                repaint();
            });
            let spawned = std::env::current_exe().and_then(|exe| {
                PluginHost::spawn(
                    &exe,
                    &format!("m{}", m + 1),
                    MODULE_PLUGIN_SLOTS,
                    PLUGIN_LANES,
                    rate,
                    PLUGIN_BLOCK,
                    notify,
                )
            });
            match spawned {
                Ok(host) => {
                    let link = host.link();
                    self.engine.send(Command::SetPlug {
                        module: m,
                        port: Some(Box::new(PlugPort::new(link.clone(), rate))),
                    });
                    self.plugins.hosts[m] = Some(ModuleHost {
                        stats: HostStats::default(),
                        work: None,
                        peaks: Default::default(),
                        host,
                        link,
                        rate,
                        loaded: HashMap::new(),
                        status: HashMap::new(),
                        editors: HashSet::new(),
                        bypass: HashMap::new(),
                    });
                }
                Err(e) => {
                    star_core::log::warn(&format!("Hôte de plugins impossible à lancer : {e}"));
                    self.plugins.suspended[m] = Some(e.to_string());
                    return;
                }
            }
        }

        // Accord avec le projet : plugins et réglages à (re)charger, contournements.
        let h = self.plugins.hosts[m]
            .as_mut()
            .expect("hôte lancé ci-dessus");
        let mut bypass = 0u32;
        let mut seen = HashSet::new();
        for (slot, cfg) in &wanted {
            let slot = *slot;
            seen.insert(slot);
            let want = cfg.plugin.clone().map(|p| (p, cfg.state.clone()));
            if want.as_ref() != h.loaded.get(&slot) {
                let state = cfg.state.clone();
                if h.host.send(&ToHost::Load {
                    slot,
                    plugin: cfg.plugin.clone(),
                    state,
                }) {
                    h.status.insert(
                        slot,
                        if cfg.plugin.is_some() {
                            SlotStatus::Loading
                        } else {
                            SlotStatus::Empty
                        },
                    );
                    h.editors.remove(&slot);
                    match want {
                        Some(w) => h.loaded.insert(slot, w),
                        None => h.loaded.remove(&slot),
                    };
                }
            }
            if slot < MODULE_PLUGIN_SLOTS {
                if cfg.bypass {
                    bypass |= 1 << slot;
                }
            } else if h.bypass.get(&slot).copied().unwrap_or(false) != cfg.bypass
                && h.host.send(&ToHost::Bypass {
                    slot,
                    bypass: cfg.bypass,
                })
            {
                h.bypass.insert(slot, cfg.bypass);
            }
        }
        // Clips retirés, déplacés ou d'un autre mode : leurs plugins sont libérés.
        let gone: Vec<usize> = h
            .loaded
            .keys()
            .copied()
            .filter(|s| !seen.contains(s))
            .collect();
        for slot in gone {
            if h.host.send(&ToHost::Load {
                slot,
                plugin: None,
                state: SlotState::default(),
            }) {
                h.loaded.remove(&slot);
                h.status.remove(&slot);
                h.editors.remove(&slot);
                if h.bypass.remove(&slot) == Some(true) {
                    h.host.send(&ToHost::Bypass {
                        slot,
                        bypass: false,
                    });
                }
            }
        }
        h.link.set_bypass(bypass);
        h.stats.active = wanted
            .iter()
            .filter(|(slot, cfg)| {
                cfg.plugin.is_some()
                    && !cfg.bypass
                    && matches!(h.status.get(slot), Some(SlotStatus::Ready { .. }))
            })
            .count();
    }
}
