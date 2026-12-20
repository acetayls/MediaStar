//! Interface CueStar : colonne d'aperçu, barre du haut, pastille et plein écran de la sortie.

use crate::protocol::Command;
use egui::{Align, Color32, Layout, RichText};
use star_core::i18n::tr;
use star_ui::icons::Icon;
use star_ui::theme::*;
use star_ui::{app_bar, widgets};
use std::time::Duration;

use super::{monitor_view, preview, timefmt};
use super::{CueStarApp, Tab};

impl CueStarApp {
    /// Colonne d'aperçu, tout à droite : CURRENT (cadre rouge), et NEXT (cadre vert) dans la
    /// Cuelist, le Diaporama et la Présentation.
    pub(super) fn side_column(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        {
            self.monitor.inline_frame = true;
            let ratio = monitor_view::MonitorView::screen_ratio(&self.out);
            let cuelist = self.tab == Tab::Cuelist;
            // Vignettes sur toute la largeur de la colonne, comme dans le Diaporama ; si la
            // hauteur manque, la colonne défile.
            let img = egui::vec2(w, w * ratio);

            // CURRENT : ce qui part à l'écran.
            let mut hide = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("CURRENT").strong().color(STOP));
                let s = &self.out.state;
                let name = s
                    .current
                    .as_ref()
                    .filter(|p| !p.starts_with("av://"))
                    .map(preview::file_name)
                    .unwrap_or_default();
                let left = (s.duration > 0.0)
                    .then(|| timefmt::fmt((s.duration - s.time).max(0.0), s.video_fps));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    hide = ui
                        .small_button("✕")
                        .on_hover_text(tr(
                            "Masquer l'aperçu (languette « APERÇU » à droite pour le réafficher)",
                            "Hide the preview (“PREVIEW” tab on the right to show it again)",
                        ))
                        .clicked();
                    if let Some(t) = left {
                        ui.label(RichText::new(t).monospace().small().color(TEXT_DIM))
                            .on_hover_text(tr("Temps restant", "Time left"));
                    }
                    ui.add(
                        egui::Label::new(RichText::new(name).small().color(TEXT_DIM)).truncate(),
                    );
                });
            });
            let cur = preview::slot(ui, img);
            self.monitor.paint(ui, cur, &self.out);
            preview::outline(ui, cur, STOP);
            if cuelist {
                ui.add_space(8.0);
                self.cuelist.next_preview(ui, img);
            } else if self.tab == Tab::Presentation {
                ui.add_space(8.0);
                self.presentation.next_preview(ui, img, &self.out);
            } else if self.tab == Tab::Diaporama {
                // Entre CURRENT et NEXT : le temps avant le média suivant.
                ui.add_space(6.0);
                self.diaporama.time_bar(ui, &self.out);
                ui.add_space(6.0);
                self.diaporama.next_preview(ui, img, &self.out);
            }
            if hide {
                self.cuelist.hide_preview = true;
            }
        }
    }

    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        // Barre en trois zones : le projet à gauche, les onglets au centre, la sortie et les
        // réglages à droite. Tout fait 40 px de haut, avec un cadre visible, pour se lire de loin.
        // Fenêtre étroite : onglets plus courts, puis Préférences, Monitoring, Télécommandes et
        // Aide regroupés dans un menu. Le bouton NOIR reste toujours visible à droite.
        let w = ui.available_width();
        // Trois largeurs : tout en clair ; puis Enregistrer en icône, la pastille sans le nom de
        // l'écran et des onglets plus courts ; enfin les quatre fenêtres regroupées dans un menu.
        // Onglets collés au projet (plus centrés) : la place gagnée repousse le regroupement en menu.
        let compact = w < 1400.0;
        let grouped = w < 1200.0;
        let tab_w = if compact {
            app_bar::TAB_WIDTH_COMPACT
        } else {
            app_bar::TAB_WIDTH
        };
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Calque noir au-dessus des médias : un clic le met, un autre fait revenir l'image
                // (la lecture continue dessous). Allumé, le bouton clignote.
                let black = self.out.state.blackout;
                let (text, fill) = if black {
                    let t = ui.input(|i| i.time);
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    (tr("■  NOIR ACTIF", "■  BLACK ON"), if (t * 2.0).fract() < 0.5 { Color32::from_rgb(230, 30, 30) } else { STOP })
                } else {
                    (tr("■  NOIR", "■  BLACK"), STOP)
                };
                let mut stop = egui::Button::new(RichText::new(text).strong().size(15.0).color(Color32::WHITE))
                    .fill(fill)
                    .corner_radius(8.0)
                    .min_size(egui::vec2(120.0, app_bar::BAR_H));
                if black {
                    stop = stop.stroke(egui::Stroke::new(2.0, Color32::WHITE));
                }
                let tip = if black {
                    tr("Noir en place : cliquer fait revenir l'image (la lecture a continué dessous)", "Black is on: click to bring the picture back (playback went on underneath)")
                } else {
                    tr("Noir par-dessus l'image : la lecture continue dessous, recliquer fait revenir l'image. (Échap, lui, arrête la lecture.)", "Black over the picture: playback goes on underneath, click again to bring the picture back. (Esc stops playback.)")
                };
                if ui.add(stop).on_hover_text(tip).clicked() {
                    self.out.set_blackout(!black);
                }
                ui.add_space(4.0);
                // Mode Show : un clic y entre ; pour en sortir, une confirmation.
                if star_ui::show_mode::button(ui).clicked() {
                    self.show_exit = star_ui::show_mode::toggle_or_ask();
                }
                let locked = star_core::show::is_on();
                if grouped {
                    let menu = app_bar::text_button("Menu ▾", false);
                    egui::containers::menu::MenuButton::from_button(menu)
                        .ui(ui, |ui| {
                            // Fenêtres flottantes : un clic les ouvre, un second clic les referme.
                            if ui.add_enabled(!locked, egui::Button::selectable(self.output_view.open, tr("Préférences", "Preferences"))).clicked() {
                                self.output_view.toggle();
                                ui.close();
                            }
                            if ui.selectable_label(self.monitor.open, "Monitoring").clicked() {
                                self.monitor.toggle(&mut self.out);
                                ui.close();
                            }
                            if ui.add_enabled(!locked, egui::Button::selectable(self.osc_open, tr("Télécommandes", "Remotes"))).clicked() {
                                self.osc_open = !self.osc_open;
                                ui.close();
                            }
                            if ui.selectable_label(self.ext_view.open, tr("Extended : couches, timers, DMX", "Extended: layers, timers, DMX")).clicked() {
                                self.ext_view.open = !self.ext_view.open;
                                ui.close();
                            }
                            if ui.selectable_label(self.help.open, tr("Aide (F1)", "Help (F1)")).clicked() {
                                self.help.toggle();
                                ui.close();
                            }
                        })
                        .0
                        .on_hover_text(tr("Préférences, Monitoring, Télécommandes, Aide", "Preferences, Monitoring, Remotes, Help"));
                } else {
                    // Fenêtres flottantes : un clic les ouvre, un second clic les referme.
                    // Icônes cadrées : le nom est dans l'infobulle.
                    if app_bar::icon_button(ui, Icon::Book, self.help.open, tr("Aide (F1)", "Help (F1)")).clicked() {
                        self.help.toggle();
                    }
                    let gear_tip = if locked { star_ui::show_mode::locked_tip() } else { tr("Préférences : écran et moteur de sortie, audio, mires de test, mapping 4 coins, système", "Preferences: output screen and engine, audio, test patterns, 4-corner mapping, system") };
                    if ui.add_enabled_ui(!locked, |ui| app_bar::icon_button(ui, Icon::Gear, self.output_view.open, gear_tip)).inner.clicked() {
                        self.output_view.toggle();
                    }
                    let remote_tip = if locked { star_ui::show_mode::locked_tip() } else { tr("Télécommandes : OSC, MIDI, consoles Yamaha et Midas, correspondances, raccourcis", "Remotes: OSC, MIDI, Yamaha and Midas consoles, mappings, shortcuts") };
                    if ui.add_enabled_ui(!locked, |ui| app_bar::icon_button(ui, Icon::Remote, self.osc_open, remote_tip)).inner.clicked() {
                        self.osc_open = !self.osc_open;
                    }
                    if ui
                        .add(app_bar::text_button("Extended", self.ext_view.open))
                        .on_hover_text(tr("Couches d'habillage, timers, sortie DMX, écran de retour", "Layers, timers, DMX output, return screen"))
                        .clicked()
                    {
                        self.ext_view.open = !self.ext_view.open;
                    }
                    if ui
                        .add(app_bar::text_button("Monitoring", self.monitor.open))
                        .on_hover_text(tr("Fenêtre flottante : retour de l'image envoyée sur la sortie", "Floating window: return of the picture sent to the output"))
                        .clicked()
                    {
                        self.monitor.toggle(&mut self.out);
                    }
                }
                self.output_pill(ui, compact);
                ui.add_space(8.0);
                // Partie gauche et onglets dans la place restante, coupés plutôt que de passer sous la droite.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                    // Barre commune : logo, nom et version (le logo seul en fenêtre étroite), puis le projet.
                    app_bar::identity(ui, app_bar::Logo::Cue, "CueStar Extended", grouped);
                    ui.add_space(4.0);
                    // Les onglets passent avant tout : on leur réserve leur place (largeur des trois onglets,
                    // un peu de marge car « Présentation » peut déborder de son minimum, et l'espace avant),
                    // le projet et Enregistrer se partagent le reste, et le titre se tronque en premier.
                    let tabs_room = app_bar::tabs_width(3, tab_w) + 4.0 + 20.0 + 12.0 + 8.0;
                    let left_room = (ui.available_width() - tabs_room).max(0.0);
                    let save_w = if compact { 40.0 } else { 120.0 };
                    ui.scope(|ui| {
                        ui.set_max_width(left_room);
                        ui.scope(|ui| {
                            ui.set_max_width((if grouped { 150.0_f32 } else { 220.0 }).min((left_room - save_w - 8.0).max(0.0)));
                            self.project_title(ui);
                        });
                        self.save_button_ui(ui, compact);
                    });
                    // Onglets juste après le projet, à gauche : les icônes de droite gardent la place.
                    ui.add_space(12.0);
                    app_bar::tabs(ui, &mut self.tab, &[(Tab::Cuelist, "Cuelist"), (Tab::Diaporama, tr("Diaporama", "Slideshow")), (Tab::Presentation, tr("Présentation", "Presentation"))], tab_w);
                    if self.confirm_new {
                        if ui.add(egui::Button::new(RichText::new(tr("Remplacer le projet ?", "Replace the project?")).color(Color32::WHITE)).fill(STOP)).clicked() {
                            self.confirm_new = false;
                            self.new_project();
                        }
                        if ui.button(tr("Annuler", "Cancel")).clicked() {
                            self.confirm_new = false;
                        }
                    }
                });
            });
        });
    }

    /// Bouton Enregistrer de la barre du haut (icône seule si `compact`).
    fn save_button_ui(&mut self, ui: &mut egui::Ui, compact: bool) {
        let file = self
            .project_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|n| n.to_string_lossy().into_owned());
        let tip = match &file {
            Some(n) if self.modified => trf!(
                "Enregistrer le projet « {n} » (Ctrl+S) : modifications non enregistrées",
                "Save the project “{n}” (Ctrl+S): unsaved changes"
            ),
            Some(n) => trf!(
                "Enregistrer le projet « {n} » (Ctrl+S)",
                "Save the project “{n}” (Ctrl+S)"
            ),
            None => tr(
                "Enregistrer : aucun projet ouvert, choisir où l'enregistrer (Ctrl+S)",
                "Save: no project open, choose where to save it (Ctrl+S)",
            )
            .to_string(),
        };
        // Icône et nom, en couleur quand il y a des modifications.
        if app_bar::save_button(ui, tr("Enregistrer", "Save"), self.modified, compact, &tip)
            .clicked()
        {
            self.save(ui.ctx());
        }
    }

    /// Pastille « Sortie » : verte quand la sortie tourne (avec le nom de son écran), rouge sinon,
    /// et l'interrupteur Plein écran dedans.
    fn output_pill(&mut self, ui: &mut egui::Ui, compact: bool) {
        let s = &self.out.state;
        let (bg, line, dot, ink) = if s.ready {
            (
                Color32::from_rgb(0x16, 0x26, 0x1a),
                Color32::from_rgb(0x2f, 0x6b, 0x3c),
                Color32::from_rgb(0x46, 0xd4, 0x65),
                Color32::from_rgb(0xcf, 0xee, 0xd6),
            )
        } else {
            (
                Color32::from_rgb(0x2a, 0x16, 0x16),
                Color32::from_rgb(0x6b, 0x2f, 0x2f),
                STOP,
                Color32::from_rgb(0xf0, 0xcf, 0xcf),
            )
        };
        let label = match (&s.monitor, s.ready) {
            (_, false) if !self.output_started => tr("Sortie fermée", "Output closed").to_string(),
            (_, false) => tr("Sortie arrêtée", "Output stopped").to_string(),
            (_, true) if compact => tr("Sortie", "Output").to_string(),
            (Some(m), true) => trf!("Sortie : {}", "Output: {}", m.name),
            (None, true) => tr("Sortie", "Output").to_string(),
        };
        let tip = match &s.monitor {
            Some(m) if s.ready => trf!(
                "Sortie ouverte sur {} ({} × {}, {:.0} Hz)",
                "Output open on {} ({} × {}, {:.0} Hz)",
                m.name,
                m.width,
                m.height,
                m.refresh_hz
            ),
            _ if s.ready => tr("Sortie ouverte", "Output open").to_string(),
            _ => tr(
                "Sortie pas encore ouverte, ou arrêtée",
                "Output not open yet, or stopped",
            )
            .to_string(),
        };
        egui::Frame::new()
            .fill(bg)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                // Mise en page de droite à gauche (celle de la barre) : le bouton d'abord.
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.set_height(app_bar::BAR_H - 10.0);
                self.fullscreen_button(ui, line);
                ui.add(egui::Label::new(RichText::new(label).size(13.0).color(ink)).truncate())
                    .on_hover_text(tip);
                let (r, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.5, dot);
            });
    }

    /// Interrupteur « Plein écran » de la sortie, dans la pastille Sortie. L'activer est immédiat ;
    /// le désactiver demande une confirmation (pas de clic malheureux en plein spectacle).
    fn fullscreen_button(&mut self, ui: &mut egui::Ui, line: Color32) {
        let s = &self.out.state;
        let on = s.ready && s.fullscreen;
        let waiting = !self.output_started;
        // Sortie fermée (Échap puis fermeture de sa fenêtre) : le bouton la rouvre.
        let closed = self.output_started && !s.running;
        let tip = if closed {
            tr(
                "Sortie fermée. Clic : la rouvrir en plein écran sur son écran",
                "Output closed. Click: reopen it full screen on its screen",
            )
        } else if waiting {
            tr(
                "Sortie pas encore ouverte. Clic : l'ouvrir en plein écran sur son écran",
                "Output not open yet. Click: open it full screen on its screen",
            )
        } else if !s.ready {
            tr("Sortie pas encore ouverte", "Output not open yet")
        } else if on {
            tr("Sortie en plein écran sur son écran. Clic : la passer dans une fenêtre (confirmation demandée)", "Output full screen on its screen. Click: switch it to a window (asks for confirmation)")
        } else {
            tr(
                "Sortie dans une fenêtre. Clic : la passer en plein écran sur son écran",
                "Output in a window. Click: switch it to full screen on its screen",
            )
        };
        // Plein quand la sortie est en plein écran, seulement cadré quand elle est dans une fenêtre.
        let button = egui::Button::new(
            RichText::new(if closed {
                tr("Ouvrir", "Open")
            } else {
                tr("Plein écran", "Full screen")
            })
            .size(12.0)
            .color(Color32::from_rgb(0xea, 0xfb, 0xee)),
        )
        .fill(if on { line } else { Color32::TRANSPARENT })
        .stroke(egui::Stroke::new(1.0, line))
        .corner_radius(6.0)
        .min_size(egui::vec2(0.0, 28.0));
        let resp = ui
            .add_enabled(s.ready || waiting || closed, button)
            .on_hover_text(tip)
            .on_disabled_hover_text(tip);
        if resp.clicked() {
            if waiting || closed {
                // Première ouverture (nouveau projet) ou réouverture après fermeture : directement
                // en plein écran.
                if self.prefs.windowed_if_single {
                    self.prefs.windowed_if_single = false;
                    self.prefs.save();
                }
                self.restart_output();
            } else if on && star_core::show::is_on() {
                // Mode Show : la sortie reste en plein écran (le public verrait le bureau).
            } else if on {
                self.confirm_windowed = true;
            } else {
                self.set_output_fullscreen(true);
            }
        }
    }

    /// Plein écran de la sortie, retenu pour les prochains lancements (sur un seul écran, la
    /// sortie s'ouvre alors dans une fenêtre ou en plein écran comme on l'a laissée).
    fn set_output_fullscreen(&mut self, on: bool) {
        self.out.send(Command::Fullscreen { on: Some(on) });
        if self.prefs.windowed_if_single == on {
            self.prefs.windowed_if_single = !on;
            self.prefs.save();
        }
    }

    /// Boîte de confirmation avant de sortir la sortie du plein écran.
    pub(super) fn confirm_windowed_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_windowed {
            return;
        }
        // Sortie déjà dans une fenêtre (touche F, Échap sur la sortie) : plus rien à confirmer.
        if !self.out.state.fullscreen {
            self.confirm_windowed = false;
            return;
        }
        // Échap ou clic à côté : on reste en plein écran.
        let body = tr("La sortie passe dans une fenêtre : le public verra le bureau autour de l'image. La lecture continue.", "The output switches to a window: the audience will see the desktop around the picture. Playback goes on.");
        if let Some(yes) = preview::confirm(
            ctx,
            "confirm_windowed",
            360.0,
            tr("Quitter le plein écran ?", "Leave full screen?"),
            body,
            tr("Passer dans une fenêtre", "Switch to a window"),
            tr("Rester en plein écran", "Stay full screen"),
        ) {
            self.confirm_windowed = false;
            if yes {
                self.set_output_fullscreen(false);
            }
        }
    }

    pub(super) fn output_badge(&mut self, ui: &mut egui::Ui) {
        let s = &self.out.state;
        if !self.output_started {
            widgets::status_dot(
                ui,
                TEXT_DIM,
                tr(
                    "Sortie pas encore ouverte (Plein écran pour l'ouvrir)",
                    "Output not open yet (Full screen to open it)",
                ),
            );
        } else if !s.running {
            if ui
                .button(tr("Relancer la sortie", "Restart the output"))
                .clicked()
            {
                self.restart_output();
            }
            widgets::status_dot(ui, STOP, tr("Sortie arrêtée", "Output stopped"));
        } else if !s.ready {
            widgets::status_dot(
                ui,
                METER_MID,
                tr("Ouverture de la sortie…", "Opening the output…"),
            );
        } else {
            let m = s.monitor.clone().unwrap_or_default();
            let mode = if s.fullscreen {
                tr("plein écran", "full screen")
            } else {
                tr("fenêtre", "window")
            };
            let txt = trf!(
                "Sortie : {}×{} @ {:.2} Hz, {mode}",
                "Output: {}×{} @ {:.2} Hz, {mode}",
                m.width,
                m.height,
                m.refresh_hz
            );
            let color = if s.mpv.is_some() { GO } else { METER_MID };
            widgets::status_dot(ui, color, txt).on_hover_text(m.name);
        }
    }
}
