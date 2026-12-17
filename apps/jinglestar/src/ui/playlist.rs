//! Interface JingleStar : vue playlist et réglages de normalisation.

use egui::{vec2, Align, Color32, CornerRadius, FontId, Layout, Rect, RichText, Stroke, UiBuilder};

use super::dialogs::{Kind, Pick};
use super::theme::*;
use super::widgets::*;
use crate::audio::loudness::NormalizeMode;
use crate::controller::TrackGain;
use crate::project::Transition;
use star_core::i18n::tr;
use star_ui::icons::{self, Icon};

use super::{gain_label, go_view, DropTarget, JingleStarApp, TrackPayload, LOOP_W};

impl JingleStarApp {
    // --------------------------------------------------------------- playlist

    pub(super) fn playlist_view(&mut self, ui: &mut egui::Ui, m: usize, area: Rect) {
        self.drop_targets.push((area, DropTarget::Playlist(m)));
        let editing = self.edit_mode[m];
        let pl = self.ctrl.project.modules[m].playlist.clone();
        let rt = self.ctrl.playlists[m].clone();
        // Mode Show : lecture, pause, morceau suivant et modes de lecture seulement.
        let locked = star_core::show::is_on();

        ui.horizontal(|ui| {
            ui.add_enabled_ui(!locked, |ui| {
                // Fichiers ou dossiers ajoutés à la suite de la liste en cours, ou dossier qui la remplace.
                let add = add_button(ui, tr("Ajouter", "Add"), true);
                egui::Popup::menu(&add).show(|ui| {
                    if ui.button(tr("Des fichiers…", "Files…")).clicked() {
                        ui.close();
                        self.dialogs
                            .show(ui.ctx(), Pick::PlaylistFiles(m), Kind::AudioMany);
                    }
                    if ui.button(tr("Un dossier…", "A folder…")).clicked() {
                        ui.close();
                        self.dialogs
                            .show(ui.ctx(), Pick::PlaylistAddFolder(m), Kind::Folder);
                    }
                    ui.separator();
                    if ui
                        .button(tr(
                            "Ouvrir un dossier (remplace la liste)…",
                            "Open a folder (replaces the list)…",
                        ))
                        .clicked()
                    {
                        ui.close();
                        self.dialogs
                            .show(ui.ctx(), Pick::PlaylistSetFolder(m), Kind::Folder);
                    }
                });
                if pl.folder.is_some()
                    && ui
                        .button(icons::atom(Icon::Refresh))
                        .on_hover_text(tr("Relire le dossier", "Rescan folder"))
                        .clicked()
                {
                    self.ctrl.rescan_playlist(m);
                }
                if !pl.tracks.is_empty() {
                    if self.confirm_clear == Some(m) {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(tr("Vider ?", "Clear?")).color(Color32::WHITE),
                                )
                                .fill(STOP),
                            )
                            .clicked()
                        {
                            self.ctrl.clear_playlist(m);
                            self.confirm_clear = None;
                        }
                        if ui.button(tr("Annuler", "Cancel")).clicked() {
                            self.confirm_clear = None;
                        }
                    } else if ui
                        .button((icons::atom(Icon::Trash), tr("Vider", "Clear")))
                        .on_hover_text(tr(
                            "Vider la playlist (avec confirmation)",
                            "Clear the playlist (asks first)",
                        ))
                        .clicked()
                    {
                        self.confirm_clear = Some(m);
                    }
                }
            });
            let name = pl
                .folder
                .as_ref()
                .and_then(|f| f.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| {
                    if pl.tracks.is_empty() {
                        tr("Aucun dossier", "No folder")
                    } else {
                        tr("Liste libre", "Custom list")
                    }
                    .into()
                });
            ui.add(egui::Label::new(RichText::new(name).color(TEXT_DIM)).truncate());
        });

        // Morceau en cours.
        let current_name = rt
            .current
            .and_then(|i| pl.tracks.get(i))
            .and_then(|p| p.file_stem())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "—".into());
        let rate = self
            .ctrl
            .device
            .as_ref()
            .map(|d| d.sample_rate)
            .unwrap_or(48_000) as f64;
        let pos = self.ctrl.playlist_position(m);
        egui::Frame::new()
            .fill(Color32::from_rgb(0x1c, 0x1c, 0x20))
            .corner_radius(4)
            .inner_margin(6)
            .show(ui, |ui| {
                // Largeur imposée : rien dans le cadre ne doit l'élargir au-delà du module,
                // sinon la barre de lecture et le temps restant sortent du champ.
                let inner = (area.width() - 12.0).max(0.0);
                ui.set_width(inner);
                ui.set_max_width(inner);
                let col = if rt.paused {
                    ACCENT
                } else if rt.playing {
                    GO
                } else {
                    TEXT
                };
                // « EN PAUSE » d'abord à droite, puis le titre tronqué dans la place restante.
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if rt.paused {
                            ui.label(
                                RichText::new(tr("EN PAUSE", "PAUSED"))
                                    .strong()
                                    .small()
                                    .color(ACCENT),
                            );
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&current_name).strong().size(15.0).color(col),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&current_name);
                        });
                    });
                });
                let (mut t, len) = pos
                    .map(|(p, l)| (p as f64 / rate, l as f64 / rate))
                    .unwrap_or((0.0, 0.0));
                // Barre de lecture : un clic ou un glisser (appliqué au relâché) déplace la lecture.
                let (hit, bar_resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), 14.0),
                    egui::Sense::click_and_drag(),
                );
                let r = Rect::from_center_size(hit.center(), vec2(hit.width(), 6.0));
                let frac_at = |x: f32| ((x - r.left()) / r.width()).clamp(0.0, 1.0) as f64;
                if len > 0.0 {
                    if let Some(p) = bar_resp.interact_pointer_pos() {
                        if bar_resp.dragged() {
                            t = frac_at(p.x) * len;
                        }
                        if bar_resp.clicked() || bar_resp.drag_stopped() {
                            self.ctrl.playlist_seek(m, frac_at(p.x));
                            t = frac_at(p.x) * len;
                        }
                    }
                    if bar_resp.hovered() || bar_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                }
                ui.painter().rect_filled(r, CornerRadius::same(3), PANEL_HI);
                if len > 0.0 {
                    let w = r.width() * (t / len).clamp(0.0, 1.0) as f32;
                    ui.painter().rect_filled(
                        Rect::from_min_size(r.min, vec2(w, r.height())),
                        CornerRadius::same(3),
                        GO,
                    );
                    if bar_resp.hovered() || bar_resp.dragged() {
                        ui.painter().circle_filled(
                            egui::pos2(r.left() + w, r.center().y),
                            5.0,
                            Color32::WHITE,
                        );
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(fmt_time(t)).monospace().color(TEXT_DIM));
                    // Le gain passe en dernier : on le masque s'il ne reste pas la place du temps restant.
                    if let Some(i) = rt.current.filter(|_| ui.available_width() > 170.0) {
                        let g = self.ctrl.track_gain(m, i);
                        if !matches!(g, TrackGain::Off) {
                            let (txt, col, tip, _) = gain_label(&g);
                            ui.label(
                                RichText::new(format!("{} {txt}", tr("Gain", "Gain")))
                                    .monospace()
                                    .color(col),
                            )
                            .on_hover_text(tip);
                        }
                    }
                    let looping = rt.current.is_some_and(|i| self.ctrl.track_loops(m, i));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if looping {
                            ui.label(
                                RichText::new(tr("BOUCLE", "LOOP"))
                                    .monospace()
                                    .color(ACCENT),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!("-{}", fmt_time((len - t).max(0.0))))
                                    .monospace()
                                    .color(TEXT_DIM),
                            );
                        }
                    });
                });
            });

        // Transport : précédent, GO, pause, stop, suivant sur toute la largeur.
        let (row, _) = ui.allocate_exact_size(vec2(area.width(), 38.0), egui::Sense::hover());
        // Dans un module étroit, tous les boutons rétrécissent ensemble (GO garde la plus grande part).
        let gap = 4.0;
        let k = ((row.width() - 4.0 * gap) / (2.0 * 40.0 + 2.0 * 48.0 + 64.0)).min(1.0);
        let (side, stop_w) = (40.0 * k, 48.0 * k);
        let go_w = row.width() - 2.0 * side - 2.0 * stop_w - 4.0 * gap;
        let mut x = row.left();
        let mut cell = |w: f32| {
            let r = Rect::from_min_size(egui::pos2(x, row.top()), vec2(w, row.height()));
            x += w + gap;
            r
        };
        let (prev_r, go_r, pause_r, stop_r, next_r) = (
            cell(side),
            cell(go_w),
            cell(stop_w),
            cell(stop_w),
            cell(side),
        );
        if transport_button(
            ui,
            prev_r,
            ("pl-prev", m),
            TransportIcon::Prev,
            None,
            PANEL_HI,
            TEXT,
        )
        .on_hover_text(tr("Morceau précédent", "Previous track"))
        .clicked()
        {
            self.ctrl.playlist_step(m, -1);
        }
        let go = transport_button(
            ui,
            go_r,
            ("pl-go", m),
            TransportIcon::Play,
            // Bouton trop étroit : l'icône seule, le mot « GO » serait coupé.
            (go_r.width() >= 64.0).then_some("GO"),
            GO,
            Color32::from_rgb(0x0c, 0x1a, 0x0e),
        )
        .on_hover_text(if rt.paused {
            tr(
                "Reprendre là où le morceau s'est arrêté",
                "Resume where the track was paused",
            )
        } else {
            tr("Lancer le morceau sélectionné", "Play the selected track")
        });
        if pressed(ui, &go) {
            self.ctrl.playlist_go(m);
        }
        let (pause_fill, pause_fg) = if rt.paused {
            (ACCENT, Color32::BLACK)
        } else {
            (PANEL_HI, TEXT)
        };
        let pause = transport_button(
            ui,
            pause_r,
            ("pl-pause", m),
            TransportIcon::Pause,
            None,
            pause_fill,
            pause_fg,
        )
        .on_hover_text(if rt.paused {
            tr("Reprendre", "Resume")
        } else {
            tr(
                "Pause : le morceau reprendra au même endroit",
                "Pause: the track will resume at the same spot",
            )
        });
        if pressed(ui, &pause) {
            self.ctrl.playlist_toggle_pause(m);
        }
        let stop = transport_button(
            ui,
            stop_r,
            ("pl-stop", m),
            TransportIcon::Stop,
            None,
            STOP.gamma_multiply(0.75),
            Color32::WHITE,
        )
        .on_hover_text(tr("Arrêter", "Stop"));
        if pressed(ui, &stop) {
            self.ctrl.playlist_stop(m);
        }
        if transport_button(
            ui,
            next_r,
            ("pl-next", m),
            TransportIcon::Next,
            None,
            PANEL_HI,
            TEXT,
        )
        .on_hover_text(tr("Morceau suivant", "Next track"))
        .clicked()
        {
            self.ctrl.playlist_step(m, 1);
        }

        // Modes : les morceaux s'enchaînent toujours, dans l'ordre ou au hasard.
        let (row, _) = ui.allocate_exact_size(vec2(area.width(), 26.0), egui::Sense::hover());
        let half = (row.width() - 4.0) / 2.0;
        let shuffle_r = Rect::from_min_size(row.min, vec2(half, row.height()));
        let loop_r = Rect::from_min_size(
            egui::pos2(row.left() + half + 4.0, row.top()),
            vec2(half, row.height()),
        );
        if mode_chip(
            ui,
            shuffle_r,
            ("pl-shuffle", m),
            pl.shuffle,
            if half >= 100.0 {
                tr("Aléatoire", "Shuffle")
            } else {
                tr("Alé.", "Shuf.")
            },
        )
        .on_hover_text(tr(
            "Enchaîner les morceaux au hasard",
            "Play tracks in random order",
        ))
        .clicked()
        {
            self.ctrl.update_playlist(m, |c| c.shuffle = !c.shuffle);
        }
        if mode_chip(
            ui,
            loop_r,
            ("pl-loop", m),
            pl.looping,
            if half >= 100.0 {
                tr("Tout boucler", "Loop all")
            } else {
                tr("Boucle", "Loop")
            },
        )
        .on_hover_text(tr(
            "Reprendre au début à la fin de la liste",
            "Start over at the end of the list",
        ))
        .clicked()
        {
            self.ctrl.update_playlist(m, |c| c.looping = !c.looping);
        }

        // Transition, toujours visible.
        ui.add_enabled_ui(!locked, |ui| {
            // Retour à la ligne si le module est étroit (sinon le champ déborde sous le fader).
            ui.horizontal_wrapped(|ui| {
                let mut p2 = pl.clone();
                ui.label(RichText::new("Transition").color(TEXT_DIM));
                let fade = p2.transition == Transition::Crossfade;
                let secs_w = if fade { 52.0 } else { 0.0 };
                let seg_w = (area.width() - secs_w - if fade { 6.0 } else { 0.0 }).max(80.0);
                let (seg, _) = ui.allocate_exact_size(vec2(seg_w, 22.0), egui::Sense::hover());
                let labels = [
                    tr("Fin de fichier", "End of file"),
                    tr("Fondu", "Crossfade"),
                ];
                if let Some(i) = segmented(ui, seg, ("pl-transition", m), &labels, fade as usize) {
                    p2.transition = if i == 1 {
                        Transition::Crossfade
                    } else {
                        Transition::Gapless
                    };
                }
                if fade {
                    ui.add_sized(
                        vec2(secs_w, 22.0),
                        egui::DragValue::new(&mut p2.crossfade_secs)
                            .range(0.5..=20.0)
                            .speed(0.1)
                            .suffix(" s")
                            .max_decimals(1),
                    );
                }
                if (p2.transition, p2.crossfade_secs) != (pl.transition, pl.crossfade_secs) {
                    self.ctrl.update_playlist(m, |c| *c = p2);
                }
            });
            // Équilibrage du niveau des morceaux.
            // Toujours visible : la case suffit pour l'activer, le réglage fin se fait en mode édition.
            self.normalize_controls(ui, m, editing);
        });

        // Liste des morceaux, avec le gain d'équilibrage de chacun.
        // Largeur fixée sur celle du module : le gain de chaque morceau reste visible à droite.
        let row_w = (area.right() - ui.cursor().left()).max(40.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_width(row_w)
            .show(ui, |ui| {
                ui.set_max_width(row_w);
                if pl.tracks.is_empty() {
                    ui.label(RichText::new(tr(
                    "Ajoutez des fichiers ou un dossier avec « + Ajouter », ou glissez-les ici.",
                    "Add files or a folder with “+ Add”, or drop them here.",
                )).color(TEXT_DIM));
                }
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut remove = None;
                let mut rows = Vec::with_capacity(pl.tracks.len());
                for (i, path) in pl.tracks.iter().enumerate() {
                    let name = path
                        .file_stem()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let is_cur = rt.current == Some(i);
                    // Marquage du manque : fichier introuvable ou illisible, sortie son absente.
                    let lack = self.ctrl.media_lack(Some(path));
                    let color = if is_cur && rt.playing && !rt.paused {
                        GO
                    } else if lack.is_some() {
                        STOP
                    } else if is_cur {
                        ACCENT
                    } else {
                        TEXT
                    };
                    let tg = self.ctrl.track_gain(m, i);
                    let manual = matches!(tg, TrackGain::Manual(_));
                    let (gtxt, gcol, gtip, gdb) = gain_label(&tg);
                    // Ligne du morceau, puis à droite son bouton boucle (comme les cues de CueStar).
                    let loops = self.ctrl.track_loops(m, i);
                    let label = format!("{:>3}  {}", i + 1, name);
                    let (resp, anchor, loop_r) = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let w = ui.available_width();
                            let row = Rect::from_min_size(
                                ui.cursor().min,
                                vec2((w - LOOP_W).max(20.0), 20.0),
                            );
                            let (resp, anchor) = ui
                                .scope_builder(UiBuilder::new().max_rect(row), |ui| {
                                    track_row(ui, &label, color, is_cur, Some(&gtxt))
                                })
                                .inner;
                            let (loop_r, _) =
                                ui.allocate_exact_size(vec2(LOOP_W, 20.0), egui::Sense::hover());
                            (resp, anchor, loop_r)
                        })
                        .inner;
                    if lack.is_some() {
                        ui.painter().rect_filled(
                            resp.rect,
                            CornerRadius::same(3),
                            STOP.gamma_multiply(0.16),
                        );
                    }
                    let resp = match &lack {
                        Some(t) => resp.on_hover_text(t),
                        None => resp,
                    };
                    let lresp = ui.interact(
                        loop_r,
                        ui.make_persistent_id(("track_loop", m, i)),
                        egui::Sense::click(),
                    );
                    let lc = if loops {
                        ACCENT
                    } else if lresp.hovered() || resp.hovered() {
                        TEXT_DIM
                    } else {
                        BORDER
                    };
                    loop_icon(
                        ui.painter(),
                        Rect::from_center_size(loop_r.center(), vec2(16.0, 9.0)),
                        lc,
                    );
                    if lresp
                        .on_hover_text(if loops {
                            tr(
                                "En boucle (clic : une seule fois)",
                                "Looping (click: play once)",
                            )
                        } else {
                            tr("Lire ce morceau en boucle", "Loop this track")
                        })
                        .clicked()
                        && !locked
                    {
                        self.ctrl.set_track_looping(m, i, !loops);
                    }
                    // Gain du morceau : double-clic pour le régler à la main.
                    let gid = ui.make_persistent_id(("track_gain", m, i));
                    if let Some(db) = db_value_shown(
                        ui,
                        gid,
                        anchor,
                        egui::Align2::RIGHT_CENTER,
                        gdb,
                        -60.0,
                        -60.0..=20.0,
                        FontId::monospace(11.0),
                        gcol,
                        gtxt,
                        Some(gtip),
                    )
                    .filter(|_| !locked)
                    {
                        self.ctrl.set_track_gain(m, i, Some(db));
                    }
                    if resp.double_clicked() {
                        self.ctrl.playlist_play(m, i);
                    } else if resp.clicked() {
                        self.ctrl.select_track(m, i);
                    }
                    if !locked {
                        resp.dnd_set_drag_payload(TrackPayload {
                            path: path.clone(),
                            module: m,
                            index: i,
                        });
                    }
                    rows.push(resp.rect);
                    resp.context_menu(|ui| {
                        if ui.button(tr("Lire", "Play")).clicked() {
                            self.ctrl.playlist_play(m, i);
                            ui.close();
                        }
                        if locked {
                            return;
                        }
                        let loop_txt = if loops {
                            tr("Lire une seule fois", "Play once")
                        } else {
                            tr("Lire en boucle", "Loop")
                        };
                        if ui.button(loop_txt).clicked() {
                            self.ctrl.set_track_looping(m, i, !loops);
                            ui.close();
                        }
                        if manual
                            && ui
                                .button(tr("Revenir au gain automatique", "Back to automatic gain"))
                                .clicked()
                        {
                            self.ctrl.set_track_gain(m, i, None);
                            ui.close();
                        }
                        if ui
                            .button(tr("Retirer de la liste", "Remove from list"))
                            .clicked()
                        {
                            remove = Some(i);
                            ui.close();
                        }
                    });
                }
                if let Some(i) = remove {
                    self.ctrl.remove_track(m, i);
                }
                // Un morceau de cette playlist glissé dans la liste : il change de place. Point de
                // dépôt d'après le pointeur parmi les lignes, comme dans la conduite.
                let rest = ui.available_rect_before_wrap();
                let rest =
                    Rect::from_min_size(rest.min, vec2(rest.width(), rest.height().max(20.0)));
                ui.allocate_rect(rest, egui::Sense::hover());
                let view = ui.clip_rect();
                let own = egui::DragAndDrop::payload::<TrackPayload>(ui.ctx())
                    .is_some_and(|t| t.module == m);
                let pointer = ui.ctx().pointer_latest_pos();
                if own {
                    if let Some(pt) = pointer.filter(|p| view.contains(*p)) {
                        let at = rows.iter().filter(|r| r.center().y < pt.y).count();
                        let y = match (rows.get(at), rows.last()) {
                            (Some(r), _) => r.top() - 0.5,
                            (None, Some(r)) => r.bottom() + 0.5,
                            (None, None) => rest.top(),
                        };
                        ui.painter()
                            .hline(view.x_range(), y, Stroke::new(2.0, EDIT));
                        if ui.input(|i| i.pointer.any_released()) {
                            if let Some(t) =
                                egui::DragAndDrop::take_payload::<TrackPayload>(ui.ctx())
                            {
                                self.ctrl.move_track(m, t.index, at);
                            }
                        }
                    }
                    go_view::scroll_near_edges(ui, view, pointer);
                }
            });
    }

    /// Réglages d'équilibrage : complets en mode édition, résumé sinon.
    fn normalize_controls(&mut self, ui: &mut egui::Ui, m: usize, editing: bool) {
        let n = self.ctrl.project.modules[m].playlist.normalize.clone();
        let pending = self.ctrl.pending_analyses(m);
        let total = self.ctrl.project.modules[m].playlist.tracks.len();
        let progress = (pending > 0).then(|| {
            format!(
                "{} {}/{}",
                tr("mesure", "measuring"),
                total - pending,
                total
            )
        });
        if !editing {
            ui.horizontal_wrapped(|ui| {
                let mut on = n.enabled;
                if ui.checkbox(&mut on, tr("Équilibrer le niveau", "Normalize level")).on_hover_text(tr(
                    "Met tous les morceaux à un niveau semblable (cible et mode réglables en mode édition ✏). Les fichiers ne sont pas modifiés.",
                    "Brings all tracks to a similar level (target and mode in edit mode ✏). Files are not modified.",
                )).changed() {
                    self.ctrl.update_playlist(m, |c| c.normalize.enabled = on);
                }
                if !n.enabled {
                    return;
                }
                let mut txt = format!("{:.1} {}", n.target(), n.mode.unit());
                if n.limit && n.mode != NormalizeMode::TruePeak {
                    txt += &format!(" · max {:.1} dBTP", n.ceiling);
                }
                ui.label(RichText::new(txt).monospace().color(ACCENT));
                if let Some(p) = &progress {
                    ui.spinner();
                    ui.label(RichText::new(p).small().color(TEXT_DIM));
                }
            });
            return;
        }
        let mut n2 = n.clone();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut n2.enabled, tr("Équilibrer le niveau", "Normalize level")).on_hover_text(tr(
                "Mesure chaque morceau et ajuste son gain de lecture pour atteindre la cible. Les fichiers ne sont pas modifiés.",
                "Measures each track and adjusts its playback gain to reach the target. Files are not modified.",
            ));
            if !n2.enabled {
                return;
            }
            let label = |md: NormalizeMode| match md {
                NormalizeMode::Lufs => tr("Sonie (LUFS)", "Loudness (LUFS)"),
                NormalizeMode::Peak => tr("Crête", "Peak"),
                NormalizeMode::TruePeak => tr("Crête vraie", "True peak"),
                NormalizeMode::Rms => "RMS",
            };
            egui::ComboBox::from_id_salt(("norm-mode", m)).selected_text(label(n2.mode)).width(110.0).show_ui(ui, |ui| {
                for md in NormalizeMode::ALL {
                    ui.selectable_value(&mut n2.mode, md, label(md));
                }
            });
            let unit = format!(" {}", n2.mode.unit());
            let range = if n2.mode == NormalizeMode::Lufs { -40.0..=-5.0 } else { -40.0..=0.0 };
            ui.add(egui::DragValue::new(n2.target_mut()).range(range).speed(0.1).max_decimals(1).suffix(unit))
                .on_hover_text(tr("Cible (EBU R128 : -23 LUFS, streaming : -14 à -16 LUFS)", "Target (EBU R128: -23 LUFS, streaming: -14 to -16 LUFS)"));
            if n2.mode != NormalizeMode::TruePeak {
                ui.checkbox(&mut n2.limit, tr("Max", "Max")).on_hover_text(tr(
                    "Réduit le gain des morceaux dont la crête vraie dépasserait ce plafond, pour ne jamais saturer.",
                    "Lowers the gain of tracks whose true peak would exceed this ceiling, so nothing clips.",
                ));
                if n2.limit {
                    ui.add(egui::DragValue::new(&mut n2.ceiling).range(-20.0..=0.0).speed(0.1).max_decimals(1).suffix(" dBTP"));
                }
            }
            if let Some(p) = &progress {
                ui.spinner();
                ui.label(RichText::new(p).small().color(TEXT_DIM));
            }
        });
        if n2 != n {
            self.ctrl.update_playlist(m, |c| c.normalize = n2);
        }
    }
}
