//! Écran virtuel macOS, sans pilote : `CGVirtualDisplay`, une API privée de CoreGraphics (celle
//! qu'emploient DeskPad et BetterDisplay). L'écran existe tant que pptStar tourne. L'API n'est pas
//! documentée par Apple : elle peut changer d'une version de macOS à l'autre, d'où des erreurs
//! claires plutôt qu'un plantage quand une classe manque.

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, Encode, Encoding, RefEncode};
use objc2_foundation::{NSArray, NSString};
use std::ffi::{c_char, c_void};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}
unsafe impl Encode for CGSize {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[Encoding::Double, Encoding::Double]);
}
unsafe impl RefEncode for CGSize {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

/// L'écran virtuel en cours : le libérer le ferme.
struct Held(#[allow(dead_code)] Retained<AnyObject>);
// Objet CoreGraphics sans affinité de fil ; seul `create` et `destroy` y touchent, sous verrou.
unsafe impl Send for Held {}
static CURRENT: Mutex<Option<Held>> = Mutex::new(None);
static CURRENT_ID: Mutex<Option<u32>> = Mutex::new(None);

/// Identifiant de l'écran virtuel ouvert, s'il y en a un.
pub fn current_id() -> Option<u32> {
    CURRENT_ID.lock().ok().and_then(|g| *g)
}

/// Remet l'écran virtuel en écran étendu à droite du bureau (PowerPoint le met en recopie
/// quand un diaporama démarre).
pub fn re_extend() -> Result<(), String> {
    match current_id() {
        Some(id) => extend_right(id),
        None => Ok(()),
    }
}

/// Ferme l'écran virtuel s'il y en a un.
pub fn destroy() {
    if let Ok(mut g) = CURRENT.lock() {
        *g = None;
    }
    if let Ok(mut g) = CURRENT_ID.lock() {
        *g = None;
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGMainDisplayID() -> u32;
    #[link_name = "CGDisplayBounds"]
    #[allow(clashing_extern_declarations)]
    fn display_bounds(id: u32) -> CGRect;
    fn CGBeginDisplayConfiguration(config: *mut *mut c_void) -> i32;
    fn CGConfigureDisplayMirrorOfDisplay(config: *mut c_void, display: u32, master: u32) -> i32;
    fn CGConfigureDisplayOrigin(config: *mut c_void, display: u32, x: i32, y: i32) -> i32;
    fn CGCompleteDisplayConfiguration(config: *mut c_void, option: u32) -> i32;
    fn CGCancelDisplayConfiguration(config: *mut c_void) -> i32;
}

/// macOS crée volontiers le nouvel écran en recopie de l'écran principal : on le sort de la
/// recopie et on le pose à droite du bureau, en écran étendu (pour cette session seulement).
fn extend_right(id: u32) -> Result<(), String> {
    unsafe {
        let main = CGMainDisplayID();
        let right = display_bounds(main);
        let x = (right.x + right.w) as i32;
        let mut cfg: *mut c_void = std::ptr::null_mut();
        if CGBeginDisplayConfiguration(&mut cfg) != 0 {
            return Err("écran virtuel : configuration des écrans impossible".into());
        }
        // 0 : plus de recopie.
        let r = CGConfigureDisplayMirrorOfDisplay(cfg, id, 0);
        let o = CGConfigureDisplayOrigin(cfg, id, x, 0);
        if r != 0 || o != 0 {
            CGCancelDisplayConfiguration(cfg);
            return Err(format!("écran virtuel : réglage refusé ({r}, {o})"));
        }
        // 1 : kCGConfigureForSession.
        if CGCompleteDisplayConfiguration(cfg, 1) != 0 {
            return Err("écran virtuel : macOS a refusé de l'étendre".into());
        }
    }
    Ok(())
}

extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut AnyObject;
}

/// Crée un écran virtuel `w` x `h` (60 Hz) et rend son identifiant CoreGraphics. L'écran vit
/// jusqu'à `destroy` ou la fin du processus.
pub fn create(w: u32, h: u32) -> Result<u32, String> {
    let class = |name: &'static std::ffi::CStr| {
        AnyClass::get(name).ok_or_else(|| format!("écran virtuel : classe {} absente de ce macOS", name.to_string_lossy()))
    };
    let (c_desc, c_set, c_mode, c_disp) = (
        class(c"CGVirtualDisplayDescriptor")?,
        class(c"CGVirtualDisplaySettings")?,
        class(c"CGVirtualDisplayMode")?,
        class(c"CGVirtualDisplay")?,
    );
    unsafe {
        let desc: Retained<AnyObject> = msg_send![c_desc, new];
        let name = NSString::from_str("pptStar");
        let queue = dispatch_queue_create(c"pptstar.virtual".as_ptr(), std::ptr::null());
        let _: () = msg_send![&*desc, setName: &*name];
        let _: () = msg_send![&*desc, setDispatchQueue: queue];
        let _: () = msg_send![&*desc, setMaxPixelsWide: w];
        let _: () = msg_send![&*desc, setMaxPixelsHigh: h];
        // Taille physique : 16/9 d'environ 24 pouces.
        let _: () = msg_send![&*desc, setSizeInMillimeters: CGSize { width: 530.0, height: 300.0 }];
        let _: () = msg_send![&*desc, setVendorID: 0x7070u32];
        let _: () = msg_send![&*desc, setProductID: 0x0001u32];
        let _: () = msg_send![&*desc, setSerialNum: 1u32];

        let display: Retained<AnyObject> = {
            let a: Allocated<AnyObject> = msg_send![c_disp, alloc];
            msg_send![a, initWithDescriptor: &*desc]
        };

        let mode: Retained<AnyObject> = {
            let a: Allocated<AnyObject> = msg_send![c_mode, alloc];
            msg_send![a, initWithWidth: w, height: h, refreshRate: 60.0f64]
        };
        let modes: Retained<NSArray<AnyObject>> = NSArray::from_retained_slice(&[mode]);
        let settings: Retained<AnyObject> = msg_send![c_set, new];
        let _: () = msg_send![&*settings, setHiDPI: 0u32];
        let _: () = msg_send![&*settings, setModes: &*modes];
        let ok: bool = msg_send![&*display, applySettings: &*settings];
        if !ok {
            return Err("écran virtuel : macOS a refusé la configuration".into());
        }
        let id: u32 = msg_send![&*display, displayID];
        if id == 0 {
            return Err("écran virtuel : pas d'identifiant d'écran".into());
        }
        // Laisser macOS finir de l'enregistrer avant de toucher à sa disposition.
        std::thread::sleep(std::time::Duration::from_millis(600));
        extend_right(id)?;
        // L'écran disparaît si l'objet est libéré : on le garde jusqu'à `destroy` (ou la fin).
        let mut g = CURRENT.lock().map_err(|_| "écran virtuel : verrou".to_string())?;
        *g = None;
        *g = Some(Held(display));
        if let Ok(mut c) = CURRENT_ID.lock() {
            *c = Some(id);
        }
        Ok(id)
    }
}
