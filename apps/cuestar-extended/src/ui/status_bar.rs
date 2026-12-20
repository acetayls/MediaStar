//! Interface CueStar : barre d'état et journal de ses messages.

use egui::RichText;
use star_core::i18n::tr;
use star_ui::theme::*;

use super::CueStarApp;

impl CueStarApp {
    /// Inscrit au journal chaque nouveau message de la barre d'état : coupée faute de place,
    /// elle ne montre pas tout, et le message suivant l'efface.
    pub(super) fn log_messages(&mut self) {
        if self.status.is_some() && self.status != self.logged.0 {
            self.logged.0 = self.status.clone();
            let msg = self.status.as_deref().unwrap_or_default();
            // Les messages d'échec de la barre d'état passent en alerte.
            let low = msg.to_lowercase();
            if [
                "impossible",
                "introuvable",
                "indisponible",
                "erreur",
                "échec",
                "cannot",
                "not found",
                "unavailable",
                "error",
                "failed",
            ]
            .iter()
            .any(|w| low.contains(w))
            {
                star_core::log::warn(msg);
            } else {
                star_core::log::write(msg);
            }
        }
        let err = &self.out.state.last_error;
        if err.is_some() && *err != self.logged.1 {
            self.logged.1 = err.clone();
            star_core::log::warn(&format!("Sortie : {}", err.as_deref().unwrap_or_default()));
        }
    }

    /// Barre d'état, du plus utile au moins utile : quand la fenêtre est étroite, la fin est
    /// coupée (texte complet au survol, messages repris dans l'onglet Log) au lieu de se chevaucher.
    pub(super) fn status_bar(&mut self, ui: &mut egui::Ui) {
        let s = &self.out.state;
        let mut reset = false;
        // Détails techniques selon les niveaux cochés dans l'onglet Log : Info ajoute images
        // perdues, cadences et charge ; Debug ajoute décodage, mpv et délai du GO. Les alertes
        // (erreurs, images perdues, libmpv absent) restent toujours visibles.
        let [debug, info, ..] = self.prefs.log_levels;
        let info = info || debug;
        let mut sep = false;
        if info || s.dropped > 0 || s.delayed > 0 {
            sep = true;
            let col = if s.dropped > 0 { METER_HIGH } else { TEXT_DIM };
            let (media_dropped, media_delayed) = (s.media_dropped, s.media_delayed);
            let resp = ui
                .add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} {}  {} {}",
                            tr("Images perdues :", "Dropped frames:"),
                            s.dropped,
                            tr("retardées :", "delayed:"),
                            s.delayed
                        ))
                        .color(col),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_text(format!(
                    "{}\n{} {media_dropped}, {} {media_delayed}\n{}",
                    tr(
                        "Depuis la dernière remise à zéro, tous médias confondus.",
                        "Since the last reset, all media."
                    ),
                    tr("Média en cours : perdues", "Current media: dropped"),
                    tr("retardées", "delayed"),
                    tr("Clic droit : remettre à zéro.", "Right-click: reset.")
                ));
            resp.context_menu(|ui| {
                if ui.button(tr("Remettre à zéro", "Reset")).clicked() {
                    reset = true;
                    ui.close();
                }
            });
            if (s.dropped > 0 || s.delayed > 0)
                && ui
                    .small_button("↺")
                    .on_hover_text(tr("Remettre le compteur à zéro", "Reset the counter"))
                    .clicked()
            {
                reset = true;
            }
        }
        if info {
            if sep {
                ui.separator();
            }
            sep = true;
            // Deux chiffres distincts : la cadence du média (fixée par le fichier) et la fréquence de
            // la sortie (réglée par « FPS de sortie »). Seule la seconde suit le réglage.
            let fps = if s.current.is_some() && s.video_fps > 0.0 {
                trf!("Média {:.2} i/s", "Media {:.2} fps", s.video_fps)
            } else {
                tr("Média —", "Media —").into()
            };
            ui.label(RichText::new(fps).color(TEXT_DIM)).on_hover_text(tr("Images par seconde du média affiché : celles du fichier, le réglage « FPS de sortie » ne les change pas", "Frames per second of the media shown: those of the file, the “Output FPS” setting does not change them"));
            let out_hz = s
                .monitor
                .as_ref()
                .map(|m| m.refresh_hz)
                .filter(|hz| *hz > 0.0)
                .or((s.display_fps > 0.0).then_some(s.display_fps));
            if let Some(hz) = out_hz {
                let asked = self.prefs.fps.filter(|f| s.ready && (f - hz).abs() >= 0.5);
                let (txt, col, tip) = match asked {
                    // Multiple proposé par l'écran (25 i/s → 50 Hz) : normal, mais on le dit.
                    Some(f) if (hz / f - (hz / f).round()).abs() < 0.02 => (
                        trf!("Sortie {hz:.2} Hz (demandé {f:.0})", "Output {hz:.2} Hz (requested {f:.0})"),
                        TEXT_DIM,
                        trf!("L'écran ne propose pas {f:.0} Hz : il est passé sur {hz:.0} Hz, un multiple (chaque image est montrée {:.0} fois)", "The screen does not offer {f:.0} Hz: it switched to {hz:.0} Hz, a multiple (each frame is shown {:.0} times)", hz / f),
                    ),
                    Some(f) => (trf!("Sortie {hz:.2} Hz (demandé {f:.0})", "Output {hz:.2} Hz (requested {f:.0})"), METER_MID, trf!("Le passage à {f:.0} Hz n'a pas pu se faire (voir le journal). Sous Wayland, la fréquence se règle dans le système.", "Switching to {f:.0} Hz failed (see the log). Under Wayland, the refresh rate is set in the system.")),
                    None => (trf!("Sortie {hz:.2} Hz", "Output {hz:.2} Hz"), TEXT_DIM, tr("Fréquence de l'écran de sortie (Préférences > FPS de sortie, puis Appliquer)", "Output screen refresh rate (Preferences > Output FPS, then Apply)").to_string()),
                };
                ui.label(RichText::new(txt).color(col)).on_hover_text(tip);
            }
            let load = self.load.lock().map(|l| *l).unwrap_or_default();
            let pct = |v: Option<f32>| v.map(|v| format!("{v:.0} %")).unwrap_or_else(|| "—".into());
            let heat = |v: Option<f32>| match v {
                Some(v) if v >= 90.0 => METER_HIGH,
                Some(v) if v >= 70.0 => METER_MID,
                _ => TEXT_DIM,
            };
            ui.separator();
            ui.label(RichText::new(format!("CPU {}", pct(load.cpu))).color(heat(load.cpu)))
                .on_hover_text(tr("Charge processeur de la machine", "Machine CPU load"));
            ui.separator();
            ui.label(RichText::new(format!("GPU {}", pct(load.gpu))).color(heat(load.gpu)))
                .on_hover_text(tr(
                    "Charge 3D de la carte graphique la plus sollicitée",
                    "3D load of the busiest graphics card",
                ));
        }
        if let (true, Some(ms)) = (debug, s.go_latency_ms) {
            if sep {
                ui.separator();
            }
            sep = true;
            ui.label(
                RichText::new(format!(
                    "{} {ms:.0} ms",
                    tr("GO → image :", "GO → picture:")
                ))
                .color(TEXT_DIM),
            )
            .on_hover_text(tr(
                "Temps entre le dernier GO et sa première image sur l'écran de sortie.",
                "Time from the last GO to its first picture on the output screen.",
            ));
        }
        if let Some(e) = &s.last_error {
            if sep {
                ui.separator();
            }
            sep = true;
            ui.label(RichText::new(e).color(STOP)).on_hover_text(e);
        }
        if let Some(m) = &self.status {
            if sep {
                ui.separator();
            }
            sep = true;
            ui.label(RichText::new(m).color(TEXT_DIM)).on_hover_text(m);
        }
        if debug {
            if sep {
                ui.separator();
            }
            let dec = if s.hwdec.is_empty() || s.hwdec == "no" {
                "CPU".to_string()
            } else {
                format!("GPU ({})", s.hwdec)
            };
            ui.label(RichText::new(trf!("Décodage : {dec}", "Decoding: {dec}")).color(TEXT_DIM));
        }
        match (&s.mpv, &s.mpv_missing) {
            (Some(v), _) if debug => {
                ui.separator();
                ui.label(RichText::new(v).color(TEXT_DIM)).on_hover_text(v);
            }
            (None, Some(d)) => {
                if sep {
                    ui.separator();
                }
                ui.label(RichText::new(tr("libmpv absent : la sortie affiche la mire, la lecture est indisponible", "libmpv missing: the output shows the test pattern, playback is unavailable")).color(METER_MID)).on_hover_text(d);
            }
            _ => {}
        }
        if reset {
            self.out.reset_drops();
        }
    }
}
