//! Son de PowerPoint vers NDI (Windows 10 2004 et plus) : capture « loopback » WASAPI limitée au
//! processus POWERPNT.EXE (et ses enfants). Le son continue de sortir sur les haut-parleurs ; le
//! flux en reçoit une copie, qui part dans la même source NDI que l'image.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use windows::core::{implement, Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, BLOB, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

/// Processus dont on prend le son : POWERPNT.EXE, ou celui de `PPTSTAR_AUDIO_APP` (essais : nom
/// d'exécutable, par exemple `chrome.exe`).
fn target_name() -> String {
    std::env::var("PPTSTAR_AUDIO_APP").unwrap_or_else(|_| "POWERPNT.EXE".to_string())
}

fn find_pid(name: &str) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(name) {
                found = Some(e.th32ProcessID);
                break;
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// Réponse de l'activation asynchrone du client audio.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Handler(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Handler_Impl {
    fn ActivateCompleted(&self, _op: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Flux audio en cours ; l'arrêter, c'est le détruire.
pub struct AudioCapture {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl AudioCapture {
    pub fn start(sender: Arc<star_ndi::Sender>) -> Result<Self, String> {
        let name = target_name();
        let pid = find_pid(&name).ok_or_else(|| format!("Son : {name} n'est pas lancé"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let stop2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("son-powerpoint".into())
            .spawn(move || run(pid, sender, stop2, ready_tx))
            .map_err(|e| format!("Son : {e}"))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self { stop, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                stop.store(true, Ordering::Relaxed);
                Err("Son : l'activation de la capture n'a pas répondu".into())
            }
        }
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(pid: u32, sender: Arc<star_ndi::Sender>, stop: Arc<AtomicBool>, ready: mpsc::Sender<Result<(), String>>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        match open(pid) {
            Ok((client, capture, event)) => {
                let _ = ready.send(Ok(()));
                pump(&client, &capture, event, &sender, &stop);
                let _ = client.Stop();
                let _ = CloseHandle(event);
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        }
        CoUninitialize();
    }
}

unsafe fn open(pid: u32) -> Result<(IAudioClient, IAudioCaptureClient, HANDLE), String> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let prop = PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: &mut params as *mut _ as *mut u8,
                    },
                },
            }),
        },
    };
    // Le blob pointe sur la pile : PropVariantClear ne doit pas le libérer.
    let prop = std::mem::ManuallyDrop::new(prop);
    let (tx, rx) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Handler(tx).into();
    let op = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&*prop),
        &handler,
    )
    .map_err(|e| format!("Son : activation impossible ({e}) ; Windows 10 version 2004 minimum"))?;
    rx.recv_timeout(Duration::from_secs(4)).map_err(|_| "Son : l'activation n'a pas abouti".to_string())?;
    let mut hr = windows::core::HRESULT(0);
    let mut unk = None;
    op.GetActivateResult(&mut hr, &mut unk).map_err(|e| format!("Son : {e}"))?;
    hr.ok().map_err(|e| format!("Son : {e}"))?;
    let client: IAudioClient = unk.ok_or("Son : client audio absent")?.cast().map_err(|e| format!("Son : {e}"))?;
    let fmt = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * CHANNELS as u32 * 4,
        nBlockAlign: CHANNELS * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    client
        .Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            200_000, // 20 ms, en unités de 100 ns
            0,
            &fmt,
            None,
        )
        .map_err(|e| format!("Son : initialisation refusée ({e})"))?;
    let event = CreateEventW(None, false, false, PCWSTR::null()).map_err(|e| format!("Son : {e}"))?;
    client.SetEventHandle(event).map_err(|e| format!("Son : {e}"))?;
    let capture: IAudioCaptureClient = client.GetService().map_err(|e| format!("Son : {e}"))?;
    client.Start().map_err(|e| format!("Son : démarrage impossible ({e})"))?;
    Ok((client, capture, event))
}

unsafe fn pump(_client: &IAudioClient, capture: &IAudioCaptureClient, event: HANDLE, sender: &star_ndi::Sender, stop: &AtomicBool) {
    let ch = CHANNELS as usize;
    while !stop.load(Ordering::Relaxed) {
        if WaitForSingleObject(event, 100) != WAIT_OBJECT_0 {
            continue;
        }
        loop {
            let Ok(n) = capture.GetNextPacketSize() else { return };
            if n == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            if capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                return;
            }
            let frames_n = frames as usize;
            let mut planar = vec![0f32; frames_n * ch];
            // AUDCLNT_BUFFERFLAGS_SILENT (0x2) : silence, le tampon n'est pas à lire.
            if flags & 0x2 == 0 && !data.is_null() {
                let src = std::slice::from_raw_parts(data as *const f32, frames_n * ch);
                for i in 0..frames_n {
                    for c in 0..ch {
                        planar[c * frames_n + i] = src[i * ch + c];
                    }
                }
            }
            let _ = capture.ReleaseBuffer(frames);
            sender.send_audio(RATE as i32, CHANNELS as i32, frames as i32, &planar);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La capture « loopback » d'un processus s'ouvre et se referme proprement (explorer.exe est
    /// toujours là ; qu'il ne joue rien n'empêche pas le flux de démarrer).
    #[test]
    fn process_loopback_opens_and_closes() {
        let Ok(sender) = star_ndi::Sender::new("pptStar essai son") else {
            eprintln!("NDI absent : essai ignoré");
            return;
        };
        std::env::set_var("PPTSTAR_AUDIO_APP", "explorer.exe");
        let cap = AudioCapture::start(Arc::new(sender)).expect("capture du processus");
        std::thread::sleep(Duration::from_millis(800));
        drop(cap);
    }
}
