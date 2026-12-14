//! Plugins VST3 : fenêtre des 4 slots d'un module, et les 2 slots d'un clip (dans
//! l'éditeur du jingle ou du cue, sous l'égaliseur). Choix du plugin, contournement,
//! ouverture de sa fenêtre d'édition.

use egui::{Color32, RichText};
use star_core::i18n::tr;
use star_ui::icons::{self, Icon};

use super::theme::*;
use super::JingleStarApp;
use crate::controller::{PlugAddr, SlotStatus};
use crate::project::{CLIP_PLUGIN_SLOTS, MODULE_PLUGIN_SLOTS};

/// Choix d'un plugin en cours : module, slot, texte de recherche.
pub(super) struct PluginPick {
    pub module: usize,
    pub at: PlugAddr,
    pub filter: String,
}

fn index(at: PlugAddr) -> usize {
    match at {
        PlugAddr::Module(s) | PlugAddr::Clip { slot: s, .. } => s,
    }
}

/// Le même endroit, slot `i`.
fn with_index(at: PlugAddr, i: usize) -> PlugAddr {
    match at {
        PlugAddr::Module(_) => PlugAddr::Module(i),
        PlugAddr::Clip { clip, .. } => PlugAddr::Clip { clip, slot: i },
    }
}

impl JingleStarApp {
    /// Le module a-t-il au moins un plugin ?
    pub(super) fn module_has_plugins(&self, m: usize) -> bool {
        self.ctrl.project.modules[m]
            .plugins
            .iter()
            .any(|s| s.plugin.is_some())
    }

    pub(super) fn module_plugins_window(&mut self, ctx: &egui::Context) {
        let Some(m) = self.module_plugins else { return };
        if m >= self.ctrl.project.module_count {
            self.module_plugins = None;
            return;
        }
        let locked = star_core::show::is_on();
        let mut open = true;
        let title = format!(
            "{} — {}",
            tr("Plugins", "Plugins"),
            self.ctrl.project.modules[m].name
        );
        egui::Window::new(title)
            .id(egui::Id::unique("module-plugins"))
            .open(&mut open)
            .default_width(520.0)
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(tr(
                        "Plugins VST3 traités dans l'ordre, avant l'égaliseur et le volume du module.",
                        "VST3 plugins processed in order, before the module equalizer and volume.",
                    ))
                    .small()
                    .color(TEXT_DIM),
                );
                self.plugins_health(ui, m);
                ui.separator();
                for slot in 0..MODULE_PLUGIN_SLOTS {
                    self.plugin_slot_row(ui, m, PlugAddr::Module(slot), locked);
                }
                if !locked {
                    if let Some(pick) = self.plugin_pick.as_ref().filter(|p| p.module == m && matches!(p.at, PlugAddr::Module(_))) {
                        let at = pick.at;
                        ui.separator();
                        self.plugin_chooser(ui, m, at);
                    }
                }
            });
        if !open {
            self.module_plugins = None;
            self.plugin_pick = None;
        }
    }

    /// Les 2 slots de plugins d'un clip (jingle ou cue), sous son égaliseur.
    pub(super) fn clip_plugins_section(&mut self, ui: &mut egui::Ui, m: usize, clip: usize) {
        let locked = star_core::show::is_on();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Plugins", "Plugins")).strong());
            ui.label(
                RichText::new(tr(
                    "après l'égaliseur du son, avant les plugins du module",
                    "after the sound's equalizer, before the module plugins",
                ))
                .small()
                .color(TEXT_DIM),
            );
        });
        if let Some(why) = self.ctrl.plugins.suspended[m].clone() {
            icons::label(
                ui,
                Icon::Warning,
                STOP,
                RichText::new(tr(
                    "Plugins du module arrêtés : le son passe sans effets.",
                    "Module plugins stopped: sound plays without effects.",
                ))
                .color(STOP),
            )
            .on_hover_text(why);
        }
        for slot in 0..CLIP_PLUGIN_SLOTS {
            self.plugin_slot_row(ui, m, PlugAddr::Clip { clip, slot }, locked);
        }
        if !locked {
            if let Some(pick) = self.plugin_pick.as_ref().filter(|p| {
                p.module == m && matches!(p.at, PlugAddr::Clip { clip: c, .. } if c == clip)
            }) {
                let at = pick.at;
                ui.separator();
                self.plugin_chooser(ui, m, at);
            }
        }
    }

    /// Ligne d'état : hôte suspendu, son direct, retard ajouté.
    fn plugins_health(&mut self, ui: &mut egui::Ui, m: usize) {
        if let Some(why) = self.ctrl.plugins.suspended[m].clone() {
            ui.horizontal(|ui| {
                icons::label(
                    ui,
                    Icon::Warning,
                    STOP,
                    RichText::new(tr(
                        "Plugins arrêtés : le son passe sans effets.",
                        "Plugins stopped: sound plays without effects.",
                    ))
                    .color(STOP),
                )
                .on_hover_text(why);
                if ui.button(tr("Relancer", "Restart")).clicked() {
                    self.ctrl.retry_module_plugins(m);
                }
            });
            return;
        }
        if !self.module_has_plugins(m) {
            return;
        }
        let rate = self.ctrl.sample_rate().max(1) as f32;
        let ms = self.ctrl.plugins.latency(m) as f32 * 1000.0 / rate;
        let wet = self.ctrl.plugins.is_wet(m);
        ui.horizontal(|ui| {
            match wet {
                Some(true) => {
                    ui.label(RichText::new(tr("Son traité", "Processed")).small().color(GO));
                }
                _ => {
                    ui.label(RichText::new(tr("Son direct (plugins en démarrage)", "Direct sound (plugins starting)")).small().color(ACCENT));
                }
            }
            ui.label(RichText::new(format!("· {} {ms:.1} ms", tr("retard ajouté", "added delay"))).small().color(TEXT_DIM))
                .on_hover_text(tr(
                    "Aller-retour vers le processus des plugins, plus leur propre latence. Seul ce module est retardé.",
                    "Round trip to the plugin process, plus their own latency. Only this module is delayed.",
                ));
        });
    }

    fn plugin_slot_row(&mut self, ui: &mut egui::Ui, m: usize, at: PlugAddr, locked: bool) {
        let slot = index(at);
        let count = if matches!(at, PlugAddr::Module(_)) {
            MODULE_PLUGIN_SLOTS
        } else {
            CLIP_PLUGIN_SLOTS
        };
        let cfg = self
            .ctrl
            .plugin_slots(m, at)
            .and_then(|l| l.get(slot).cloned())
            .unwrap_or_default();
        let status = self.ctrl.plugins.status(m, at);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{}", slot + 1))
                    .strong()
                    .color(Color32::BLACK)
                    .background_color(if cfg.plugin.is_some() {
                        ACCENT
                    } else {
                        TEXT_DIM
                    }),
            );
            let Some(plugin) = &cfg.plugin else {
                ui.label(RichText::new(tr("— vide —", "— empty —")).color(TEXT_DIM));
                if !locked {
                    self.plugin_menu(ui, m, at, tr("Ajouter…", "Add…"));
                }
                return;
            };
            let name = RichText::new(&plugin.name).strong().color(if cfg.bypass {
                TEXT_DIM
            } else {
                TEXT
            });
            let resp = ui.label(name);
            let resp = if plugin.vendor.is_empty() {
                resp
            } else {
                resp.on_hover_text(&plugin.vendor)
            };
            match &status {
                SlotStatus::Loading => {
                    ui.spinner();
                }
                SlotStatus::Error(e) => {
                    icons::icon_only(ui, Icon::Warning, STOP).on_hover_text(format!(
                        "{} : {e}\n{}",
                        tr("Plugin non chargé", "Plugin not loaded"),
                        tr(
                            "Le son passe sans ce plugin. Ses réglages sont gardés.",
                            "Sound bypasses this plugin. Its settings are kept."
                        )
                    ));
                }
                _ => {}
            }
            let _ = resp;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !locked {
                    if ui
                        .button(icons::atom(Icon::Trash))
                        .on_hover_text(tr("Retirer le plugin", "Remove plugin"))
                        .clicked()
                    {
                        self.ctrl.close_plugin_editor(m, at);
                        self.ctrl.set_plugin(m, at, None);
                    }
                    if ui
                        .small_button("▼")
                        .on_hover_text(tr("Descendre", "Move down"))
                        .clicked()
                        && slot + 1 < count
                    {
                        self.ctrl.swap_plugins(m, at, with_index(at, slot + 1));
                    }
                    if ui
                        .small_button("▲")
                        .on_hover_text(tr("Monter", "Move up"))
                        .clicked()
                        && slot > 0
                    {
                        self.ctrl.swap_plugins(m, at, with_index(at, slot - 1));
                    }
                    self.plugin_menu(ui, m, at, tr("Changer…", "Change…"));
                }
                let bypass_text = RichText::new("BYPASS")
                    .small()
                    .strong()
                    .color(if cfg.bypass { STOP } else { TEXT_DIM });
                if ui
                    .selectable_label(cfg.bypass, bypass_text)
                    .on_hover_text(tr(
                        "Contourner : le son passe sans ce plugin",
                        "Bypass: sound skips this plugin",
                    ))
                    .clicked()
                {
                    self.ctrl.set_plugin_bypass(m, at, !cfg.bypass);
                }
                let ready = matches!(status, SlotStatus::Ready { .. });
                let open = self.ctrl.plugins.editor_open(m, at);
                // Toujours « ouvrir » : une fenêtre déjà ouverte revient au premier plan.
                if ui
                    .add_enabled(ready, egui::Button::selectable(open, tr("Éditer", "Edit")))
                    .on_hover_text(tr(
                        "Ouvrir la fenêtre du plugin (ou la ramener devant)",
                        "Open the plugin window (or bring it to front)",
                    ))
                    .clicked()
                {
                    self.ctrl.open_plugin_editor(m, at);
                }
            });
        });
    }

    fn choose_plugin(
        &mut self,
        ctx: &egui::Context,
        m: usize,
        at: PlugAddr,
        p: star_vst3::PluginRef,
    ) {
        // Plugins récents : les 10 derniers choisis, gardés d'une session à l'autre.
        let id = egui::Id::NULL.with("jinglestar-plugin-recents");
        ctx.data_mut(|d| {
            let list = d.get_persisted_mut_or_default::<Vec<star_vst3::PluginRef>>(id);
            list.retain(|r| r.cid != p.cid);
            list.insert(0, p.clone());
            list.truncate(10);
        });
        self.ctrl.close_plugin_editor(m, at);
        self.ctrl.set_plugin(m, at, Some(p));
        self.plugin_pick = None;
    }

    /// Menu déroulant de choix d'un plugin (comme le menu FX de Reaper) : récents, par type,
    /// par éditeur, et recherche.
    fn plugin_menu(&mut self, ui: &mut egui::Ui, m: usize, at: PlugAddr, label: &str) {
        let mut chosen = None;
        let mut search = false;
        let mut rescan = false;
        let recents_id = egui::Id::NULL.with("jinglestar-plugin-recents");
        let recents: Vec<star_vst3::PluginRef> = ui
            .ctx()
            .data_mut(|d| d.get_persisted::<Vec<star_vst3::PluginRef>>(recents_id))
            .unwrap_or_default();
        let resp = ui.menu_button(label, |ui| {
            ui.set_min_width(200.0);
            let scan = &self.ctrl.plugins.scan;
            if let Some((done, total)) = scan.progress() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(format!(
                            "{} {done}/{total}",
                            tr("Recherche des plugins…", "Scanning plugins…")
                        ))
                        .small()
                        .color(TEXT_DIM),
                    );
                });
            }
            let installed = |r: &star_vst3::PluginRef| scan.plugins.iter().find(|p| p.cid == r.cid);
            let recents: Vec<_> = recents.iter().filter_map(installed).collect();
            if !recents.is_empty() {
                ui.menu_button(tr("Récents", "Recent"), |ui| {
                    for p in recents {
                        if ui
                            .button(format!("{}  ·  {}", p.name, vendor_label(p)))
                            .clicked()
                        {
                            chosen = Some(p.to_ref());
                            ui.close();
                        }
                    }
                });
            }
            for (by_type, title) in [
                (true, tr("Par type", "By type")),
                (false, tr("Par éditeur", "By vendor")),
            ] {
                let mut groups: std::collections::BTreeMap<
                    (String, String),
                    Vec<&star_vst3::PluginInfo>,
                > = Default::default();
                for p in &scan.plugins {
                    let key = if by_type {
                        type_label(p)
                    } else {
                        vendor_label(p)
                    };
                    groups.entry((sort_key(&key), key)).or_default().push(p);
                }
                ui.add_enabled_ui(!groups.is_empty(), |ui| {
                    ui.menu_button(title, |ui| {
                        for ((_, key), list) in groups {
                            ui.menu_button(format!("{key}  ({})", list.len()), |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(500.0)
                                    .show(ui, |ui| {
                                        for p in list {
                                            let detail = if by_type {
                                                vendor_label(p)
                                            } else {
                                                type_label(p)
                                            };
                                            if ui
                                                .button(format!("{}  ·  {detail}", p.name))
                                                .on_hover_text(&p.path)
                                                .clicked()
                                            {
                                                chosen = Some(p.to_ref());
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                        }
                    });
                });
            }
            ui.separator();
            if ui.button(tr("Rechercher…", "Search…")).clicked() {
                search = true;
                ui.close();
            }
            if ui
                .add_enabled(
                    !scan.is_running(),
                    egui::Button::new(tr(
                        "Chercher à nouveau les plugins installés",
                        "Scan installed plugins again",
                    )),
                )
                .clicked()
            {
                rescan = true;
            }
            if scan.done && scan.plugins.is_empty() {
                ui.label(
                    RichText::new(tr("Aucun plugin VST3 trouvé.", "No VST3 plugin found."))
                        .color(TEXT_DIM),
                );
            }
        });
        // Premier menu ouvert : on cherche les plugins installés.
        if resp.inner.is_some()
            && !self.ctrl.plugins.scan.done
            && !self.ctrl.plugins.scan.is_running()
        {
            self.ctrl.scan_plugins();
        }
        if rescan {
            self.ctrl.scan_plugins();
        }
        if search {
            self.start_plugin_pick(m, at);
        }
        if let Some(p) = chosen {
            self.choose_plugin(ui.ctx(), m, at, p);
        }
    }

    fn start_plugin_pick(&mut self, m: usize, at: PlugAddr) {
        self.plugin_pick = Some(super::plugins::PluginPick {
            module: m,
            at,
            filter: String::new(),
        });
        if !self.ctrl.plugins.scan.done {
            self.ctrl.scan_plugins();
        }
    }

    fn plugin_chooser(&mut self, ui: &mut egui::Ui, m: usize, at: PlugAddr) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    tr("Plugin du slot", "Plugin for slot"),
                    index(at) + 1
                ))
                .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(icons::atom(Icon::Close))
                    .on_hover_text(tr("Annuler", "Cancel"))
                    .clicked()
                {
                    self.plugin_pick = None;
                }
                let scanning = self.ctrl.plugins.scan.is_running();
                if ui
                    .add_enabled(!scanning, egui::Button::new(icons::atom(Icon::Refresh)))
                    .on_hover_text(tr(
                        "Chercher à nouveau les plugins installés",
                        "Scan installed plugins again",
                    ))
                    .clicked()
                {
                    self.ctrl.scan_plugins();
                }
            });
        });
        let Some(pick) = self.plugin_pick.as_mut() else {
            return;
        };
        ui.horizontal(|ui| {
            icons::icon_only(ui, Icon::Search, TEXT_DIM);
            ui.add(
                egui::TextEdit::singleline(&mut pick.filter)
                    .hint_text(tr("Nom, éditeur ou type", "Name, vendor or type"))
                    .desired_width(f32::INFINITY),
            );
        });
        let filter = pick.filter.to_lowercase();
        if let Some((done, total)) = self.ctrl.plugins.scan.progress() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(format!(
                        "{} {done}/{total}",
                        tr("Recherche des plugins…", "Scanning plugins…")
                    ))
                    .small()
                    .color(TEXT_DIM),
                );
            });
        }
        // Classement : par type (réverb, dynamique…), par éditeur, ou liste simple.
        // Le choix est gardé d'une ouverture à l'autre.
        let group_id = egui::Id::NULL.with("jinglestar-plugin-grouping");
        let mut grouping: Grouping = ui
            .ctx()
            .data_mut(|d| *d.get_persisted_mut_or_default::<Grouping>(group_id));
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Classer", "Sort")).small().color(TEXT_DIM));
            for (g, label) in [
                (Grouping::Type, tr("par type", "by type")),
                (Grouping::Vendor, tr("par éditeur", "by vendor")),
                (Grouping::List, tr("liste", "list")),
            ] {
                if ui.selectable_label(grouping == g, label).clicked() {
                    grouping = g;
                }
            }
        });
        ui.ctx()
            .data_mut(|d| d.insert_persisted(group_id, grouping));
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let scan = &self.ctrl.plugins.scan;
                let matches: Vec<&star_vst3::PluginInfo> = scan
                    .plugins
                    .iter()
                    .filter(|p| {
                        filter.is_empty()
                            || format!("{} {} {}", p.name, p.vendor, p.category)
                                .to_lowercase()
                                .contains(&filter)
                    })
                    .collect();
                let mut row = |ui: &mut egui::Ui, p: &star_vst3::PluginInfo, detail: String| {
                    let text = RichText::new(&p.name).strong();
                    let resp = ui.horizontal(|ui| {
                        let r = ui.selectable_label(false, text);
                        ui.label(RichText::new(detail).small().color(TEXT_DIM));
                        r
                    });
                    if resp.inner.on_hover_text(&p.path).clicked() {
                        chosen = Some(p.to_ref());
                    }
                };
                match grouping {
                    Grouping::List => {
                        for p in &matches {
                            row(ui, p, format!("{} · {}", p.vendor, type_label(p)));
                        }
                    }
                    Grouping::Type | Grouping::Vendor => {
                        let mut groups: std::collections::BTreeMap<
                            (String, String),
                            Vec<&star_vst3::PluginInfo>,
                        > = Default::default();
                        for p in &matches {
                            let key = if grouping == Grouping::Type {
                                type_label(p)
                            } else {
                                vendor_label(p)
                            };
                            groups.entry((sort_key(&key), key)).or_default().push(p);
                        }
                        for ((_, key), list) in groups {
                            let header = RichText::new(format!("{key}  ({})", list.len())).strong();
                            egui::CollapsingHeader::new(header)
                                .id_salt(("plugin-group", grouping as u8, &key))
                                // Pendant une recherche, tous les groupes trouvés sont ouverts.
                                .open(if filter.is_empty() { None } else { Some(true) })
                                .show(ui, |ui| {
                                    for p in list {
                                        let detail = if grouping == Grouping::Type {
                                            vendor_label(p)
                                        } else {
                                            type_label(p)
                                        };
                                        row(ui, p, detail);
                                    }
                                });
                        }
                    }
                }
                if matches.is_empty() && scan.done {
                    ui.label(
                        RichText::new(tr("Aucun plugin VST3 trouvé.", "No VST3 plugin found."))
                            .color(TEXT_DIM),
                    );
                }
                if !scan.failed.is_empty() {
                    let list: Vec<String> = scan
                        .failed
                        .iter()
                        .map(|(p, e)| format!("{} : {e}", p.display()))
                        .collect();
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            scan.failed.len(),
                            tr("fichier(s) écarté(s)", "file(s) skipped")
                        ))
                        .small()
                        .color(TEXT_DIM),
                    )
                    .on_hover_text(list.join("\n"));
                }
            });
        if let Some(p) = chosen {
            self.choose_plugin(ui.ctx(), m, at, p);
        }
    }
}

/// Classement de la liste des plugins.
#[derive(Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
enum Grouping {
    #[default]
    Type,
    Vendor,
    List,
}

fn vendor_label(p: &star_vst3::PluginInfo) -> String {
    if p.vendor.trim().is_empty() {
        tr("Éditeur inconnu", "Unknown vendor").to_string()
    } else {
        p.vendor.trim().to_string()
    }
}

/// Type principal d'un plugin, d'après ses sous-catégories VST3 (« Fx|Reverb » → Réverbe).
fn type_label(p: &star_vst3::PluginInfo) -> String {
    let main = p
        .category
        .split('|')
        .map(str::trim)
        .find(|c| {
            !c.is_empty()
                && !matches!(
                    c.to_ascii_lowercase().as_str(),
                    "fx" | "stereo"
                        | "mono"
                        | "surround"
                        | "ambisonics"
                        | "up-downmix"
                        | "onlyrt"
                        | "onlyofflineprocess"
                        | "onlyarm"
                        | "nooffline"
                )
        })
        .unwrap_or("");
    let known: &[(&str, &str, &str)] = &[
        ("reverb", "Réverbe", "Reverb"),
        ("delay", "Délai", "Delay"),
        ("eq", "Égaliseur", "EQ"),
        ("dynamics", "Dynamique", "Dynamics"),
        ("distortion", "Distorsion", "Distortion"),
        ("modulation", "Modulation", "Modulation"),
        ("filter", "Filtre", "Filter"),
        ("pitch shift", "Hauteur", "Pitch shift"),
        ("analyzer", "Analyse", "Analyzer"),
        ("spatial", "Espace", "Spatial"),
        ("restoration", "Restauration", "Restoration"),
        ("mastering", "Mastering", "Mastering"),
        ("tools", "Outils", "Tools"),
        ("generator", "Générateur", "Generator"),
        ("instrument", "Instrument", "Instrument"),
        ("network", "Réseau", "Network"),
    ];
    let lower = main.to_ascii_lowercase();
    match known.iter().find(|(k, _, _)| *k == lower) {
        Some((_, fr, en)) => tr(fr, en).to_string(),
        None if main.is_empty() => tr("Autres", "Other").to_string(),
        None => main.to_string(),
    }
}

/// Clé de tri sans accents ni majuscules (« Égaliseur » avec les E).
fn sort_key(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}
