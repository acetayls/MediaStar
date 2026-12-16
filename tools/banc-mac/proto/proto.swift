// Prototype de présentation des images de mpv sur macOS, pour comparer les chemins d'affichage
// avant d'en porter un dans CueStar. mpv rend toujours en OpenGL (API de rendu libmpv) dans une
// IOSurface ; seule change la façon de la mettre à l'écran :
//
//   calayer  : IOSurface posée comme contenu d'une CALayer (chemin actuel de CueStar)
//   metal    : IOSurface copiée dans un drawable de CAMetalLayer, présenté par Metal
//   avsbdl   : IOSurface d'un CVPixelBuffer, envoyée à une AVSampleBufferDisplayLayer
//   avplayer : référence sans mpv, AVPlayerLayer lit le fichier (plancher du système)
//
// Cadence (--sync) :
//   vsync : comme CueStar aujourd'hui (video-sync=display-resample), une boucle réveillée à chaque
//           rafraîchissement par CVDisplayLink ; --skip=1 saute les images que mpv marque répétées
//   audio : video-sync=audio, on ne rend que quand mpv a une nouvelle image (attente de son heure)
//
// Fin : une ligne « RESULT {json} » sur la sortie standard, une ligne de statistiques par seconde
// sur la sortie d'erreur. Construit par tools/banc-mac/build.sh (swiftc des outils de ligne de
// commande Xcode, sans Xcode).

import AVFoundation
import Cocoa
import CoreMedia
import CoreVideo
import IOSurface
import Metal
import OpenGL
import OpenGL.GL3
import QuartzCore

setvbuf(stdout, nil, _IOLBF, 0)

// MARK: - Options

struct Opts {
    var mode = "calayer"
    var sync = "vsync"
    var skip = true
    var finish: Bool? = nil
    var secs = 20.0
    var warm = 4.0
    var media = ""
    var lib = "/Applications/MediaStar.app/Contents/Frameworks/libmpv.2.dylib"
    var hwdec = "auto-safe"
    var interp = false
    var screen = "externe"
    /// Essais de fenêtre, pour retrouver ce que fait celle de CueStar (winit).
    var level = 25
    var resizable = false
    var shadow = false
    var opaque = true
    var active = true
}

var opts = Opts()
for a in CommandLine.arguments.dropFirst() {
    let kv = a.split(separator: "=", maxSplits: 1).map(String.init)
    let k = kv[0].hasPrefix("--") ? String(kv[0].dropFirst(2)) : kv[0]
    let v = kv.count > 1 ? kv[1] : "1"
    switch k {
    case "mode": opts.mode = v
    case "sync": opts.sync = v
    case "skip": opts.skip = v == "1"
    case "finish": opts.finish = v == "1"
    case "secs": opts.secs = Double(v) ?? 20
    case "warm": opts.warm = Double(v) ?? 4
    case "media": opts.media = v
    case "lib": opts.lib = v
    case "hwdec": opts.hwdec = v
    case "interp": opts.interp = v == "1"
    case "screen": opts.screen = v
    case "level": opts.level = Int(v) ?? 25
    case "resizable": opts.resizable = v == "1"
    case "shadow": opts.shadow = v == "1"
    case "opaque": opts.opaque = v == "1"
    case "active": opts.active = v == "1"
    default:
        FileHandle.standardError.write("option inconnue : \(a)\n".data(using: .utf8)!)
        exit(2)
    }
}
if opts.media.isEmpty {
    FileHandle.standardError.write("usage : proto --media=<fichier> [--mode=calayer|metal|avsbdl|avplayer] [--sync=vsync|audio] [--skip=0|1] [--finish=0|1] [--secs=20] [--warm=4] [--interp=0|1] [--hwdec=auto-safe]\n".data(using: .utf8)!)
    exit(2)
}
// Attente de la fin du dessin OpenGL avant de présenter : indispensable quand un autre moteur
// (Metal, AVFoundation) lit l'IOSurface ; CueStar ne fait qu'un glFlush avec la CALayer.
let finish = opts.finish ?? (opts.mode != "calayer")

func log(_ s: String) { FileHandle.standardError.write((s + "\n").data(using: .utf8)!) }

// MARK: - libmpv (chargée à l'exécution, comme dans CueStar)

// MpvRenderParam, MpvOpenGLInitParams, MpvOpenGLFbo, MpvFrameInfo : voir mpv_min.h.

let RP_API_TYPE: Int32 = 1, RP_GL_INIT: Int32 = 2, RP_GL_FBO: Int32 = 3, RP_FLIP_Y: Int32 = 4
let RP_ADVANCED: Int32 = 10, RP_NEXT_FRAME_INFO: Int32 = 11, RP_BLOCK: Int32 = 12, RP_SKIP: Int32 = 13
let UPDATE_FRAME: UInt64 = 1, INFO_PRESENT: UInt64 = 1, INFO_REPEAT: UInt64 = 4

final class Lib {
    let h: UnsafeMutableRawPointer
    init(_ path: String) {
        guard let h = dlopen(path, RTLD_NOW) else {
            log("libmpv introuvable : \(path) (\(String(cString: dlerror())))")
            exit(3)
        }
        self.h = h
    }
    func f<T>(_ n: String) -> T {
        guard let p = dlsym(h, n) else { log("symbole absent : \(n)"); exit(3) }
        return unsafeBitCast(p, to: T.self)
    }
}

typealias FCreate = @convention(c) () -> OpaquePointer?
typealias FInit = @convention(c) (OpaquePointer?) -> Int32
typealias FSetOpt = @convention(c) (OpaquePointer?, UnsafePointer<CChar>, UnsafePointer<CChar>) -> Int32
typealias FCommand = @convention(c) (OpaquePointer?, UnsafeMutablePointer<UnsafePointer<CChar>?>) -> Int32
typealias FGetProp = @convention(c) (OpaquePointer?, UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?
typealias FFree = @convention(c) (UnsafeMutableRawPointer?) -> Void
typealias FWaitEvent = @convention(c) (OpaquePointer?, Double) -> UnsafeMutableRawPointer?
typealias FDestroy = @convention(c) (OpaquePointer?) -> Void
typealias FTime = @convention(c) (OpaquePointer?) -> Int64
typealias FRcCreate = @convention(c) (UnsafeMutablePointer<OpaquePointer?>, OpaquePointer?, UnsafeMutablePointer<MpvRenderParam>) -> Int32
typealias FRcRender = @convention(c) (OpaquePointer?, UnsafeMutablePointer<MpvRenderParam>) -> Int32
typealias FRcUpdate = @convention(c) (OpaquePointer?) -> UInt64
typealias FRcSwap = @convention(c) (OpaquePointer?) -> Void
typealias FRcFree = @convention(c) (OpaquePointer?) -> Void
typealias FRcSetCb = @convention(c) (OpaquePointer?, (@convention(c) (UnsafeMutableRawPointer?) -> Void)?, UnsafeMutableRawPointer?) -> Void
typealias FRcGetInfo = @convention(c) (OpaquePointer?, MpvRenderParam) -> Int32

final class Mpv {
    let lib: Lib
    let handle: OpaquePointer?
    let setOpt: FSetOpt, getProp: FGetProp, free: FFree, command: FCommand, waitEvent: FWaitEvent
    let time: FTime
    var rc: OpaquePointer? = nil
    let rcRender: FRcRender, rcUpdate: FRcUpdate, rcSwap: FRcSwap, rcGetInfo: FRcGetInfo

    init(_ path: String) {
        lib = Lib(path)
        handle = (lib.f("mpv_create") as FCreate)()
        setOpt = lib.f("mpv_set_option_string")
        getProp = lib.f("mpv_get_property_string")
        free = lib.f("mpv_free")
        command = lib.f("mpv_command")
        waitEvent = lib.f("mpv_wait_event")
        time = lib.f("mpv_get_time_us")
        rcRender = lib.f("mpv_render_context_render")
        rcUpdate = lib.f("mpv_render_context_update")
        rcSwap = lib.f("mpv_render_context_report_swap")
        rcGetInfo = lib.f("mpv_render_context_get_info")
    }
    func set(_ k: String, _ v: String) {
        if setOpt(handle, k, v) < 0 { log("option mpv refusée : \(k)=\(v)") }
    }
    func initialize() { if (lib.f("mpv_initialize") as FInit)(handle) < 0 { log("mpv_initialize a échoué"); exit(3) } }
    func prop(_ n: String) -> String? {
        guard let p = getProp(handle, n) else { return nil }
        let s = String(cString: p)
        free(p)
        return s
    }
    func num(_ n: String) -> Double? { prop(n).flatMap(Double.init) }
    func cmd(_ args: [String]) {
        var cs = args.map { strdup($0) }
        defer { cs.forEach { Foundation.free($0) } }
        var ptrs: [UnsafePointer<CChar>?] = cs.map { UnsafePointer($0) }
        ptrs.append(nil)
        _ = ptrs.withUnsafeMutableBufferPointer { command(handle, $0.baseAddress!) }
    }
    func drainEvents() { while let e = waitEvent(handle, 0), e.load(as: Int32.self) != 0 {} }
}

// MARK: - OpenGL hors écran

let glFramework = dlopen("/System/Library/Frameworks/OpenGL.framework/OpenGL", RTLD_LAZY)
let getProc: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?) -> UnsafeMutableRawPointer? = { _, name in
    guard let name else { return nil }
    return dlsym(glFramework, name)
}

func makeGL() -> CGLContextObj {
    let attrs: [CGLPixelFormatAttribute] = [
        kCGLPFAOpenGLProfile, CGLPixelFormatAttribute(UInt32(kCGLOGLPVersion_3_2_Core.rawValue)),
        kCGLPFAAccelerated, kCGLPFAAllowOfflineRenderers, CGLPixelFormatAttribute(0),
    ]
    var pix: CGLPixelFormatObj?
    var n: GLint = 0
    CGLChoosePixelFormat(attrs, &pix, &n)
    var ctx: CGLContextObj?
    guard let pix, CGLCreateContext(pix, nil, &ctx) == kCGLNoError, let ctx else {
        log("contexte OpenGL impossible")
        exit(3)
    }
    CGLDestroyPixelFormat(pix)
    return ctx
}

/// Texture rectangle OpenGL adossée à une IOSurface, et son framebuffer.
struct GLTarget { let surface: IOSurfaceRef; let tex: GLuint; let fbo: GLuint }

func glTarget(_ cgl: CGLContextObj, _ s: IOSurfaceRef, _ w: Int, _ h: Int) -> GLTarget {
    var tex: GLuint = 0
    glGenTextures(1, &tex)
    glBindTexture(GLenum(GL_TEXTURE_RECTANGLE), tex)
    let r = CGLTexImageIOSurface2D(cgl, GLenum(GL_TEXTURE_RECTANGLE), GLenum(GL_RGBA8), GLsizei(w), GLsizei(h),
                                   GLenum(GL_BGRA), GLenum(GL_UNSIGNED_INT_8_8_8_8_REV), s, 0)
    if r != kCGLNoError { log("CGLTexImageIOSurface2D : \(r)"); exit(3) }
    var fbo: GLuint = 0
    glGenFramebuffers(1, &fbo)
    glBindFramebuffer(GLenum(GL_FRAMEBUFFER), fbo)
    glFramebufferTexture2D(GLenum(GL_FRAMEBUFFER), GLenum(GL_COLOR_ATTACHMENT0), GLenum(GL_TEXTURE_RECTANGLE), tex, 0)
    if glCheckFramebufferStatus(GLenum(GL_FRAMEBUFFER)) != GLenum(GL_FRAMEBUFFER_COMPLETE) { log("FBO incomplet"); exit(3) }
    glBindFramebuffer(GLenum(GL_FRAMEBUFFER), 0)
    glBindTexture(GLenum(GL_TEXTURE_RECTANGLE), 0)
    return GLTarget(surface: s, tex: tex, fbo: fbo)
}

func makeSurface(_ w: Int, _ h: Int, _ cs: CGColorSpace?) -> IOSurfaceRef {
    let props: [IOSurfacePropertyKey: Any] = [
        .width: w, .height: h, .bytesPerElement: 4, .pixelFormat: kCVPixelFormatType_32BGRA,
    ]
    let s = IOSurface(properties: props)!
    if let cs, let pl = cs.copyPropertyList() {
        IOSurfaceSetValue(s, kIOSurfaceColorSpace, pl)
    }
    return s
}

// MARK: - Fenêtre sur l'écran de sortie

let app = NSApplication.shared
app.setActivationPolicy(.regular)

func displayID(_ s: NSScreen) -> CGDirectDisplayID {
    (s.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value ?? CGMainDisplayID()
}
let screen: NSScreen = {
    let all = NSScreen.screens
    if let i = Int(opts.screen), i < all.count { return all[i] }
    return all.first { CGDisplayIsBuiltin(displayID($0)) == 0 } ?? all[0]
}()
let did = displayID(screen)
let scale = screen.backingScaleFactor
let W = Int(screen.frame.width * scale), H = Int(screen.frame.height * scale)
let hz: Double = {
    if let m = CGDisplayCopyDisplayMode(did), m.refreshRate > 1 { return m.refreshRate }
    return 60
}()

let window = NSWindow(contentRect: screen.frame, styleMask: opts.resizable ? [.borderless, .resizable] : .borderless, backing: .buffered, defer: false, screen: screen)
window.setFrame(screen.frame, display: false)
window.level = NSWindow.Level(rawValue: opts.level)
window.hasShadow = opts.shadow
window.isOpaque = opts.opaque
window.backgroundColor = .black
window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
let view = NSView(frame: NSRect(origin: .zero, size: screen.frame.size))
view.wantsLayer = true
view.layer!.isOpaque = true
view.layer!.backgroundColor = NSColor.black.cgColor
window.contentView = view
if opts.active {
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
} else {
    // Comme la sortie de CueStar : au premier plan sans prendre le focus.
    window.orderFrontRegardless()
}
let screenCS: CGColorSpace? = window.colorSpace?.cgColorSpace ?? screen.colorSpace?.cgColorSpace

let frameRect = CGRect(x: 0, y: 0, width: screen.frame.width, height: screen.frame.height)

// MARK: - Statistiques

final class Stats {
    let lock = NSLock()
    var presented = 0, skipped = 0, ticks = 0, lateTicks = 0, updates = 0, idleTicks = 0
    var renderMs = 0.0
    func add(_ f: (Stats) -> Void) { lock.lock(); f(self); lock.unlock() }
    func take() -> (Int, Int, Int, Int, Int, Int, Double) {
        lock.lock(); defer { lock.unlock() }
        let r = (presented, skipped, ticks, lateTicks, updates, idleTicks, renderMs)
        presented = 0; skipped = 0; ticks = 0; lateTicks = 0; updates = 0; idleTicks = 0; renderMs = 0
        return r
    }
}
let stats = Stats()
var running = true

// MARK: - Référence AVPlayer (sans mpv)

if opts.mode == "avplayer" {
    let item = AVPlayerItem(url: URL(fileURLWithPath: opts.media))
    let player = AVQueuePlayer()
    let looper = AVPlayerLooper(player: player, templateItem: item)
    player.volume = 0
    let pl = AVPlayerLayer(player: player)
    pl.frame = frameRect
    pl.videoGravity = .resizeAspect
    pl.isOpaque = true
    view.layer!.addSublayer(pl)
    player.play()
    var lastT = player.currentTime().seconds
    var mediaSecs = 0.0, wall = 0.0
    var sampled = false
    let t0 = Date()
    Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
        let el = Date().timeIntervalSince(t0)
        let t = player.currentTime().seconds
        var d = t - lastT
        if d < 0, let dur = player.currentItem?.duration.seconds, dur.isFinite { d += dur }
        lastT = t
        if el > opts.warm + 0.5 { mediaSecs += d; wall += 1; sampled = true }
        log(String(format: "t=%.0f pos=%.2f", el, t))
        if el >= opts.warm + opts.secs {
            let ev = player.currentItem?.accessLog()?.events.last
            let res: [String: Any] = [
                "mode": "avplayer", "screen_hz": hz, "size": "\(W)x\(H)",
                "speed": sampled && wall > 0 ? mediaSecs / wall : NSNull(),
                "dropped": ev?.numberOfDroppedVideoFrames ?? -1,
            ]
            print("RESULT " + String(data: try! JSONSerialization.data(withJSONObject: res), encoding: .utf8)!)
            _ = looper
            exit(0)
        }
    }
    app.run()
}

// MARK: - mpv

let mpv = Mpv(opts.lib)
for (k, v) in [
    ("vo", "libmpv"), ("hwdec", opts.hwdec), ("terminal", "no"), ("osd-level", "0"),
    ("input-default-bindings", "no"), ("loop-file", "inf"), ("volume", "0"),
    ("audio-samplerate", "48000"), ("audio-channels", "stereo"),
    ("display-fps-override", String(format: "%.3f", hz)),
    ("video-sync", opts.sync == "vsync" ? "display-resample" : "audio"),
    ("interpolation", opts.interp ? "yes" : "no"),
] { mpv.set(k, v) }
if opts.interp { mpv.set("tscale", "oversample") }
mpv.initialize()

let cgl = makeGL()
CGLSetCurrentContext(cgl)

var initParams = MpvOpenGLInitParams(get_proc_address: getProc, get_proc_address_ctx: nil)
var advanced: Int32 = 1
let apiName = strdup("opengl")!
let rcOK: Bool = withUnsafeMutablePointer(to: &initParams) { ip in
    withUnsafeMutablePointer(to: &advanced) { adv in
        var ps = [
            MpvRenderParam(type: RP_API_TYPE, data: UnsafeMutableRawPointer(apiName)),
            MpvRenderParam(type: RP_GL_INIT, data: UnsafeMutableRawPointer(ip)),
            MpvRenderParam(type: RP_ADVANCED, data: UnsafeMutableRawPointer(adv)),
            MpvRenderParam(type: 0, data: nil),
        ]
        var rc: OpaquePointer? = nil
        let r = (mpv.lib.f("mpv_render_context_create") as FRcCreate)(&rc, mpv.handle, &ps)
        mpv.rc = rc
        return r >= 0
    }
}
if !rcOK { log("mpv_render_context_create a échoué"); exit(3) }
CGLSetCurrentContext(nil)

let updateSem = DispatchSemaphore(value: 0)
(mpv.lib.f("mpv_render_context_set_update_callback") as FRcSetCb)(mpv.rc, { ctx in
    Unmanaged<DispatchSemaphore>.fromOpaque(ctx!).takeUnretainedValue().signal()
}, Unmanaged.passUnretained(updateSem).toOpaque())

// MARK: - Présentation

protocol Presenter {
    /// Framebuffer où mpv doit rendre la prochaine image.
    func target() -> GLuint
    /// Met à l'écran l'image qui vient d'être rendue.
    func present()
}

/// Rotation de trois IOSurface (une affichée, une en cours, une de réserve).
final class Ring {
    var t: [GLTarget] = []
    var cur = 0
    init() { for _ in 0..<3 { t.append(glTarget(cgl, makeSurface(W, H, screenCS), W, H)) } }
    var now: GLTarget { t[cur] }
    func advance() { cur = (cur + 1) % t.count }
}

final class CALayerPresenter: Presenter {
    let ring = Ring()
    let layer = CALayer()
    init() {
        DispatchQueue.main.sync {
            layer.frame = frameRect
            layer.isOpaque = true
            layer.contentsScale = scale
            view.layer!.addSublayer(layer)
        }
    }
    func target() -> GLuint { ring.now.fbo }
    func present() {
        if finish { glFinish() } else { glFlush() }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.contents = ring.now.surface
        CATransaction.commit()
        ring.advance()
    }
}

final class MetalPresenter: Presenter {
    let ring = Ring()
    let device = MTLCreateSystemDefaultDevice()!
    let queue: MTLCommandQueue
    let layer = CAMetalLayer()
    var mtex: [MTLTexture] = []
    init() {
        queue = device.makeCommandQueue()!
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: W, height: H, mipmapped: false)
        d.usage = [.shaderRead]
        for g in ring.t { mtex.append(device.makeTexture(descriptor: d, iosurface: g.surface, plane: 0)!) }
        DispatchQueue.main.sync {
            layer.device = device
            layer.pixelFormat = .bgra8Unorm
            layer.framebufferOnly = false
            layer.drawableSize = CGSize(width: W, height: H)
            layer.frame = frameRect
            layer.contentsScale = scale
            layer.isOpaque = true
            layer.displaySyncEnabled = true
            layer.maximumDrawableCount = 3
            if let screenCS { layer.colorspace = screenCS }
            view.layer!.addSublayer(layer)
        }
    }
    func target() -> GLuint { ring.now.fbo }
    func present() {
        if finish { glFinish() } else { glFlush() }
        guard let drw = layer.nextDrawable(), let cb = queue.makeCommandBuffer(), let bl = cb.makeBlitCommandEncoder() else { return }
        bl.copy(from: mtex[ring.cur], sourceSlice: 0, sourceLevel: 0, sourceOrigin: MTLOrigin(),
                sourceSize: MTLSize(width: W, height: H, depth: 1), to: drw.texture,
                destinationSlice: 0, destinationLevel: 0, destinationOrigin: MTLOrigin())
        bl.endEncoding()
        cb.present(drw)
        cb.commit()
        ring.advance()
    }
}

final class AVSBDLPresenter: Presenter {
    let layer = AVSampleBufferDisplayLayer()
    var pool: CVPixelBufferPool?
    var cache: [IOSurfaceID: GLTarget] = [:]
    var pending: CVPixelBuffer?
    var fmt: CMVideoFormatDescription?
    init() {
        let attrs: [String: Any] = [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
            kCVPixelBufferWidthKey as String: W, kCVPixelBufferHeightKey as String: H,
            kCVPixelBufferIOSurfacePropertiesKey as String: [String: Any](),
            kCVPixelBufferMetalCompatibilityKey as String: true,
        ]
        CVPixelBufferPoolCreate(nil, [kCVPixelBufferPoolMinimumBufferCountKey as String: 4] as CFDictionary, attrs as CFDictionary, &pool)
        DispatchQueue.main.sync {
            layer.frame = frameRect
            layer.videoGravity = .resize
            layer.isOpaque = true
            view.layer!.addSublayer(layer)
        }
    }
    func target() -> GLuint {
        var pb: CVPixelBuffer?
        CVPixelBufferPoolCreatePixelBuffer(nil, pool!, &pb)
        guard let pb, let s = CVPixelBufferGetIOSurface(pb)?.takeUnretainedValue() else { return 0 }
        if let screenCS { CVBufferSetAttachment(pb, kCVImageBufferCGColorSpaceKey, screenCS, .shouldPropagate) }
        pending = pb
        let id = IOSurfaceGetID(s)
        if let t = cache[id] { return t.fbo }
        let t = glTarget(cgl, s, W, H)
        cache[id] = t
        return t.fbo
    }
    func present() {
        if finish { glFinish() } else { glFlush() }
        guard let pb = pending else { return }
        pending = nil
        if fmt == nil || !CMVideoFormatDescriptionMatchesImageBuffer(fmt!, imageBuffer: pb) {
            CMVideoFormatDescriptionCreateForImageBuffer(allocator: nil, imageBuffer: pb, formatDescriptionOut: &fmt)
        }
        var timing = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: CMClockGetTime(CMClockGetHostTimeClock()), decodeTimeStamp: .invalid)
        var sb: CMSampleBuffer?
        CMSampleBufferCreateReadyWithImageBuffer(allocator: nil, imageBuffer: pb, formatDescription: fmt!, sampleTiming: &timing, sampleBufferOut: &sb)
        guard let sb else { return }
        if let arr = CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: true) as? [NSMutableDictionary], let d = arr.first {
            d[kCMSampleAttachmentKey_DisplayImmediately] = true
        }
        if #available(macOS 14.0, *) {
            layer.sampleBufferRenderer.enqueue(sb)
        } else {
            layer.enqueue(sb)
        }
    }
}

// MARK: - Fil de rendu

let vsyncSem = DispatchSemaphore(value: 0)
var link: CVDisplayLink?

func renderFrame(_ p: Presenter, block: Bool) {
    var fbo = MpvOpenGLFbo(fbo: Int32(p.target()), w: Int32(W), h: Int32(H), internal_format: 0)
    var flip: Int32 = 0
    var blk: Int32 = block ? 1 : 0
    let t0 = DispatchTime.now().uptimeNanoseconds
    withUnsafeMutablePointer(to: &fbo) { f in
        withUnsafeMutablePointer(to: &flip) { fl in
            withUnsafeMutablePointer(to: &blk) { b in
                var ps = [
                    MpvRenderParam(type: RP_GL_FBO, data: UnsafeMutableRawPointer(f)),
                    MpvRenderParam(type: RP_FLIP_Y, data: UnsafeMutableRawPointer(fl)),
                    MpvRenderParam(type: RP_BLOCK, data: UnsafeMutableRawPointer(b)),
                    MpvRenderParam(type: 0, data: nil),
                ]
                _ = mpv.rcRender(mpv.rc, &ps)
            }
        }
    }
    p.present()
    let ms = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e6
    stats.add { $0.presented += 1; $0.renderMs += ms }
}

func skipFrame() {
    var skip: Int32 = 1
    var blk: Int32 = 0
    withUnsafeMutablePointer(to: &skip) { s in
        withUnsafeMutablePointer(to: &blk) { b in
            var ps = [
                MpvRenderParam(type: RP_SKIP, data: UnsafeMutableRawPointer(s)),
                MpvRenderParam(type: RP_BLOCK, data: UnsafeMutableRawPointer(b)),
                MpvRenderParam(type: 0, data: nil),
            ]
            _ = mpv.rcRender(mpv.rc, &ps)
        }
    }
    stats.add { $0.skipped += 1 }
}

func renderLoop() {
    CGLSetCurrentContext(cgl)
    let p: Presenter
    switch opts.mode {
    case "calayer": p = CALayerPresenter()
    case "metal": p = MetalPresenter()
    case "avsbdl": p = AVSBDLPresenter()
    default: log("mode inconnu : \(opts.mode)"); exit(2)
    }
    let period = Int64(1_000_000.0 / hz)
    var hasFrame = false, target: Int64? = nil, repeatFrame = false
    while running {
        autoreleasepool {
            if opts.sync == "vsync" {
                // Réveil à chaque rafraîchissement ; ceux qu'on a ratés sont comptés.
                if vsyncSem.wait(timeout: .now() + .milliseconds(100)) == .timedOut { return }
                var late = 0
                while vsyncSem.wait(timeout: .now()) == .success { late += 1 }
                let flags = mpv.rcUpdate(mpv.rc)
                stats.add { $0.ticks += 1; $0.lateTicks += late }
                if flags & UPDATE_FRAME != 0 {
                    stats.add { $0.updates += 1 }
                    hasFrame = true
                    var info = MpvFrameInfo(flags: 0, target_time: 0)
                    let ok = withUnsafeMutablePointer(to: &info) {
                        mpv.rcGetInfo(mpv.rc, MpvRenderParam(type: RP_NEXT_FRAME_INFO, data: UnsafeMutableRawPointer($0)))
                    } >= 0
                    let now = mpv.time(mpv.handle)
                    var t = info.target_time
                    if abs(t / 1000 - now) < abs(t - now) { t /= 1000 }
                    target = (ok && info.flags & INFO_PRESENT != 0 && t > 0) ? t : nil
                    repeatFrame = ok && info.flags & INFO_REPEAT != 0
                }
                let now = mpv.time(mpv.handle)
                if hasFrame && (target.map { $0 <= now + period } ?? true) {
                    if repeatFrame && opts.skip { skipFrame() } else { renderFrame(p, block: false) }
                    hasFrame = false; target = nil; repeatFrame = false
                } else {
                    stats.add { $0.idleTicks += 1 }
                }
                mpv.rcSwap(mpv.rc)
            } else {
                _ = updateSem.wait(timeout: .now() + .milliseconds(100))
                let flags = mpv.rcUpdate(mpv.rc)
                if flags & UPDATE_FRAME != 0 {
                    stats.add { $0.updates += 1 }
                    renderFrame(p, block: true)
                    mpv.rcSwap(mpv.rc)
                }
            }
        }
    }
}

if opts.sync == "vsync" {
    CVDisplayLinkCreateWithCGDisplay(did, &link)
    CVDisplayLinkSetOutputCallback(link!, { _, _, _, _, _, ctx in
        Unmanaged<DispatchSemaphore>.fromOpaque(ctx!).takeUnretainedValue().signal()
        return kCVReturnSuccess
    }, Unmanaged.passUnretained(vsyncSem).toOpaque())
    CVDisplayLinkStart(link!)
}

let renderThread = Thread { renderLoop() }
renderThread.qualityOfService = .userInteractive
renderThread.start()

mpv.cmd(["loadfile", opts.media])

// MARK: - Mesure, une ligne par seconde

let t0 = Date()
var lastPos: Double? = nil
var mediaSecs = 0.0, wallSecs = 0.0
var base: [String: Double] = [:]
var tot = (presented: 0, skipped: 0, ticks: 0, late: 0, updates: 0, idle: 0, ms: 0.0)
let counters = ["frame-drop-count", "decoder-frame-drop-count", "vo-delayed-frame-count", "mistimed-frame-count"]

Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
    mpv.drainEvents()
    let el = Date().timeIntervalSince(t0)
    let (pr, sk, tk, lt, up, id, ms) = stats.take()
    let pos = mpv.num("time-pos")
    let measuring = el > opts.warm + 0.5
    if let pos, let lp = lastPos {
        var d = pos - lp
        if d < -0.5, let dur = mpv.num("duration") { d += dur }
        if measuring { mediaSecs += d; wallSecs += 1 }
    }
    lastPos = pos
    if measuring {
        if base.isEmpty { for c in counters { base[c] = mpv.num(c) ?? 0 } }
        tot.presented += pr; tot.skipped += sk; tot.ticks += tk; tot.late += lt
        tot.updates += up; tot.idle += id; tot.ms += ms
    }
    log(String(format: "t=%.0f affichées=%d sautées=%d réveils=%d ratés=%d nouvelles=%d rendu_moy=%.2fms pertes=%@ retards=%@",
               el, pr, sk, tk, lt, up, pr > 0 ? ms / Double(pr) : 0,
               mpv.prop("frame-drop-count") ?? "?", mpv.prop("vo-delayed-frame-count") ?? "?"))
    if el >= opts.warm + opts.secs {
        running = false
        let n = max(wallSecs, 1)
        var res: [String: Any] = [
            "mode": opts.mode, "sync": opts.sync, "skip": opts.skip, "finish": finish, "interp": opts.interp,
            "screen_hz": hz, "size": "\(W)x\(H)",
            "presented_per_s": Double(tot.presented) / n, "skipped_per_s": Double(tot.skipped) / n,
            "ticks_per_s": Double(tot.ticks) / n, "missed_ticks": tot.late,
            "new_frames_per_s": Double(tot.updates) / n,
            "render_ms_avg": tot.presented > 0 ? tot.ms / Double(tot.presented) : 0,
            "speed": wallSecs > 0 ? mediaSecs / wallSecs : NSNull(),
            "hwdec": mpv.prop("hwdec-current") ?? "",
            "container_fps": mpv.num("container-fps") ?? 0,
            "estimated_vf_fps": mpv.num("estimated-vf-fps") ?? 0,
            "vsync_jitter": mpv.num("vsync-jitter") ?? 0,
        ]
        for c in counters { res[c] = (mpv.num(c) ?? 0) - (base[c] ?? 0) }
        print("RESULT " + String(data: try! JSONSerialization.data(withJSONObject: res), encoding: .utf8)!)
        if let link { CVDisplayLinkStop(link) }
        exit(0)
    }
}
app.run()
