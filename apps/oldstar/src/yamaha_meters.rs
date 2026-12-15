//! Vu-mètres des voies d'entrée des Yamaha CL/QL, par le protocole de CL/QL Editor (TCP 50000).
//!
//! Le protocole texte (TCP 49280, voir `yamaha.rs`) ne donne que les vu-mètres des mix. Ceux des
//! voies viennent d'un second flux, celui qu'utilise CL/QL Editor : des messages SysEx
//! `F0 43 10 3E 19 21 <bloc> 7F 00 <données> F7`, envoyés par la console une dizaine de fois par
//! seconde après une demande `F0 43 30 3E 19 21 <bloc> 7F 00 00 58 F7`, à renouveler toutes les
//! quelques secondes. Aucune ouverture de session n'est nécessaire (essai sur une QL1 V5.91a, le
//! 15/12/2026, capture dans docs/tests/2026-12-15-consoles.md).
//!
//! Bloc 0 : 10 octets par voie, dans l'ordre des voies (voie 1 = premier enregistrement) : 8
//! échantillons de niveau puis 2 octets d'état. Niveau ≈ 127 + 4/3 × dBFS (0 dBFS = 127,
//! -12 dB = 111, -24 dB = 95, silence = 0).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::MeterMode;
use crate::hub::Hub;

const PORT: u16 = 50000;
/// Demande des vu-mètres du bloc 0 (voies d'entrée).
const REQUEST: [u8; 12] = [
    0xf0, 0x43, 0x30, 0x3e, 0x19, 0x21, 0x00, 0x7f, 0x00, 0x00, 0x58, 0xf7,
];
/// La console arrête le flux au bout de quelques secondes sans nouvelle demande.
const RENEW: Duration = Duration::from_secs(4);
const RECORD: usize = 10;
/// Échelle de la barre : -60 dBFS (47) à 0 dBFS (127).
const FLOOR: f32 = 47.0;
const FULL: f32 = 127.0;

pub fn start(hub: Arc<Hub>) {
    std::thread::Builder::new()
        .name("yamaha-vumetres".into())
        .spawn(move || run(hub))
        .expect("thread yamaha-vumetres");
}

/// Barre de 0 à 100 pour un niveau brut de la console.
fn percent(raw: u8) -> u8 {
    (((raw as f32 - FLOOR) / (FULL - FLOOR)).clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Barres des `channels` premières voies d'après les données d'un bloc 0.
fn inputs(data: &[u8], channels: usize) -> Vec<u8> {
    data.chunks(RECORD)
        .take(channels)
        .filter(|r| r.len() == RECORD)
        .map(|r| percent(r[..8].iter().copied().max().unwrap_or(0)))
        .collect()
}

/// Sort du tampon les messages SysEx complets (de F0 à F7), en jetant les morceaux coupés.
fn take_messages(buf: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let Some(start) = buf.iter().position(|b| *b == 0xf0) else {
            buf.clear();
            return out;
        };
        buf.drain(..start);
        match buf.iter().skip(1).position(|b| *b == 0xf0 || *b == 0xf7) {
            Some(i) if buf[i + 1] == 0xf7 => out.push(buf.drain(..=i + 1).collect()),
            // Un autre début de message avant la fin : celui-ci était coupé.
            Some(i) => {
                buf.drain(..=i);
            }
            None => return out,
        }
    }
}

fn run(hub: Arc<Hub>) {
    let mut logged = false;
    loop {
        let cfg = hub.cfg();
        let y = &cfg.yamaha;
        let status = hub.yamaha_status();
        let wanted = matches!(cfg.console, crate::config::ConsoleKind::Yamaha)
            && y.enabled
            && y.meters.mode != MeterMode::Off
            && status.connected
            && !crate::config::is_dm3(&y.model, &status.model);
        if !wanted {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        let target = format!("{}:{}", y.host.trim(), PORT);
        let stream = target
            .to_socket_addrs()
            .ok()
            .and_then(|mut a| a.next())
            .and_then(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok());
        match stream {
            Some(s) => {
                logged = false;
                crate::journal::info(&format!("Vu-mètres des voies : flux ouvert ({target})"));
                let err = session(&hub, s, y.channels as usize);
                crate::journal::warn(&format!("Vu-mètres des voies : flux fermé ({err})"));
            }
            None if !logged => {
                logged = true;
                crate::journal::warn(&format!(
                    "Vu-mètres des voies : {target} injoignable (console occupée par un éditeur ?)"
                ));
            }
            None => {}
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn session(hub: &Hub, mut stream: TcpStream, channels: usize) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
    let _ = stream.set_nodelay(true);
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut asked = Instant::now() - RENEW;
    loop {
        // Console, config ou connexion texte changées : on repart de zéro.
        let cfg = hub.cfg();
        if !cfg.yamaha.enabled
            || cfg.yamaha.meters.mode == MeterMode::Off
            || !hub.yamaha_status().connected
        {
            return "arrêt demandé".into();
        }
        if asked.elapsed() >= RENEW {
            if let Err(e) = stream.write_all(&REQUEST) {
                return e.to_string();
            }
            asked = Instant::now();
        }
        match stream.read(&mut chunk) {
            Ok(0) => return "fermé par la console".into(),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return e.to_string(),
        }
        // Un éditeur qui parle sans rien lire ne doit pas faire grossir le tampon.
        if buf.len() > 1 << 20 {
            buf.clear();
        }
        for m in take_messages(&mut buf) {
            // F0 43 10 3E 19 21 <bloc> 7F 00 <données> F7
            if m.len() > 10 && m[1..6] == [0x43, 0x10, 0x3e, 0x19, 0x21] && m[6] == 0 {
                let v = inputs(&m[9..m.len() - 1], channels);
                if !v.is_empty() {
                    hub.set_meters(Some((0, v)), None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niveaux() {
        assert_eq!(percent(0), 0);
        assert_eq!(percent(127), 100);
        // -12 dBFS (111) : environ 80 %, -24 dBFS (95) : 60 %.
        assert_eq!(percent(111), 80);
        assert_eq!(percent(95), 60);
    }

    #[test]
    fn voies_d_un_bloc() {
        // Voie 1 muette, voie 2 à -24 dBFS (échantillons 0x5f).
        let mut d = vec![0, 0, 0, 0, 0, 0, 0, 0, 0x33, 0x7e];
        d.extend([0x5f, 0x5f, 0x5e, 0x5f, 0x5f, 0x5f, 0x5f, 0x5f, 0x7e, 0x7e]);
        d.extend([0; 10]);
        assert_eq!(inputs(&d, 2), vec![0, 60]);
        assert_eq!(inputs(&d, 40).len(), 3);
    }

    #[test]
    fn messages_coupes_et_colles() {
        let mut b = vec![0xf0, 0x43, 0x10, 0x01];
        // Message coupé (pas de F7), puis un message entier, puis un début de message.
        b.extend([
            0xf0, 0x43, 0x10, 0x3e, 0x19, 0x21, 0x00, 0x7f, 0x00, 1, 2, 0xf7,
        ]);
        b.extend([0xf0, 0x43]);
        let m = take_messages(&mut b);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0][6], 0);
        assert_eq!(b, vec![0xf0, 0x43]);
    }
}
