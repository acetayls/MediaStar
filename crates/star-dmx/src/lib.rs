//! Sortie DMX : on envoie des valeurs de canaux (1 à 512 par univers), pas de projecteurs.
//!
//! - **Art-Net** (UDP 6454) et **sACN / E1.31** (UDP 5568, multidiffusion ou adresse donnée) ;
//! - **USB** : interface « DMX USB Pro » d'Enttec et compatibles (DMXking…), par port série.
//!
//! [`Dmx`] tourne dans son propre fil à 30 images par seconde : on lui donne des « looks »
//! (valeurs à atteindre) avec une durée de fondu, il envoie en continu (un récepteur DMX attend
//! un flux régulier). Les paquets sont construits par des fonctions pures, testées.

pub mod packet;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CHANNELS: usize = 512;
/// Images par seconde envoyées.
pub const RATE: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Protocol {
    #[default]
    ArtNet,
    Sacn,
    /// Enttec DMX USB Pro et compatibles (port série).
    Usb,
}

/// Où part un univers de CueStar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    /// Numéro de l'univers côté CueStar (1 à 64) : celui qu'on écrit dans les cues.
    pub universe: u16,
    pub protocol: Protocol,
    /// Art-Net : numéro d'univers sur le réseau (0 à 32767, « Port-Address »). sACN : 1 à 63999.
    pub wire_universe: u16,
    /// Adresse IPv4 du récepteur ; vide : diffusion générale (Art-Net) ou multidiffusion (sACN).
    pub address: String,
    /// Port UDP, sinon celui du protocole (6454 ou 5568).
    pub port: Option<u16>,
    /// USB : nom du port série (« COM3 », « /dev/ttyUSB0 », « /dev/cu.usbserial-… »).
    pub serial: String,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            universe: 1,
            protocol: Protocol::ArtNet,
            wire_universe: 0,
            address: String::new(),
            port: None,
            serial: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub outputs: Vec<Output>,
    /// Nom de la source annoncée (sACN, Art-Net).
    pub name: String,
}

/// Valeurs à atteindre : (univers, canal 1 à 512, valeur).
pub type Look = Vec<(u16, u16, u8)>;

enum Msg {
    Look(Look, f32),
    /// Tous les canaux à 0, avec un fondu.
    Blackout(f32),
    Config(Config),
    Stop,
}

/// État partagé, lu par la régie (affichage des valeurs, erreurs).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// Valeurs envoyées à l'instant, par univers CueStar.
    pub values: HashMap<u16, Vec<u8>>,
    /// Dernière erreur d'envoi par sortie (vide si tout va bien).
    pub errors: Vec<String>,
    pub packets: u64,
}

pub struct Dmx {
    tx: Sender<Msg>,
    pub status: Arc<Mutex<Status>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Dmx {
    pub fn start(cfg: Config) -> Self {
        let (tx, rx) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let st = status.clone();
        let thread = std::thread::Builder::new()
            .name("dmx".into())
            .spawn(move || run(rx, cfg, st))
            .ok();
        Self { tx, status, thread }
    }

    /// Nouvelle sortie réglée (sockets et ports série rouverts).
    pub fn configure(&self, cfg: Config) {
        let _ = self.tx.send(Msg::Config(cfg));
    }

    /// Amène les canaux de `look` à leur valeur en `secs` secondes (0 : tout de suite). Les
    /// autres canaux ne bougent pas.
    pub fn look(&self, look: Look, secs: f32) {
        let _ = self.tx.send(Msg::Look(look, secs.max(0.0)));
    }

    /// Tous les canaux à 0.
    pub fn blackout(&self, secs: f32) {
        let _ = self.tx.send(Msg::Blackout(secs.max(0.0)));
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for Dmx {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Canal en train de passer d'une valeur à une autre.
#[derive(Clone, Copy)]
struct Fade {
    from: f32,
    to: f32,
    start: Instant,
    secs: f32,
}

/// Univers : valeurs courantes (flottantes) et fondus en cours.
#[derive(Default)]
struct Universe {
    now: Vec<f32>,
    fades: HashMap<usize, Fade>,
}

impl Universe {
    fn new() -> Self {
        Self {
            now: vec![0.0; CHANNELS],
            fades: HashMap::new(),
        }
    }

    fn set(&mut self, ch: usize, to: u8, secs: f32, at: Instant) {
        if ch >= CHANNELS {
            return;
        }
        if secs <= 0.0 {
            self.now[ch] = to as f32;
            self.fades.remove(&ch);
        } else {
            self.fades.insert(
                ch,
                Fade {
                    from: self.now[ch],
                    to: to as f32,
                    start: at,
                    secs,
                },
            );
        }
    }

    fn step(&mut self, at: Instant) {
        let now = &mut self.now;
        self.fades.retain(|&ch, f| {
            let k = (at.saturating_duration_since(f.start).as_secs_f32() / f.secs).clamp(0.0, 1.0);
            now[ch] = f.from + (f.to - f.from) * k;
            k < 1.0
        });
    }

    fn bytes(&self) -> Vec<u8> {
        self.now.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect()
    }
}

/// Une sortie ouverte.
enum Sink {
    Udp { sock: UdpSocket, to: SocketAddr, protocol: Protocol, wire: u16 },
    Serial(Box<dyn serialport::SerialPort>),
    Failed,
}

fn open(o: &Output) -> (Sink, Option<String>) {
    match o.protocol {
        Protocol::ArtNet | Protocol::Sacn => {
            let port = o.port.unwrap_or(if o.protocol == Protocol::ArtNet { 6454 } else { 5568 });
            let ip: Ipv4Addr = if o.address.trim().is_empty() {
                if o.protocol == Protocol::ArtNet {
                    Ipv4Addr::BROADCAST
                } else {
                    packet::sacn_multicast(o.wire_universe)
                }
            } else {
                match o.address.trim().parse() {
                    Ok(a) => a,
                    Err(_) => return (Sink::Failed, Some(format!("adresse invalide « {} »", o.address))),
                }
            };
            match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) {
                Ok(sock) => {
                    let _ = sock.set_broadcast(true);
                    let _ = sock.set_multicast_ttl_v4(8);
                    (
                        Sink::Udp { sock, to: SocketAddr::from((ip, port)), protocol: o.protocol, wire: o.wire_universe },
                        None,
                    )
                }
                Err(e) => (Sink::Failed, Some(format!("socket : {e}"))),
            }
        }
        Protocol::Usb => {
            if o.serial.trim().is_empty() {
                return (Sink::Failed, Some("port série non choisi".into()));
            }
            match serialport::new(o.serial.trim(), 57_600).timeout(Duration::from_millis(100)).open() {
                Ok(p) => (Sink::Serial(p), None),
                Err(e) => (Sink::Failed, Some(format!("{} : {e}", o.serial))),
            }
        }
    }
}

fn send(sink: &mut Sink, data: &[u8], seq: u8, name: &str) -> Result<(), String> {
    match sink {
        Sink::Udp { sock, to, protocol, wire } => {
            let pkt = if *protocol == Protocol::ArtNet {
                packet::artnet(*wire, seq, data)
            } else {
                packet::sacn(*wire, seq, name, data)
            };
            sock.send_to(&pkt, *to).map(|_| ()).map_err(|e| e.to_string())
        }
        Sink::Serial(p) => {
            use std::io::Write;
            p.write_all(&packet::enttec_pro(data)).map_err(|e| e.to_string())
        }
        Sink::Failed => Ok(()),
    }
}

fn run(rx: Receiver<Msg>, mut cfg: Config, status: Arc<Mutex<Status>>) {
    let mut universes: HashMap<u16, Universe> = HashMap::new();
    let mut sinks: Vec<(u16, Sink)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut seq: u8 = 0;
    let mut packets = 0u64;
    let mut reopen = true;
    let period = Duration::from_millis(1000 / RATE);
    let mut next = Instant::now();
    loop {
        while let Ok(m) = rx.try_recv() {
            let at = Instant::now();
            match m {
                Msg::Stop => return,
                Msg::Config(c) => {
                    cfg = c;
                    reopen = true;
                }
                Msg::Look(look, secs) => {
                    for (u, ch, v) in look {
                        if (1..=CHANNELS as u16).contains(&ch) {
                            universes.entry(u).or_insert_with(Universe::new).set(ch as usize - 1, v, secs, at);
                        }
                    }
                }
                Msg::Blackout(secs) => {
                    for u in universes.values_mut() {
                        for ch in 0..CHANNELS {
                            u.set(ch, 0, secs, at);
                        }
                    }
                }
            }
        }
        if reopen {
            reopen = false;
            sinks.clear();
            errors.clear();
            if cfg.enabled {
                for o in &cfg.outputs {
                    let (sink, err) = open(o);
                    errors.push(err.map(|e| format!("univers {} : {e}", o.universe)).unwrap_or_default());
                    sinks.push((o.universe, sink));
                }
            }
        }
        let at = Instant::now();
        for u in universes.values_mut() {
            u.step(at);
        }
        seq = if seq == 255 { 1 } else { seq + 1 };
        let name = if cfg.name.is_empty() { "CueStar Extended" } else { cfg.name.as_str() };
        for (i, (uni, sink)) in sinks.iter_mut().enumerate() {
            let data = universes.get(uni).map(|u| u.bytes()).unwrap_or_else(|| vec![0; CHANNELS]);
            match send(sink, &data, seq, name) {
                Ok(()) => {
                    if !matches!(sink, Sink::Failed) {
                        packets += 1;
                        if errors.get(i).is_some_and(|e| !e.is_empty() && e.contains("envoi")) {
                            errors[i].clear();
                        }
                    }
                }
                Err(e) => {
                    if let Some(slot) = errors.get_mut(i) {
                        *slot = format!("univers {uni} : envoi : {e}");
                    }
                }
            }
        }
        if let Ok(mut s) = status.lock() {
            s.values = universes.iter().map(|(k, v)| (*k, v.bytes())).collect();
            s.errors = errors.iter().filter(|e| !e.is_empty()).cloned().collect();
            s.packets = packets;
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}

/// RGB vers RGBW : le blanc commun aux trois couleurs passe sur le canal blanc.
pub fn rgb_to_rgbw(r: u8, g: u8, b: u8) -> (u8, u8, u8, u8) {
    let w = r.min(g).min(b);
    (r - w, g - w, b - w, w)
}

/// Liste des ports série vus par le système (vide si la liste n'est pas disponible).
pub fn serial_ports() -> Vec<String> {
    serialport::available_ports()
        .map(|v| v.into_iter().map(|p| p.port_name).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(rx: &UdpSocket, pred: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
        let mut buf = [0u8; 2048];
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) {
            if let Ok(n) = rx.recv(&mut buf) {
                if pred(&buf[..n]) {
                    return Some(buf[..n].to_vec());
                }
            }
        }
        None
    }

    fn receiver() -> (UdpSocket, u16) {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let p = s.local_addr().unwrap().port();
        (s, p)
    }

    #[test]
    fn artnet_de_bout_en_bout_avec_fondu() {
        let (rx, port) = receiver();
        let dmx = Dmx::start(Config {
            enabled: true,
            outputs: vec![Output { universe: 1, wire_universe: 3, address: "127.0.0.1".into(), port: Some(port), ..Default::default() }],
            name: String::new(),
        });
        dmx.look(vec![(1, 1, 255), (1, 2, 100)], 0.0);
        let p = wait_for(&rx, |p| p.len() == 18 + 512 && p[18] == 255).expect("paquet Art-Net");
        assert_eq!(&p[..8], b"Art-Net\0");
        assert_eq!(u16::from_le_bytes([p[8], p[9]]), 0x5000);
        assert_eq!(u16::from_le_bytes([p[14], p[15]]), 3);
        assert_eq!(p[19], 100);
        // Fondu vers 0 en 0,5 s : on voit passer une valeur intermédiaire, puis 0.
        dmx.look(vec![(1, 1, 0)], 0.5);
        let mid = wait_for(&rx, |p| p.len() > 18 && p[18] > 20 && p[18] < 235);
        assert!(mid.is_some(), "pas de valeur intermédiaire");
        assert!(wait_for(&rx, |p| p.len() > 18 && p[18] == 0).is_some());
        assert_eq!(dmx.status().values[&1][1], 100);
    }

    #[test]
    fn sacn_de_bout_en_bout() {
        let (rx, port) = receiver();
        let dmx = Dmx::start(Config {
            enabled: true,
            outputs: vec![Output { universe: 2, protocol: Protocol::Sacn, wire_universe: 7, address: "127.0.0.1".into(), port: Some(port), ..Default::default() }],
            name: "Essai".into(),
        });
        dmx.look(vec![(2, 10, 200)], 0.0);
        let p = wait_for(&rx, |p| p.len() == 638 && p[125 + 10] == 200).expect("paquet sACN");
        assert_eq!(&p[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(u16::from_be_bytes([p[113], p[114]]), 7);
        assert_eq!(&p[44..49], b"Essai");
    }

    #[test]
    fn config_invalide_signalee_sans_planter() {
        let dmx = Dmx::start(Config {
            enabled: true,
            outputs: vec![Output { address: "pas une adresse".into(), ..Default::default() }, Output { universe: 2, protocol: Protocol::Usb, serial: "COM_INEXISTANT".into(), ..Default::default() }],
            name: String::new(),
        });
        let t0 = Instant::now();
        while dmx.status().errors.len() < 2 && t0.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(dmx.status().errors.len(), 2, "{:?}", dmx.status().errors);
    }

    #[test]
    fn rgbw() {
        assert_eq!(rgb_to_rgbw(255, 255, 255), (0, 0, 0, 255));
        assert_eq!(rgb_to_rgbw(255, 128, 0), (255, 128, 0, 0));
        assert_eq!(rgb_to_rgbw(200, 150, 100), (100, 50, 0, 100));
    }
}
