//! macOS : présentation de l'image par une couche (`CALayer`) alimentée par des IOSurface.
//!
//! Le chemin d'avant (`NSOpenGLContext` attaché à la vue, `flushBuffer`) passe par la
//! surface « à l'ancienne » d'AppKit : à chaque image, la synchronisation attend un instant
//! imposé par macOS (`NSWaitUntilHostTime`) et interroge `WindowServer` sur l'opacité de la
//! surface. Mesuré sur un M1 Max (échantillon du 15/12/2026) : `WindowServer` à 20 % de GPU
//! pour un 1080p à 24 i/s, contre 3,7 % pour IINA qui affiche par une couche.
//!
//! Ici le contexte OpenGL n'est plus attaché à aucune vue : la composition se fait dans une
//! texture adossée à une IOSurface (trois en rotation), puis l'IOSurface devient le contenu
//! d'une sous-couche de la vue, sous `CATransaction`. macOS la présente au prochain
//! rafraîchissement, sans passer par la surface OpenGL de la fenêtre.
//!
//! Présentation par Metal (par défaut) : la sous-couche est une `CAMetalLayer` ; chaque image
//! composée dans une IOSurface est copiée par le GPU dans un « drawable » de la couche, que Metal
//! présente. Mesuré au banc (tools/banc-mac, 15/12/2026, M1 Max, 1080p 144 Hz) : `WindowServer`
//! à 0,1 % de GPU, comme AVPlayer, contre 2 à 6 % quand l'IOSurface devient le contenu d'une
//! `CALayer` (`CUESTAR_MAC_CALAYER=1` rend ce chemin).
//!
//! Attente du rafraîchissement : `CVDisplayLink` de l'écran de la fenêtre, qui donne les vrais
//! instants de rafraîchissement. La grille régulière d'avant (`CUESTAR_MAC_GRILLE=1`) dérivait :
//! lecture à 0,91 de la vitesse sur un média sans son.
//!
//! `CUESTAR_GL_LEGACY=1` rend l'ancien chemin (contexte attaché à la vue) ; `CUESTAR_GL_FINISH=1`
//! attend la fin du dessin avant de présenter avec la `CALayer` (Metal l'attend toujours : il lit
//! l'IOSurface que OpenGL vient d'écrire).

use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

type Id = *mut c_void;
type CfRef = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CgRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Espace colorimétrique de l'écran de la fenêtre (liste de propriétés CF, retenue), posé par
/// `attach`. Les IOSurface le portent pour que `WindowServer` n'ait aucune conversion de couleur
/// à faire à chaque image. 0 : pas d'espace connu (ou `CUESTAR_MAC_SANS_ESPACE`).
static ESPACE: AtomicUsize = AtomicUsize::new(0);

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCopyPropertyList(space: CfRef) -> CfRef;
}

/// Écran de la fenêtre (`CGDirectDisplayID` + 1), posé par `attach` ; 0 : inconnu.
static ECRAN: AtomicUsize = AtomicUsize::new(0);
#[link(name = "System")]
extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    fn dispatch_semaphore_create(value: isize) -> *mut c_void;
    fn dispatch_semaphore_signal(sem: *mut c_void) -> isize;
    fn dispatch_semaphore_wait(sem: *mut c_void, timeout: u64) -> isize;
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn dispatch_release(obj: *mut c_void);
}

#[link(name = "Metal", kind = "framework")]
extern "C" {
    fn MTLCreateSystemDefaultDevice() -> Id;
}

type DisplayLinkCallback = extern "C" fn(
    link: *mut c_void,
    now: *const c_void,
    output: *const c_void,
    flags_in: u64,
    flags_out: *mut u64,
    ctx: *mut c_void,
) -> i32;

#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
    fn CVDisplayLinkCreateWithCGDisplay(display: u32, link: *mut *mut c_void) -> i32;
    fn CVDisplayLinkCreateWithActiveCGDisplays(link: *mut *mut c_void) -> i32;
    fn CVDisplayLinkSetOutputCallback(
        link: *mut c_void,
        callback: DisplayLinkCallback,
        ctx: *mut c_void,
    ) -> i32;
    fn CVDisplayLinkStart(link: *mut c_void) -> i32;
    fn CVDisplayLinkStop(link: *mut c_void) -> i32;
    fn CVDisplayLinkRelease(link: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRetain(cf: CfRef) -> CfRef;
    fn CFNumberCreate(alloc: CfRef, kind: isize, value: *const c_void) -> CfRef;
    fn CFDictionaryCreate(
        alloc: CfRef,
        keys: *const CfRef,
        values: *const CfRef,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CfRef;
    fn CFRelease(cf: CfRef);
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
}

#[link(name = "IOSurface", kind = "framework")]
#[cfg_attr(not(test), allow(dead_code))]
extern "C" {
    fn IOSurfaceCreate(properties: CfRef) -> CfRef;
    fn IOSurfaceSetValue(surface: CfRef, key: CfRef, value: CfRef);
    static kIOSurfaceColorSpace: CfRef;
    fn IOSurfaceLock(surface: CfRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: CfRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(surface: CfRef) -> *mut c_void;
    fn IOSurfaceGetBytesPerRow(surface: CfRef) -> usize;
    fn IOSurfaceGetWidth(surface: CfRef) -> usize;
    fn IOSurfaceGetHeight(surface: CfRef) -> usize;
    static kIOSurfaceWidth: CfRef;
    static kIOSurfaceHeight: CfRef;
    static kIOSurfaceBytesPerElement: CfRef;
    static kIOSurfacePixelFormat: CfRef;
}

#[link(name = "OpenGL", kind = "framework")]
extern "C" {
    fn CGLTexImageIOSurface2D(
        ctx: *mut c_void,
        target: u32,
        internal_format: u32,
        width: i32,
        height: i32,
        format: u32,
        kind: u32,
        surface: CfRef,
        plane: u32,
    ) -> i32;
}

#[link(name = "QuartzCore", kind = "framework")]
extern "C" {}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const std::ffi::c_char) -> *const c_void;
    fn sel_registerName(name: *const std::ffi::c_char) -> *const c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

/// Format de pixel « BGRA » des IOSurface (code de quatre caractères).
const PIXEL_FORMAT_BGRA: i32 = 0x4247_5241;
/// `MTLPixelFormatBGRA8Unorm`.
const MTL_BGRA8: usize = 80;
/// `MTLTextureUsageShaderRead`.
const MTL_USAGE_READ: usize = 1;
/// `kCFNumberSInt32Type`.
const CF_SINT32: isize = 3;
/// Nombre d'IOSurface en rotation : une affichée, une en cours de dessin, une de réserve.
pub const RING: usize = 3;

unsafe fn sel(name: &CStr) -> *const c_void {
    unsafe { sel_registerName(name.as_ptr()) }
}

unsafe fn msg0(obj: Id, name: &CStr) -> Id {
    let f: unsafe extern "C" fn(Id, *const c_void) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name)) }
}

unsafe fn msg_id(obj: Id, name: &CStr, a: Id) -> Id {
    let f: unsafe extern "C" fn(Id, *const c_void, Id) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name), a) }
}

unsafe fn msg_bool(obj: Id, name: &CStr, a: bool) {
    let f: unsafe extern "C" fn(Id, *const c_void, i8) =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name), a as i8) }
}

unsafe fn msg_rect(obj: Id, name: &CStr, r: CgRect) {
    let f: unsafe extern "C" fn(Id, *const c_void, CgRect) =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name), r) }
}

unsafe fn msg_f64(obj: Id, name: &CStr, a: f64) {
    let f: unsafe extern "C" fn(Id, *const c_void, f64) =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name), a) }
}

unsafe fn msg_usize(obj: Id, name: &CStr, a: usize) {
    let f: unsafe extern "C" fn(Id, *const c_void, usize) =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name), a) }
}

unsafe fn msg_id2(obj: Id, name: &CStr, a: Id, b: Id) -> Id {
    let f: unsafe extern "C" fn(Id, *const c_void, Id, Id) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name), a, b) }
}

/// `CGSize` passé par valeur (`setDrawableSize:`).
unsafe fn msg_size(obj: Id, name: &CStr, w: f64, h: f64) {
    let f: unsafe extern "C" fn(Id, *const c_void, f64, f64) =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name), w, h) }
}

unsafe fn msg_ret_u32(obj: Id, name: &CStr) -> u32 {
    let f: unsafe extern "C" fn(Id, *const c_void) -> u32 =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel(name)) }
}

/// `respondsToSelector:`.
unsafe fn responds(obj: Id, name: &CStr) -> bool {
    let f: unsafe extern "C" fn(Id, *const c_void, *const c_void) -> i8 =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    !obj.is_null() && unsafe { f(obj, sel(c"respondsToSelector:"), sel(name)) } != 0
}

/// Texture Metal lisant l'IOSurface `surface` (retenue une fois).
unsafe fn metal_texture(device: Id, surface: CfRef, w: u32, h: u32) -> Id {
    unsafe {
        let class = objc_getClass(c"MTLTextureDescriptor".as_ptr()) as Id;
        let make: unsafe extern "C" fn(Id, *const c_void, usize, usize, usize, i8) -> Id =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let desc = make(
            class,
            sel(c"texture2DDescriptorWithPixelFormat:width:height:mipmapped:"),
            MTL_BGRA8,
            w as usize,
            h as usize,
            0,
        );
        if desc.is_null() {
            return std::ptr::null_mut();
        }
        msg_usize(desc, c"setUsage:", MTL_USAGE_READ);
        let new: unsafe extern "C" fn(Id, *const c_void, Id, CfRef, usize) -> Id =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        new(
            device,
            sel(c"newTextureWithDescriptor:iosurface:plane:"),
            desc,
            surface,
            0,
        )
    }
}

/// Signale chaque rafraîchissement de l'écran au fil d'affichage.
extern "C" fn on_vsync(
    _link: *mut c_void,
    _now: *const c_void,
    _output: *const c_void,
    _flags_in: u64,
    _flags_out: *mut u64,
    ctx: *mut c_void,
) -> i32 {
    unsafe { dispatch_semaphore_signal(ctx) };
    0
}

/// Réveil à chaque rafraîchissement de l'écran (CVDisplayLink).
struct Vsync {
    link: *mut c_void,
    sem: *mut c_void,
}

impl Vsync {
    /// Lien sur l'écran `display` (ou les écrans actifs si inconnu).
    fn new(display: Option<u32>) -> Option<Self> {
        unsafe {
            let mut link = std::ptr::null_mut();
            let r = match display {
                Some(d) => CVDisplayLinkCreateWithCGDisplay(d, &mut link),
                None => CVDisplayLinkCreateWithActiveCGDisplays(&mut link),
            };
            if r != 0 || link.is_null() {
                return None;
            }
            let sem = dispatch_semaphore_create(0);
            if sem.is_null() {
                CVDisplayLinkRelease(link);
                return None;
            }
            if CVDisplayLinkSetOutputCallback(link, on_vsync, sem) != 0
                || CVDisplayLinkStart(link) != 0
            {
                CVDisplayLinkRelease(link);
                dispatch_release(sem);
                return None;
            }
            Some(Self { link, sem })
        }
    }

    /// Attend le rafraîchissement qui suit la dernière attente : déjà passé pendant le travail
    /// (image longue à préparer), on repart aussitôt au lieu de perdre une période entière ; les
    /// suivants, s'il y en a, sont oubliés. Faux si aucun n'est venu dans `limit`.
    ///
    /// Les oublier d'abord faisait perdre un rafraîchissement à chaque image qui débordait : mpv
    /// avance d'une image par rafraîchissement annoncé (`display-resample`), la lecture prenait
    /// donc du retard (vitesse 0,975 et ~50 images en retard en 15 s au banc, contre 0,998 et 2).
    fn wait(&self, limit: Duration) -> bool {
        unsafe {
            let deadline = dispatch_time(0, limit.as_nanos().min(i64::MAX as u128) as i64);
            let ok = dispatch_semaphore_wait(self.sem, deadline) == 0;
            while dispatch_semaphore_wait(self.sem, 0) == 0 {}
            ok
        }
    }
}

impl Drop for Vsync {
    fn drop(&mut self) {
        unsafe {
            CVDisplayLinkStop(self.link);
            CVDisplayLinkRelease(self.link);
            dispatch_release(self.sem);
        }
    }
}

/// Présentation par Metal : file de commandes du GPU de la couche.
struct Metal {
    device: Id,
    queue: Id,
}

/// Rectangle en points d'une image de `size` pixels sur un écran de facteur `scale`.
fn frame_points(size: (u32, u32), scale: f64) -> CgRect {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    CgRect {
        x: 0.0,
        y: 0.0,
        w: size.0 as f64 / s,
        h: size.1 as f64 / s,
    }
}

/// Prochain rafraîchissement d'une grille régulière de pas `period` ancrée sur `next` : le
/// premier instant de la grille strictement après `now`. La phase est conservée.
fn next_tick(next: Instant, now: Instant, period: Duration) -> Instant {
    if next > now || period.is_zero() {
        return next.max(now);
    }
    let k = (now - next).as_nanos() / period.as_nanos() + 1;
    next + Duration::from_nanos((period.as_nanos() * k).min(u64::MAX as u128) as u64)
}

/// Les IOSurface portent-elles l'espace colorimétrique de l'écran ?
pub fn tagged() -> bool {
    ESPACE.load(Ordering::Relaxed) != 0
}

/// Indice de la prochaine IOSurface à dessiner.
fn next_index(cur: usize) -> usize {
    (cur + 1) % RING
}

/// Crée une IOSurface BGRA de `w` × `h` pixels (à libérer avec `CFRelease`).
pub fn create_surface(w: u32, h: u32) -> Option<CfRef> {
    unsafe {
        let num = |v: i32| {
            CFNumberCreate(
                std::ptr::null(),
                CF_SINT32,
                &v as *const i32 as *const c_void,
            )
        };
        let values = [num(w as i32), num(h as i32), num(4), num(PIXEL_FORMAT_BGRA)];
        let keys = [
            kIOSurfaceWidth,
            kIOSurfaceHeight,
            kIOSurfaceBytesPerElement,
            kIOSurfacePixelFormat,
        ];
        let dict = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr() as *const CfRef,
            4,
            &kCFTypeDictionaryKeyCallBacks as *const u8 as *const c_void,
            &kCFTypeDictionaryValueCallBacks as *const u8 as *const c_void,
        );
        let surf = if dict.is_null() {
            std::ptr::null()
        } else {
            IOSurfaceCreate(dict)
        };
        if !dict.is_null() {
            CFRelease(dict);
        }
        for v in values {
            if !v.is_null() {
                CFRelease(v);
            }
        }
        let cs = ESPACE.load(Ordering::Relaxed);
        if !surf.is_null() && cs != 0 {
            IOSurfaceSetValue(surf, kIOSurfaceColorSpace, cs as CfRef);
        }
        (!surf.is_null()).then_some(surf)
    }
}

/// Pixel (B, G, R, A) d'une IOSurface, pour les essais.
#[cfg_attr(not(test), allow(dead_code))]
pub fn read_pixel(surface: CfRef, x: usize, y: usize) -> Option<[u8; 4]> {
    unsafe {
        if IOSurfaceLock(surface, 1, std::ptr::null_mut()) != 0 {
            return None;
        }
        let base = IOSurfaceGetBaseAddress(surface) as *const u8;
        let stride = IOSurfaceGetBytesPerRow(surface);
        let w = IOSurfaceGetWidth(surface);
        let h = IOSurfaceGetHeight(surface);
        let px = (!base.is_null() && x < w && y < h).then(|| {
            let p = base.add(y * stride + x * 4);
            [*p, *p.add(1), *p.add(2), *p.add(3)]
        });
        IOSurfaceUnlock(surface, 1, std::ptr::null_mut());
        px
    }
}

struct Buf {
    surface: CfRef,
    tex: u32,
    fbo: u32,
    /// Texture Metal de la même IOSurface (nulle sans Metal).
    mtl: Id,
}

/// Sortie par couche : IOSurface en rotation, dessinées par OpenGL, affichées par `layer`.
pub struct LayerOut {
    /// Sous-couche de la vue (nulle dans les essais sans fenêtre) : `CAMetalLayer`, ou `CALayer`
    /// avec `CUESTAR_MAC_CALAYER`.
    layer: Id,
    /// Présentation par Metal (None : l'IOSurface devient le contenu de la `CALayer`).
    metal: Option<Metal>,
    /// Rafraîchissements de l'écran (None : grille régulière).
    vsync: Option<Vsync>,
    /// Contexte CGL qui dessine (pour lier les IOSurface aux textures).
    cgl: *mut c_void,
    size: (u32, u32),
    scale: f64,
    bufs: Vec<Buf>,
    cur: usize,
    finish: bool,
    /// Pas de la grille de rafraîchissements (1 / fréquence de l'écran) et prochain instant.
    period: Duration,
    tick: Instant,
    /// `CUESTAR_MAC_MAIN` : le contenu de la couche est posé par le fil principal.
    on_main: bool,
}

// Utilisé par le seul fil d'affichage une fois créé.
unsafe impl Send for LayerOut {}

/// Ajoute à la vue (`view`, un NSView) une sous-couche opaque de `size` pixels et la renvoie
/// (retenue une fois). À appeler sur le fil principal.
pub unsafe fn attach(view: Id, size: (u32, u32), scale: f64) -> Result<Id, String> {
    unsafe {
        if view.is_null() {
            return Err("vue de la fenêtre introuvable".into());
        }
        let pool = objc_autoreleasePoolPush();
        msg_bool(view, c"setWantsLayer:", true);
        let root = msg0(view, c"layer");
        if root.is_null() {
            objc_autoreleasePoolPop(pool);
            return Err("couche de la vue introuvable".into());
        }
        // Toute la chaîne est opaque : `WindowServer` n'a rien à mélanger avec ce qui est dessous.
        msg_bool(root, c"setOpaque:", true);
        let window = msg0(view, c"window");
        let mut cg_space: Id = std::ptr::null_mut();
        if !window.is_null() {
            msg_bool(window, c"setOpaque:", true);
            if std::env::var_os("CUESTAR_MAC_SANS_ESPACE").is_none() {
                let ns_space = msg0(window, c"colorSpace");
                if !ns_space.is_null() {
                    cg_space = msg0(ns_space, c"CGColorSpace");
                }
                if !cg_space.is_null() {
                    let plist = CGColorSpaceCopyPropertyList(cg_space as CfRef);
                    ESPACE.store(plist as usize, Ordering::Relaxed);
                }
            }
            // Écran de la fenêtre, pour se caler sur ses rafraîchissements.
            let screen = msg0(window, c"screen");
            let desc = if screen.is_null() {
                std::ptr::null_mut()
            } else {
                msg0(screen, c"deviceDescription")
            };
            if !desc.is_null() {
                let nsstring = objc_getClass(c"NSString".as_ptr()) as Id;
                let make: unsafe extern "C" fn(Id, *const c_void, *const std::ffi::c_char) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let key = make(
                    nsstring,
                    sel(c"stringWithUTF8String:"),
                    c"NSScreenNumber".as_ptr(),
                );
                let num = msg_id(desc, c"objectForKey:", key);
                if !num.is_null() {
                    let id = msg_ret_u32(num, c"unsignedIntValue");
                    ECRAN.store(id as usize + 1, Ordering::Relaxed);
                }
            }
        }
        let layer = match metal_layer(size, cg_space) {
            Some(l) => l,
            None => {
                let class = objc_getClass(c"CALayer".as_ptr()) as Id;
                if class.is_null() {
                    objc_autoreleasePoolPop(pool);
                    return Err("classe CALayer introuvable".into());
                }
                msg0(msg0(class, c"alloc"), c"init")
            }
        };
        if layer.is_null() {
            objc_autoreleasePoolPop(pool);
            return Err("couche de la vue introuvable".into());
        }
        msg_rect(layer, c"setFrame:", frame_points(size, scale));
        msg_bool(layer, c"setOpaque:", true);
        set_contents_scale(layer, scale);
        // Rien d'autre que la vidéo à composer pour `WindowServer` : l'ombre de la fenêtre, son fond
        // système et l'image de la vue winit sous la couche lui coûtaient ~5 % de GPU à 144 Hz
        // (relevé au banc, tools/banc-mac : 5,7 % avant, 0,7 % après, autant qu'au repos).
        let black = msg0(objc_getClass(c"NSColor".as_ptr()) as Id, c"blackColor");
        if !window.is_null() {
            msg_id(window, c"setBackgroundColor:", black);
            msg_bool(window, c"setHasShadow:", false);
        }
        msg_usize(view, c"setLayerContentsRedrawPolicy:", 0); // jamais : la vue ne dessine rien
        msg_id(root, c"setContents:", std::ptr::null_mut());
        msg_id(root, c"setBackgroundColor:", msg0(black, c"CGColor"));
        msg_id(root, c"addSublayer:", layer);
        if std::env::var_os("CUESTAR_DEBUG").is_some() {
            let rect = |obj: Id, name: &CStr| -> CgRect {
                let f: unsafe extern "C" fn(Id, *const c_void) -> CgRect =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                f(obj, sel(name))
            };
            let n = msg0(root, c"sublayers");
            let count: unsafe extern "C" fn(Id, *const c_void) -> usize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            eprintln!(
                "couche : vue {:?} · couche racine {:?} ({} sous-couches) · couche {:?} · fenêtre {:?} · échelle {scale} · taille {size:?}",
                rect(view, c"bounds"),
                rect(root, c"bounds"),
                if n.is_null() { 0 } else { count(n, sel(c"count")) },
                rect(layer, c"frame"),
                if window.is_null() { CgRect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 } } else { rect(window, c"frame") },
            );
        }
        objc_autoreleasePoolPop(pool);
        Ok(layer)
    }
}

/// `CAMetalLayer` prête à présenter des images BGRA de `size` pixels (retenue une fois), ou None
/// si Metal manque ou que `CUESTAR_MAC_CALAYER` est posé. À appeler sur le fil principal.
unsafe fn metal_layer(size: (u32, u32), cg_space: Id) -> Option<Id> {
    if std::env::var_os("CUESTAR_MAC_CALAYER").is_some() {
        return None;
    }
    unsafe {
        let class = objc_getClass(c"CAMetalLayer".as_ptr()) as Id;
        if class.is_null() {
            return None;
        }
        let device = MTLCreateSystemDefaultDevice();
        if device.is_null() {
            return None;
        }
        let layer = msg0(msg0(class, c"alloc"), c"init");
        if layer.is_null() {
            msg0(device, c"release");
            return None;
        }
        msg_id(layer, c"setDevice:", device);
        msg0(device, c"release");
        msg_usize(layer, c"setPixelFormat:", MTL_BGRA8);
        // Le drawable reçoit une copie (blit) : il ne peut pas être réservé à l'affichage.
        msg_bool(layer, c"setFramebufferOnly:", false);
        msg_size(
            layer,
            c"setDrawableSize:",
            size.0.max(1) as f64,
            size.1.max(1) as f64,
        );
        msg_bool(layer, c"setDisplaySyncEnabled:", true);
        msg_usize(layer, c"setMaximumDrawableCount:", 3);
        if !cg_space.is_null() {
            msg_id(layer, c"setColorspace:", cg_space);
        }
        Some(layer)
    }
}

impl LayerOut {
    /// Présentation par Metal ?
    pub fn is_metal(&self) -> bool {
        self.metal.is_some()
    }

    /// Calé sur les rafraîchissements réels de l'écran (CVDisplayLink) ?
    pub fn has_vsync(&self) -> bool {
        self.vsync.is_some()
    }

    /// Prépare les IOSurface. `ctx` : NSOpenGLContext (ou nul dans les essais, avec `cgl`).
    /// Le contexte OpenGL doit être courant sur ce fil.
    pub unsafe fn new(
        layer: Id,
        cgl: *mut c_void,
        size: (u32, u32),
        scale: f64,
        refresh_hz: f64,
    ) -> Result<Self, String> {
        let hz = if refresh_hz.is_finite() && refresh_hz >= 24.0 {
            refresh_hz.min(500.0)
        } else {
            60.0
        };
        let metal = unsafe {
            if responds(layer, c"nextDrawable") {
                let device = msg0(layer, c"device");
                let queue = if device.is_null() {
                    std::ptr::null_mut()
                } else {
                    msg0(device, c"newCommandQueue")
                };
                (!queue.is_null()).then_some(Metal { device, queue })
            } else {
                None
            }
        };
        let vsync = if layer.is_null() || std::env::var_os("CUESTAR_MAC_GRILLE").is_some() {
            None
        } else {
            let display = match ECRAN.load(Ordering::Relaxed) {
                0 => None,
                n => Some((n - 1) as u32),
            };
            Vsync::new(display)
        };
        let mut s = Self {
            layer,
            metal,
            vsync,
            cgl,
            size: (0, 0),
            scale,
            bufs: Vec::new(),
            cur: 0,
            finish: std::env::var_os("CUESTAR_GL_FINISH").is_some(),
            period: Duration::from_secs_f64(1.0 / hz),
            tick: Instant::now(),
            on_main: std::env::var_os("CUESTAR_MAC_MAIN").is_some(),
        };
        unsafe { s.resize(size)? };
        Ok(s)
    }

    /// Refait les IOSurface à la nouvelle taille et ajuste la couche.
    pub unsafe fn resize(&mut self, size: (u32, u32)) -> Result<(), String> {
        unsafe {
            if size == self.size && !self.bufs.is_empty() {
                return Ok(());
            }
            self.free_bufs();
            let (w, h) = (size.0.max(1), size.1.max(1));
            for _ in 0..RING {
                let surface = create_surface(w, h).ok_or("IOSurface non créée")?;
                let mut tex = 0;
                gl::GenTextures(1, &mut tex);
                gl::BindTexture(gl::TEXTURE_RECTANGLE, tex);
                let r = CGLTexImageIOSurface2D(
                    self.cgl,
                    gl::TEXTURE_RECTANGLE,
                    gl::RGBA8,
                    w as i32,
                    h as i32,
                    gl::BGRA,
                    gl::UNSIGNED_INT_8_8_8_8_REV,
                    surface,
                    0,
                );
                if r != 0 {
                    gl::DeleteTextures(1, &tex);
                    CFRelease(surface);
                    return Err(format!("CGLTexImageIOSurface2D a échoué ({r})"));
                }
                let mut fbo = 0;
                gl::GenFramebuffers(1, &mut fbo);
                gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
                gl::FramebufferTexture2D(
                    gl::FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    gl::TEXTURE_RECTANGLE,
                    tex,
                    0,
                );
                let status = gl::CheckFramebufferStatus(gl::FRAMEBUFFER);
                if status != gl::FRAMEBUFFER_COMPLETE {
                    gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
                    gl::DeleteFramebuffers(1, &fbo);
                    gl::DeleteTextures(1, &tex);
                    CFRelease(surface);
                    return Err(format!("image d'IOSurface incomplète ({status:#x})"));
                }
                gl::ClearColor(0.0, 0.0, 0.0, 1.0);
                gl::Clear(gl::COLOR_BUFFER_BIT);
                gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
                let mtl = match &self.metal {
                    Some(m) => {
                        let t = metal_texture(m.device, surface, w, h);
                        if t.is_null() {
                            gl::DeleteFramebuffers(1, &fbo);
                            gl::DeleteTextures(1, &tex);
                            CFRelease(surface);
                            return Err("texture Metal de l'IOSurface non créée".into());
                        }
                        t
                    }
                    None => std::ptr::null_mut(),
                };
                self.bufs.push(Buf {
                    surface,
                    tex,
                    fbo,
                    mtl,
                });
            }
            gl::BindTexture(gl::TEXTURE_RECTANGLE, 0);
            gl::Flush();
            self.size = size;
            self.cur = 0;
            if !self.layer.is_null() {
                let pool = objc_autoreleasePoolPush();
                let tx = objc_getClass(c"CATransaction".as_ptr()) as Id;
                msg0(tx, c"begin");
                msg_bool(tx, c"setDisableActions:", true);
                msg_rect(self.layer, c"setFrame:", frame_points(size, self.scale));
                if self.metal.is_some() {
                    msg_size(self.layer, c"setDrawableSize:", w as f64, h as f64);
                }
                msg0(tx, c"commit");
                objc_autoreleasePoolPop(pool);
            }
            Ok(())
        }
    }

    /// Image où dessiner la prochaine composition.
    pub fn fbo(&self) -> u32 {
        self.bufs.get(self.cur).map(|b| b.fbo).unwrap_or(0)
    }

    /// IOSurface d'indice `index` (essais).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn surface(&self, index: usize) -> Option<CfRef> {
        self.bufs.get(index).map(|b| b.surface)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn current(&self) -> usize {
        self.cur
    }

    /// Envoie l'image dessinée à l'écran et passe à l'IOSurface suivante.
    pub unsafe fn present(&mut self) {
        unsafe {
            if self.bufs.is_empty() {
                return;
            }
            if let Some(m) = &self.metal {
                // Metal lit l'IOSurface : le dessin OpenGL doit être fini.
                gl::Finish();
                if !self.layer.is_null() {
                    let pool = objc_autoreleasePoolPush();
                    let drawable = msg0(self.layer, c"nextDrawable");
                    let cb = msg0(m.queue, c"commandBuffer");
                    if !drawable.is_null() && !cb.is_null() {
                        let enc = msg0(cb, c"blitCommandEncoder");
                        if !enc.is_null() {
                            msg_id2(
                                enc,
                                c"copyFromTexture:toTexture:",
                                self.bufs[self.cur].mtl,
                                msg0(drawable, c"texture"),
                            );
                            msg0(enc, c"endEncoding");
                            msg_id(cb, c"presentDrawable:", drawable);
                            msg0(cb, c"commit");
                        }
                    }
                    objc_autoreleasePoolPop(pool);
                }
                self.cur = next_index(self.cur);
                self.wait_tick();
                return;
            }
            if self.finish {
                gl::Finish();
            } else {
                gl::Flush();
            }
            if !self.layer.is_null() {
                let surface = self.bufs[self.cur].surface;
                if self.on_main {
                    // Retenues jusqu'à l'exécution sur le fil principal.
                    let job = Box::new((msg0(self.layer, c"retain"), CFRetain(surface)));
                    dispatch_async_f(
                        &_dispatch_main_q as *const u8 as *const c_void,
                        Box::into_raw(job) as *mut c_void,
                        set_contents_job,
                    );
                } else {
                    set_contents(self.layer, surface);
                }
            }
            self.cur = next_index(self.cur);
            self.wait_tick();
        }
    }

    /// Comme `flushBuffer` le faisait : ne rendre la main qu'au rafraîchissement suivant.
    /// mpv date chaque image à cet instant (`report_swap`) : sans attente, ses mesures de
    /// l'écran sont fausses et il accélère ou ralentit la vidéo pour les rattraper.
    pub fn wait_tick(&mut self) {
        if let Some(v) = &self.vsync {
            // Écran éteint ou débranché : plus de réveil, on retombe sur la grille.
            if v.wait(self.period * 4) {
                self.tick = Instant::now();
                return;
            }
        }
        let now = Instant::now();
        self.tick = next_tick(self.tick, now, self.period);
        if let Some(wait) = self.tick.checked_duration_since(now) {
            std::thread::sleep(wait);
        }
    }

    unsafe fn free_bufs(&mut self) {
        unsafe {
            for b in self.bufs.drain(..) {
                gl::DeleteFramebuffers(1, &b.fbo);
                gl::DeleteTextures(1, &b.tex);
                if !b.mtl.is_null() {
                    msg0(b.mtl, c"release");
                }
                CFRelease(b.surface);
            }
        }
    }
}

impl Drop for LayerOut {
    fn drop(&mut self) {
        // Plus de réveils avant de défaire le reste.
        self.vsync = None;
        unsafe {
            self.free_bufs();
            if let Some(m) = self.metal.take() {
                msg0(m.queue, c"release");
            }
            if !self.layer.is_null() {
                let pool = objc_autoreleasePoolPush();
                msg0(self.layer, c"removeFromSuperlayer");
                msg0(self.layer, c"release");
                objc_autoreleasePoolPop(pool);
                self.layer = std::ptr::null_mut();
            }
            self.free_bufs();
        }
    }
}

/// Pose `surface` comme contenu de `layer`, sans animation implicite.
unsafe fn set_contents(layer: Id, surface: CfRef) {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let tx = objc_getClass(c"CATransaction".as_ptr()) as Id;
        msg0(tx, c"begin");
        msg_bool(tx, c"setDisableActions:", true);
        msg_id(layer, c"setContents:", surface as Id);
        msg0(tx, c"commit");
        objc_autoreleasePoolPop(pool);
    }
}

/// Tâche du fil principal : pose le contenu puis rend ce qu'elle avait retenu.
extern "C" fn set_contents_job(ctx: *mut c_void) {
    unsafe {
        let (layer, surface) = *Box::from_raw(ctx as *mut (Id, CfRef));
        set_contents(layer, surface);
        CFRelease(surface);
        msg0(layer, c"release");
    }
}

/// Échelle du contenu de la couche : une IOSurface de N pixels sur un écran de facteur `scale`.
unsafe fn set_contents_scale(layer: Id, scale: f64) {
    unsafe { msg_f64(layer, c"setContentsScale:", scale) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{c_char, c_int};

    #[link(name = "OpenGL", kind = "framework")]
    extern "C" {
        fn CGLChoosePixelFormat(
            attribs: *const i32,
            pix: *mut *mut c_void,
            npix: *mut c_int,
        ) -> i32;
        fn CGLCreateContext(pix: *mut c_void, share: *mut c_void, ctx: *mut *mut c_void) -> i32;
        fn CGLSetCurrentContext(ctx: *mut c_void) -> i32;
        fn CGLDestroyContext(ctx: *mut c_void) -> i32;
        fn CGLDestroyPixelFormat(pix: *mut c_void) -> i32;
    }
    extern "C" {
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    /// Contexte OpenGL 3.2 « core » sans fenêtre, courant sur ce fil ; None si la machine
    /// (poste d'intégration sans carte graphique) n'en donne pas.
    fn contexte() -> Option<*mut c_void> {
        unsafe {
            // kCGLPFAOpenGLProfile = 99, kCGLOGLPVersion_3_2_Core = 0x3200.
            let attribs = [99, 0x3200, 0];
            let mut pix = std::ptr::null_mut();
            let mut n = 0;
            let r = CGLChoosePixelFormat(attribs.as_ptr(), &mut pix, &mut n);
            if r != 0 || pix.is_null() {
                eprintln!("SKIP : CGLChoosePixelFormat a échoué ({r})");
                return None;
            }
            let mut ctx = std::ptr::null_mut();
            let r = CGLCreateContext(pix, std::ptr::null_mut(), &mut ctx);
            CGLDestroyPixelFormat(pix);
            if r != 0 || ctx.is_null() {
                eprintln!("SKIP : CGLCreateContext a échoué ({r})");
                return None;
            }
            if CGLSetCurrentContext(ctx) != 0 {
                eprintln!("SKIP : CGLSetCurrentContext a échoué");
                CGLDestroyContext(ctx);
                return None;
            }
            // RTLD_DEFAULT sur macOS.
            let rtld_default = -2isize as *mut c_void;
            gl::load_with(|s| {
                let c = std::ffi::CString::new(s).unwrap();
                dlsym(rtld_default, c.as_ptr()) as *const c_void
            });
            let renderer = gl::GetString(gl::RENDERER);
            if !renderer.is_null() {
                eprintln!(
                    "OpenGL : {}",
                    CStr::from_ptr(renderer as *const c_char).to_string_lossy()
                );
            }
            Some(ctx)
        }
    }

    #[test]
    fn la_rotation_tourne_sur_trois_images() {
        assert_eq!(RING, 3);
        let mut i = 0;
        let mut vus = Vec::new();
        for _ in 0..7 {
            vus.push(i);
            i = next_index(i);
        }
        assert_eq!(vus, vec![0, 1, 2, 0, 1, 2, 0]);
    }

    #[test]
    fn la_grille_garde_sa_phase_et_ne_recule_jamais() {
        let t0 = Instant::now();
        let p = Duration::from_micros(6944);
        // Déjà dans le futur : inchangé.
        assert_eq!(next_tick(t0 + p, t0, p), t0 + p);
        // En retard de dix pas et demi : on retombe sur la grille, après `now`.
        let now = t0 + p * 10 + p / 2;
        let n = next_tick(t0, now, p);
        assert!(n > now && n - now <= p);
        assert_eq!((n - t0).as_nanos() % p.as_nanos(), 0);
        // Exactement sur un pas : le suivant, pas le même.
        let n = next_tick(t0, t0 + p * 3, p);
        assert_eq!(n, t0 + p * 4);
        // Pas nul : jamais de boucle infinie.
        assert_eq!(next_tick(t0, t0 + p, Duration::ZERO), t0 + p);
    }

    #[test]
    fn la_couche_suit_la_taille_en_points() {
        let r = frame_points((1920, 1080), 1.0);
        assert_eq!((r.w, r.h), (1920.0, 1080.0));
        let r = frame_points((3840, 2160), 2.0);
        assert_eq!((r.w, r.h), (1920.0, 1080.0));
        // Facteur absurde : repli sur 1.
        let r = frame_points((100, 50), 0.0);
        assert_eq!((r.w, r.h), (100.0, 50.0));
        let r = frame_points((100, 50), f64::NAN);
        assert_eq!((r.w, r.h), (100.0, 50.0));
    }

    #[test]
    fn une_iosurface_se_cree_et_se_relit() {
        let s = create_surface(64, 32).expect("IOSurface");
        unsafe {
            assert_eq!(IOSurfaceGetWidth(s), 64);
            assert_eq!(IOSurfaceGetHeight(s), 32);
            assert!(IOSurfaceGetBytesPerRow(s) >= 64 * 4);
        }
        // Une IOSurface neuve est à zéro.
        assert_eq!(read_pixel(s, 3, 3), Some([0, 0, 0, 0]));
        assert_eq!(read_pixel(s, 64, 0), None);
        unsafe { CFRelease(s) };
    }

    #[test]
    fn opengl_dessine_dans_une_iosurface() {
        let Some(ctx) = contexte() else { return };
        unsafe {
            let mut out = LayerOut::new(std::ptr::null_mut(), ctx, (64, 32), 1.0, 144.0)
                .expect("sortie par IOSurface");
            // Rouge dans la première image.
            gl::BindFramebuffer(gl::FRAMEBUFFER, out.fbo());
            gl::ClearColor(1.0, 0.0, 0.0, 1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
            let first = out.current();
            out.present();
            assert_eq!(out.current(), 1);
            // Vert dans la suivante : la première ne bouge pas.
            gl::BindFramebuffer(gl::FRAMEBUFFER, out.fbo());
            gl::ClearColor(0.0, 1.0, 0.0, 1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
            let second = out.current();
            out.present();
            gl::Finish();
            let a = read_pixel(out.surface(first).unwrap(), 10, 10).unwrap();
            let b = read_pixel(out.surface(second).unwrap(), 10, 10).unwrap();
            // BGRA en mémoire.
            assert_eq!(a, [0, 0, 255, 255], "première image : rouge attendu");
            assert_eq!(b, [0, 255, 0, 255], "deuxième image : vert attendu");
            // Les pixels du dernier rang aussi (pas de décalage de ligne).
            let c = read_pixel(out.surface(first).unwrap(), 63, 31).unwrap();
            assert_eq!(c, [0, 0, 255, 255]);
            drop(out);
            CGLDestroyContext(ctx);
        }
    }

    #[test]
    fn le_changement_de_taille_refait_les_images() {
        let Some(ctx) = contexte() else { return };
        unsafe {
            let mut out =
                LayerOut::new(std::ptr::null_mut(), ctx, (64, 32), 1.0, 144.0).expect("sortie");
            out.resize((128, 48)).expect("nouvelle taille");
            for i in 0..RING {
                let s = out.surface(i).expect("image");
                assert_eq!((IOSurfaceGetWidth(s), IOSurfaceGetHeight(s)), (128, 48));
            }
            assert_eq!(out.current(), 0);
            // Même taille : rien à refaire.
            let before = out.surface(0).unwrap();
            out.resize((128, 48)).unwrap();
            assert_eq!(out.surface(0).unwrap(), before);
            drop(out);
            CGLDestroyContext(ctx);
        }
    }
}
