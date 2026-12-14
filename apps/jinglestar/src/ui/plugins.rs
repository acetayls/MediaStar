//! Fenêtre des plugins VST3 d'un module : 4 slots, choix du plugin, contournement,
//! ouverture de sa fenêtre d'édition.

use egui::{Color32, RichText};
use star_core::i18n::tr;
use star_ui::icons::{self, Icon};

use super::theme::*;
use super::JingleStarApp;
use crate::controller::SlotStatus;
use crate::project::MODULE_PLUGIN_SLOTS;

/// Choix d'un plugin en cours : module, slot, texte de recherche.
pub(super) struct PluginPick {
    pub module: usize,
    pub slot: usize,
    pub filter: String,
}

impl JingleStarApp {
    /// Le module a-t-il au moins un plugin ?
    pub(super) fn module_has_plugins(&self, m: usize) -> bool {
        self.ctrl.project.modules[m].plugins.iter().any(|s| s.plugin.is_some())
    }

    pub(super) fn module_plugins_window(&mut self, ctx: &egui::Context) {
        let Some(m) = self.module_plugins else { return };
        if m >= self.ctrl.project.module_count {
            self.module_plugins = None;
            return;
        }
        let locked = star_core::show::is_on();
        let mut open = true;
        let title = format!("{} — {}", tr("Plugins", "Plugins"), self.ctrl.project.modules[m].name);
        egui::Window::new(title)
            .id(egui::Id::unique("module-plugins"))
            .open(&mut open)
            .default_width(520.0)
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(tr(
                        "Plugins VST3 traités dans l'ordre, avant l'égaliseur et le volume du module. \
                         Ils tournent dans un processus à part : si l'un d'eux plante, le son continue sans effets.",
                        "VST3 plugins processed in order, before the module equalizer and volume. \
                         They run in a separate process: if one crashes, sound keeps playing without effects.",
                    ))
                    .small()
                    .color(TEXT_DIM),
                );
                self.plugins_health(ui, m);
                ui.separator();
                for slot in 0..MODULE_PLUGIN_SLOTS {
                    self.plugin_slot_row(ui, m, slot, locked);
                }
                if !locked {
                    if let Some(pick) = self.plugin_pick.as_ref().filter(|p| p.module == m) {
                        let slot = pick.slot;
                        ui.separator();
                        self.plugin_chooser(ui, m, slot);
                    }
                }
            });
        if !open {
            self.module_plugins = None;
            self.plugin_pick = None;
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
                    RichText::new(tr("Plugins arrêtés : le son passe sans effets.", "Plugins stopped: sound plays without effects.")).color(STOP),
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

    fn plugin_slot_row(&mut self, ui: &mut egui::Ui, m: usize, slot: usize, locked: bool) {
        let cfg = self.ctrl.project.modules[m].plugins[slot].clone();
        let status = self.ctrl.plugins.status(m, slot);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}", slot + 1)).strong().color(Color32::BLACK).background_color(if cfg.plugin.is_some() { ACCENT } else { TEXT_DIM }));
            let Some(plugin) = &cfg.plugin else {
                ui.label(RichText::new(tr("— vide —", "— empty —")).color(TEXT_DIM));
                if !locked && ui.button(tr("Ajouter…", "Add…")).clicked() {
                    self.start_plugin_pick(m, slot);
                }
                return;
            };
            let name = RichText::new(&plugin.name).strong().color(if cfg.bypass { TEXT_DIM } else { TEXT });
            let resp = ui.label(name);
            let resp = if plugin.vendor.is_empty() { resp } else { resp.on_hover_text(&plugin.vendor) };
            match &status {
                SlotStatus::Loading => {
                    ui.spinner();
                }
                SlotStatus::Error(e) => {
                    icons::icon_only(ui, Icon::Warning, STOP).on_hover_text(format!(
                        "{} : {e}\n{}",
                        tr("Plugin non chargé", "Plugin not loaded"),
                        tr("Le son passe sans ce plugin. Ses réglages sont gardés.", "Sound bypasses this plugin. Its settings are kept.")
                    ));
                }
                _ => {}
            }
            let _ = resp;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !locked {
                    if ui.button(icons::atom(Icon::Trash)).on_hover_text(tr("Retirer le plugin", "Remove plugin")).clicked() {
                        self.ctrl.close_plugin_editor(m, slot);
                        self.ctrl.set_module_plugin(m, slot, None);
                    }
                    if ui.small_button("▼").on_hover_text(tr("Descendre", "Move down")).clicked() && slot + 1 < MODULE_PLUGIN_SLOTS {
                        self.ctrl.swap_module_plugins(m, slot, slot + 1);
                    }
                    if ui.small_button("▲").on_hover_text(tr("Monter", "Move up")).clicked() && slot > 0 {
                        self.ctrl.swap_module_plugins(m, slot, slot - 1);
                    }
                    if ui.button(tr("Changer…", "Change…")).clicked() {
                        self.start_plugin_pick(m, slot);
                    }
                }
                let bypass_text = RichText::new("BYPASS").small().strong().color(if cfg.bypass { STOP } else { TEXT_DIM });
                if ui
                    .selectable_label(cfg.bypass, bypass_text)
                    .on_hover_text(tr("Contourner : le son passe sans ce plugin", "Bypass: sound skips this plugin"))
                    .clicked()
                {
                    self.ctrl.set_module_plugin_bypass(m, slot, !cfg.bypass);
                }
                let ready = matches!(status, SlotStatus::Ready { .. });
                let open = self.ctrl.plugins.editor_open(m, slot);
                if ui
                    .add_enabled(ready, egui::Button::selectable(open, tr("Éditer", "Edit")))
                    .on_hover_text(tr("Ouvrir la fenêtre du plugin", "Open the plugin window"))
                    .clicked()
                {
                    if open {
                        self.ctrl.close_plugin_editor(m, slot);
                    } else {
                        self.ctrl.open_plugin_editor(m, slot);
                    }
                }
            });
        });
    }

    fn start_plugin_pick(&mut self, m: usize, slot: usize) {
        self.plugin_pick = Some(super::plugins::PluginPick { module: m, slot, filter: String::new() });
        if !self.ctrl.plugins.scan.done {
            self.ctrl.scan_plugins();
        }
    }

    fn plugin_chooser(&mut self, ui: &mut egui::Ui, m: usize, slot: usize) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} {}", tr("Plugin du slot", "Plugin for slot"), slot + 1)).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(icons::atom(Icon::Close)).on_hover_text(tr("Annuler", "Cancel")).clicked() {
                    self.plugin_pick = None;
                }
                let scanning = self.ctrl.plugins.scan.is_running();
                if ui
                    .add_enabled(!scanning, egui::Button::new(icons::atom(Icon::Refresh)))
                    .on_hover_text(tr("Chercher à nouveau les plugins installés", "Scan installed plugins again"))
                    .clicked()
                {
                    self.ctrl.scan_plugins();
                }
            });
        });
        let Some(pick) = self.plugin_pick.as_mut() else { return };
        ui.horizontal(|ui| {
            icons::icon_only(ui, Icon::Search, TEXT_DIM);
            ui.add(egui::TextEdit::singleline(&mut pick.filter).hint_text(tr("Nom, éditeur ou type", "Name, vendor or type")).desired_width(f32::INFINITY));
        });
        let filter = pick.filter.to_lowercase();
        if let Some((done, total)) = self.ctrl.plugins.scan.progress() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(format!("{} {done}/{total}", tr("Recherche des plugins…", "Scanning plugins…"))).small().color(TEXT_DIM));
            });
        }
        let mut chosen = None;
        egui::ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]).show(ui, |ui| {
            let scan = &self.ctrl.plugins.scan;
            let mut shown = 0;
            for p in &scan.plugins {
                let hay = format!("{} {} {}", p.name, p.vendor, p.category).to_lowercase();
                if !filter.is_empty() && !hay.contains(&filter) {
                    continue;
                }
                shown += 1;
                let text = format!("{}   ·   {}   ·   {}", p.name, p.vendor, p.category.trim_start_matches("Fx|").replace('|', ", "));
                if ui.selectable_label(false, text).on_hover_text(&p.path).clicked() {
                    chosen = Some(p.to_ref());
                }
            }
            if shown == 0 && scan.done {
                ui.label(RichText::new(tr("Aucun plugin VST3 trouvé.", "No VST3 plugin found.")).color(TEXT_DIM));
            }
            if !scan.failed.is_empty() {
                let list: Vec<String> = scan.failed.iter().map(|(p, e)| format!("{} : {e}", p.display())).collect();
                ui.label(
                    RichText::new(format!("{} {}", scan.failed.len(), tr("fichier(s) écarté(s)", "file(s) skipped"))).small().color(TEXT_DIM),
                )
                .on_hover_text(list.join("\n"));
            }
        });
        if let Some(p) = chosen {
            self.ctrl.close_plugin_editor(m, slot);
            self.ctrl.set_module_plugin(m, slot, Some(p));
            self.plugin_pick = None;
        }
    }
}
