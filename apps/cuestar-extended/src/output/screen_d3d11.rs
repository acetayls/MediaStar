//! Moteur graphique Windows : Direct3D 11, chaîne d'affichage « flip » (sans copie, faible
//! latence), décodage GPU d3d11va sans copie. Voir `screen` pour l'ensemble.

use super::monitor::MonitorFeed;
use super::mpv::{self, Handle, Mpv, RenderApi, RenderParam};
use super::ndi::NdiOut;
use super::screen::{on_update, Backend, DeckRc, Params, Screen, Shared, THUMB_W};
use std::ffi::{c_int, c_void, CString};
use std::sync::Arc;
use windows::core::{Interface, PCSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Threading::WaitForSingleObjectEx;

/// Réglages de chaîne d'affichage essayés dans l'ordre : effet, nombre d'images, objet d'attente.
const SWAP_CHOICES: [(DXGI_SWAP_EFFECT, u32, bool); 4] = [
    (DXGI_SWAP_EFFECT_FLIP_DISCARD, 2, true),
    (DXGI_SWAP_EFFECT_FLIP_DISCARD, 2, false),
    (DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, 2, false),
    (DXGI_SWAP_EFFECT_DISCARD, 1, false),
];
const SWAP_NAMES: [&str; 4] = ["flip, latence réglée", "flip", "flip séquentiel", "copie"];

/// Ouvre l'affichage Direct3D 11 dans la fenêtre `hwnd`, sur la carte reliée à l'écran `hmonitor`.
pub fn open(
    hwnd: isize,
    hmonitor: isize,
    size: (u32, u32),
    refresh_hz: f64,
    decks: Vec<Mpv>,
) -> Result<Screen, String> {
    let (hw, hm) = (
        super::screen::SendPtr(hwnd),
        super::screen::SendPtr(hmonitor),
    );
    Screen::start(size, refresh_hz, decks, move |shared, links| {
        let (hw, hm) = (hw, hm);
        unsafe { setup(shared, hw.0, hm.0, links) }
    })
}

/// Source HLSL : en-tête, calcul commun du mapping (`warp::hlsl_core`), puis les shaders.
fn shader_src() -> String {
    format!(
        "{SHADER_HEAD}{}{}{SHADER}",
        super::warp::hlsl_core(),
        super::warp::hlsl_transitions()
    )
}

const SHADER_HEAD: &str = r#"
Texture2D tex0 : register(t0);
Texture2D tex1 : register(t1);
Texture2D tex2 : register(t2);
SamplerState smp : register(s0);
cbuffer Params : register(b0) {
    float4 h0;      // homographie écran -> image, ligne 1
    float4 h1;      // ligne 2
    float4 h2;      // ligne 3
    float4 misc;    // x = mélange (0 : lecteur 0), y = niveau, z = lecteur 0 visible, w = lecteur 1 visible
    float4 wx[13];  // grille 3 × 3, bord adouci et repères du réglage (voir warp::params)
    float4 fx;      // transition : forme, sens du mouvement (yz), lecteur qui arrive (w = 1 : lecteur 1)
    float4 fxc;     // couleur traversée
    float4 ov;      // x = 1 : couche d'habillage posée (tex2, alpha prémultiplié)
};
"#;

const SHADER: &str = r#"
struct VsOut { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
VsOut vs(uint id : SV_VertexID) {
    VsOut o;
    float2 t = float2((id << 1) & 2, id & 2);
    o.pos = float4(t * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    o.uv = t;
    return o;
}
// Vignette du retour image (wx[5].z = 1) : quatre lectures réparties sur la place d'un point,
// pour une image réduite nette plutôt que crénelée. L'image de la sortie lit une seule fois.
float3 samp(Texture2D t, float2 uv, float2 dx, float2 dy) {
    if (wx[5].z < 0.5) return t.Sample(smp, clamp(uv, 0.0, 1.0)).rgb;
    dx *= 0.25; dy *= 0.25;
    return 0.25 * (t.Sample(smp, clamp(uv + dx + dy, 0.0, 1.0)).rgb + t.Sample(smp, clamp(uv - dx + dy, 0.0, 1.0)).rgb
                 + t.Sample(smp, clamp(uv + dx - dy, 0.0, 1.0)).rgb + t.Sample(smp, clamp(uv - dx - dy, 0.0, 1.0)).rgb);
}
float4 ps(VsOut i) : SV_Target {
    float2 p = i.uv;
    float w = h2.x * p.x + h2.y * p.y + h2.z;
    float2 t = winv(p, float2(h0.x * p.x + h0.y * p.y + h0.z, h1.x * p.x + h1.y * p.y + h1.z) / w);
    float cov = wcover(p, t, w);
    bool in1 = fx.w > 0.5;
    float pr = in1 ? misc.x : 1.0 - misc.x;
    float4 q = tcoords(t, pr);
    float2 u0 = in1 ? q.xy : q.zw;
    float2 u1 = in1 ? q.zw : q.xy;
    float2 dx0 = ddx(u0), dy0 = ddy(u0), dx1 = ddx(u1), dy1 = ddy(u1);
    float3 c0 = samp(tex0, u0, dx0, dy0) * misc.z;
    float3 c1 = samp(tex1, u1, dx1, dy1) * misc.w;
    float3 mixed = in1 ? tcombine(t, pr, q, c0, c1) : tcombine(t, pr, q, c1, c0);
    float3 col = cov > 0.0 ? mixed * misc.y * cov : float3(0.0, 0.0, 0.0);
    if (ov.x > 0.5 && cov > 0.0) {
        float4 o = tex2.Sample(smp, clamp(t, 0.0, 1.0));
        col = col * (1.0 - o.a) + o.rgb * cov;
    }
    float4 gd = wguides(p, t, cov);
    return float4(lerp(col, gd.rgb, gd.a), 1.0);
}
"#;

unsafe fn compile(entry: &str, target: &str) -> Result<ID3DBlob, String> {
    let e = CString::new(entry).unwrap();
    let t = CString::new(target).unwrap();
    let mut code = None;
    let mut errs: Option<ID3DBlob> = None;
    let src = shader_src();
    let r = unsafe {
        D3DCompile(
            src.as_ptr() as *const c_void,
            src.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(e.as_ptr() as *const u8),
            PCSTR(t.as_ptr() as *const u8),
            0,
            0,
            &mut code,
            Some(&mut errs),
        )
    };
    if let Err(err) = r {
        let msg = errs
            .map(|b| unsafe { String::from_utf8_lossy(blob(&b)).into_owned() })
            .unwrap_or_default();
        return Err(format!("shader {entry} : {err} {msg}"));
    }
    code.ok_or_else(|| "shader vide".into())
}

unsafe fn blob(b: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }
}

fn tex_desc(w: u32, h: u32, usage: D3D11_USAGE, bind: u32, cpu: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: usage,
        BindFlags: bind,
        CPUAccessFlags: cpu,
        MiscFlags: 0,
    }
}

unsafe fn texture(
    dev: &ID3D11Device,
    desc: &D3D11_TEXTURE2D_DESC,
) -> Result<ID3D11Texture2D, String> {
    let mut t = None;
    unsafe { dev.CreateTexture2D(desc, None, Some(&mut t)) }
        .map_err(|e| format!("texture : {e}"))?;
    t.ok_or_else(|| "texture".into())
}

unsafe fn rtv(dev: &ID3D11Device, t: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView, String> {
    let mut v = None;
    unsafe { dev.CreateRenderTargetView(t, None, Some(&mut v)) }
        .map_err(|e| format!("vue de rendu : {e}"))?;
    v.ok_or_else(|| "vue de rendu".into())
}

/// Carte graphique reliée à l'écran de sortie (évite une copie entre deux cartes).
unsafe fn adapter_for(hmonitor: isize) -> Option<IDXGIAdapter1> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut i = 0;
    while let Ok(ad) = unsafe { factory.EnumAdapters1(i) } {
        let mut j = 0;
        while let Ok(out) = unsafe { ad.EnumOutputs(j) } {
            if let Ok(d) = unsafe { out.GetDesc() } {
                if d.Monitor == HMONITOR(hmonitor as *mut c_void) {
                    return Some(ad);
                }
            }
            j += 1;
        }
        i += 1;
    }
    None
}

/// Texture d'un lecteur : mpv dessine dedans, le compositeur la lit.
struct Target {
    tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
}

struct D3d {
    gpu: String,
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    /// Objet d'attente de la chaîne (nul sans lui : l'attente passe par Present).
    waitable: HANDLE,
    /// Écran qui affiche la chaîne : sert à attendre un rafraîchissement sans rien présenter
    /// (images répétées sautées). None : on présente toutes les images, comme avant.
    output: Option<IDXGIOutput>,
    swap_flags: i32,
    size: (u32, u32),
    targets: Vec<Target>,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cb: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    thumb: (ID3D11Texture2D, ID3D11RenderTargetView, u32, u32),
    /// Copies des vignettes en attente de lecture (texture, en attente).
    staging: Vec<(ID3D11Texture2D, bool)>,
    slot: usize,
    /// Image pleine taille de la sortie NDI (None : pas de sortie NDI).
    ndi: Option<Grab>,
    /// Couche d'habillage posée par-dessus l'image (texture gardée en vie par sa vue).
    overlay: Option<ID3D11ShaderResourceView>,
}

/// Composition mise de côté pour être lue par le processeur : cible de rendu et copies en
/// attente de lecture (texture, en attente).
struct Grab {
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    w: u32,
    h: u32,
    staging: Vec<(ID3D11Texture2D, bool)>,
    slot: usize,
}

unsafe fn make_grab(dev: &ID3D11Device, w: u32, h: u32) -> Result<Grab, String> {
    unsafe {
        let tex = texture(
            dev,
            &tex_desc(
                w,
                h,
                D3D11_USAGE_DEFAULT,
                D3D11_BIND_RENDER_TARGET.0 as u32,
                0,
            ),
        )?;
        let rtv = rtv(dev, &tex)?;
        let mut staging = Vec::new();
        for _ in 0..3 {
            staging.push((
                texture(
                    dev,
                    &tex_desc(w, h, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32),
                )?,
                false,
            ));
        }
        Ok(Grab {
            tex,
            rtv,
            w,
            h,
            staging,
            slot: 0,
        })
    }
}

unsafe fn setup(
    shared: &Arc<Shared>,
    hwnd: isize,
    hmonitor: isize,
    links: &[(Handle, RenderApi)],
) -> Result<(D3d, Vec<DeckRc>), String> {
    unsafe {
        let adapter = adapter_for(hmonitor);
        let mut dev: Option<ID3D11Device> = None;
        let mut ctx: Option<ID3D11DeviceContext> = None;
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let r = match &adapter {
            Some(a) => D3D11CreateDevice(
                a,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            ),
            None => D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            ),
        };
        r.map_err(|e| format!("Direct3D 11 : {e}"))?;
        let dev = dev.ok_or("Direct3D 11 : pas de carte")?;
        let ctx = ctx.ok_or("Direct3D 11 : pas de contexte")?;
        let dxgi_adapter = dev
            .cast::<IDXGIDevice>()
            .and_then(|d| d.GetAdapter())
            .map_err(|e| e.to_string())?;
        let gpu = dxgi_adapter
            .GetDesc()
            .map(|d| {
                String::from_utf16_lossy(&d.Description)
                    .trim_end_matches('\0')
                    .to_string()
            })
            .unwrap_or_default();
        let factory: IDXGIFactory2 = dxgi_adapter.GetParent().map_err(|e| e.to_string())?;
        let size = shared.st.lock().map(|s| s.size).unwrap_or((1, 1));
        let hw = HWND(hwnd as *mut c_void);
        // Chaîne d'affichage : « flip » à latence réglée d'abord, puis des réglages plus simples
        // si le pilote ou la fenêtre les refusent (DXGI_ERROR_INVALID_CALL vu sur certains PC).
        let mut errors = Vec::new();
        let mut made = None;
        for (i, (effect, count, waitable)) in SWAP_CHOICES.iter().enumerate() {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: *count,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: *effect,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: if *waitable {
                    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32
                } else {
                    0
                },
            };
            match factory.CreateSwapChainForHwnd(&dev, hw, &desc, None, None) {
                Ok(sw) => {
                    made = Some((sw, i, *waitable));
                    break;
                }
                Err(e) => errors.push(format!("{} : {e}", SWAP_NAMES[i])),
            }
        }
        let Some((swap, choice, waitable_on)) = made else {
            return Err(format!("chaîne d'affichage : {}", errors.join(" ; ")));
        };
        if choice > 0 {
            star_core::log::warn(&format!(
                "Sortie : chaîne d'affichage « {} » (refusé avant : {})",
                SWAP_NAMES[choice],
                errors.join(" ; ")
            ));
        }
        // Alt+Entrée de DXGI désactivé : c'est CueStar qui gère le plein écran.
        let _ = factory.MakeWindowAssociation(hw, DXGI_MWA_NO_ALT_ENTER);
        let waitable = if waitable_on {
            let swap2: IDXGISwapChain2 = swap.cast().map_err(|e| e.to_string())?;
            swap2.SetMaximumFrameLatency(1).map_err(|e| e.to_string())?;
            swap2.GetFrameLatencyWaitableObject()
        } else {
            // Sans objet d'attente : une image d'avance au plus, réglée sur le périphérique.
            if let Ok(d1) = dev.cast::<IDXGIDevice1>() {
                let _ = d1.SetMaximumFrameLatency(1);
            }
            HANDLE::default()
        };
        let output = swap.GetContainingOutput().ok();
        let swap_flags = if waitable_on {
            DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0
        } else {
            0
        };

        // Contextes de rendu mpv sur notre carte.
        let api_type = CString::new("d3d11").unwrap();
        let mut decks = Vec::new();
        for (handle, api) in links {
            let mut dev_ptr: [*mut c_void; 1] = [dev.as_raw()];
            let mut adv: c_int = 1;
            let mut params = [
                RenderParam {
                    kind: mpv::RENDER_PARAM_API_TYPE,
                    data: api_type.as_ptr() as *mut c_void,
                },
                RenderParam {
                    kind: mpv::RENDER_PARAM_D3D11_INIT_PARAMS,
                    data: dev_ptr.as_mut_ptr() as *mut c_void,
                },
                RenderParam {
                    kind: mpv::RENDER_PARAM_ADVANCED_CONTROL,
                    data: &mut adv as *mut c_int as *mut c_void,
                },
                RenderParam::END,
            ];
            let mut rc: Handle = std::ptr::null_mut();
            let r = (api.create)(&mut rc, *handle, params.as_mut_ptr());
            if r < 0 || rc.is_null() {
                for d in &decks {
                    let d: &DeckRc = d;
                    (d.api.free)(d.rc);
                }
                return Err(format!(
                    "API de rendu Direct3D 11 de mpv indisponible (code {r})"
                ));
            }
            (api.set_update_callback)(rc, Some(on_update), Arc::as_ptr(shared) as *mut c_void);
            decks.push(DeckRc::new(rc, *handle, *api));
        }

        let vsb = compile("vs", "vs_4_0")?;
        let psb = compile("ps", "ps_4_0")?;
        let mut vs = None;
        dev.CreateVertexShader(blob(&vsb), None, Some(&mut vs))
            .map_err(|e| e.to_string())?;
        let mut ps = None;
        dev.CreatePixelShader(blob(&psb), None, Some(&mut ps))
            .map_err(|e| e.to_string())?;
        let cbd = D3D11_BUFFER_DESC {
            ByteWidth: std::mem::size_of::<Params>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let mut cb = None;
        dev.CreateBuffer(&cbd, None, Some(&mut cb))
            .map_err(|e| e.to_string())?;
        let sd = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut sampler = None;
        dev.CreateSamplerState(&sd, Some(&mut sampler))
            .map_err(|e| e.to_string())?;
        let thumb = make_thumb(&dev, size)?;
        let mut g = D3d {
            gpu,
            dev,
            ctx,
            swap,
            waitable,
            output,
            swap_flags,
            size,
            targets: Vec::new(),
            vs: vs.ok_or("vs")?,
            ps: ps.ok_or("ps")?,
            cb: cb.ok_or("cb")?,
            sampler: sampler.ok_or("sampler")?,
            thumb,
            staging: Vec::new(),
            slot: 0,
            ndi: None,
            overlay: None,
        };
        g.make_targets(decks.len())?;
        Ok((g, decks))
    }
}

unsafe fn make_thumb(
    dev: &ID3D11Device,
    size: (u32, u32),
) -> Result<(ID3D11Texture2D, ID3D11RenderTargetView, u32, u32), String> {
    let tw = THUMB_W.min(size.0).max(2);
    let th = ((size.1 as u64 * tw as u64 / size.0.max(1) as u64) as u32).max(2) & !1;
    let t = unsafe {
        texture(
            dev,
            &tex_desc(
                tw,
                th,
                D3D11_USAGE_DEFAULT,
                D3D11_BIND_RENDER_TARGET.0 as u32,
                0,
            ),
        )
    }?;
    let v = unsafe { rtv(dev, &t) }?;
    Ok((t, v, tw, th))
}

impl D3d {
    unsafe fn make_targets(&mut self, n: usize) -> Result<(), String> {
        unsafe {
            self.targets.clear();
            for _ in 0..n {
                let tex = texture(
                    &self.dev,
                    &tex_desc(
                        self.size.0,
                        self.size.1,
                        D3D11_USAGE_DEFAULT,
                        (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                        0,
                    ),
                )?;
                // Noir au départ.
                self.ctx
                    .ClearRenderTargetView(&rtv(&self.dev, &tex)?, &[0.0, 0.0, 0.0, 1.0]);
                let mut srv = None;
                self.dev
                    .CreateShaderResourceView(&tex, None, Some(&mut srv))
                    .map_err(|e| format!("vue de texture : {e}"))?;
                self.targets.push(Target {
                    tex,
                    srv: srv.ok_or("vue de texture")?,
                });
            }
            let (tw, th) = (self.thumb.2, self.thumb.3);
            self.staging.clear();
            for _ in 0..3 {
                self.staging.push((
                    texture(
                        &self.dev,
                        &tex_desc(
                            tw,
                            th,
                            D3D11_USAGE_STAGING,
                            0,
                            D3D11_CPU_ACCESS_READ.0 as u32,
                        ),
                    )?,
                    false,
                ));
            }
            self.slot = 0;
            Ok(())
        }
    }

    unsafe fn draw(&self, target: &ID3D11RenderTargetView, w: u32, h: u32, p: &Params) {
        unsafe { self.draw_in(target, (0, 0, w, h), p) }
    }

    /// Composition dans le rectangle (x, y, largeur, hauteur) de la cible.
    unsafe fn draw_in(
        &self,
        target: &ID3D11RenderTargetView,
        rect: (u32, u32, u32, u32),
        p: &Params,
    ) {
        let (x, y, w, h) = rect;
        unsafe {
            let c = &self.ctx;
            // mpv ne rétablit pas l'état de Direct3D : on repose tout.
            c.ClearState();
            c.UpdateSubresource(&self.cb, 0, None, p as *const Params as *const c_void, 0, 0);
            c.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: x as f32,
                TopLeftY: y as f32,
                Width: w as f32,
                Height: h as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            let mut srvs: Vec<Option<ID3D11ShaderResourceView>> =
                self.targets.iter().map(|t| Some(t.srv.clone())).collect();
            srvs.push(self.overlay.clone());
            c.PSSetShaderResources(0, Some(&srvs));
            c.Draw(3, 0);
            c.PSSetShaderResources(0, Some(&[None, None, None]));
            c.OMSetRenderTargets(None, None);
        }
    }
}

impl Backend for D3d {
    fn gpu(&self) -> String {
        self.gpu.clone()
    }

    fn resize(&mut self, size: (u32, u32)) -> Result<(), String> {
        unsafe {
            self.ctx.ClearState();
            self.ctx.Flush();
            self.swap
                .ResizeBuffers(
                    0,
                    size.0,
                    size.1,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(self.swap_flags),
                )
                .map_err(|e| format!("redimensionnement : {e}"))?;
            self.size = size;
            self.thumb = make_thumb(&self.dev, size)?;
            let n = self.targets.len();
            self.make_targets(n)
        }
    }

    fn wait_ready(&mut self) {
        if !self.waitable.is_invalid() {
            unsafe { WaitForSingleObjectEx(self.waitable, 100, true) };
        }
    }

    fn draw_deck(&mut self, i: usize, d: &DeckRc) {
        unsafe {
            // La texture ne doit plus être liée en lecture pendant que mpv dessine dedans.
            self.ctx.PSSetShaderResources(0, Some(&[None, None]));
            let mut fbo: [*mut c_void; 1] = [self.targets[i].tex.as_raw()];
            let mut block: c_int = 0;
            let mut rp = [
                RenderParam {
                    kind: mpv::RENDER_PARAM_D3D11_FBO,
                    data: fbo.as_mut_ptr() as *mut c_void,
                },
                RenderParam {
                    kind: mpv::RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                    data: &mut block as *mut c_int as *mut c_void,
                },
                RenderParam::END,
            ];
            (d.api.render)(d.rc, rp.as_mut_ptr());
        }
    }

    /// Avec le calage sur l'écran (`display-resample`, interpolation), mpv livre une image par
    /// rafraîchissement, même pour une vidéo à 25 i/s : les répétées ne sont ni dessinées, ni
    /// composées, ni présentées. L'écran garde l'image précédente.
    fn skip_repeats(&self) -> bool {
        self.output.is_some()
    }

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

    /// Rien n'est présenté : on attend le rafraîchissement suivant, que mpv compte comme une
    /// présentation (`report_swap`). Si un rafraîchissement est déjà passé pendant le travail, la
    /// boucle est repartie aussitôt après sans en avoir attendu un second.
    fn wait_vsync(&mut self) {
        if let Some(o) = &self.output {
            let r = unsafe { o.WaitForVBlank() };
            if r.is_err() {
                // L'écran ne répond plus (rebranché, carte réinitialisée) : on ne tourne pas à vide.
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
        }
    }

    fn pace_after_present(&self) -> bool {
        self.output.is_some()
    }

    fn set_overlay(&mut self, img: Option<&super::screen::OverlayImage>) {
        self.overlay = None;
        let Some(img) = img.filter(|i| i.w > 0 && i.h > 0 && i.bgra.len() >= (i.w * i.h * 4) as usize) else {
            return;
        };
        unsafe {
            let desc = tex_desc(img.w, img.h, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE.0 as u32, 0);
            let data = D3D11_SUBRESOURCE_DATA {
                pSysMem: img.bgra.as_ptr() as *const c_void,
                SysMemPitch: img.w * 4,
                SysMemSlicePitch: 0,
            };
            let mut tex = None;
            if self.dev.CreateTexture2D(&desc, Some(&data), Some(&mut tex)).is_err() {
                return;
            }
            let Some(tex) = tex else { return };
            let mut srv = None;
            if self.dev.CreateShaderResourceView(&tex, None, Some(&mut srv)).is_ok() {
                self.overlay = srv;
            }
        }
    }

    fn compose(&mut self, p: &Params) {
        unsafe {
            let Ok(back) = self.swap.GetBuffer::<ID3D11Texture2D>(0) else {
                return;
            };
            if let Ok(v) = rtv(&self.dev, &back) {
                self.draw(&v, self.size.0, self.size.1, p);
            }
        }
    }

    fn compose_thumb(&mut self, p: &Params) -> bool {
        unsafe {
            let slot = self.slot;
            // Si la copie précédente de cet emplacement n'est pas encore lue, on saute cette vignette.
            if self.staging[slot].1 {
                return false;
            }
            let (t, v, w, h) = (
                self.thumb.0.clone(),
                self.thumb.1.clone(),
                self.thumb.2,
                self.thumb.3,
            );
            self.draw(&v, w, h, p);
            self.ctx.CopyResource(&self.staging[slot].0, &t);
            self.staging[slot].1 = true;
            self.slot = (slot + 1) % self.staging.len();
            true
        }
    }

    fn present(&mut self) {
        let hr = unsafe { self.swap.Present(1, DXGI_PRESENT(0)) };
        // Périphérique perdu (plantage du pilote, mise à jour, écran rebranché) : l'image resterait
        // figée sans rien dire. La sortie s'arrête sans « Closing » : la régie la relance et alerte.
        if hr == DXGI_ERROR_DEVICE_REMOVED || hr == DXGI_ERROR_DEVICE_RESET {
            let why = unsafe { self.dev.GetDeviceRemovedReason() }
                .err()
                .map(|e| e.message())
                .unwrap_or_default();
            star_core::log::critical(&format!(
                "Sortie : périphérique Direct3D perdu ({hr:?} {why}), arrêt pour relance"
            ));
            std::process::exit(3);
        }
    }

    fn thumbs_pending(&self) -> bool {
        self.staging.iter().any(|s| s.1)
    }

    fn set_ndi_size(&mut self, size: Option<(u32, u32)>) -> Result<(), String> {
        if size == self.ndi.as_ref().map(|g| (g.w, g.h)) {
            return Ok(());
        }
        self.ndi = None;
        if let Some((w, h)) = size {
            self.ndi = Some(unsafe { make_grab(&self.dev, w, h) }?);
        }
        Ok(())
    }

    fn compose_ndi(&mut self, p: &Params, rect: (u32, u32, u32, u32)) -> bool {
        let Some(g) = &self.ndi else { return true };
        let slot = g.slot;
        if g.staging[slot].1 {
            return false;
        }
        let (t, v, w, h, st) = (
            g.tex.clone(),
            g.rtv.clone(),
            g.w,
            g.h,
            g.staging[slot].0.clone(),
        );
        unsafe {
            // Bandes noires autour de l'image quand ses proportions diffèrent de celles de la sortie.
            if rect != (0, 0, w, h) {
                self.ctx.ClearRenderTargetView(&v, &[0.0, 0.0, 0.0, 1.0]);
            }
            self.draw_in(&v, rect, p);
            self.ctx.CopyResource(&st, &t);
        }
        if let Some(g) = &mut self.ndi {
            g.staging[slot].1 = true;
            g.slot = (slot + 1) % g.staging.len();
        }
        true
    }

    fn ndi_pending(&self) -> bool {
        self.ndi
            .as_ref()
            .is_some_and(|g| g.staging.iter().any(|s| s.1))
    }

    fn read_ndi(&mut self, out: &NdiOut) {
        let Some(g) = &mut self.ndi else { return };
        let (w, h) = (g.w as usize, g.h as usize);
        let n = g.staging.len();
        for i in 0..n {
            let k = (g.slot + i) % n;
            if !g.staging[k].1 {
                continue;
            }
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            if unsafe {
                self.ctx.Map(
                    &g.staging[k].0,
                    0,
                    D3D11_MAP_READ,
                    D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                    Some(&mut m),
                )
            }
            .is_err()
            {
                continue;
            }
            let pitch = m.RowPitch as usize;
            let data = unsafe { std::slice::from_raw_parts(m.pData as *const u8, pitch * h) };
            out.send(w, h, pitch, true, false, data);
            unsafe { self.ctx.Unmap(&g.staging[k].0, 0) };
            g.staging[k].1 = false;
        }
    }

    fn read_thumbs(&mut self, feed: &mut MonitorFeed) {
        let (w, h) = (self.thumb.2 as usize, self.thumb.3 as usize);
        let n = self.staging.len();
        for i in 0..n {
            // La plus ancienne d'abord.
            let k = (self.slot + i) % n;
            if !self.staging[k].1 {
                continue;
            }
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            if unsafe {
                self.ctx.Map(
                    &self.staging[k].0,
                    0,
                    D3D11_MAP_READ,
                    D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                    Some(&mut m),
                )
            }
            .is_err()
            {
                continue;
            }
            let pitch = m.RowPitch as usize;
            // Simple copie mémoire ici ; la conversion se fait dans le fil d'envoi.
            let data =
                unsafe { std::slice::from_raw_parts(m.pData as *const u8, pitch * h) }.to_vec();
            unsafe { self.ctx.Unmap(&self.staging[k].0, 0) };
            self.staging[k].1 = false;
            feed.send_raw(w, h, pitch, true, false, data);
        }
    }
}

impl Drop for D3d {
    fn drop(&mut self) {
        if !self.waitable.is_invalid() {
            let _ = unsafe { CloseHandle(self.waitable) };
        }
    }
}

#[cfg(test)]
mod tests {
    /// Le shader de composition (mapping, bord adouci, repères) se compile.
    #[test]
    fn composition_shader_compiles() {
        unsafe {
            super::compile("vs", "vs_4_0").unwrap();
            super::compile("ps", "ps_4_0").unwrap();
        }
    }
}

#[cfg(test)]
mod swap_tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    /// `cargo test -- --ignored swapchain_on_plain_window` : la chaîne d'affichage sur une
    /// fenêtre Win32 simple, sur chaque carte (diagnostic de DXGI_ERROR_INVALID_CALL).
    #[test]
    #[ignore]
    fn swapchain_on_plain_window() {
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("essai"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                0,
                0,
                640,
                360,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let factory: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
            let mut i = 0;
            while let Ok(ad) = factory.EnumAdapters1(i) {
                let name = ad
                    .GetDesc1()
                    .map(|d| {
                        String::from_utf16_lossy(&d.Description)
                            .trim_end_matches('\0')
                            .to_string()
                    })
                    .unwrap_or_default();
                let mut dev: Option<ID3D11Device> = None;
                let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
                let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
                let r = D3D11CreateDevice(
                    &ad,
                    D3D_DRIVER_TYPE_UNKNOWN,
                    HMODULE::default(),
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut dev),
                    None,
                    None,
                );
                let Some(dev) = dev.filter(|_| r.is_ok()) else {
                    println!("{name} : pas de périphérique {r:?}");
                    i += 1;
                    continue;
                };
                let f2: IDXGIFactory2 = dev
                    .cast::<IDXGIDevice>()
                    .unwrap()
                    .GetAdapter()
                    .unwrap()
                    .GetParent()
                    .unwrap();
                for (k, (effect, count, waitable)) in SWAP_CHOICES.iter().enumerate() {
                    let desc = DXGI_SWAP_CHAIN_DESC1 {
                        Width: 640,
                        Height: 360,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        Stereo: false.into(),
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                        BufferCount: *count,
                        Scaling: DXGI_SCALING_STRETCH,
                        SwapEffect: *effect,
                        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                        Flags: if *waitable {
                            DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32
                        } else {
                            0
                        },
                    };
                    let r = f2.CreateSwapChainForHwnd(&dev, hwnd, &desc, None, None);
                    println!(
                        "{name} / {} : {:?}",
                        SWAP_NAMES[k],
                        r.as_ref().map(|_| "ok")
                    );
                    drop(r);
                }
                i += 1;
            }
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Fenêtre fille sans interaction couvrant toute la fenêtre de sortie : sur certains PC, la
/// fenêtre de sortie elle-même refuse toute chaîne d'affichage (DXGI_ERROR_INVALID_CALL) alors
/// qu'une fenêtre Win32 simple l'accepte. Clavier et souris restent à la fenêtre de sortie.
pub fn child_window(parent: isize, size: (u32, u32)) -> Option<isize> {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WINDOW_EX_STYLE, WS_CHILD, WS_DISABLED, WS_VISIBLE,
    };
    let h = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_DISABLED,
            0,
            0,
            size.0 as i32,
            size.1 as i32,
            Some(HWND(parent as *mut c_void)),
            None,
            None,
            None,
        )
    }
    .ok()?;
    Some(h.0 as isize)
}

/// La fenêtre fille suit la taille de la fenêtre de sortie.
pub fn resize_child(child: isize, w: u32, h: u32) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    let _ = unsafe {
        SetWindowPos(
            HWND(child as *mut c_void),
            None,
            0,
            0,
            w as i32,
            h as i32,
            SWP_NOACTIVATE | SWP_NOZORDER,
        )
    };
}

/// Retire la fenêtre fille (affichage composé abandonné).
pub fn destroy_child(child: isize) {
    let _ = unsafe {
        windows::Win32::UI::WindowsAndMessaging::DestroyWindow(HWND(child as *mut c_void))
    };
}
