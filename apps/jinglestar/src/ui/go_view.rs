//! Module Cuelist : la conduite, le cue en cours, le cue en attente et le gros bouton GO.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Rect, RichText, Sense, Stroke,
    StrokeKind,
};

use super::dialogs::{Kind, Pick};
use super::theme::*;
use super::widgets::*;
use super::{load_status, sound_editor, DropTarget, JingleStarApp, TrackPayload};
use crate::project::CueFollow;
use star_core::i18n::tr;

/// Cue en cours de glisser pour changer l'ordre de la conduite.
pub(super) struct CuePayload {
    pub module: usize,
    pub index: usize,
    pub name: String,
}

const ROW_H: f32 = 26.0;

/// Bouton GO BACK, à droite du GO : annule le dernier GO ; éteint quand il n'y a rien à annuler.
fn go_back_button(
    ui: &mut egui::Ui,
    rect: Rect,
    id: Id,
    enabled: bool,
    key: bool,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter_at(rect.expand(1.0));
    let r = CornerRadius::same(6);
    let base = if enabled {
        ACCENT.gamma_multiply(0.85)
    } else {
        PANEL_HI
    };
    let fill = if !enabled {
        base
    } else if resp.is_pointer_button_down_on() {
        base.gamma_multiply(0.8)
    } else if resp.hovered() {
        ACCENT
    } else {
        base
    };
    p.rect_filled(rect, r, fill);
    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0, Color32::from_black_alpha(110)),
        StrokeKind::Inside,
    );
    let fg = if enabled { Color32::BLACK } else { TEXT_DIM };
    let size = (rect.height() * 0.28).clamp(13.0, 20.0);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "GO BACK",
        FontId::proportional(size),
        fg,
    );
    if key {
        p.text(
            rect.right_bottom() + vec2(-8.0, -5.0),
            Align2::RIGHT_BOTTOM,
            tr("Retour arr.", "Backspace"),
            FontId::proportional(10.5),
            fg.gamma_multiply(0.7),
        );
    }
    resp
}

/// Gros bouton GO, éteint quand la conduite est terminée.
fn go_button(ui: &mut egui::Ui, rect: Rect, id: Id, enabled: bool) -> egui::Response {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter_at(rect.expand(1.0));
    let r = CornerRadius::same(6);
    let fill = if !enabled {
        PANEL_HI
    } else if resp.is_pointer_button_down_on() {
        GO.gamma_multiply(0.8)
    } else if resp.hovered() {
        GO.gamma_multiply(1.15)
    } else {
        GO
    };
    p.rect_filled(rect, r, fill);
    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0, Color32::from_black_alpha(110)),
        StrokeKind::Inside,
    );
    let fg = if enabled {
        Color32::from_rgb(0x0c, 0x1a, 0x0e)
    } else {
        TEXT_DIM
    };
    let size = (rect.height() * 0.5).clamp(16.0, 34.0);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "GO",
        FontId::proportional(size),
        fg,
    );
    p.text(
        rect.right_bottom() + vec2(-8.0, -5.0),
        Align2::RIGHT_BOTTOM,
        tr("Espace", "Space"),
        FontId::proportional(10.5),
        fg.gamma_multiply(0.7),
    );
    resp
}

impl JingleStarApp {
    /// Réglages d'un cue : les mêmes que ceux d'un jingle (sans boucle), plus la suite à donner.
    pub(super) fn cue_editor_window(&mut self, ctx: &egui::Context) {
        let Some((m, i)) = self.cue_editor else {
            return;
        };
        let Some(c) = self.ctrl.cues(m).get(i).cloned() else {
            self.cue_editor = None;
            return;
        };
        let mut open = true;
        let mut done = false;
        egui::Window::new(format!("Cue {} — {}", i + 1, c.name))
            .id(Id::unique("cue-editor"))
            .open(&mut open)
            .default_width(620.0)
            .resizable(true)
            .collapsible(false)
            .max_height((ctx.content_rect().height() - 60.0).max(200.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("cue-editor-scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut c2 = c.clone();
                        let playing = self.ctrl.cue_position(m, i).is_some();
                        if sound_editor::listen_button(ui, ("cue-listen", m, i), playing) {
                            if playing {
                                self.ctrl.stop_cue(m, i);
                            } else {
                                self.ctrl.play_cue(m, i);
                            }
                        }
                        ui.add_space(4.0);
                        egui::Grid::new("cue-fields")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(tr("Nom", "Name"));
                                ui.text_edit_singleline(&mut c2.name);
                                ui.end_row();

                                ui.label(tr("Fichier", "File"));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(c.path.display().to_string())
                                            .color(TEXT_DIM)
                                            .small(),
                                    );
                                    if ui.button(tr("Changer…", "Change…")).clicked() {
                                        self.dialogs.show(
                                            ui.ctx(),
                                            Pick::CueFile(m, i),
                                            Kind::Audio,
                                        );
                                    }
                                });
                                ui.end_row();

                                sound_editor::sound_rows(ui, &mut c2.sound, true);

                                ui.label(tr("À la fin", "When it ends"));
                                ui.horizontal(|ui| {
                                    ui.radio_value(
                                        &mut c2.follow,
                                        CueFollow::Stop,
                                        tr("Arrêter (attendre le GO)", "Stop (wait for GO)"),
                                    );
                                    ui.radio_value(
                                        &mut c2.follow,
                                        CueFollow::Continue,
                                        tr(
                                            "Enchaîner sur le cue suivant",
                                            "Continue with the next cue",
                                        ),
                                    );
                                });
                                ui.end_row();

                                ui.label(tr("Au lancement", "On launch"));
                                ui.checkbox(
                                    &mut c2.stop_others,
                                    tr(
                                        "Arrête les autres cues du module",
                                        "Stops the module's other cues",
                                    ),
                                );
                                ui.end_row();

                                ui.label(tr("Note", "Note"));
                                ui.add(
                                    egui::TextEdit::multiline(&mut c2.note)
                                        .desired_rows(2)
                                        .desired_width(f32::INFINITY)
                                        .hint_text(tr(
                                            "Affichée sous le cue en attente (« top comédien »…)",
                                            "Shown under the standby cue (\"actor's cue\"…)",
                                        )),
                                );
                                ui.end_row();
                            });

                        ui.add_space(6.0);
                        let buf = self.ctrl.buffer_of(&c.path);
                        let status = load_status(&self.ctrl, &c.path);
                        let playhead = self.ctrl.cue_position(m, i).map(|(p, _)| p);
                        let rate = self.ctrl.sample_rate();
                        if let Some(frame) = sound_editor::sound_waveform_and_eq(
                            ui,
                            ("cue", m, i),
                            &mut c2.sound,
                            buf.as_deref(),
                            status,
                            playhead,
                            rate,
                        ) {
                            self.ctrl.cue_seek(m, i, frame);
                        }
                        self.clip_plugins_section(ui, m, i);

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button((
                                            star_ui::icons::atom(star_ui::icons::Icon::Check),
                                            tr("Terminé", "Done"),
                                        ))
                                        .clicked()
                                    {
                                        done = true;
                                    }
                                },
                            );
                        });

                        if c2 != c {
                            // Les plugins se règlent à part (section ci-dessus, fenêtres des plugins).
                            self.ctrl.update_cue(m, i, |cue| {
                                let plugins = std::mem::take(&mut cue.plugins);
                                *cue = c2;
                                cue.plugins = plugins;
                            });
                        }
                    });
            });
        if !open || done {
            self.cue_editor = None;
        }
    }

    /// Raccourcis clavier de la Cuelist (hors saisie de texte), pour le premier module Cuelist :
    /// P = pause / reprise, flèches Haut / Bas = cue précédent / suivant en attente, sans GO.
    /// Sans module Cuelist, les touches ne sont pas consommées.
    pub(super) fn go_shortcuts(&mut self, ctx: &egui::Context) {
        let Some(m) = self.ctrl.first_go_module() else {
            return;
        };
        let none = egui::Modifiers::NONE;
        let (pause, up, down) = ctx.input_mut(|i| {
            (
                star_ui::widgets::consume_press(i, egui::Key::P),
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::ArrowDown),
            )
        });
        if pause {
            self.ctrl.cue_toggle_pause(m);
        }
        if up {
            self.ctrl.cue_step(m, -1);
        }
        if down {
            self.ctrl.cue_step(m, 1);
        }
        // Retour arrière : GO BACK, sauf si un jingle a déjà cette touche (projet d'avant).
        let back = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Backspace, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none())));
        if back && self.jingle_with_hotkey("Backspace", None).is_none() {
            self.ctrl.cue_go_back(m);
        }
    }

    pub(super) fn go_view(&mut self, ui: &mut egui::Ui, m: usize, area: Rect) {
        self.drop_targets.push((area, DropTarget::Go(m)));
        let editing = self.edit_mode[m];
        let cues = self.ctrl.cues(m).to_vec();
        let len = cues.len();
        let standby = self.ctrl.gos[m].standby.min(len);
        let rate = self
            .ctrl
            .device
            .as_ref()
            .map(|d| d.sample_rate)
            .unwrap_or(48_000) as f64;
        // Mode Show : GO, attente, lecture et arrêt seulement ; la conduite ne change pas.
        let locked = star_core::show::is_on();

        ui.horizontal(|ui| {
            if add_button(ui, tr("Ajouter des sons…", "Add sounds…"), !locked).clicked() {
                self.dialogs
                    .show(ui.ctx(), Pick::CueFiles(m), Kind::AudioMany);
            }
            if editing
                && len > 0
                && ui
                    .button(star_ui::icons::atom(star_ui::icons::Icon::Trash))
                    .on_hover_text(tr("Vider la conduite", "Clear the cue list"))
                    .clicked()
            {
                self.ctrl.clear_cues(m);
            }
            let count = if len == 1 {
                "1 cue".to_string()
            } else {
                format!("{len} cues")
            };
            ui.label(RichText::new(count).color(TEXT_DIM));
        });

        // Cue en cours, façon QLab : temps écoulé, barre et temps restant (ambre en pause). Le
        // cadre reste affiché, grisé, quand rien ne joue : le bouton GO ne change pas de place
        // entre deux cues et reste sous la souris.
        let paused = self.ctrl.gos[m].paused;
        let running = self.ctrl.cue_running(m).and_then(|(i, pos, total)| {
            let c = cues.get(i)?;
            let (start, _, _, end) = c.sound.markers(total as f64 / rate);
            Some((i, c.name.clone(), pos as f64 / rate, start, end))
        });
        let active = running.is_some() || paused;
        let (run_col, run_fill, run_stroke) = if paused {
            (
                ACCENT,
                Color32::from_rgb(0x24, 0x1e, 0x12),
                ACCENT.gamma_multiply(0.7),
            )
        } else if active {
            (
                GO,
                Color32::from_rgb(0x14, 0x22, 0x16),
                GO.gamma_multiply(0.7),
            )
        } else {
            (TEXT_DIM, Color32::from_rgb(0x1c, 0x1c, 0x20), BORDER)
        };
        let run_title = if paused {
            tr("EN PAUSE", "PAUSED")
        } else {
            tr("EN COURS", "RUNNING")
        };
        egui::Frame::new()
            .fill(run_fill)
            .stroke(Stroke::new(1.0, run_stroke))
            .corner_radius(4)
            .inner_margin(6)
            .show(ui, |ui| {
                ui.set_width(area.width() - 12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(run_title).small().strong().color(run_col));
                    if paused {
                        ui.label(
                            RichText::new(tr("P ou GO pour reprendre", "P or GO to resume"))
                                .small()
                                .color(TEXT_DIM),
                        );
                    }
                });
                // En pause sans cue affichable : encore en chargement.
                let name = match &running {
                    Some((i, name, ..)) => format!("{}  {name}", i + 1),
                    None if paused => "…".into(),
                    None => "—".into(),
                };
                ui.add(
                    egui::Label::new(RichText::new(name).strong().size(15.0).color(run_col))
                        .truncate(),
                );
                let (bar, bresp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::click());
                ui.painter().rect_filled(
                    bar,
                    CornerRadius::same(3),
                    Color32::from_black_alpha(120),
                );
                let mut times = None;
                if let Some((i, _, t, start, end)) = running {
                    let frac = ((t - start) / (end - start).max(1e-6)).clamp(0.0, 1.0) as f32;
                    ui.painter().rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * frac, bar.height())),
                        CornerRadius::same(3),
                        run_col,
                    );
                    // Clic dans la barre : la lecture saute à cet endroit.
                    let bresp = bresp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr(
                            "Cliquer pour aller à cet endroit",
                            "Click to jump there",
                        ));
                    if let Some(pt) = bresp.interact_pointer_pos().filter(|_| bresp.clicked()) {
                        let f = ((pt.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0) as f64;
                        let frame = ((start + f * (end - start)) * rate) as usize;
                        self.ctrl.cue_seek(m, i, frame);
                    }
                    times = Some((
                        fmt_tenths(t - start),
                        format!("-{}", fmt_tenths((end - t).max(0.0) + 0.099)),
                    ));
                }
                let (elapsed, left) = times.unwrap_or_else(|| ("—".into(), "—".into()));
                let (tcol, lcol) = if running.is_some() {
                    (TEXT, Color32::WHITE)
                } else {
                    (TEXT_DIM, TEXT_DIM)
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(elapsed).monospace().size(15.0).color(tcol));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(left)
                                .monospace()
                                .size(15.0)
                                .strong()
                                .color(lcol),
                        );
                    });
                });
            });

        // Cue en attente : ce que le prochain GO va lancer.
        let has_notes = cues.iter().any(|c| !c.note.trim().is_empty());
        egui::Frame::new()
            .fill(Color32::from_rgb(0x1c, 0x1c, 0x20))
            .stroke(Stroke::new(
                1.0,
                if standby < len {
                    ACCENT.gamma_multiply(0.7)
                } else {
                    BORDER
                },
            ))
            .corner_radius(4)
            .inner_margin(6)
            .show(ui, |ui| {
                ui.set_width(area.width() - 12.0);
                // « ENCHAÎNÉ » si le cue d'avant lance celui-ci tout seul à sa fin, sinon « SUIVANT » (au prochain GO).
                let chained =
                    standby > 0 && standby < len && cues[standby - 1].follow == CueFollow::Continue;
                let title = if chained {
                    tr("ENCHAÎNÉ", "CHAINED")
                } else {
                    tr("SUIVANT", "NEXT")
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(title)
                            .small()
                            .strong()
                            .color(if standby < len { ACCENT } else { TEXT_DIM }),
                    );
                    if chained {
                        ui.label(
                            RichText::new(format!(
                                "{} {}",
                                tr("part seul à la fin du cue", "starts by itself when cue"),
                                standby
                            ))
                            .small()
                            .color(TEXT_DIM),
                        );
                    }
                });
                match cues.get(standby) {
                    Some(c) => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{}  {}", standby + 1, c.name))
                                    .strong()
                                    .size(18.0)
                                    .color(ACCENT),
                            )
                            .truncate(),
                        );
                        if has_notes {
                            // Note de conduite : bien lisible, juste sous le cue que lancera le GO.
                            // Toujours deux lignes réservées dès qu'un cue a une note : le GO ne
                            // bouge pas d'un cue à l'autre. Plus longue : en entier au survol.
                            let font = FontId::proportional(15.0);
                            let row_h = ui
                                .painter()
                                .layout_no_wrap("Ag".into(), font.clone(), TEXT)
                                .size()
                                .y;
                            let w = ui.available_width();
                            let mut job = egui::text::LayoutJob::simple(
                                c.note.trim().to_owned(),
                                font,
                                TEXT,
                                w,
                            );
                            job.wrap.max_rows = 2;
                            let galley = ui.painter().layout_job(job);
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(w, 2.0 * row_h), Sense::hover());
                            let elided = galley.elided;
                            ui.painter().galley(r.min, galley, TEXT);
                            if elided {
                                resp.on_hover_text(c.note.trim());
                            }
                        }
                        let next = match cues.get(standby + 1) {
                            Some(n) => {
                                format!("{} {}  {}", tr("Ensuite :", "Then:"), standby + 2, n.name)
                            }
                            None => tr("Dernier cue de la conduite", "Last cue of the list").into(),
                        };
                        ui.add(
                            egui::Label::new(RichText::new(next).small().color(TEXT_DIM))
                                .truncate(),
                        );
                    }
                    None => {
                        let txt = if len == 0 {
                            tr(
                                "Ajoutez des sons à la conduite",
                                "Add sounds to the cue list",
                            )
                        } else {
                            tr("Fin de la conduite", "End of the cue list")
                        };
                        ui.label(RichText::new(txt).size(18.0).color(TEXT_DIM));
                        if has_notes {
                            let row_h = ui
                                .painter()
                                .layout_no_wrap("Ag".into(), FontId::proportional(15.0), TEXT)
                                .size()
                                .y;
                            ui.allocate_exact_size(
                                vec2(ui.available_width(), 2.0 * row_h),
                                Sense::hover(),
                            );
                        }
                        ui.label(
                            RichText::new(tr(
                                "Cliquez sur un cue pour le mettre en attente",
                                "Click a cue to put it on standby",
                            ))
                            .small()
                            .color(TEXT_DIM),
                        );
                    }
                }
            });

        let go_h = (ui.available_height() * 0.22).clamp(44.0, 84.0);
        let (go_r, _) = ui.allocate_exact_size(vec2(ui.available_width(), go_h), Sense::hover());
        // Les raccourcis clavier ne pilotent que le premier module Cuelist.
        let first = self.ctrl.first_go_module() == Some(m);
        let key = |k: &str| {
            if first {
                format!(" ({k})")
            } else {
                String::new()
            }
        };
        let go_tip = if paused {
            tr(
                "Reprend les cues en pause, puis lance le cue en attente",
                "Resumes the paused cues, then plays the standby cue",
            )
        } else {
            tr(
                "Lance le cue en attente et passe au suivant",
                "Plays the standby cue and moves to the next one",
            )
        };
        // GO BACK à droite du GO : annule un GO parti trop tôt.
        let back_w = (go_r.width() * 0.24).clamp(80.0, 150.0);
        let back_r =
            Rect::from_min_max(pos2(go_r.right() - back_w, go_r.top()), go_r.right_bottom());
        let go_r = Rect::from_min_max(go_r.left_top(), pos2(back_r.left() - 6.0, go_r.bottom()));
        if go_button(
            ui,
            go_r,
            ui.make_persistent_id(("go", m)),
            self.ctrl.cue_go_ready(m),
        )
        .on_hover_text(format!(
            "{go_tip}{}",
            key(tr("barre d'espace", "space bar"))
        ))
        .clicked()
        {
            self.ctrl.cue_go(m);
        }
        let back_tip = match self.ctrl.cue_go_back_target(m) {
            Some(i) => format!(
                "{} {}{}",
                tr("GO BACK : arrête avec un court fondu ce que le dernier GO a lancé et remet en attente le cue", "GO BACK: stops what the last GO started with a short fade and puts back on standby cue"),
                i + 1,
                key(tr("Retour arrière", "Backspace"))
            ),
            None => tr("GO BACK : annule le dernier GO (rien à annuler pour l'instant)", "GO BACK: undoes the last GO (nothing to undo yet)").to_string(),
        };
        if go_back_button(
            ui,
            back_r,
            ui.make_persistent_id(("go-back", m)),
            self.ctrl.cue_go_back_ready(m),
            first,
        )
        .on_hover_text(back_tip)
        .clicked()
        {
            self.ctrl.cue_go_back(m);
        }

        // Précédent, pause, tout arrêter, suivant. Trop étroit : les icônes seules.
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        let gap = 4.0;
        let w = (row.width() - 3.0 * gap) / 4.0;
        let labels = w >= 100.0;
        let label = |t: &'static str| labels.then_some(t);
        let cell = |k: f32| {
            Rect::from_min_size(
                pos2(row.left() + k * (w + gap), row.top()),
                vec2(w, row.height()),
            )
        };
        if transport_button(
            ui,
            cell(0.0),
            ("go-prev", m),
            TransportIcon::Prev,
            label(tr("Précédent", "Previous")),
            PANEL_HI,
            TEXT,
        )
        .on_hover_text(format!(
            "{}{}",
            tr(
                "Précédent : met le cue précédent en attente, sans le lancer",
                "Previous: puts the previous cue on standby, without playing it"
            ),
            key(tr("flèche Haut", "Up arrow"))
        ))
        .clicked()
        {
            self.ctrl.cue_step(m, -1);
        }
        let (picon, plabel, pfill, pfg) = if paused {
            (
                TransportIcon::Play,
                tr("Reprendre", "Resume"),
                ACCENT.gamma_multiply(0.85),
                Color32::BLACK,
            )
        } else {
            (
                TransportIcon::Pause,
                "Pause",
                PANEL_HI,
                if self.ctrl.cues_sounding(m) {
                    TEXT
                } else {
                    TEXT_DIM
                },
            )
        };
        let ptip = if paused {
            tr(
                "Reprendre : les cues en pause repartent là où ils étaient",
                "Resume: the paused cues go on where they were",
            )
        } else {
            tr(
                "Pause : les cues qui sonnent s'arrêtent sans perdre leur place",
                "Pause: the cues that are playing stop without losing their place",
            )
        };
        if transport_button(
            ui,
            cell(1.0),
            ("go-pause", m),
            picon,
            label(plabel),
            pfill,
            pfg,
        )
        .on_hover_text(format!("{ptip}{}", key("P")))
        .clicked()
        {
            self.ctrl.cue_toggle_pause(m);
        }
        if transport_button(
            ui,
            cell(2.0),
            ("go-stop", m),
            TransportIcon::Stop,
            label(tr("Arrêter", "Stop")),
            STOP.gamma_multiply(0.75),
            Color32::WHITE,
        )
        .on_hover_text(tr(
            "Arrêter : tous les cues de la conduite",
            "Stop: every cue of the list",
        ))
        .clicked()
        {
            self.ctrl.stop_cues(m);
        }
        if transport_button(
            ui,
            cell(3.0),
            ("go-next", m),
            TransportIcon::Next,
            label(tr("Suivant", "Next")),
            PANEL_HI,
            TEXT,
        )
        .on_hover_text(format!(
            "{}{}",
            tr(
                "Suivant : met le cue suivant en attente, sans le lancer",
                "Next: puts the next cue on standby, without playing it"
            ),
            key(tr("flèche Bas", "Down arrow"))
        ))
        .clicked()
        {
            self.ctrl.cue_step(m, 1);
        }
        ui.add_space(2.0);

        // La conduite : clic = mettre en attente, glisser = changer l'ordre.
        // Le glisser part de la ligne, ou de sa poignée (le numéro) : en mode édition,
        // le champ du nom garde la souris pour sélectionner le texte.
        let mut moved: Option<(usize, usize)> = None;
        let mut track_drop: Option<(std::path::PathBuf, usize)> = None;
        let mut action: Option<(usize, CueAction)> = None;
        egui::ScrollArea::vertical()
            .id_salt(("go-list", m))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut insert_line: Option<f32> = None;
                let mut rows: Vec<Rect> = Vec::with_capacity(len);
                for (i, c) in cues.iter().enumerate() {
                    // Identifiants fixes (module, index) : le glisser ne se perd pas si une ligne
                    // au-dessus ajoute ou retire un élément pendant qu'on tient la souris.
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                    rows.push(rect);
                    let row = ui.interact(
                        rect,
                        ui.make_persistent_id(("cue-row", m, i)),
                        Sense::click_and_drag(),
                    );
                    let grip_r =
                        Rect::from_min_max(rect.min, pos2(rect.left() + 38.0, rect.bottom()));
                    let grip = ui
                        .interact(
                            grip_r,
                            ui.make_persistent_id(("cue-grip", m, i)),
                            Sense::click_and_drag(),
                        )
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text(tr("Glisser pour déplacer ce cue", "Drag to move this cue"));
                    let grip_hovered = grip.hovered();
                    let resp = row.union(grip);
                    // Marquage du manque : fichier introuvable ou illisible, sortie son absente.
                    let lack = self.ctrl.media_lack(Some(&c.path));
                    let resp = match &lack {
                        Some(t) => resp.on_hover_text(t),
                        None => resp,
                    };
                    let p = ui.painter_at(rect);
                    let is_standby = i == standby;
                    let pos = self.ctrl.cue_position(m, i);
                    if is_standby {
                        p.rect_filled(rect, CornerRadius::same(3), ACCENT.gamma_multiply(0.18));
                        p.rect_filled(
                            Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                            CornerRadius::same(1),
                            ACCENT,
                        );
                    } else if resp.hovered() {
                        p.rect_filled(rect, CornerRadius::same(3), PANEL_HI);
                    }
                    if lack.is_some() {
                        p.rect_filled(rect, CornerRadius::same(3), STOP.gamma_multiply(0.16));
                    }
                    // Avancement quand le cue sonne : fond teinté derrière le nom, puis barre et tête
                    // de lecture par-dessus (après le nom, plus bas).
                    let progress = pos.map(|(pp, l)| {
                        if l > 0 {
                            (pp as f32 / l as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        }
                    });
                    if let Some(frac) = progress {
                        cue_progress_back(&p, rect, frac);
                    }
                    let col = if pos.is_some() {
                        GO
                    } else if lack.is_some() {
                        STOP
                    } else if is_standby {
                        ACCENT
                    } else {
                        TEXT
                    };
                    // Poignée de glisser (points) en mode édition ou au survol, sinon le repère d'attente.
                    if editing || (grip_hovered && !is_standby) {
                        let dot = if grip_hovered { TEXT } else { TEXT_DIM };
                        for dx in [10.0, 14.0] {
                            for dy in [-4.0, 0.0, 4.0] {
                                p.circle_filled(
                                    pos2(rect.left() + dx, rect.center().y + dy),
                                    1.3,
                                    dot,
                                );
                            }
                        }
                    } else if is_standby {
                        star_ui::icons::paint(
                            &p,
                            Rect::from_min_size(
                                pos2(rect.left() + 8.0, rect.center().y - 4.5),
                                vec2(9.0, 9.0),
                            ),
                            star_ui::icons::Icon::Play,
                            ACCENT,
                        );
                    }
                    p.text(
                        pos2(rect.left() + 34.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        format!("{}", i + 1),
                        FontId::monospace(12.0),
                        TEXT_DIM,
                    );
                    // Enchaîner / arrêter à la fin du cue : pastille cliquable.
                    let follow_r = Rect::from_center_size(
                        pos2(rect.left() + 47.0, rect.center().y),
                        vec2(18.0, 18.0),
                    );
                    let fresp = ui.interact(
                        follow_r,
                        ui.make_persistent_id(("cue-follow", m, i)),
                        Sense::click(),
                    );
                    let chained = c.follow == CueFollow::Continue;
                    follow_icon(&p, follow_r, chained, fresp.hovered());
                    let tip = if chained {
                        tr(
                            "Enchaîner : à la fin, le cue suivant part tout seul (clic : arrêter)",
                            "Continue: when it ends, the next cue starts by itself (click: stop)",
                        )
                    } else {
                        tr(
                            "Arrêter : à la fin, on attend le prochain GO (clic : enchaîner)",
                            "Stop: when it ends, wait for the next GO (click: continue)",
                        )
                    };
                    if fresp.on_hover_text(tip).clicked() {
                        action = Some((
                            i,
                            CueAction::Follow(if chained {
                                CueFollow::Stop
                            } else {
                                CueFollow::Continue
                            }),
                        ));
                    }

                    // À droite : boucle, arrêt et temps restant s'il sonne, puis le volume.
                    let mut right = rect.right() - 4.0;
                    let looping = c.sound.looping;
                    let loop_r = Rect::from_center_size(
                        pos2(right - 10.0, rect.center().y),
                        vec2(20.0, 16.0),
                    );
                    let lresp = ui.interact(
                        loop_r,
                        ui.make_persistent_id(("cue-loop", m, i)),
                        Sense::click(),
                    );
                    let lc = if looping {
                        ACCENT
                    } else if lresp.hovered() || resp.hovered() {
                        TEXT_DIM
                    } else {
                        BORDER
                    };
                    loop_icon(
                        &p,
                        Rect::from_center_size(loop_r.center(), vec2(16.0, 9.0)),
                        lc,
                    );
                    if lresp
                        .on_hover_text(if looping {
                            tr(
                                "En boucle jusqu'à son arrêt (clic : une seule fois)",
                                "Looping until stopped (click: play once)",
                            )
                        } else {
                            tr("Lire ce cue en boucle", "Loop this cue")
                        })
                        .clicked()
                    {
                        action = Some((i, CueAction::Loop(!looping)));
                    }
                    right = loop_r.left() - 6.0;
                    if let Some((pp, l)) = pos {
                        let stop_r = Rect::from_center_size(
                            pos2(right - 11.0, rect.center().y),
                            vec2(22.0, 20.0),
                        );
                        right = stop_r.left() - 6.0;
                        let sresp = ui.interact(
                            stop_r,
                            ui.make_persistent_id(("cue-stop", m, i)),
                            Sense::click(),
                        );
                        let fill = if sresp.hovered() {
                            STOP
                        } else {
                            STOP.gamma_multiply(0.7)
                        };
                        ui.painter()
                            .rect_filled(stop_r, CornerRadius::same(3), fill);
                        ui.painter().rect_filled(
                            Rect::from_center_size(stop_r.center(), vec2(8.0, 8.0)),
                            CornerRadius::same(1),
                            Color32::WHITE,
                        );
                        if sresp
                            .on_hover_text(tr("Arrêter ce cue", "Stop this cue"))
                            .clicked()
                        {
                            action = Some((i, CueAction::Stop));
                        }
                        let remaining = if looping {
                            tr("BOUCLE", "LOOP").to_string()
                        } else {
                            format!(
                                "-{}",
                                fmt_tenths(((l.saturating_sub(pp)) as f64 / rate).max(0.0))
                            )
                        };
                        let g = p.layout_no_wrap(remaining, FontId::monospace(11.0), GO);
                        p.galley(
                            pos2(right - g.size().x, rect.center().y - g.size().y / 2.0),
                            g.clone(),
                            GO,
                        );
                        right -= g.size().x + 8.0;
                    } else if self.ctrl.cue_loading(m, i) {
                        p.text(
                            pos2(right, rect.center().y),
                            Align2::RIGHT_CENTER,
                            "…",
                            FontId::monospace(11.0),
                            TEXT_DIM,
                        );
                        right -= 16.0;
                    }
                    let vol_col = if c.sound.volume_db.abs() < 0.05 {
                        TEXT_DIM
                    } else {
                        ACCENT
                    };
                    let vol_w = ui
                        .painter()
                        .layout_no_wrap("-40.0 dB".into(), FontId::monospace(11.0), vol_col)
                        .size()
                        .x;
                    if let Some(db) = db_value(
                        ui,
                        ui.make_persistent_id(("cue-vol", m, i)),
                        pos2(right, rect.center().y),
                        Align2::RIGHT_CENTER,
                        c.sound.volume_db,
                        -40.0,
                        -40.0..=10.0,
                        FontId::monospace(11.0),
                        vol_col,
                    ) {
                        action = Some((i, CueAction::Volume(db)));
                    }
                    right -= vol_w + 8.0;

                    // Pastilles : égaliseur, arrêt des autres cues, note.
                    for (on, text) in [
                        (!c.sound.eq.is_flat(), "EQ"),
                        (!crate::project::no_plugin(&c.plugins), "FX"),
                        (c.stop_others, "EXCL"),
                        (!c.note.trim().is_empty(), tr("NOTE", "NOTE")),
                    ] {
                        if !on {
                            continue;
                        }
                        let g = p.layout_no_wrap(
                            text.into(),
                            FontId::proportional(9.5),
                            Color32::BLACK,
                        );
                        let badge = Rect::from_min_size(
                            pos2(right - g.size().x - 6.0, rect.center().y - 7.0),
                            vec2(g.size().x + 6.0, 14.0),
                        );
                        p.rect_filled(badge, CornerRadius::same(2), ACCENT);
                        p.galley(
                            badge.min + vec2(3.0, (14.0 - g.size().y) / 2.0),
                            g,
                            Color32::BLACK,
                        );
                        right = badge.left() - 6.0;
                    }
                    let mut name_left = rect.left() + 62.0;
                    if lack.is_some() {
                        let r = Rect::from_center_size(
                            pos2(name_left + 7.0, rect.center().y),
                            vec2(14.0, 13.0),
                        );
                        star_ui::icons::paint(&p, r, star_ui::icons::Icon::Warning, STOP);
                        name_left += 19.0;
                    }
                    let name_r = Rect::from_min_max(
                        pos2(name_left, rect.top() + 2.0),
                        pos2(right, rect.bottom() - 2.0),
                    );
                    if editing {
                        let mut name = c.name.clone();
                        // Cue qui sonne : champ transparent, l'avancement reste visible derrière le nom.
                        let mut field =
                            egui::TextEdit::singleline(&mut name).font(FontId::proportional(13.0));
                        if progress.is_some() {
                            field = field.background_color(Color32::TRANSPARENT);
                        }
                        if ui.put(name_r, field).changed() {
                            action = Some((i, CueAction::Rename(name)));
                        }
                    } else {
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            c.name.clone(),
                            FontId::proportional(13.5),
                            col,
                        );
                        job.wrap =
                            egui::text::TextWrapping::truncate_at_width(name_r.width().max(10.0));
                        let g = p.layout_job(job);
                        p.galley(
                            pos2(name_r.left(), rect.center().y - g.size().y / 2.0),
                            g,
                            col,
                        );
                    }
                    if let Some(frac) = progress {
                        cue_progress_front(&ui.painter_at(rect), rect, frac);
                    }

                    // Double-clic : GO sur ce cue (en mode édition : ses réglages).
                    if resp.double_clicked() {
                        action = Some((
                            i,
                            if editing {
                                CueAction::Edit
                            } else {
                                CueAction::Go
                            },
                        ));
                    } else if resp.clicked() {
                        action = Some((i, CueAction::Standby));
                    }
                    if !locked {
                        resp.dnd_set_drag_payload(CuePayload {
                            module: m,
                            index: i,
                            name: c.name.clone(),
                        });
                    }
                    resp.context_menu(|ui| {
                        if ui.button(tr("Lancer maintenant", "Play now")).clicked() {
                            action = Some((i, CueAction::Play));
                            ui.close();
                        }
                        if !locked && ui.button(tr("Réglages…", "Settings…")).clicked() {
                            action = Some((i, CueAction::Edit));
                            ui.close();
                        }
                        if ui
                            .button(tr("Mettre en attente", "Put on standby"))
                            .clicked()
                        {
                            action = Some((i, CueAction::Standby));
                            ui.close();
                        }
                        if !locked
                            && ui
                                .button(tr("Retirer de la conduite", "Remove from the list"))
                                .clicked()
                        {
                            action = Some((i, CueAction::Remove));
                            ui.close();
                        }
                    });
                }
                // Sous la liste : dépôt à la fin.
                let rest = ui.available_rect_before_wrap();
                let rest =
                    Rect::from_min_size(rest.min, vec2(rest.width(), rest.height().max(ROW_H)));
                ui.allocate_rect(rest, Sense::hover());

                // Point de dépôt calculé d'après la position du pointeur parmi les lignes, et non
                // d'après le widget survolé : volume, pastille d'enchaînement ou champ du nom ne
                // masquent plus la ligne visée. `at` : nombre de lignes dont le milieu est au-dessus.
                let view = ui.clip_rect();
                let cue_drag =
                    egui::DragAndDrop::payload::<CuePayload>(ui.ctx()).filter(|pl| pl.module == m);
                let track_drag = egui::DragAndDrop::has_payload_of_type::<TrackPayload>(ui.ctx());
                let pointer = ui.ctx().pointer_latest_pos();
                if cue_drag.is_some() || track_drag {
                    if let Some(pt) = pointer.filter(|p| view.contains(*p)) {
                        let at = rows.iter().filter(|r| r.center().y < pt.y).count();
                        insert_line = Some(match (rows.get(at), rows.last()) {
                            (Some(r), _) => r.top() - 0.5,
                            (None, Some(r)) => r.bottom() + 0.5,
                            (None, None) => rest.top(),
                        });
                        if ui.input(|i| i.pointer.any_released()) {
                            if cue_drag.is_some() {
                                if let Some(pl) =
                                    egui::DragAndDrop::take_payload::<CuePayload>(ui.ctx())
                                {
                                    moved = Some((pl.index, at));
                                }
                            } else if let Some(track) =
                                egui::DragAndDrop::take_payload::<TrackPayload>(ui.ctx())
                            {
                                track_drop = Some((track.path.clone(), at));
                            }
                        }
                    }
                    scroll_near_edges(ui, view, pointer);
                }

                // Le cue en attente a changé (flèches, Précédent / Suivant, GO) : il reste visible.
                let seen_id = ui.make_persistent_id(("go-standby-seen", m));
                if ui.data(|d| d.get_temp::<usize>(seen_id)) != Some(standby) {
                    if let Some(r) = rows.get(standby) {
                        ui.scroll_to_rect(r.expand2(vec2(0.0, ROW_H)), None);
                    }
                    ui.data_mut(|d| d.insert_temp(seen_id, standby));
                }
                if len == 0 {
                    ui.painter().text(
                        rest.left_top() + vec2(6.0, 6.0),
                        Align2::LEFT_TOP,
                        tr(
                            "Glissez ici des fichiers, des dossiers ou des morceaux de playlist.",
                            "Drop files, folders or playlist tracks here.",
                        ),
                        FontId::proportional(13.0),
                        TEXT_DIM,
                    );
                }
                if let Some(y) = insert_line {
                    let x = ui.max_rect().x_range();
                    ui.painter().hline(x, y, Stroke::new(2.0, EDIT));
                }
            });

        // Mode Show : seules les actions de lecture passent.
        let action = action.filter(|(_, a)| {
            !locked
                || matches!(
                    a,
                    CueAction::Standby | CueAction::Play | CueAction::Stop | CueAction::Go
                )
        });
        if let Some((from, to)) = moved.filter(|_| !locked) {
            self.ctrl.move_cue(m, from, to);
        }
        if let Some((path, at)) = track_drop.filter(|_| !locked) {
            self.ctrl.add_cues(m, vec![path], Some(at));
        }
        match action {
            Some((i, CueAction::Standby)) => self.ctrl.set_standby(m, i),
            Some((i, CueAction::Play)) => self.ctrl.play_cue(m, i),
            Some((i, CueAction::Stop)) => self.ctrl.stop_cue(m, i),
            Some((i, CueAction::Remove)) => self.ctrl.remove_cue(m, i),
            Some((i, CueAction::Volume(db))) => self.ctrl.set_cue_volume(m, i, db),
            Some((i, CueAction::Rename(name))) => self.ctrl.rename_cue(m, i, name),
            Some((i, CueAction::Follow(f))) => self.ctrl.update_cue(m, i, |c| c.follow = f),
            Some((i, CueAction::Loop(l))) => self.ctrl.update_cue(m, i, |c| c.sound.looping = l),
            Some((i, CueAction::Edit)) => self.cue_editor = Some((m, i)),
            Some((i, CueAction::Go)) => {
                self.ctrl.set_standby(m, i);
                self.ctrl.cue_go(m);
            }
            None => {}
        }
    }
}

enum CueAction {
    Standby,
    Play,
    Stop,
    Remove,
    Volume(f32),
    Rename(String),
    Follow(CueFollow),
    Loop(bool),
    Edit,
    Go,
}

/// Mode d'enchaînement d'un cue : flèche noire sur pastille orange (enchaîner),
/// ou barre grise sur pastille sombre (arrêter et attendre le GO).
/// Pendant un glisser dans une liste : près de son haut ou de son bas (ou juste au-delà), elle
/// défile toute seule.
pub(super) fn scroll_near_edges(ui: &mut egui::Ui, view: Rect, pointer: Option<egui::Pos2>) {
    let Some(pt) = pointer.filter(|p| view.x_range().contains(p.x)) else {
        return;
    };
    let edge = 28.0;
    let up = view.top() + edge - pt.y;
    let down = pt.y - (view.bottom() - edge);
    let speed = if up > 0.0 && up < 3.0 * edge {
        up.min(edge) * 0.4
    } else if down > 0.0 && down < 3.0 * edge {
        -down.min(edge) * 0.4
    } else {
        0.0
    };
    if speed != 0.0 {
        ui.scroll_with_delta(vec2(0.0, speed));
        ui.ctx().request_repaint();
    }
}

fn follow_icon(p: &egui::Painter, r: Rect, chained: bool, hovered: bool) {
    let c = r.center();
    if chained {
        p.rect_filled(r, CornerRadius::same(3), ACCENT);
        let ink = Color32::BLACK;
        p.line_segment(
            [pos2(c.x, r.top() + 3.5), pos2(c.x, r.bottom() - 7.0)],
            Stroke::new(2.5, ink),
        );
        p.add(egui::Shape::convex_polygon(
            vec![
                pos2(c.x - 5.0, r.bottom() - 8.0),
                pos2(c.x + 5.0, r.bottom() - 8.0),
                pos2(c.x, r.bottom() - 3.0),
            ],
            ink,
            Stroke::NONE,
        ));
    } else {
        let col = if hovered { TEXT } else { TEXT_DIM };
        p.rect_stroke(
            r,
            CornerRadius::same(3),
            Stroke::new(1.0, col.gamma_multiply(0.6)),
            StrokeKind::Inside,
        );
        p.line_segment(
            [pos2(r.left() + 4.5, c.y), pos2(r.right() - 4.5, c.y)],
            Stroke::new(2.5, col),
        );
    }
}
