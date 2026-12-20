//! Moteur de sortie : processus séparé de la régie.
//!
//! Il ouvre la fenêtre de sortie (plein écran sur l'écran choisi) et y affiche l'image au GPU.
//! Les commandes arrivent sur l'entrée standard, les événements repartent sur la sortie
//! standard (voir `protocol`). Une régie qui rame ne retarde aucune image.
//!
//! Affichage normal : CueStar compose lui-même l'image (`screen`) à partir de deux lecteurs
//! mpv, ce qui permet le fondu enchaîné, le fondu au noir, le mapping et un monitoring sans
//! perte. Si l'API de rendu manque, affichage de secours (`embed`) : mpv seul dans la fenêtre.

mod audio_filter;
mod clip;
mod commands;
mod embed;
mod events;
mod features;
#[cfg(target_os = "macos")]
mod mac_layer;
mod monitor;
pub mod mpv;
pub mod ndi;
pub mod ndi_in;
mod on_top;
mod pattern;
mod playback;
pub(crate) mod refresh;
mod screen;
#[cfg(windows)]
mod screen_d3d11;
#[cfg(not(windows))]
mod screen_gl;
mod slides;
mod slideshow;
pub mod warp;
mod window;

use crate::prefs::MachinePrefs;
use crate::protocol::{Clip, Command, Event, Framing, Monitor, RemoteKey, Transition};
use clip::{apply_clip, apply_looping, set_crop, set_framing};
use mpv::Mpv;
use slideshow::Show;
use std::ffi::c_void;
use std::io::{BufRead, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowId};

enum UserEv {
    Cmd(Command),
    /// Le lecteur n° … a des événements à lire.
    Mpv(usize),
    /// La régie a fermé le lien (fermeture ou plantage).
    Detached,
}

fn emit(ev: &Event) {
    let mut out = std::io::stdout().lock();
    if let Ok(s) = serde_json::to_string(ev) {
        let _ = writeln!(out, "{s}");
        let _ = out.flush();
    }
}

/// Réveil d'un lecteur : mpv nous prévient depuis un de ses fils.
struct Wake {
    proxy: EventLoopProxy<UserEv>,
    deck: usize,
}

unsafe extern "C" fn mpv_wakeup(data: *mut c_void) {
    let w = unsafe { &*(data as *const Wake) };
    let _ = w.proxy.send_event(UserEv::Mpv(w.deck));
}

/// Silence sans fin : garde la sortie son d'un lecteur en attente ouverte.
const SILENCE: &str = "av://lavfi:anullsrc=r=48000:cl=stereo";

// Identifiants des propriétés observées.
const P_TIME: u64 = 1;
const P_DURATION: u64 = 2;
const P_PAUSE: u64 = 3;
const P_HWDEC: u64 = 4;
const P_DROPS: u64 = 5;
const P_DELAYED: u64 = 6;
const P_VFPS: u64 = 7;
const P_DFPS: u64 = 8;
const P_EOF: u64 = 9;

/// Affichage de la sortie.
enum Out {
    /// CueStar compose l'image (deux lecteurs).
    Composite(screen::Screen),
    /// Secours : mpv seul dans la fenêtre (un lecteur).
    Embedded(embed::Embedded),
}

impl Out {
    fn deck(&self, i: usize) -> &Mpv {
        match self {
            Out::Composite(s) => s.deck(i.min(s.deck_count() - 1)),
            Out::Embedded(e) => e.deck(),
        }
    }
    fn decks(&self) -> usize {
        match self {
            Out::Composite(s) => s.deck_count(),
            Out::Embedded(_) => 1,
        }
    }
    fn can_fade(&self) -> bool {
        match self {
            Out::Composite(_) => true,
            Out::Embedded(e) => e.fade_ok(),
        }
    }
    fn set_level(&mut self, v: f64) {
        match self {
            Out::Composite(s) => s.set_level(v),
            Out::Embedded(e) => e.set_level(v),
        }
    }
    fn set_mix(&self, v: f64) {
        if let Out::Composite(s) = self {
            s.set_mix(v);
        }
    }
    /// Forme de la prochaine transition vers le lecteur `to`.
    fn set_fx(&self, t: &Transition, to: usize) {
        if let Out::Composite(s) = self {
            s.set_fx(t, to);
        }
    }
    fn show(&self, deck: usize, on: bool) {
        if let Out::Composite(s) = self {
            s.show(deck, on);
        }
    }
    fn reveal(&self, deck: usize) {
        if let Out::Composite(s) = self {
            s.reveal(deck);
        }
    }
}

struct FadeAnim {
    from: f64,
    to: f64,
    start: Instant,
    secs: f64,
    /// Le son suit l'image (fondus d'un élément édité ; la transition « Noir » ne touche qu'à l'image).
    audio: bool,
    /// Arrivé au bout, la lecture s'arrête (GO BACK) ; un autre fondu ou un chargement l'annule.
    then_stop: bool,
}

/// Fondu enchaîné en cours : de `from` vers `to` (lecteurs).
struct Xfade {
    from: usize,
    to: usize,
    start: Instant,
    secs: f64,
}

struct PendingLoad {
    path: String,
    paused: bool,
    looping: bool,
    hold: bool,
    clip: Clip,
    signal_end: bool,
}

/// Ce qu'il faut retrouver du média précédent quand le nouveau ne se charge pas.
struct Before {
    current: Option<String>,
    signal_end: bool,
    end_signaled: bool,
    end_at: Option<f64>,
    duration: f64,
    out_fade_started: bool,
    image_fade_at: Option<Instant>,
}

/// Média demandé par `Prepare`.
struct PrepareReq {
    path: String,
    looping: bool,
    clip: Clip,
}

/// Média préparé sur le lecteur en attente : ouvert, arrêté sur sa première image, masqué.
struct Prepared {
    deck: usize,
    req: PrepareReq,
    filters: Vec<audio_filter::Stage>,
    /// Première image prête (PLAYBACK_RESTART reçu).
    ready: bool,
}

/// Source NDI qui se connecte pour le lecteur `deck` (voir `OutputApp::poll_ndi`).
struct NdiWait {
    deck: usize,
    /// Mode de `loadfile` demandé (« replace »…) et options déjà données par l'appelant.
    mode: String,
    opts: Option<String>,
    rx: std::sync::mpsc::Receiver<Result<ndi_in::NdiBridge, String>>,
}

struct OutputApp {
    prefs: MachinePrefs,
    /// Maj enfoncée (Maj+F5 de la télécommande).
    shift: bool,
    /// Premier appui d'Échap ou de F sur la sortie en plein écran : il en faut un second
    /// dans la seconde et demie pour la remettre dans une fenêtre (pas de bureau montré au
    /// public sur une touche effleurée).
    leave_asked: Option<Instant>,
    /// Ctrl, Alt ou Windows enfoncée : F n'est alors pas la bascule plein écran.
    ctrl_alt: bool,
    /// Ponts NDI en service, un par lecteur qui joue une source NDI (voir `ndi_in`).
    ndi_in: std::sync::Mutex<std::collections::HashMap<usize, ndi_in::NdiBridge>>,
    /// Couches d'habillage du public et timers (CueStar Extended).
    layers: crate::ext::layers::Runtime,
    /// Sources NDI en cours de connexion, avant que leur lecteur ne démarre.
    ndi_wait: std::sync::Mutex<Vec<NdiWait>>,
    // Ordre des champs = ordre de destruction : l'affichage (et ses mpv) avant les réveils
    // qu'ils référencent, et avant la fenêtre.
    out: Option<Out>,
    wakes: Vec<Box<Wake>>,
    proxy: EventLoopProxy<UserEv>,
    window: Option<Arc<Window>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    pattern_on: bool,
    /// Dernier `Load` reçu, pour relancer le média quand la mire est retirée.
    last_load: Option<crate::protocol::Command>,
    /// Média qui jouait quand la mire est apparue (relancé au retrait de la mire).
    before_pattern: Option<crate::protocol::Command>,
    show: Option<Show>,
    /// Cadrage du média chargé sur le lecteur actif (rognage posé une fois sa taille connue).
    framing: Option<Framing>,
    /// Rognage posé sur chaque lecteur (voir `set_crop`).
    crop_set: [String; 2],
    warp: Option<crate::protocol::WarpGeom>,
    /// Repères du réglage du mapping, affichés sur la sortie.
    warp_guides: Option<crate::protocol::WarpGuides>,
    /// Lecteur à l'antenne.
    active: usize,
    /// Lecteur qui sort pendant un fondu enchaîné (ses événements sont ignorés).
    outgoing: Option<usize>,
    /// Fondu enchaîné à lancer dès la première image du lecteur actif.
    xfade_after: Option<f64>,
    xfade: Option<Xfade>,
    /// Forme du prochain mélange de lecteurs (fondu enchaîné, pousser, volet…).
    fx: Transition,
    /// Lecteurs en cours de préchauffage (événements ignorés).
    warming: Vec<u8>,
    /// Numéro mpv (`playlist_entry_id`) du fichier demandé en dernier à chaque lecteur
    /// (0 : inconnu), et celui du fichier que mpv a réellement démarré. Tant qu'ils diffèrent,
    /// les événements du lecteur viennent encore du fichier remplacé et sont ignorés.
    entry: Vec<std::cell::Cell<i64>>,
    started: Vec<i64>,
    /// Dernière position lue pendant le traitement des événements : les contrôles qui en
    /// dépendent (fondu de sortie, point de sortie) se font une fois la sortie remise en place.
    time_seen: Option<f64>,
    /// Média à l'antenne avant le chargement en cours, pour y revenir si le fichier est illisible.
    before: Option<Before>,
    volume: f64,
    fade_level: f64,
    /// Calque noir de la régie (bouton NOIR), au-dessus de tout le reste.
    blackout: bool,
    anim: Option<FadeAnim>,
    /// Média à charger une fois le fondu sortant terminé.
    pending: Option<PendingLoad>,
    /// Durée du fondu d'ouverture à lancer dès la première image du média chargé.
    fade_in_after: Option<f64>,
    /// Le fondu d'ouverture à venir fait aussi monter le son (élément édité).
    fade_in_audio: bool,
    /// Réglages d'édition du média de chaque lecteur, et les filtres son posés.
    clips: [Clip; 2],
    filters: [Vec<audio_filter::Stage>; 2],
    /// Fondu de sortie de l'élément déjà lancé (une fois par lecture).
    out_fade_started: bool,
    /// Image fixe en cours : début de son fondu de sortie.
    image_fade_at: Option<Instant>,
    monitor_port: Option<u16>,
    feed: Option<monitor::MonitorFeed>,
    /// Monitoring par capture (affichage de secours seulement).
    monitor_every: Option<Duration>,
    monitor_next: Instant,
    /// Retour image demandé par la régie (CURRENT, Monitoring).
    monitor_on: bool,
    /// Sortie NDI demandée (nom de la source, hauteur maximale) et source en service.
    ndi_req: Option<(String, crate::protocol::NdiFormat)>,
    ndi: Option<ndi::NdiOut>,
    /// Dernier état NDI envoyé à la régie.
    ndi_sent: crate::protocol::NdiState,
    duration: f64,
    last_pos: Instant,
    drops: (i64, i64),
    fps: (f64, f64),
    last_fps: Instant,
    /// Prochain signe de vie envoyé à la régie.
    alive_next: Instant,
    current: Option<String>,
    /// Écran de sortie : nom système, fréquence actuelle, fréquences possibles.
    device: Option<String>,
    refresh_hz: f64,
    modes: Vec<f64>,
    /// Fréquence changée par CueStar (à rétablir en quittant).
    refresh_changed: bool,
    /// Média prêt sur le lecteur en attente, et demande à servir dès qu'il se libère.
    prepared: Option<Prepared>,
    prepare_after: Option<PrepareReq>,
    /// Le média à l'antenne signale sa fin même s'il garde sa dernière image (et l'a fait).
    signal_end: bool,
    end_signaled: bool,
    /// Point de sortie surveillé à la main (boucle décochée pendant la lecture).
    end_at: Option<f64>,
    /// Fenêtre de sortie en plein écran (touche F pour basculer, Échap pour en sortir).
    fullscreen: bool,
    /// Un seul écran branché : pas de premier plan imposé, la régie doit rester accessible.
    single: bool,
    /// Premier plan Windows installé sur la fenêtre (une seule fois).
    on_top_installed: bool,
    /// Écran choisi pour la sortie.
    screen: Option<MonitorHandle>,
    /// Fenêtre fille de l'affichage composé (Windows, quand la fenêtre de sortie le refuse).
    child: Option<isize>,
}

fn describe(m: &MonitorHandle, primary: &Option<MonitorHandle>) -> Monitor {
    let size = m.size();
    Monitor {
        name: m.name().unwrap_or_else(|| "écran".into()),
        width: size.width,
        height: size.height,
        refresh_hz: m
            .refresh_rate_millihertz()
            .map(|r| r as f64 / 1000.0)
            .unwrap_or(0.0),
        primary: primary.as_ref() == Some(m),
        x: m.position().x,
        y: m.position().y,
        modes: refresh::device_id(m)
            .map(|d| refresh::modes(&d))
            .unwrap_or_default(),
    }
}

/// Dossier du cache des shaders compilés (premier chargement plus rapide).
fn shader_cache() -> Option<String> {
    let d = directories::ProjectDirs::from("com", "acetayls", "CueStarExtended")?
        .cache_dir()
        .join("shaders");
    std::fs::create_dir_all(&d).ok()?;
    Some(d.to_string_lossy().into_owned())
}

impl OutputApp {
    /// Rend les couches du public (si quelque chose a changé) et les pose sur la composition.
    fn update_overlay(&mut self) {
        let Some(Out::Composite(s)) = &self.out else { return };
        let (w, h) = s.size();
        if let Some(r) = self.layers.compose(crate::ext::layers::Dest::Public, w, h, Instant::now()) {
            s.set_overlay(r.map(|(w, h, bgra)| screen::OverlayImage { w, h, bgra }));
        }
    }
}

impl OutputApp {
    /// L'écran retrouve sa fréquence d'origine (une seule fois).
    fn restore_refresh(&mut self) {
        // Option « Garder cette fréquence en fermant la sortie » : l'écran reste tel quel.
        if self.prefs.keep_refresh {
            self.refresh_changed = false;
            return;
        }
        if std::mem::take(&mut self.refresh_changed) {
            if let Some(d) = &self.device {
                refresh::restore(d);
            }
        }
    }

    /// Fermeture de la sortie (régie fermée ou partie, fenêtre fermée, mpv arrêté) : la fenêtre
    /// disparaît et l'écran retrouve sa fréquence tout de suite, avant la libération des
    /// lecteurs et de Direct3D. Si cette libération se bloque, le processus s'arrête quand même
    /// au bout de deux secondes : une sortie figée laisserait l'écran noir après la régie.
    fn quit(&mut self, el: &ActiveEventLoop) {
        emit(&Event::Closing);
        if let Some(w) = &self.window {
            w.set_visible(false);
        }
        self.restore_refresh();
        std::thread::Builder::new()
            .name("sortie-arret".into())
            .spawn(|| {
                std::thread::sleep(Duration::from_secs(2));
                star_core::log::write("Sortie : fermeture bloquée, arrêt forcé du moteur");
                std::process::exit(0);
            })
            .ok();
        el.exit();
    }
}

impl Drop for OutputApp {
    fn drop(&mut self) {
        self.restore_refresh();
    }
}

impl ApplicationHandler<UserEv> for OutputApp {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(e) = self.open_window(el) {
                emit(&Event::Error { message: e });
                el.exit();
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ev: UserEv) {
        match ev {
            UserEv::Cmd(c) => self.command(el, c),
            UserEv::Mpv(deck) => self.mpv_events(el, deck),
            UserEv::Detached => self.quit(el),
        }
    }

    /// Minutage des photos et des fondus : on se réveille pile à l'échéance.
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.image_fade_at.is_some_and(|at| at <= Instant::now()) {
            self.image_fade_at = None;
            let secs = self.clips[self.active.min(1)].sound.fade_out;
            if self.anim.is_none() && self.xfade.is_none() && !self.out_fade_started {
                self.out_fade_started = true;
                self.anim = Some(FadeAnim {
                    from: self.fade_level,
                    to: 0.0,
                    start: Instant::now(),
                    secs,
                    audio: true,
                    then_stop: false,
                });
            }
        }
        let fading = self.step_anims();
        let ndi_pending = self.out.is_some() && self.poll_ndi();
        self.update_overlay();
        let now = Instant::now();
        if let Some(d) = self.show.as_ref().and_then(|s| s.deadline) {
            if d <= now {
                if let Some(s) = &mut self.show {
                    s.deadline = None;
                }
                self.show_next();
            }
        }
        if let Some(every) = self.monitor_every {
            if self.monitor_next <= now {
                if let (Some(Out::Embedded(e)), Some(feed)) = (&self.out, &mut self.feed) {
                    e.capture(feed);
                }
                self.monitor_next = now + every;
            }
        }
        if self.alive_next <= now {
            // Récepteurs NDI arrivés ou partis, taille changée : la régie l'apprend ici.
            if self.ndi.is_some() {
                self.apply_ndi(false);
            }
            emit(&Event::Alive);
            self.alive_next = now + Duration::from_secs(1);
        }
        // Pendant un fondu, on se réveille à chaque image (~120 Hz) ; sinon fin de photo, prochaine
        // vignette ou signe de vie.
        let fade_tick = fading
            .then(|| now + Duration::from_millis(8))
            .or_else(|| ndi_pending.then(|| now + Duration::from_millis(50)))
            .or_else(|| self.layers.animating(now).then(|| now + Duration::from_millis(100)));
        let next = [
            self.show.as_ref().and_then(|s| s.deadline),
            self.monitor_every.map(|_| self.monitor_next),
            fade_tick,
            self.image_fade_at,
            Some(self.alive_next),
        ]
        .into_iter()
        .flatten()
        .min();
        el.set_control_flow(match next {
            Some(d) => ControlFlow::WaitUntil(d),
            None => ControlFlow::Wait,
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.quit(el),
            // Touches reçues seulement quand la sortie a le focus clavier (on a cliqué dessus, ou
            // elle recouvre la régie sur un seul écran). Échap deux fois la remet dans une fenêtre, sans
            // arrêter la lecture ; F bascule plein écran / fenêtre (deux fois pour en sortir).
            // Ailleurs, Échap reste à la régie.
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && event.logical_key
                        == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) =>
            {
                if !event.repeat && self.confirm_leave() {
                    self.set_fullscreen(false);
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && !self.ctrl_alt
                    && matches!(&event.logical_key, winit::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("f")) =>
            {
                if !event.repeat && (!self.fullscreen || self.confirm_leave()) {
                    let on = !self.fullscreen;
                    self.set_fullscreen(on);
                }
            }
            WindowEvent::Resized(s) => {
                #[cfg(windows)]
                if let Some(c) = self.child {
                    screen_d3d11::resize_child(c, s.width, s.height);
                }
                if let Some(Out::Composite(scr)) = &self.out {
                    scr.resize(s.width, s.height);
                }
                self.paint_cpu();
            }
            WindowEvent::RedrawRequested => self.paint_cpu(),
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.ctrl_alt =
                    m.state().control_key() || m.state().alt_key() || m.state().super_key();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                if let Some(key) = remote_key(&event.logical_key, self.shift) {
                    emit(&Event::Key { key });
                }
            }
            _ => {}
        }
    }
}

impl OutputApp {
    /// Sortie du plein écran au clavier : vrai au second appui (dans la seconde et demie), ou
    /// tout de suite si la sortie est déjà dans une fenêtre.
    fn confirm_leave(&mut self) -> bool {
        if !self.fullscreen {
            return true;
        }
        let now = Instant::now();
        let confirmed = self
            .leave_asked
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(1500));
        self.leave_asked = if confirmed { None } else { Some(now) };
        if !confirmed {
            star_core::log::write(
                "Sortie : Échap ou F une fois, encore une fois pour quitter le plein écran",
            );
        }
        confirmed
    }
}

/// Touche d'une télécommande de présentation : elles envoient les touches de PowerPoint.
fn remote_key(key: &winit::keyboard::Key, shift: bool) -> Option<RemoteKey> {
    use winit::keyboard::{Key, NamedKey};
    Some(match key {
        Key::Named(
            NamedKey::PageDown
            | NamedKey::ArrowRight
            | NamedKey::ArrowDown
            | NamedKey::Space
            | NamedKey::Enter,
        ) => RemoteKey::Next,
        Key::Named(
            NamedKey::PageUp | NamedKey::ArrowLeft | NamedKey::ArrowUp | NamedKey::Backspace,
        ) => RemoteKey::Prev,
        Key::Named(NamedKey::Home) => RemoteKey::First,
        Key::Named(NamedKey::End) => RemoteKey::Last,
        Key::Named(NamedKey::F5) if shift => RemoteKey::StartHere,
        Key::Named(NamedKey::F5) => RemoteKey::StartFirst,
        Key::Named(NamedKey::Escape) => RemoteKey::Escape,
        Key::Character(c) if matches!(c.as_str(), "b" | "B" | "." | "w" | "W" | ",") => {
            RemoteKey::Black
        }
        Key::Character(c) if c.as_str() == " " => RemoteKey::Next,
        _ => return None,
    })
}

pub fn run(prefs: MachinePrefs, monitor_port: Option<u16>) {
    let mut builder = EventLoop::<UserEv>::with_user_event();
    // macOS : la sortie n'a pas sa propre icône dans le Dock ni de barre des menus (seule la
    // régie en a une) ; elle garde sa fenêtre et le clavier.
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_default_menu(false);
    }
    let event_loop = match builder.build() {
        Ok(e) => e,
        Err(e) => {
            emit(&Event::Error {
                message: format!("boucle d'événements : {e}"),
            });
            return;
        }
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    on_top::no_throttle();
    let proxy = event_loop.create_proxy();

    // Lecture des commandes de la régie. Fin de flux = régie fermée : on s'arrête aussi.
    let cmd_proxy = event_loop.create_proxy();
    std::thread::Builder::new()
        .name("sortie-commandes".into())
        .spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<Command>(&line) {
                    Ok(c) => {
                        if cmd_proxy.send_event(UserEv::Cmd(c)).is_err() {
                            return;
                        }
                    }
                    // Commande illisible (valeur non finie écrite « null »…) : la régie le sait,
                    // au lieu de croire le cue parti.
                    Err(e) if !line.trim().is_empty() => {
                        emit(&Event::Error {
                            message: format!("commande de la régie illisible ({e})"),
                        });
                    }
                    Err(_) => {}
                }
            }
            let _ = cmd_proxy.send_event(UserEv::Detached);
        })
        .ok();

    let volume = prefs.volume.clamp(0.0, 100.0);
    let mut app = OutputApp {
        shift: false,
        leave_asked: None,
        ctrl_alt: false,
        ndi_in: Default::default(),
        ndi_wait: Default::default(),
        layers: Default::default(),
        prefs,
        out: None,
        wakes: Vec::new(),
        proxy,
        window: None,
        surface: None,
        pattern_on: false,
        last_load: None,
        before_pattern: None,
        show: None,
        framing: None,
        crop_set: Default::default(),
        monitor_on: false,
        ndi_req: None,
        ndi: None,
        ndi_sent: Default::default(),
        warp: None,
        warp_guides: None,
        active: 0,
        outgoing: None,
        xfade_after: None,
        xfade: None,
        fx: Transition::default(),
        warming: Vec::new(),
        entry: Vec::new(),
        started: Vec::new(),
        time_seen: None,
        before: None,
        volume,
        fade_level: 1.0,
        blackout: false,
        anim: None,
        pending: None,
        fade_in_after: None,
        fade_in_audio: false,
        clips: Default::default(),
        filters: Default::default(),
        out_fade_started: false,
        image_fade_at: None,
        monitor_port,
        feed: None,
        monitor_every: None,
        monitor_next: Instant::now(),
        duration: 0.0,
        last_pos: Instant::now(),
        drops: (0, 0),
        fps: (0.0, 0.0),
        last_fps: Instant::now(),
        alive_next: Instant::now(),
        current: None,
        device: None,
        refresh_hz: 60.0,
        modes: Vec::new(),
        refresh_changed: false,
        prepared: None,
        prepare_after: None,
        signal_end: false,
        end_signaled: false,
        end_at: None,
        fullscreen: false,
        single: false,
        on_top_installed: false,
        screen: None,
        child: None,
    };
    // Sortie NDI enregistrée : elle démarre avec la fenêtre de sortie.
    app.ndi_req = app.prefs.ndi.request();
    let _ = event_loop.run_app(&mut app);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Essai avec une vraie libmpv : `CUESTAR_TEST_MEDIA=<vidéo avec son> cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn clip_options_play_on_real_mpv() {
        let media = std::env::var("CUESTAR_TEST_MEDIA").expect("CUESTAR_TEST_MEDIA");
        let m = Mpv::create().unwrap();
        for (k, v) in [
            ("vo", "null"),
            ("ao", "null"),
            ("untimed", "yes"),
            ("idle", "yes"),
            ("keep-open", "no"),
            ("terminal", "no"),
        ] {
            m.set_option(k, v).unwrap();
        }
        m.initialize().unwrap();
        let mut clip = Clip::default();
        clip.sound.start = 2.0;
        clip.sound.end = Some(5.0);
        clip.sound.volume_db = -6.0;
        clip.sound.eq.low_cut.on = true;
        clip.sound.eq.low_cut_slope = star_core::eq::CutSlope::Db24;
        clip.sound.eq.peak1.on = true;
        clip.sound.eq.peak1.gain_db = 4.0;
        clip.sound.eq.low_shelf.on = true;
        clip.sound.eq.low_shelf.gain_db = -2.0;
        clip.sound.eq.high_shelf.on = true;
        clip.sound.eq.high_shelf.gain_db = 3.0;
        let stages = apply_clip(&m, Some(&clip), false);
        m.command(&["loadfile", &media, "replace"]).unwrap();
        let (mut first, mut last, mut eof, mut err) = (None, 0.0f64, false, false);
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(20) && !eof {
            if let Some(ev) = m.wait_event(0.05) {
                if ev.event_id == mpv::EVENT_PLAYBACK_RESTART && first.is_none() {
                    first = m
                        .get_property("time-pos")
                        .and_then(|s| s.parse::<f64>().ok());
                    // Changement à chaud d'un gain : sans reconstruire la chaîne.
                    let mut c2 = clip.clone();
                    c2.sound.eq.peak1.gain_db = -5.0;
                    c2.sound.volume_db = -3.0;
                    for [l, k, v, t] in
                        audio_filter::live_commands(&stages, &audio_filter::stages(&c2.sound))
                            .unwrap()
                    {
                        m.command(&["af-command", &l, &k, &v, &t]).unwrap();
                    }
                }
                if ev.event_id == mpv::EVENT_END_FILE {
                    let end = unsafe { &*(ev.data as *const mpv::RawEndFile) };
                    eof = true;
                    err = end.reason == mpv::END_FILE_ERROR;
                }
            }
            if let Some(t) = m
                .get_property("time-pos")
                .and_then(|s| s.parse::<f64>().ok())
            {
                last = last.max(t);
            }
        }
        let af = m.get_property("af").unwrap_or_default();
        assert!(eof && !err, "lecture : eof={eof} erreur={err}");
        assert!((first.unwrap() - 2.0).abs() < 0.1, "début {first:?}");
        assert!(last <= 5.05 && last > 4.5, "fin {last}");
        assert!(af.contains("cs_p1"), "af = {af}");
        // Boucle entre les traits : la lecture repasse par le début de boucle.
        let mut clip = Clip::default();
        clip.sound.looping = true;
        clip.sound.loop_start = Some(1.0);
        clip.sound.loop_end = Some(2.0);
        apply_clip(&m, Some(&clip), true);
        m.command(&["loadfile", &media, "replace"]).unwrap();
        let (mut max, mut wrapped, mut prev) = (0.0f64, false, 0.0f64);
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) {
            let _ = m.wait_event(0.01);
            if let Some(t) = m
                .get_property("time-pos")
                .and_then(|s| s.parse::<f64>().ok())
            {
                max = max.max(t);
                if t + 0.5 < prev {
                    wrapped = true;
                }
                prev = t;
            }
        }
        assert!(wrapped && max < 2.2, "boucle : max {max}, retour {wrapped}");
    }
}
