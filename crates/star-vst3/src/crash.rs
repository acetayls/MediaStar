//! Diagnostic des plantages de l'hôte : l'étape en cours (charger, ouvrir la fenêtre de tel
//! plugin…) et, si un plugin plante, le code d'erreur et le fichier fautif, écrits sur la
//! sortie d'erreur. L'appli recopie ces lignes dans son journal.

use std::sync::atomic::{AtomicUsize, Ordering};

const CAP: usize = 240;
static mut STEP: [u8; CAP] = [0; CAP];
static STEP_LEN: AtomicUsize = AtomicUsize::new(0);

/// Note l'étape en cours (thread principal de l'hôte).
pub fn step(text: &str) {
    let b = text.as_bytes();
    let n = b.len().min(CAP);
    STEP_LEN.store(0, Ordering::Release);
    unsafe {
        let dst = std::ptr::addr_of_mut!(STEP) as *mut u8;
        std::ptr::copy_nonoverlapping(b.as_ptr(), dst, n);
    }
    STEP_LEN.store(n, Ordering::Release);
}

fn current_step() -> &'static [u8] {
    let n = STEP_LEN.load(Ordering::Acquire);
    unsafe { std::slice::from_raw_parts(std::ptr::addr_of!(STEP) as *const u8, n) }
}

/// Installe le gestionnaire de plantage du processus hôte.
pub fn install() {
    // Les paniques Rust passent aussi par la sortie d'erreur, avec l'étape.
    std::panic::set_hook(Box::new(|info| {
        eprintln!(
            "PLANTAGE : {info} (pendant : {})",
            String::from_utf8_lossy(current_step())
        );
    }));
    #[cfg(windows)]
    windows::install();
    #[cfg(unix)]
    unix::install();
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{EXCEPTION_STACK_OVERFLOW, HMODULE};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameA, GetModuleHandleExA, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };

    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        let mut code = 0u32;
        let mut addr = std::ptr::null_mut();
        if !info.is_null() && !(*info).ExceptionRecord.is_null() {
            code = (*(*info).ExceptionRecord).ExceptionCode as u32;
            addr = (*(*info).ExceptionRecord).ExceptionAddress;
        }
        let mut module: HMODULE = std::ptr::null_mut();
        let mut name = [0u8; 260];
        let mut len = 0;
        if GetModuleHandleExA(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            addr as *const u8,
            &mut module,
        ) != 0
        {
            len = GetModuleFileNameA(module, name.as_mut_ptr(), name.len() as u32) as usize;
        }
        let what = if code == EXCEPTION_STACK_OVERFLOW as u32 {
            " (pile pleine)"
        } else {
            ""
        };
        eprintln!(
            "PLANTAGE : exception 0x{code:08X}{what} à {addr:?} dans {} (pendant : {})",
            String::from_utf8_lossy(&name[..len.min(name.len())]),
            String::from_utf8_lossy(super::current_step())
        );
        // Laisse Windows terminer le processus.
        0
    }

    pub fn install() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }
}

#[cfg(unix)]
mod unix {
    extern "C" fn handler(sig: libc::c_int, info: *mut libc::siginfo_t, _ctx: *mut libc::c_void) {
        unsafe {
            let addr = if info.is_null() {
                std::ptr::null_mut()
            } else {
                (*info).si_addr()
            };
            let msg = format!(
                "PLANTAGE : signal {sig} (adresse {addr:?}) pendant : {}\n",
                String::from_utf8_lossy(super::current_step())
            );
            libc::write(2, msg.as_ptr() as *const libc::c_void, msg.len());
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
    }

    pub fn install() {
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = handler as *const () as usize;
            sa.sa_flags = libc::SA_SIGINFO | libc::SA_RESETHAND;
            for sig in [
                libc::SIGSEGV,
                libc::SIGBUS,
                libc::SIGILL,
                libc::SIGFPE,
                libc::SIGABRT,
            ] {
                libc::sigaction(sig, &sa, std::ptr::null_mut());
            }
        }
    }
}
