//! Interface JingleStar : grille des modules, en-tête, sortie et tranche de fader.

use egui::{
    vec2, Align, Color32, CornerRadius, FontId, Key, Layout, Rect, RichText, Stroke, UiBuilder,
};

use super::theme::*;
use super::widgets::*;
use crate::audio::mixer::MAX_MODULES;
use crate::project::ModuleMode;
use star_core::i18n::tr;
use star_ui::icons::{self, Icon};

use super::{mode_label, JingleStarApp};

impl JingleStarApp {
    // ---------------------------------------------------------------- modules

    pub(super) fn modules_grid(&mut self, ui: &mut egui::Ui) {
        let n = self.ctrl.project.module_count;
        let area = ui.available_rect_before_wrap();
        let gap = 8.0;
        // Une rangée ; chaque module a sa part de largeur, réglable en glissant la séparation.
        let mut weights: Vec<f32> = (0..n)
            .map(|m| self.ctrl.project.modules[m].width.max(0.05))
            .collect();
        let total: f32 = weights.iter().sum();
        let avail = (area.width() - gap * (n as f32 - 1.0)).max(1.0);
        let px = |w: f32| avail * w / total;
        let mut x = area.left();
        let mut rects = Vec::with_capacity(n);
        for &w in &weights {
            rects.push(Rect::from_min_size(
                egui::pos2(x, area.top()),
                vec2(px(w), area.height()),
            ));
            x += px(w) + gap;
        }
        for (m, rect) in rects.iter().enumerate() {
            ui.scope_builder(
                UiBuilder::new().max_rect(*rect).id_salt(("module", m)),
                |ui| {
                    self.module_panel(ui, m, *rect);
                },
            );
        }
        // Séparations : glisser pour répartir la largeur entre deux modules, double-clic pour égaliser.
        let min_px = 280.0_f32.min(avail / n as f32);
        let mut changed = false;
        for i in 0..n.saturating_sub(1) {
            let r = Rect::from_x_y_ranges(rects[i].right()..=rects[i + 1].left(), area.y_range());
            let resp = ui
                .interact(
                    r,
                    ui.make_persistent_id(("module_split", i)),
                    egui::Sense::click_and_drag(),
                )
                .on_hover_text(tr(
                    "Glisser pour régler la largeur ; double-clic pour égaliser",
                    "Drag to set the width; double-click to equalize",
                ));
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                ui.painter().line_segment(
                    [r.center_top(), r.center_bottom()],
                    Stroke::new(2.0, ACCENT.gamma_multiply(0.7)),
                );
            }
            if resp.double_clicked() {
                weights.iter_mut().for_each(|w| *w = 1.0);
                changed = true;
            } else if resp.dragged() {
                let (a, b) = (px(weights[i]), px(weights[i + 1]));
                let dx = resp.drag_delta().x.clamp(min_px - a, b - min_px);
                if dx != 0.0 {
                    weights[i] = (a + dx) / avail * total;
                    weights[i + 1] = (b - dx) / avail * total;
                    changed = true;
                }
            }
        }
        // Mode Show : la disposition des modules ne bouge pas.
        if changed && !star_core::show::is_on() {
            self.ctrl.set_module_widths(&weights);
        }
        ui.allocate_rect(area, egui::Sense::hover());
    }

    fn module_panel(&mut self, ui: &mut egui::Ui, m: usize, rect: Rect) {
        let playing = (0..crate::audio::mixer::SLOTS)
            .any(|s| self.ctrl.engine.telemetry.position(m, s).is_some());
        let border = if playing { GO } else { BORDER };
        ui.painter().rect_filled(rect, CornerRadius::same(6), PANEL);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(8.0);
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            self.module_header(ui, m);
            ui.add_space(2.0);
            let body = ui.available_rect_before_wrap();
            if self.ctrl.project.modules[m].mode == ModuleMode::Text {
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    self.notes_view(ui, m, body)
                });
                ui.allocate_rect(body, egui::Sense::hover());
                return;
            }
            let strip_w = 46.0;
            let content = Rect::from_min_max(
                body.min,
                egui::pos2(body.right() - strip_w - 6.0, body.bottom()),
            );
            let strip =
                Rect::from_min_max(egui::pos2(body.right() - strip_w, body.top()), body.max);
            // Le contenu ne déborde jamais sous le fader, même dans un module étroit.
            ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
                ui.set_clip_rect(content.expand(2.0).intersect(ui.clip_rect()));
                match self.ctrl.project.modules[m].mode {
                    ModuleMode::Jingle => self.jingle_grid(ui, m, content),
                    ModuleMode::Playlist => self.playlist_view(ui, m, content),
                    ModuleMode::Go => self.go_view(ui, m, content),
                    ModuleMode::Text => {}
                }
            });
            ui.scope_builder(UiBuilder::new().max_rect(strip), |ui| {
                self.fader_strip(ui, m, strip)
            });
            ui.allocate_rect(body, egui::Sense::hover());
        });
    }

    /// Nom du projet : celui donné par l'utilisateur, sinon le nom du fichier (sans extension).
    pub(super) fn project_name(&self) -> Option<String> {
        let name = self.ctrl.project.name.trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
        self.ctrl
            .project_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|n| n.to_string_lossy().into_owned())
    }

    /// Titre de la fenêtre : « JingleStar — nom du projet », mis à jour s'il change.
    pub(super) fn update_title(&mut self, ctx: &egui::Context) {
        let name = self.project_name();
        star_ui::project_flow::update_window_title(
            ctx,
            &mut self.window_title,
            "JingleStar",
            name.as_deref(),
            self.ctrl.modified,
        );
    }

    /// Fader sélectionné (après un clic dessus) : + / − montent ou baissent son volume
    /// de 1 dB. Les flèches ne le bougent pas : elles servent à la Cuelist.
    pub(super) fn fader_keys(&mut self, ctx: &egui::Context) {
        let Some(focus) = ctx.memory(|mem| mem.focused()) else {
            return;
        };
        let n = self.ctrl.project.module_count;
        let Some(m) = self
            .fader_ids
            .iter()
            .take(n)
            .position(|id| *id == Some(focus))
        else {
            return;
        };
        let none = egui::Modifiers::NONE;
        let (plus, minus) = ctx.input_mut(|i| {
            for k in [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
            ] {
                while i.consume_key(none, k) {}
            }
            let plus = i.consume_key(none, Key::Plus) | i.consume_key(none, Key::Equals);
            (plus, i.consume_key(none, Key::Minus))
        });
        let step = plus as i32 - minus as i32;
        if step != 0 {
            let db = (self.ctrl.project.modules[m].volume_db + step as f32).clamp(-60.0, 10.0);
            self.ctrl.set_module_volume(m, db);
        }
    }

    fn remove_module(&mut self, m: usize) {
        self.ctrl.remove_module(m);
        self.confirm_delete = None;
        self.renaming = None;
        self.selected = None;
        self.module_eq = None;
        self.module_plugins = None;
        self.plugin_pick = None;
        // Les modes édition suivent les modules qui remontent.
        for i in m..MAX_MODULES - 1 {
            self.edit_mode[i] = self.edit_mode[i + 1];
            self.meters[i] = self.meters[i + 1];
        }
        self.edit_mode[MAX_MODULES - 1] = false;
    }

    /// En-tête d'un module. Assez large : tout sur une ligne (nom à gauche, réglages à droite) ;
    /// trop étroit : les réglages passent sur une seconde ligne, au lieu de se superposer au nom.
    fn module_header(&mut self, ui: &mut egui::Ui, m: usize) {
        let needed = if self.edit_mode[m] { 520.0 } else { 400.0 };
        if ui.available_width() < needed {
            ui.horizontal(|ui| self.module_header_left(ui, m));
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.module_header_right(ui, m)
                });
            });
        } else {
            ui.horizontal(|ui| {
                self.module_header_left(ui, m);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.module_header_right(ui, m)
                });
            });
        }
        // Le type du module ne se change qu'en mode édition, et après validation :
        // en spectacle, rien ne peut le basculer par erreur.
        if self.edit_mode[m] {
            let mode = self.ctrl.project.modules[m].mode;
            if self.mode_draft.is_some_and(|(dm, d)| dm == m && d != mode) {
                let playing = (0..crate::audio::mixer::SLOTS)
                    .any(|s| self.ctrl.engine.telemetry.position(m, s).is_some());
                if playing {
                    icons::label(
                        ui,
                        Icon::Warning,
                        STOP,
                        RichText::new(tr(
                            "Le son en cours de ce module sera coupé.",
                            "This module's sound will be cut.",
                        ))
                        .small()
                        .color(STOP),
                    );
                } else {
                    ui.label(
                        RichText::new(tr(
                            "Le contenu actuel est gardé : on le retrouve en revenant à ce type.",
                            "Current content is kept: switch back to find it again.",
                        ))
                        .small()
                        .color(TEXT_DIM),
                    );
                }
            }
        }
    }

    /// Partie gauche de l'en-tête : numéro, nom, type, crayon et choix du type (mode édition).
    fn module_header_left(&mut self, ui: &mut egui::Ui, m: usize) {
        let badge = RichText::new(format!(" {} ", m + 1))
            .strong()
            .color(Color32::BLACK)
            .background_color(ACCENT);
        ui.label(badge);
        let editing = self.edit_mode[m];
        if editing {
            let mut name = self.ctrl.project.modules[m].name.clone();
            if ui
                .add(egui::TextEdit::singleline(&mut name).desired_width(110.0))
                .changed()
            {
                self.ctrl.rename_module(m, name);
            }
        } else if let Some((_, buf)) = self.renaming.as_mut().filter(|(rm, _)| *rm == m) {
            // Entrée valide, Échap ou un clic ailleurs annule.
            let id = ui.make_persistent_id(("rename", m));
            let resp = ui.add(egui::TextEdit::singleline(buf).id(id).desired_width(130.0));
            if !resp.has_focus() && !resp.lost_focus() {
                resp.request_focus();
            }
            if resp.lost_focus() {
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                let name = buf.trim().to_string();
                self.renaming = None;
                if enter && !name.is_empty() {
                    self.ctrl.rename_module(m, name);
                }
            }
        } else {
            let name = self.ctrl.project.modules[m].name.clone();
            let resp = ui
                .add(egui::Label::new(RichText::new(&name).strong()).sense(egui::Sense::click()))
                .on_hover_text(tr("Double-clic pour renommer", "Double-click to rename"));
            if resp.double_clicked() && !star_core::show::is_on() {
                self.renaming = Some((m, name));
            }
        }
        if !editing {
            let mode = self.ctrl.project.modules[m].mode;
            ui.label(
                RichText::new(mode_label(mode).to_uppercase())
                    .small()
                    .strong()
                    .color(TEXT_DIM),
            )
            .on_hover_text(tr(
                "Type du module : se change en mode édition (✏)",
                "Module type: change it in edit mode (✏)",
            ));
        }
        // Crayon juste à droite du type : on voit tout de suite ce qu'il modifie.
        // Mode Show : pas de mode édition, le crayon laisse place au cadenas.
        if star_core::show::is_on() {
            icons::icon_only(ui, Icon::Lock, TEXT_DIM)
                .on_hover_text(star_ui::show_mode::locked_tip());
        } else if ui
            .selectable_label(editing, icons::atom(Icon::Pencil))
            .on_hover_text(tr("Mode édition", "Edit mode"))
            .clicked()
        {
            self.edit_mode[m] = !editing;
            self.confirm_delete = None;
            self.mode_draft = None;
            if editing && self.selected.map(|(sm, _)| sm == m).unwrap_or(false) {
                self.selected = None;
            }
        }
        // Type du module juste à droite du crayon, en mode édition seulement.
        if self.edit_mode[m] {
            self.module_type_picker(ui, m);
        }
    }

    /// Partie droite de l'en-tête, à poser dans une mise en page de droite à gauche : suppression,
    /// égaliseur, plugins et sortie audio.
    fn module_header_right(&mut self, ui: &mut egui::Ui, m: usize) {
        let editing = self.edit_mode[m];
        if editing && self.ctrl.project.module_count > 1 {
            if self.confirm_delete == Some(m) {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(tr("Supprimer ?", "Delete?")).color(Color32::WHITE),
                        )
                        .fill(STOP),
                    )
                    .clicked()
                {
                    self.remove_module(m);
                    return;
                }
            } else if ui
                .button(icons::atom(Icon::Trash))
                .on_hover_text(tr("Supprimer le module", "Delete module"))
                .clicked()
            {
                self.confirm_delete = Some(m);
            }
        }
        if self.ctrl.project.modules[m].mode == ModuleMode::Text {
            return;
        }
        let eq_on = !self.ctrl.project.modules[m].eq.is_flat();
        // L'égaliseur du module se règle aussi hors mode édition (comme un fader de console).
        let eq_text = RichText::new("EQ")
            .color(if eq_on { ACCENT } else { TEXT_DIM })
            .strong();
        let open = self.module_eq == Some(m);
        let hint = if eq_on {
            tr("Égaliseur du module (actif)", "Module equalizer (on)")
        } else {
            tr("Égaliseur du module", "Module equalizer")
        };
        if ui
            .selectable_label(open, eq_text)
            .on_hover_text(hint)
            .clicked()
        {
            self.module_eq = if open { None } else { Some(m) };
        }
        // Plugins VST3 : toujours visibles et réglables, comme l'égaliseur (en mode Show,
        // la liste est verrouillée ; contournement et fenêtres restent accessibles).
        let has_fx = self.module_has_plugins(m);
        let fx_open = self.module_plugins == Some(m);
        let fx_color = if self.ctrl.plugins.suspended[m].is_some() {
            STOP
        } else if has_fx {
            ACCENT
        } else {
            TEXT_DIM
        };
        let fx_text = RichText::new("FX").color(fx_color).strong();
        let fx_hint = if has_fx {
            tr(
                "Plugins VST3 du module (actifs)",
                "Module VST3 plugins (on)",
            )
        } else {
            tr("Plugins VST3 du module", "Module VST3 plugins")
        };
        if ui
            .selectable_label(fx_open, fx_text)
            .on_hover_text(fx_hint)
            .clicked()
        {
            self.module_plugins = if fx_open { None } else { Some(m) };
            self.plugin_pick = None;
        }
        ui.add_enabled_ui(!star_core::show::is_on(), |ui| self.output_combo(ui, m));
    }

    /// Sélecteur du type du module (en-tête, mode édition) : le changement ne
    /// prend effet qu'après Valider.
    fn module_type_picker(&mut self, ui: &mut egui::Ui, m: usize) {
        let mode = self.ctrl.project.modules[m].mode;
        let draft = self
            .mode_draft
            .filter(|(dm, _)| *dm == m)
            .map_or(mode, |(_, d)| d);
        let mut pick = draft;
        egui::ComboBox::from_id_salt(("module-type", m))
            .selected_text(mode_label(pick))
            .show_ui(ui, |ui| {
                for mm in [
                    ModuleMode::Jingle,
                    ModuleMode::Playlist,
                    ModuleMode::Go,
                    ModuleMode::Text,
                ] {
                    ui.selectable_value(&mut pick, mm, mode_label(mm));
                }
            })
            .response
            .on_hover_text(tr("Type du module", "Module type"));
        if pick != draft {
            self.mode_draft = Some((m, pick));
        }
        if pick != mode {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(tr("Valider", "Apply"))
                            .strong()
                            .color(Color32::BLACK),
                    )
                    .fill(ACCENT),
                )
                .clicked()
            {
                self.ctrl.set_module_mode(m, pick);
                self.mode_draft = None;
            }
            if ui.button(tr("Annuler", "Cancel")).clicked() {
                self.mode_draft = None;
            }
        }
    }

    fn output_combo(&mut self, ui: &mut egui::Ui, m: usize) {
        let pairs = self.ctrl.output_pairs();
        let cur = self.ctrl.project.modules[m].output_pair;
        let label = |p: usize| format!("{} {}-{}", tr("Sortie", "Output"), p * 2 + 1, p * 2 + 2);
        let text: egui::Atoms = if cur < pairs {
            egui::IntoAtoms::into_atoms(RichText::new(label(cur)))
        } else {
            egui::IntoAtoms::into_atoms((
                icons::atom_colored(Icon::Warning, ACCENT),
                RichText::new(format!("{} → 1-2", label(cur))).color(ACCENT),
            ))
        };
        egui::ComboBox::from_id_salt(("out", m))
            .selected_text(text)
            .width(96.0)
            .show_ui(ui, |ui| {
                for p in 0..pairs.max(cur + 1) {
                    let mut t = RichText::new(label(p));
                    if p >= pairs {
                        t = t.color(TEXT_DIM);
                    }
                    if ui.selectable_label(p == cur, t).clicked() {
                        self.ctrl.set_module_output(m, p);
                    }
                }
            });
    }

    fn fader_strip(&mut self, ui: &mut egui::Ui, m: usize, strip: Rect) {
        let stop_h = 26.0;
        let label_h = 18.0;
        let fader_area = Rect::from_min_max(
            strip.min,
            egui::pos2(strip.right(), strip.bottom() - stop_h - label_h - 6.0),
        );
        let meter_rect = Rect::from_min_max(
            egui::pos2(fader_area.right() - 12.0, fader_area.top() + 6.0),
            egui::pos2(fader_area.right(), fader_area.bottom() - 6.0),
        );
        meter(ui, meter_rect, self.meters[m]);

        // Le curseur est décalé vers la droite pour laisser la place aux valeurs des repères.
        let slider_rect = Rect::from_min_max(
            egui::pos2(fader_area.left() + 10.0, fader_area.top()),
            egui::pos2(meter_rect.left() - 2.0, fader_area.bottom()),
        );
        let mut db = self.ctrl.project.modules[m].volume_db;
        ui.spacing_mut().slider_width = slider_rect.height() - 8.0;
        let resp = ui.put(
            slider_rect,
            egui::Slider::new(&mut db, -60.0..=10.0)
                .vertical()
                .show_value(false)
                .trailing_fill(true),
        );
        self.fader_ids[m] = Some(resp.id);
        // Repères dessinés d'après la place réelle du curseur (centré dans la zone).
        db_marks(ui, resp.rect, true, &(-60.0..=10.0), true);
        if resp.double_clicked() {
            db = 0.0;
        }
        // + / - avec la souris sur le fader : 1 dB par appui (le fader sélectionné, lui, est
        // géré par `fader_keys`). Pas pendant la saisie d'un texte ailleurs.
        if resp.hovered() && !resp.has_focus() && !ui.ctx().egui_wants_keyboard_input() {
            let step = ui.input(|i| {
                i.events.iter().fold(0.0f32, |acc, e| match e {
                    egui::Event::Key {
                        key: Key::Plus | Key::Equals,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command => acc + 1.0,
                    egui::Event::Key {
                        key: Key::Minus,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command => acc - 1.0,
                    _ => acc,
                })
            });
            if step != 0.0 {
                // Depuis -∞, + remonte à -59 dB ; sinon on se cale sur le dB entier suivant.
                let base = if step > 0.0 { db.floor() } else { db.ceil() };
                db = (base + step).clamp(-60.0, 10.0);
            }
        }
        if db != self.ctrl.project.modules[m].volume_db {
            self.ctrl.set_module_volume(m, db);
        }
        let typed = db_value(
            ui,
            ui.make_persistent_id(("module_db", m)),
            egui::pos2(strip.center().x, fader_area.bottom() + 4.0),
            egui::Align2::CENTER_TOP,
            db,
            -60.0,
            -60.0..=10.0,
            FontId::proportional(11.0),
            if db.abs() < 0.05 { TEXT_DIM } else { TEXT },
        );
        if let Some(v) = typed {
            self.ctrl.set_module_volume(m, v);
        }
        let stop_rect =
            Rect::from_min_max(egui::pos2(strip.left(), strip.bottom() - stop_h), strip.max);
        let stop = ui
            .put(
                stop_rect,
                egui::Button::new(icons::atom_colored(Icon::Stop, Color32::WHITE))
                    .fill(STOP.gamma_multiply(0.6)),
            )
            .on_hover_text(tr("Arrêter le module", "Stop module"));
        if pressed(ui, &stop) {
            self.ctrl.stop_module(m);
        }
    }
}
