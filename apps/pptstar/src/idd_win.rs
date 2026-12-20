//! Écran virtuel Windows : pilote d'affichage indirect « Virtual Display Driver » (licence MIT,
//! signé par la SignPath Foundation), fourni avec l'installeur dans le dossier `idd\`.
//!
//! Windows n'a pas d'API pour créer un écran : le pilote ajoute un moniteur permanent que
//! PowerPoint et la capture d'écran traitent comme n'importe quel autre. L'installer ou le
//! retirer demande les droits administrateur (l'installeur les a ; sinon `pptstar --idd install`
//! relancé en administrateur).

use std::path::{Path, PathBuf};
use windows::core::{BOOL, GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;

/// Identifiant matériel du moniteur virtuel (le .inf déclare `Root\MttVDD`).
const HWID: &str = "Root\\MttVDD";
/// Classe « Display ».
const DISPLAY_CLASS: GUID = GUID::from_u128(0x4D36E968_E325_11CE_BFC1_08002BE10318);
/// Dossier où le pilote lit ses réglages (résolutions, fréquences).
pub const SETTINGS_DIR: &str = "C:\\VirtualDisplayDriver";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Le dossier du pilote à côté de l'exécutable : `idd\MttVDD.inf`.
pub fn bundled_dir() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.join("idd");
    d.join("MttVDD.inf").exists().then_some(d)
}

/// Parcourt les appareils « Display » ; `f` reçoit la liste et chaque appareil dont l'identifiant
/// matériel est celui du pilote. Retourne s'il y en avait.
fn each_device(mut f: impl FnMut(HDEVINFO, &SP_DEVINFO_DATA)) -> Result<bool, String> {
    unsafe {
        let set = SetupDiGetClassDevsW(Some(&DISPLAY_CLASS), PCWSTR::null(), None, DIGCF_PRESENT)
            .map_err(|e| format!("liste des écrans : {e}"))?;
        let mut found = false;
        let mut i = 0;
        loop {
            let mut data = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInfo(set, i, &mut data).is_err() {
                break;
            }
            i += 1;
            let mut buf = [0u8; 512];
            let mut size = 0u32;
            if SetupDiGetDeviceRegistryPropertyW(set, &data, SPDRP_HARDWAREID, None, Some(&mut buf), Some(&mut size)).is_ok() {
                let n = (size as usize).min(buf.len()) / 2;
                let text: String = String::from_utf16_lossy(&buf[..n * 2].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
                if text.to_lowercase().contains("mttvdd") {
                    found = true;
                    f(set, &data);
                }
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
        Ok(found)
    }
}

/// Le pilote est-il installé (moniteur virtuel présent) ?
pub fn installed() -> bool {
    each_device(|_, _| {}).unwrap_or(false)
}

/// Installe le pilote depuis `dir` (qui contient MttVDD.inf, .cat, .dll) et crée le moniteur.
/// Droits administrateur requis.
pub fn install(dir: &Path) -> Result<(), String> {
    let inf = dir.join("MttVDD.inf");
    if !inf.exists() {
        return Err(format!("pilote introuvable : {}", inf.display()));
    }
    // Réglages du pilote : résolutions proposées (1920x1080 par défaut).
    let _ = std::fs::create_dir_all(SETTINGS_DIR);
    let _ = std::fs::copy(dir.join("vdd_settings.xml"), Path::new(SETTINGS_DIR).join("vdd_settings.xml"));
    if installed() {
        // Déjà là : on met seulement le paquet à jour.
        return update_driver(&inf);
    }
    unsafe {
        let set = SetupDiCreateDeviceInfoList(Some(&DISPLAY_CLASS), None).map_err(|e| format!("création de l'appareil : {e}"))?;
        let mut data = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        let r = (|| -> Result<(), String> {
            SetupDiCreateDeviceInfoW(set, PCWSTR(wide("Display").as_ptr()), &DISPLAY_CLASS, PCWSTR::null(), None, DICD_GENERATE_ID, Some(&mut data))
                .map_err(|e| format!("création de l'appareil : {e}"))?;
            // Liste multi-chaînes : identifiant, puis deux zéros.
            let hw: Vec<u8> = HWID.encode_utf16().chain([0, 0]).flat_map(|c| c.to_le_bytes()).collect();
            SetupDiSetDeviceRegistryPropertyW(set, &mut data, SPDRP_HARDWAREID, Some(&hw)).map_err(|e| format!("identifiant matériel : {e}"))?;
            SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set, Some(&data)).map_err(|e| format!("enregistrement de l'appareil : {e}"))?;
            Ok(())
        })();
        let _ = SetupDiDestroyDeviceInfoList(set);
        r?;
    }
    update_driver(&inf)
}

fn update_driver(inf: &Path) -> Result<(), String> {
    let mut reboot = BOOL(0);
    unsafe {
        UpdateDriverForPlugAndPlayDevicesW(None, PCWSTR(wide(HWID).as_ptr()), PCWSTR(wide(&inf.to_string_lossy()).as_ptr()), INSTALLFLAG_FORCE, Some(&mut reboot))
            .map_err(|e| format!("installation du pilote : {e} (droits administrateur ? pilote signé ?)"))
    }
}

/// Retire le moniteur virtuel et son pilote.
pub fn remove() -> Result<(), String> {
    let mut err = None;
    each_device(|set, data| unsafe {
        if let Err(e) = DiUninstallDevice(windows::Win32::Foundation::HWND::default(), set, data, 0, None) {
            err = Some(format!("retrait du pilote : {e}"));
        }
    })?;
    err.map_or(Ok(()), Err)
}

/// Mode « pptstar --idd install|remove [dossier] » : lancé par l'installeur (administrateur).
pub fn cli(args: &[String]) -> i32 {
    let r = match args.first().map(String::as_str) {
        Some("install") => {
            let dir = args.get(1).map(PathBuf::from).or_else(bundled_dir);
            match dir {
                Some(d) => install(&d),
                None => Err("dossier du pilote introuvable (idd\\MttVDD.inf)".into()),
            }
        }
        Some("remove") => remove(),
        Some("status") => {
            println!("{}", if installed() { "installé" } else { "absent" });
            Ok(())
        }
        _ => Err("usage : pptstar --idd install [dossier] | remove | status".into()),
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Relance `pptstar --idd install` en administrateur (invite UAC) : pour un pptStar installé sans
/// le pilote, ou lancé sans installeur.
pub fn install_elevated() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = bundled_dir().ok_or("dossier « idd » introuvable à côté de pptstar.exe")?;
    let cmd = format!(
        "Start-Process -FilePath '{}' -ArgumentList '--idd','install','{}' -Verb RunAs -Wait -WindowStyle Hidden",
        exe.display(),
        dir.display()
    );
    let st = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &cmd]).status().map_err(|e| e.to_string())?;
    if st.success() {
        Ok(())
    } else {
        Err("installation refusée ou échouée".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn status_reads_without_changing_anything() {
        // Lecture seule : ne plante pas, qu'un pilote soit là ou non.
        let _ = super::installed();
    }

    #[test]
    fn bundled_driver_files_are_in_the_repo() {
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/windows/idd");
        for f in ["MttVDD.inf", "MttVDD.cat", "MttVDD.dll", "vdd_settings.xml", "LICENSE-VirtualDisplayDriver.txt"] {
            assert!(d.join(f).exists(), "{f} manque");
        }
    }
}
