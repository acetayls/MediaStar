//! NDI sans SDK à la compilation : la bibliothèque NDI (NDI Tools ou NDI Runtime, gratuits) est
//! chargée à l'exécution, comme libmpv. Sans elle, l'appli démarre et dit où la trouver.
//! NDI® is a registered trademark of Vizrt NDI AB — https://ndi.video
//!
//! - [`Sender`] : une source NDI à laquelle on confie des images BGRA.
//! - [`Finder`] : liste des sources NDI vues sur le réseau.
//! - [`Receiver`] : reçoit la vidéo d'une source (images BGRA).
//!
//! Ne dépend d'aucune appli : CueStar Extended et pptStar l'utilisent, CueStar garde son propre
//! code NDI (sortie) tant qu'on n'a pas décidé de les réunir.

#![allow(clippy::missing_transmute_annotations)]

use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::OnceLock;

pub const NDI_URL: &str = "https://ndi.video";
pub const NOT_FOUND: &str = "bibliothèque NDI introuvable";

type Instance = *mut c_void;

#[repr(C)]
struct SourceT {
    name: *const c_char,
    url: *const c_char,
}

#[repr(C)]
struct SendCreate {
    name: *const c_char,
    groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
struct FindCreate {
    show_local_sources: bool,
    groups: *const c_char,
    extra_ips: *const c_char,
}

#[repr(C)]
struct RecvCreateV3 {
    source: SourceT,
    color_format: c_int,
    bandwidth: c_int,
    allow_video_fields: bool,
    recv_name: *const c_char,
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
    data: *const u8,
    line_stride: c_int,
    metadata: *const c_char,
    timestamp: i64,
}

#[repr(C)]
struct AudioFrameV2 {
    sample_rate: c_int,
    no_channels: c_int,
    no_samples: c_int,
    timecode: i64,
    data: *const f32,
    channel_stride: c_int,
    metadata: *const c_char,
    timestamp: i64,
}

#[repr(C)]
struct MetadataFrame {
    length: c_int,
    timecode: i64,
    data: *mut c_char,
}

const fn fourcc(s: &[u8; 4]) -> u32 {
    s[0] as u32 | (s[1] as u32) << 8 | (s[2] as u32) << 16 | (s[3] as u32) << 24
}
const FOURCC_BGRA: u32 = fourcc(b"BGRA");
const FOURCC_BGRX: u32 = fourcc(b"BGRX");
const FRAME_PROGRESSIVE: c_int = 1;
const TIMECODE_SYNTHESIZE: i64 = i64::MAX;
const COLOR_BGRX_BGRA: c_int = 0;
const BANDWIDTH_HIGHEST: c_int = 100;
const FRAME_VIDEO: c_int = 1;
const FRAME_AUDIO: c_int = 2;

struct Lib {
    send_create: unsafe extern "C" fn(*const SendCreate) -> Instance,
    send_destroy: unsafe extern "C" fn(Instance),
    send_video: unsafe extern "C" fn(Instance, *const VideoFrameV2),
    send_audio: unsafe extern "C" fn(Instance, *const AudioFrameV2),
    send_connections: unsafe extern "C" fn(Instance, u32) -> c_int,
    find_create: unsafe extern "C" fn(*const FindCreate) -> Instance,
    find_destroy: unsafe extern "C" fn(Instance),
    find_wait: unsafe extern "C" fn(Instance, u32) -> bool,
    find_sources: unsafe extern "C" fn(Instance, *mut u32) -> *const SourceT,
    recv_create: unsafe extern "C" fn(*const RecvCreateV3) -> Instance,
    recv_destroy: unsafe extern "C" fn(Instance),
    recv_capture: unsafe extern "C" fn(
        Instance,
        *mut VideoFrameV2,
        *mut AudioFrameV2,
        *mut MetadataFrame,
        u32,
    ) -> c_int,
    recv_free_video: unsafe extern "C" fn(Instance, *const VideoFrameV2),
    recv_free_audio: unsafe extern "C" fn(Instance, *const AudioFrameV2),
    recv_connections: unsafe extern "C" fn(Instance) -> c_int,
    version: String,
    _lib: Library,
}

// Les pointeurs de fonctions et la bibliothèque sont utilisables depuis tous les fils.
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

fn candidates() -> Vec<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        if cfg!(target_arch = "aarch64") {
            &["Processing.NDI.Lib.arm64.dll"]
        } else {
            &["Processing.NDI.Lib.x64.dll"]
        }
    } else if cfg!(target_os = "macos") {
        &["libndi.dylib"]
    } else {
        &["libndi.so.6", "libndi.so.5", "libndi.so"]
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    for var in ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5"] {
        if let Some(d) = std::env::var_os(var) {
            dirs.push(d.into());
        }
    }
    // À côté de l'exécutable (bibliothèque livrée avec l'appli).
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        dirs.push(d);
    }
    if cfg!(windows) {
        let pf = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
        dirs.push(pf.join(r"NDI\NDI 6 Runtime\v6"));
        dirs.push(pf.join(r"NDI\NDI 6 Tools\Runtime"));
        dirs.push(pf.join(r"NDI\NDI 6 SDK\Bin").join(arch));
        dirs.push(pf.join(r"NDI\NDI 5 Runtime\v5"));
    } else if cfg!(target_os = "macos") {
        for d in [
            "/usr/local/lib",
            "/opt/homebrew/lib",
            "/Library/NDI SDK for Apple/lib/macOS",
            "/Library/NDI Runtime",
            "/Library/CoreMediaIO/Plug-Ins/DAL/NDIVideoOut.plugin/Contents/Frameworks",
            "/Library/Audio/Plug-Ins/HAL/NDIAudio.driver/Contents/Frameworks",
        ] {
            dirs.push(d.into());
        }
    } else {
        for d in ["/usr/local/lib", "/usr/lib", "/usr/lib/x86_64-linux-gnu"] {
            dirs.push(d.into());
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        for n in names {
            out.push(d.join(n));
        }
    }
    // Chemins complets seulement : jamais de recherche par le seul nom (DLL piégée).
    out.retain(|p| p.is_absolute());
    out
}

unsafe fn open(l: Library, p: &std::path::Path) -> Result<Lib, String> {
    macro_rules! sym {
        ($n:expr) => {
            std::mem::transmute(
                *l.get::<*const c_void>(concat!($n, "\0").as_bytes())
                    .map_err(|e| format!("{} : {e}", p.display()))?,
            )
        };
    }
    let initialize: unsafe extern "C" fn() -> bool = sym!("NDIlib_initialize");
    let supported: unsafe extern "C" fn() -> bool = sym!("NDIlib_is_supported_CPU");
    let version: unsafe extern "C" fn() -> *const c_char = sym!("NDIlib_version");
    let lib = Lib {
        send_create: sym!("NDIlib_send_create"),
        send_destroy: sym!("NDIlib_send_destroy"),
        send_video: sym!("NDIlib_send_send_video_v2"),
        send_audio: sym!("NDIlib_send_send_audio_v2"),
        send_connections: sym!("NDIlib_send_get_no_connections"),
        find_create: sym!("NDIlib_find_create_v2"),
        find_destroy: sym!("NDIlib_find_destroy"),
        find_wait: sym!("NDIlib_find_wait_for_sources"),
        find_sources: sym!("NDIlib_find_get_current_sources"),
        recv_create: sym!("NDIlib_recv_create_v3"),
        recv_destroy: sym!("NDIlib_recv_destroy"),
        recv_capture: sym!("NDIlib_recv_capture_v2"),
        recv_free_video: sym!("NDIlib_recv_free_video_v2"),
        recv_free_audio: sym!("NDIlib_recv_free_audio_v2"),
        recv_connections: sym!("NDIlib_recv_get_no_connections"),
        version: String::new(),
        _lib: l,
    };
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
    Ok(Lib { version, ..lib })
}

fn load() -> Result<Lib, String> {
    let mut tried = Vec::new();
    let mut failure = None;
    for p in candidates() {
        let Ok(l) = (unsafe { Library::new(&p) }) else {
            tried.push(p.display().to_string());
            continue;
        };
        match unsafe { open(l, &p) } {
            Ok(lib) => return Ok(lib),
            Err(e) => failure = Some(e),
        }
    }
    Err(failure.unwrap_or_else(|| format!("{NOT_FOUND} (essayé : {})", tried.join(", "))))
}

/// Bibliothèque NDI, chargée une fois et jamais déchargée (le SDK le déconseille).
fn lib() -> Result<&'static Lib, String> {
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();
    LIB.get_or_init(load).as_ref().map_err(|e| e.clone())
}

/// Version de la bibliothèque NDI, ou la raison pour laquelle elle manque.
pub fn version() -> Result<String, String> {
    lib().map(|l| l.version.clone())
}

// ------------------------------------------------------------------ envoi

/// Une source NDI. Les images sont envoyées de façon synchrone (`send_video_v2` copie ou
/// compresse avant de rendre la main) : à appeler depuis un fil dédié.
pub struct Sender {
    lib: &'static Lib,
    inst: Instance,
    pub name: String,
}

unsafe impl Send for Sender {}
// Le SDK NDI permet d'envoyer l'image et le son depuis deux fils sur la même source.
unsafe impl Sync for Sender {}

impl Sender {
    pub fn new(name: &str) -> Result<Self, String> {
        let lib = lib()?;
        let cname = CString::new(name).map_err(|_| "NDI : nom invalide".to_string())?;
        let create = SendCreate {
            name: cname.as_ptr(),
            groups: std::ptr::null(),
            clock_video: false,
            clock_audio: false,
        };
        let inst = unsafe { (lib.send_create)(&create) };
        if inst.is_null() {
            return Err("NDI : la source n'a pas pu être créée".into());
        }
        Ok(Self {
            lib,
            inst,
            name: name.to_string(),
        })
    }

    /// Envoie une image BGRA (`stride` octets par ligne) à la cadence `fps` = (n, d).
    /// `alpha` : l'image porte une transparence utile (sinon BGRX, alpha ignoré).
    pub fn send_bgra(&self, w: usize, h: usize, stride: usize, alpha: bool, fps: (i32, i32), data: &[u8]) {
        if w == 0 || h == 0 || stride < w * 4 || data.len() < stride * (h - 1) + w * 4 {
            return;
        }
        let frame = VideoFrameV2 {
            xres: w as c_int,
            yres: h as c_int,
            four_cc: if alpha { FOURCC_BGRA } else { FOURCC_BGRX },
            frame_rate_n: fps.0,
            frame_rate_d: fps.1.max(1),
            picture_aspect_ratio: w as f32 / h as f32,
            frame_format_type: FRAME_PROGRESSIVE,
            timecode: TIMECODE_SYNTHESIZE,
            data: data.as_ptr(),
            line_stride: stride as c_int,
            metadata: std::ptr::null(),
            timestamp: 0,
        };
        unsafe { (self.lib.send_video)(self.inst, &frame) };
    }

    /// Envoie du son : `planar` contient les canaux l'un après l'autre (`samples` échantillons
    /// flottants par canal). Peut être appelé depuis un autre fil que l'envoi d'images.
    pub fn send_audio(&self, sample_rate: i32, channels: i32, samples: i32, planar: &[f32]) {
        if channels <= 0 || samples <= 0 || planar.len() < (channels * samples) as usize {
            return;
        }
        let frame = AudioFrameV2 {
            sample_rate,
            no_channels: channels,
            no_samples: samples,
            timecode: TIMECODE_SYNTHESIZE,
            data: planar.as_ptr(),
            channel_stride: samples * 4,
            metadata: std::ptr::null(),
            timestamp: 0,
        };
        unsafe { (self.lib.send_audio)(self.inst, &frame) };
    }

    /// Récepteurs connectés (0 : personne ne regarde, on peut ne rien capturer).
    pub fn connections(&self) -> i32 {
        unsafe { (self.lib.send_connections)(self.inst, 0) }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        unsafe { (self.lib.send_destroy)(self.inst) };
    }
}

// ------------------------------------------------------------------ recherche

/// Une source NDI vue sur le réseau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Nom complet : « MACHINE (nom) ».
    pub name: String,
    /// Adresse de la source (vide si inconnue).
    pub url: String,
}

pub struct Finder {
    lib: &'static Lib,
    inst: Instance,
}

unsafe impl Send for Finder {}

impl Finder {
    /// `local` : montrer aussi les sources de cet ordinateur.
    pub fn new(local: bool) -> Result<Self, String> {
        let lib = lib()?;
        let create = FindCreate {
            show_local_sources: local,
            groups: std::ptr::null(),
            extra_ips: std::ptr::null(),
        };
        let inst = unsafe { (lib.find_create)(&create) };
        if inst.is_null() {
            return Err("NDI : la recherche de sources n'a pas pu démarrer".into());
        }
        Ok(Self { lib, inst })
    }

    /// Attend jusqu'à `ms` millisecondes un changement de la liste ; vrai s'il y en a eu.
    pub fn wait(&self, ms: u32) -> bool {
        unsafe { (self.lib.find_wait)(self.inst, ms) }
    }

    /// Sources actuellement vues.
    pub fn sources(&self) -> Vec<Source> {
        let mut n = 0u32;
        let p = unsafe { (self.lib.find_sources)(self.inst, &mut n) };
        if p.is_null() {
            return Vec::new();
        }
        let s = |c: *const c_char| {
            if c.is_null() {
                String::new()
            } else {
                unsafe { CStr::from_ptr(c) }.to_string_lossy().into_owned()
            }
        };
        (0..n as usize)
            .map(|i| {
                let e = unsafe { &*p.add(i) };
                Source {
                    name: s(e.name),
                    url: s(e.url),
                }
            })
            .collect()
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        unsafe { (self.lib.find_destroy)(self.inst) };
    }
}

// ------------------------------------------------------------------ réception

/// Image reçue : BGRA, lignes jointives.
#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: usize,
    pub height: usize,
    pub fps: (i32, i32),
    /// Vrai si la source envoie une transparence (BGRA et non BGRX).
    pub has_alpha: bool,
    pub data: Vec<u8>,
}

pub struct Receiver {
    lib: &'static Lib,
    inst: Instance,
    // Noms gardés vivants pour NDI pendant toute la vie du récepteur.
    _names: (CString, CString),
}

unsafe impl Send for Receiver {}

/// Résumé d'un paquet de son reçu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioInfo {
    pub sample_rate: i32,
    pub channels: usize,
    pub samples: usize,
    /// Plus forte valeur absolue du paquet (0 : silence).
    pub peak: f32,
}

impl Receiver {
    /// Se connecte à la source `source` (nom complet vu par [`Finder`]).
    pub fn connect(source: &str, recv_name: &str) -> Result<Self, String> {
        let lib = lib()?;
        let src = CString::new(source).map_err(|_| "NDI : nom de source invalide".to_string())?;
        let rn = CString::new(recv_name).map_err(|_| "NDI : nom invalide".to_string())?;
        let create = RecvCreateV3 {
            source: SourceT {
                name: src.as_ptr(),
                url: std::ptr::null(),
            },
            color_format: COLOR_BGRX_BGRA,
            bandwidth: BANDWIDTH_HIGHEST,
            allow_video_fields: false,
            recv_name: rn.as_ptr(),
        };
        let inst = unsafe { (lib.recv_create)(&create) };
        if inst.is_null() {
            return Err("NDI : le récepteur n'a pas pu être créé".into());
        }
        Ok(Self {
            lib,
            inst,
            _names: (src, rn),
        })
    }

    /// Attend jusqu'à `ms` millisecondes une image vidéo ; `None` si rien n'est venu.
    pub fn capture(&self, ms: u32) -> Option<VideoFrame> {
        let mut v = unsafe { std::mem::zeroed::<VideoFrameV2>() };
        let kind = unsafe {
            (self.lib.recv_capture)(
                self.inst,
                &mut v,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                ms,
            )
        };
        if kind != FRAME_VIDEO {
            return None;
        }
        let (w, h) = (v.xres.max(0) as usize, v.yres.max(0) as usize);
        let stride = v.line_stride.max(0) as usize;
        let row = w * 4;
        let frame = if v.data.is_null() || w == 0 || h == 0 || stride < row {
            None
        } else {
            let src = unsafe { std::slice::from_raw_parts(v.data, stride * (h - 1) + row) };
            let mut data = Vec::with_capacity(row * h);
            for y in 0..h {
                data.extend_from_slice(&src[y * stride..y * stride + row]);
            }
            Some(VideoFrame {
                width: w,
                height: h,
                fps: (v.frame_rate_n, v.frame_rate_d.max(1)),
                has_alpha: v.four_cc == FOURCC_BGRA,
                data,
            })
        };
        unsafe { (self.lib.recv_free_video)(self.inst, &v) };
        frame
    }

    /// Attend jusqu'à `ms` millisecondes un paquet de son ; `None` si rien n'est venu. Les images
    /// vidéo reçues entre-temps sont jetées.
    pub fn capture_audio(&self, ms: u32) -> Option<AudioInfo> {
        let mut a = unsafe { std::mem::zeroed::<AudioFrameV2>() };
        let kind = unsafe { (self.lib.recv_capture)(self.inst, std::ptr::null_mut(), &mut a, std::ptr::null_mut(), ms) };
        if kind != FRAME_AUDIO {
            return None;
        }
        let (ch, n) = (a.no_channels.max(0) as usize, a.no_samples.max(0) as usize);
        let stride = (a.channel_stride.max(0) as usize) / 4;
        let mut peak = 0f32;
        if !a.data.is_null() && stride >= n {
            for c in 0..ch {
                let s = unsafe { std::slice::from_raw_parts(a.data.add(c * stride), n) };
                peak = s.iter().fold(peak, |m, v| m.max(v.abs()));
            }
        }
        let info = AudioInfo { sample_rate: a.sample_rate, channels: ch, samples: n, peak };
        unsafe { (self.lib.recv_free_audio)(self.inst, &a) };
        Some(info)
    }

    /// Émetteurs connectés (0 : la source est perdue).
    pub fn connections(&self) -> i32 {
        unsafe { (self.lib.recv_connections)(self.inst) }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        unsafe { (self.lib.recv_destroy)(self.inst) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Envoi puis réception d'une image, sur cette machine. Ignoré sans bibliothèque NDI.
    #[test]
    fn envoi_puis_reception() {
        if version().is_err() {
            eprintln!("NDI absent : essai ignoré");
            return;
        }
        let name = format!("star-ndi-test-{}", std::process::id());
        let tx = Sender::new(&name).unwrap();
        let finder = Finder::new(true).unwrap();
        let full = (0..40)
            .find_map(|_| {
                finder.wait(250);
                finder.sources().into_iter().find(|s| s.name.contains(&name))
            })
            .expect("source locale vue");
        let rx = Receiver::connect(&full.name, "test").unwrap();
        // Image 64x36 : bleu opaque d'un côté, rouge à moitié transparent de l'autre.
        let (w, h) = (64usize, 36usize);
        let mut img = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let p = (y * w + x) * 4;
                let px: [u8; 4] = if x < w / 2 { [255, 0, 0, 255] } else { [0, 0, 255, 128] };
                img[p..p + 4].copy_from_slice(&px);
            }
        }
        let mut got = None;
        for _ in 0..200 {
            tx.send_bgra(w, h, w * 4, true, (30, 1), &img);
            if let Some(f) = rx.capture(50) {
                got = Some(f);
                break;
            }
        }
        let f = got.expect("une image reçue");
        assert_eq!((f.width, f.height), (w, h));
        assert!(f.has_alpha);
        // Bleu à gauche (B=255), rouge à droite (R=255), alpha conservé.
        assert!(f.data[0] > 200 && f.data[2] < 60, "{:?}", &f.data[..4]);
        let p = (w - 1) * 4;
        assert!(f.data[p + 2] > 200 && f.data[p] < 60, "{:?}", &f.data[p..p + 4]);
        assert!((100..160).contains(&f.data[p + 3]), "alpha {}", f.data[p + 3]);
    }
}
