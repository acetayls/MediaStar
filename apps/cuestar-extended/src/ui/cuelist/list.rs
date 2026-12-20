//! Cuelist : la conduite (liste des cues, sélection, glisser pour changer l'ordre).

use crate::project::CueFollow;
use crate::protocol::TransitionKind;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke};
use star_core::i18n::tr;
use star_ui::theme::*;
use star_ui::widgets::{cue_progress_back, cue_progress_front, loop_icon};

use super::{cue_span, fmt_fps, follow_icon, CueAction, CuePayload, Cuelist, ROW_H};

impl Cuelist {
    /// La conduite : clic = mettre en attente, double-clic = GO sur ce cue, glisser = changer l'ordre.
    pub(super) fn list(
        &mut self,
        ui: &mut egui::Ui,
        running: Option<usize>,
        s: &crate::link::OutputState,
    ) {
        let standby = self.standby;
        let len = self.cues.len();
        let mut moved: Option<(usize, usize, Option<usize>)> = None;
        let mut action: Option<(usize, CueAction)> = None;
        // Cadence des vidéos (lue avec la vignette, quelques-unes à la fois) : affichée quand
        // elle ne tombe pas juste sur la fréquence de l'écran de sortie (saccades possibles).
        let hz = s
            .monitor
            .as_ref()
            .map(|m| m.refresh_hz)
            .filter(|hz| *hz > 1.0)
            .or((s.display_fps > 1.0).then_some(s.display_fps));
        let ctx = ui.ctx().clone();
        let mut pending = self.thumbs.pending();
        // (cadence, rattrapée par un recalage de vitesse de moins de 1 %).
        let odd_fps: Vec<Option<(f64, bool)>> = self
            .cues
            .iter()
            .map(|c| {
                let p = c
                    .path
                    .as_deref()
                    .filter(|p| !super::media_editor::is_image(p))?;
                let hz = hz?;
                if !self.thumbs.known(p) {
                    if pending >= 4 {
                        return None;
                    }
                    pending += 1;
                    self.thumbs.get(&ctx, p);
                }
                let f = self.thumbs.fps(p)?;
                // Juste à 0,05 % près, sinon affichée : en orange si elle saccade, en gris si la
                // sortie la recale (23,976 i/s sur 120 Hz : vitesse ajustée de 0,1 %).
                use crate::output::refresh::{exact, fits};
                let exactly = exact(f, hz) || exact(hz, f);
                (!exactly).then_some((f, fits(f, hz) || fits(hz, f)))
            })
            .collect();
        // Marquage du manque : média introuvable, écran ou sortie son absents.
        let gaps = super::missing::gaps();
        self.presence
            .watch(&ctx, self.cues.iter().filter_map(cue_media));
        let lacks: Vec<Option<String>> = self
            .cues
            .iter()
            .map(|c| {
                let media = cue_media(c);
                let picture = !media.is_some_and(super::media_editor::is_audio);
                let sound = c.text.is_none()
                    && c.path
                        .as_deref()
                        .is_some_and(|p| !super::media_editor::is_image(p));
                super::missing::describe(
                    media,
                    media.is_some_and(|p| self.presence.missing(p)),
                    picture,
                    sound,
                    &gaps,
                )
            })
            .collect();
        let grp: Vec<bool> = (0..len).map(|k| self.in_group(k)).collect();
        let fol: Vec<CueFollow> = (0..len).map(|k| self.follow_of(k)).collect();
        let member: Vec<bool> = (0..len).map(|k| self.group_of(k).is_some()).collect();
        let modes: Vec<Option<(crate::project::GroupMode, u32)>> = self.cues.iter().map(|c| c.group.map(|g| (g, c.members))).collect();
        egui::ScrollArea::vertical().id_salt("cl-list").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut rows: Vec<Rect> = Vec::with_capacity(len);
            for (i, c) in self.cues.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                rows.push(rect);
                let row = ui.interact(rect, ui.make_persistent_id(("cl-row", i)), Sense::click_and_drag());
                let grip_r = Rect::from_min_max(rect.min, pos2(rect.left() + 38.0, rect.bottom()));
                let grip = ui
                    .interact(grip_r, ui.make_persistent_id(("cl-grip", i)), Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text(tr("Glisser pour déplacer ce cue", "Drag to move this cue"));
                let grip_hovered = grip.hovered();
                let resp = row.union(grip);
                let lack = lacks.get(i).cloned().flatten();
                let tip = [lack.as_deref().unwrap_or(""), c.comment.trim()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join("\n\n");
                let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
                let p = ui.painter_at(rect);
                if grp.get(i).copied().unwrap_or(false) {
                    p.rect_filled(Rect::from_min_max(rect.min, pos2(rect.left() + 3.0, rect.bottom())), CornerRadius::ZERO, ACCENT);
                }
                let is_standby = i == standby;
                let is_running = running == Some(i);
                if is_standby {
                    p.rect_filled(rect, CornerRadius::same(3), ACCENT.gamma_multiply(0.18));
                    p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), CornerRadius::same(1), ACCENT);
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(3), PANEL_HI);
                }
                // Cue incomplet : fond rouge discret, triangle d'alerte et nom en rouge.
                if lack.is_some() {
                    p.rect_filled(rect, CornerRadius::same(3), STOP.gamma_multiply(0.16));
                }
                let (a, b) = cue_span(c, s.duration);
                // Avancement du cue qui passe : fond teinté derrière le nom, barre et tête de lecture
                // par-dessus (après le nom, plus bas).
                let progress = (is_running && b > a).then(|| ((s.time - a) / (b - a)).clamp(0.0, 1.0) as f32);
                if let Some(frac) = progress {
                    cue_progress_back(&p, rect, frac);
                }
                let col = if is_running { GO } else if lack.is_some() { STOP } else if is_standby { ACCENT } else { TEXT };
                if grip_hovered && !is_standby {
                    for dx in [10.0, 14.0] {
                        for dy in [-4.0, 0.0, 4.0] {
                            p.circle_filled(pos2(rect.left() + dx, rect.center().y + dy), 1.3, TEXT);
                        }
                    }
                } else if is_standby {
                    p.text(pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, "▶", FontId::proportional(11.0), ACCENT);
                }
                p.text(pos2(rect.left() + 34.0, rect.center().y), Align2::RIGHT_CENTER, if c.number.is_empty() { format!("{}", i + 1) } else { c.number.clone() }, FontId::monospace(12.0), TEXT_DIM);
                let follow_r = Rect::from_center_size(pos2(rect.left() + 47.0, rect.center().y), vec2(18.0, 18.0));
                let fresp = ui.interact(follow_r, ui.make_persistent_id(("cl-follow", i)), Sense::click());
                let chained = fol[i] == CueFollow::Continue;
                follow_icon(&p, follow_r, chained, fresp.hovered());
                let tip = if chained {
                    tr("Enchaîner : à la fin, le cue suivant part tout seul (clic : arrêter)", "Chain: at the end, the next cue starts by itself (click: stop)")
                } else {
                    tr("Arrêter : à la fin, on attend le prochain GO (clic : enchaîner)", "Stop: at the end, wait for the next GO (click: chain)")
                };
                if fresp.on_hover_text(tip).clicked() {
                    action = Some((i, CueAction::Follow(if chained { CueFollow::Stop } else { CueFollow::Continue })));
                }

                // À droite : temps restant s'il passe, transition, boucle.
                let mut right = rect.right() - 4.0;
                let lr = Rect::from_center_size(pos2(right - 10.0, rect.center().y), vec2(20.0, 16.0));
                let lresp = ui.interact(lr, ui.make_persistent_id(("cl-loop", i)), Sense::click());
                let lc = if c.clip.sound.looping { ACCENT } else if lresp.hovered() || resp.hovered() { TEXT_DIM } else { BORDER };
                loop_icon(&p, Rect::from_center_size(lr.center(), vec2(16.0, 9.0)), lc);
                if lresp.on_hover_text(if c.clip.sound.looping { tr("En boucle (clic : une seule fois)", "Looping (click: play once)") } else { tr("Lire ce cue en boucle", "Loop this cue") }).clicked() {
                    action = Some((i, CueAction::Loop(!c.clip.sound.looping)));
                }
                right = lr.left() - 6.0;
                if c.transition.kind != TransitionKind::Cut {
                    let txt = c.transition.short_label();
                    let g = p.layout_no_wrap(txt, FontId::proportional(11.0), TEXT_DIM);
                    p.galley(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g.clone(), TEXT_DIM);
                    right -= g.size().x + 8.0;
                }
                // CueStar Extended : repères de groupe, de cue de contrôle et d'actions.
                {
                    use crate::ext::action::ActionKind;
                    let mut tags: Vec<String> = Vec::new();
                    if let Some((mode, n)) = modes[i] {
                        let m = match mode {
                            crate::project::GroupMode::Simultaneous => "en même temps",
                            crate::project::GroupMode::Sequence => "en séquence",
                        };
                        tags.push(format!("📁 groupe · {m} · {n} cue{}", if n > 1 { "s" } else { "" }));
                    } else if c.follow == CueFollow::WithNext {
                        tags.push("⛓ avec le suivant".into());
                    }
                    if c.prewait > 0.0 {
                        tags.push(format!("attente {:.1} s", c.prewait));
                    }
                    if c.control {
                        tags.push("contrôle".into());
                    }
                    if c.actions.iter().any(|a| matches!(a.kind, ActionKind::Dmx { .. } | ActionKind::DmxColor { .. } | ActionKind::DmxBlackout { .. })) {
                        tags.push("DMX".into());
                    }
                    if c.actions.iter().any(|a| matches!(a.kind, ActionKind::Layer { .. } | ActionKind::Timer { .. })) {
                        tags.push("couche/timer".into());
                    }
                    if !tags.is_empty() {
                        let g = p.layout_no_wrap(tags.join(" · "), FontId::proportional(11.0), ACCENT);
                        p.galley(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g.clone(), ACCENT);
                        right -= g.size().x + 8.0;
                    }
                }
                if let (Some((f, nearly)), Some(hz)) = (odd_fps.get(i).copied().flatten(), hz) {
                    let txt = trf!("{} i/s", "{} fps", fmt_fps(f));
                    let col = if nearly { TEXT_DIM } else { METER_MID };
                    let g = p.layout_no_wrap(txt, FontId::proportional(11.0), col);
                    let r = Rect::from_min_size(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g.size());
                    p.galley(r.min, g, col);
                    let tip = if nearly {
                        let k = (hz / f).max(f / hz);
                        let pct = ((k / k.round()) - 1.0).abs() * 100.0;
                        trf!(
                            "Ce média est à {} i/s : presque un multiple de l'écran de sortie ({hz:.2} Hz). En synchro Automatique, \
                             « Mélange d'images » ou « Sur l'écran », CueStar ajuste sa vitesse de {pct:.2} % pour que chaque image \
                             tombe juste (jusqu'à la 1440p). En synchro « Sur le son », une image est doublée de temps en temps.",
                            "This media runs at {} fps: nearly a multiple of the output screen ({hz:.2} Hz). With Automatic, \
                             “Frame blending” or “On the screen” sync, CueStar adjusts its speed by {pct:.2} % so that every frame \
                             lands exactly (up to 1440p). With “On the sound” sync, a frame is repeated now and then.",
                            fmt_fps(f)
                        )
                    } else {
                        trf!(
                            "Ce média est à {} i/s : pas un multiple de l'écran de sortie ({hz:.2} Hz). Le mouvement peut saccader ; \
                             régler « FPS de sortie » (Préférences) sur une valeur qui tombe juste, ou garder la synchro « Mélange d'images ».",
                            "This media runs at {} fps: not a multiple of the output screen ({hz:.2} Hz). Motion may judder; \
                             set “Output FPS” (Preferences) to a value that matches, or keep the “Frame blending” sync.",
                            fmt_fps(f)
                        )
                    };
                    ui.interact(r, ui.make_persistent_id(("cl-fps", i)), Sense::hover()).on_hover_text(tip);
                    right = r.left() - 8.0;
                }
                if is_running && b > a {
                    let g = p.layout_no_wrap(format!("-{}", super::timefmt::fmt((b - s.time.max(a)).max(0.0), s.video_fps)), FontId::monospace(11.0), GO);
                    p.galley(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g.clone(), GO);
                    right -= g.size().x + 8.0;
                }
                let mut name_left = rect.left() + 62.0;
                if lack.is_some() {
                    let r = Rect::from_center_size(pos2(name_left + 7.0, rect.center().y), vec2(14.0, 13.0));
                    star_ui::icons::paint(&p, r, star_ui::icons::Icon::Warning, STOP);
                    name_left += 19.0;
                }
                let name_r = Rect::from_min_max(pos2(name_left, rect.top() + 2.0), pos2(right, rect.bottom() - 2.0));
                // Cue édité (rotation, points, fondus, volume, EQ) : repère après le nom.
                let indent = if member[i] { "      ↳ " } else { "" };
                let name = if c.text.is_some() { format!("{indent}Aa  {}", c.name) } else if c.path.is_none() { format!("{indent}■ {}", c.name) } else if c.clip.is_plain() { format!("{indent}{}", c.name) } else { format!("{indent}{}  ✎", c.name) };
                let mut job = egui::text::LayoutJob::simple_singleline(name, FontId::proportional(13.5), col);
                // Commentaire après le nom, en plus discret (le texte entier en infobulle).
                if let Some(first) = c.comment.lines().map(str::trim).find(|l| !l.is_empty()) {
                    job.append(&format!("   {first}"), 0.0, egui::TextFormat { font_id: FontId::proportional(12.0), color: TEXT_DIM, italics: true, ..Default::default() });
                }
                job.wrap = egui::text::TextWrapping::truncate_at_width(name_r.width().max(10.0));
                let g = p.layout_job(job);
                p.galley(pos2(name_r.left(), rect.center().y - g.size().y / 2.0), g, col);
                if let Some(frac) = progress {
                    cue_progress_front(&p, rect, frac);
                }

                if resp.double_clicked() {
                    action = Some((i, CueAction::Go));
                } else if resp.clicked() {
                    action = Some((i, CueAction::Standby));
                }
                // Mode Show : ni glisser, ni renommer, ni retirer ; les réglages seulement pour
                // un cue Texte (son texte reste modifiable).
                let locked = star_core::show::is_on();
                if !locked {
                    resp.dnd_set_drag_payload(CuePayload { index: i, name: c.name.clone() });
                }
                resp.context_menu(|ui| {
                    if ui.button(tr("Lancer maintenant", "Play now")).clicked() {
                        action = Some((i, CueAction::Play));
                        ui.close();
                    }
                    if !locked && ui.button(tr("Renommer…", "Rename…")).clicked() {
                        action = Some((i, CueAction::Rename));
                        ui.close();
                    }
                    if (!locked || c.text.is_some()) && ui.button(tr("Réglages…", "Settings…")).clicked() {
                        action = Some((i, CueAction::Edit));
                        ui.close();
                    }
                    if c.path.is_some() && c.text.is_none() && ui.button(tr("Informations sur le fichier…", "File information…")).clicked() {
                        action = Some((i, CueAction::Info));
                        ui.close();
                    }
                    if !locked && ui.button(tr("Retirer de la conduite", "Remove from the cuelist")).clicked() {
                        action = Some((i, CueAction::Remove));
                        ui.close();
                    }
                });
            }
            let rest = ui.available_rect_before_wrap();
            let rest = Rect::from_min_size(rest.min, vec2(rest.width(), rest.height().max(ROW_H)));
            ui.allocate_rect(rest, Sense::hover());

            // Point de dépôt d'après la position du pointeur parmi les lignes.
            let view = ui.clip_rect();
            if egui::DragAndDrop::has_payload_of_type::<CuePayload>(ui.ctx()) {
                if let Some(pt) = ui.ctx().pointer_latest_pos().filter(|p| view.contains(*p)) {
                    let at = rows.iter().filter(|r| r.center().y < pt.y).count();
                    // Milieu d'une ligne d'un groupe : le cue est ajouté à la fin de ce groupe.
                    let join = rows
                        .iter()
                        .position(|r| r.contains(pt) && (pt.y - r.center().y).abs() < r.height() * 0.25)
                        .filter(|k| grp.get(*k).copied().unwrap_or(false));
                    if let Some(k) = join {
                        ui.painter().rect_stroke(rows[k], CornerRadius::same(3), Stroke::new(2.0, EDIT), egui::StrokeKind::Inside);
                    } else {
                        let y = match (rows.get(at), rows.last()) {
                            (Some(r), _) => r.top() - 0.5,
                            (None, Some(r)) => r.bottom() + 0.5,
                            (None, None) => rest.top(),
                        };
                        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(2.0, EDIT));
                    }
                    if ui.input(|i| i.pointer.any_released()) {
                        if let Some(pl) = egui::DragAndDrop::take_payload::<CuePayload>(ui.ctx()) {
                            moved = Some((pl.index, at, join));
                        }
                    }
                }
                // Étiquette du cue glissé.
                if let (Some(pl), Some(p)) = (egui::DragAndDrop::payload::<CuePayload>(ui.ctx()), ui.ctx().pointer_interact_pos()) {
                    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("cl-drag")));
                    let g = painter.layout_no_wrap(format!("{}  {}", pl.index + 1, pl.name), FontId::proportional(13.0), Color32::WHITE);
                    let r = Rect::from_min_size(p + vec2(12.0, 8.0), g.size() + vec2(12.0, 6.0));
                    painter.rect_filled(r, CornerRadius::same(4), EDIT.gamma_multiply(0.9));
                    painter.galley(r.min + vec2(6.0, 3.0), g, Color32::WHITE);
                }
            }
            // Le cue en attente reste visible.
            let seen_id = ui.make_persistent_id("cl-standby-seen");
            if ui.data(|d| d.get_temp::<usize>(seen_id)) != Some(standby) {
                if let Some(r) = rows.get(standby) {
                    ui.scroll_to_rect(r.expand2(vec2(0.0, ROW_H)), None);
                }
                ui.data_mut(|d| d.insert_temp(seen_id, standby));
            }
            if len == 0 {
                ui.painter().text(rest.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, tr("Glissez ici des fichiers ou des dossiers.", "Drop files or folders here."), FontId::proportional(13.0), TEXT_DIM);
            }
        });

        // Mode Show : seules les actions de lecture passent (et l'éditeur d'un cue Texte).
        let locked = star_core::show::is_on();
        let action = action.filter(|(i, a)| {
            !locked
                || matches!(
                    a,
                    CueAction::Standby | CueAction::Play | CueAction::Info | CueAction::Go
                )
                || (matches!(a, CueAction::Edit)
                    && self.cues.get(*i).is_some_and(|c| c.text.is_some()))
        });
        if let Some((from, to, join)) = moved.filter(|_| !locked) {
            self.move_cue(from, to, join);
        }
        match action {
            Some((i, CueAction::Standby)) => self.standby = i,
            Some((i, CueAction::Play)) => self.pending_play = Some(i),
            // Le cue en cours de lecture : confirmation d'abord.
            Some((i, CueAction::Remove)) if running == Some(i) => self.confirm_remove = Some(i),
            Some((i, CueAction::Remove)) => self.remove_cue(i),
            Some((i, CueAction::Follow(f))) => self.cues[i].follow = f,
            Some((i, CueAction::Loop(l))) => {
                self.cues[i].clip.sound.looping = l;
                self.clip_changed = Some(i);
            }
            Some((i, CueAction::Edit)) => {
                self.raise_editor = self.editor.is_some();
                self.editor = Some(i);
            }
            Some((i, CueAction::Rename)) => {
                self.renaming = Some((i, self.cues[i].name.clone(), true))
            }
            Some((i, CueAction::Info)) => {
                if let Some(p) = self.cues[i].path.clone() {
                    super::file_info::open_once(&mut self.infos, &p);
                }
            }
            Some((i, CueAction::Go)) => {
                self.standby = i;
                self.pending_go = true;
            }
            None => {}
        }
    }
}

/// Le fichier que lit le cue : pour un cue Texte, son image de fond (l'image du texte est
/// refaite par CueStar, elle ne manque jamais).
fn cue_media(c: &crate::project::CueData) -> Option<&std::path::Path> {
    match &c.text {
        Some(t) => t.background.as_deref(),
        None => c.path.as_deref(),
    }
}

impl Cuelist {
    /// Le cue `k` est un en-tête de groupe ou en est membre.
    pub(crate) fn in_group(&self, k: usize) -> bool {
        self.cues.get(k).is_some_and(|c| c.group.is_some()) || self.group_of(k).is_some()
    }

    /// Déplace le cue `from` devant la position `to` (comptée avant le retrait). Un en-tête de
    /// groupe emmène ses membres. Un cue posé entre l'en-tête et le dernier membre entre dans le
    /// groupe ; `join` (milieu d'une ligne du groupe) l'ajoute à la fin de ce groupe. Sorti d'un
    /// groupe, il le quitte.
    pub(crate) fn move_cue(&mut self, from: usize, to: usize, join: Option<usize>) {
        let n = self.cues.len();
        if from >= n {
            return;
        }
        let is_header = self.cues[from].group.is_some();
        let size = if is_header { 1 + (self.cues[from].members as usize).min(n - from - 1) } else { 1 };
        let old_header = if is_header { None } else { self.group_of(from) };
        let end_of = |l: &Cuelist, h: usize| h + 1 + (l.cues[h].members as usize).min(l.cues.len() - h - 1);
        let mut target: Option<usize> = None;
        let mut at = to.min(n);
        if let Some(k) = join.filter(|k| *k < n && !(from..from + size).contains(k)) {
            let h = if self.cues[k].group.is_some() { Some(k) } else { self.group_of(k) };
            if let Some(h) = h {
                if !is_header {
                    target = Some(h);
                }
                at = end_of(self, h);
            }
        } else {
            // Lâché à l'intérieur d'un groupe : entre dans le groupe (un en-tête, lui, va après).
            for h in 0..n {
                if self.cues[h].group.is_some() && !(from..from + size).contains(&h) {
                    let end = end_of(self, h);
                    if h < at && at < end {
                        if is_header {
                            at = end;
                        } else {
                            target = Some(h);
                        }
                    }
                }
            }
        }
        // Nombre de membres de chaque groupe touché.
        if let Some(h) = old_header {
            self.cues[h].members = self.cues[h].members.saturating_sub(1);
        }
        if let Some(h) = target {
            self.cues[h].members += 1;
        }
        // Nouvel ordre : le bloc sort, puis revient devant `at`.
        let block: Vec<usize> = (from..from + size).collect();
        let before = block.iter().filter(|b| **b < at).count();
        let mut order: Vec<usize> = (0..n).filter(|k| !block.contains(k)).collect();
        order.insert(at - before, 0);
        order.splice(at - before..at - before + 1, block.iter().copied());
        let mut newpos = vec![0usize; n];
        for (p, old) in order.iter().enumerate() {
            newpos[*old] = p;
        }
        let mut slots: Vec<Option<crate::project::CueData>> = std::mem::take(&mut self.cues).into_iter().map(Some).collect();
        self.cues = order.iter().filter_map(|o| slots[*o].take()).collect();
        let fix = |k: usize| if k < n { newpos[k] } else { k };
        self.standby = fix(self.standby).min(self.cues.len());
        self.running = self.running.map(fix);
        self.before_go = self.before_go.map(|(k, e)| (fix(k), e));
        self.editor = self.editor.map(fix);
        self.delayed.clear();
    }
}

impl Cuelist {
    /// Numéro affiché du cue `i` : celui qu'on lui a donné, sinon sa position.
    pub(crate) fn cue_number(&self, i: usize) -> String {
        match self.cues.get(i) {
            Some(c) if !c.number.is_empty() => c.number.clone(),
            _ => (i + 1).to_string(),
        }
    }
}
