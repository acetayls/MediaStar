//! PowerPoint par COM (Windows). Les animations et les transitions sont celles de PowerPoint :
//! « diapo suivante » joue l'étape d'animation suivante avant de changer de diapo.

use super::com::{init_thread, to_i32, to_string, Disp};
use super::{Cmd, Place, Shared, State};
use crossbeam_channel::{Receiver, RecvTimeoutError};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::WindowsAndMessaging::{
    SetForegroundWindow, SetWindowPos, HWND_TOPMOST, SWP_SHOWWINDOW,
};

const PROGID: &str = "PowerPoint.Application";
/// ppShowTypeSpeaker : plein écran, piloté par l'intervenant.
const SHOW_SPEAKER: i32 = 1;

pub fn spawn(rx: Receiver<Cmd>, state: Shared, rect: Place) {
    std::thread::Builder::new()
        .name("powerpoint".into())
        .spawn(move || run(rx, state, rect))
        .expect("fil PowerPoint");
}

fn run(rx: Receiver<Cmd>, state: Shared, place: Place) {
    init_thread();
    let mut app: Option<Disp> = None;
    // Dernière présentation ouverte par pptStar : « Lancer » la rouvre si PowerPoint n'en a plus.
    let mut last_open: Option<String> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(cmd) => {
                let rect = place.lock().ok().and_then(|g| *g);
                if let Cmd::Open(p) = &cmd {
                    last_open = Some(p.clone());
                }
                let r = connect(&mut app).and_then(|a| apply(a, &cmd, rect, last_open.as_deref()));
                if let Err(e) = r {
                    // Connexion perdue (PowerPoint fermé) : on se reconnectera à la commande suivante.
                    app = None;
                    set_error(&state, e);
                } else {
                    set_error(&state, String::new());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        poll(&mut app, &state);
    }
}

fn set_error(state: &Shared, e: String) {
    if let Ok(mut s) = state.lock() {
        s.error = e;
    }
}

fn connect(app: &mut Option<Disp>) -> Result<&Disp, String> {
    if app.is_none() {
        let a = Disp::attach_or_create(PROGID)?;
        // Sans fenêtre visible, Open ne montre rien et le diaporama ne part pas.
        let _ = a.put("Visible", -1i32);
        *app = Some(a);
    }
    Ok(app.as_ref().expect("connecté"))
}

fn apply(app: &Disp, cmd: &Cmd, rect: Option<(i32, i32, i32, i32)>, last_open: Option<&str>) -> Result<(), String> {
    match cmd {
        Cmd::Open(path) => {
            // FileName, ReadOnly, Untitled, WithWindow
            app.get_obj("Presentations")?.call(
                "Open",
                &[
                    VARIANT::from(path.as_str()),
                    VARIANT::from(0i32),
                    VARIANT::from(0i32),
                    VARIANT::from(-1i32),
                ],
            )?;
        }
        Cmd::Start(from) => start(app, *from, rect, last_open)?,
        Cmd::Stop => {
            if let Some(w) = show_window(app) {
                w.get_obj("View")?.call("Exit", &[])?;
            }
        }
        Cmd::Next | Cmd::Prev | Cmd::First | Cmd::Last | Cmd::Goto(_) => {
            let w = show_window(app).ok_or("aucun diaporama en cours")?;
            let v = w.get_obj("View")?;
            match cmd {
                Cmd::Next => v.call("Next", &[])?,
                Cmd::Prev => v.call("Previous", &[])?,
                Cmd::First => v.call("First", &[])?,
                Cmd::Last => v.call("Last", &[])?,
                Cmd::Goto(n) => v.call("GotoSlide", &[VARIANT::from((*n).max(1))])?,
                _ => unreachable!(),
            };
        }
    }
    Ok(())
}

fn start(app: &Disp, from: Option<i32>, rect: Option<(i32, i32, i32, i32)>, last_open: Option<&str>) -> Result<(), String> {
    // Aucune présentation ouverte (PowerPoint vient d'être lancé, ou tout a été fermé) : on
    // rouvre la dernière, comme sur Mac.
    let none = app.get_obj("Presentations").and_then(|p| to_i32(&p.get("Count")?)).unwrap_or(0) < 1;
    if none {
        let Some(path) = last_open else {
            return Err("aucune présentation ouverte : choisissez-en une (Ouvrir une présentation)".into());
        };
        app.get_obj("Presentations")?.call(
            "Open",
            &[VARIANT::from(path), VARIANT::from(0i32), VARIANT::from(0i32), VARIANT::from(-1i32)],
        )?;
    }
    let pres = app.get_obj("ActivePresentation").map_err(|_| "aucune présentation ouverte".to_string())?;
    if show_window(app).is_none() {
        let settings = pres.get_obj("SlideShowSettings")?;
        settings.put("ShowType", SHOW_SPEAKER)?;
        settings.call("Run", &[])?;
    }
    let w = show_window(app).ok_or("le diaporama n'a pas démarré")?;
    if let Some(n) = from {
        w.get_obj("View")?.call("GotoSlide", &[VARIANT::from(n.max(1))])?;
    }
    if let Some((x, y, cx, cy)) = rect {
        place(&w, x, y, cx, cy);
    }
    Ok(())
}

/// Place la fenêtre du diaporama sur l'écran choisi (écran virtuel compris). Échec sans gravité :
/// PowerPoint garde alors l'écran qu'il a choisi.
fn place(w: &Disp, x: i32, y: i32, cx: i32, cy: i32) {
    let Ok(h) = w.get("HWND").and_then(|v| to_i32(&v)) else {
        return;
    };
    unsafe {
        let hwnd = HWND(h as isize as *mut _);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, cx, cy, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
    }
    let _ = RECT::default();
}

/// Première fenêtre de diaporama en cours.
fn show_window(app: &Disp) -> Option<Disp> {
    let wins = app.get_obj("SlideShowWindows").ok()?;
    if to_i32(&wins.get("Count").ok()?).ok()? < 1 {
        return None;
    }
    wins.call_obj("Item", &[VARIANT::from(1i32)]).ok()
}

fn poll(app: &mut Option<Disp>, state: &Shared) {
    let mut s = State::default();
    // PowerPoint déjà lancé par l'utilisateur : on s'y connecte sans le lancer nous-mêmes, pour
    // que « PowerPoint répond » s'affiche avant toute commande (comme sur Mac).
    if app.is_none() {
        *app = Disp::attach(PROGID).ok();
    }
    if let Some(a) = app.as_ref() {
        match read(a) {
            Ok(r) => {
                s = r;
                s.connected = true;
            }
            // PowerPoint fermé : on oublie la connexion.
            Err(_) => *app = None,
        }
    }
    if let Ok(mut g) = state.lock() {
        s.error = std::mem::take(&mut g.error);
        *g = s;
    }
}

fn read(app: &Disp) -> Result<State, String> {
    let mut s = State::default();
    // Une propriété lue sur une application fermée échoue : c'est le signe de la déconnexion.
    let n = to_i32(&app.get_obj("Presentations")?.get("Count")?)?;
    if n > 0 {
        if let Ok(p) = app.get_obj("ActivePresentation") {
            s.total = p.get_obj("Slides").and_then(|x| to_i32(&x.get("Count")?)).unwrap_or(0);
            s.file = p.get("FullName").and_then(|v| to_string(&v)).unwrap_or_default();
        }
    }
    if let Some(w) = show_window(app) {
        s.running = true;
        s.slide = w
            .get_obj("View")
            .and_then(|v| to_i32(&v.get("CurrentShowPosition")?))
            .unwrap_or(0);
    }
    Ok(s)
}

/// État de PowerPoint s'il est déjà lancé, sans le lancer (commande `--check`).
pub fn probe() -> Result<State, String> {
    init_thread();
    let a = Disp::attach(PROGID)?;
    let mut s = read(&a)?;
    s.connected = true;
    Ok(s)
}
