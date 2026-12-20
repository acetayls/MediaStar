//! Sortie NDI : l'image composée de la sortie est aussi envoyée sur le réseau, comme une
//! source NDI que les mélangeurs, logiciels de streaming et moniteurs voient tout seuls.
//!
//! La bibliothèque NDI (gratuite, NDI SDK / NDI Runtime) est chargée à l'exécution, comme
//! libmpv : sans elle, CueStar marche comme avant et la régie dit où la trouver.
//! NDI® is a registered trademark of Vizrt NDI AB — https://ndi.video
//!
//! L'image est lue sur la carte graphique sans attendre (voir `screen`), puis un fil dédié
//! l'envoie : si le réseau ou la compression ne suivent pas, des images NDI sont sautées,
//! jamais la sortie ralentie.

use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Adresse donnée pour télécharger NDI (licence : lien vers ndi.video là où NDI apparaît).
pub const NDI_URL: &str = "https://ndi.video";

/// Début du message quand aucune bibliothèque NDI n'a été trouvée (la régie dit alors « NDI
/// n'est pas installé » ; pour toute autre erreur, elle dit que NDI n'a pas pu démarrer).
pub const NOT_FOUND: &str = "bibliothèque NDI introuvable";

/// Cadence NDI la plus haute : au-delà, la copie de l'image et la compression coûtent sans
/// rien apporter aux récepteurs (un écran 120 ou 144 Hz envoie une image sur 2 ou 3).
const MAX_FPS: f64 = 60.5;

#[repr(C)]
struct SendCreate {
    p_ndi_name: *const c_char,
    p_groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
struct VideoFrameV2 {
    xres: c_int,
    yres: c_int,
    four_cc: u32,
    frame_rate_n: c_int,
    frame_rate_d: c_int,
    picture_aspect_ratio: f32,
    frame_format_type: c_int,
    timecode: i64,
    p_data: *const u8,
    line_stride_in_bytes: c_int,
    p_metadata: *const c_char,
    timestamp: i64,
}

const fn fourcc(s: &[u8; 4]) -> u32 {
    s[0] as u32 | (s[1] as u32) << 8 | (s[2] as u32) << 16 | (s[3] as u32) << 24
}
const FOURCC_BGRX: u32 = fourcc(b"BGRX");
const FOURCC_RGBX: u32 = fourcc(b"RGBX");
const FRAME_PROGRESSIVE: c_int = 1;
const TIMECODE_SYNTHESIZE: i64 = i64::MAX;

type Instance = *mut c_void;

struct Lib {
    send_create: unsafe extern "C" fn(*const SendCreate) -> Instance,
    send_destroy: unsafe extern "C" fn(Instance),
    send_video_v2: unsafe extern "C" fn(Instance, *const VideoFrameV2),
    send_get_no_connections: unsafe extern "C" fn(Instance, u32) -> c_int,
    version: String,
    _lib: Library,
}

/// Emplacements essayés : le dossier donné par le NDI Runtime ou le SDK (variables
/// NDI_RUNTIME_DIR_V6 / V5), à côté de CueStar (comme libmpv), puis les dossiers d'installation.
/// Sous Windows, jamais par son seul nom : Windows chercherait aussi dans le dossier courant et
/// le PATH, où une DLL piégée posée à côté d'un projet serait chargée.
fn candidates() -> Vec<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        if cfg!(target_arch = "aarch64") {
            &["Processing.NDI.Lib.arm64.dll"]
        } else {
            &["Processing.NDI.Lib.x64.dll"]
        }
    } else if cfg!(target_os = "macos") {
        &["libndi.dylib", "libndi_advanced.dylib"]
    } else {
        &["libndi.so.6", "libndi.so.5", "libndi.so"]
    };
    let mut out = Vec::new();
    for var in ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5"] {
        if let Some(dir) = std::env::var_os(var) {
            for n in names {
                out.push(PathBuf::from(&dir).join(n));
            }
        }
    }
    let mut lib = super::mpv::library_candidates(names);
    // Dossiers d'installation (sous Windows, la variable du Runtime suffit d'habitude).
    if cfg!(windows) {
        let pf = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        };
        for base in [
            pf.join(r"NDI\NDI 6 Runtime\v6"),
            pf.join(r"NDI\NDI 6 SDK\Bin").join(arch),
            pf.join(r"NDI\NDI 5 Runtime\v5"),
        ] {
            for n in names {
                lib.push(base.join(n));
            }
        }
    } else if cfg!(target_os = "macos") {
        // /opt/homebrew/lib et /usr/local/lib sont déjà dans la liste de libmpv.
        for base in [
            "/Library/NDI SDK for Apple/lib/macOS",
            "/Library/NDI Advanced SDK for Apple/lib/macOS",
            "/Library/NDI Runtime",
        ] {
            for n in names {
                lib.push(PathBuf::from(base).join(n));
            }
        }
        // NDI Tools n'installe pas la bibliothèque dans un dossier système : elle est dans les
        // Frameworks de ses plugins (relevé sur un Mac avec NDI Tools, 15/12/2026).
        for base in [
            "/Library/CoreMediaIO/Plug-Ins/DAL/NDIVideoOut.plugin/Contents/Frameworks",
            "/Library/Audio/Plug-Ins/HAL/NDIAudio.driver/Contents/Frameworks",
            "/Library/Application Support/Adobe/Common/Plug-ins/7.0/MediaCore/NDI_Transmit_AdobeCC.bundle/Contents/Frameworks",
        ] {
            for n in names {
                lib.push(PathBuf::from(base).join(n));
            }
        }
    }
    out.extend(lib);
    // Windows : chemins complets seulement (la liste de libmpv garde le nom seul en mise au point).
    if cfg!(windows) {
        out.retain(|p| p.is_absolute());
    }
    out
}

fn load() -> Result<Lib, String> {
    let mut tried = Vec::new();
    let mut failure = None;
    for p in candidates() {
        let Ok(l) = (unsafe { Library::new(&p) }) else {
            tried.push(p.display().to_string());
            continue;
        };
        // Une bibliothèque trouvée mais inutilisable (ancienne version, symbole absent) n'arrête
        // pas la recherche : un autre emplacement peut avoir la bonne.
        match unsafe { open(l, &p) } {
            Ok(lib) => return Ok(lib),
            Err(e) => failure = Some(e),
        }
    }
    Err(failure.unwrap_or_else(|| format!("{NOT_FOUND} (essayé : {})", tried.join(", "))))
}

/// Démarre la bibliothèque NDI `l` (chargée depuis `p`) et lit ses fonctions.
unsafe fn open(l: Library, p: &std::path::Path) -> Result<Lib, String> {
    let sym = |n: &[u8]| -> Result<*const c_void, String> {
        l.get::<*const c_void>(n)
            .map(|s| *s)
            .map_err(|e| format!("{} : {e}", p.display()))
    };
    let initialize: unsafe extern "C" fn() -> bool =
        std::mem::transmute(sym(b"NDIlib_initialize\0")?);
    let supported: unsafe extern "C" fn() -> bool =
        std::mem::transmute(sym(b"NDIlib_is_supported_CPU\0")?);
    let version: unsafe extern "C" fn() -> *const c_char =
        std::mem::transmute(sym(b"NDIlib_version\0")?);
    // Toutes les fonctions lues avant de démarrer la bibliothèque.
    let send_create = std::mem::transmute::<
        *const c_void,
        unsafe extern "C" fn(*const SendCreate) -> Instance,
    >(sym(b"NDIlib_send_create\0")?);
    let send_destroy = std::mem::transmute::<*const c_void, unsafe extern "C" fn(Instance)>(sym(
        b"NDIlib_send_destroy\0",
    )?);
    let send_video_v2 = std::mem::transmute::<
        *const c_void,
        unsafe extern "C" fn(Instance, *const VideoFrameV2),
    >(sym(b"NDIlib_send_send_video_v2\0")?);
    let send_get_no_connections = std::mem::transmute::<
        *const c_void,
        unsafe extern "C" fn(Instance, u32) -> c_int,
    >(sym(b"NDIlib_send_get_no_connections\0")?);
    if !supported() {
        return Err("NDI : processeur non pris en charge (SSE4.2 requis)".into());
    }
    if !initialize() {
        return Err("NDI : la bibliothèque n'a pas pu démarrer".into());
    }
    let v = version();
    let version = if v.is_null() {
        String::new()
    } else {
        CStr::from_ptr(v).to_string_lossy().into_owned()
    };
    Ok(Lib {
        send_create,
        send_destroy,
        send_video_v2,
        send_get_no_connections,
        version,
        _lib: l,
    })
}

/// Bibliothèque NDI, chargée une fois (jamais déchargée : le SDK le déconseille).
fn lib() -> Result<&'static Lib, String> {
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();
    LIB.get_or_init(load).as_ref().map_err(|e| e.clone())
}

/// Image confiée au fil d'envoi : pixels déjà à l'endroit, 4 octets par point, sans marge.
struct Frame {
    w: usize,
    h: usize,
    bgra: bool,
    data: Vec<u8>,
}

struct Shared {
    /// (image en attente, arrêt demandé).
    st: Mutex<(Option<Frame>, bool)>,
    cv: Condvar,
    /// Tampons rendus par le fil d'envoi, réutilisés pour éviter une grosse allocation par image.
    pool: Mutex<Vec<Vec<u8>>>,
    /// Récepteurs connectés (-1 tant que l'envoi n'a pas démarré).
    connections: AtomicI32,
    /// Cadence annoncée (numérateur, dénominateur) et une image de l'écran sur `every` envoyée.
    rate_n: AtomicI32,
    rate_d: AtomicI32,
    every: AtomicU32,
    /// Cadence choisie (numérateur, dénominateur ; 0 : celle de l'écran) : le fil d'envoi tient
    /// alors sa propre horloge et renvoie la dernière image si aucune nouvelle n'est arrivée.
    fixed_n: AtomicI32,
    fixed_d: AtomicI32,
}

struct Guard {
    shared: Arc<Shared>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(mut g) = self.shared.st.lock() {
            g.1 = true;
        }
        self.shared.cv.notify_one();
    }
}

/// Noms des sources NDI encore en service (jusqu'à `send_destroy`) : une nouvelle source du
/// même nom attend que l'ancienne soit partie, sinon les récepteurs verraient « (2) » ou une
/// coupure.
static LIVE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LIVE_CV: Condvar = Condvar::new();

fn wait_gone(name: &str, max: Duration) {
    let Ok(g) = LIVE.lock() else { return };
    let _ = LIVE_CV.wait_timeout_while(g, max, |v| v.iter().any(|n| n == name));
}

fn set_live(name: &str, on: bool) {
    if let Ok(mut v) = LIVE.lock() {
        if on {
            v.push(name.to_string());
        } else if let Some(i) = v.iter().position(|n| n == name) {
            v.remove(i);
        }
    }
    LIVE_CV.notify_all();
}

/// Source NDI de la sortie. Les copies partagent la même source ; elle s'arrête avec la dernière.
#[derive(Clone)]
pub struct NdiOut {
    guard: Arc<Guard>,
    /// Nom complet vu sur le réseau (« MACHINE (CueStar) »).
    pub source: String,
    /// Nom donné à la source (« CueStar »).
    pub name: String,
    pub version: String,
}

/// Nom de la source pour un nom saisi (vide : « CueStar Extended »).
pub fn source_name(name: &str) -> &str {
    if name.trim().is_empty() {
        "CueStar Extended"
    } else {
        name.trim()
    }
}

/// Une image de l'écran sur combien envoyer, et cadence annoncée, pour un écran à `hz` :
/// 60 images par seconde au plus.
pub fn rate_for(hz: f64) -> (u32, (i32, i32)) {
    let hz = if hz.is_finite() && hz >= 1.0 {
        hz
    } else {
        60.0
    };
    let every = (hz / MAX_FPS).ceil().max(1.0) as u32;
    (every, frame_rate(hz / every as f64))
}

/// Cadence choisie `fps` sur un écran à `hz` : une image de l'écran sur combien lire pour en
/// avoir au moins autant que d'images NDI à envoyer.
pub fn every_for(hz: f64, fps: (i32, i32)) -> u32 {
    let hz = if hz.is_finite() && hz >= 1.0 {
        hz
    } else {
        60.0
    };
    let f = fps.0 as f64 / fps.1.max(1) as f64;
    if f <= 0.0 {
        1
    } else {
        ((hz + 0.01) / f).floor().max(1.0) as u32
    }
}

/// Cadence annoncée (numérateur, dénominateur) d'après la fréquence de l'écran de sortie.
pub fn frame_rate(hz: f64) -> (i32, i32) {
    for (n, d) in [(24000, 1001), (30000, 1001), (60000, 1001), (120000, 1001)] {
        if (hz - n as f64 / d as f64).abs() < 0.02 {
            return (n, d);
        }
    }
    let hz = if hz.is_finite() && hz >= 1.0 {
        hz
    } else {
        60.0
    };
    ((hz * 1000.0).round() as i32, 1000)
}

/// Nom de la machine, comme NDI le met devant le nom de la source.
fn host_name() -> String {
    #[cfg(unix)]
    {
        // HOSTNAME n'est presque jamais exporté sous macOS et Linux : on demande au système.
        extern "C" {
            fn gethostname(name: *mut c_char, len: usize) -> c_int;
        }
        let mut buf = [0 as c_char; 256];
        if unsafe { gethostname(buf.as_mut_ptr(), buf.len() - 1) } == 0 {
            let s = unsafe { CStr::from_ptr(buf.as_ptr()) }
                .to_string_lossy()
                .into_owned();
            // NDI montre le nom court (sans « .local » ni domaine).
            let short = s.split('.').next().unwrap_or("").to_string();
            if !short.is_empty() {
                return short;
            }
        }
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
}

impl NdiOut {
    /// Crée la source NDI `name` et son fil d'envoi, pour un écran à `hz` images par seconde.
    pub fn start(name: &str, hz: f64) -> Result<Self, String> {
        let lib = lib()?;
        let name = source_name(name);
        let cname = CString::new(name).map_err(|_| "NDI : nom invalide".to_string())?;
        // L'ancienne source du même nom (sortie refaite, NDI recoché) part d'abord.
        wait_gone(name, Duration::from_secs(2));
        let create = SendCreate {
            p_ndi_name: cname.as_ptr(),
            p_groups: std::ptr::null(),
            clock_video: false,
            clock_audio: false,
        };
        let inst = unsafe { (lib.send_create)(&create) };
        if inst.is_null() {
            return Err("NDI : la source n'a pas pu être créée".into());
        }
        let shared = Arc::new(Shared {
            st: Mutex::new((None, false)),
            cv: Condvar::new(),
            pool: Mutex::new(Vec::new()),
            connections: AtomicI32::new(0),
            rate_n: AtomicI32::new(60),
            rate_d: AtomicI32::new(1),
            every: AtomicU32::new(1),
            fixed_n: AtomicI32::new(0),
            fixed_d: AtomicI32::new(1),
        });
        let rx = shared.clone();
        let inst_addr = inst as usize;
        set_live(name, true);
        let live = name.to_string();
        std::thread::Builder::new()
            .name("sortie-ndi".into())
            .spawn(move || {
                send_loop(lib, inst_addr as Instance, rx);
                set_live(&live, false);
            })
            .map_err(|e| {
                unsafe { (lib.send_destroy)(inst) };
                set_live(name, false);
                format!("NDI : {e}")
            })?;
        let host = host_name();
        let source = if host.is_empty() {
            name.to_string()
        } else {
            format!("{} ({name})", host.to_uppercase())
        };
        let out = Self {
            guard: Arc::new(Guard { shared }),
            source,
            name: name.to_string(),
            version: lib.version.clone(),
        };
        out.set_rate(hz);
        Ok(out)
    }

    /// Cadence choisie dans les Préférences (None : celle de l'écran), puis `set_rate`.
    pub fn set_fixed(&self, fps: Option<(i32, i32)>, hz: f64) {
        let sh = &self.guard.shared;
        let (n, d) = fps.filter(|r| r.0 > 0 && r.1 > 0).unwrap_or((0, 1));
        sh.fixed_n.store(n, Ordering::Relaxed);
        sh.fixed_d.store(d, Ordering::Relaxed);
        sh.cv.notify_one();
        self.set_rate(hz);
    }

    /// Images par seconde envoyées.
    pub fn fps(&self) -> f64 {
        let sh = &self.guard.shared;
        sh.rate_n.load(Ordering::Relaxed) as f64 / sh.rate_d.load(Ordering::Relaxed).max(1) as f64
    }

    /// Fréquence de l'écran de sortie changée : cadence NDI recalculée (celle de l'écran,
    /// 60 i/s au plus, ou la cadence choisie).
    pub fn set_rate(&self, hz: f64) {
        let sh = &self.guard.shared;
        let fixed = (
            sh.fixed_n.load(Ordering::Relaxed),
            sh.fixed_d.load(Ordering::Relaxed).max(1),
        );
        let (every, (n, d)) = if fixed.0 > 0 {
            (every_for(hz, fixed), fixed)
        } else {
            rate_for(hz)
        };
        sh.every.store(every, Ordering::Relaxed);
        sh.rate_n.store(n, Ordering::Relaxed);
        sh.rate_d.store(d, Ordering::Relaxed);
    }

    /// Une image de l'écran sur combien envoyer en NDI.
    pub fn every(&self) -> u32 {
        self.guard.shared.every.load(Ordering::Relaxed).max(1)
    }

    /// Récepteurs connectés en ce moment.
    pub fn connections(&self) -> i32 {
        self.guard.shared.connections.load(Ordering::Relaxed).max(0)
    }

    /// Copie l'image lue sur la carte graphique (`pitch` octets par ligne, retournée si `flip`)
    /// et la confie au fil d'envoi, à la place de celle qui n'est pas encore partie.
    pub fn send(&self, w: usize, h: usize, pitch: usize, bgra: bool, flip: bool, src: &[u8]) {
        if w == 0 || h == 0 || src.len() < pitch * (h - 1) + w * 4 {
            return;
        }
        let sh = &self.guard.shared;
        // Le fil d'envoi n'a pas encore pris l'image précédente (réseau ou compression en
        // retard) : celle-ci est sautée sans être copiée, la sortie ne paie rien pour elle.
        if sh.st.lock().is_ok_and(|g| g.0.is_some()) {
            return;
        }
        let row = w * 4;
        let mut data = sh
            .pool
            .lock()
            .ok()
            .and_then(|mut p| p.pop())
            .unwrap_or_default();
        data.resize(row * h, 0);
        if !flip && pitch == row {
            // Lignes jointives (cas courant sous Direct3D) : une seule copie.
            data.copy_from_slice(&src[..row * h]);
        } else {
            for y in 0..h {
                let sy = if flip { h - 1 - y } else { y };
                data[y * row..(y + 1) * row].copy_from_slice(&src[sy * pitch..sy * pitch + row]);
            }
        }
        let old = match sh.st.lock() {
            Ok(mut g) => g.0.replace(Frame { w, h, bgra, data }),
            Err(_) => None,
        };
        sh.cv.notify_one();
        if let (Some(f), Ok(mut p)) = (old, sh.pool.lock()) {
            if p.len() < 3 {
                p.push(f.data);
            }
        }
    }
}

fn send_loop(lib: &'static Lib, inst: Instance, sh: Arc<Shared>) {
    // Cadence choisie : dernière image envoyée (renvoyée si rien de neuf) et heure de la suivante.
    let mut last: Option<Frame> = None;
    let mut next = Instant::now();
    loop {
        let fixed = (
            sh.fixed_n.load(Ordering::Relaxed),
            sh.fixed_d.load(Ordering::Relaxed).max(1),
        );
        let frame = {
            let Ok(g) = sh.st.lock() else { break };
            let g = if fixed.0 > 0 {
                // Horloge propre : on attend l'heure de l'image, quoi qu'il arrive entre-temps.
                let wait = next.saturating_duration_since(Instant::now());
                let Ok((g, _)) = sh
                    .cv
                    .wait_timeout_while(g, wait, |g| !g.1 && Instant::now() < next)
                else {
                    break;
                };
                g
            } else {
                // Réveil régulier pour tenir à jour le nombre de récepteurs.
                let Ok((g, _)) = sh
                    .cv
                    .wait_timeout_while(g, Duration::from_millis(500), |g| g.0.is_none() && !g.1)
                else {
                    break;
                };
                g
            };
            let mut g = g;
            if g.1 {
                break;
            }
            g.0.take()
        };
        if fixed.0 > 0 {
            let period = Duration::from_secs_f64(fixed.1 as f64 / fixed.0 as f64);
            let now = Instant::now();
            if now >= next {
                next += period;
                // Trop de retard (machine occupée, cadence changée) : on repart de maintenant.
                if next + period < now {
                    next = now + period;
                }
                if let Some(f) = frame {
                    if let Some(old) = last.replace(f) {
                        recycle(&sh, old.data);
                    }
                }
                // Personne ne regarde : rien à compresser ni à envoyer.
                if let (Some(f), true) = (&last, sh.connections.load(Ordering::Relaxed) > 0) {
                    send_frame(lib, inst, f, fixed);
                }
            } else if let Some(f) = frame {
                // Réveil avant l'heure (réglage changé) : l'image attend la prochaine échéance.
                if let Some(old) = last.replace(f) {
                    recycle(&sh, old.data);
                }
            }
        } else {
            if let Some(old) = last.take() {
                recycle(&sh, old.data);
            }
            next = Instant::now();
            if let Some(f) = frame {
                let rate = (
                    sh.rate_n.load(Ordering::Relaxed),
                    sh.rate_d.load(Ordering::Relaxed),
                );
                send_frame(lib, inst, &f, rate);
                recycle(&sh, f.data);
            }
        }
        let n = unsafe { (lib.send_get_no_connections)(inst, 0) };
        sh.connections.store(n, Ordering::Relaxed);
    }
    unsafe { (lib.send_destroy)(inst) };
}

fn recycle(sh: &Shared, data: Vec<u8>) {
    if let Ok(mut p) = sh.pool.lock() {
        if p.len() < 3 {
            p.push(data);
        }
    }
}

fn send_frame(lib: &'static Lib, inst: Instance, f: &Frame, rate: (i32, i32)) {
    let v = VideoFrameV2 {
        xres: f.w as c_int,
        yres: f.h as c_int,
        four_cc: if f.bgra { FOURCC_BGRX } else { FOURCC_RGBX },
        frame_rate_n: rate.0,
        frame_rate_d: rate.1,
        picture_aspect_ratio: 0.0,
        frame_format_type: FRAME_PROGRESSIVE,
        timecode: TIMECODE_SYNTHESIZE,
        p_data: f.data.as_ptr(),
        line_stride_in_bytes: (f.w * 4) as c_int,
        p_metadata: std::ptr::null(),
        timestamp: 0,
    };
    // Envoi synchrone : le tampon peut être rendu (ou renvoyé) juste après.
    unsafe { (lib.send_video_v2)(inst, &v) };
}

/// Taille de l'image NDI : celle de l'écran de sortie, ou la taille personnalisée (en nombres
/// pairs, 2 au moins).
pub fn grab_size(out: (u32, u32), custom: Option<(u32, u32)>) -> (u32, u32) {
    let (w, h) = custom.unwrap_or(out);
    (w.max(2) & !1, h.max(2) & !1)
}

/// Place de l'image de la sortie dans l'image NDI (x, y, largeur, hauteur) : mise à l'échelle
/// sans déformation, centrée, bandes noires sur les côtés ou en haut et en bas au besoin.
pub fn fit_rect(out: (u32, u32), grab: (u32, u32)) -> (u32, u32, u32, u32) {
    let (ow, oh) = (out.0.max(1) as u64, out.1.max(1) as u64);
    let (gw, gh) = (grab.0 as u64, grab.1 as u64);
    let (w, h) = if ow * gh > oh * gw {
        (gw, (oh * gw / ow).max(1))
    } else {
        ((ow * gh / oh).max(1), gh)
    };
    // Une différence d'un pixel n'est pas une bande : l'image remplit alors tout.
    let (w, h) = (
        if gw - w <= 1 { gw } else { w },
        if gh - h <= 1 { gh } else { h },
    );
    (
        ((gw - w) / 2) as u32,
        ((gh - h) / 2) as u32,
        w as u32,
        h as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_layout_matches_the_sdk() {
        // 64 bits : 4 int, float, int, int64, pointeur, int (+4 de bourrage), pointeur, int64.
        if cfg!(target_pointer_width = "64") {
            assert_eq!(std::mem::size_of::<VideoFrameV2>(), 72);
            assert_eq!(std::mem::offset_of!(VideoFrameV2, timecode), 32);
            assert_eq!(std::mem::offset_of!(VideoFrameV2, p_data), 40);
            assert_eq!(std::mem::offset_of!(VideoFrameV2, p_metadata), 56);
            assert_eq!(std::mem::size_of::<SendCreate>(), 24);
        }
        assert_eq!(FOURCC_BGRX, u32::from_le_bytes(*b"BGRX"));
    }

    #[test]
    fn sans_bibliotheque_ndi_un_message_clair() {
        // Machine sans NDI (cas courant) : pas de panique, une erreur qui dit quoi faire.
        if let Err(e) = lib() {
            assert!(e.contains("NDI"), "{e}");
            assert!(NdiOut::start("Essai", 60.0).is_err());
            assert!(
                e.starts_with(NOT_FOUND) || !e.contains("introuvable"),
                "{e}"
            );
            // Rechargement : même réponse, sans nouvel essai de chargement.
            assert_eq!(lib().err(), Some(e));
        }
    }

    #[test]
    fn rates_and_sizes() {
        assert_eq!(frame_rate(59.94), (60000, 1001));
        assert_eq!(frame_rate(50.0), (50000, 1000));
        assert_eq!(frame_rate(0.0), (60000, 1000));
        assert_eq!(grab_size((1920, 1080), None), (1920, 1080));
        assert_eq!(grab_size((1921, 1081), None), (1920, 1080));
        assert_eq!(grab_size((1920, 1080), Some((1280, 720))), (1280, 720));
        assert_eq!(fit_rect((1920, 1080), (1280, 720)), (0, 0, 1280, 720));
        assert_eq!(fit_rect((1920, 1080), (1920, 1200)), (0, 60, 1920, 1080));
        assert_eq!(fit_rect((1024, 768), (1920, 1080)), (240, 0, 1440, 1080));
        assert_eq!(fit_rect((1366, 768), (1920, 1080)), (0, 0, 1920, 1080));
        // 60 images par seconde au plus.
        assert_eq!(rate_for(60.0), (1, (60000, 1000)));
        assert_eq!(rate_for(59.94), (1, (60000, 1001)));
        assert_eq!(rate_for(50.0), (1, (50000, 1000)));
        assert_eq!(rate_for(120.0), (2, (60000, 1000)));
        assert_eq!(rate_for(119.88), (2, (60000, 1001)));
        assert_eq!(rate_for(144.0), (3, (48000, 1000)));
        assert_eq!(rate_for(f64::NAN), (1, (60000, 1000)));
        assert_eq!(every_for(60.0, (25, 1)), 2);
        assert_eq!(every_for(60.0, (50, 1)), 1);
        assert_eq!(every_for(59.94, (60000, 1001)), 1);
        assert_eq!(every_for(120.0, (60, 1)), 2);
        assert_eq!(every_for(144.0, (25, 1)), 5);
        assert_eq!(every_for(50.0, (60, 1)), 1);
        assert_eq!(source_name("  "), "CueStar Extended");
        assert_eq!(source_name(" Scène "), "Scène");
    }

    #[test]
    fn nom_de_machine_connu() {
        // Linux, macOS : lu auprès du système, même sans variable HOSTNAME.
        if cfg!(unix) {
            assert!(!host_name().is_empty());
        }
    }

    #[test]
    fn nouvelle_source_attend_l_ancienne_du_meme_nom() {
        set_live("essai-attente", true);
        let t = std::time::Instant::now();
        let h = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            set_live("essai-attente", false);
        });
        wait_gone("essai-attente", Duration::from_secs(5));
        assert!(t.elapsed() >= Duration::from_millis(90));
        assert!(t.elapsed() < Duration::from_secs(4));
        h.join().unwrap();
        // Autre nom : pas d'attente.
        let t = std::time::Instant::now();
        wait_gone("autre-nom", Duration::from_secs(5));
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn windows_jamais_par_le_seul_nom() {
        if cfg!(windows) {
            assert!(candidates().iter().all(|p| p.is_absolute()));
        }
    }
}
