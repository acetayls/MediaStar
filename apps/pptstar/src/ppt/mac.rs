//! PowerPoint pour Mac par AppleScript (`osascript`). PAS ENCORE ESSAYÉ sur un Mac : les noms de
//! commandes viennent du dictionnaire AppleScript de PowerPoint et doivent être vérifiés. macOS
//! demande d'autoriser pptStar dans Réglages Système > Confidentialité > Automatisation.

use super::{Cmd, Place, Shared, State};
use crossbeam_channel::{Receiver, RecvTimeoutError};
use std::process::Command;
use std::time::Duration;

const APP: &str = "Microsoft PowerPoint";
const VIEW: &str = "slide show view of slide show window 1";

pub fn spawn(rx: Receiver<Cmd>, state: Shared, place: Place) {
    std::thread::Builder::new()
        .name("powerpoint".into())
        .spawn(move || {
            // Dernière présentation ouverte par pptStar : « Lancer » la rouvre si PowerPoint
            // n'en a plus aucune.
            let mut last_open: Option<String> = None;
            loop {
            let mut error = None;
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(cmd) => {
                    if let Cmd::Open(p) = &cmd {
                        last_open = Some(p.clone());
                    }
                    let rect = place.lock().ok().and_then(|g| *g);
                    // Écran choisi autre que le principal : mode présentateur natif de
                    // PowerPoint (contrôle sur l'écran principal, diaporama plein écran,
                    // à sa taille, sur l'autre écran).
                    let presenter = matches!(cmd, Cmd::Start(_)) && rect.map(|(x, y, ..)| (x, y) != (0, 0)).unwrap_or(false);
                    let result = if presenter { start_presenter(last_open.as_deref(), &cmd, rect) } else { script(&for_cmd(&cmd, last_open.as_deref())).map(|_| ()) };
                    match result {
                        Err(e) => error = Some(e),
                        Ok(()) => {
                            if matches!(cmd, Cmd::Start(_)) {
                                front_self();
                            }
                            if matches!(cmd, Cmd::Start(_)) && !presenter {
                                if let Some(r) = rect {
                                    if let Err(e) = move_show(r) {
                                        error = Some(format!("diaporama lancé, mais pas déplacé sur l'écran choisi : {e}"));
                                    }
                                }
                            }
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let mut s = read().unwrap_or_default();
            if let Ok(mut g) = state.lock() {
                s.error = error.unwrap_or_else(|| {
                    // Une erreur reste affichée jusqu'à la commande suivante.
                    std::mem::take(&mut g.error)
                });
                *g = s;
            }
            }
        })
        .expect("fil PowerPoint");
}

/// Texte AppleScript entre guillemets.
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Va à la diapo `n` en avançant ou reculant : `go to slide` échoue (erreur -50) en mode
/// présentateur. S'arrête si la diapo ne change plus (début ou fin atteints).
fn goto_body(n: i32) -> String {
    let n = n.max(1);
    format!(
        "set v to {VIEW}\nset k to 0\nrepeat while (current show position of v) is not {n} and k < 300\nset c to current show position of v\nif c < {n} then\ngo to next slide v\nelse\ngo to previous slide v\nend if\nif (current show position of v) is c then exit repeat\nset k to k + 1\nend repeat"
    )
}

fn for_cmd(c: &Cmd, last_open: Option<&str>) -> String {
    let body = match c {
        Cmd::Open(p) => format!("open POSIX file {}", quote(p)),
        Cmd::Start(from) => {
            let go = from.map(|n| format!("\n{}", goto_body(n))).unwrap_or_default();
            let none = match last_open {
                Some(p) => format!("open POSIX file {}\ndelay 1.5", quote(p)),
                None => "error \"aucune présentation ouverte : choisissez-en une (Ouvrir une présentation)\"".to_string(),
            };
            format!("if (count of presentations) is 0 then\n{none}\nend if\nrun slide show (slide show settings of active presentation){go}")
        }
        Cmd::Stop => format!("exit slide show ({VIEW})"),
        Cmd::Next => format!("go to next slide ({VIEW})"),
        Cmd::Prev => format!("go to previous slide ({VIEW})"),
        Cmd::First => format!("go to first slide ({VIEW})"),
        Cmd::Last => format!("go to last slide ({VIEW})"),
        Cmd::Goto(n) => goto_body(*n),
    };
    format!("tell application {} \n{body}\nend tell", quote(APP))
}

/// Ramène la fenêtre de pptStar au premier plan (PowerPoint prend la main au lancement).
fn front_self() {
    let _ = script(&format!(
        "tell application \"System Events\" to set frontmost of (first process whose unix id is {}) to true",
        std::process::id()
    ));
}

/// Lance le diaporama par le menu « Diaporama > Mode Présentateur » (le script `run slide show`
/// échoue en mode présentateur : erreur -32192). Rouvre la dernière présentation si besoin.
fn start_presenter(last_open: Option<&str>, cmd: &Cmd, rect: Option<(i32, i32, i32, i32)>) -> Result<(), String> {
    let open = match last_open {
        Some(p) => format!("open POSIX file {}\ndelay 1.5", quote(p)),
        None => "error \"aucune présentation ouverte : choisissez-en une (Ouvrir une présentation)\"".to_string(),
    };
    script(&format!(
        "tell application {app}\nif (count of presentations) is 0 then\n{open}\nend if\nactivate\nend tell",
        app = quote(APP)
    ))?;
    // Depuis une diapo donnée : on y va une fois le diaporama lancé.
    let from = if let Cmd::Start(Some(n)) = cmd { Some(*n) } else { None };
    std::thread::sleep(Duration::from_millis(300));
    // Menus en français puis en anglais.
    let click = |menu: &str, item: &str| {
        script(&format!(
            r#"tell application "System Events" to tell process "Microsoft PowerPoint" to click menu item {i} of menu 1 of menu bar item {m} of menu bar 1"#,
            i = quote(item),
            m = quote(menu)
        ))
    };
    click("Diaporama", "Mode Présentateur")
        .or_else(|_| click("Slide Show", "Presenter View"))
        .map_err(|_| "menu « Diaporama > Mode Présentateur » introuvable (autoriser l'Accessibilité au Terminal ?)".to_string())?;
    // PowerPoint choisit lui-même l'écran du diaporama : on le pose sur l'écran choisi.
    if let Some((x, y, ..)) = rect {
        move_show_window(x, y)?;
    }
    if let Some(n) = from {
        script(&format!("tell application {} \n{}\nend tell", quote(APP), goto_body(n)))?;
    }
    Ok(())
}

/// Pose la fenêtre du diaporama (celle dont le nom contient « Diaporama » ou « Slide Show », pas
/// la fenêtre du présentateur) à l'angle `(x, y)` d'un écran. Elle a déjà la taille de son écran.
fn move_show_window(x: i32, y: i32) -> Result<(), String> {
    script(&format!(
        r#"tell application "System Events" to tell process {app}
set ok to false
repeat 30 times
try
set sw to first window whose (name contains "Diaporama PowerPoint") or (name contains "PowerPoint Slide Show")
set p to position of sw
if (item 1 of p) is {x} and (item 2 of p) is {y} then
set ok to true
exit repeat
end if
set position of sw to {{{x}, {y}}}
delay 0.3
set p to position of sw
if (item 1 of p) is {x} and (item 2 of p) is {y} then
set ok to true
exit repeat
end if
end try
delay 0.3
end repeat
if ok is false then error "fenêtre du diaporama introuvable ou non déplaçable"
end tell"#,
        app = quote(APP)
    ))
    .map(|_| ())
}

/// Pose la fenêtre du diaporama sur l'écran choisi (coordonnées du bureau, en points).
/// PowerPoint refuse de la déplacer par son propre dictionnaire : on passe par System Events
/// (autorisation Accessibilité du Terminal ou de pptStar). Le diaporama met un instant à
/// s'ouvrir : on réessaie jusqu'à ce que la fenêtre soit à sa place.
fn move_show((x, y, w, h): (i32, i32, i32, i32)) -> Result<(), String> {
    // Le diaporama met l'écran virtuel en recopie : on le rétablit en écran étendu d'abord.
    std::thread::sleep(Duration::from_millis(1200));
    crate::virtual_display::re_extend()?;
    script(&format!(
        r#"tell application "System Events" to tell process {app}
set ok to false
repeat 20 times
try
set sw to window 1
set position of sw to {{{x}, {y}}}
set p to position of sw
if (item 1 of p) is {x} and (item 2 of p) is {y} then
set ok to true
exit repeat
end if
end try
delay 0.25
end repeat
if ok is false then error "fenêtre du diaporama introuvable (autoriser l'Accessibilité : Réglages Système > Confidentialité et sécurité)"
try
set size of sw to {{{w}, {h}}}
end try
try
set value of attribute "AXSize" of sw to {{{w}, {h}}}
end try
end tell"#,
        app = quote(APP)
    ))
    .map(|_| ())
}

fn script(src: &str) -> Result<String, String> {
    let out = Command::new("osascript")
        .arg("-e")
        .arg(src)
        .output()
        .map_err(|e| format!("osascript : {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        // -1728 : l'objet visé n'existe pas (pas de présentation, ou pas de diaporama en cours).
        if e.contains("(-1728)") {
            Err("rien à piloter : ouvrez une présentation, puis lancez le diaporama".into())
        } else {
            Err(e)
        }
    }
}

/// « courant|diapo|total|fichier » ; PowerPoint non lancé : tout à zéro (sans le lancer).
fn read() -> Result<State, String> {
    let src = format!(
        r#"if application {app} is running then
tell application {app}
if (count of presentations) is 0 then return "1|0|0|0|"
set p to active presentation
set r to 0
set s to 0
if (count of slide show windows) > 0 then
set r to 1
set s to current show position of {VIEW}
end if
return "1|" & r & "|" & s & "|" & (count of slides of p) & "|" & (full name of p)
end tell
else
return "0|0|0|0|"
end if"#,
        app = quote(APP)
    );
    let out = script(&src)?;
    let mut f = out.splitn(5, '|');
    let n = |x: Option<&str>| x.and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(0);
    Ok(State {
        connected: n(f.next()) == 1,
        running: n(f.next()) == 1,
        slide: n(f.next()),
        total: n(f.next()),
        file: f.next().unwrap_or("").to_string(),
        error: String::new(),
    })
}

/// État de PowerPoint s'il est déjà lancé, sans le lancer (commande `--check`).
pub fn probe() -> Result<State, String> {
    let s = read()?;
    if s.connected {
        Ok(s)
    } else {
        Err("PowerPoint n'est pas lancé".into())
    }
}

/// Position des fenêtres de PowerPoint (nom, x, y), pour les remettre en place après
/// l'ouverture de l'écran virtuel.
pub fn snapshot_windows() -> Vec<(String, i32, i32)> {
    let src = r#"tell application "System Events"
if not (exists process "Microsoft PowerPoint") then return ""
tell process "Microsoft PowerPoint"
set out to ""
repeat with w in windows
set p to position of w
set out to out & (name of w) & "|" & (item 1 of p) & "|" & (item 2 of p) & linefeed
end repeat
return out
end tell
end tell"#;
    script(src)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut f = l.rsplitn(3, '|');
            let y = f.next()?.trim().parse().ok()?;
            let x = f.next()?.trim().parse().ok()?;
            Some((f.next()?.to_string(), x, y))
        })
        .collect()
}

pub fn restore_windows(snap: &[(String, i32, i32)]) {
    for (name, x, y) in snap {
        let _ = script(&format!(
            r#"tell application "System Events" to tell process "Microsoft PowerPoint"
try
set position of (first window whose name is {n}) to {{{x}, {y}}}
end try
end tell"#,
            n = quote(name)
        ));
    }
}
