//! Plugins VST3 des modules : un processus hôte par module qui a des plugins, relancé tout
//! seul s'il tombe, avec les réglages enregistrés dans le projet.
//!
//! Le projet dit ce qui doit être chargé ; à chaque image, `poll_plugins` met les hôtes en
//! accord avec lui (chargement, retrait, contournement) et recopie dans le projet les
//! réglages faits dans les fenêtres des plugins.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use star_core::i18n::tr;
use star_vst3::client::{Health, PlugLink, PlugPort, PluginHost};
use star_vst3::protocol::{FromHost, ToHost};
use star_vst3::{PluginInfo, PluginRef, SlotState};

use super::Controller;
use crate::audio::mixer::Command;
use crate::audio::mixer::MAX_MODULES;
use crate::project::{ModuleMode, MODULE_PLUGIN_SLOTS};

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
    Ready { latency: u32 },
    /// Le plugin n'a pas pu être chargé (absent de ce PC, refusé…) : le son passe tel quel.
    Error(String),
}

struct ModuleHost {
    host: PluginHost,
    link: Arc<PlugLink>,
    rate: u32,
    /// Ce que l'hôte a chargé (ou est en train de charger), avec l'état qu'il connaît.
    loaded: [Option<(PluginRef, SlotState)>; MODULE_PLUGIN_SLOTS],
    status: [SlotStatus; MODULE_PLUGIN_SLOTS],
    editors: [bool; MODULE_PLUGIN_SLOTS],
}

impl ModuleHost {
    fn open_editor(&mut self, slot: usize, title: String) {
        // Windows : l'hôte a le droit de passer sa fenêtre devant JingleStar.
        self.host.allow_foreground();
        if self.host.send(&ToHost::OpenEditor { slot, title }) {
            self.editors[slot] = true;
        }
    }
}

/// Scan des plugins installés, en tâche de fond.
#[derive(Default)]
pub struct PluginScan {
    pub plugins: Vec<PluginInfo>,
    pub failed: Vec<(PathBuf, String)>,
    pub done: bool,
    running: Option<(Receiver<star_vst3::scan::ScanResult>, Arc<(AtomicUsize, AtomicUsize)>)>,
}

impl PluginScan {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// (fichiers faits, total) pendant un scan.
    pub fn progress(&self) -> Option<(usize, usize)> {
        self.running.as_ref().map(|(_, p)| (p.0.load(Ordering::Relaxed), p.1.load(Ordering::Relaxed)))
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
    /// Fenêtres à ouvrir dès que le plugin choisi est chargé.
    open_when_loaded: Vec<(usize, usize)>,
    pub scan: PluginScan,
}

impl PluginRack {
    pub fn status(&self, m: usize, slot: usize) -> SlotStatus {
        self.hosts.get(m).and_then(Option::as_ref).map_or(SlotStatus::Empty, |h| h.status[slot].clone())
    }

    pub fn editor_open(&self, m: usize, slot: usize) -> bool {
        self.hosts.get(m).and_then(Option::as_ref).is_some_and(|h| h.editors[slot])
    }

    /// Le son du module passe-t-il par ses plugins en ce moment ? `None` : pas d'hôte.
    pub fn is_wet(&self, m: usize) -> Option<bool> {
        self.hosts.get(m).and_then(Option::as_ref).map(|h| h.link.is_wet())
    }

    /// Retard ajouté au module par ses plugins, en images.
    pub fn latency(&self, m: usize) -> u32 {
        self.hosts.get(m).and_then(Option::as_ref).map_or(0, |h| h.link.latency())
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
        let Ok(exe) = std::env::current_exe() else { return };
        let (tx, rx) = crossbeam_channel::bounded(1);
        let progress = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        let p = progress.clone();
        let repaint = self.repaint.clone();
        std::thread::Builder::new()
            .name("vst3-scan".into())
            .spawn(move || {
                let res = star_vst3::scan::scan(&exe, scan_cache().as_deref(), &[], |done, total| {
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

    /// Met un plugin (ou rien) dans un slot de module. Ses réglages repartent de zéro.
    pub fn set_module_plugin(&mut self, m: usize, slot: usize, plugin: Option<PluginRef>) {
        let Some(s) = self.project.modules.get_mut(m).and_then(|c| c.plugins.get_mut(slot)) else { return };
        let chosen = plugin.is_some();
        s.plugin = plugin;
        s.state = SlotState::default();
        s.bypass = false;
        self.mark_dirty();
        // Un plugin qu'on vient de choisir s'ouvre tout de suite, au premier plan.
        self.plugins.open_when_loaded.retain(|k| *k != (m, slot));
        if chosen {
            self.plugins.open_when_loaded.push((m, slot));
        }
    }

    pub fn set_module_plugin_bypass(&mut self, m: usize, slot: usize, bypass: bool) {
        let Some(s) = self.project.modules.get_mut(m).and_then(|c| c.plugins.get_mut(slot)) else { return };
        if s.bypass != bypass {
            s.bypass = bypass;
            self.mark_dirty();
        }
    }

    /// Échange deux slots d'un module (ordre de traitement).
    pub fn swap_module_plugins(&mut self, m: usize, a: usize, b: usize) {
        let Some(c) = self.project.modules.get_mut(m) else { return };
        if a < c.plugins.len() && b < c.plugins.len() && a != b {
            c.plugins.swap(a, b);
            self.mark_dirty();
        }
    }

    fn editor_title(&self, m: usize, slot: usize) -> String {
        let cfg = &self.project.modules[m];
        let name = cfg.plugins[slot].plugin.as_ref().map(|p| p.name.clone()).unwrap_or_default();
        format!("{name} — {}", cfg.name)
    }

    /// Ouvre la fenêtre d'édition du plugin d'un slot, ou la ramène au premier plan.
    pub fn open_plugin_editor(&mut self, m: usize, slot: usize) {
        let title = self.editor_title(m, slot);
        if let Some(h) = self.plugins.hosts[m].as_mut() {
            h.open_editor(slot, title);
        }
    }

    pub fn close_plugin_editor(&mut self, m: usize, slot: usize) {
        if let Some(h) = self.plugins.hosts[m].as_mut() {
            h.host.send(&ToHost::CloseEditor { slot });
            h.editors[slot] = false;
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
            let same_rate = self.plugins.hosts[m].as_ref().is_some_and(|h| h.rate == rate);
            if same_rate {
                let link = self.plugins.hosts[m].as_ref().map(|h| h.link.clone());
                if let Some(link) = link {
                    self.engine.send(Command::SetPlug { module: m, port: Some(Box::new(PlugPort::new(link, rate))) });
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
            let port = self.plugins.hosts[i].as_ref().map(|h| Box::new(PlugPort::new(h.link.clone(), rate)));
            self.engine.send(Command::SetPlug { module: i, port });
        }
        self.engine.send(Command::SetPlug { module: MAX_MODULES - 1, port: None });
    }

    fn stop_module_host(&mut self, m: usize) {
        if let Some(mut h) = self.plugins.hosts[m].take() {
            self.engine.send(Command::SetPlug { module: m, port: None });
            h.host.stop();
            self.plugins.graveyard.push((Instant::now(), h.link.clone()));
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
        self.plugins.graveyard.retain(|(t, _)| t.elapsed() < Duration::from_secs(5));
        for m in 0..MAX_MODULES {
            self.poll_module_host(m);
        }
    }

    fn poll_module_host(&mut self, m: usize) {
        let wanted: Vec<_> = if m < self.project.module_count && self.project.modules[m].mode != ModuleMode::Text {
            self.project.modules[m].plugins.clone()
        } else {
            Vec::new()
        };
        let any = wanted.iter().any(|s| s.plugin.is_some());

        // Messages et santé de l'hôte en place.
        if let Some(h) = self.plugins.hosts[m].as_mut() {
            for msg in h.host.poll() {
                match msg {
                    FromHost::Ready => {}
                    FromHost::Loaded { slot, latency, error, name } if slot < MODULE_PLUGIN_SLOTS => {
                        h.status[slot] = match error {
                            Some(e) => {
                                star_core::log::warn(&format!("Plugin « {name} » (module {}) : {e}", m + 1));
                                SlotStatus::Error(e)
                            }
                            None if h.loaded[slot].is_none() => SlotStatus::Empty,
                            None => SlotStatus::Ready { latency },
                        };
                        if self.plugins.open_when_loaded.contains(&(m, slot)) {
                            self.plugins.open_when_loaded.retain(|k| *k != (m, slot));
                            if matches!(h.status[slot], SlotStatus::Ready { .. }) {
                                let cfg = &self.project.modules[m];
                                let name = cfg.plugins[slot].plugin.as_ref().map(|p| p.name.clone()).unwrap_or_default();
                                h.open_editor(slot, format!("{name} — {}", cfg.name));
                            }
                        }
                    }
                    FromHost::State { slot, state } if slot < MODULE_PLUGIN_SLOTS => {
                        // Réglage fait dans la fenêtre du plugin : il part dans le projet.
                        if let Some((r, known)) = h.loaded[slot].as_mut() {
                            let cfg = &mut self.project.modules[m].plugins[slot];
                            if cfg.plugin.as_ref() == Some(r) && cfg.state != state {
                                cfg.state = state.clone();
                                *known = state;
                                self.modified = true;
                                self.dirty = true;
                                self.last_change = Instant::now();
                            }
                        }
                    }
                    FromHost::EditorClosed { slot, error } if slot < MODULE_PLUGIN_SLOTS => {
                        h.editors[slot] = false;
                        if let Some(e) = error {
                            self.status = Some(format!("{} : {e}", tr("Fenêtre du plugin", "Plugin window")));
                        }
                    }
                    FromHost::Log { message } => star_core::log::write(&format!("Plugins du module {} : {message}", m + 1)),
                    _ => {}
                }
            }
            if let Health::Dead(why) = h.host.health() {
                let name = self.project.modules[m].name.clone();
                star_core::log::warn(&format!("Hôte de plugins du module « {name} » : {why}"));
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

        if !any || self.plugins.suspended[m].is_some() || self.device.is_none() {
            if self.plugins.hosts[m].is_some() {
                self.stop_module_host(m);
            }
            return;
        }

        // Hôte à lancer.
        if self.plugins.hosts[m].is_none() {
            let rate = self.rate();
            let spawned = std::env::current_exe()
                .and_then(|exe| PluginHost::spawn(&exe, &format!("m{}", m + 1), MODULE_PLUGIN_SLOTS, rate, PLUGIN_BLOCK));
            match spawned {
                Ok(host) => {
                    let link = host.link();
                    self.engine.send(Command::SetPlug { module: m, port: Some(Box::new(PlugPort::new(link.clone(), rate))) });
                    self.plugins.hosts[m] = Some(ModuleHost {
                        host,
                        link,
                        rate,
                        loaded: Default::default(),
                        status: Default::default(),
                        editors: [false; MODULE_PLUGIN_SLOTS],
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
        let h = self.plugins.hosts[m].as_mut().expect("hôte lancé ci-dessus");
        let mut bypass = 0u32;
        for (slot, cfg) in wanted.iter().enumerate().take(MODULE_PLUGIN_SLOTS) {
            let want = cfg.plugin.clone().map(|p| (p, cfg.state.clone()));
            if want != h.loaded[slot] {
                let state = cfg.state.clone();
                if h.host.send(&ToHost::Load { slot, plugin: cfg.plugin.clone(), state }) {
                    h.status[slot] = if cfg.plugin.is_some() { SlotStatus::Loading } else { SlotStatus::Empty };
                    h.editors[slot] = false;
                    h.loaded[slot] = want;
                }
            }
            if cfg.bypass {
                bypass |= 1 << slot;
            }
        }
        h.link.set_bypass(bypass);
    }
}
