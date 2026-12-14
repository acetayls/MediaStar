//! Chargement d'un fichier `.vst3` et lecture de sa fabrique de plugins.

use std::path::{Path, PathBuf};

use vst3::ComPtr;
use vst3::Steinberg::{
    IPluginFactory, IPluginFactory2, IPluginFactory2Trait, IPluginFactoryTrait, PClassInfo,
    PClassInfo2,
};

use crate::protocol::PluginInfo;

/// Catégorie VST3 des plugins audio (les autres classes sont les interfaces d'édition).
const AUDIO_CLASS: &str = "Audio Module Class";

/// Un fichier de plugin chargé. Reste chargé tant qu'un plugin qu'il a créé existe.
pub struct Module {
    factory: Option<ComPtr<IPluginFactory>>,
    path: PathBuf,
    // Gardée pour `exit` à la fermeture, après la fabrique.
    lib: Option<libloading::Library>,
    #[cfg(target_os = "macos")]
    bundle: core_foundation_sys::bundle::CFBundleRef,
}

/// Chemin de la bibliothèque dans un dossier `.vst3` pour ce système et cette architecture.
fn binary_path(bundle: &Path) -> PathBuf {
    if bundle.is_file() {
        // Ancien format Windows : un seul fichier `.vst3` (DLL).
        return bundle.to_path_buf();
    }
    let stem = bundle
        .file_stem()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    let contents = bundle.join("Contents");
    #[cfg(windows)]
    {
        let arch = if cfg!(target_arch = "aarch64") {
            ["arm64-win", "arm64ec-win", "arm64x-win"].as_slice()
        } else {
            ["x86_64-win"].as_slice()
        };
        let mut file = stem;
        file.push(".vst3");
        for a in arch {
            let p = contents.join(a).join(&file);
            if p.is_file() {
                return p;
            }
        }
        contents.join(arch[0]).join(file)
    }
    #[cfg(target_os = "macos")]
    {
        contents.join("MacOS").join(stem)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let arch = if cfg!(target_arch = "aarch64") {
            "aarch64-linux"
        } else {
            "x86_64-linux"
        };
        let mut file = stem;
        file.push(".so");
        contents.join(arch).join(file)
    }
}

/// Texte C d'un tableau de taille fixe.
pub fn c_str(bytes: &[std::ffi::c_char]) -> String {
    let b: Vec<u8> = bytes
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8)
        .collect();
    String::from_utf8_lossy(&b).trim().to_string()
}

pub fn cid_hex(cid: &[std::ffi::c_char; 16]) -> String {
    cid.iter().map(|b| format!("{:02X}", *b as u8)).collect()
}

pub fn cid_from_hex(s: &str) -> Option<[std::ffi::c_char; 16]> {
    if s.len() != 32 {
        return None;
    }
    let mut out = [0 as std::ffi::c_char; 16];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()? as std::ffi::c_char;
    }
    Some(out)
}

impl Module {
    /// Charge le fichier `.vst3` (dossier ou fichier).
    pub fn load(bundle: &Path) -> Result<Self, String> {
        let bin = binary_path(bundle);
        if !bin.exists() {
            return Err(format!("bibliothèque introuvable : {}", bin.display()));
        }
        // Souvent un plugin protégé (iLok…) sans licence sur ce PC, ou une bibliothèque manquante.
        let lib = unsafe { libloading::Library::new(&bin) }.map_err(|e| {
            format!("le système refuse de le charger (licence ou protection absente ?) : {e}")
        })?;
        #[cfg(target_os = "macos")]
        let bundle_ref = unsafe { mac::create_bundle(bundle) };
        unsafe {
            #[cfg(windows)]
            if let Ok(init) = lib.get::<unsafe extern "system" fn() -> bool>(b"InitDll\0") {
                if !init() {
                    return Err("InitDll a échoué".into());
                }
            }
            #[cfg(target_os = "macos")]
            {
                let entry = lib
                    .get::<unsafe extern "C" fn(core_foundation_sys::bundle::CFBundleRef) -> bool>(b"bundleEntry\0")
                    .or_else(|_| lib.get::<unsafe extern "C" fn(core_foundation_sys::bundle::CFBundleRef) -> bool>(b"BundleEntry\0"));
                if let Ok(entry) = entry {
                    if !entry(bundle_ref) {
                        return Err("bundleEntry a échoué".into());
                    }
                }
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                if let Ok(entry) =
                    lib.get::<unsafe extern "C" fn(*mut std::ffi::c_void) -> bool>(b"ModuleEntry\0")
                {
                    // La poignée attendue est celle de dlopen : on rouvre la même bibliothèque.
                    let handle = libc::dlopen(
                        std::ffi::CString::new(bin.as_os_str().as_encoded_bytes())
                            .unwrap_or_default()
                            .as_ptr(),
                        libc::RTLD_LAZY | libc::RTLD_NOLOAD,
                    );
                    let ok = entry(handle);
                    if !handle.is_null() {
                        libc::dlclose(handle);
                    }
                    if !ok {
                        return Err("ModuleEntry a échoué".into());
                    }
                }
            }
            let get = lib
                .get::<unsafe extern "system" fn() -> *mut IPluginFactory>(b"GetPluginFactory\0")
                .map_err(|_| "pas un plugin VST3 (GetPluginFactory absent)".to_string())?;
            let raw = get();
            let factory = ComPtr::from_raw(raw).ok_or("fabrique de plugins vide")?;
            Ok(Self {
                factory: Some(factory),
                path: bundle.to_path_buf(),
                lib: Some(lib),
                #[cfg(target_os = "macos")]
                bundle: bundle_ref,
            })
        }
    }

    pub fn factory(&self) -> &ComPtr<IPluginFactory> {
        self.factory
            .as_ref()
            .expect("fabrique présente jusqu'à la fermeture")
    }

    /// Les effets audio proposés par ce fichier.
    pub fn effects(&self) -> Vec<PluginInfo> {
        let mut out = Vec::new();
        unsafe {
            let mut finfo = std::mem::zeroed::<vst3::Steinberg::PFactoryInfo>();
            let factory_vendor =
                if self.factory().getFactoryInfo(&mut finfo) == vst3::Steinberg::kResultOk {
                    c_str(&finfo.vendor)
                } else {
                    String::new()
                };
            let f2 = self.factory().cast::<IPluginFactory2>();
            let n = self.factory().countClasses();
            for i in 0..n {
                let (category, name, cid, sub, vendor, version) = if let Some(f2) = &f2 {
                    let mut info = std::mem::zeroed::<PClassInfo2>();
                    if f2.getClassInfo2(i, &mut info) != vst3::Steinberg::kResultOk {
                        continue;
                    }
                    (
                        c_str(&info.category),
                        c_str(&info.name),
                        info.cid,
                        c_str(&info.subCategories),
                        c_str(&info.vendor),
                        c_str(&info.version),
                    )
                } else {
                    let mut info = std::mem::zeroed::<PClassInfo>();
                    if self.factory().getClassInfo(i, &mut info) != vst3::Steinberg::kResultOk {
                        continue;
                    }
                    (
                        c_str(&info.category),
                        c_str(&info.name),
                        info.cid,
                        String::new(),
                        String::new(),
                        String::new(),
                    )
                };
                if category != AUDIO_CLASS {
                    continue;
                }
                // Instruments et générateurs n'ont pas leur place en insertion.
                let lower = sub.to_lowercase();
                if lower.contains("instrument") && !lower.contains("fx") {
                    continue;
                }
                out.push(PluginInfo {
                    name,
                    vendor: if vendor.is_empty() {
                        factory_vendor.clone()
                    } else {
                        vendor
                    },
                    version,
                    category: sub,
                    cid: cid_hex(&cid),
                    path: self.path.to_string_lossy().into_owned(),
                });
            }
        }
        out
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        // La fabrique d'abord, puis la sortie du module, puis la bibliothèque.
        unsafe {
            drop(self.factory.take());
            if let Some(lib) = self.lib.take() {
                #[cfg(windows)]
                if let Ok(exit) = lib.get::<unsafe extern "system" fn() -> bool>(b"ExitDll\0") {
                    exit();
                }
                #[cfg(target_os = "macos")]
                {
                    if let Ok(exit) = lib.get::<unsafe extern "C" fn() -> bool>(b"bundleExit\0") {
                        exit();
                    }
                    if !self.bundle.is_null() {
                        core_foundation_sys::base::CFRelease(self.bundle as _);
                    }
                }
                #[cfg(all(unix, not(target_os = "macos")))]
                if let Ok(exit) = lib.get::<unsafe extern "C" fn() -> bool>(b"ModuleExit\0") {
                    exit();
                }
                // Certains plugins laissent des threads ou des destructeurs : on ne décharge
                // jamais la bibliothèque (l'hôte est un processus jetable).
                std::mem::forget(lib);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use core_foundation_sys::bundle::{CFBundleCreate, CFBundleRef};
    use core_foundation_sys::url::CFURLCreateFromFileSystemRepresentation;
    use std::path::Path;

    pub unsafe fn create_bundle(path: &Path) -> CFBundleRef {
        let bytes = path.as_os_str().as_encoded_bytes();
        let url = CFURLCreateFromFileSystemRepresentation(
            std::ptr::null(),
            bytes.as_ptr(),
            bytes.len() as _,
            1,
        );
        if url.is_null() {
            return std::ptr::null_mut();
        }
        let b = CFBundleCreate(std::ptr::null(), url);
        core_foundation_sys::base::CFRelease(url as _);
        b
    }
}
