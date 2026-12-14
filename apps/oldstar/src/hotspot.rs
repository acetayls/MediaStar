//! Point d'accès Wi-Fi créé par l'ordinateur, pour que les tablettes s'y connectent sans
//! routeur.
//!
//! - Windows : « Point d'accès mobile » (API WinRT NetworkOperatorTetheringManager, appelée par
//!   Windows PowerShell). Windows exige une connexion à partager (Ethernet, Wi-Fi…), même sans
//!   Internet ; sans aucune connexion, il refuse. Adresse du PC : 192.168.137.1 en général.
//! - Linux : NetworkManager (`nmcli device wifi hotspot`), sans connexion à partager. La carte
//!   Wi-Fi quitte en général le réseau auquel elle était connectée. Adresse : 10.42.0.1.
//! - macOS : aucune API publique. On ouvre Réglages > Partage (Partage Internet), qui demande
//!   lui aussi une connexion à partager.
//!
//! Les commandes tournent dans un thread : la fenêtre ne se bloque pas. Un point d'accès
//! démarré par OldStar est arrêté à la fermeture si `stop_on_exit`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use crate::config::HotspotConfig;
use crate::journal;

/// Nom de la connexion NetworkManager créée sous Linux.
#[cfg(all(unix, not(target_os = "macos")))]
const NM_NAME: &str = "OldStar";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub enum State {
    #[default]
    Unknown,
    Off,
    Starting,
    On,
    Stopping,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub state: State,
    /// Adresse du PC sur le point d'accès, si connue.
    pub ip: String,
    /// Appareils connectés (Windows seulement).
    pub clients: Option<u32>,
    pub error: String,
    pub checked: Option<Instant>,
}

/// Ce que le système permet.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// OldStar démarre et arrête le point d'accès lui-même.
    Native,
    /// macOS : seulement ouvrir les réglages de partage.
    Settings,
}

pub fn support() -> Support {
    if cfg!(target_os = "macos") {
        Support::Settings
    } else {
        Support::Native
    }
}

static STATUS: Mutex<Status> = Mutex::new(Status {
    state: State::Unknown,
    ip: String::new(),
    clients: None,
    error: String::new(),
    checked: None,
});
static BUSY: AtomicBool = AtomicBool::new(false);
/// Démarré par OldStar (à arrêter à la fermeture).
static OURS: AtomicBool = AtomicBool::new(false);
static STOP_ON_EXIT: AtomicBool = AtomicBool::new(true);

pub fn status() -> Status {
    STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

fn set(f: impl FnOnce(&mut Status)) {
    if let Ok(mut s) = STATUS.lock() {
        f(&mut s);
    }
}

/// Nom et mot de passe acceptés par les systèmes (WPA2 : 8 à 63 caractères).
pub fn validate(ssid: &str, password: &str) -> Result<(), &'static str> {
    if ssid.trim().is_empty() || ssid.len() > 32 {
        return Err("ssid");
    }
    if password.chars().count() < 8 || password.chars().count() > 63 {
        return Err("password");
    }
    Ok(())
}

/// Texte du QR code « rejoindre ce Wi-Fi » (lu par l'appareil photo d'iOS 11+ et d'Android 10+).
pub fn wifi_qr_text(ssid: &str, password: &str) -> String {
    fn esc(s: &str) -> String {
        let mut o = String::new();
        for c in s.chars() {
            if matches!(c, '\\' | ';' | ',' | ':' | '"') {
                o.push('\\');
            }
            o.push(c);
        }
        o
    }
    format!("WIFI:T:WPA;S:{};P:{};;", esc(ssid), esc(password))
}

/// Lance une commande dans un thread si aucune n'est en cours.
fn spawn(f: impl FnOnce() + Send + 'static) -> bool {
    if BUSY.swap(true, Ordering::AcqRel) {
        return false;
    }
    std::thread::Builder::new()
        .name("hotspot".into())
        .spawn(move || {
            f();
            BUSY.store(false, Ordering::Release);
        })
        .map(|_| true)
        .unwrap_or_else(|_| {
            BUSY.store(false, Ordering::Release);
            false
        })
}

/// Comme `spawn`, mais attend la fin de la commande en cours (une lecture d'état prend 1 à
/// 3 s) au lieu d'abandonner : un démarrage ou un arrêt demandé n'est jamais perdu.
fn spawn_waiting(f: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("hotspot".into())
        .spawn(move || {
            while BUSY.swap(true, Ordering::AcqRel) {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            f();
            BUSY.store(false, Ordering::Release);
        });
    if let Err(e) = spawned {
        set(|s| s.error = e.to_string());
    }
}

pub fn start(cfg: HotspotConfig) {
    STOP_ON_EXIT.store(cfg.stop_on_exit, Ordering::Relaxed);
    if support() == Support::Settings {
        open_settings();
        return;
    }
    if let Err(what) = validate(&cfg.ssid, &cfg.password) {
        let msg = if what == "ssid" {
            "nom du réseau vide ou trop long (32 caractères au plus)"
        } else {
            "mot de passe de 8 à 63 caractères"
        };
        set(|s| s.error = msg.into());
        return;
    }
    set(|s| {
        s.state = State::Starting;
        s.error.clear();
    });
    spawn_waiting(move || {
        journal::info(&format!(
            "Point d'accès Wi-Fi : démarrage de « {} »",
            cfg.ssid
        ));
        match sys::start(&cfg) {
            Ok(()) => {
                OURS.store(true, Ordering::Relaxed);
                journal::info("Point d'accès Wi-Fi démarré");
            }
            Err(e) => {
                journal::error(&format!("Point d'accès Wi-Fi non démarré : {e}"));
                set(|s| s.error = e);
            }
        }
        update(sys::query());
    });
}

pub fn stop() {
    if support() == Support::Settings {
        open_settings();
        return;
    }
    set(|s| {
        s.state = State::Stopping;
        s.error.clear();
    });
    spawn_waiting(|| {
        match sys::stop() {
            Ok(()) => {
                OURS.store(false, Ordering::Relaxed);
                journal::info("Point d'accès Wi-Fi arrêté");
            }
            Err(e) => {
                journal::error(&format!("Point d'accès Wi-Fi non arrêté : {e}"));
                set(|s| s.error = e);
            }
        }
        update(sys::query());
    });
}

/// Relit l'état (sans bloquer) si la dernière lecture date de plus de `max_age_s` secondes.
pub fn refresh(max_age_s: u64) {
    if support() == Support::Settings {
        return;
    }
    let old = status()
        .checked
        .map(|t| t.elapsed().as_secs() >= max_age_s)
        .unwrap_or(true);
    if old {
        spawn(|| update(sys::query()));
    }
}

fn update(r: Result<(State, String, Option<u32>), String>) {
    set(|s| {
        s.checked = Some(Instant::now());
        match r {
            Ok((state, ip, clients)) => {
                s.state = state;
                s.ip = ip;
                s.clients = clients;
            }
            Err(e) => {
                s.state = State::Unknown;
                if s.error.is_empty() {
                    s.error = e;
                }
            }
        }
    });
}

/// À la fermeture d'OldStar : arrête le point d'accès s'il a été démarré ici (bloquant).
pub fn stop_if_ours() {
    if OURS.load(Ordering::Relaxed) && STOP_ON_EXIT.load(Ordering::Relaxed) {
        match sys::stop() {
            Ok(()) => journal::info("Point d'accès Wi-Fi arrêté (fermeture d'OldStar)"),
            Err(e) => journal::warn(&format!(
                "Point d'accès Wi-Fi non arrêté à la fermeture : {e}"
            )),
        }
    }
}

/// Ouvre les réglages du système où l'on crée un point d'accès à la main.
pub fn open_settings() {
    #[cfg(windows)]
    crate::ui::open_url("ms-settings:network-mobilehotspot");
    #[cfg(target_os = "macos")]
    {
        let major: u32 = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .split('.')
                    .next()
                    .and_then(|v| v.trim().parse().ok())
            })
            .unwrap_or(13);
        let pane = if major >= 13 {
            "x-apple.systempreferences:com.apple.Sharing-Settings.extension"
        } else {
            "x-apple.systempreferences:com.apple.preferences.sharing"
        };
        crate::ui::open_url(pane);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if std::process::Command::new("nm-connection-editor")
            .spawn()
            .is_err()
        {
            journal::warn("nm-connection-editor introuvable : ouvrez les réglages Wi-Fi du bureau");
        }
    }
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
mod sys {
    use super::State;
    use crate::config::HotspotConfig;
    use std::os::windows::process::CommandExt;

    /// Script Windows PowerShell 5.1 (WinRT). Action, nom et mot de passe passent par
    /// l'environnement : rien à échapper.
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
try {
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $m = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 }
  $opT = ($m | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
  $actT = ($m | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' })[0]
  function AwaitOp($op, $t) { $k = $opT.MakeGenericMethod($t).Invoke($null, @($op)); $k.Wait(-1) | Out-Null; $k.Result }
  function AwaitAct($a) { $k = $actT.Invoke($null, @($a)); $k.Wait(-1) | Out-Null }
  [void][Windows.Networking.Connectivity.NetworkInformation,Windows.Networking.Connectivity,ContentType=WindowsRuntime]
  [void][Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager,Windows.Networking.NetworkOperators,ContentType=WindowsRuntime]
  [void][Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult,Windows.Networking.NetworkOperators,ContentType=WindowsRuntime]
  $p = [Windows.Networking.Connectivity.NetworkInformation]::GetInternetConnectionProfile()
  if ($p -eq $null) {
    $p = [Windows.Networking.Connectivity.NetworkInformation]::GetConnectionProfiles() | Where-Object { $_.GetNetworkConnectivityLevel() -ne 'None' } | Select-Object -First 1
  }
  if ($p -eq $null) { 'ERR noprofile'; exit }
  $tm = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::CreateFromConnectionProfile($p)
  $rt = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult]
  if ($env:OLDSTAR_HS_ACTION -eq 'start') {
    $c = $tm.GetCurrentAccessPointConfiguration()
    $c.Ssid = $env:OLDSTAR_HS_SSID
    $c.Passphrase = $env:OLDSTAR_HS_PASS
    if ($env:OLDSTAR_HS_24 -eq '1') { try { $c.Band = 'TwoPointFourGigahertz' } catch {} }
    AwaitAct ($tm.ConfigureAccessPointAsync($c))
    if ($tm.TetheringOperationalState -ne 'On') {
      $r = AwaitOp ($tm.StartTetheringAsync()) $rt
      'RESULT ' + $r.Status + ' ' + $r.AdditionalErrorMessage
    }
  } elseif ($env:OLDSTAR_HS_ACTION -eq 'stop') {
    if ($tm.TetheringOperationalState -ne 'Off') {
      $r = AwaitOp ($tm.StopTetheringAsync()) $rt
      'RESULT ' + $r.Status + ' ' + $r.AdditionalErrorMessage
    }
  }
  'STATE ' + $tm.TetheringOperationalState + ' ' + $tm.ClientCount
} catch {
  'ERR ' + $_.Exception.Message
}
"#;

    fn run(action: &str, cfg: Option<&HotspotConfig>) -> Result<String, String> {
        let utf16: Vec<u8> = SCRIPT
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &super::base64(&utf16),
        ])
        .env("OLDSTAR_HS_ACTION", action)
        .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        if let Some(c) = cfg {
            cmd.env("OLDSTAR_HS_SSID", &c.ssid)
                .env("OLDSTAR_HS_PASS", &c.password)
                .env("OLDSTAR_HS_24", if c.band_24 { "1" } else { "0" });
        }
        let out = cmd
            .output()
            .map_err(|e| format!("PowerShell introuvable : {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        for line in text.lines() {
            if let Some(e) = line.strip_prefix("ERR ") {
                return Err(if e.trim() == "noprofile" {
                    "Windows demande une connexion à partager (Ethernet ou Wi-Fi), même sans Internet".into()
                } else {
                    e.trim().to_string()
                });
            }
            if let Some(r) = line.strip_prefix("RESULT ") {
                let r = r.trim();
                if !r.starts_with("Success") {
                    return Err(explain(r));
                }
            }
        }
        Ok(text)
    }

    fn explain(r: &str) -> String {
        let code = r.split_whitespace().next().unwrap_or("");
        let why = match code {
            "WiFiDeviceOff" => "le Wi-Fi est coupé",
            "MobileBroadbandDeviceOff" | "NetworkLimitedConnectivity" => {
                "connexion à partager absente ou limitée"
            }
            "OperationInProgress" => "une opération est déjà en cours",
            "BluetoothDeviceOff" => "Bluetooth coupé",
            "EntitlementCheckFailure" | "EntitlementCheckTimeout" => {
                "partage refusé par l'opérateur"
            }
            "TechnologyNotAvailable" => "carte Wi-Fi sans mode point d'accès",
            _ => "",
        };
        if why.is_empty() {
            r.to_string()
        } else {
            format!("{why} ({code})")
        }
    }

    pub fn start(cfg: &HotspotConfig) -> Result<(), String> {
        run("start", Some(cfg)).map(|_| ())
    }

    pub fn stop() -> Result<(), String> {
        run("stop", None).map(|_| ())
    }

    pub fn query() -> Result<(State, String, Option<u32>), String> {
        let text = run("state", None)?;
        let line = text
            .lines()
            .find_map(|l| l.strip_prefix("STATE "))
            .ok_or("réponse de Windows illisible")?;
        let mut w = line.split_whitespace();
        let state = match w.next() {
            Some("On") => State::On,
            Some("Off") => State::Off,
            Some("InTransition") => State::Starting,
            _ => State::Unknown,
        };
        let clients = w.next().and_then(|n| n.parse().ok());
        let ip = if state == State::On {
            super::find_ip(|ip| ip.octets()[..3] == [192, 168, 137]).unwrap_or_default()
        } else {
            String::new()
        };
        Ok((state, ip, clients))
    }
}

// ---------------------------------------------------------------- Linux

#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    use super::{State, NM_NAME};
    use crate::config::HotspotConfig;
    use std::process::Command;

    fn nmcli(args: &[&str]) -> Result<String, String> {
        let out = Command::new("nmcli")
            .args(args)
            .output()
            .map_err(|e| format!("nmcli introuvable (NetworkManager requis) : {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).to_string())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() {
                format!("nmcli : code {}", out.status)
            } else {
                err
            })
        }
    }

    pub fn start(cfg: &HotspotConfig) -> Result<(), String> {
        let mut args = vec![
            "device",
            "wifi",
            "hotspot",
            "con-name",
            NM_NAME,
            "ssid",
            cfg.ssid.as_str(),
            "password",
            cfg.password.as_str(),
        ];
        if cfg.band_24 {
            args.extend(["band", "bg"]);
        }
        if !cfg.interface.trim().is_empty() {
            args.extend(["ifname", cfg.interface.trim()]);
        }
        nmcli(&args).map(|_| ())
    }

    pub fn stop() -> Result<(), String> {
        nmcli(&["connection", "down", NM_NAME]).map(|_| ())
    }

    pub fn query() -> Result<(State, String, Option<u32>), String> {
        let active = nmcli(&["-t", "-f", "NAME", "connection", "show", "--active"])?;
        if !active.lines().any(|l| l == NM_NAME) {
            return Ok((State::Off, String::new(), None));
        }
        let ip = nmcli(&["-g", "IP4.ADDRESS", "connection", "show", NM_NAME])
            .ok()
            .and_then(|t| {
                t.lines()
                    .next()
                    .map(|l| l.split('/').next().unwrap_or("").trim().to_string())
            })
            .unwrap_or_default();
        Ok((State::On, ip, None))
    }
}

// ---------------------------------------------------------------- macOS (pas d'API)

#[cfg(target_os = "macos")]
mod sys {
    use super::State;
    use crate::config::HotspotConfig;

    const NO: &str = "macOS ne permet pas de créer un point d'accès depuis une appli : Réglages > Partage > Partage Internet";

    pub fn start(_: &HotspotConfig) -> Result<(), String> {
        Err(NO.into())
    }

    pub fn stop() -> Result<(), String> {
        Err(NO.into())
    }

    pub fn query() -> Result<(State, String, Option<u32>), String> {
        Err(NO.into())
    }
}

/// Première adresse IPv4 de ce PC qui convient.
#[allow(dead_code)]
fn find_ip(f: impl Fn(&std::net::Ipv4Addr) -> bool) -> Option<String> {
    crate::server::addresses()
        .into_iter()
        .map(|(_, ip)| ip)
        .find(|ip| f(ip))
        .map(|ip| ip.to_string())
}

/// Base64 standard (pour -EncodedCommand de PowerShell).
#[allow(dead_code)]
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn qr_wifi_echappe() {
        assert_eq!(
            wifi_qr_text("Old;Star", "a:b\\c"),
            r"WIFI:T:WPA;S:Old\;Star;P:a\:b\\c;;"
        );
    }

    #[test]
    fn validation() {
        assert!(validate("OldStar", "12345678").is_ok());
        assert_eq!(validate("", "12345678"), Err("ssid"));
        assert_eq!(validate("OldStar", "1234567"), Err("password"));
    }
}
