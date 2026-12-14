//! Interface JingleStar : grille des jingles, éditeur de jingle et égaliseur du module.

use egui::{vec2, Align, Color32, CornerRadius, Layout, Rect, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use crate::audio::mixer::JINGLE_SLOTS;
use crate::project::DEFAULT_COLORS;
use star_core::i18n::tr;
use star_ui::icons::{self, Icon};

use super::{
    dropped, load_status, sound_editor, DropTarget, JinglePayload, JingleStarApp, TrackPayload,
};

impl JingleStarApp {
    // ---------------------------------------------------------------- jingles

    pub(super) fn jingle_grid(&mut self, ui: &mut egui::Ui, m: usize, area: Rect) {
        let (cols, rows) = (3usize, 4usize);
        let gap = 6.0;
        let w = (area.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let h = (area.height() - gap * (rows as f32 - 1.0)) / rows as f32;
        let hover_pos = self.drag_pos;
        // Mode Show : les jingles partent, mais rien ne s'y change (son, volume, menu, glisser).
        let locked = star_core::show::is_on();
        for s in 0..JINGLE_SLOTS {
            let (r, c) = (s / cols, s % cols);
            let rect = Rect::from_min_size(
                area.min + vec2(c as f32 * (w + gap), r as f32 * (h + gap)),
                vec2(w, h),
            );
            self.drop_targets.push((rect, DropTarget::Jingle(m, s)));
            let slot = self.ctrl.jingle(m, s).cloned();
            let pos = self.ctrl.engine.telemetry.position(m, s);
            let rate = self
                .ctrl
                .device
                .as_ref()
                .map(|d| d.sample_rate)
                .unwrap_or(48_000) as f64;
            let (progress, duration_label) = match (&slot, pos) {
                (Some(j), Some((p, len))) => {
                    let (start, _, _, end) = j.sound.markers(len as f64 / rate);
                    let t = p as f64 / rate;
                    let span = (end - start).max(1e-6);
                    let elapsed = fmt_tenths(t - start);
                    // En boucle, la fin n'arrive qu'à l'arrêt : « BOUCLE » à la place du temps restant.
                    let remaining = if j.sound.looping {
                        tr("BOUCLE", "LOOP").to_string()
                    } else {
                        format!("-{}", fmt_tenths((end - t).max(0.0) + 0.099))
                    };
                    (
                        Some((((t - start) / span) as f32, elapsed, remaining)),
                        None,
                    )
                }
                (Some(j), None) => {
                    let label = self.ctrl.duration_of(&j.path).map(|d| {
                        let (st, _, _, end) = j.sound.markers(d);
                        fmt_tenths(end - st)
                    });
                    (None, label)
                }
                _ => (None, None),
            };
            // Marquage du manque : fichier introuvable ou sortie son absente.
            let lack = slot
                .as_ref()
                .and_then(|j| self.ctrl.media_lack(Some(&j.path)));
            let view = SlotView {
                index: s,
                name: slot.as_ref().map(|j| j.name.as_str()),
                color: slot.as_ref().map(|j| j.color).unwrap_or(DEFAULT_COLORS[0]),
                playing: pos.is_some(),
                fading: pos.is_some() && self.ctrl.engine.telemetry.is_fading(m, s),
                progress,
                duration_label,
                loading: slot
                    .as_ref()
                    .map(|j| self.ctrl.is_loading(&j.path))
                    .unwrap_or(false),
                error: lack.is_some()
                    || slot
                        .as_ref()
                        .map(|j| self.ctrl.load_errors.contains_key(&j.path))
                        .unwrap_or(false),
                looping: slot.as_ref().map(|j| j.sound.looping).unwrap_or(false),
                exclusive: slot.as_ref().is_some_and(|j| j.exclusive),
                selected: self.selected == Some((m, s)),
                edit_mode: self.edit_mode[m],
                drop_hover: hover_pos.map(|p| rect.contains(p)).unwrap_or(false)
                    || ((egui::DragAndDrop::has_payload_of_type::<TrackPayload>(ui.ctx())
                        || egui::DragAndDrop::payload::<JinglePayload>(ui.ctx())
                            .is_some_and(|j| (j.module, j.slot) != (m, s)))
                        && ui
                            .ctx()
                            .pointer_hover_pos()
                            .is_some_and(|p| rect.contains(p))),
                eq: slot
                    .as_ref()
                    .map(|j| !j.sound.eq.is_flat())
                    .unwrap_or(false),
                fx: slot
                    .as_ref()
                    .is_some_and(|j| !crate::project::no_plugin(&j.plugins)),
            };
            // Mode édition : le glisser a sa propre zone, posée avant le bouton donc sous lui.
            // Posée par-dessus, elle prenait tous les clics (sélection, menu du clic droit).
            if self.edit_mode[m] {
                if let Some(j) = &slot {
                    let drag = ui.interact(
                        rect,
                        ui.make_persistent_id(("jingle-drag", m, s)),
                        egui::Sense::drag(),
                    );
                    if drag.drag_started() || drag.dragged() {
                        drag.dnd_set_drag_payload(JinglePayload {
                            module: m,
                            slot: s,
                            name: j.name.clone(),
                        });
                    }
                }
            }
            let resp = jingle_button(ui, rect, &view);
            let resp = match &lack {
                Some(t) => resp.on_hover_text(t),
                None => resp,
            };
            if self.edit_mode[m] && slot.is_some() && resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if let Some(j) = &slot {
                if let Some(v) = jingle_volume(
                    ui,
                    ui.make_persistent_id(("jingle_db", m, s)),
                    rect,
                    j.sound.volume_db,
                    pos.is_some(),
                )
                .filter(|_| !locked)
                {
                    self.ctrl.update_jingle(m, s, |j| j.sound.volume_db = v);
                }
            }
            // Morceau glissé depuis une playlist : il devient le son de ce bouton.
            if let Some(track) = dropped::<TrackPayload>(&resp).filter(|_| !locked) {
                self.ctrl.assign_jingle(m, s, track.path.clone());
                continue;
            }
            // Mode édition : un jingle se glisse vers un autre emplacement (échange s'il est occupé).
            // Relâché sur son propre bouton, c'est un simple clic : il reste traité comme tel.
            if let Some(j) = dropped::<JinglePayload>(&resp) {
                if (j.module, j.slot) != (m, s) {
                    self.ctrl.move_jingle((j.module, j.slot), (m, s));
                    if self.selected == Some((j.module, j.slot)) {
                        self.selected = Some((m, s));
                    }
                    continue;
                }
            }
            if !self.edit_mode[m] && slot.is_some() {
                // En lecture, le jingle part dès l'appui.
                if pressed(ui, &resp) {
                    self.ctrl.trigger_jingle(m, s);
                }
            } else if resp.clicked() && !locked {
                if self.edit_mode[m] {
                    if slot.is_none() {
                        self.pick_jingle_file(&ui.ctx().clone(), m, s);
                    }
                    self.selected = Some((m, s));
                } else {
                    // Bouton vide : on propose directement de choisir un son.
                    self.pick_jingle_file(&ui.ctx().clone(), m, s);
                }
            }
            if locked {
                continue;
            }
            resp.context_menu(|ui| {
                if ui
                    .button(tr("Choisir un fichier…", "Choose a file…"))
                    .clicked()
                {
                    self.pick_jingle_file(&ui.ctx().clone(), m, s);
                    ui.close();
                }
                if slot.is_some() {
                    if ui.button(tr("Éditer…", "Edit…")).clicked() {
                        // Ouvre l'éditeur sans passer le module en mode édition.
                        self.selected = Some((m, s));
                        ui.close();
                    }
                    if ui.button(tr("Vider", "Clear")).clicked() {
                        self.ctrl.clear_jingle(m, s);
                        ui.close();
                    }
                }
            });
        }
    }

    pub(super) fn jingle_editor(&mut self, ctx: &egui::Context) {
        let Some((m, s)) = self.selected else { return };
        let Some(j) = self.ctrl.jingle(m, s).cloned() else {
            self.selected = None;
            return;
        };
        let mut done = false;
        let mut open = true;
        egui::Window::new(format!("Jingle {}.{} — {}", m + 1, s + 1, j.name))
            .id(egui::Id::unique("jingle-editor"))
            .open(&mut open)
            .default_width(620.0)
            .resizable(true)
            .collapsible(false)
            .max_height((ctx.content_rect().height() - 60.0).max(200.0))
            .show(ctx, |ui| {
                // Ascenseur quand la fenêtre de JingleStar est plus petite que l'éditeur.
                egui::ScrollArea::vertical()
                    .id_salt("jingle-editor-scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut j2 = j.clone();
                        if sound_editor::listen_button(
                            ui,
                            ("jingle-listen", m, s),
                            self.ctrl.is_jingle_playing(m, s),
                        ) {
                            self.ctrl.trigger_jingle(m, s);
                        }
                        ui.add_space(4.0);
                        egui::Grid::new("jingle-fields")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(tr("Nom", "Name"));
                                ui.text_edit_singleline(&mut j2.name);
                                ui.end_row();

                                ui.label(tr("Fichier", "File"));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(j.path.display().to_string())
                                            .color(TEXT_DIM)
                                            .small(),
                                    );
                                    if ui.button(tr("Changer…", "Change…")).clicked() {
                                        self.pick_jingle_file(&ui.ctx().clone(), m, s);
                                    }
                                });
                                ui.end_row();

                                sound_editor::sound_rows(ui, &mut j2.sound, true);

                                ui.label(tr("Exclusif", "Exclusive"));
                                ui.checkbox(
                                    &mut j2.exclusive,
                                    tr(
                                        "Arrête les autres jingles du module au lancement",
                                        "Stops the module's other jingles on launch",
                                    ),
                                );
                                ui.end_row();

                                ui.label(tr("Raccourci", "Shortcut"));
                                self.hotkey_row(ui, m, s, &mut j2.hotkey);
                                ui.end_row();

                                ui.label(tr("Couleur", "Color"));
                                ui.horizontal(|ui| {
                                    for c in DEFAULT_COLORS {
                                        let (r, resp) = ui.allocate_exact_size(
                                            vec2(20.0, 20.0),
                                            egui::Sense::click(),
                                        );
                                        ui.painter().rect_filled(r, CornerRadius::same(3), rgb(c));
                                        if j2.color == c {
                                            ui.painter().rect_stroke(
                                                r,
                                                CornerRadius::same(3),
                                                Stroke::new(2.0, Color32::WHITE),
                                                egui::StrokeKind::Outside,
                                            );
                                        }
                                        if resp.clicked() {
                                            j2.color = c;
                                        }
                                    }
                                });
                                ui.end_row();
                            });

                        ui.add_space(6.0);
                        let buf = self.ctrl.buffer_of(&j.path);
                        let status = load_status(&self.ctrl, &j.path);
                        let playhead = self.ctrl.engine.telemetry.position(m, s).map(|(p, _)| p);
                        let rate = self.ctrl.sample_rate();
                        if let Some(frame) = sound_editor::sound_waveform_and_eq(
                            ui,
                            ("jingle", m, s),
                            &mut j2.sound,
                            buf.as_deref(),
                            status,
                            playhead,
                            rate,
                        ) {
                            self.ctrl.jingle_seek(m, s, frame);
                        }
                        self.clip_plugins_section(ui, m, s);

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .button((icons::atom(Icon::Check), tr("Terminé", "Done")))
                                    .clicked()
                                {
                                    done = true;
                                }
                                if ui
                                    .button(
                                        RichText::new(tr("Vider l'emplacement", "Clear slot"))
                                            .color(STOP),
                                    )
                                    .clicked()
                                {
                                    self.ctrl.clear_jingle(m, s);
                                    done = true;
                                }
                            });
                        });

                        if j2 != j {
                            // Les plugins se règlent à part (section ci-dessus, fenêtres des plugins).
                            self.ctrl.update_jingle(m, s, |slot| {
                                let plugins = std::mem::take(&mut slot.plugins);
                                *slot = j2;
                                slot.plugins = plugins;
                            });
                        }
                    });
            });
        if !open || done {
            // Fin de l'édition : le module repasse en mode lecture, un clic relance le son.
            self.hotkey_capture = None;
            self.hotkey_msg = None;
            self.selected = None;
            self.edit_mode[m] = false;
        }
    }

    pub(super) fn module_eq_window(&mut self, ctx: &egui::Context) {
        let Some(m) = self.module_eq else { return };
        if m >= self.ctrl.project.module_count {
            self.module_eq = None;
            return;
        }
        let mut open = true;
        let mut eq = self.ctrl.project.modules[m].eq;
        let rate = self.ctrl.sample_rate();
        egui::Window::new(format!(
            "{} — {}",
            tr("Égaliseur", "Equalizer"),
            self.ctrl.project.modules[m].name
        ))
        .id(egui::Id::unique("module-eq"))
        .open(&mut open)
        .default_width(640.0)
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(
                    "S'applique à tout le module.",
                    "Applies to the whole module.",
                ))
                .small()
                .color(TEXT_DIM),
            );
            if star_ui::eq_view::eq_editor(ui, ("module", m), &mut eq, rate) {
                self.ctrl.set_module_eq(m, eq);
            }
        });
        if !open {
            self.module_eq = None;
        }
    }
}
