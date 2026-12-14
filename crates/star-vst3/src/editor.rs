//! Boucle de fenêtres de l'hôte : reçoit les commandes de l'appli et affiche les fenêtres
//! d'édition des plugins (une fenêtre système par plugin ouvert).

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use vst3::Steinberg::{kResultTrue, IPlugFrame, IPlugView, IPlugViewTrait, ViewRect};
use vst3::{ComPtr, ComWrapper};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

use crate::com::{FrameShared, PlugFrame};
use crate::host::HostState;
use crate::protocol::{FromHost, ToHost};

pub enum UserEvent {
    Cmd(ToHost),
    Quit,
}

struct Editor {
    window: Window,
    view: ComPtr<IPlugView>,
    _frame: ComWrapper<PlugFrame>,
    frame_shared: Arc<FrameShared>,
    resizable: bool,
    #[cfg(all(unix, not(target_os = "macos")))]
    run_loop: Arc<crate::com::linux::RunLoopShared>,
}

impl Editor {
    fn close(self) {
        unsafe {
            self.view.removed();
            self.view.setFrame(std::ptr::null_mut());
        }
    }
}

struct App {
    state: HostState,
    editors: HashMap<usize, Editor>,
    windows: HashMap<WindowId, usize>,
}

#[cfg(windows)]
const PLATFORM: &std::ffi::CStr = c"HWND";
#[cfg(target_os = "macos")]
const PLATFORM: &std::ffi::CStr = c"NSView";
#[cfg(all(unix, not(target_os = "macos")))]
const PLATFORM: &std::ffi::CStr = c"X11EmbedWindowID";

/// Taille en unités de la fenêtre : pixels sous Windows et Linux, points sous macOS (règle VST3).
fn size_of(w: i32, h: i32) -> winit::dpi::Size {
    let (w, h) = (w.max(50) as u32, h.max(30) as u32);
    if cfg!(target_os = "macos") {
        winit::dpi::LogicalSize::new(w, h).into()
    } else {
        winit::dpi::PhysicalSize::new(w, h).into()
    }
}

fn native_handle(window: &Window) -> Option<*mut c_void> {
    let h = window.window_handle().ok()?.as_raw();
    match h {
        #[cfg(windows)]
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut c_void),
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(h) => Some(h.ns_view.as_ptr()),
        #[cfg(all(unix, not(target_os = "macos")))]
        RawWindowHandle::Xlib(h) => Some(h.window as usize as *mut c_void),
        #[cfg(all(unix, not(target_os = "macos")))]
        RawWindowHandle::Xcb(h) => Some(h.window.get() as usize as *mut c_void),
        _ => None,
    }
}

impl App {
    fn open_editor(
        &mut self,
        el: &ActiveEventLoop,
        slot: usize,
        title: String,
    ) -> Result<(), String> {
        if let Some(e) = self.editors.get(&slot) {
            e.window.focus_window();
            return Ok(());
        }
        let inst = self.state.instances.get(&slot).ok_or("slot vide")?;
        crate::crash::step(&format!("ouverture de la fenêtre de « {} »", inst.name));
        let view = inst
            .create_view()
            .ok_or("ce plugin n'a pas de fenêtre d'édition")?;
        unsafe {
            if view.isPlatformTypeSupported(PLATFORM.as_ptr()) != kResultTrue {
                return Err("fenêtre d'édition non prévue pour ce système".into());
            }
            let mut rect = std::mem::zeroed::<ViewRect>();
            view.getSize(&mut rect);
            let resizable = view.canResize() == kResultTrue;
            let attrs = Window::default_attributes()
                .with_title(title)
                .with_inner_size(size_of(rect.right - rect.left, rect.bottom - rect.top))
                .with_resizable(resizable);
            let window = el.create_window(attrs).map_err(|e| e.to_string())?;
            let parent = native_handle(&window).ok_or("fenêtre système introuvable")?;
            let frame_shared = Arc::new(FrameShared::default());
            #[cfg(all(unix, not(target_os = "macos")))]
            let run_loop = Arc::new(crate::com::linux::RunLoopShared::default());
            let frame = ComWrapper::new(PlugFrame {
                shared: frame_shared.clone(),
                #[cfg(all(unix, not(target_os = "macos")))]
                run_loop: run_loop.clone(),
            });
            let fp = frame.to_com_ptr::<IPlugFrame>().ok_or("cadre")?;
            view.setFrame(fp.as_ptr());
            if view.attached(parent, PLATFORM.as_ptr()) != vst3::Steinberg::kResultOk {
                view.setFrame(std::ptr::null_mut());
                return Err("le plugin refuse d'ouvrir sa fenêtre".into());
            }
            crate::crash::step("");
            // Fenêtre neuve au premier plan.
            window.focus_window();
            self.windows.insert(window.id(), slot);
            self.editors.insert(
                slot,
                Editor {
                    window,
                    view,
                    _frame: frame,
                    frame_shared,
                    resizable,
                    #[cfg(all(unix, not(target_os = "macos")))]
                    run_loop,
                },
            );
        }
        Ok(())
    }

    fn close_editor(&mut self, slot: usize, notify: bool) {
        if let Some(e) = self.editors.remove(&slot) {
            self.windows.remove(&e.window.id());
            e.close();
            self.state.flush_state(slot);
            if notify {
                self.state
                    .out
                    .send(&FromHost::EditorClosed { slot, error: None });
            }
        }
    }

    fn command(&mut self, el: &ActiveEventLoop, cmd: ToHost) {
        match cmd {
            ToHost::Load {
                slot,
                plugin,
                state,
            } => {
                self.close_editor(slot, true);
                self.state.load(slot, plugin, state);
            }
            ToHost::OpenEditor { slot, title } => {
                if let Err(e) = self.open_editor(el, slot, title) {
                    self.state.out.send(&FromHost::EditorClosed {
                        slot,
                        error: Some(e),
                    });
                }
                crate::crash::step("");
            }
            ToHost::CloseEditor { slot } => self.close_editor(slot, true),
            ToHost::Bypass { slot, bypass } => self.state.set_bypass(slot, bypass),
            ToHost::Quit => self.quit(el),
        }
    }

    fn quit(&mut self, el: &ActiveEventLoop) {
        let slots: Vec<usize> = self.editors.keys().copied().collect();
        for s in slots {
            self.close_editor(s, false);
        }
        self.state.shutdown();
        el.exit();
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, _el: &ActiveEventLoop) {}

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Cmd(cmd) => self.command(el, cmd),
            UserEvent::Quit => self.quit(el),
        }
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(&slot) = self.windows.get(&id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                crate::crash::step("fermeture d'une fenêtre de plugin");
                self.close_editor(slot, true);
                crate::crash::step("");
            }
            WindowEvent::Resized(size) => {
                let Some(e) = self.editors.get(&slot) else {
                    return;
                };
                if !e.resizable {
                    return;
                }
                let (w, h) = if cfg!(target_os = "macos") {
                    let l = size.to_logical::<i32>(e.window.scale_factor());
                    (l.width, l.height)
                } else {
                    (size.width as i32, size.height as i32)
                };
                let mut rect = ViewRect {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                unsafe {
                    if e.view.checkSizeConstraint(&mut rect) == kResultTrue
                        && (rect.right - rect.left != w || rect.bottom - rect.top != h)
                    {
                        let _ = e.window.request_inner_size(size_of(
                            rect.right - rect.left,
                            rect.bottom - rect.top,
                        ));
                    }
                    e.view.onSize(&mut rect);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        for e in self.editors.values() {
            // Le plugin a demandé une autre taille.
            let req = e.frame_shared.resize.lock().ok().and_then(|mut g| g.take());
            if let Some((w, h)) = req {
                let _ = e.window.request_inner_size(size_of(w, h));
                let mut rect = ViewRect {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                unsafe { e.view.onSize(&mut rect) };
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            e.run_loop.pump();
        }
        self.state.tick();
        el.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(15),
        ));
    }
}

/// Lance la boucle de fenêtres (thread principal) jusqu'à `Quit`.
pub fn run(state: HostState, start: impl FnOnce(EventLoopProxy<UserEvent>)) {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Les plugins Linux s'insèrent dans une fenêtre X11 (XWayland sous Wayland).
        use winit::platform::x11::EventLoopBuilderExtX11;
        builder.with_x11();
    }
    #[cfg(target_os = "macos")]
    {
        // Pas d'icône dans le Dock pour l'hôte : seules ses fenêtres apparaissent.
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder.with_activation_policy(ActivationPolicy::Accessory);
    }
    let mut app = App {
        state,
        editors: HashMap::new(),
        windows: HashMap::new(),
    };
    match builder.build() {
        Ok(event_loop) => {
            start(event_loop.create_proxy());
            if let Err(e) = event_loop.run_app(&mut app) {
                eprintln!("boucle de fenêtres : {e}");
            }
        }
        Err(e) => {
            // Pas d'affichage (serveur sans écran) : le son et les commandes marchent quand même.
            app.state.out.send(&FromHost::Log {
                message: format!("fenêtres d'édition indisponibles : {e}"),
            });
            headless(app.state, start);
        }
    }
}

/// Sans affichage : les commandes sont lues en direct, sans fenêtres.
fn headless(mut state: HostState, start: impl FnOnce(EventLoopProxy<UserEvent>)) {
    let _ = start;
    let stdin = std::io::stdin();
    let (tx, rx) = std::sync::mpsc::channel::<ToHost>();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(cmd) = serde_json::from_str::<ToHost>(&line) {
                if tx.send(cmd).is_err() {
                    break;
                }
            }
        }
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(15)) {
            Ok(ToHost::Load {
                slot,
                plugin,
                state: s,
            }) => state.load(slot, plugin, s),
            Ok(ToHost::OpenEditor { slot, .. }) => state.out.send(&FromHost::EditorClosed {
                slot,
                error: Some("pas d'affichage".into()),
            }),
            Ok(ToHost::CloseEditor { .. }) => {}
            Ok(ToHost::Bypass { slot, bypass }) => state.set_bypass(slot, bypass),
            Ok(ToHost::Quit) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
        state.tick();
    }
    state.shutdown();
}
