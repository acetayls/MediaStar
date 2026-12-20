//! Capture d'un écran par ScreenCaptureKit (macOS 14 et plus). `CGDisplayCreateImage` ne rend
//! rien pour l'écran virtuel quand un diaporama plein écran y tourne ; ScreenCaptureKit, si.
//! Une image à la fois (`SCScreenshotManager`) : assez pour l'aperçu et un NDI de quelques
//! dizaines d'images par seconde.

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

/// Ce que les blocs de ScreenCaptureKit renvoient par un canal, d'un fil à l'autre.
struct Sendable<T>(T);
unsafe impl<T> Send for Sendable<T> {}

pub struct Sck {
    display: Retained<SCDisplay>,
}

impl Sck {
    pub fn new(id: u32) -> Result<Self, String> {
        if objc2::runtime::AnyClass::get(c"SCScreenshotManager").is_none() {
            return Err("capture : ScreenCaptureKit demande macOS 14 ou plus".into());
        }
        let (tx, rx) = mpsc::channel::<Result<Sendable<Retained<SCDisplay>>, String>>();
        let block = block2::RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
            let r = match unsafe { Retained::retain(content) } {
                Some(c) => {
                    let list = unsafe { c.displays() };
                    match list.iter().find(|d| unsafe { d.displayID() } == id) {
                        Some(d) => Ok(Sendable(d)),
                        None => {
                            let ids: Vec<u32> = list.iter().map(|d| unsafe { d.displayID() }).collect();
                            Err(format!("écran {id} absent de ScreenCaptureKit (vus : {ids:?})"))
                        }
                    }
                }
                None => Err(unsafe { err.as_ref() }
                    .map(|e| e.localizedDescription().to_string())
                    .unwrap_or_else(|| "liste des écrans refusée (autorisation « Enregistrement de l'écran » ?)".into())),
            };
            let _ = tx.send(r);
        });
        unsafe {
            SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &block)
        };
        let display = rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "ScreenCaptureKit ne répond pas".to_string())??
            .0;
        Ok(Self { display })
    }

    /// Copie l'écran dans `buf` (BGRA, `w` x `h`, lignes jointives).
    pub fn grab(&self, buf: &mut [u8], w: usize, h: usize) -> Result<(), String> {
        let filter = unsafe {
            SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &self.display,
                &objc2_foundation::NSArray::new(),
            )
        };
        let config = unsafe { SCStreamConfiguration::new() };
        unsafe {
            config.setWidth(w);
            config.setHeight(h);
            config.setShowsCursor(false);
        }
        let (tx, rx) = mpsc::channel::<Result<Sendable<CFRetained<CGImage>>, String>>();
        let block = block2::RcBlock::new(move |img: *mut CGImage, err: *mut NSError| {
            let r = match NonNull::new(img) {
                Some(p) => Ok(Sendable(unsafe { CFRetained::retain(p) })),
                None => Err(unsafe { err.as_ref() }
                    .map(|e| e.localizedDescription().to_string())
                    .unwrap_or_else(|| "capture refusée".into())),
            };
            let _ = tx.send(r);
        });
        unsafe {
            SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &config, Some(&block))
        };
        let img = rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "ScreenCaptureKit ne répond pas".to_string())??
            .0;
        let space = CGColorSpace::new_device_rgb().ok_or("espace de couleurs")?;
        // Octets B, G, R, A.
        let bitmap = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
        let ctx = unsafe { CGBitmapContextCreate(buf.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), bitmap) }
            .ok_or("image en mémoire impossible")?;
        CGContext::draw_image(
            Some(&ctx),
            CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w as f64, height: h as f64 } },
            Some(&img),
        );
        Ok(())
    }
}
