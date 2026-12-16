//! Moteur de sortie : fenêtre de sortie, plein écran, lecteurs mpv, démarrage, préchauffage.

use super::mpv::Mpv;
use crate::protocol::Event;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
use std::num::NonZeroU32;
use std::sync::Arc;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
#[cfg(not(target_os = "macos"))]
use winit::window::Fullscreen;
use winit::window::Window;

#[cfg(windows)]
use super::screen_d3d11;
#[cfg(not(windows))]
use super::screen_gl;
use super::{
    apply_clip, describe, emit, mpv_wakeup, shader_cache, Before, Out, OutputApp, PendingLoad,
    Wake, P_DELAYED, P_DFPS, P_DROPS, P_DURATION, P_EOF, P_HWDEC, P_PAUSE, P_TIME, P_VFPS, SILENCE,
};
use super::{embed, mpv, on_top, pattern, refresh, screen};

impl OutputApp {
    pub(super) fn open_window(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let primary = el.primary_monitor();
        let monitors: Vec<MonitorHandle> = el.available_monitors().collect();
        let chosen = self
            .prefs
            .screen
            .as_ref()
            .and_then(|name| {
                monitors
                    .iter()
                    .find(|m| m.name().as_ref() == Some(name))
                    .cloned()
            })
            .or_else(|| {
                monitors
                    .iter()
                    .find(|m| Some(*m) != primary.as_ref())
                    .cloned()
            })
            .or_else(|| primary.clone())
            .or_else(|| monitors.first().cloned());
        let single = monitors.len() <= 1;
        let fullscreen = !(single && self.prefs.windowed_if_single);

        let mut attrs = Window::default_attributes().with_title("CueStar — Sortie");
        // Premier plan imposé seulement s'il reste un écran pour la régie.
        let on_top = fullscreen && !single;
        if on_top {
            attrs = on_top::attributes(attrs);
        }
        if fullscreen {
            // macOS : plein écran fait à la main après la création (voir `on_top::mac_cover`).
            #[cfg(target_os = "macos")]
            {
                attrs = attrs.with_decorations(false);
            }
            #[cfg(not(target_os = "macos"))]
            {
                attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(chosen.clone())));
            }
        } else {
            attrs = attrs.with_inner_size(winit::dpi::LogicalSize::new(960.0, 540.0));
        }
        let window = Arc::new(
            el.create_window(attrs)
                .map_err(|e| format!("fenêtre de sortie : {e}"))?,
        );
        if fullscreen {
            #[cfg(target_os = "macos")]
            on_top::mac_cover(&window, chosen.as_ref(), true);
            on_top::bare(&window, true);
        }
        if on_top {
            on_top::install(&window);
        } else if fullscreen {
            window.set_cursor_visible(false);
        }
        self.fullscreen = fullscreen;
        self.single = single;
        self.on_top_installed = on_top;
        self.screen = chosen.clone();
        self.window = Some(window.clone());
        self.refresh_hz = chosen
            .as_ref()
            .and_then(|m| m.refresh_rate_millihertz())
            .map(|r| r as f64 / 1000.0)
            .unwrap_or(60.0);
        self.device = chosen.as_ref().and_then(refresh::device_id);
        self.modes = self
            .device
            .as_deref()
            .map(refresh::modes)
            .unwrap_or_default();
        // Diagnostic : la fréquence qui sert au calage des images (60 si l'écran n'en annonce pas).
        star_core::log::write(&format!(
            "Écran de sortie : {} · annoncé {} · utilisé {:.3} Hz · modes {:?}",
            chosen
                .as_ref()
                .and_then(|m| m.name())
                .unwrap_or_else(|| "?".into()),
            chosen
                .as_ref()
                .and_then(|m| m.refresh_rate_millihertz())
                .map(|r| format!("{:.3} Hz", r as f64 / 1000.0))
                .unwrap_or_else(|| "aucune fréquence".into()),
            self.refresh_hz,
            self.modes
        ));
        self.force_refresh();

        let mpv_version = match self.start_output(&window, chosen.as_ref()) {
            Ok(v) => Some(v),
            Err(e) => {
                emit(&Event::MpvMissing { detail: e });
                self.pattern_on = true;
                let ctx = softbuffer::Context::new(window.clone()).map_err(|e| e.to_string())?;
                self.surface = Some(
                    softbuffer::Surface::new(&ctx, window.clone()).map_err(|e| e.to_string())?,
                );
                None
            }
        };
        let mut monitor = chosen.map(|m| describe(&m, &primary)).unwrap_or_default();
        // Fréquence réelle après le changement demandé (FPS de sortie), pas celle d'avant.
        if self.refresh_hz > 0.0 {
            monitor.refresh_hz = self.refresh_hz;
        }
        emit(&Event::Ready {
            mpv: mpv_version,
            monitor,
            fullscreen,
            monitors: monitors.iter().map(|m| describe(m, &primary)).collect(),
        });
        self.emit_audio_devices();
        window.request_redraw();
        Ok(())
    }

    /// Plein écran sur l'écran choisi, ou fenêtre normale : la lecture continue telle quelle.
    pub(super) fn set_fullscreen(&mut self, on: bool) {
        let Some(window) = self.window.clone() else {
            return;
        };
        if on == self.fullscreen {
            return;
        }
        self.fullscreen = on;
        if on {
            #[cfg(target_os = "macos")]
            on_top::mac_cover(&window, self.screen.as_ref(), true);
            #[cfg(not(target_os = "macos"))]
            window.set_fullscreen(Some(Fullscreen::Borderless(self.screen.clone())));
            on_top::bare(&window, true);
            if self.single {
                window.set_cursor_visible(false);
            } else if self.on_top_installed {
                on_top::set_enabled(&window, true);
            } else {
                window.set_window_level(winit::window::WindowLevel::AlwaysOnTop);
                on_top::install(&window);
                self.on_top_installed = true;
            }
        } else {
            if self.on_top_installed {
                on_top::set_enabled(&window, false);
            }
            #[cfg(target_os = "macos")]
            on_top::mac_cover(&window, None, false);
            #[cfg(not(target_os = "macos"))]
            window.set_fullscreen(None);
            on_top::bare(&window, false);
            window.set_cursor_visible(true);
            let _ = window.request_inner_size(winit::dpi::LogicalSize::new(960.0, 540.0));
            window.focus_window();
        }
        emit(&Event::Fullscreen { on });
        window.request_redraw();
    }

    /// Crée un lecteur mpv avec les réglages communs (pas encore initialisé).
    fn new_deck(&self, composite: bool) -> Result<Mpv, String> {
        let m = Mpv::create()?;
        let p = &self.prefs;
        let hwdec = if composite {
            // Décodeurs qui livrent directement au moteur graphique, sans copie.
            match p.decode {
                crate::prefs::Decode::Auto => "auto-safe",
                crate::prefs::Decode::Cpu => "no",
                crate::prefs::Decode::Gpu => {
                    if cfg!(windows) {
                        "d3d11va"
                    } else if cfg!(target_os = "macos") {
                        "videotoolbox"
                    } else {
                        "vaapi,nvdec"
                    }
                }
            }
        } else {
            p.decode.mpv_hwdec()
        };
        m.set_option("hwdec", hwdec)?;
        if let Some(dev) = &p.audio_device {
            let _ = m.set_option("audio-device", dev);
        }
        let _ = m.set_option("volume", &format!("{:.1}", p.volume.clamp(0.0, 100.0)));
        let _ = m.set_option("audio-delay", &format!("{:.4}", p.audio_delay_ms / 1000.0));
        // Réglages « régie » : pas d'interface mpv, pas de clavier.
        for (k, v) in [
            ("terminal", "no"),
            // Rien d'autre que le média demandé : ni scripts, ni configuration, ni youtube-dl.
            ("config", "no"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            // Scripts intégrés à mpv (un fil Lua chacun, par lecteur) : aucun ne sert ici.
            // Une option que ce mpv ne connaît pas est simplement refusée.
            ("load-stats-overlay", "no"),
            ("load-console", "no"),
            ("load-select", "no"),
            ("load-positioning", "no"),
            ("load-commands", "no"),
            ("load-context-menu", "no"),
            ("load-auto-profiles", "no"),
            ("load-osd-console", "no"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("input-cursor", "no"),
            ("image-display-duration", "inf"),
            ("audio-display", "no"),
            ("hr-seek", "yes"),
            ("stop-screensaver", "yes"),
            ("background-color", "#000000"),
            // Les vidéos de téléphone (H.264 « Baseline ») passent aussi par le GPU.
            ("vd-lavc-check-hw-profile", "no"),
            ("video-sync", "audio"),
            // Format de sortie son fixe : le son ouvert sert à tous les médias, sans réouverture.
            ("audio-samplerate", "48000"),
            ("audio-channels", "stereo"),
        ] {
            let _ = m.set_option(k, v);
        }
        // CUESTAR_MPV_LOG=<dossier> : journal détaillé de chaque lecteur (diagnostic).
        if let Some(dir) = std::env::var_os("CUESTAR_MPV_LOG") {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let _ = m.set_option(
                "log-file",
                &std::path::Path::new(&dir)
                    .join(format!("mpv-{n}.log"))
                    .to_string_lossy(),
            );
        }
        // CUESTAR_MPV_OPTS="nom=valeur,…" : options mpv en plus, pour les essais au banc (tools/bench-sortie).
        if let Ok(opts) = std::env::var("CUESTAR_MPV_OPTS") {
            for kv in opts.split(',').filter(|s| !s.is_empty()) {
                if let Some((k, v)) = kv.split_once('=') {
                    let _ = m.set_option(k.trim(), v.trim());
                }
            }
        }
        if let Some(dir) = shader_cache() {
            let _ = m.set_option("gpu-shader-cache-dir", &dir);
        }
        if p.light {
            let _ = m.set_option("profile", "fast");
        }
        if composite {
            m.set_option("vo", "libmpv")?;
            // mpv ne voit pas l'écran : on lui donne sa fréquence (calage des images).
            // L'option s'appelait `override-display-fps` avant mpv 0.37.
            let hz = format!("{:.3}", self.refresh_hz);
            if m.set_option("display-fps-override", &hz).is_err() {
                let _ = m.set_option("override-display-fps", &hz);
            }
        }
        Ok(m)
    }

    /// Branche les observations et le réveil d'un lecteur initialisé.
    fn watch(&mut self, m: &Mpv, deck: usize) {
        let base = deck as u64 * 100;
        m.observe(base + P_TIME, "time-pos", mpv::FORMAT_DOUBLE);
        m.observe(base + P_DURATION, "duration", mpv::FORMAT_DOUBLE);
        m.observe(base + P_PAUSE, "pause", mpv::FORMAT_FLAG);
        m.observe(base + P_HWDEC, "hwdec-current", mpv::FORMAT_STRING);
        m.observe(base + P_DROPS, "frame-drop-count", mpv::FORMAT_INT64);
        m.observe(
            base + P_DELAYED,
            "vo-delayed-frame-count",
            mpv::FORMAT_INT64,
        );
        m.observe(base + P_VFPS, "estimated-vf-fps", mpv::FORMAT_DOUBLE);
        m.observe(base + P_DFPS, "display-fps", mpv::FORMAT_DOUBLE);
        m.observe(base + P_EOF, "eof-reached", mpv::FORMAT_FLAG);
        let w = Box::new(Wake {
            proxy: self.proxy.clone(),
            deck,
        });
        m.set_wakeup(mpv_wakeup, &*w as *const Wake as *mut c_void);
        self.wakes.push(w);
    }

    fn start_output(
        &mut self,
        window: &Arc<Window>,
        chosen: Option<&MonitorHandle>,
    ) -> Result<String, String> {
        let size = window.inner_size();
        let size = (size.width.max(1), size.height.max(1));
        // 1. Affichage composé par CueStar.
        #[cfg_attr(not(windows), allow(unused_mut))] // rempli seulement sous Windows (D3D11)
        let mut child: Option<isize> = None;
        let composite = (|| -> Result<screen::Screen, String> {
            // CUESTAR_SECOURS=1 : affichage de secours imposé, pour l'essayer sur une machine où
            // l'affichage composé fonctionne (tools/essai-moteur).
            if std::env::var_os("CUESTAR_SECOURS").is_some() {
                return Err("secours demandé par CUESTAR_SECOURS".into());
            }
            let decks = || -> Result<Vec<Mpv>, String> {
                let mut decks = Vec::new();
                for _ in 0..screen::DECKS {
                    let m = self.new_deck(true)?;
                    m.initialize()?;
                    decks.push(m);
                }
                Ok(decks)
            };
            #[cfg(windows)]
            {
                let hwnd = match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
                    RawWindowHandle::Win32(h) => h.hwnd.get(),
                    other => return Err(format!("fenêtre non gérée : {other:?}")),
                };
                use winit::platform::windows::MonitorHandleExtWindows;
                let hmon = chosen.map(|m| m.hmonitor()).unwrap_or(0);
                match screen_d3d11::open(hwnd, hmon, size, self.refresh_hz, decks()?) {
                    // Fenêtre de sortie refusée : l'image passe par une fenêtre fille.
                    Err(e) if e.contains("chaîne d'affichage") => {
                        let c = screen_d3d11::child_window(hwnd, size).ok_or_else(|| e.clone())?;
                        match screen_d3d11::open(c, hmon, size, self.refresh_hz, decks()?) {
                            Ok(s) => {
                                star_core::log::write("Sortie : affichage composé dans une fenêtre fille (la fenêtre de sortie refuse la chaîne d'affichage Direct3D)");
                                child = Some(c);
                                Ok(s)
                            }
                            Err(e2) => {
                                screen_d3d11::destroy_child(c);
                                Err(format!("{e} ; fenêtre fille : {e2}"))
                            }
                        }
                    }
                    r => r,
                }
            }
            #[cfg(not(windows))]
            {
                let _ = chosen;
                screen_gl::open(window, size, self.refresh_hz, decks()?)
            }
        })();
        self.child = child;
        let out = match composite {
            Ok(s) => Out::Composite(s),
            Err(e) => {
                emit(&Event::Error {
                    message: format!("affichage composé indisponible ({e}) : affichage de secours"),
                });
                // 2. Secours : mpv dessine seul dans la fenêtre.
                let m = self.new_deck(false)?;
                let wid: i64 = match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
                    RawWindowHandle::Win32(h) => h.hwnd.get() as i64,
                    RawWindowHandle::Xlib(h) => h.window as i64,
                    RawWindowHandle::Xcb(h) => h.window.get() as i64,
                    RawWindowHandle::AppKit(h) => h.ns_view.as_ptr() as i64,
                    other => {
                        return Err(format!(
                            "type de fenêtre non géré pour l'incrustation mpv : {other:?}"
                        ))
                    }
                };
                m.set_option("wid", &wid.to_string())?;
                m.set_option("vo", if self.prefs.light { "gpu" } else { "gpu-next" })?;
                if let Some(api) = self.prefs.render.mpv_gpu_api() {
                    m.set_option("gpu-api", api)?;
                }
                let _ = m.set_option("force-window", "yes");
                let _ = m.set_option("cursor-autohide", "always");
                m.initialize()?;
                Out::Embedded(embed::Embedded::new(m, self.prefs.light))
            }
        };
        let version = {
            let m = out.deck(0);
            m.get_property("mpv-version")
                .unwrap_or_else(|| format!("mpv (API {})", m.api_version()))
        };
        let n = out.decks();
        // Les réveils pointent vers des boîtes gardées dans `self.wakes`.
        let raw: Vec<*const Mpv> = (0..n).map(|i| out.deck(i) as *const Mpv).collect();
        self.out = Some(out);
        // Lecteurs neufs : aucun rognage posé.
        self.crop_set = Default::default();
        for (i, m) in raw.into_iter().enumerate() {
            self.watch(unsafe { &*m }, i);
        }
        self.warming = vec![0; n];
        self.entry = (0..n).map(|_| std::cell::Cell::new(0)).collect();
        self.started = vec![0; n];
        self.warp = self.prefs.warp.active();
        self.apply_warp();
        self.apply_ndi(true);
        self.prewarm();
        Ok(version)
    }

    /// Préchauffage : ouvre le son et prépare le rendu de chaque lecteur avant le premier GO.
    /// Le rendu est préparé par une image noire, puis le lecteur se met en attente.
    fn prewarm(&mut self) {
        let Some(out) = &self.out else { return };
        for i in 0..out.decks() {
            let m = out.deck(i);
            let _ = m.set_property("keep-open", "no");
            let _ = m.set_property("loop-file", "no");
            apply_clip(m, None, false);
            let ok = m
                .command(&[
                    "loadfile",
                    "av://lavfi:color=c=black:s=64x36:r=25:d=0.1",
                    "replace",
                ])
                .is_ok()
                && m.command(&["loadfile", SILENCE, "append-play"]).is_ok();
            // En attente tant qu'un vrai média ne remplace pas le silence.
            self.warming[i] = if ok { 100 } else { 0 };
        }
    }

    /// Lecteur en attente : il joue du silence pour garder la sortie son ouverte. Ouvrir le son
    /// prend jusqu'à 1,6 s sous Windows ; un son déjà ouvert repart en quelques ms.
    pub(super) fn park(&mut self, deck: usize) {
        if self.prepared.as_ref().is_some_and(|p| p.deck == deck) {
            self.prepared = None;
        }
        let Some(out) = &self.out else { return };
        let m = out.deck(deck);
        let _ = m.set_property("keep-open", "no");
        let _ = m.set_property("loop-file", "no");
        let _ = m.set_property("pause", "no");
        let _ = m.set_property("volume", &format!("{:.1}", self.volume));
        apply_clip(m, None, false);
        out.show(deck, false);
        // En attente : ses événements (fin du média remplacé, silence) ne remontent pas à la régie.
        if m.command(&["loadfile", SILENCE, "replace"]).is_ok() {
            self.warming[deck] = 100;
        }
    }

    /// Charge un média tout de suite : sur le lecteur en attente quand il y en a deux (son déjà
    /// ouvert, image précédente gardée jusqu'à la première image du nouveau média).
    pub(super) fn load_now(&mut self, l: PendingLoad) -> Result<(), String> {
        if self.out().decks() > 1 {
            self.switch_load(l, 0.0)
        } else {
            self.do_load(l, true)
        }
    }

    /// Charge sur l'autre lecteur ; à sa première image, passage en `secs` secondes (0 : coupe).
    pub(super) fn switch_load(&mut self, l: PendingLoad, secs: f64) -> Result<(), String> {
        self.finish_xfade();
        let from = self.active;
        let to = (from + 1) % self.out().decks();
        self.before = Some(Before {
            current: self.current.clone(),
            signal_end: self.signal_end,
            end_signaled: self.end_signaled,
            end_at: self.end_at,
            duration: self.duration,
            out_fade_started: self.out_fade_started,
            image_fade_at: self.image_fade_at,
        });
        self.outgoing = Some(from);
        self.active = to;
        self.xfade_after = Some(secs);
        if secs > 0.0 {
            let _ = self.out().deck(to).set_property("volume", "0");
        }
        self.do_load(l, secs <= 0.0)
    }

    pub(super) fn paint_cpu(&mut self) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if surface.resize(w, h).is_err() {
            return;
        }
        if let Ok(mut buf) = surface.buffer_mut() {
            if self.pattern_on {
                pattern::draw(&mut buf, w.get() as usize, h.get() as usize);
            } else {
                buf.fill(0);
            }
            let _ = buf.present();
        }
    }
}
