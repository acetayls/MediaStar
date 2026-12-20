//! Capture d'un écran entier (Windows, GDI) : le diaporama est posé sur l'écran choisi, souvent
//! un écran virtuel, et c'est cet écran qu'on envoie en NDI.

/// Écran du bureau : rectangle en pixels dans le bureau virtuel.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub primary: bool,
    pub name: String,
    /// Identifiant système de l'écran (macOS : CGDirectDisplayID ; Windows : 0).
    pub id: u32,
    /// Description du moniteur donnée par le système (Windows : « Generic PnP Monitor »…, ou le nom
    /// du pilote d'écran virtuel) ; vide si inconnue.
    pub desc: String,
}

impl Monitor {
    /// Écran fourni par un pilote d'affichage virtuel (Windows).
    pub fn looks_virtual(&self) -> bool {
        let d = self.desc.to_lowercase();
        ["vdd", "virtual", "mtt", "idd"].iter().any(|k| d.contains(k))
    }
}

#[cfg(windows)]
mod imp {
    use super::Monitor;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, EnumDisplayMonitors,
        GetDC, GetDIBits, GetMonitorInfoW, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::SetProcessDPIAware;

    /// Pixels réels, pas mis à l'échelle par Windows : à appeler avant toute mesure d'écran.
    pub fn dpi_aware() {
        unsafe {
            let _ = SetProcessDPIAware();
        }
    }

    /// Nom du moniteur et de la carte derrière `\\.\DISPLAYn`.
    fn description(device: &[u16]) -> String {
        use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
        let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        let txt = |s: &[u16]| String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]);
        let mut out = String::new();
        unsafe {
            if EnumDisplayDevicesW(windows::core::PCWSTR(device.as_ptr()), 0, &mut d, 0).as_bool() {
                out = txt(&d.DeviceString);
            }
            let mut a = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            let mut i = 0;
            while EnumDisplayDevicesW(windows::core::PCWSTR::null(), i, &mut a, 0).as_bool() {
                if txt(&a.DeviceName) == txt(device) {
                    out = format!("{out} / {}", txt(&a.DeviceString));
                    break;
                }
                i += 1;
            }
        }
        out
    }

    pub fn monitors() -> Vec<Monitor> {
        unsafe extern "system" fn cb(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            let out = &mut *(data.0 as *mut Vec<Monitor>);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(h, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
                let r = info.monitorInfo.rcMonitor;
                let len = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
                out.push(Monitor {
                    x: r.left,
                    y: r.top,
                    w: r.right - r.left,
                    h: r.bottom - r.top,
                    primary: info.monitorInfo.dwFlags & 1 != 0,
                    name: String::from_utf16_lossy(&info.szDevice[..len]),
                    id: 0,
                    desc: description(&info.szDevice),
                });
            }
            BOOL(1)
        }
        let mut v: Vec<Monitor> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize));
        }
        // Écran principal en premier, puis de gauche à droite : numérotation stable.
        v.sort_by_key(|m| (!m.primary, m.x, m.y));
        v
    }

    /// Image BGRA (alpha à 255) d'un rectangle du bureau.
    pub struct Grabber {
        screen: HDC,
        mem: HDC,
        bmp: windows::Win32::Graphics::Gdi::HBITMAP,
        old: windows::Win32::Graphics::Gdi::HGDIOBJ,
        m: Monitor,
        pub buf: Vec<u8>,
    }

    impl Grabber {
        pub fn new(m: &Monitor) -> Result<Self, String> {
            unsafe {
                let screen = GetDC(None);
                if screen.is_invalid() {
                    return Err("capture : bureau inaccessible".into());
                }
                let mem = CreateCompatibleDC(Some(screen));
                let bmp = CreateCompatibleBitmap(screen, m.w, m.h);
                if mem.is_invalid() || bmp.is_invalid() {
                    ReleaseDC(None, screen);
                    return Err("capture : mémoire graphique indisponible".into());
                }
                let old = SelectObject(mem, bmp.into());
                Ok(Self {
                    screen,
                    mem,
                    bmp,
                    old,
                    m: m.clone(),
                    buf: vec![0; (m.w * m.h * 4) as usize],
                })
            }
        }

        /// Taille en pixels de l'image de `buf`.
        pub fn size(&self) -> (usize, usize) {
            (self.m.w.max(0) as usize, self.m.h.max(0) as usize)
        }

        /// Copie l'écran dans `buf` (BGRA, lignes jointives, de haut en bas).
        pub fn grab(&mut self) -> Result<(), String> {
            unsafe {
                BitBlt(self.mem, 0, 0, self.m.w, self.m.h, Some(self.screen), self.m.x, self.m.y, SRCCOPY | CAPTUREBLT)
                    .map_err(|e| format!("capture : {e}"))?;
                let mut bi = BITMAPINFO::default();
                bi.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.m.w,
                    biHeight: -self.m.h, // négatif : de haut en bas
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                };
                let n = GetDIBits(self.mem, self.bmp, 0, self.m.h as u32, Some(self.buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
                if n == 0 {
                    return Err("capture : lecture de l'image impossible".into());
                }
            }
            Ok(())
        }
    }

    impl Drop for Grabber {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.mem, self.old);
                let _ = DeleteObject(self.bmp.into());
                let _ = DeleteDC(self.mem);
                ReleaseDC(None, self.screen);
            }
        }
    }
}

#[cfg(windows)]
pub use imp::{dpi_aware, monitors, Grabber};

#[cfg(not(any(windows, target_os = "macos")))]
pub fn dpi_aware() {}

/// Pas de capture sur ce système (Linux : hors cible).
#[cfg(not(any(windows, target_os = "macos")))]
pub fn monitors() -> Vec<Monitor> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub struct Grabber {
    pub buf: Vec<u8>,
}

#[cfg(not(any(windows, target_os = "macos")))]
impl Grabber {
    pub fn new(_: &Monitor) -> Result<Self, String> {
        Err("capture d'écran pas disponible sur ce système".into())
    }
    pub fn size(&self) -> (usize, usize) {
        (0, 0)
    }
    pub fn grab(&mut self) -> Result<(), String> {
        Err("capture d'écran pas disponible sur ce système".into())
    }
}

/// macOS : CoreGraphics (`CGDisplayCreateImage`). L'appli doit avoir l'autorisation
/// « Enregistrement de l'écran » (Réglages Système > Confidentialité et sécurité) : sans elle,
/// macOS renvoie le fond d'écran seul, sans les fenêtres. À essayer sur un Mac.
#[cfg(target_os = "macos")]
mod mac {
    use super::Monitor;
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
        fn CGMainDisplayID() -> u32;
        fn CGDisplayBounds(id: u32) -> CGRect;
        fn CGDisplayPixelsWide(id: u32) -> usize;
        fn CGDisplayPixelsHigh(id: u32) -> usize;
        fn CGDisplayCreateImage(id: u32) -> *mut c_void;
        fn CGImageGetWidth(img: *mut c_void) -> usize;
        fn CGImageGetHeight(img: *mut c_void) -> usize;
        fn CGImageGetBytesPerRow(img: *mut c_void) -> usize;
        fn CGImageGetBitsPerPixel(img: *mut c_void) -> usize;
        fn CGImageGetDataProvider(img: *mut c_void) -> *mut c_void;
        fn CGDataProviderCopyData(p: *mut c_void) -> *const c_void;
        fn CGImageRelease(img: *mut c_void);
        fn CGDisplayIsActive(id: u32) -> u32;
        fn CGDisplayIsOnline(id: u32) -> u32;
        fn CGDisplayIsAsleep(id: u32) -> u32;
        fn CGDisplayIsInMirrorSet(id: u32) -> u32;
        fn CGPreflightScreenCaptureAccess() -> bool;
    }

    /// État CoreGraphics d'un écran, pour le journal.
    pub fn diag(id: u32) -> String {
        unsafe {
            format!("écran {id} : actif {}, en ligne {}, en veille {}, recopie {}, autorisation capture {}", CGDisplayIsActive(id), CGDisplayIsOnline(id), CGDisplayIsAsleep(id), CGDisplayIsInMirrorSet(id), CGPreflightScreenCaptureAccess())
        }
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFDataGetBytePtr(d: *const c_void) -> *const u8;
        fn CFDataGetLength(d: *const c_void) -> isize;
        fn CFRelease(o: *const c_void);
    }

    /// Les pixels sont déjà ceux de l'écran : rien à régler.
    pub fn dpi_aware() {}

    pub fn monitors() -> Vec<Monitor> {
        let mut ids = [0u32; 16];
        let mut n = 0u32;
        if unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) } != 0 {
            return Vec::new();
        }
        let main = unsafe { CGMainDisplayID() };
        let mut v: Vec<Monitor> = ids[..n as usize]
            .iter()
            .map(|&id| {
                let b = unsafe { CGDisplayBounds(id) };
                Monitor {
                    // Position en points (bureau virtuel), taille en pixels réels.
                    x: b.origin.x as i32,
                    y: b.origin.y as i32,
                    w: unsafe { CGDisplayPixelsWide(id) } as i32,
                    h: unsafe { CGDisplayPixelsHigh(id) } as i32,
                    primary: id == main,
                    name: format!("display {id}"),
                    id,
                    desc: String::new(),
                }
            })
            .collect();
        v.sort_by_key(|m| (!m.primary, m.x, m.y));
        v
    }

    pub struct Grabber {
        id: u32,
        w: usize,
        h: usize,
        /// ScreenCaptureKit, quand CGDisplayCreateImage ne rend rien (écran virtuel).
        sck: Option<crate::sck::Sck>,
        pub buf: Vec<u8>,
    }

    impl Grabber {
        pub fn new(m: &Monitor) -> Result<Self, String> {
            let (w, h) = (m.w.max(0) as usize, m.h.max(0) as usize);
            Ok(Self { id: m.id, w, h, sck: None, buf: vec![0; w * h * 4] })
        }

        fn grab_sck(&mut self) -> Result<(), String> {
            if self.sck.is_none() {
                self.sck = Some(crate::sck::Sck::new(self.id)?);
            }
            let (w, h) = (self.w, self.h);
            self.sck.as_ref().expect("sck").grab(&mut self.buf, w, h)
        }

        /// Taille en pixels de l'image de `buf` (celle de la dernière capture).
        pub fn size(&self) -> (usize, usize) {
            (self.w, self.h)
        }

        /// Copie l'écran dans `buf` (BGRA, lignes jointives, de haut en bas).
        pub fn grab(&mut self) -> Result<(), String> {
            if self.sck.is_some() {
                return self.grab_sck();
            }
            unsafe {
                let img = CGDisplayCreateImage(self.id);
                if img.is_null() {
                    // L'écran virtuel (diaporama plein écran) ne se laisse pas lire ainsi.
                    return self.grab_sck().map_err(|e| format!("capture : écran inaccessible ({e})"));
                }
                let result = (|| {
                    // Écran Retina : l'image est en pixels réels, deux fois la taille en points
                    // annoncée par CGDisplayPixelsWide. On suit la taille de l'image.
                    let (iw, ih) = (CGImageGetWidth(img), CGImageGetHeight(img));
                    if iw == 0 || ih == 0 {
                        return Err("capture : image vide".to_string());
                    }
                    if iw != self.w || ih != self.h {
                        self.w = iw;
                        self.h = ih;
                        self.buf = vec![0; iw * ih * 4];
                    }
                    if CGImageGetBitsPerPixel(img) != 32 {
                        return Err("capture : format de pixels inattendu".to_string());
                    }
                    let stride = CGImageGetBytesPerRow(img);
                    let data = CGDataProviderCopyData(CGImageGetDataProvider(img));
                    if data.is_null() {
                        return Err("capture : lecture de l'image impossible".to_string());
                    }
                    let len = CFDataGetLength(data).max(0) as usize;
                    let row = self.w * 4;
                    let r = if stride < row || len < stride * (self.h - 1) + row {
                        Err("capture : image incomplète".to_string())
                    } else {
                        let src = std::slice::from_raw_parts(CFDataGetBytePtr(data), len);
                        for y in 0..self.h {
                            self.buf[y * row..(y + 1) * row].copy_from_slice(&src[y * stride..y * stride + row]);
                        }
                        Ok(())
                    };
                    CFRelease(data);
                    r
                })();
                CGImageRelease(img);
                result
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::{diag, dpi_aware, monitors, Grabber};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Capture de l'écran principal, envoi en NDI et réception : la chaîne de pptStar sans
    /// PowerPoint. Ignoré sans bibliothèque NDI.
    #[test]
    fn ecran_vers_ndi() {
        if star_ndi::version().is_err() {
            eprintln!("NDI absent : essai ignoré");
            return;
        }
        dpi_aware();
        let m = monitors().into_iter().next().expect("un écran");
        assert!(m.primary && m.w > 0 && m.h > 0);
        let mut g = Grabber::new(&m).unwrap();
        g.grab().unwrap();
        // Un bureau n'est jamais entièrement noir ni entièrement uni.
        let first = &g.buf[..4];
        assert!(g.buf.chunks(4).any(|p| p != first), "image uniforme");
        let name = format!("pptstar-test-{}", std::process::id());
        let tx = star_ndi::Sender::new(&name).unwrap();
        let finder = star_ndi::Finder::new(true).unwrap();
        let src = (0..40)
            .find_map(|_| {
                finder.wait(250);
                finder.sources().into_iter().find(|s| s.name.contains(&name))
            })
            .expect("source vue");
        let rx = star_ndi::Receiver::connect(&src.name, "test").unwrap();
        let mut got = None;
        for _ in 0..200 {
            tx.send_bgra(m.w as usize, m.h as usize, m.w as usize * 4, false, (30, 1), &g.buf);
            if let Some(f) = rx.capture(50) {
                got = Some(f);
                break;
            }
        }
        let f = got.expect("image reçue");
        assert_eq!((f.width as i32, f.height as i32), (m.w, m.h));
        assert!(tx.connections() >= 1);
    }
}
