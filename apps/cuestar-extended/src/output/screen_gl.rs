//! Moteur graphique macOS (Intel et Apple Silicon) et Linux : OpenGL 3.2 (profil « core »).
//! Décodage GPU : VideoToolbox sur macOS, VAAPI ou NVDEC sous Linux. Voir `screen`.
//!
//! Écrit et compilé sous Windows mais pas encore essayé sur une vraie machine macOS/Linux :
//! points à vérifier en premier — image à l'endroit, synchro de l'écran, décodage GPU actif.

use super::monitor::MonitorFeed;
use super::mpv::{self, Handle, Mpv, RenderApi, RenderParam};
use super::ndi::NdiOut;
use super::screen::{on_update, Backend, DeckRc, Params, Screen, Shared, THUMB_W};
use glutin::config::{ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentContext, NotCurrentGlContext,
    PossiblyCurrentContext, Version,
};
use glutin::display::{Display, DisplayApiPreference, GlDisplay};
#[cfg(not(target_os = "macos"))]
use glutin::surface::SwapInterval;
use glutin::surface::{GlSurface, Surface, SurfaceAttributesBuilder, WindowSurface};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::num::NonZeroU32;
use std::sync::Arc;
use winit::window::Window;

/// Ce qui est créé dans le fil principal (fenêtre) puis confié au fil d'affichage.
struct GlParts {
    display: Display,
    context: NotCurrentContext,
    /// Surface de la fenêtre. Absente sur macOS : elle reste sur le fil principal (voir `open`).
    surface: Option<Surface<WindowSurface>>,
    /// Display X11 ou Wayland (décodage VAAPI sous Linux).
    native: Option<(c_int, isize)>,
    /// macOS : sous-couche de la vue qui affiche les images (0 : ancien chemin, voir `open`)
    /// et facteur d'échelle de l'écran.
    #[cfg(target_os = "macos")]
    layer: (usize, f64, f64),
}
// Les objets OpenGL ne sont utilisés que par le fil d'affichage une fois confiés.
unsafe impl Send for GlParts {}

/// Ouvre l'affichage OpenGL dans `window`.
pub fn open(
    window: &Window,
    size: (u32, u32),
    refresh_hz: f64,
    decks: Vec<Mpv>,
) -> Result<Screen, String> {
    let raw_display = window.display_handle().map_err(|e| e.to_string())?.as_raw();
    let raw_window = window.window_handle().map_err(|e| e.to_string())?.as_raw();
    #[cfg(target_os = "macos")]
    let pref = DisplayApiPreference::Cgl;
    #[cfg(not(target_os = "macos"))]
    let pref = DisplayApiPreference::Egl;
    let display =
        unsafe { Display::new(raw_display, pref) }.map_err(|e| format!("OpenGL : {e}"))?;
    let template = ConfigTemplateBuilder::new()
        .compatible_with_native_window(raw_window)
        .build();
    let config = unsafe { display.find_configs(template) }
        .map_err(|e| format!("OpenGL : {e}"))?
        .reduce(|a, b| {
            if b.num_samples() < a.num_samples() {
                b
            } else {
                a
            }
        })
        .ok_or("OpenGL : aucune configuration")?;
    let attrs = ContextAttributesBuilder::new()
        .with_profile(GlProfile::Core)
        .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 2))))
        .build(Some(raw_window));
    let context =
        unsafe { display.create_context(&config, &attrs) }.map_err(|e| format!("OpenGL : {e}"))?;
    let (w, h) = (
        NonZeroU32::new(size.0.max(1)).unwrap(),
        NonZeroU32::new(size.1.max(1)).unwrap(),
    );
    let sattrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(raw_window, w, h);
    let surface = unsafe { display.create_window_surface(&config, &sattrs) }
        .map_err(|e| format!("OpenGL : {e}"))?;
    // macOS : glutin confie au fil principal, en attendant sa réponse, tout ce qui touche à la
    // vue (attache du contexte, mise à jour, destruction de la surface). Fait depuis le fil
    // d'affichage pendant que le fil principal attend la fin de son démarrage ou de son arrêt,
    // tout se bloquait : écrans noirs, CueStar figé, arrêt forcé obligatoire.
    //
    // Le contexte n'est attaché à aucune vue ; l'image est composée dans des
    // IOSurface et affichée par une sous-couche de la vue (voir `mac_layer`). Le fil
    // d'affichage active seulement le contexte.
    #[cfg(target_os = "macos")]
    let (context, layer): (NotCurrentContext, (usize, f64, f64)) = {
        use raw_window_handle::RawWindowHandle;
        drop(surface);
        let RawWindowHandle::AppKit(h) = raw_window else {
            return Err("OpenGL : fenêtre AppKit attendue".into());
        };
        let scale = window.scale_factor();
        let layer = unsafe { super::mac_layer::attach(h.ns_view.as_ptr(), size, scale) }
            .map_err(|e| format!("OpenGL : {e}"))?;
        (context, (layer as usize, scale, refresh_hz))
    };
    #[cfg(target_os = "macos")]
    let surface = None;
    #[cfg(not(target_os = "macos"))]
    let surface = Some(surface);
    let native = match raw_display {
        RawDisplayHandle::Xlib(x) => x
            .display
            .map(|d| (mpv::RENDER_PARAM_X11_DISPLAY, d.as_ptr() as isize)),
        RawDisplayHandle::Wayland(wl) => {
            Some((mpv::RENDER_PARAM_WL_DISPLAY, wl.display.as_ptr() as isize))
        }
        _ => None,
    };
    let parts = GlParts {
        display,
        context,
        surface,
        native,
        #[cfg(target_os = "macos")]
        layer,
    };
    Screen::start(size, refresh_hz, decks, move |shared, links| {
        let parts = parts;
        unsafe { setup(shared, parts, links) }
    })
}

/// macOS : le contexte OpenGL (NSOpenGLContext) piloté sans passer par le fil principal.
#[cfg(target_os = "macos")]
mod mac {
    use glutin::context::{AsRawContext, RawContext};
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }
    extern "C" {
        static _dispatch_main_q: u8;
        fn dispatch_async_f(
            queue: *const c_void,
            context: *mut c_void,
            work: extern "C" fn(*mut c_void),
        );
    }

    /// Message Objective-C sans argument.
    unsafe fn send(obj: *const c_void, sel: &CStr) -> *mut c_void {
        let f: unsafe extern "C" fn(*const c_void, *const c_void) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(obj, sel_registerName(sel.as_ptr())) }
    }

    /// NSOpenGLContext du contexte glutin.
    pub fn ns(ctx: &impl AsRawContext) -> Result<*const c_void, String> {
        match ctx.raw_context() {
            RawContext::Cgl(p) if !p.is_null() => Ok(p),
            _ => Err("OpenGL : contexte CGL introuvable".into()),
        }
    }

    /// Contexte CGL (pour lier une IOSurface à une texture).
    pub unsafe fn cgl(ns: *const c_void) -> *mut c_void {
        unsafe { send(ns, c"CGLContextObj") }
    }

    /// Active le contexte sur le fil appelant (sa vue est déjà attachée par le fil principal).
    pub unsafe fn make_current(ns: *const c_void) {
        unsafe { send(ns, c"makeCurrentContext") };
    }

    /// Affiche l'image dessinée.
    pub unsafe fn flush(ns: *const c_void) {
        unsafe { send(ns, c"flushBuffer") };
    }

    /// Le contexte suit la nouvelle taille de la vue : demandé au fil principal, sans l'attendre.
    pub unsafe fn update_later(ns: *const c_void) {
        extern "C" fn work(p: *mut c_void) {
            unsafe {
                send(p, c"update");
                send(p, c"release");
            }
        }
        unsafe {
            send(ns, c"retain");
            dispatch_async_f(
                &_dispatch_main_q as *const u8 as *const c_void,
                ns as *mut c_void,
                work,
            );
        }
    }
}

unsafe extern "C" fn get_proc_address(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let display = unsafe { &*(ctx as *const Display) };
    display.get_proc_address(unsafe { CStr::from_ptr(name) }) as *mut c_void
}

#[repr(C)]
struct OpenGlInitParams {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

const VERT: &str = "#version 150 core
out vec2 uv;
// -1 quand on dessine dans une IOSurface (macOS) : sa première ligne est en haut, celle d'une
// image OpenGL est en bas. 1 partout ailleurs.
uniform float vflip;
void main() {
    vec2 t = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    vec2 pos = t * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    gl_Position = vec4(pos.x, pos.y * vflip, 0.0, 1.0);
    uv = t;
}
";

const FRAG: &str = "#version 150 core
in vec2 uv;
out vec4 color;
uniform sampler2D tex0;
uniform sampler2D tex1;
uniform sampler2D tex2;
uniform vec4 h0;
uniform vec4 h1;
uniform vec4 h2;
uniform vec4 misc;
uniform vec4 wx[13];
uniform vec4 fx;
uniform vec4 fxc;
uniform vec4 ov;
";

const FRAG_MAIN: &str = "
// Vignette du retour image (wx[5].z = 1) : quatre lectures réparties sur la place d'un point,
// pour une image réduite nette plutôt que crénelée. L'image de la sortie lit une seule fois.
vec3 samp(sampler2D t, vec2 uv, vec2 dx, vec2 dy) {
    if (wx[5].z < 0.5) return texture(t, clamp(uv, 0.0, 1.0)).rgb;
    dx *= 0.25; dy *= 0.25;
    return 0.25 * (texture(t, clamp(uv + dx + dy, 0.0, 1.0)).rgb + texture(t, clamp(uv - dx + dy, 0.0, 1.0)).rgb
                 + texture(t, clamp(uv + dx - dy, 0.0, 1.0)).rgb + texture(t, clamp(uv - dx - dy, 0.0, 1.0)).rgb);
}
void main() {
    vec2 p = uv;
    float w = h2.x * p.x + h2.y * p.y + h2.z;
    vec2 t = winv(p, vec2(h0.x * p.x + h0.y * p.y + h0.z, h1.x * p.x + h1.y * p.y + h1.z) / w);
    float cov = wcover(p, t, w);
    bool in1 = fx.w > 0.5;
    float pr = in1 ? misc.x : 1.0 - misc.x;
    vec4 q = tcoords(t, pr);
    vec2 u0 = in1 ? q.xy : q.zw;
    vec2 u1 = in1 ? q.zw : q.xy;
    vec2 dx0 = dFdx(u0), dy0 = dFdy(u0), dx1 = dFdx(u1), dy1 = dFdy(u1);
    vec3 c0 = samp(tex0, u0, dx0, dy0) * misc.z;
    vec3 c1 = samp(tex1, u1, dx1, dy1) * misc.w;
    vec3 mixed = in1 ? tcombine(t, pr, q, c0, c1) : tcombine(t, pr, q, c1, c0);
    vec3 col = cov > 0.0 ? mixed * misc.y * cov : vec3(0.0, 0.0, 0.0);
    if (ov.x > 0.5 && cov > 0.0) {
        vec4 o = texture(tex2, clamp(t, 0.0, 1.0));
        col = col * (1.0 - o.a) + o.rgb * cov;
    }
    vec4 gd = wguides(p, t, cov);
    color = vec4(mix(col, gd.rgb, gd.a), 1.0);
}
";

unsafe fn shader(kind: u32, src: &str) -> Result<u32, String> {
    unsafe {
        let s = gl::CreateShader(kind);
        let c = CString::new(src).unwrap();
        gl::ShaderSource(s, 1, &c.as_ptr(), std::ptr::null());
        gl::CompileShader(s);
        let mut ok = 0;
        gl::GetShaderiv(s, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = vec![0u8; 2048];
            let mut n = 0;
            gl::GetShaderInfoLog(s, buf.len() as i32, &mut n, buf.as_mut_ptr() as *mut c_char);
            return Err(format!(
                "shader OpenGL : {}",
                String::from_utf8_lossy(&buf[..n.max(0) as usize])
            ));
        }
        Ok(s)
    }
}

/// Texture RGBA et son framebuffer.
struct Fb {
    tex: u32,
    fbo: u32,
}

unsafe fn framebuffer(w: u32, h: u32) -> Fb {
    unsafe {
        let mut tex = 0;
        gl::GenTextures(1, &mut tex);
        gl::BindTexture(gl::TEXTURE_2D, tex);
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::RGBA8 as i32,
            w as i32,
            h as i32,
            0,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            std::ptr::null(),
        );
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        let mut fbo = 0;
        gl::GenFramebuffers(1, &mut fbo);
        gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
        gl::FramebufferTexture2D(
            gl::FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::TEXTURE_2D,
            tex,
            0,
        );
        gl::ClearColor(0.0, 0.0, 0.0, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        Fb { tex, fbo }
    }
}

unsafe fn free_fb(f: &Fb) {
    unsafe {
        gl::DeleteFramebuffers(1, &f.fbo);
        gl::DeleteTextures(1, &f.tex);
    }
}

struct Gl {
    gpu: String,
    /// Gardé en boîte : mpv s'en sert pour trouver les fonctions OpenGL.
    _display: Box<Display>,
    context: PossiblyCurrentContext,
    surface: Option<Surface<WindowSurface>>,
    size: (u32, u32),
    targets: Vec<Fb>,
    program: u32,
    vao: u32,
    loc: [i32; 12],
    /// Couche d'habillage (texture, posée ou non).
    overlay: u32,
    thumb: (Fb, u32, u32),
    /// Lectures de vignettes en cours : (tampon, attente GPU).
    pbos: Vec<(u32, Option<gl::types::GLsync>)>,
    slot: usize,
    /// Image pleine taille de la sortie NDI (None : pas de sortie NDI).
    ndi: Option<Grab>,
    /// macOS : affichage par couche et IOSurface (None : ancien chemin, voir `open`).
    #[cfg(target_os = "macos")]
    layer: Option<super::mac_layer::LayerOut>,
}

/// Composition mise de côté pour être lue par le processeur : image et lectures en cours
/// (tampon, attente GPU).
struct Grab {
    fb: Fb,
    w: u32,
    h: u32,
    pbos: Vec<(u32, Option<gl::types::GLsync>)>,
    slot: usize,
}

impl Grab {
    unsafe fn new(w: u32, h: u32) -> Self {
        unsafe {
            let mut pbos = Vec::new();
            for _ in 0..3 {
                let mut b = 0;
                gl::GenBuffers(1, &mut b);
                gl::BindBuffer(gl::PIXEL_PACK_BUFFER, b);
                gl::BufferData(
                    gl::PIXEL_PACK_BUFFER,
                    (w as usize * h as usize * 4) as isize,
                    std::ptr::null(),
                    gl::STREAM_READ,
                );
                pbos.push((b, None));
            }
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            Self {
                fb: framebuffer(w, h),
                w,
                h,
                pbos,
                slot: 0,
            }
        }
    }

    unsafe fn free(&mut self) {
        unsafe {
            free_fb(&self.fb);
            for (b, s) in self.pbos.drain(..) {
                if let Some(s) = s {
                    gl::DeleteSync(s);
                }
                gl::DeleteBuffers(1, &b);
            }
        }
    }
}

unsafe fn setup(
    shared: &Arc<Shared>,
    parts: GlParts,
    links: &[(Handle, RenderApi)],
) -> Result<(Gl, Vec<DeckRc>), String> {
    unsafe {
        let GlParts {
            display,
            context,
            surface,
            native,
            #[cfg(target_os = "macos")]
            layer,
        } = parts;
        // macOS : contexte déjà prêt (voir `open`) ; ce fil l'active.
        #[cfg(target_os = "macos")]
        let ns_context = mac::ns(&context)?;
        #[cfg(target_os = "macos")]
        let context = {
            mac::make_current(ns_context);
            context.treat_as_possibly_current()
        };
        #[cfg(not(target_os = "macos"))]
        let context = {
            let surface = surface.as_ref().ok_or("OpenGL : surface absente")?;
            let context = context
                .make_current(surface)
                .map_err(|e| format!("OpenGL : {e}"))?;
            // Synchro de l'écran : une image par rafraîchissement au plus.
            let _ = surface
                .set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::new(1).unwrap()));
            context
        };
        let display = Box::new(display);
        gl::load_with(|s| {
            let c = CString::new(s).unwrap();
            display.get_proc_address(&c) as *const c_void
        });
        let gpu = {
            let p = gl::GetString(gl::RENDERER);
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p as *const c_char)
                    .to_string_lossy()
                    .into_owned()
            }
        };

        let api_type = CString::new("opengl").unwrap();
        let mut decks: Vec<DeckRc> = Vec::new();
        for (handle, api) in links {
            let mut init = OpenGlInitParams {
                get_proc_address,
                get_proc_address_ctx: &*display as *const Display as *mut c_void,
            };
            let mut adv: c_int = 1;
            let mut params = vec![
                RenderParam {
                    kind: mpv::RENDER_PARAM_API_TYPE,
                    data: api_type.as_ptr() as *mut c_void,
                },
                RenderParam {
                    kind: mpv::RENDER_PARAM_OPENGL_INIT_PARAMS,
                    data: &mut init as *mut OpenGlInitParams as *mut c_void,
                },
                RenderParam {
                    kind: mpv::RENDER_PARAM_ADVANCED_CONTROL,
                    data: &mut adv as *mut c_int as *mut c_void,
                },
            ];
            if let Some((kind, ptr)) = native {
                params.push(RenderParam {
                    kind,
                    data: ptr as *mut c_void,
                });
            }
            params.push(RenderParam::END);
            let mut rc: Handle = std::ptr::null_mut();
            let r = (api.create)(&mut rc, *handle, params.as_mut_ptr());
            if r < 0 || rc.is_null() {
                for d in &decks {
                    (d.api.free)(d.rc);
                }
                return Err(format!(
                    "API de rendu OpenGL de mpv indisponible (code {r})"
                ));
            }
            (api.set_update_callback)(rc, Some(on_update), Arc::as_ptr(shared) as *mut c_void);
            decks.push(DeckRc::new(rc, *handle, *api));
        }

        let vs = shader(gl::VERTEX_SHADER, VERT)?;
        let fs = shader(
            gl::FRAGMENT_SHADER,
            &format!(
                "{FRAG}{}{}{FRAG_MAIN}",
                super::warp::glsl_core(),
                super::warp::glsl_transitions()
            ),
        )?;
        let program = gl::CreateProgram();
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);
        gl::BindFragDataLocation(program, 0, c"color".as_ptr());
        gl::LinkProgram(program);
        gl::DeleteShader(vs);
        gl::DeleteShader(fs);
        let mut ok = 0;
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut ok);
        if ok == 0 {
            return Err("programme OpenGL : édition de liens impossible".into());
        }
        let loc = [
            "tex0", "tex1", "h0", "h1", "h2", "misc", "wx", "fx", "fxc", "vflip", "tex2", "ov",
        ]
        .map(|n| {
            let c = CString::new(n).unwrap();
            gl::GetUniformLocation(program, c.as_ptr())
        });
        let mut vao = 0;
        gl::GenVertexArrays(1, &mut vao);
        let size = shared.st.lock().map(|s| s.size).unwrap_or((1, 1));
        #[cfg(target_os = "macos")]
        let layer = if layer.0 != 0 {
            let out = super::mac_layer::LayerOut::new(
                layer.0 as *mut c_void,
                mac::cgl(ns_context),
                size,
                layer.1,
                layer.2,
            )
            .map_err(|e| format!("OpenGL : {e}"))?;
            star_core::log::write(&format!(
                "Affichage macOS : {} et IOSurface ({} × {}) · {} · {}",
                if out.is_metal() {
                    "Metal"
                } else {
                    "couche (CALayer)"
                },
                size.0,
                size.1,
                if out.has_vsync() {
                    "calé sur l'écran (CVDisplayLink)"
                } else {
                    "grille régulière"
                },
                if super::mac_layer::tagged() {
                    "espace colorimétrique de l'écran"
                } else {
                    "sans espace colorimétrique"
                }
            ));
            Some(out)
        } else {
            star_core::log::write("Affichage macOS : sans couche");
            None
        };
        let mut g = Gl {
            gpu,
            _display: display,
            context,
            surface,
            size,
            targets: Vec::new(),
            program,
            vao,
            loc,
            thumb: (Fb { tex: 0, fbo: 0 }, 0, 0),
            pbos: Vec::new(),
            slot: 0,
            ndi: None,
            overlay: 0,
            #[cfg(target_os = "macos")]
            layer,
        };
        g.make_targets(decks.len());
        Ok((g, decks))
    }
}

impl Gl {
    unsafe fn make_targets(&mut self, n: usize) {
        unsafe {
            for t in self.targets.drain(..) {
                free_fb(&t);
            }
            for _ in 0..n {
                self.targets.push(framebuffer(self.size.0, self.size.1));
            }
            if self.thumb.0.fbo != 0 {
                free_fb(&self.thumb.0);
            }
            let tw = THUMB_W.min(self.size.0).max(2);
            let th =
                ((self.size.1 as u64 * tw as u64 / self.size.0.max(1) as u64) as u32).max(2) & !1;
            self.thumb = (framebuffer(tw, th), tw, th);
            for (b, s) in self.pbos.drain(..) {
                if let Some(s) = s {
                    gl::DeleteSync(s);
                }
                gl::DeleteBuffers(1, &b);
            }
            for _ in 0..3 {
                let mut b = 0;
                gl::GenBuffers(1, &mut b);
                gl::BindBuffer(gl::PIXEL_PACK_BUFFER, b);
                gl::BufferData(
                    gl::PIXEL_PACK_BUFFER,
                    (tw * th * 4) as isize,
                    std::ptr::null(),
                    gl::STREAM_READ,
                );
                self.pbos.push((b, None));
            }
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            self.slot = 0;
        }
    }

    unsafe fn draw(&self, fbo: u32, w: u32, h: u32, p: &Params) {
        unsafe { self.draw_in(fbo, (0, 0, w, h), p) }
    }

    /// Composition dans le rectangle (x, y, largeur, hauteur) de l'image `fbo`.
    unsafe fn draw_in(&self, fbo: u32, rect: (u32, u32, u32, u32), p: &Params) {
        unsafe { self.draw_in_flip(fbo, rect, p, false) }
    }

    /// Comme `draw_in`, avec l'image retournée verticalement (IOSurface, macOS).
    unsafe fn draw_in_flip(&self, fbo: u32, rect: (u32, u32, u32, u32), p: &Params, flip: bool) {
        let (x, y, w, h) = rect;
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl::Viewport(x as i32, y as i32, w as i32, h as i32);
            gl::Disable(gl::BLEND);
            gl::Disable(gl::SCISSOR_TEST);
            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
            gl::UseProgram(self.program);
            gl::BindVertexArray(self.vao);
            for (i, t) in self.targets.iter().enumerate().take(2) {
                gl::ActiveTexture(gl::TEXTURE0 + i as u32);
                gl::BindTexture(gl::TEXTURE_2D, t.tex);
                gl::Uniform1i(self.loc[i], i as i32);
            }
            for r in 0..3 {
                gl::Uniform4fv(self.loc[2 + r], 1, p.h[r].as_ptr());
            }
            gl::Uniform4fv(self.loc[5], 1, p.misc.as_ptr());
            gl::Uniform4fv(self.loc[6], 13, p.wx.as_ptr() as *const f32);
            gl::Uniform4fv(self.loc[7], 1, p.fx.as_ptr());
            gl::Uniform4fv(self.loc[8], 1, p.fxc.as_ptr());
            gl::Uniform1f(self.loc[9], if flip { -1.0 } else { 1.0 });
            // Couche d'habillage : texture 2.
            gl::ActiveTexture(gl::TEXTURE0 + 2);
            gl::BindTexture(gl::TEXTURE_2D, self.overlay);
            gl::Uniform1i(self.loc[10], 2);
            gl::Uniform4fv(self.loc[11], 1, p.ov.as_ptr());
            gl::DrawArrays(gl::TRIANGLES, 0, 3);
            gl::BindVertexArray(0);
            gl::ActiveTexture(gl::TEXTURE0);
        }
    }
}

impl Backend for Gl {
    fn gpu(&self) -> String {
        self.gpu.clone()
    }

    fn resize(&mut self, size: (u32, u32)) -> Result<(), String> {
        let (Some(w), Some(h)) = (NonZeroU32::new(size.0), NonZeroU32::new(size.1)) else {
            return Ok(());
        };
        match &self.surface {
            Some(s) => s.resize(&self.context, w, h),
            #[cfg(target_os = "macos")]
            None => {
                if let Some(l) = &mut self.layer {
                    unsafe { l.resize(size)? };
                } else if let Ok(ns) = mac::ns(&self.context) {
                    unsafe { mac::update_later(ns) };
                }
            }
            #[cfg(not(target_os = "macos"))]
            None => {}
        }
        self.size = size;
        let n = self.targets.len();
        unsafe { self.make_targets(n) };
        Ok(())
    }

    fn set_overlay(&mut self, img: Option<&super::screen::OverlayImage>) {
        unsafe {
            if self.overlay != 0 {
                gl::DeleteTextures(1, &self.overlay);
                self.overlay = 0;
            }
            let Some(img) = img.filter(|i| i.w > 0 && i.h > 0 && i.bgra.len() >= (i.w * i.h * 4) as usize) else {
                return;
            };
            gl::GenTextures(1, &mut self.overlay);
            gl::ActiveTexture(gl::TEXTURE0 + 2);
            gl::BindTexture(gl::TEXTURE_2D, self.overlay);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 4);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                img.w as i32,
                img.h as i32,
                0,
                gl::BGRA,
                gl::UNSIGNED_BYTE,
                img.bgra.as_ptr() as *const c_void,
            );
            gl::ActiveTexture(gl::TEXTURE0);
        }
    }

    fn draw_deck(&mut self, i: usize, d: &DeckRc) {
        let mut fbo = OpenGlFbo {
            fbo: self.targets[i].fbo as c_int,
            w: self.size.0 as c_int,
            h: self.size.1 as c_int,
            internal_format: 0,
        };
        let mut flip: c_int = 0;
        let mut block: c_int = 0;
        let mut rp = [
            RenderParam {
                kind: mpv::RENDER_PARAM_OPENGL_FBO,
                data: &mut fbo as *mut OpenGlFbo as *mut c_void,
            },
            RenderParam {
                kind: mpv::RENDER_PARAM_FLIP_Y,
                data: &mut flip as *mut c_int as *mut c_void,
            },
            RenderParam {
                kind: mpv::RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: &mut block as *mut c_int as *mut c_void,
            },
            RenderParam::END,
        ];
        unsafe { (d.api.render)(d.rc, rp.as_mut_ptr()) };
    }

    #[cfg(target_os = "macos")]
    fn skip_repeats(&self) -> bool {
        self.layer.is_some()
    }

    #[cfg(target_os = "macos")]
    fn skip_deck(&mut self, _i: usize, d: &DeckRc) {
        let mut skip: c_int = 1;
        let mut block: c_int = 0;
        let mut rp = [
            RenderParam {
                kind: mpv::RENDER_PARAM_SKIP_RENDERING,
                data: &mut skip as *mut c_int as *mut c_void,
            },
            RenderParam {
                kind: mpv::RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: &mut block as *mut c_int as *mut c_void,
            },
            RenderParam::END,
        ];
        unsafe { (d.api.render)(d.rc, rp.as_mut_ptr()) };
    }

    #[cfg(target_os = "macos")]
    fn wait_vsync(&mut self) {
        if let Some(l) = &mut self.layer {
            l.wait_tick();
        }
    }

    fn compose(&mut self, p: &Params) {
        #[cfg(target_os = "macos")]
        if let Some(l) = &self.layer {
            // Dans l'IOSurface en cours, retournée (voir `VERT`).
            unsafe { self.draw_in_flip(l.fbo(), (0, 0, self.size.0, self.size.1), p, true) };
            return;
        }
        unsafe { self.draw(0, self.size.0, self.size.1, p) };
    }

    fn compose_thumb(&mut self, p: &Params) -> bool {
        unsafe {
            let slot = self.slot;
            if self.pbos[slot].1.is_some() {
                // Lecture précédente pas encore terminée : on saute cette vignette.
                return false;
            }
            let (fbo, w, h) = (self.thumb.0.fbo, self.thumb.1, self.thumb.2);
            self.draw(fbo, w, h, p);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, fbo);
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, self.pbos[slot].0);
            gl::ReadPixels(
                0,
                0,
                w as i32,
                h as i32,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                std::ptr::null_mut(),
            );
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, 0);
            self.pbos[slot].1 = Some(gl::FenceSync(gl::SYNC_GPU_COMMANDS_COMPLETE, 0));
            // Commandes envoyées à la carte tout de suite : au repos (rien à afficher), la
            // vignette n'attend pas le prochain affichage pour être lue.
            gl::Flush();
            self.slot = (slot + 1) % self.pbos.len();
            true
        }
    }

    fn present(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(l) = &mut self.layer {
            unsafe { l.present() };
            return;
        }
        match &self.surface {
            Some(s) => {
                let _ = s.swap_buffers(&self.context);
            }
            #[cfg(target_os = "macos")]
            None => {
                if let Ok(ns) = mac::ns(&self.context) {
                    unsafe { mac::flush(ns) };
                }
            }
            #[cfg(not(target_os = "macos"))]
            None => {}
        }
    }

    fn thumbs_pending(&self) -> bool {
        self.pbos.iter().any(|p| p.1.is_some())
    }

    fn set_ndi_size(&mut self, size: Option<(u32, u32)>) -> Result<(), String> {
        if size == self.ndi.as_ref().map(|g| (g.w, g.h)) {
            return Ok(());
        }
        if let Some(mut g) = self.ndi.take() {
            unsafe { g.free() };
        }
        if let Some((w, h)) = size {
            self.ndi = Some(unsafe { Grab::new(w, h) });
        }
        Ok(())
    }

    fn compose_ndi(&mut self, p: &Params, rect: (u32, u32, u32, u32)) -> bool {
        let Some(g) = &self.ndi else { return true };
        let slot = g.slot;
        if g.pbos[slot].1.is_some() {
            return false;
        }
        let (fbo, w, h, pbo) = (g.fb.fbo, g.w, g.h, g.pbos[slot].0);
        let sync = unsafe {
            // Bandes noires autour de l'image quand ses proportions diffèrent de celles de la sortie.
            if rect != (0, 0, w, h) {
                gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
                gl::Disable(gl::SCISSOR_TEST);
                gl::ClearColor(0.0, 0.0, 0.0, 1.0);
                gl::Clear(gl::COLOR_BUFFER_BIT);
            }
            self.draw_in(fbo, rect, p);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, fbo);
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, pbo);
            gl::ReadPixels(
                0,
                0,
                w as i32,
                h as i32,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                std::ptr::null_mut(),
            );
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, 0);
            let sync = gl::FenceSync(gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
            // Au repos, l'image NDI d'une seconde part sans attendre le prochain affichage.
            gl::Flush();
            sync
        };
        if let Some(g) = &mut self.ndi {
            g.pbos[slot].1 = Some(sync);
            g.slot = (slot + 1) % g.pbos.len();
        }
        true
    }

    fn ndi_pending(&self) -> bool {
        self.ndi
            .as_ref()
            .is_some_and(|g| g.pbos.iter().any(|p| p.1.is_some()))
    }

    fn read_ndi(&mut self, out: &NdiOut) {
        let Some(g) = &mut self.ndi else { return };
        let (w, h) = (g.w as usize, g.h as usize);
        let n = g.pbos.len();
        for i in 0..n {
            let k = (g.slot + i) % n;
            let Some(sync) = g.pbos[k].1 else { continue };
            unsafe {
                let r = gl::ClientWaitSync(sync, 0, 0);
                if r != gl::ALREADY_SIGNALED && r != gl::CONDITION_SATISFIED {
                    continue;
                }
                gl::DeleteSync(sync);
                g.pbos[k].1 = None;
                gl::BindBuffer(gl::PIXEL_PACK_BUFFER, g.pbos[k].0);
                let p = gl::MapBufferRange(
                    gl::PIXEL_PACK_BUFFER,
                    0,
                    (w * h * 4) as isize,
                    gl::MAP_READ_BIT,
                ) as *const u8;
                if !p.is_null() {
                    // OpenGL lit de bas en haut : la copie remet l'image à l'endroit.
                    out.send(
                        w,
                        h,
                        w * 4,
                        false,
                        true,
                        std::slice::from_raw_parts(p, w * h * 4),
                    );
                    gl::UnmapBuffer(gl::PIXEL_PACK_BUFFER);
                }
                gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            }
        }
    }

    fn read_thumbs(&mut self, feed: &mut MonitorFeed) {
        let (w, h) = (self.thumb.1 as usize, self.thumb.2 as usize);
        let n = self.pbos.len();
        for i in 0..n {
            let k = (self.slot + i) % n;
            let Some(sync) = self.pbos[k].1 else { continue };
            unsafe {
                let r = gl::ClientWaitSync(sync, 0, 0);
                if r != gl::ALREADY_SIGNALED && r != gl::CONDITION_SATISFIED {
                    continue;
                }
                gl::DeleteSync(sync);
                self.pbos[k].1 = None;
                gl::BindBuffer(gl::PIXEL_PACK_BUFFER, self.pbos[k].0);
                let p = gl::MapBufferRange(
                    gl::PIXEL_PACK_BUFFER,
                    0,
                    (w * h * 4) as isize,
                    gl::MAP_READ_BIT,
                ) as *const u8;
                if !p.is_null() {
                    // Simple copie mémoire ici ; retournement (OpenGL lit de bas en haut) dans le fil d'envoi.
                    let data = std::slice::from_raw_parts(p, w * h * 4).to_vec();
                    gl::UnmapBuffer(gl::PIXEL_PACK_BUFFER);
                    feed.send_raw(w, h, w * 4, false, true, data);
                }
                gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            }
        }
    }
}

impl Drop for Gl {
    fn drop(&mut self) {
        // Les images de la couche se libèrent tant que le contexte est encore courant.
        #[cfg(target_os = "macos")]
        drop(self.layer.take());
        unsafe {
            for t in &self.targets {
                free_fb(t);
            }
            free_fb(&self.thumb.0);
            if let Some(mut g) = self.ndi.take() {
                g.free();
            }
            for (b, s) in &self.pbos {
                if let Some(s) = s {
                    gl::DeleteSync(*s);
                }
                gl::DeleteBuffers(1, b);
            }
            gl::DeleteVertexArrays(1, &self.vao);
            gl::DeleteProgram(self.program);
        }
    }
}
