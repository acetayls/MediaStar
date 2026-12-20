//! Cuelist : fenêtres Supprimer, Renommer et éditeur de cue.

use crate::link::OutputLink;
use crate::project::CueFollow;
use crate::protocol::Command;
use egui::{vec2, Id, Key, RichText};
use star_core::i18n::tr;
use star_ui::theme::*;

use super::{media_filter, Cuelist, FilePick};

impl Cuelist {
    /// Mode Show : referme Renommer, la confirmation de retrait et l'éditeur, sauf celui d'un
    /// cue Texte (son texte reste modifiable pendant le spectacle).
    pub fn show_lock(&mut self) {
        self.renaming = None;
        self.confirm_remove = None;
        if self
            .editor
            .is_some_and(|i| self.cues.get(i).is_none_or(|c| c.text.is_none()))
        {
            self.editor = None;
        }
    }

    /// Cue en attente (reprise après un arrêt inattendu en mode Show).
    pub fn standby(&self) -> usize {
        self.standby
    }

    pub fn set_standby(&mut self, i: usize) {
        self.standby = i.min(self.cues.len());
    }

    /// Petite fenêtre « Renommer » (clic droit sur un cue) : Entrée valide, Échap annule.
    pub(super) fn remove_cue(&mut self, i: usize) {
        if i >= self.cues.len() {
            return;
        }
        // Un membre qui part allège son groupe ; un en-tête qui part libère ses membres.
        if let Some(h) = self.group_of(i) {
            self.cues[h].members = self.cues[h].members.saturating_sub(1);
        }
        self.delayed.clear();
        self.cues.remove(i);
        if self.standby > i {
            self.standby -= 1;
        }
        self.running = self.running.and_then(|r| {
            if r == i {
                None
            } else if r > i {
                Some(r - 1)
            } else {
                Some(r)
            }
        });
        self.before_go = self.before_go.and_then(|(r, e)| {
            if r == i {
                None
            } else if r > i {
                Some((r - 1, e))
            } else {
                Some((r, e))
            }
        });
        self.editor = self.editor.filter(|e| *e < i);
    }

    /// Retirer le cue qui passe à l'écran : on demande avant.
    fn confirm_remove_window(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_remove else { return };
        let Some(name) = self.cues.get(i).map(|c| c.name.clone()) else {
            self.confirm_remove = None;
            return;
        };
        let title = trf!(
            "Retirer le cue {} « {name} » ?",
            "Remove cue {} “{name}”?",
            i + 1
        );
        let body = tr(
            "Il est en cours de lecture. Il continue à l'écran, mais n'est plus dans la conduite.",
            "It is playing. It stays on screen, but is no longer in the cuelist.",
        );
        match super::preview::confirm(
            ctx,
            "cl-confirm-remove",
            400.0,
            &title,
            body,
            tr("Retirer", "Remove"),
            tr("Annuler", "Cancel"),
        ) {
            Some(true) => {
                self.confirm_remove = None;
                self.remove_cue(i);
            }
            Some(false) => self.confirm_remove = None,
            None => {}
        }
    }

    fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((i, name, first)) = self.renaming.as_mut() else {
            return;
        };
        let i = *i;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(trf!("Renommer le cue {}", "Rename cue {}", i + 1))
            .id(Id::unique("cl-rename"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(320.0));
                if std::mem::take(first) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    ok = true;
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Renommer", "Rename")).clicked() {
                        ok = true;
                    }
                    if ui.button(tr("Annuler", "Cancel")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        cancel = true;
                    }
                });
            });
        if ok {
            if let Some((i, name, _)) = self.renaming.take() {
                let name = name.trim().to_string();
                if let Some(c) = self.cues.get_mut(i).filter(|_| !name.is_empty()) {
                    c.name = name;
                }
            }
        } else if cancel || i >= self.cues.len() {
            self.renaming = None;
        }
    }

    /// Réglages d'un cue : nom, fichier, boucle, transition, suite à donner.
    pub(super) fn editor_window(&mut self, ctx: &egui::Context, out: &mut OutputLink) {
        if let Some(i) = self.pending_play.take() {
            self.play(i, out);
        }
        if std::mem::take(&mut self.pending_go) {
            self.go(out);
        }
        self.preview.poll();
        self.preview.settle(ctx);
        if let Some((pick, files)) = self.dialogs.take() {
            match pick {
                FilePick::AddFiles | FilePick::AddFolder => self.add(files, None),
                FilePick::TextBackground(i) => {
                    if let Some(f) = files.into_iter().next() {
                        if let Some(t) = self.cues.get_mut(i).and_then(|c| c.text.as_mut()) {
                            t.background = Some(f);
                            self.text_dirty = Some((i, std::time::Instant::now()));
                        }
                    }
                }
                FilePick::Change(i) => {
                    if let (Some(c), Some(f)) = (self.cues.get_mut(i), files.into_iter().next()) {
                        c.path = Some(f);
                    }
                }
            }
        }
        let mut slot = 0;
        self.infos.retain_mut(|w| {
            slot += 1;
            w.show(ctx, slot)
        });
        self.rename_window(ctx);
        self.confirm_remove_window(ctx);
        let Some(i) = self.editor else { return };
        let running = self.running == Some(i) && out.state.current.is_some();
        let Some(c) = self.cues.get_mut(i) else {
            self.editor = None;
            return;
        };
        let clip_before = c.clip.clone();
        let mut text_ask = super::text_cue::EditorAsk::default();
        let mut text_changed = false;
        let mut open = true;
        let mut done = false;
        let preview = &mut self.preview;
        // Vraie fenêtre du système : elle peut sortir de la régie (autre écran, par exemple).
        let vp = egui::ViewportBuilder::default()
            .with_title(trf!(
                "CueStar — Cue {} : {}",
                "CueStar — Cue {}: {}",
                i + 1,
                c.name
            ))
            .with_inner_size([700.0, 760.0])
            .with_min_inner_size([420.0, 300.0]);
        let vp = star_ui::floating::placed(ctx, "editeur-cue", vp);
        let editor_id = egui::ViewportId::from_hash_of("cl-editor");
        if std::mem::take(&mut self.raise_editor) {
            star_ui::floating::raise(ctx, editor_id);
        }
        ctx.show_viewport_immediate(editor_id, vp, |ui, _| {
            star_ui::floating::track(ui.ctx(), "editeur-cue");
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                open = false;
            }
            egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(10)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("cl-editor-scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("cl-fields").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(tr("Numéro", "Number"));
                ui.add(egui::TextEdit::singleline(&mut c.number).desired_width(80.0).hint_text((i + 1).to_string()));
                ui.end_row();
                ui.label(tr("Nom", "Name"));
                ui.text_edit_singleline(&mut c.name);
                ui.end_row();
                ui.label(tr("Remarques", "Notes"));
                ui.add(egui::TextEdit::multiline(&mut c.comment).hint_text(tr("Commentaire pour la régie (n'apparaît pas à l'antenne)", "Comment for the operator (never shown on air)")).desired_rows(2).desired_width(f32::INFINITY));
                ui.end_row();
                if c.text.is_some() {
                    ui.label(tr("Média", "Media"));
                    ui.label(RichText::new(tr("Texte, dessiné par CueStar à la définition de la sortie", "Text, drawn by CueStar at the output resolution")).color(TEXT_DIM).small());
                } else {
                ui.label(tr("Média", "Media"));
                ui.horizontal(|ui| {
                    let txt = c.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| tr("Noir (pas de média)", "Black (no media)").into());
                    ui.label(RichText::new(txt).color(TEXT_DIM).small());
                    let ndi_now: Option<String> = c.path.as_deref().and_then(|p| crate::output::ndi_in::source_of(&p.to_string_lossy()).map(str::to_string));
                    if ndi_now.is_some() {
                        ndi_picker(&mut self.ndi_finder, ui, i, c);
                    } else if ui.add_enabled(self.dialogs.open.is_none(), egui::Button::new(if c.path.is_some() { tr("Changer…", "Change…") } else { tr("Choisir un fichier…", "Pick a file…") })).clicked() {
                        self.dialogs.show(ui.ctx(), FilePick::Change(i), star_ui::dialogs::Kind::Open(media_filter()));
                    }
                });
                }
                ui.end_row();
                ui.label(tr("Transition d'entrée", "Entry transition")).on_hover_text(tr("Jouée au lancement de ce cue", "Played when this cue starts"));
                super::transition::picker(ui, ("cue-edit", i), &mut c.transition, crate::project::TRANSITION_MAX_SECS);
                ui.end_row();
                if c.path.as_deref().is_some_and(|p| !super::media_editor::is_image(p)) {
                    ui.label(tr("Lecture", "Playback"));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut c.clip.sound.looping, false, tr("Une fois", "Once"));
                        ui.radio_value(&mut c.clip.sound.looping, true, tr("En boucle", "Loop"));
                    });
                    ui.end_row();
                }
                ui.label(tr("À la fin", "At the end"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut c.follow, CueFollow::Stop, tr("Arrêter (attendre le GO)", "Stop (wait for GO)"));
                    ui.radio_value(&mut c.follow, CueFollow::Continue, tr("Enchaîner sur le cue suivant", "Chain to the next cue"));
                });
                ui.end_row();
                if c.follow == CueFollow::Stop {
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut c.end_black, false, tr("Garder la dernière image", "Hold the last frame")).on_hover_text(tr("La dernière image reste à l'écran jusqu'au prochain GO", "The last frame stays on screen until the next GO"));
                        ui.radio_value(&mut c.end_black, true, tr("Passer au noir", "Go to black")).on_hover_text(tr("La sortie passe au noir à la fin du cue", "The output goes to black at the end of the cue"));
                    });
                    ui.end_row();
                }
            });
            // CueStar Extended : cue de contrôle et actions (DMX, couches, timers).
            ui.add_space(6.0);
            ui.separator();
            let ext = crate::ext::host().rt.project().clone();
            ui.checkbox(&mut c.control, tr("Cue de contrôle (ne change pas l'image)", "Control cue (leaves the picture alone)"));
            egui::CollapsingHeader::new(format!("{} ({})", tr("Actions : DMX, couches, timers", "Actions: DMX, layers, timers"), c.actions.len()))
                .id_salt(("cl-actions", i))
                .default_open(!c.actions.is_empty())
                .show(ui, |ui| crate::ui::extended::actions_editor(ui, i, &mut c.actions, &ext));
            // Cue Texte : le texte et sa mise en forme.
            if let Some(t) = c.text.as_mut() {
                ui.add_space(6.0);
                ui.separator();
                let old = super::text_cue::first_line(&t.text);
                if super::text_cue::editor(ui, ("cl-texte", i), t, self.dialogs.open.is_none(), &mut text_ask) {
                    text_changed = true;
                    // Nom du cue qui suivait le texte : il continue de le suivre.
                    let new = super::text_cue::first_line(&t.text);
                    if (c.name == old || c.name == tr("Texte", "Text")) && !new.is_empty() {
                        c.name = new;
                    }
                }
            }
            // Réglages du média (rotation, points, boucle, fondus, son), comme un jingle de JingleStar.
            if let Some(path) = c.path.clone() {
                ui.add_space(6.0);
                ui.separator();
                super::media_editor::clip_editor(ui, ("cl", i), &path, &mut c.clip, preview);
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("✓ Terminé", "✓ Done")).clicked() {
                    done = true;
                }
            });
            });
            });
        });
        if text_changed {
            self.text_dirty = Some((i, std::time::Instant::now()));
        }
        if text_ask.pick_background {
            let images = star_ui::dialogs::Filter::new(
                tr("Images", "Images"),
                &["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp"],
            );
            self.dialogs.show(
                ctx,
                FilePick::TextBackground(i),
                star_ui::dialogs::Kind::Open(images),
            );
        }
        // Cue à l'antenne : volume, EQ et fondus suivent tout de suite.
        if running && c.clip != clip_before {
            out.send(Command::SetClip {
                clip: c.clip.clone(),
            });
        }
        if !open || done {
            self.editor = None;
        }
    }
}

/// Choix de la source NDI d'un cue NDI, parmi celles vues sur le réseau.
fn ndi_picker(finder: &mut Option<star_ndi::Finder>, ui: &mut egui::Ui, i: usize, c: &mut crate::project::CueData) {
    let Some(current) = c
        .path
        .as_deref()
        .and_then(|p| crate::output::ndi_in::source_of(&p.to_string_lossy()).map(str::to_string))
    else {
        return;
    };
    if finder.is_none() {
        *finder = star_ndi::Finder::new(true).ok();
    }
    let sources: Vec<String> = finder.as_ref().map(|f| f.sources().into_iter().map(|s| s.name).collect()).unwrap_or_default();
    egui::ComboBox::from_id_salt(("cl-ndi", i))
        .selected_text(current.clone())
        .width(220.0)
        .show_ui(ui, |ui| {
            if sources.is_empty() {
                ui.label(tr("Aucune source NDI vue sur le réseau", "No NDI source on the network"));
            }
            for s in &sources {
                if ui.selectable_label(*s == current, s).clicked() {
                    // Le nom du cue suit la source tant qu'il portait son nom.
                    if c.name == current || c.name.is_empty() {
                        c.name = s.clone();
                    }
                    c.path = Some(std::path::PathBuf::from(crate::output::ndi_in::path_for(s)));
                }
            }
        });
    let seen = sources.iter().any(|n| *n == current);
    let now = c.path.as_deref().and_then(|p| crate::output::ndi_in::source_of(&p.to_string_lossy()).map(str::to_string)).unwrap_or(current);
    let (txt, col) = match crate::output::ndi_in::probe(&now) {
        crate::output::ndi_in::Probe::Found(f) => (f, TEXT),
        crate::output::ndi_in::Probe::Pending => (tr("Résolution : mesure en cours…", "Resolution: measuring…").to_string(), TEXT_DIM),
        crate::output::ndi_in::Probe::Failed => (tr("Résolution inconnue (source muette ou absente)", "Resolution unknown (source silent or missing)").to_string(), TEXT_DIM),
    };
    let (dot, dcol) = if seen { (tr("● source NDI vue sur le réseau", "● NDI source seen on the network"), GO) } else { (tr("○ source NDI absente du réseau", "○ NDI source not on the network"), STOP) };
    ui.label(RichText::new(dot).small().color(dcol));
    ui.label(RichText::new(txt).small().color(col));
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
}

impl Cuelist {
    /// Panneau latéral « CUE » : réglages d'Extended du cue ouvert dans l'éditeur, sinon du cue
    /// en attente (source NDI, groupe, cue de contrôle, actions DMX / couches / timers).
    pub fn inspector(&mut self, ui: &mut egui::Ui) {
        let n = self.cues.len();
        let Some(i) = self.editor.filter(|e| *e < n).or(Some(self.standby).filter(|s| *s < n)) else {
            ui.label(RichText::new(tr("Aucun cue.", "No cue.")).color(TEXT_DIM));
            return;
        };
        let ext = crate::ext::host().rt.project().clone();
        let (on_air, slide) = (self.running == Some(i), self.slide);
        let c = &mut self.cues[i];
        ui.label(RichText::new(format!("{}. {}", if c.number.is_empty() { (i + 1).to_string() } else { c.number.clone() }, c.name)).strong());
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Numéro", "Number")).small().color(TEXT_DIM));
            ui.add(egui::TextEdit::singleline(&mut c.number).desired_width(70.0).hint_text((i + 1).to_string()));
        });
        if c.path.as_deref().is_some_and(|p| crate::output::ndi_in::source_of(&p.to_string_lossy()).is_some()) {
            ui.label(RichText::new(tr("Source NDI", "NDI source")).small().color(TEXT_DIM));
            ndi_picker(&mut self.ndi_finder, ui, i, c);
            ui.label(RichText::new(tr("Un changement de source prend effet au prochain lancement du cue.", "A new source applies the next time the cue starts.")).small().color(TEXT_DIM));
        }
        let ppt = c.actions.iter().find_map(|a| match &a.kind {
            crate::ext::action::ActionKind::Ppt { host, port, .. } => Some((host.clone(), *port)),
            _ => None,
        });
        if let Some((host, port)) = ppt {
            ui.add_space(4.0);
            crate::ui::extended::ppt_remote(ui, &host, port);
            match crate::ext::action::ppt_reachable(&host, port) {
                Some(true) => ui.label(RichText::new(trf!("● pptStar répond ({}:{})", "● pptStar answers ({}:{})", host, port + 1)).small().color(GO)),
                Some(false) => ui.label(RichText::new(trf!("○ pptStar ne répond pas ({}:{}) : lancé ? adresse ?", "○ pptStar does not answer ({}:{}): running? address?", host, port + 1)).small().color(STOP)),
                None => ui.label(RichText::new(tr("… recherche de pptStar", "… looking for pptStar")).small().color(TEXT_DIM)),
            };
            ui.checkbox(&mut c.go_slides, tr("Le GO fait avancer les diapos", "GO advances the slides"));
            if c.go_slides {
                ui.horizontal(|ui| {
                    ui.label(tr("Nombre de diapos (si pptStar ne le dit pas)", "Slide count (if pptStar does not tell)"));
                    ui.add(egui::DragValue::new(&mut c.slides).range(0..=9999));
                    ui.label(RichText::new(tr("(0 : le GO ne quitte jamais le cue)", "(0: GO never leaves the cue)")).small().color(TEXT_DIM));
                });
                let live = crate::ext::action::ppt_live(&host, port);
                if let Some(l) = live {
                    let (txt, col) = if l.connected { (tr("PowerPoint répond", "PowerPoint answers"), GO) } else { (tr("PowerPoint pas lancé sur cette machine", "PowerPoint not running on that machine"), STOP) };
                    ui.label(RichText::new(txt).small().color(col));
                }
                let total = live.map(|l| l.total).filter(|t| *t > 0).map(|t| t.to_string()).unwrap_or_else(|| if c.slides == 0 { "?".to_string() } else { c.slides.to_string() });
                if on_air {
                    ui.label(RichText::new(trf!("Diapo {} / {}", "Slide {} / {}", slide, total)).strong());
                } else if live.is_some() {
                    ui.label(RichText::new(trf!("{} diapos", "{} slides", total)).small().color(TEXT_DIM));
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            }
        }
        ui.add_space(4.0);
        if let Some(mode) = c.group.as_mut() {
            ui.label(RichText::new(trf!("Groupe de {} cue(s) placés sous cet en-tête", "Group of {} cue(s) placed under this header", c.members)).small().color(TEXT_DIM));
            ui.radio_value(mode, crate::project::GroupMode::Simultaneous, tr("Tous en même temps", "All at once")).on_hover_text(tr("Chaque cue part au GO du groupe, après sa propre attente", "Each cue starts on the group's GO, after its own pre-wait"));
            ui.radio_value(mode, crate::project::GroupMode::Sequence, tr("L'un après l'autre", "One after the other")).on_hover_text(tr("Chaque cue part à la fin du précédent, après sa propre attente", "Each cue starts when the previous one ends, after its own pre-wait"));
            ui.label(RichText::new(tr("Glissez des cues sous l'en-tête pour les ajouter.", "Drag cues under the header to add them.")).small().color(TEXT_DIM));
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Attente avant lancement", "Pre-wait")).small().color(TEXT_DIM));
            ui.add(egui::DragValue::new(&mut c.prewait).range(0.0..=3600.0).speed(0.1).suffix(" s"));
        });
        ui.add_space(4.0);
        ui.label(RichText::new(tr("À la fin", "At the end")).small().color(TEXT_DIM));
        ui.radio_value(&mut c.follow, CueFollow::Stop, tr("Arrêter (attendre le GO)", "Stop (wait for GO)"));
        ui.radio_value(&mut c.follow, CueFollow::Continue, tr("Enchaîner sur le cue suivant", "Chain to the next cue"));
        ui.add_space(4.0);
        ui.checkbox(&mut c.control, tr("Cue de contrôle (l'image ne change pas)", "Control cue (picture unchanged)"));
        ui.separator();
        ui.label(RichText::new(tr("Actions : DMX, couches, timers", "Actions: DMX, layers, timers")).small().color(TEXT_DIM));
        crate::ui::extended::actions_editor(ui, i, &mut c.actions, &ext);
    }
}
