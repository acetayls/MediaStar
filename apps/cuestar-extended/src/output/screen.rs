//! Affichage de la sortie : CueStar dessine lui-même chaque image (API de rendu de mpv).
//!
//! Chaque lecteur (« deck ») mpv dessine dans sa propre texture ; un compositeur les mélange
//! (fondu enchaîné), règle le niveau (fondu au noir), applique le mapping 4 coins et affiche
//! le tout au rythme de l'écran. Le monitoring est une copie réduite faite par le GPU et lue
//! sans attendre : il ne ralentit jamais la sortie.
//!
//! Ce fichier contient la partie commune ; le dessin lui-même dépend du système :
//! - Windows : Direct3D 11 (`screen_d3d11`) ;
//! - macOS (Intel et Apple Silicon) et Linux : OpenGL (`screen_gl`).
//!
//! Tout le travail graphique se fait dans un fil dédié ; le reste du moteur ne voit que
//! `Screen` (réglages) et les instances mpv (lecture).

use super::monitor::MonitorFeed;
use super::mpv::{self, FrameInfo, Handle, Mpv, RenderApi, RenderParam};
use super::ndi::NdiOut;
use crate::protocol::NdiFormat;
use std::ffi::c_void;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Nombre de lecteurs mpv dans la sortie (deux : le fondu enchaîné passe de l'un à l'autre).
pub const DECKS: usize = 2;
/// Largeur des vignettes de monitoring.
pub const THUMB_W: u32 = 640;

/// Image de couche posée par-dessus la composition : BGRA, alpha prémultiplié, lignes jointives.
/// Elle suit l'image (mapping compris) et n'est pas touchée par le fondu au noir.
pub struct OverlayImage {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// Réglages partagés entre le moteur (fil principal) et le fil d'affichage.
pub(super) struct State {
    /// Niveau de l'image : 1 normal, 0 noir.
    level: f32,
    /// Mélange des lecteurs : 0 = lecteur 0, 1 = lecteur 1.
    mix: f32,
    /// Forme du mélange (voir `Params::fx`) et couleur traversée.
    fx: [f32; 4],
    fxc: [f32; 4],
    /// Homographie écran → image (mapping 4 coins).
    warp: [[f32; 3]; 3],
    /// Grille 3 × 3, bord adouci et repères du réglage (voir `warp::params`).
    wx: [[f32; 4]; 13],
    pub(super) size: (u32, u32),
    /// Durée d'un rafraîchissement de l'écran (µs).
    vsync_us: i64,
    /// Lecteur visible (faux : noir à sa place).
    shown: [bool; DECKS],
    /// Rendre le lecteur visible dès sa prochaine image (média qui vient d'être chargé).
    reveal: [bool; DECKS],
    /// Signaler à la régie la première image affichée de ce lecteur (média qui vient d'être lancé).
    announce: [bool; DECKS],
    /// Nouveau réglage du monitoring à prendre en compte : None = arrêt.
    monitor: Option<Option<(MonitorFeed, Duration)>>,
    /// Nouveau réglage de la sortie NDI (source, hauteur maximale de l'image, 0 : celle de
    /// l'écran) : None = arrêt.
    ndi: Option<Option<(NdiOut, NdiFormat)>>,
    /// Nouvelle image de couche à prendre en compte : None = rien de neuf, Some(None) = retirer.
    overlay: Option<Option<OverlayImage>>,
    /// Une couche est posée (Params::ov).
    overlay_on: bool,
    /// Réglage changé : il faut recomposer l'image.
    dirty: bool,
    /// Un lecteur a signalé du nouveau.
    wake: bool,
    stop: bool,
}

pub(super) struct Shared {
    pub(super) st: Mutex<State>,
    cv: Condvar,
}

/// Appelée par mpv (depuis un de ses fils) quand un lecteur a du nouveau à dessiner.
pub(super) unsafe extern "C" fn on_update(p: *mut c_void) {
    let s = unsafe { &*(p as *const Shared) };
    if let Ok(mut g) = s.st.lock() {
        g.wake = true;
    }
    s.cv.notify_one();
}

/// Paramètres du shader de composition (même disposition en HLSL et en GLSL).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Params {
    /// Homographie écran → image, une ligne par vec4.
    pub h: [[f32; 4]; 3],
    /// x = mélange (0 : lecteur 0), y = niveau, z = lecteur 0 visible, w = lecteur 1 visible.
    pub misc: [f32; 4],
    /// Grille 3 × 3, bord adouci et repères du réglage ; `wx[12].zw` = taille de l'écran.
    pub wx: [[f32; 4]; 13],
    /// Transition : x = forme (0 fondu enchaîné, 1 couleur, 2 pousser, 3 couvrir, 4 découvrir,
    /// 5 volet, 6 iris, 7 zoom), yz = sens du mouvement, w = 1 si le lecteur 1 est celui qui arrive.
    pub fx: [f32; 4],
    /// Couleur traversée (rgb, 0 à 1).
    pub fxc: [f32; 4],
    /// x = 1 : une couche est posée par-dessus l'image.
    pub ov: [f32; 4],
}

/// Contexte de rendu mpv d'un lecteur, tel que le voit le fil d'affichage.
pub(super) struct DeckRc {
    pub rc: Handle,
    /// Instance mpv du lecteur (pour son horloge).
    pub mpv: Handle,
    pub api: RenderApi,
    /// Une image attend d'être dessinée.
    has_frame: bool,
    /// Heure d'affichage voulue de cette image (µs, horloge mpv).
    target: Option<i64>,
    /// mpv annonce que cette image reproduit exactement la précédente (calage sur l'écran).
    repeat: bool,
    /// Le lecteur a déjà dessiné au moins une image (à redessiner après un changement de taille).
    drawn: bool,
}

impl DeckRc {
    pub fn new(rc: Handle, mpv: Handle, api: RenderApi) -> Self {
        Self {
            rc,
            mpv,
            api,
            has_frame: false,
            repeat: false,
            target: None,
            drawn: false,
        }
    }
}

/// Ce que chaque moteur graphique (Direct3D 11, OpenGL) sait faire.
pub(super) trait Backend {
    /// Nom de la carte graphique.
    fn gpu(&self) -> String;
    fn resize(&mut self, size: (u32, u32)) -> Result<(), String>;
    /// Attend que l'écran soit prêt à recevoir une image (Direct3D : objet d'attente de la chaîne).
    fn wait_ready(&mut self) {}
    /// Le lecteur `i` dessine son image courante dans sa texture.
    fn draw_deck(&mut self, i: usize, d: &DeckRc);
    /// Pose (ou retire) la couche d'habillage par-dessus l'image.
    fn set_overlay(&mut self, _img: Option<&OverlayImage>) {}
    fn compose(&mut self, p: &Params);
    /// Les images que mpv annonce répétées peuvent être sautées (ni dessin, ni composition, ni
    /// affichage) : l'écran garde l'image précédente. Faux par défaut.
    fn skip_repeats(&self) -> bool {
        false
    }
    /// Le lecteur `i` passe son image répétée sans la dessiner.
    fn skip_deck(&mut self, _i: usize, _d: &DeckRc) {}
    /// Attend le prochain rafraîchissement de l'écran, comme le fait `present`.
    fn wait_vsync(&mut self) {}
    /// `present` rend la main avant l'affichage de l'image (Direct3D) : en calage sur l'écran, la
    /// boucle attend alors le rafraîchissement avant de le signaler à mpv, comme pour une image
    /// sautée. Sinon mpv compterait deux rafraîchissements d'un seul. Faux par défaut.
    fn pace_after_present(&self) -> bool {
        false
    }
    /// Même composition, en petit, mise de côté pour être lue plus tard. Faux si elle n'a pas
    /// pu l'être (lectures précédentes encore en cours) : il faudra la refaire.
    fn compose_thumb(&mut self, p: &Params) -> bool;
    fn present(&mut self);
    /// Envoie les vignettes prêtes, sans jamais attendre la carte graphique.
    fn read_thumbs(&mut self, feed: &mut MonitorFeed);
    /// Des vignettes attendent encore d'être lues.
    fn thumbs_pending(&self) -> bool;
    /// Taille de l'image NDI (None : pas de sortie NDI, rien n'est réservé sur la carte).
    fn set_ndi_size(&mut self, size: Option<(u32, u32)>) -> Result<(), String>;
    /// Composition pour la sortie NDI, dans le rectangle `rect` (x, y, largeur, hauteur ; noir
    /// autour), mise de côté pour être lue plus tard. Faux si elle n'a pas pu l'être (lectures
    /// encore en cours).
    fn compose_ndi(&mut self, p: &Params, rect: (u32, u32, u32, u32)) -> bool;
    /// Confie les images NDI prêtes à la source, sans jamais attendre la carte graphique.
    fn read_ndi(&mut self, out: &NdiOut);
    fn ndi_pending(&self) -> bool;
}

/// Pointeur passé au fil d'affichage (les objets qu'il désigne restent valides jusqu'à son arrêt).
pub(super) struct SendPtr(pub isize);
unsafe impl Send for SendPtr {}

/// Façade de l'affichage, vue du moteur de sortie.
pub struct Screen {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Lecteurs mpv. Détruits après l'arrêt du fil d'affichage (qui libère leurs contextes de rendu).
    decks: Vec<Mpv>,
    /// Nom de la carte graphique utilisée.
    pub gpu: String,
    /// Objets à détruire sur le fil principal, après l'arrêt du fil d'affichage (surface macOS).
    #[allow(dead_code)]
    pub(super) keep: Option<Box<dyn std::any::Any>>,
}

impl Screen {
    /// Démarre le fil d'affichage. `setup` y crée le moteur graphique et les contextes de rendu mpv.
    pub(super) fn start<B, F>(
        size: (u32, u32),
        refresh_hz: f64,
        decks: Vec<Mpv>,
        setup: F,
    ) -> Result<Self, String>
    where
        B: Backend,
        F: FnOnce(&Arc<Shared>, &[(Handle, RenderApi)]) -> Result<(B, Vec<DeckRc>), String>
            + Send
            + 'static,
    {
        let mut links = Vec::new();
        for d in &decks {
            let api = d
                .render_api()
                .ok_or("cette libmpv ne propose pas l'API de rendu")?;
            links.push((SendPtr(d.raw() as isize), api));
        }
        let shared = Arc::new(Shared {
            st: Mutex::new(State {
                level: 1.0,
                mix: 0.0,
                fx: [0.0, -1.0, 0.0, 1.0],
                fxc: [1.0, 1.0, 1.0, 0.0],
                warp: super::warp::inverse(None),
                wx: super::warp::params(None, None),
                size: (size.0.max(1), size.1.max(1)),
                vsync_us: vsync_us(refresh_hz),
                shown: [false; DECKS],
                reveal: [false; DECKS],
                announce: [false; DECKS],
                monitor: None,
                ndi: None,
                overlay: None,
                overlay_on: false,
                dirty: true,
                wake: false,
                stop: false,
            }),
            cv: Condvar::new(),
        });
        let (tx, rx) = mpsc::channel::<Result<String, String>>();
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("sortie-affichage".into())
            .spawn(move || {
                let links: Vec<(Handle, RenderApi)> =
                    links.into_iter().map(|(p, a)| (p.0 as Handle, a)).collect();
                match setup(&sh, &links) {
                    Ok((backend, decks)) => {
                        let _ = tx.send(Ok(backend.gpu()));
                        run(sh, backend, decks);
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let mut screen = Self {
            shared,
            thread: Some(thread),
            decks,
            gpu: String::new(),
            keep: None,
        };
        match rx.recv() {
            Ok(Ok(gpu)) => {
                screen.gpu = gpu;
                Ok(screen)
            }
            Ok(Err(e)) => {
                if let Some(t) = screen.thread.take() {
                    let _ = t.join();
                }
                Err(e)
            }
            Err(_) => Err("le fil d'affichage s'est arrêté au démarrage".into()),
        }
    }

    pub fn deck(&self, i: usize) -> &Mpv {
        &self.decks[i]
    }

    /// Taille de l'image composée (pixels).
    pub fn size(&self) -> (u32, u32) {
        self.shared.st.lock().map(|s| s.size).unwrap_or((1, 1))
    }

    pub fn deck_count(&self) -> usize {
        self.decks.len()
    }

    fn with(&self, f: impl FnOnce(&mut State)) {
        if let Ok(mut g) = self.shared.st.lock() {
            f(&mut g);
            g.dirty = true;
        }
        self.shared.cv.notify_one();
    }

    /// Pose la couche d'habillage (None : la retire). Rendue avec l'image, le retour image et la sortie NDI.
    pub fn set_overlay(&self, img: Option<OverlayImage>) {
        self.with(|s| {
            s.overlay_on = img.is_some();
            s.overlay = Some(img);
        });
    }

    pub fn set_level(&self, v: f64) {
        self.with(|s| s.level = v.clamp(0.0, 1.0) as f32);
    }

    pub fn set_mix(&self, v: f64) {
        self.with(|s| s.mix = v.clamp(0.0, 1.0) as f32);
    }

    /// Forme de la transition qui va de l'autre lecteur vers `to`.
    pub fn set_fx(&self, t: &crate::protocol::Transition, to: usize) {
        let d = t.direction.vector();
        let c = t.color.map(|v| v as f32 / 255.0);
        self.with(|s| {
            s.fx = [t.shader_code(), d[0], d[1], if to == 1 { 1.0 } else { 0.0 }];
            s.fxc = [c[0], c[1], c[2], 0.0];
        });
    }

    pub fn set_warp(
        &self,
        geom: Option<&crate::protocol::WarpGeom>,
        guides: Option<&crate::protocol::WarpGuides>,
    ) {
        let m = super::warp::inverse(geom.map(|g| g.corners));
        let wx = super::warp::params(geom, guides);
        self.with(|s| {
            s.warp = m;
            s.wx = wx;
        });
    }

    pub fn resize(&self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            self.with(|s| s.size = (w, h));
        }
    }

    /// Lecteur visible ou masqué (noir).
    pub fn show(&self, deck: usize, on: bool) {
        self.with(|s| {
            s.shown[deck] = on;
            s.reveal[deck] = false;
            s.announce[deck] = on;
        });
    }

    /// Le lecteur s'affichera dès sa prochaine image (l'image précédente reste jusque-là).
    pub fn reveal(&self, deck: usize) {
        self.with(|s| {
            s.reveal[deck] = true;
            s.announce[deck] = true;
        });
    }

    pub fn monitor(&self, feed: Option<(MonitorFeed, Duration)>) {
        self.with(|s| s.monitor = Some(feed));
    }

    /// Sortie NDI : source et hauteur maximale de l'image (0 : celle de l'écran) ; None = arrêt.
    pub fn ndi(&self, out: Option<(NdiOut, NdiFormat)>) {
        self.with(|s| s.ndi = Some(out));
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.with(|s| s.stop = true);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // Les instances mpv sont détruites ensuite (champ `decks`).
    }
}

/// Boucle du fil d'affichage : dessine les lecteurs quand leur image est due, compose, affiche.
fn vsync_us(hz: f64) -> i64 {
    (1_000_000.0 / hz.clamp(24.0, 500.0)) as i64
}

fn run<B: Backend>(shared: Arc<Shared>, mut g: B, mut decks: Vec<DeckRc>) {
    // CUESTAR_DEBUG : une ligne de statistiques par seconde sur la sortie d'erreur.
    let debug = std::env::var_os("CUESTAR_DEBUG").is_some();
    let mut stat = (
        Instant::now(),
        [0u32; DECKS],
        [0u32; DECKS],
        0u32,
        [0i64; DECKS],
        0u32,
    );
    // Dernière image que mpv a annoncée répétée : il cale ses images sur l'écran.
    let mut last_repeat: Option<Instant> = None;
    let mut monitor: Option<(MonitorFeed, Duration)> = None;
    let mut next_thumb = Instant::now();
    // Une composition est partie à l'écran sans sa vignette (cadence du retour image dépassée).
    let mut thumb_late = false;
    let mut size = shared.st.lock().map(|s| s.size).unwrap_or((1, 1));
    // Sortie NDI : source, hauteur maximale, dernière image envoyée, image à refaire.
    let mut ndi: Option<(NdiOut, NdiFormat)> = None;
    let mut ndi_sent = Instant::now();
    let mut ndi_late = false;
    // Images affichées depuis la dernière image NDI (60 par seconde au plus, voir `NdiOut::every`).
    let mut ndi_skip = 0u32;

    loop {
        // Réglages du moment.
        let new_overlay: Option<Option<OverlayImage>>;
        let ((mut params, new_size, reveal, stop, mon, dirty, vsync_us), new_ndi) = {
            let Ok(mut s) = shared.st.lock() else { break };
            let w = s.warp;
            let p = Params {
                h: [
                    [w[0][0], w[0][1], w[0][2], 0.0],
                    [w[1][0], w[1][1], w[1][2], 0.0],
                    [w[2][0], w[2][1], w[2][2], 0.0],
                ],
                misc: [
                    s.mix,
                    s.level,
                    s.shown[0] as u8 as f32,
                    s.shown[1] as u8 as f32,
                ],
                wx: {
                    let mut wx = s.wx;
                    wx[12][2] = s.size.0 as f32;
                    wx[12][3] = s.size.1 as f32;
                    wx
                },
                fx: s.fx,
                fxc: s.fxc,
                ov: [s.overlay_on as u8 as f32, 0.0, 0.0, 0.0],
            };
            let r = (
                p,
                s.size,
                s.reveal,
                s.stop,
                s.monitor.take(),
                s.dirty,
                s.vsync_us,
            );
            let n = s.ndi.take();
            new_overlay = s.overlay.take();
            s.dirty = false;
            s.wake = false;
            (r, n)
        };
        if stop {
            break;
        }
        let mut dirty = dirty;
        if let Some(o) = new_overlay {
            g.set_overlay(o.as_ref());
            dirty = true;
        }
        if let Some(m) = mon {
            monitor = m;
            next_thumb = Instant::now();
            dirty = true;
        }
        let resized = new_size != size;
        if resized {
            match g.resize(new_size) {
                Ok(()) => size = new_size,
                Err(e) => eprintln!("{e}"),
            }
        }
        if let Some(n) = new_ndi {
            ndi = n;
            ndi_late = true;
            if let Err(e) = g.set_ndi_size(
                ndi.as_ref()
                    .map(|(_, f)| super::ndi::grab_size(size, f.size)),
            ) {
                star_core::log::warn(&format!("Sortie NDI : {e}"));
                ndi = None;
            }
        } else if resized {
            if let Some((_, f)) = &ndi {
                if let Err(e) = g.set_ndi_size(Some(super::ndi::grab_size(size, f.size))) {
                    star_core::log::warn(&format!("Sortie NDI : {e}"));
                    ndi = None;
                    let _ = g.set_ndi_size(None);
                }
            }
            ndi_late = true;
        }

        // Nouvelles images des lecteurs.
        let now = decks
            .first()
            .map(|d| unsafe { (d.api.time_us)(d.mpv) })
            .unwrap_or(0);
        for (di, d) in decks.iter_mut().enumerate() {
            let flags = unsafe { (d.api.update)(d.rc) };
            if flags & mpv::RENDER_UPDATE_FRAME != 0 {
                stat.2[di] += 1;
                d.has_frame = true;
                let mut info = FrameInfo::default();
                let ok = unsafe {
                    (d.api.get_info)(
                        d.rc,
                        RenderParam {
                            kind: mpv::RENDER_PARAM_NEXT_FRAME_INFO,
                            data: &mut info as *mut FrameInfo as *mut c_void,
                        },
                    )
                } >= 0;
                // L'en-tête de mpv annonce des µs, mais les versions récentes donnent des ns :
                // on garde l'unité qui tombe le plus près de l'horloge.
                let t = info.target_time;
                let t = if (t / 1000 - now).abs() < (t - now).abs() {
                    t / 1000
                } else {
                    t
                };
                d.target = (ok && info.flags & mpv::FRAME_INFO_PRESENT != 0 && t > 0).then_some(t);
                d.repeat = ok && info.flags & mpv::FRAME_INFO_REPEAT != 0;
                if d.repeat {
                    last_repeat = Some(Instant::now());
                }
            }
        }
        // Une image est due si son heure tombe avant le prochain rafraîchissement.
        let due: Vec<bool> = decks
            .iter()
            .map(|d| d.has_frame && d.target.map(|t| t <= now + vsync_us).unwrap_or(true))
            .collect();
        if !due.iter().any(|x| *x) && !dirty && !resized {
            // Rien à faire : on attend un lecteur, un réglage, ou l'heure de la prochaine image.
            let next = decks
                .iter()
                .filter(|d| d.has_frame)
                .filter_map(|d| d.target)
                .min();
            let mut wait = next
                .map(|t| Duration::from_micros((t - vsync_us - now).clamp(0, 100_000) as u64))
                .unwrap_or(Duration::from_millis(100));
            // Vignettes encore sur la carte : on repasse vite les chercher.
            if let Some((feed, every)) = &mut monitor {
                // Dernier changement sans vignette : le retour image resterait sur une image
                // périmée (dernière image d'un média alors que l'écran est passé au noir).
                if thumb_late {
                    let t = Instant::now();
                    if t >= next_thumb {
                        let p = thumb_params(&params);
                        if g.compose_thumb(&p) {
                            next_thumb = t + *every;
                            thumb_late = false;
                        } else {
                            // Pas de place : on réessaie dès qu'une lecture se libère.
                            wait = wait.min(Duration::from_millis(4));
                        }
                    } else {
                        wait = wait.min(next_thumb - t);
                    }
                }
                g.read_thumbs(feed);
                if g.thumbs_pending() {
                    wait = wait.min(Duration::from_millis(4));
                }
            }
            // Sortie NDI au repos : une image quand un récepteur arrive (ou qu'une image a été
            // sautée), puis une par seconde pour qu'un récepteur qui se connecte ait l'image.
            if let Some((out, f)) = &ndi {
                if out.connections() > 0
                    && (ndi_late || ndi_sent.elapsed() >= Duration::from_secs(1))
                {
                    let (p, rect) = ndi_params(&params, size, f);
                    if g.compose_ndi(&p, rect) {
                        ndi_late = false;
                        ndi_sent = Instant::now();
                    } else {
                        wait = wait.min(Duration::from_millis(4));
                    }
                } else if out.connections() == 0 {
                    ndi_late = true;
                }
                g.read_ndi(out);
                if g.ndi_pending() {
                    wait = wait.min(Duration::from_millis(4));
                }
                // Récepteurs surveillés même sans image à faire.
                wait = wait.min(Duration::from_millis(250));
            }
            if let Ok(s) = shared.st.lock() {
                let _ = shared
                    .cv
                    .wait_timeout_while(s, wait, |s| !s.wake && !s.dirty && !s.stop);
            }
            continue;
        }

        // Image répétée et rien d'autre à refaire : on ne dessine, ne compose ni n'affiche rien.
        // Le calage sur l'écran donne une image par rafraîchissement (144 par seconde pour un
        // média à 24) ; les redessiner coûte du GPU à la carte et à `WindowServer`.
        let monitor_idle = monitor
            .as_ref()
            .map_or(true, |_| !thumb_late && Instant::now() < next_thumb);
        let skip = g.skip_repeats()
            && !dirty
            && !resized
            && ndi.is_none()
            && monitor_idle
            && due.iter().any(|x| *x)
            && decks.iter().zip(&due).all(|(d, &u)| !u || d.repeat);
        // Direct3D : l'objet d'attente de la chaîne est un sémaphore, dont chaque attente prend un
        // jeton que seule une présentation rend. Attendre sans présenter (image sautée) le
        // viderait, et chaque image suivante attendrait 100 ms.
        if !skip {
            g.wait_ready();
        }
        let mut revealed = [false; DECKS];
        for (i, d) in decks.iter_mut().enumerate() {
            if skip && due[i] {
                g.skip_deck(i, d);
                stat.5 += 1;
                d.has_frame = false;
                d.target = None;
                d.repeat = false;
                continue;
            }
            if due[i] || (resized && d.drawn) {
                g.draw_deck(i, d);
                d.repeat = false;
                stat.1[i] += 1;
                if let Some(t) = d.target {
                    stat.4[i] = stat.4[i].max(now - t);
                }
                d.has_frame = false;
                d.target = None;
                d.drawn = true;
                revealed[i] = reveal[i];
            }
        }
        if revealed.iter().any(|x| *x) {
            if let Ok(mut s) = shared.st.lock() {
                for i in 0..DECKS {
                    if revealed[i] && s.reveal[i] {
                        s.reveal[i] = false;
                        s.shown[i] = true;
                        params.misc[2 + i] = 1.0;
                    }
                }
            }
        }
        if skip {
            g.wait_vsync();
        } else {
            g.compose(&params);
            if let Some((_, every)) = &monitor {
                if Instant::now() >= next_thumb {
                    // Ni le mapping ni ses repères ne vont dans le retour image.
                    let p = thumb_params(&params);
                    // Vignette sautée (lectures encore en cours) : refaite dès que possible, sinon
                    // le monitoring pourrait rester sur une image dépassée.
                    thumb_late = !g.compose_thumb(&p);
                    next_thumb = Instant::now() + *every;
                } else {
                    thumb_late = true;
                }
            }
            // Sortie NDI (droite ou avec le mapping), copiée seulement si quelqu'un la reçoit.
            if let Some((out, f)) = &ndi {
                if out.connections() > 0 {
                    ndi_skip += 1;
                    if ndi_late || ndi_skip >= out.every() {
                        let (p, rect) = ndi_params(&params, size, f);
                        ndi_late = !g.compose_ndi(&p, rect);
                        if !ndi_late {
                            ndi_sent = Instant::now();
                            ndi_skip = 0;
                        }
                    }
                } else {
                    ndi_late = true;
                }
            }
            g.present();
            stat.3 += 1;
            if g.pace_after_present()
                && last_repeat.is_some_and(|t| t.elapsed() < Duration::from_millis(500))
            {
                g.wait_vsync();
            }
            // Première image d'un média lancé : elle est partie vers l'écran (lecteur visible et mélangé).
            if let Ok(mut s) = shared.st.lock() {
                for i in 0..DECKS {
                    let weight = if i == 0 {
                        1.0 - params.misc[0]
                    } else {
                        params.misc[0]
                    };
                    if s.announce[i]
                        && params.misc[2 + i] > 0.5
                        && weight > 0.01
                        && decks.get(i).is_some_and(|d| d.drawn)
                    {
                        s.announce[i] = false;
                        super::emit(&crate::protocol::Event::OnScreen);
                    }
                }
            }
        }
        if debug && stat.0.elapsed() >= Duration::from_secs(1) {
            eprintln!(
                "rendus {:?} images reçues {:?} affichages {} sautées {} avance max µs {:?}",
                stat.1, stat.2, stat.3, stat.5, stat.4
            );
            stat = (
                Instant::now(),
                [0; DECKS],
                [0; DECKS],
                0,
                [i64::MIN / 2; DECKS],
                0,
            );
        }
        for d in &decks {
            unsafe { (d.api.report_swap)(d.rc) };
        }
        if let Some((feed, _)) = &mut monitor {
            g.read_thumbs(feed);
        }
        if let Some((out, _)) = &ndi {
            g.read_ndi(out);
        }
    }
    // Les contextes de rendu sont libérés ici, tant que le moteur graphique existe encore.
    for d in &decks {
        unsafe { (d.api.free)(d.rc) };
    }
    drop(g);
}

/// Paramètres du retour image (CURRENT, Monitoring) : l'image droite, sans le mapping 4 coins
/// ni ses repères (seule la taille de l'écran est gardée).
fn thumb_params(p: &Params) -> Params {
    let mut t = *p;
    let (w, h) = (t.wx[12][2], t.wx[12][3]);
    // Homographie écran → image remise à plat : sinon l'aperçu reste déformé par les 4 coins.
    t.h = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    t.wx = super::warp::params(None, None);
    t.wx[12][2] = w;
    t.wx[12][3] = h;
    // Lecture adoucie de la vignette (voir `samp` dans les shaders).
    t.wx[5][2] = 1.0;
    t
}

/// Paramètres de la sortie NDI et place de l'image dans l'image NDI : avec le mapping 4 coins
/// (sans les repères du réglage) ou droite comme le retour image ; lue adoucie quand elle est
/// réduite.
fn ndi_params(p: &Params, size: (u32, u32), f: &NdiFormat) -> (Params, (u32, u32, u32, u32)) {
    let rect = super::ndi::fit_rect(size, super::ndi::grab_size(size, f.size));
    let mut t = if f.mapping {
        let mut t = *p;
        // Ni poignées, ni contour, ni grille du réglage dans l'image envoyée.
        t.wx[11][2] = 0.0;
        t.wx[11][3] = -1.0;
        t.wx[12][0] = 0.0;
        t
    } else {
        thumb_params(p)
    };
    t.wx[5][2] = if rect.2 < size.0 & !1 || rect.3 < size.1 & !1 {
        1.0
    } else {
        0.0
    };
    (t, rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ndi_keeps_or_drops_the_mapping_never_the_guides() {
        let corners = [[0.1, 0.05], [0.9, 0.0], [1.0, 1.0], [0.0, 0.9]];
        let w = super::super::warp::inverse(Some(corners));
        let mut p = Params {
            h: [
                [w[0][0], w[0][1], w[0][2], 0.0],
                [w[1][0], w[1][1], w[1][2], 0.0],
                [w[2][0], w[2][1], w[2][2], 0.0],
            ],
            ..Default::default()
        };
        p.wx[11] = [0.0, 3.0, 1.0, 2.0];
        p.wx[12] = [1.0, 4.0, 1920.0, 1080.0];
        let (m, rect) = ndi_params(
            &p,
            (1920, 1080),
            &NdiFormat {
                size: None,
                mapping: true,
                fps: None,
            },
        );
        assert_eq!(m.h, p.h);
        assert_eq!(
            (m.wx[11][1], m.wx[11][2], m.wx[11][3], m.wx[12][0]),
            (3.0, 0.0, -1.0, 0.0)
        );
        assert_eq!((rect, m.wx[5][2]), ((0, 0, 1920, 1080), 0.0));
        let (s, rect) = ndi_params(
            &p,
            (1920, 1080),
            &NdiFormat {
                size: Some((1920, 1200)),
                mapping: false,
                fps: None,
            },
        );
        assert_eq!(s.h, thumb_params(&p).h);
        assert_eq!((rect, s.wx[5][2]), ((0, 60, 1920, 1080), 0.0));
        let (_, rect) = ndi_params(
            &p,
            (1920, 1080),
            &NdiFormat {
                size: Some((1280, 720)),
                mapping: false,
                fps: None,
            },
        );
        assert_eq!(rect, (0, 0, 1280, 720));
    }

    #[test]
    fn monitoring_thumbnail_is_never_mapped() {
        let corners = [[0.1, 0.05], [0.9, 0.0], [1.0, 1.0], [0.0, 0.9]];
        let w = super::super::warp::inverse(Some(corners));
        let mut p = Params {
            h: [
                [w[0][0], w[0][1], w[0][2], 0.0],
                [w[1][0], w[1][1], w[1][2], 0.0],
                [w[2][0], w[2][1], w[2][2], 0.0],
            ],
            ..Default::default()
        };
        p.wx[12][2] = 1920.0;
        p.wx[12][3] = 1080.0;
        let t = thumb_params(&p);
        assert_eq!(
            t.h,
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0]
            ]
        );
        let mut neutral = super::super::warp::params(None, None);
        neutral[12][2] = 1920.0;
        neutral[12][3] = 1080.0;
        neutral[5][2] = 1.0;
        assert_eq!(t.wx, neutral);
    }
}
