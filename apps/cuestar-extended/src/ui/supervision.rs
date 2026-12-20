//! Interface CueStar : alertes, surveillance et relance de la sortie, fenêtre « Quitter ».

use super::dialogs::{Kind, Pick};
use crate::link::Owner;
use egui::{Color32, RichText};
use star_core::i18n::tr;
use star_ui::theme::*;
use std::time::Duration;
use std::time::Instant;

use super::preview;
use super::{CueStarApp, Resume};

impl CueStarApp {
    /// Bandeau d'alerte en haut : message important, médias introuvables.
    pub(super) fn alerts(&mut self, ui: &mut egui::Ui) {
        let banner =
            |ui: &mut egui::Ui, fill: Color32, text: String, add: &mut dyn FnMut(&mut egui::Ui)| {
                egui::Frame::new()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(text).strong().color(Color32::WHITE));
                            add(ui);
                        });
                    });
            };
        if let Some(a) = self.alert.clone() {
            let (mut close, mut restart) = (false, false);
            let frozen = self.frozen_alert.as_ref() == Some(&a);
            banner(ui, EDIT.gamma_multiply(0.8), a, &mut |ui| {
                if frozen {
                    restart = ui
                        .button(tr("Relancer la sortie", "Restart the output"))
                        .clicked();
                }
                close = ui.button("OK").clicked();
            });
            if close {
                self.alert = None;
            }
            if restart {
                self.alert = None;
                self.frozen_alert = None;
                self.restart_output();
            }
        }
        if self.missing > 0 {
            let mut relocate = false;
            let mut close = false;
            banner(
                ui,
                METER_MID.gamma_multiply(0.7),
                trf!(
                    "⚠ {} média(s) introuvable(s)",
                    "⚠ {} media missing",
                    self.missing
                ),
                &mut |ui| {
                    relocate = ui
                        .button(tr("Relocaliser…", "Relocate…"))
                        .on_hover_text(tr(
                            "Choisir un dossier où chercher les médias par leur nom",
                            "Choose a folder in which to look for the media by name",
                        ))
                        .clicked();
                    close = ui.button(tr("Ignorer", "Ignore")).clicked();
                },
            );
            if relocate {
                self.dialogs.show(ui.ctx(), Pick::Relocate, Kind::Folder);
            }
            if close {
                self.missing = 0;
            }
        }
    }

    /// Sortie plantée : relancée aussitôt (trois fois par période de deux minutes au plus, au-delà
    /// le bouton « Relancer la sortie » reste à cliquer). Sortie figée : alerte bien en vue.
    pub(super) fn watch_output(&mut self) {
        if self.out.take_crash() {
            self.output_restarts
                .retain(|t| t.elapsed() < Duration::from_secs(120));
            let msg = if self.output_restarts.len() < 3 {
                self.output_restarts.push(Instant::now());
                self.restart_output();
                tr("La sortie s'est arrêtée brutalement : elle vient d'être relancée. Le cue en cours est perdu, relancez-le.", "The output stopped abruptly and has just been restarted. The current cue was lost: play it again.")
            } else {
                tr("La sortie s'arrête sans cesse : relance automatique suspendue. Voir le journal, puis « Relancer la sortie ».", "The output keeps stopping: automatic restart suspended. Check the log, then “Restart the output”.")
            };
            star_core::log::warn(msg);
            self.alert = Some(msg.into());
        }
        match self.out.unresponsive() {
            Some(quiet) if self.frozen_alert.is_none() => {
                let msg = trf!("La sortie ne répond plus depuis {} s (image figée ?). Si elle ne revient pas : « Relancer la sortie ».", "The output has not responded for {} s (frozen picture?). If it does not come back: “Restart the output”.", quiet.as_secs());
                star_core::log::warn(&msg);
                self.alert = Some(msg.clone());
                self.frozen_alert = Some(msg);
            }
            None if self.frozen_alert.is_some() => {
                if self.alert == self.frozen_alert {
                    self.alert = None;
                }
                self.frozen_alert = None;
                star_core::log::write("La sortie répond de nouveau");
            }
            _ => {}
        }
    }

    /// « Quitter CueStar ? » : la sortie s'arrête en quittant, on ne ferme pas par mégarde.
    pub(super) fn confirm_quit_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_quit {
            return;
        }
        let st = &self.out.state;
        let on_air = st
            .current
            .as_deref()
            .or(st.slide.as_ref().map(|x| x.2.as_str()))
            .filter(|p| !p.starts_with("av://"))
            .map(preview::file_name);
        let on_air_line = on_air
            .as_ref()
            .map(|name| format!("{} « {name} »", tr("À l'écran :", "On screen:")));
        let warning = on_air_line
            .as_deref()
            .map(|line| {
                (
                    line,
                    tr(
                        "L'image s'arrêtera en quittant.",
                        "The picture will stop when quitting.",
                    ),
                )
            })
            .or_else(|| {
                star_core::show::is_on().then(|| {
                    (
                        tr("Mode Show actif.", "Show mode is on."),
                        tr(
                            "Cliquez sur Quitter pour fermer CueStar.",
                            "Click Quit to close CueStar.",
                        ),
                    )
                })
            });
        // Échap ou clic à côté : on reste (Échap ne met pas la sortie au noir au passage).
        let answer = star_ui::project_flow::quit_dialog(
            ctx,
            "cuestar-confirm-quit",
            tr("Quitter CueStar ?", "Quit CueStar?"),
            tr(
                "La fenêtre de sortie se ferme.",
                "The output window closes.",
            ),
            warning,
        );
        match answer {
            Some(true) => {
                self.confirm_quit = false;
                self.quit_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(false) => self.confirm_quit = false,
            None => {}
        }
    }

    /// Sortie relancée et prête : le module qui la tenait remet son média.
    pub(super) fn resume_output(&mut self) {
        let Some(r) = &self.resume else { return };
        if r.since.elapsed() > Duration::from_secs(30) {
            self.resume = None;
            return;
        }
        if !self.out.state.ready {
            return;
        }
        let r = self.resume.take().unwrap();
        match r.owner {
            Some(Owner::Diaporama) => {
                self.diaporama
                    .resume_after_restart(&mut self.out, r.slide.unwrap_or(0), r.paused)
            }
            Some(Owner::Cuelist) => {
                self.cuelist
                    .resume_after_restart(&mut self.out, r.time, r.paused)
            }
            Some(Owner::Presentation) => self.presentation.resume_after_restart(&mut self.out),
            _ => {}
        }
        if r.blackout {
            self.out.set_blackout(true);
        }
        star_core::log::write("Sortie relancée : le média en cours est remis à l'écran");
    }

    /// Ouvre la sortie si elle ne l'est pas encore (projet ouvert depuis l'accueil).
    pub(super) fn ensure_output(&mut self) {
        if !self.output_started {
            self.restart_output();
        }
    }

    pub(super) fn restart_output(&mut self) {
        // Relance (bouton, réglages du moteur, sortie plantée) : on note ce qui passait, pour
        // le remettre à l'écran au lieu de laisser le noir.
        let s = &self.out.state;
        if self.output_started
            && self.resume.is_none()
            && (s.current.is_some() || s.slide.is_some())
        {
            self.resume = Some(Resume {
                owner: s.owner,
                time: s.time,
                paused: s.paused,
                slide: s.slide.as_ref().map(|x| x.0),
                blackout: s.blackout,
                since: Instant::now(),
            });
        }
        self.output_started = true;
        let ctx = self.ctx.clone();
        self.pattern = None;
        self.out.start(
            &self.prefs,
            std::sync::Arc::new(move || ctx.request_repaint()),
        );
        self.cuelist.output_restarted(&self.out);
        crate::ext::output_restarted(&mut self.out);
        self.monitor.sync(&mut self.out);
    }
}
