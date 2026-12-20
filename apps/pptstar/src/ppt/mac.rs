//! PowerPoint pour Mac par AppleScript (`osascript`). PAS ENCORE ESSAYÉ sur un Mac : les noms de
//! commandes viennent du dictionnaire AppleScript de PowerPoint et doivent être vérifiés. macOS
//! demande d'autoriser pptStar dans Réglages Système > Confidentialité > Automatisation.

use super::{Cmd, Shared, State};
use crossbeam_channel::{Receiver, RecvTimeoutError};
use std::process::Command;
use std::time::Duration;

const APP: &str = "Microsoft PowerPoint";
const VIEW: &str = "slide show view of slide show window 1";

pub fn spawn(rx: Receiver<Cmd>, state: Shared, _rect: Option<(i32, i32, i32, i32)>) {
    std::thread::Builder::new()
        .name("powerpoint".into())
        .spawn(move || loop {
            let mut error = None;
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(cmd) => {
                    if let Err(e) = script(&for_cmd(&cmd)) {
                        error = Some(e);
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
        })
        .expect("fil PowerPoint");
}

/// Texte AppleScript entre guillemets.
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn for_cmd(c: &Cmd) -> String {
    let body = match c {
        Cmd::Open(p) => format!("open POSIX file {}", quote(p)),
        Cmd::Start(from) => {
            let go = from
                .map(|n| format!("\ngo to slide ({VIEW}) number {}", n.max(1)))
                .unwrap_or_default();
            format!("run slide show (slide show settings of active presentation){go}")
        }
        Cmd::Stop => format!("exit slide show ({VIEW})"),
        Cmd::Next => format!("go to next slide ({VIEW})"),
        Cmd::Prev => format!("go to previous slide ({VIEW})"),
        Cmd::First => format!("go to first slide ({VIEW})"),
        Cmd::Last => format!("go to last slide ({VIEW})"),
        Cmd::Goto(n) => format!("go to slide ({VIEW}) number {}", (*n).max(1)),
    };
    format!("tell application {} \n{body}\nend tell", quote(APP))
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
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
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
