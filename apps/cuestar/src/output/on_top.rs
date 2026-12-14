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
    // Au-dessus de la barre des menus (24) et du Dock (20) : niveau des menus déroulants.
    const LEVEL_COVER: isize = 101;
    // Tous les Spaces, immobile, hors du cycle des fenêtres (Cmd + `).
    const BEHAVIOR_COVER: usize = (1 << 0) | (1 << 4) | (1 << 6);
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
        if let Some(m) = monitor {
            use winit::platform::macos::MonitorHandleExtMacOS;
            // Coordonnées en points, origine en haut à gauche de l'écran principal (comme winit).
            let b = unsafe { CGDisplayBounds(m.native_id()) };
            if b.w > 0.0 && b.h > 0.0 {
                window.set_outer_position(winit::dpi::LogicalPosition::new(b.x, b.y));
                let _ = window.request_inner_size(winit::dpi::LogicalSize::new(b.w, b.h));
            }
        }
        set_level(LEVEL_COVER, BEHAVIOR_COVER);
    } else {
        set_level(0, 0);
        window.set_decorations(true);
    }
}
