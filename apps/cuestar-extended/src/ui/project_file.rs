//! Interface CueStar : projet (ouvrir, nouveau, enregistrer, session), accueil, titre et anti-veille.

use super::dialogs::{Kind, Pick};
use crate::project::{self, Project};
use crate::protocol::Command;
use egui::{Color32, Key, RichText};
use star_core::i18n::tr;
use star_ui::app_bar;
use star_ui::project_flow::{start_screen, StartChoice, StartInfo};
use star_ui::theme::*;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use super::{remember_recent, CueStarApp};

impl CueStarApp {
    // ------------------------------------------------------------ projet

    pub(super) fn snapshot(&self) -> Project {
        Project {
            name: self.project_name.clone(),
            lecteur: Default::default(),
            diaporama: self.diaporama.to_data(),
            cuelist: self.cuelist.to_data(),
            presentation: self.presentation.to_data(),
            notes: self.notes.texts[0].clone(),
            notes_diaporama: self.notes.texts[1].clone(),
            notes_presentation: self.notes.texts[2].clone(),
            ext: self.ext.clone(),
        }
    }

    pub(super) fn apply_project(&mut self, p: &Project) {
        self.project_name = p.name.clone();
        self.ext = p.ext.clone();
        self.diaporama.load_data(&p.diaporama);
        self.cuelist.load_data(&p.cuelist);
        self.presentation.load_data(&p.presentation);
        // Ancien projet : la playlist du Lecteur passe dans la Cuelist.
        self.cuelist.import_lecteur(&p.lecteur);
        self.notes.texts = [
            p.notes.clone(),
            p.notes_diaporama.clone(),
            p.notes_presentation.clone(),
        ];
        self.missing = p.clone().missing_files().len();
    }

    pub(super) fn display_name(&self) -> Option<String> {
        let n = self.project_name.trim();
        if !n.is_empty() {
            return Some(n.to_string());
        }
        self.project_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|n| n.to_string_lossy().into_owned())
    }

    fn open_project(&mut self, path: PathBuf) {
        match Project::load_checked(&path) {
            Ok((mut p, repaired)) => {
                // Projet copié depuis un autre ordinateur : médias cherchés près du fichier projet.
                let moved = p.resolve_moved(&path);
                self.out.send(Command::Stop);
                self.apply_project(&p);
                self.saved = p;
                self.modified = false;
                remember_recent(&path);
                self.recent = Some(path.clone());
                self.project_path = Some(path);
                project::remember_project_path(self.project_path.as_deref());
                let mut msg = tr("Projet ouvert", "Project opened").to_string();
                if moved > 0 {
                    msg += &trf!(
                        " ({moved} média(s) retrouvé(s) près du projet)",
                        " ({moved} media found next to the project)"
                    );
                }
                if repaired {
                    self.alert = Some(tr("Le projet contenait des valeurs invalides : elles ont repris leur réglage par défaut.", "The project had invalid values: they were reset to their defaults.").into());
                }
                self.status = Some(msg);
            }
            Err(e) => self.status = Some(trf!("Ouverture impossible : {e}", "Cannot open: {e}")),
        }
    }

    pub(super) fn new_project(&mut self) {
        self.out.send(Command::Stop);
        let p = Project::default();
        self.apply_project(&p);
        self.saved = p;
        self.project_path = None;
        project::remember_project_path(None);
        self.status = Some(tr("Nouveau projet", "New project").into());
    }

    /// « Enregistrer » : dans le projet ouvert, sinon « Enregistrer sous… ».
    pub(super) fn save(&mut self, ctx: &egui::Context) {
        match self.project_path.clone() {
            Some(p) => self.save_as(p),
            None => self.dialogs.show(ctx, Pick::SaveProject, Kind::SaveProject),
        }
    }

    fn save_as(&mut self, path: PathBuf) {
        let p = self.snapshot();
        match p.save(&path) {
            Ok(()) => {
                self.status = Some(trf!(
                    "Projet enregistré : {}",
                    "Project saved: {}",
                    path.display()
                ));
                self.saved = p;
                self.modified = false;
                remember_recent(&path);
                self.recent = Some(path.clone());
                self.project_path = Some(path);
                project::remember_project_path(self.project_path.as_deref());
            }
            Err(e) => {
                self.status = Some(trf!("Enregistrement impossible : {e}", "Cannot save: {e}"));
                // Fermeture en attente de cet enregistrement : la fenêtre reste ouverte.
                self.close.abort();
                self.quit_ok = false;
            }
        }
    }

    pub(super) fn on_picked(&mut self, pick: Pick, files: Vec<PathBuf>) {
        let Some(first) = files.first().cloned() else {
            // « Enregistrer sous » annulé : la fenêtre ne se ferme pas.
            if matches!(pick, Pick::SaveProject) {
                self.close.abort();
                self.quit_ok = false;
            }
            return;
        };
        match pick {
            Pick::SaveProject => self.save_as(first),
            Pick::OpenProject => {
                self.open_project(first);
                self.start = None;
                self.ensure_output();
            }
            Pick::NotesImport => match self.notes.import(&first) {
                Ok(m) | Err(m) => self.status = Some(m),
            },
            Pick::Relocate => {
                let mut p = self.snapshot();
                let fixed = p.relocate(&first);
                self.apply_project(&p);
                self.status = Some(trf!(
                    "{fixed} média(s) retrouvé(s), {} encore introuvable(s)",
                    "{fixed} media found, {} still missing",
                    self.missing
                ));
            }
        }
    }

    /// Modifications et sauvegarde automatique de la session (deux fois par seconde au plus).
    pub(super) fn track_changes(&mut self) {
        if self.last_check.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.last_check = Instant::now();
        let now = self.snapshot();
        self.modified = now != self.saved;
        if now != self.session_saved {
            // Écriture ratée (disque plein, fichier pris par un antivirus) : réessayée à la
            // vérification suivante, et signalée une fois.
            let res = self.autosave.as_ref().map(|p| now.save_with_backup(p));
            match res {
                Some(Err(e)) => {
                    if !self.autosave_failing {
                        self.autosave_failing = true;
                        let msg = format!("Sauvegarde automatique de la session impossible ({e}) : nouvel essai toutes les demi-secondes.");
                        star_core::log::warn(&msg);
                        self.status = Some(msg);
                    }
                }
                _ => {
                    if std::mem::take(&mut self.autosave_failing) {
                        star_core::log::write("Sauvegarde automatique de la session rétablie");
                    }
                    self.session_saved = now;
                }
            }
        }
    }

    /// Écran d'accueil : dernier projet, nouveau, ouvrir (ou reprendre la session non enregistrée).
    pub(super) fn start_screen(&mut self, ui: &mut egui::Ui) {
        let Some((last_name, resume)) = self.start.clone() else {
            return;
        };
        let last = self.recent.clone();
        let info = StartInfo {
            logo: app_bar::Logo::Cue,
            app: "CueStar",
            version: crate::VERSION,
            last: last.as_deref(),
            last_name: last_name.as_deref(),
            resume,
            busy: self.dialogs.open.is_some(),
        };
        match start_screen(ui, &info) {
            Some(StartChoice::OpenLast) => {
                if let Some(p) = last {
                    self.open_project(p);
                }
                self.start = None;
                self.ensure_output();
            }
            // Nouveau projet : la sortie attend le clic sur « Plein écran ».
            Some(StartChoice::New) => {
                self.new_project();
                self.start = None;
            }
            Some(StartChoice::Open) => {
                self.dialogs
                    .show(ui.ctx(), Pick::OpenProject, Kind::OpenProject)
            }
            Some(StartChoice::Resume) => {
                self.start = None;
                self.ensure_output();
            }
            None => {}
        }
    }

    pub(super) fn flush_session(&mut self) {
        let now = self.snapshot();
        if let Some(p) = &self.autosave {
            let _ = now.save_with_backup(p);
        }
        self.session_saved = now;
    }

    /// Empêche la mise en veille tant que CueStar est ouvert, si l'option est cochée.
    pub(super) fn update_keep_awake(&mut self) {
        let want = self.prefs.prevent_sleep;
        if let Some(e) = self.keep_awake.update(
            want,
            tr("Spectacle en cours", "Show in progress"),
            "CueStar",
            "com.acetayls.CueStar",
        ) {
            self.status = Some(trf!(
                "Anti-veille indisponible : {e}",
                "Sleep prevention unavailable: {e}"
            ));
        }
    }

    pub(super) fn update_title(&mut self, ctx: &egui::Context) {
        let name = self.display_name();
        star_ui::project_flow::update_window_title(
            ctx,
            &mut self.window_title,
            "CueStar",
            name.as_deref(),
            self.modified,
        );
    }

    pub(super) fn project_title(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(buf) = self.renaming.as_mut() {
                // Entrée valide, Échap ou un clic ailleurs annule.
                let id = ui.make_persistent_id("rename-project");
                let resp = ui.add(egui::TextEdit::singleline(buf).id(id).font(egui::FontId::proportional(17.0)).desired_width(220.0));
                if !resp.has_focus() && !resp.lost_focus() {
                    resp.request_focus();
                }
                if resp.lost_focus() {
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    let name = buf.trim().to_string();
                    self.renaming = None;
                    if enter {
                        self.project_name = name;
                    }
                }
            } else {
                let name = self.display_name().unwrap_or_else(|| tr("Sans titre", "Untitled").to_string());
                let mut tip = tr("Double-clic pour renommer le projet (le fichier garde son nom)", "Double-click to rename the project (the file keeps its name)").to_string();
                if let Some(p) = &self.project_path {
                    tip = format!("{tip}\n{}", p.display());
                }
                let resp = ui
                    .add(egui::Label::new(RichText::new(&name).strong().size(20.0).color(Color32::WHITE)).truncate().sense(egui::Sense::click()))
                    .on_hover_text(tip);
                if resp.double_clicked() && !star_core::show::is_on() {
                    self.renaming = Some(name);
                }
                if self.modified {
                    ui.label(RichText::new("●").size(13.0).color(ACCENT)).on_hover_text(tr("Modifications non enregistrées", "Unsaved changes"));
                }
            }
            ui.menu_button(RichText::new("▾").color(TEXT_DIM), |ui| {
                // Mode Show : seule la langue reste.
                ui.add_enabled_ui(!star_core::show::is_on(), |ui| {
                if ui.button(tr("Nouveau (Ctrl+N)", "New (Ctrl+N)")).on_hover_text(tr("Projet vierge (les préférences de la machine sont gardées). Pensez à enregistrer le projet en cours.", "Blank project (the machine preferences are kept). Remember to save the current project.")).clicked() {
                    self.confirm_new = true;
                    ui.close();
                }
                if ui.button(tr("Ouvrir… (Ctrl+O)", "Open… (Ctrl+O)")).clicked() {
                    self.dialogs.show(ui.ctx(), Pick::OpenProject, Kind::OpenProject);
                    ui.close();
                }
                if ui.button(tr("Enregistrer sous… (Ctrl+Maj+S)", "Save as… (Ctrl+Shift+S)")).clicked() {
                    self.dialogs.show(ui.ctx(), Pick::SaveProject, Kind::SaveProject);
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Renommer le projet", "Rename the project")).clicked() {
                    self.renaming = Some(self.display_name().unwrap_or_default());
                    ui.close();
                }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    use star_core::i18n::Lang;
                    ui.label(tr("Langue", "Language"));
                    let before = self.prefs.language;
                    ui.selectable_value(&mut self.prefs.language, Lang::Fr, "Français");
                    ui.selectable_value(&mut self.prefs.language, Lang::En, "English");
                    if self.prefs.language != before {
                        star_core::i18n::set_lang(self.prefs.language);
                        self.prefs.save();
                    }
                });
            })
            .response
            .on_hover_text(tr("Nouveau, Ouvrir, Enregistrer sous", "New, Open, Save as"));
        });
    }
}
