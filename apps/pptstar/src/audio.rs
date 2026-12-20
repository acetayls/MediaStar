//! Son de PowerPoint vers NDI (macOS) : un flux ScreenCaptureKit qui ne prend que l'audio de
//! l'application PowerPoint (macOS 13 et plus). Le son continue de sortir sur les haut-parleurs
//! du Mac ; le flux en reçoit une copie, qui part dans la même source NDI que l'image.

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCRunningApplication, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamOutput, SCStreamOutputType,
};
use std::ffi::c_void;
use std::sync::{mpsc, Arc};
use std::time::Duration;

const POWERPOINT: &str = "com.microsoft.Powerpoint";

/// Application dont on prend le son : PowerPoint, ou celle de `PPTSTAR_AUDIO_APP` (essais).
fn target() -> String {
    std::env::var("PPTSTAR_AUDIO_APP").unwrap_or_else(|_| POWERPOINT.to_string())
}

#[repr(C)]
struct Asbd {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[repr(C)]
struct AudioBuffer {
    channels: u32,
    byte_size: u32,
    data: *mut c_void,
}

#[link(name = "CoreMedia", kind = "framework")]
extern "C" {
    fn CMSampleBufferGetNumSamples(sbuf: *const c_void) -> isize;
    fn CMSampleBufferGetFormatDescription(sbuf: *const c_void) -> *const c_void;
    fn CMAudioFormatDescriptionGetStreamBasicDescription(desc: *const c_void) -> *const Asbd;
    fn CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
        sbuf: *const c_void,
        size_needed: *mut usize,
        list: *mut c_void,
        list_size: usize,
        block_alloc: *const c_void,
        data_alloc: *const c_void,
        flags: u32,
        block_out: *mut *mut c_void,
    ) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(o: *const c_void);
}

struct Ivars {
    sender: Arc<star_ndi::Sender>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "PptStarAudioOutput"]
    #[ivars = Ivars]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn did_output(&self, _stream: &SCStream, buffer: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Audio {
                forward(buffer as *const CMSampleBuffer as *const c_void, &self.ivars().sender);
            }
        }
    }
);

impl Output {
    fn new(sender: Arc<star_ndi::Sender>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { sender });
        unsafe { msg_send![super(this), init] }
    }
}

/// Un tampon audio de ScreenCaptureKit vers NDI (flottants, un canal après l'autre).
fn forward(sbuf: *const c_void, sender: &star_ndi::Sender) {
    unsafe {
        let samples = CMSampleBufferGetNumSamples(sbuf);
        let desc = CMSampleBufferGetFormatDescription(sbuf);
        if samples <= 0 || desc.is_null() {
            return;
        }
        let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(desc);
        if asbd.is_null() {
            return;
        }
        let a = &*asbd;
        // Flottants 32 bits seulement (ce que ScreenCaptureKit livre).
        if a.bits_per_channel != 32 || a.format_flags & 1 == 0 {
            return;
        }
        let non_interleaved = a.format_flags & (1 << 5) != 0;
        let channels = a.channels_per_frame as usize;
        let n = samples as usize;

        let mut need = 0usize;
        let st = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sbuf, &mut need, std::ptr::null_mut(), 0, std::ptr::null(), std::ptr::null(), 0, std::ptr::null_mut(),
        );
        if need == 0 && st != 0 {
            return;
        }
        // Liste de tampons (de taille variable), alignée sur 8 octets.
        let mut raw = vec![0u64; need.div_ceil(8).max(1)];
        let mut block: *mut c_void = std::ptr::null_mut();
        let st = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sbuf, std::ptr::null_mut(), raw.as_mut_ptr().cast(), need, std::ptr::null(), std::ptr::null(), 0, &mut block,
        );
        if st != 0 {
            return;
        }
        let count = *(raw.as_ptr() as *const u32) as usize;
        let bufs = (raw.as_ptr() as *const u8).add(8) as *const AudioBuffer;
        let mut planar = vec![0f32; channels * n];
        if non_interleaved {
            for c in 0..count.min(channels) {
                let b = &*bufs.add(c);
                let len = (b.byte_size as usize / 4).min(n);
                std::ptr::copy_nonoverlapping(b.data as *const f32, planar.as_mut_ptr().add(c * n), len);
            }
        } else if count >= 1 {
            let b = &*bufs;
            let frames = (b.byte_size as usize / 4 / channels.max(1)).min(n);
            let src = std::slice::from_raw_parts(b.data as *const f32, frames * channels);
            for f in 0..frames {
                for c in 0..channels {
                    planar[c * n + f] = src[f * channels + c];
                }
            }
        }
        if !block.is_null() {
            CFRelease(block);
        }
        sender.send_audio(a.sample_rate as i32, channels as i32, n as i32, &planar);
    }
}

/// Flux audio en cours ; l'arrêter, c'est le détruire.
pub struct AudioCapture {
    stream: Retained<SCStream>,
    _output: Retained<Output>,
    _queue: DispatchRetained<DispatchQueue>,
}

impl AudioCapture {
    /// Démarre la copie du son de PowerPoint vers `sender`. Échoue si PowerPoint n'est pas lancé.
    pub fn start(sender: Arc<star_ndi::Sender>) -> Result<Self, String> {
        let (display, app) = find()?;
        unsafe {
            let filter = match app {
                Some(app) => SCContentFilter::initWithDisplay_includingApplications_exceptingWindows(
                    SCContentFilter::alloc(),
                    &display,
                    &NSArray::from_retained_slice(&[app]),
                    &NSArray::new(),
                ),
                // Essai (PPTSTAR_AUDIO_APP=*) : tout le son du Mac.
                None => SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &NSArray::new()),
            };
            let config = SCStreamConfiguration::new();
            config.setCapturesAudio(true);
            config.setSampleRate(48000);
            config.setChannelCount(2);
            config.setExcludesCurrentProcessAudio(true);
            // L'image du flux ne sert pas : la plus petite et la plus lente possible.
            config.setWidth(2);
            config.setHeight(2);
            config.setMinimumFrameInterval(CMTime { value: 1, timescale: 1, flags: objc2_core_media::CMTimeFlags::Valid, epoch: 0 });
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &config, None);
            let queue = DispatchQueue::new("pptstar.audio", None);
            let output = Output::new(sender);
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*output),
                    SCStreamOutputType::Audio,
                    Some(&queue),
                )
                .map_err(|e| format!("son : {}", e.localizedDescription()))?;
            let (tx, rx) = mpsc::channel::<Option<String>>();
            let block = block2::RcBlock::new(move |err: *mut NSError| {
                let _ = tx.send(err.as_ref().map(|e| e.localizedDescription().to_string()));
            });
            stream.startCaptureWithCompletionHandler(Some(&block));
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(None) => Ok(Self { stream, _output: output, _queue: queue }),
                Ok(Some(e)) => Err(format!("son : {e}")),
                Err(_) => Err("son : ScreenCaptureKit ne répond pas".into()),
            }
        }
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) };
    }
}

struct Sendable<T>(T);
unsafe impl<T> Send for Sendable<T> {}

/// Un écran (le filtre en exige un) et l'application PowerPoint.
fn find() -> Result<(Retained<SCDisplay>, Option<Retained<SCRunningApplication>>), String> {
    if objc2::runtime::AnyClass::get(c"SCStream").is_none() {
        return Err("son : ScreenCaptureKit absent".into());
    }
    type Found = Result<Sendable<(Retained<SCDisplay>, Option<Retained<SCRunningApplication>>)>, String>;
    let (tx, rx) = mpsc::channel::<Found>();
    let block = block2::RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
        let r: Found = match unsafe { Retained::retain(content) } {
            Some(c) => unsafe {
                let app = c.applications().iter().find(|a| a.bundleIdentifier().to_string() == target());
                let display = c.displays().iter().next();
                match (display, app) {
                    (Some(d), _) if target() == "*" => Ok(Sendable((d, None))),
                    (Some(d), Some(a)) => Ok(Sendable((d, Some(a)))),
                    (_, None) => Err("PowerPoint n'est pas lancé".to_string()),
                    _ => Err("aucun écran".to_string()),
                }
            },
            None => Err(unsafe { err.as_ref() }
                .map(|e| e.localizedDescription().to_string())
                .unwrap_or_else(|| "liste des applications refusée".into())),
        };
        let _ = tx.send(r);
    });
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &block)
    };
    rx.recv_timeout(Duration::from_secs(3))
        .map_err(|_| "ScreenCaptureKit ne répond pas".to_string())?
        .map(|s| s.0)
        .map_err(|e| format!("son : {e}"))
}
