//! Actions d'un cue : ce qu'il déclenche en plus (ou à la place) de son média.
//!
//! Un cue peut porter plusieurs actions, chacune avec son délai après le GO : lumière DMX
//! (valeurs de canaux, couleur RVB ou RVBW, noir général), couche d'habillage montrée ou
//! masquée, timer lancé, arrêté ou remis à zéro. Un cue sans média, qui ne porte que des actions,
//! est un cue de contrôle : l'image à l'écran n'est pas touchée.
//!
//! `Host` exécute les actions : il tient le `Runtime` des couches de la régie (qui dessine le
//! retour), les commandes à envoyer au moteur de sortie (qui dessine le public) et la sortie DMX.

use super::layers::{Cmd, Runtime, TimerOp};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorMode {
    /// Trois canaux : rouge, vert, bleu.
    #[default]
    Rgb,
    /// Quatre canaux : rouge, vert, bleu, blanc (le blanc commun passe sur le canal blanc).
    Rgbw,
    /// Un seul canal : la luminosité (le plus clair des trois composantes).
    Dimmer,
}

/// Valeur d'un canal DMX : univers (1 à 64), canal (1 à 512), valeur (0 à 255).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmxChan {
    pub universe: u16,
    pub channel: u16,
    pub value: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ActionKind {
    /// Valeurs de canaux brutes, atteintes en `fade` secondes.
    Dmx { look: Vec<DmxChan>, fade: f32 },
    /// Une couleur sur 1, 3 ou 4 canaux consécutifs à partir de `channel`.
    DmxColor { universe: u16, channel: u16, mode: ColorMode, rgb: [u8; 3], fade: f32 },
    /// Tous les canaux à zéro.
    DmxBlackout { fade: f32 },
    /// Montre ou masque une couche d'habillage (fondu : celui de la couche si `None`).
    Layer { layer: usize, show: bool, fade: Option<f32> },
    Timer { timer: usize, op: TimerOp },
    /// Commande envoyée à pptStar (OSC) : lancer, avancer, reculer, aller à une diapo.
    Ppt { op: PptOp, host: String, port: u16 },
}

/// Ce qu'on demande à pptStar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PptOp {
    /// Lance le diaporama à la diapo n (0 : depuis le début).
    Start(u32),
    Stop,
    Next,
    Prev,
    First,
    Last,
    Goto(u32),
    Open(String),
}

pub const PPT_PORT: u16 = 9100;

impl PptOp {
    pub fn label(&self) -> String {
        match self {
            PptOp::Start(0) => "lancer le diaporama".into(),
            PptOp::Start(n) => format!("lancer à la diapo {n}"),
            PptOp::Stop => "arrêter le diaporama".into(),
            PptOp::Next => "diapo suivante".into(),
            PptOp::Prev => "diapo précédente".into(),
            PptOp::First => "première diapo".into(),
            PptOp::Last => "dernière diapo".into(),
            PptOp::Goto(n) => format!("aller à la diapo {n}"),
            PptOp::Open(p) => format!("ouvrir {p}"),
        }
    }

    /// Message OSC pour pptStar.
    pub fn message(&self) -> rosc::OscMessage {
        use rosc::OscType;
        let (leaf, args): (&str, Vec<OscType>) = match self {
            PptOp::Start(0) => ("start", vec![]),
            PptOp::Start(n) => ("start", vec![OscType::Int(*n as i32)]),
            PptOp::Stop => ("stop", vec![]),
            PptOp::Next => ("next", vec![]),
            PptOp::Prev => ("prev", vec![]),
            PptOp::First => ("first", vec![]),
            PptOp::Last => ("last", vec![]),
            PptOp::Goto(n) => ("goto", vec![OscType::Int(*n as i32)]),
            PptOp::Open(p) => ("open", vec![OscType::String(p.clone())]),
        };
        rosc::OscMessage { addr: format!("/pptstar/{leaf}"), args }
    }
}

static REACH: std::sync::Mutex<Option<std::collections::HashMap<(String, u16), (Instant, Option<bool>)>>> = std::sync::Mutex::new(None);

/// pptStar répond-il ? Teste son port OSCQuery (port OSC + 1) en tâche de fond, toutes les 3 s.
/// `None` : pas encore su.
pub fn ppt_reachable(host: &str, port: u16) -> Option<bool> {
    let key = (host.to_string(), port);
    let mut g = REACH.lock().ok()?;
    let map = g.get_or_insert_with(Default::default);
    let now = Instant::now();
    match map.get(&key) {
        Some((t, r)) if now.duration_since(*t) < Duration::from_secs(3) => return *r,
        _ => {}
    }
    let known = map.get(&key).and_then(|(_, r)| *r);
    map.insert(key.clone(), (now, known));
    drop(g);
    let _ = std::thread::Builder::new().name("sonde-pptstar".into()).spawn(move || {
        use std::net::ToSocketAddrs;
        let ok = (key.0.as_str(), key.1.saturating_add(1))
            .to_socket_addrs()
            .ok()
            .and_then(|mut a| a.next())
            .is_some_and(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_millis(700)).is_ok());
        if let Ok(mut g) = REACH.lock() {
            g.get_or_insert_with(Default::default).insert(key, (Instant::now(), Some(ok)));
        }
    });
    known
}

/// Retour d'état de pptStar (abonnement OSC) : où en est PowerPoint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PptLive {
    /// PowerPoint répond à pptStar.
    pub connected: bool,
    pub running: bool,
    pub slide: i32,
    pub total: i32,
}

type LiveMap = std::collections::HashMap<(String, u16), (Instant, Instant, PptLive)>;
static LIVE: std::sync::Mutex<Option<LiveMap>> = std::sync::Mutex::new(None);

/// État de pptStar à `host:port`, tenu à jour par un abonnement OSC (renouvelé toutes les 2 s)
/// qui démarre au premier appel et s'arrête quand plus personne ne le demande. `None` : pas
/// (ou plus) de nouvelles de pptStar.
pub fn ppt_live(host: &str, port: u16) -> Option<PptLive> {
    let key = (host.to_string(), port);
    let mut g = LIVE.lock().ok()?;
    let map = g.get_or_insert_with(Default::default);
    let now = Instant::now();
    if let Some(e) = map.get_mut(&key) {
        e.0 = now; // dernière demande
        return (now.duration_since(e.1) < Duration::from_secs(6)).then_some(e.2);
    }
    map.insert(key.clone(), (now, now - Duration::from_secs(60), PptLive::default()));
    drop(g);
    let _ = std::thread::Builder::new().name("abonnement-pptstar".into()).spawn(move || live_loop(key));
    None
}

fn live_loop(key: (String, u16)) {
    use rosc::{OscPacket, OscType};
    let Ok(sock) = std::net::UdpSocket::bind(("0.0.0.0", 0)) else { return };
    let Ok(local) = sock.local_addr() else { return };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(400)));
    let sub = rosc::encoder::encode(&OscPacket::Message(rosc::OscMessage {
        addr: "/pptstar/subscribe".into(),
        args: vec![OscType::Int(local.port() as i32)],
    }))
    .unwrap_or_default();
    let mut next_sub = Instant::now();
    let mut buf = [0u8; 2048];
    let mut cur = PptLive::default();
    fn apply(cur: &mut PptLive, p: &OscPacket) {
        match p {
            OscPacket::Message(m) => {
                let leaf = m.addr.rsplit('/').next().unwrap_or("");
                match (leaf, m.args.first()) {
                    ("connected", Some(OscType::Bool(b))) => cur.connected = *b,
                    ("running", Some(OscType::Int(v))) => cur.running = *v != 0,
                    ("slide", Some(OscType::Int(v))) => cur.slide = *v,
                    ("total", Some(OscType::Int(v))) => cur.total = *v,
                    _ => {}
                }
            }
            OscPacket::Bundle(b) => b.content.iter().for_each(|c| apply(cur, c)),
        }
    }
    loop {
        // Plus personne ne demande l'état depuis une minute : on arrête.
        let stale = LIVE
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|m| m.get(&key).map(|e| e.0.elapsed() > Duration::from_secs(60))))
            .unwrap_or(true);
        if stale {
            if let Ok(mut g) = LIVE.lock() {
                if let Some(m) = g.as_mut() {
                    m.remove(&key);
                }
            }
            return;
        }
        if Instant::now() >= next_sub {
            use std::net::ToSocketAddrs;
            if let Some(a) = (key.0.as_str(), key.1).to_socket_addrs().ok().and_then(|mut a| a.next()) {
                let _ = sock.send_to(&sub, a);
            }
            next_sub = Instant::now() + Duration::from_secs(2);
        }
        if let Ok(n) = sock.recv(&mut buf) {
            if let Ok((_, p)) = rosc::decoder::decode_udp(&buf[..n]) {
                apply(&mut cur, &p);
                if let Ok(mut g) = LIVE.lock() {
                    if let Some(e) = g.as_mut().and_then(|m| m.get_mut(&key)) {
                        e.1 = Instant::now();
                        e.2 = cur;
                    }
                }
            }
        }
    }
}

/// Envoie une commande à pptStar (UDP, sans attendre de réponse).
pub fn send_ppt(host: &str, port: u16, op: &PptOp) {
    let Ok(bytes) = rosc::encoder::encode(&rosc::OscPacket::Message(op.message())) else { return };
    if let Ok(sock) = std::net::UdpSocket::bind(("0.0.0.0", 0)) {
        let _ = sock.send_to(&bytes, (host, port));
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    /// Secondes après le GO du cue.
    pub delay: f32,
    pub kind: ActionKind,
}

impl Default for Action {
    fn default() -> Self {
        Self { delay: 0.0, kind: ActionKind::DmxBlackout { fade: 0.0 } }
    }
}

impl ActionKind {
    /// Libellé court, pour la liste des actions.
    pub fn label(&self) -> String {
        match self {
            ActionKind::Dmx { look, fade } => format!("DMX : {} canal(aux), fondu {fade:.1} s", look.len()),
            ActionKind::DmxColor { universe, channel, mode, rgb, fade } => format!(
                "DMX {mode:?} univers {universe} canal {channel} : {},{},{} (fondu {fade:.1} s)",
                rgb[0], rgb[1], rgb[2]
            ),
            ActionKind::DmxBlackout { fade } => format!("DMX : noir général (fondu {fade:.1} s)"),
            ActionKind::Layer { layer, show, .. } => {
                format!("Couche {} : {}", layer + 1, if *show { "montrer" } else { "masquer" })
            }
            ActionKind::Timer { timer, op } => format!("Timer {} : {op:?}", timer + 1),
            ActionKind::Ppt { op, host, port } => format!("pptStar ({host}:{port}) : {}", op.label()),
        }
    }

    /// Valeurs DMX et durée de fondu de cette action, si c'en est une.
    pub fn dmx_look(&self) -> Option<(star_dmx::Look, f32)> {
        match self {
            ActionKind::Dmx { look, fade } => {
                Some((look.iter().map(|c| (c.universe, c.channel, c.value)).collect(), *fade))
            }
            ActionKind::DmxColor { universe, channel, mode, rgb, fade } => {
                let [r, g, b] = *rgb;
                let vals: Vec<u8> = match mode {
                    ColorMode::Rgb => vec![r, g, b],
                    ColorMode::Rgbw => {
                        let (r, g, b, w) = star_dmx::rgb_to_rgbw(r, g, b);
                        vec![r, g, b, w]
                    }
                    ColorMode::Dimmer => vec![r.max(g).max(b)],
                };
                Some((
                    vals.iter()
                        .enumerate()
                        .map(|(i, v)| (*universe, channel + i as u16, *v))
                        .collect(),
                    *fade,
                ))
            }
            _ => None,
        }
    }
}

/// Exécute les actions des cues.
pub struct Host {
    /// Couches et timers tels que la régie les voit (retour, valeurs affichées).
    pub rt: Runtime,
    /// Commandes de couches à envoyer au moteur de sortie (vidées par la régie à chaque image).
    pub outbox: Vec<Cmd>,
    /// Sortie DMX (None : éteinte).
    pub dmx: Option<star_dmx::Dmx>,
    /// Actions en attente de leur heure.
    pending: Vec<(Instant, ActionKind)>,
}

impl Default for Host {
    fn default() -> Self {
        Self { rt: Runtime::default(), outbox: Vec::new(), dmx: None, pending: Vec::new() }
    }
}

impl Host {
    /// Planifie les actions d'un cue qui vient d'être lancé : celles sans délai partent tout de
    /// suite.
    pub fn launch(&mut self, actions: &[Action], now: Instant) {
        for a in actions {
            if a.delay > 0.0 {
                self.pending.push((now + Duration::from_secs_f32(a.delay), a.kind.clone()));
            } else {
                self.run(&a.kind, now);
            }
        }
    }

    /// Exécute une action maintenant.
    pub fn run(&mut self, kind: &ActionKind, now: Instant) {
        match kind {
            ActionKind::Layer { layer, show, fade } => {
                self.command(if *show { Cmd::Show { layer: *layer, fade: *fade } } else { Cmd::Hide { layer: *layer, fade: *fade } }, now);
            }
            ActionKind::Timer { timer, op } => self.command(Cmd::Timer { timer: *timer, op: *op }, now),
            ActionKind::Ppt { op, host, port } => send_ppt(host, *port, op),
            ActionKind::DmxBlackout { fade } => {
                if let Some(d) = &self.dmx {
                    d.blackout(*fade);
                }
            }
            k => {
                if let (Some((look, fade)), Some(d)) = (k.dmx_look(), &self.dmx) {
                    d.look(look, fade);
                }
            }
        }
    }

    /// Commande de couche ou de timer : appliquée ici et envoyée au moteur.
    pub fn command(&mut self, cmd: Cmd, now: Instant) {
        self.rt.apply(&cmd, now);
        self.outbox.push(cmd);
    }

    /// À appeler à chaque image : lance les actions arrivées à échéance. Rend les timers dont le
    /// compte à rebours vient d'arriver à zéro.
    pub fn tick(&mut self, now: Instant) -> Vec<usize> {
        let mut due = Vec::new();
        self.pending.retain(|(t, k)| {
            if *t <= now {
                due.push(k.clone());
                false
            } else {
                true
            }
        });
        for k in due {
            self.run(&k, now);
        }
        self.rt.zero_reached(now)
    }

    /// Des actions attendent encore leur heure.
    #[cfg(test)]
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Annule les actions pas encore parties (arrêt, GO BACK).
    pub fn cancel_pending(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::super::layers::{ExtProject, LayerDef, TimerDef};
    use super::*;

    fn host() -> Host {
        let mut h = Host::default();
        h.command(
            Cmd::Setup(ExtProject {
                layers: vec![LayerDef::default(), LayerDef::default()],
                timers: vec![TimerDef::default()],
            }),
            Instant::now(),
        );
        h.outbox.clear();
        h
    }

    #[test]
    fn couleurs_dmx() {
        let rgb = ActionKind::DmxColor { universe: 1, channel: 10, mode: ColorMode::Rgb, rgb: [10, 20, 30], fade: 0.0 };
        assert_eq!(rgb.dmx_look().unwrap().0, vec![(1, 10, 10), (1, 11, 20), (1, 12, 30)]);
        let rgbw = ActionKind::DmxColor { universe: 2, channel: 1, mode: ColorMode::Rgbw, rgb: [200, 150, 100], fade: 2.0 };
        let (look, fade) = rgbw.dmx_look().unwrap();
        assert_eq!(look, vec![(2, 1, 100), (2, 2, 50), (2, 3, 0), (2, 4, 100)]);
        assert_eq!(fade, 2.0);
        let dim = ActionKind::DmxColor { universe: 1, channel: 5, mode: ColorMode::Dimmer, rgb: [10, 99, 30], fade: 0.0 };
        assert_eq!(dim.dmx_look().unwrap().0, vec![(1, 5, 99)]);
        assert!(ActionKind::DmxBlackout { fade: 0.0 }.dmx_look().is_none());
        let raw = ActionKind::Dmx { look: vec![DmxChan { universe: 3, channel: 7, value: 255 }], fade: 1.0 };
        assert_eq!(raw.dmx_look().unwrap().0, vec![(3, 7, 255)]);
    }

    #[test]
    fn delais_et_annulation() {
        let mut h = host();
        let t0 = Instant::now();
        let actions = vec![
            Action { delay: 0.0, kind: ActionKind::Layer { layer: 0, show: true, fade: Some(0.0) } },
            Action { delay: 2.0, kind: ActionKind::Layer { layer: 1, show: true, fade: Some(0.0) } },
            Action { delay: 5.0, kind: ActionKind::Timer { timer: 0, op: TimerOp::Start } },
        ];
        h.launch(&actions, t0);
        assert!(h.rt.layer_shown(0) && !h.rt.layer_shown(1));
        assert_eq!(h.outbox.len(), 1);
        h.tick(t0 + Duration::from_secs(1));
        assert!(!h.rt.layer_shown(1));
        h.tick(t0 + Duration::from_millis(2100));
        assert!(h.rt.layer_shown(1));
        assert!(!h.rt.timer_running(0) && h.has_pending());
        // GO BACK : ce qui n'est pas encore parti ne partira pas.
        h.cancel_pending();
        h.tick(t0 + Duration::from_secs(6));
        assert!(!h.rt.timer_running(0) && !h.has_pending());
        assert_eq!(h.outbox.len(), 2);
    }

    #[test]
    fn zero_du_timer_remonte() {
        let mut h = host();
        let t0 = Instant::now();
        h.command(Cmd::Timer { timer: 0, op: TimerOp::Set(2.0) }, t0);
        h.command(Cmd::Timer { timer: 0, op: TimerOp::Start }, t0);
        assert!(h.tick(t0 + Duration::from_secs(1)).is_empty());
        assert_eq!(h.tick(t0 + Duration::from_secs(3)), vec![0]);
    }

    #[test]
    fn serialisation_stable() {
        let a = Action { delay: 1.5, kind: ActionKind::DmxColor { universe: 1, channel: 1, mode: ColorMode::Rgbw, rgb: [1, 2, 3], fade: 0.5 } };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Action>(&s).unwrap(), a);
        // Un champ inconnu ou absent ne casse pas la relecture.
        assert_eq!(serde_json::from_str::<Action>("{}").unwrap(), Action::default());
    }

    #[test]
    fn ppt_messages_match_what_pptstar_parses() {
        let m = PptOp::Goto(7).message();
        assert_eq!(m.addr, "/pptstar/goto");
        assert_eq!(m.args, vec![rosc::OscType::Int(7)]);
        assert_eq!(PptOp::Next.message().addr, "/pptstar/next");
        assert!(PptOp::Start(0).message().args.is_empty());
        assert_eq!(PptOp::Start(3).message().args, vec![rosc::OscType::Int(3)]);
        // Un paquet réellement envoyé en local arrive intact.
        let rx = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        send_ppt("127.0.0.1", rx.local_addr().unwrap().port(), &PptOp::Goto(5));
        let mut buf = [0u8; 256];
        let n = rx.recv(&mut buf).unwrap();
        let (_, pkt) = rosc::decoder::decode_udp(&buf[..n]).unwrap();
        assert!(matches!(pkt, rosc::OscPacket::Message(m) if m.addr == "/pptstar/goto"));
    }
}
