//! Fenêtre de sortie toujours au premier plan, sans curseur visible.
//!
//! La fenêtre est créée « au-dessus de tout » (`WindowLevel::AlwaysOnTop`), sans voler le
//! focus à la régie et sans bouton dans la barre des tâches. Sous Windows on va plus loin :
//! - aucune fenêtre ne peut se glisser devant (ordre imposé à chaque changement, et rappelé
//!   régulièrement pour passer devant les autres fenêtres « toujours visibles ») ;
//! - le curseur reste invisible au-dessus de la sortie, focus ou pas, sans y être enfermé
//!   (le masquage de winit coince le curseur au centre de la fenêtre dès qu'elle a le focus).
//!
//! La touche F fait passer la sortie dans une fenêtre normale et la remet en plein écran ;
//! Échap la remet seulement dans une fenêtre (voir `window_event`). En fenêtre, le premier plan
//! et le curseur caché sont suspendus (`set_enabled`).

use winit::window::{Window, WindowAttributes, WindowLevel};

/// Réglages de création de la fenêtre de sortie plein écran.
pub fn attributes(attrs: WindowAttributes) -> WindowAttributes {
    let attrs = attrs
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_active(false);
    #[cfg(windows)]
    let attrs = {
        use winit::platform::windows::WindowAttributesExtWindows;
        attrs.with_skip_taskbar(true)
    };
    attrs
}

/// À appeler une fois la fenêtre plein écran créée.
pub fn install(window: &Window) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = window.window_handle() {
            if let RawWindowHandle::Win32(h) = h.as_raw() {
                win::install(h.hwnd.get());
                return;
            }
        }
    }
    window.set_cursor_visible(false);
}

/// Premier plan et curseur caché en marche (plein écran) ou suspendus (sortie dans une fenêtre).
pub fn set_enabled(window: &Window, on: bool) {
    #[cfg(windows)]
    {
        use winit::platform::windows::WindowExtWindows;
        win::ENABLED.store(on, std::sync::atomic::Ordering::SeqCst);
        window.set_skip_taskbar(on);
    }
    // macOS : le niveau est réglé par `mac_cover` (au-dessus de la barre des menus).
    #[cfg(not(target_os = "macos"))]
    window.set_window_level(if on {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    });
    window.set_cursor_visible(!on);
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, GWLP_WNDPROC,
        HTCLIENT, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
        SWP_NOZORDER, WINDOWPOS, WM_SETCURSOR, WM_TIMER, WM_WINDOWPOSCHANGING, WNDPROC,
    };

    /// Procédure d'origine de la fenêtre (celle de winit). Une seule fenêtre de sortie par processus.
    static PREVIOUS: AtomicIsize = AtomicIsize::new(0);
    /// Faux pendant que la sortie est dans une fenêtre : la procédure laisse tout passer.
    pub static ENABLED: AtomicBool = AtomicBool::new(true);
    const TIMER_ID: usize = 0xC0E5;
    /// Rappel du premier plan (ms) : passe devant une fenêtre « toujours visible » ouverte après.
    const TIMER_MS: u32 = 500;

    pub fn install(hwnd: isize) {
        let hw = HWND(hwnd as *mut c_void);
        unsafe {
            let old = SetWindowLongPtrW(hw, GWLP_WNDPROC, proc_ as *const () as isize);
            PREVIOUS.store(old, Ordering::SeqCst);
            raise(hw);
            SetTimer(Some(hw), TIMER_ID, TIMER_MS, None);
        }
    }

    unsafe fn raise(hw: HWND) {
        let _ = unsafe {
            SetWindowPos(
                hw,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        };
    }

    unsafe extern "system" fn proc_(hw: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let on = ENABLED.load(Ordering::SeqCst);
        match msg {
            // Curseur invisible au-dessus de l'image, sans l'enfermer.
            WM_SETCURSOR if on && (lparam.0 as u32 & 0xFFFF) == HTCLIENT => {
                unsafe { SetCursor(None) };
                return LRESULT(1);
            }
            WM_TIMER if wparam.0 == TIMER_ID => {
                if on {
                    unsafe { raise(hw) };
                }
                return LRESULT(0);
            }
            // Toute remise en ordre de la fenêtre la garde tout en haut.
            WM_WINDOWPOSCHANGING if on => {
                let wp = lparam.0 as *mut WINDOWPOS;
                if !wp.is_null() {
                    let wp = unsafe { &mut *wp };
                    if (wp.flags & SWP_NOZORDER).0 == 0 {
                        wp.hwndInsertAfter = HWND_TOPMOST;
                    }
                }
            }
            _ => {}
        }
        let prev: WNDPROC = unsafe { std::mem::transmute(PREVIOUS.load(Ordering::SeqCst)) };
        unsafe { CallWindowProcW(prev, hw, msg, wparam, lparam) }
    }
}

/// Processus de sortie : le système ne le ralentit jamais. macOS : ni App Nap, ni regroupement
/// des minuteries, priorité d'une action de l'utilisateur, latence critique ; la mise en veille
/// reste réglée par l'option de la régie. Windows : jamais bridé par l'économie d'énergie
/// (EcoQoS), et la résolution de minuterie demandée est respectée. À appeler une fois.
pub fn no_throttle() {
    #[cfg(target_os = "macos")]
    unsafe {
        use std::ffi::{c_char, c_void};
        #[link(name = "objc")]
        extern "C" {
            fn objc_getClass(name: *const c_char) -> *const c_void;
            fn sel_registerName(name: *const c_char) -> *const c_void;
            fn objc_msgSend();
        }
        let get: unsafe extern "C" fn(*const c_void, *const c_void) -> *const c_void =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let make: unsafe extern "C" fn(
            *const c_void,
            *const c_void,
            *const c_char,
        ) -> *const c_void = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let begin: unsafe extern "C" fn(
            *const c_void,
            *const c_void,
            u64,
            *const c_void,
        ) -> *const c_void = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let info = get(
            objc_getClass(c"NSProcessInfo".as_ptr()),
            sel_registerName(c"processInfo".as_ptr()),
        );
        let reason = make(
            objc_getClass(c"NSString".as_ptr()),
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c"CueStar : sortie vidéo".as_ptr(),
        );
        // NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical
        const OPTIONS: u64 = 0x00EF_FFFF | 0xFF_0000_0000;
        let token = begin(
            info,
            sel_registerName(c"beginActivityWithOptions:reason:".as_ptr()),
            OPTIONS,
            reason,
        );
        // Gardée jusqu'à la fin du processus.
        if !token.is_null() {
            get(token, sel_registerName(c"retain".as_ptr()));
        }
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation,
            PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
        };
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
        // Minuteries à 1 ms au lieu de ~15,6 ms : les attentes de la boucle d'affichage et les
        // réveils des fondus (toutes les 8 ms) ne tombent plus sur la granularité du système.
        windows::Win32::Media::timeBeginPeriod(1);
    }
}

/// Windows 11 : aucun ajout de DWM sur la sortie plein écran (coins arrondis, bordure colorée,
/// fond Mica ou acrylique, ombre et cadre, animations d'apparition). `on` faux : réglages du
/// système rendus à la fenêtre normale (les animations restent coupées).
pub fn bare(window: &Window, on: bool) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMNCRP_USEWINDOWSTYLE, DWMSBT_AUTO,
            DWMSBT_NONE, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY, DWMWA_SYSTEMBACKDROP_TYPE,
            DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT,
            DWMWCP_DONOTROUND,
        };
        let Ok(h) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(h) = h.as_raw() else {
            return;
        };
        let hw = HWND(h.hwnd.get() as *mut std::ffi::c_void);
        // Chaque réglage est ignoré par les Windows qui ne le connaissent pas (Windows 10).
        fn set<T>(hw: HWND, attr: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE, v: T) {
            let _ = unsafe {
                DwmSetWindowAttribute(
                    hw,
                    attr,
                    &v as *const T as *const std::ffi::c_void,
                    std::mem::size_of::<T>() as u32,
                )
            };
        }
        // DWMWA_COLOR_NONE / DWMWA_COLOR_DEFAULT
        const COLOR_NONE: u32 = 0xFFFF_FFFE;
        const COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
        set(hw, DWMWA_TRANSITIONS_FORCEDISABLED, 1i32); // BOOL
        if on {
            set(hw, DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED);
            set(hw, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND);
            set(hw, DWMWA_BORDER_COLOR, COLOR_NONE);
            set(hw, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
        } else {
            set(hw, DWMWA_NCRENDERING_POLICY, DWMNCRP_USEWINDOWSTYLE);
            set(hw, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT);
            set(hw, DWMWA_BORDER_COLOR, COLOR_DEFAULT);
            set(hw, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_AUTO);
        }
    }
    #[cfg(not(windows))]
    let _ = (window, on);
}

/// macOS : plein écran sans passer par le plein écran du système. Celui-ci ouvre un « Space »
/// à part (animation, et noir sur les autres écrans quand ils partagent les mêmes Spaces) ; ici,
/// une fenêtre sans bord couvre exactement l'écran choisi, au-dessus de la barre des menus et
/// du Dock, présente dans tous les Spaces. `on` faux : fenêtre normale.
#[cfg(target_os = "macos")]
pub fn mac_cover(window: &Window, monitor: Option<&winit::monitor::MonitorHandle>, on: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::{c_char, c_void, CStr};
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CgRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGDisplayBounds(display: u32) -> CgRect;
        fn CGMainDisplayID() -> u32;
        fn CGShieldingWindowLevel() -> i32;
        fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    }
    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }
    unsafe fn sel(name: &CStr) -> *const c_void {
        unsafe { sel_registerName(name.as_ptr()) }
    }
    let ns_window = || -> Option<*const c_void> {
        let RawWindowHandle::AppKit(h) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let get: unsafe extern "C" fn(*const c_void, *const c_void) -> *const c_void =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let w = unsafe { get(h.ns_view.as_ptr(), sel(c"window")) };
        (!w.is_null()).then_some(w)
    };
    // Un seul écran : au-dessus de la barre des menus (24) et du Dock (20), niveau des menus
    // déroulants, pour que les alertes du système restent visibles. Écran dédié à la sortie :
    // au-dessus de tout (niveau « bouclier » des écrans capturés) : bannières de notification,
    // volume, Centre de contrôle et autres fenêtres du système ne passent plus devant l'image.
    let dedicated = {
        let mut n = 0u32;
        let err = unsafe { CGGetActiveDisplayList(0, std::ptr::null_mut(), &mut n) };
        err == 0 && n > 1
    };
    let level_cover: isize = if dedicated {
        unsafe { CGShieldingWindowLevel() as isize }
    } else {
        101
    };
    // Tous les Spaces, immobile, hors du cycle des fenêtres (Cmd + `), visible avec une app en
    // plein écran, jamais rangée par le système (pavage de macOS 15) ni par Stage Manager.
    const BEHAVIOR_COVER: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8) | (1 << 12) | (1 << 17);
    let set_level = |level: isize, behavior: usize| {
        if let Some(w) = ns_window() {
            let f: unsafe extern "C" fn(*const c_void, *const c_void, isize) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            let g: unsafe extern "C" fn(*const c_void, *const c_void, usize) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            unsafe {
                f(w, sel(c"setLevel:"), level);
                g(w, sel(c"setCollectionBehavior:"), behavior);
            }
        }
    };
    if on {
        window.set_decorations(false);
        // Niveau d'abord : placée avant, au niveau normal, la fenêtre était repoussée sous la
        // barre des menus par AppKit (30 points plus bas, mesuré le 15/12/2026). L'écran n'était
        // alors pas entièrement couvert et `WindowServer` composait chaque image (6 à 7 % de GPU
        // au lieu de 0,5 %, tools/banc-mac).
        set_level(level_cover, BEHAVIOR_COVER);
        // Aucun ajout du système : ni animation d'apparition, ni redimensionnement par les bords,
        // ni réduction dans le Dock (Cmd + M). La fenêtre de winit garde le clavier.
        if let Some(w) = ns_window() {
            let f: unsafe extern "C" fn(*const c_void, *const c_void, isize) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            let g: unsafe extern "C" fn(*const c_void, *const c_void, usize) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            unsafe {
                f(w, sel(c"setAnimationBehavior:"), 2); // NSWindowAnimationBehaviorNone
                g(w, sel(c"setStyleMask:"), 0); // NSWindowStyleMaskBorderless
            }
        }
        if let Some(m) = monitor {
            use winit::platform::macos::MonitorHandleExtMacOS;
            // Coordonnées en points, origine en haut à gauche de l'écran principal.
            let b = unsafe { CGDisplayBounds(m.native_id()) };
            let main = unsafe { CGDisplayBounds(CGMainDisplayID()) };
            if b.w > 0.0 && b.h > 0.0 {
                // Cadre AppKit (origine en bas à gauche de l'écran principal), posé tel quel :
                // `setFrame:display:` ne repousse pas une fenêtre sans bordure.
                let frame = CgRect {
                    x: b.x,
                    y: main.h - (b.y + b.h),
                    w: b.w,
                    h: b.h,
                };
                match ns_window() {
                    Some(w) => {
                        let f: unsafe extern "C" fn(*const c_void, *const c_void, CgRect, i8) =
                            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
                        unsafe { f(w, sel(c"setFrame:display:"), frame, 1) };
                    }
                    None => {
                        window.set_outer_position(winit::dpi::LogicalPosition::new(b.x, b.y));
                        let _ = window.request_inner_size(winit::dpi::LogicalSize::new(b.w, b.h));
                    }
                }
            }
        }
    } else {
        set_level(0, 0);
        if let Some(w) = ns_window() {
            let f: unsafe extern "C" fn(*const c_void, *const c_void, isize) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            unsafe { f(w, sel(c"setAnimationBehavior:"), 0) };
        }
        window.set_decorations(true);
    }
}
