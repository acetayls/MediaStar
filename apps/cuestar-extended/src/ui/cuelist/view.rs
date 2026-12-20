//! Cuelist : disposition, cue en cours, cue en attente, GO et aperçu du cue suivant.

use crate::link::OutputLink;
use crate::project::{CueData, CueFollow};
use crate::protocol::Command;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke};
use star_core::i18n::tr;
use star_ui::theme::*;
use star_ui::widgets::{add_button, loop_icon, mode_chip, transport_button, TransportIcon};

use super::{cue_span, go_back_button, go_button, media_filter, Cuelist, FilePick};

impl Cuelist {
    pub(super) fn layout(&mut self, ui: &mut egui::Ui, out: &mut OutputLink) {
        // L'aperçu (CURRENT, NEXT) est dans la colonne de droite de la fenêtre, commune aux onglets.
        let full = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
            self.main(ui, out, full)
        });
        ui.allocate_rect(full, Sense::hover());
        self.editor_window(ui.ctx(), out);
    }

    /// La conduite : cue en cours, cue en attente, GO, transport, transition, modes et liste.
    fn main(&mut self, ui: &mut egui::Ui, out: &mut OutputLink, area: Rect) {
        let len = self.cues.len();
        self.standby = self.standby.min(len);
        let standby = self.standby;
        let s = out.state.clone();
        let running = self.running.filter(|_| s.current.is_some());
        let at_end = self.at_end && running.is_some();
        let paused = s.paused && running.is_some() && !at_end;

        egui::Frame::new().fill(PANEL).corner_radius(6).inner_margin(8).show(ui, |ui| {
            let width = area.width() - 16.0;
            ui.set_width(width);
            ui.set_min_height(area.height() - 16.0);
            ui.horizontal(|ui| {
                let add = add_button(ui, tr("Ajouter un cue", "Add a cue"), !star_core::show::is_on());
                egui::Popup::menu(&add).show(|ui| {
                    ui.set_min_width(240.0);
                    let free = self.dialogs.open.is_none();
                    if ui.add_enabled(free, egui::Button::new(tr("Fichiers…", "Files…"))).clicked() {
                        ui.close();
                        self.dialogs.show(ui.ctx(), FilePick::AddFiles, star_ui::dialogs::Kind::OpenMany(media_filter()));
                    }
                    if ui.add_enabled(free, egui::Button::new(tr("Dossier…", "Folder…"))).clicked() {
                        ui.close();
                        self.dialogs.show(ui.ctx(), FilePick::AddFolder, star_ui::dialogs::Kind::Folder);
                    }
                    ui.separator();
                    for (label, empty, filter, exts) in [
                        (tr("Vidéo", "Video"), tr("Vidéo (sans fichier)", "Video (no file)"), tr("Vidéos", "Videos"), &["mp4", "mov", "mkv", "avi", "webm", "m4v", "mxf", "mpg", "mpeg", "ts", "wmv"][..]),
                        (tr("Image", "Image"), tr("Image (sans fichier)", "Image (no file)"), tr("Images", "Images"), &["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp"][..]),
                    ] {
                        ui.menu_button(label, |ui| {
                            ui.set_min_width(190.0);
                            if ui.add_enabled(free, egui::Button::new(tr("Fichiers…", "Files…"))).clicked() {
                                ui.close();
                                self.dialogs.show(ui.ctx(), FilePick::AddFiles, star_ui::dialogs::Kind::OpenMany(star_ui::dialogs::Filter::new(filter, exts)));
                            }
                            if ui.button(tr("Cue vide (choisir le fichier plus tard)", "Empty cue (pick the file later)")).clicked() {
                                ui.close();
                                let mut c = CueData::black();
                                c.name = empty.into();
                                self.cues.push(c);
                            }
                        });
                    }
                    ui.separator();
                    if ui.button(tr("Noir", "Black")).on_hover_text(tr("Coupe l'image (avec la transition du cue)", "Cuts the picture (with the cue's transition)")).clicked() {
                        ui.close();
                        self.cues.push(CueData::black());
                    }
                    if ui.button(tr("Texte", "Text")).on_hover_text(tr("Un texte mis en forme sur un fond (titre, nom d'un intervenant…), réglé dans « Réglages… »", "Formatted text on a background (title, speaker's name…), set up in \"Settings…\"")).clicked() {
                        ui.close();
                        self.cues.push(super::text_cue::new_cue());
                        self.editor = Some(self.cues.len() - 1);
                        self.raise_editor = true;
                    }
                    ui.separator();
                    ui.menu_button(tr("NDI", "NDI"), |ui| {
                        ui.set_min_width(260.0);
                        if self.ndi_finder.is_none() {
                            self.ndi_finder = star_ndi::Finder::new(true).ok();
                        }
                        match &self.ndi_finder {
                            None => {
                                ui.label(tr("NDI introuvable : installer NDI Tools (ndi.video)", "NDI not found: install NDI Tools (ndi.video)"));
                            }
                            Some(f) => {
                                let sources = f.sources();
                                if sources.is_empty() {
                                    ui.label(tr("Aucune source NDI vue sur le réseau", "No NDI source on the network"));
                                }
                                let mut chosen = None;
                                for s in &sources {
                                    if ui.button(&s.name).clicked() {
                                        chosen = Some(s.name.clone());
                                    }
                                }
                                if let Some(name) = chosen {
                                    ui.close();
                                    let mut c = CueData::new(std::path::PathBuf::from(crate::output::ndi_in::path_for(&name)));
                                    c.name = name;
                                    self.cues.push(c);
                                }
                            }
                        }
                        // La liste se met à jour toute seule pendant que le menu est ouvert.
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    });
                    ui.menu_button(tr("pptStar", "pptStar"), |ui| {
                        ui.set_min_width(260.0);
                        if self.ndi_finder.is_none() {
                            self.ndi_finder = star_ndi::Finder::new(true).ok();
                        }
                        let sources = self.ndi_finder.as_ref().map(|f| f.sources()).unwrap_or_default();
                        if sources.is_empty() {
                            ui.label(tr("Aucune source NDI : lancez pptStar (sa sortie s'appelle « pptStar »)", "No NDI source: start pptStar (its output is called \"pptStar\")"));
                        }
                        let mut chosen = None;
                        for s in &sources {
                            let ppt = s.name.to_lowercase().contains("pptstar");
                            let label = if ppt { format!("★ {}", s.name) } else { s.name.clone() };
                            if ui.button(label).clicked() {
                                chosen = Some((s.name.clone(), s.url.clone()));
                            }
                        }
                        if let Some((name, url)) = chosen {
                            ui.close();
                            // pptStar tourne sur la machine de la source NDI : on prend son adresse.
                            let host = url.rsplit_once(':').map(|h| h.0).unwrap_or(&url).trim().to_string();
                            let host = if host.is_empty() || host.contains('[') || host.contains(':') { "127.0.0.1".to_string() } else { host };
                            let mut c = CueData::new(std::path::PathBuf::from(crate::output::ndi_in::path_for(&name)));
                            c.name = "pptStar".into();
                            c.go_slides = true;
                            c.actions = vec![crate::ext::action::Action {
                                delay: 0.0,
                                kind: crate::ext::action::ActionKind::Ppt { op: crate::ext::action::PptOp::Start(0), host, port: crate::ext::action::PPT_PORT },
                            }];
                            self.cues.push(c);
                        }
                        ui.separator();
                        if ui.button(tr("Commande : diapo suivante", "Command: next slide")).on_hover_text(tr("Cue de contrôle : diapo suivante, précédente, aller à… (sans changer l'image)", "Control cue: next, previous, go to… (picture unchanged)")).clicked() {
                            ui.close();
                            let mut c = CueData::default();
                            c.name = tr("Diapo suivante", "Next slide").into();
                            c.control = true;
                            c.actions = vec![crate::ext::action::Action {
                                delay: 0.0,
                                kind: crate::ext::action::ActionKind::Ppt { op: crate::ext::action::PptOp::Next, host: "127.0.0.1".into(), port: crate::ext::action::PPT_PORT },
                            }];
                            self.cues.push(c);
                        }
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    });
                    ui.separator();
                    if ui.button(tr("DMX", "DMX")).clicked() {
                        ui.close();
                        let mut c = CueData::default();
                        c.name = "DMX".into();
                        c.control = true;
                        c.actions = vec![crate::ext::action::Action {
                            delay: 0.0,
                            kind: crate::ext::action::ActionKind::Dmx {
                                look: vec![crate::ext::action::DmxChan { universe: crate::ext::prefs::dmx_universe(), channel: 1, value: 255 }],
                                fade: 1.0,
                            },
                        }];
                        self.cues.push(c);
                    }
                    ui.menu_button(tr("Audio", "Audio"), |ui| {
                        ui.set_min_width(190.0);
                        if ui.add_enabled(free, egui::Button::new(tr("Fichiers…", "Files…"))).clicked() {
                            ui.close();
                            self.dialogs.show(ui.ctx(), FilePick::AddFiles, star_ui::dialogs::Kind::OpenMany(star_ui::dialogs::Filter::new(tr("Sons", "Sounds"), &["mp3", "wav", "flac", "aac", "m4a", "ogg"])));
                        }
                        if ui.button(tr("Cue vide (choisir le fichier plus tard)", "Empty cue (pick the file later)")).clicked() {
                            ui.close();
                            let mut c = CueData::black();
                            c.name = tr("Son (sans fichier)", "Sound (no file)").into();
                            self.cues.push(c);
                        }
                    });
                    ui.separator();
                    if ui.button(tr("Groupe", "Group")).on_hover_text(tr("Glissez des cues sous l'en-tête, réglez en même temps ou en séquence dans RÉGLAGE", "Drag cues under the header, set simultaneous or sequence in SETTINGS")).clicked() {
                        ui.close();
                        let mut c = CueData::default();
                        c.name = tr("Groupe", "Group").into();
                        c.control = true;
                        c.group = Some(crate::project::GroupMode::Simultaneous);
                        self.cues.push(c);
                    }
                    if ui.button(tr("Contrôle", "Control")).on_hover_text(tr("Cue sans image : couches, timers, DMX, PowerPoint", "Cue without picture: layers, timers, DMX, PowerPoint")).clicked() {
                        ui.close();
                        let mut c = CueData::default();
                        c.name = tr("Contrôle", "Control").into();
                        c.control = true;
                        self.cues.push(c);
                    }
                });
                if ui
                    .selectable_label(self.ext_open, "Extended")
                    .on_hover_text(tr("Couches d'habillage, timers, sortie DMX, écran de retour", "Layers, timers, DMX output, return screen"))
                    .clicked()
                {
                    self.ext_toggle = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.selectable_label(!self.hide_preview, tr("Aperçu", "Preview")).on_hover_text(tr("Afficher ou masquer l'aperçu (CURRENT, NEXT)", "Show or hide the preview (CURRENT, NEXT)")).clicked() {
                        self.hide_preview = !self.hide_preview;
                    }
                    let count = if len == 1 { tr("1 cue", "1 cue").to_string() } else { format!("{len} cues") };
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(count).color(TEXT_DIM));
                    });
                });
            });

            // Média en cours, façon QLab : durée, temps écoulé, barre et temps restant (ambre en pause).
            let idle_fill = Color32::from_rgb(0x1c, 0x1c, 0x20);
            let (run_col, run_fill) = if paused {
                (ACCENT, Color32::from_rgb(0x24, 0x1e, 0x12))
            } else if running.is_some() {
                (GO, Color32::from_rgb(0x14, 0x22, 0x16))
            } else {
                (TEXT_DIM, idle_fill)
            };
            let run_title = if paused {
                tr("EN PAUSE", "PAUSED")
            } else if at_end {
                tr("FIN DU MÉDIA", "END OF MEDIA")
            } else if running.is_some() {
                tr("EN COURS", "PLAYING")
            } else {
                tr("À L'ANTENNE", "ON AIR")
            };
            let cur = running.and_then(|i| self.cues.get(i).map(|c| (i, c.name.clone(), c.clip.sound.looping)));
            // Cue coupé : temps et barre comptés entre ses points d'entrée et de sortie.
            let span = running.and_then(|i| self.cues.get(i)).map(|c| cue_span(c, s.duration)).unwrap_or((0.0, 0.0));
            let (mut t, dur) = if cur.is_some() && s.duration > 0.0 { ((s.time - span.0).clamp(0.0, span.1 - span.0), span.1 - span.0) } else { (0.0, 0.0) };
            let mut seek = None;
            egui::Frame::new().fill(run_fill).stroke(Stroke::new(1.0, run_col.gamma_multiply(0.7))).corner_radius(4).inner_margin(6).show(ui, |ui| {
                ui.set_width(width - 12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(run_title).small().strong().color(run_col));
                    if paused {
                        ui.label(RichText::new(tr("P ou GO pour reprendre", "P or GO to resume")).small().color(TEXT_DIM));
                    } else if at_end {
                        ui.label(RichText::new(tr("dernière image à l'écran, GO pour la suite", "last frame on screen, GO for the next one")).small().color(TEXT_DIM));
                    }
                    if cur.as_ref().is_some_and(|c| c.2) {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 10.0), Sense::hover());
                        loop_icon(ui.painter(), r, run_col);
                    }
                    // Temps écoulé et restant sur la ligne du titre : la carte tient en deux lignes et la barre.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let rest = if dur > 0.0 {
                            format!("-{}", super::timefmt::fmt((dur - t).max(0.0), s.video_fps))
                        } else if cur.is_some() {
                            "∞".into()
                        } else {
                            format!("-{}", super::timefmt::fmt(0.0, 0.0))
                        };
                        let tip = if dur > 0.0 { trf!("Durée {}", "Duration {}", super::timefmt::fmt(dur, s.video_fps)) } else if cur.is_some() { tr("Image fixe", "Still image").into() } else { tr("Rien à l'antenne", "Nothing on air").into() };
                        ui.label(RichText::new(rest).monospace().size(15.0).strong().color(if cur.is_some() { Color32::WHITE } else { TEXT_DIM })).on_hover_text(&tip);
                        ui.label(RichText::new(format!("{} /", super::timefmt::fmt(t, s.video_fps))).monospace().size(15.0).color(TEXT_DIM)).on_hover_text(tip);
                    });
                });
                let name = cur.as_ref().map(|(i, n, _)| format!("{}  {}", self.cue_number(*i), n)).unwrap_or_else(|| tr("Rien", "Nothing").into());
                ui.add(egui::Label::new(RichText::new(name).strong().size(15.0).color(run_col)).truncate());
                // Barre de lecture : un clic ou un glisser (appliqué au relâché) déplace la lecture.
                let (hit, bar) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::click_and_drag());
                let r = Rect::from_center_size(hit.center(), vec2(hit.width(), 8.0));
                let frac_at = |x: f32| ((x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0) as f64;
                if dur > 0.0 {
                    if let Some(p) = bar.interact_pointer_pos() {
                        if bar.dragged() {
                            t = frac_at(p.x) * dur;
                        }
                        if bar.clicked() || bar.drag_stopped() {
                            seek = Some(frac_at(p.x) * dur);
                            t = frac_at(p.x) * dur;
                        }
                    }
                    if bar.hovered() || bar.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                }
                ui.painter().rect_filled(r, CornerRadius::same(3), Color32::from_black_alpha(120));
                if dur > 0.0 {
                    let w = r.width() * (t / dur).clamp(0.0, 1.0) as f32;
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w, r.height())), CornerRadius::same(3), run_col);
                    if bar.hovered() || bar.dragged() {
                        ui.painter().circle_filled(pos2(r.left() + w, r.center().y), 5.0, Color32::WHITE);
                    }
                }
            });
            if let Some(sec) = seek {
                out.send(Command::Seek { seconds: span.0 + sec });
                self.at_end = false;
            }

            // Cue en attente : ce que le prochain GO va lancer.
            let chained_from = self.prev_index(standby).filter(|_| standby < len).filter(|p| self.follow_of(*p) == CueFollow::Continue);
            let next_name = self.next_index(standby).filter(|_| standby < len).and_then(|n| self.cues.get(n).map(|c| (n, c.name.clone())));
            // GO à droite du cue en attente : on voit ce qui part et on appuie au même endroit.
            let go_w = (width * 0.28).clamp(110.0, 170.0);
            let ready = paused || standby < len;
            let go_tip = if paused { tr("Reprend le cue en pause", "Resumes the paused cue") } else { tr("Lance le cue en attente et passe au suivant (barre d'espace)", "Plays the standby cue and moves to the next one (space bar)") };
            ui.horizontal(|ui| {
                let card = egui::Frame::new()
                    .fill(idle_fill)
                    .stroke(Stroke::new(1.0, if standby < len { ACCENT.gamma_multiply(0.7) } else { BORDER }))
                    .corner_radius(4)
                    .inner_margin(6)
                    .show(ui, |ui| {
                        ui.set_width(width - 14.0 - go_w - ui.spacing().item_spacing.x);
                        ui.set_min_height(58.0 - 12.0);
                        // La rangée est horizontale : la carte, elle, s'empile de haut en bas.
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            let title = if chained_from.is_some() { tr("ENCHAÎNÉ", "CHAINED") } else { tr("SUIVANT", "NEXT") };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(title).small().strong().color(if standby < len { ACCENT } else { TEXT_DIM }));
                                if let Some(p) = chained_from {
                                    ui.label(RichText::new(trf!("part seul à la fin du cue {}", "starts by itself at the end of cue {}", p + 1)).small().color(TEXT_DIM));
                                }
                            });
                            match self.cues.get(standby) {
                                Some(c) => {
                                    ui.add(egui::Label::new(RichText::new(format!("{}  {}", self.cue_number(standby), c.name)).strong().size(16.0).color(ACCENT)).truncate());
                                    let next = match &next_name {
                                        Some((n, name)) if *n == 0 && standby + 1 == len => trf!("Ensuite : retour au début, {}  {}", "Then: back to the start, {}  {}", n + 1, name),
                                        Some((n, name)) => trf!("Ensuite : {}  {}", "Then: {}  {}", n + 1, name),
                                        None => tr("Dernier cue de la conduite", "Last cue of the cuelist").into(),
                                    };
                                    ui.add(egui::Label::new(RichText::new(next).small().color(TEXT_DIM)).truncate());
                                }
                                None => {
                                    let txt = if len == 0 { tr("Ajoutez un cue à la conduite", "Add a cue to the cuelist") } else { tr("Fin de la conduite", "End of the cuelist") };
                                    ui.label(RichText::new(txt).size(18.0).color(TEXT_DIM));
                                    ui.label(RichText::new(tr("Cliquez sur un cue pour le mettre en attente", "Click a cue to put it on standby")).small().color(TEXT_DIM));
                                }
                            }
                        });
                    });
                let (go_r, _) = ui.allocate_exact_size(vec2(go_w, card.response.rect.height()), Sense::hover());
                if go_button(ui, go_r, ui.make_persistent_id("cl-go"), ready).on_hover_text(go_tip).clicked() {
                    self.go(out);
                }
            });

            // Précédent, pause, arrêter, suivant ; GO BACK sous le GO.
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let gap = 6.0;
            let back_r = Rect::from_min_max(pos2(row.right() - go_w, row.top()), row.right_bottom());
            let back_tip = match self.go_back_target() {
                Some(i) => trf!(
                    "GO BACK : arrête avec un court fondu ce que le dernier GO a lancé et remet le cue {} en attente (Retour arrière)",
                    "GO BACK: stops what the last GO started with a short fade and puts cue {} back on standby (Backspace)",
                    i + 1
                ),
                None => tr("GO BACK : annule le dernier GO (rien à annuler pour l'instant)", "GO BACK: undoes the last GO (nothing to undo yet)").into(),
            };
            if go_back_button(ui, back_r, ui.make_persistent_id("cl-go-back"), self.go_back_ready()).on_hover_text(back_tip).clicked() {
                self.go_back(out);
            }
            let row = Rect::from_min_max(row.left_top(), pos2(back_r.left() - gap, row.bottom()));
            let w = (row.width() - 3.0 * gap) / 4.0;
            let labels = w >= 100.0;
            let label = |t: &'static str| labels.then_some(t);
            let cell = |k: f32| Rect::from_min_size(pos2(row.left() + k * (w + gap), row.top()), vec2(w, row.height()));
            if transport_button(ui, cell(0.0), "cl-prev", TransportIcon::Prev, label(tr("Précédent", "Previous")), PANEL_HI, TEXT)
                .on_hover_text(tr("Précédent : met le cue précédent en attente, sans le lancer (flèche Haut)", "Previous: puts the previous cue on standby without playing it (Up arrow)"))
                .clicked()
            {
                self.step(-1);
            }
            let (picon, plabel, pfill, pfg) = if paused {
                (TransportIcon::Play, tr("Reprendre", "Resume"), ACCENT.gamma_multiply(0.85), Color32::BLACK)
            } else {
                (TransportIcon::Pause, "Pause", PANEL_HI, if running.is_some() { TEXT } else { TEXT_DIM })
            };
            if transport_button(ui, cell(1.0), "cl-pause", picon, label(plabel), pfill, pfg).on_hover_text(tr("Pause / reprise (P)", "Pause / resume (P)")).clicked() {
                self.toggle_pause(out);
            }
            if transport_button(ui, cell(2.0), "cl-stop", TransportIcon::Stop, label(tr("Arrêter", "Stop")), STOP.gamma_multiply(0.75), Color32::WHITE)
                .on_hover_text(tr("Arrêter : écran noir", "Stop: black screen"))
                .clicked()
            {
                self.stop(out);
            }
            if transport_button(ui, cell(3.0), "cl-next", TransportIcon::Next, label(tr("Suivant", "Next")), PANEL_HI, TEXT)
                .on_hover_text(tr("Suivant : met le cue suivant en attente, sans le lancer (flèche Bas)", "Next: puts the next cue on standby without playing it (Down arrow)"))
                .clicked()
            {
                self.step(1);
            }

            // Bouclage de la conduite.
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            if mode_chip(ui, row, "cl-loop-all", self.loop_all, tr("Boucler la conduite", "Loop the cuelist")).on_hover_text(tr("Après le dernier cue, reprendre au premier", "After the last cue, start again from the first")).clicked() {
                self.loop_all = !self.loop_all;
            }

            // Transition du cue en attente (chaque cue garde la sienne).
            let mut to_all = None;
            ui.horizontal_wrapped(|ui| {
                // Mode Show : la transition du cue en attente ne se règle plus.
                if star_core::show::is_on() {
                    ui.disable();
                }
                match self.cues.get_mut(standby) {
                    Some(c) => {
                        ui.label(RichText::new(trf!("Entrée du cue {}", "Cue {} entry", standby + 1)).color(TEXT_DIM))
                            .on_hover_text(tr("Transition jouée au lancement de ce cue (le cue en attente). Chaque cue garde la sienne : après le GO, ces boutons règlent le cue suivant.", "Transition played when this cue starts (the standby cue). Each cue keeps its own: after GO, these buttons set the next cue."));
                        super::transition::picker(ui, "cue-standby", &mut c.transition, crate::project::TRANSITION_MAX_SECS);
                        if ui.small_button(tr("À tous", "To all")).on_hover_text(tr("Donner cette transition à tous les cues de la conduite", "Give this transition to every cue in the cuelist")).clicked() {
                            to_all = Some(c.transition);
                        }
                        // Le fondu d'entrée réglé dans le cue l'emporte : il part toujours du noir.
                        if c.clip.sound.fade_in > 0.0 && c.path.is_some() {
                            ui.label(RichText::new(trf!("(fondu d'entrée du cue {:.1} s : part du noir)", "(cue fade-in {:.1} s: starts from black)", c.clip.sound.fade_in)).small().color(METER_MID))
                                .on_hover_text(tr("Ce cue a un fondu d'entrée (Réglages du cue) : il part du noir quelle que soit la transition choisie ici. Mettez son fondu d'entrée à 0 pour utiliser la transition choisie ici.", "This cue has a fade-in (Cue settings): it starts from black whatever transition is chosen here. Set its fade-in to 0 to use the transition chosen here."));
                        }
                    }
                    None => {
                        ui.label(RichText::new(tr("Transition : mettez un cue en attente pour la régler", "Transition: put a cue on standby to set it")).color(TEXT_DIM));
                    }
                }
            });
            if let Some(tr) = to_all {
                for c in &mut self.cues {
                    c.transition = tr;
                }
            }
            ui.add_space(2.0);

            self.list(ui, running, &s);
        });
    }

    /// NEXT, dans la colonne d'aperçu : le cue que le prochain GO (ou le prochain enchaînement)
    /// va lancer, cadre vert, avec son nom et ses remarques.
    /// Vignettes en cours de fabrication (journal des pertes d'images).
    pub fn thumbs_pending(&self) -> usize {
        self.thumbs.pending()
    }

    /// L'aperçu NEXT lit le cue en attente (petit lecteur à part).
    pub fn previewing(&self) -> bool {
        self.preview.state.missing.is_none()
            && self
                .cues
                .get(self.standby)
                .is_some_and(|c| c.path.is_some())
    }

    pub fn next_preview(&mut self, ui: &mut egui::Ui, img: egui::Vec2) {
        let next = self
            .cues
            .get(self.standby)
            .map(|c| (c.path.clone(), c.name.clone(), c.clip.clone()));
        {
            ui.label(RichText::new("NEXT").strong().color(GO));
            let rect = super::preview::next_frame(ui, img);
            match &next {
                Some((Some(p), name, clip)) => {
                    let ctx = ui.ctx().clone();
                    // Aperçu navigable : le cue s'ouvre sur son point d'entrée (pas pendant l'édition).
                    if self.editor.is_none() {
                        self.preview.open(&ctx, p, clip.sound.start);
                    }
                    let thumb = self.thumbs.get(&ctx, p).cloned();
                    if self.preview.state.missing.is_none() || thumb.is_some() {
                        super::media_editor::preview_image(
                            ui,
                            &mut self.preview,
                            p,
                            rect,
                            thumb.as_ref(),
                            clip.rotation(),
                            clip.framing.as_ref(),
                        );
                    } else {
                        let txt = if self.thumbs.failed(p) {
                            tr("pas d'aperçu", "no preview")
                        } else {
                            "…"
                        };
                        super::preview::note(ui, rect, txt);
                    }
                    if self.preview.state.missing.is_none()
                        && !super::media_editor::is_image(p)
                        && self.editor.is_none()
                    {
                        // Barre de la partie jouée du cue (de son entrée à sa sortie).
                        super::media_editor::scrub_bar(
                            ui,
                            "cl-next-scrub",
                            &mut self.preview,
                            p,
                            clip,
                            true,
                        );
                    }
                    ui.horizontal(|ui| {
                        if clip.sound.looping {
                            let (r, _) = ui.allocate_exact_size(vec2(18.0, 10.0), Sense::hover());
                            loop_icon(ui.painter(), r, ACCENT);
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{}  {}", self.standby + 1, name))
                                    .strong()
                                    .size(15.0),
                            )
                            .truncate(),
                        );
                    });
                    if clip.rotation() != 0 {
                        ui.label(
                            RichText::new(trf!("Rotation {}°", "Rotation {}°", clip.rotation()))
                                .small()
                                .color(TEXT_DIM),
                        );
                    }
                }
                Some((None, name, _)) => {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        tr("■ Noir", "■ Black"),
                        FontId::proportional(16.0),
                        TEXT_DIM,
                    );
                    ui.label(
                        RichText::new(format!("{}  {}", self.standby + 1, name))
                            .strong()
                            .size(15.0),
                    );
                }
                None => {
                    ui.label(
                        RichText::new(tr("Fin de la conduite", "End of the cuelist"))
                            .color(TEXT_DIM),
                    );
                }
            }
            // Volet des remarques du cue en attente : la régie les a sous les yeux avant le GO.
            if let Some(c) = self.cues.get_mut(self.standby) {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr("REMARQUES", "NOTES"))
                        .small()
                        .strong()
                        .color(TEXT_DIM),
                );
                ui.add(
                    egui::TextEdit::multiline(&mut c.comment)
                        .id_salt("cl-standby-comment")
                        .hint_text(tr(
                            "Remarques sur ce cue (top, consigne, réglage…)",
                            "Notes on this cue (cue point, instruction, setting…)",
                        ))
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
            }
        }
    }
}
