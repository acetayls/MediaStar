//! Suivi de JingleStar pour l'onglet « JingleStar » de la tablette.
//!
//! JingleStar décrit son état (modules, pads de jingles, playlist, cues) par OSCQuery : un petit
//! serveur HTTP qui répond en JSON (port OSC + 1 par défaut, voir `OscTarget::query_port`). Un
//! fil l'interroge environ deux fois par seconde et range le résultat dans le hub, que la page
//! lit par `GET /jingle`. Les ordres de la page (`{"c":"js",…}`) repartent en OSC vers JingleStar :
//! l'adresse est fabriquée ici, d'après une liste fermée, jamais prise telle quelle dans la page.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use crate::config::{Config, OscTarget};
use crate::hub::Hub;

/// Plus grand numéro de module ou de jingle accepté dans un ordre de la page.
const MAX_INDEX: u64 = 64;

/// La cible OSC qui désigne JingleStar : celle dont le préfixe est « /jinglestar ».
pub fn target(cfg: &Config) -> Option<(usize, &OscTarget)> {
    cfg.osc.iter().enumerate().find(|(_, t)| {
        t.prefix
            .trim()
            .trim_matches('/')
            .eq_ignore_ascii_case("jinglestar")
    })
}

/// Lance le suivi (un seul fil pour toute la durée du programme).
pub fn start(hub: Arc<Hub>) {
    std::thread::Builder::new()
        .name("jinglestar".into())
        .spawn(move || loop {
            let cfg = hub.cfg();
            let state = match target(&cfg) {
                None => json!({ "ok": false, "none": true }),
                Some((_, t)) => match fetch(t) {
                    Ok(v) => v,
                    Err(e) => json!({ "ok": false, "err": e }),
                },
            };
            hub.set_jingle(state);
            std::thread::sleep(Duration::from_millis(500));
        })
        .expect("thread jinglestar");
}

/// Interroge `/<préfixe>/module` en HTTP/1.0 (réponse lue jusqu'à la fermeture).
fn fetch(t: &OscTarget) -> Result<Value, String> {
    let port = if t.query_port == 0 {
        t.port.saturating_add(1)
    } else {
        t.query_port
    };
    let addr = (t.host.trim(), port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .find(|a| a.is_ipv4())
        .ok_or("adresse introuvable")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(800))
        .map_err(|e| format!("OSCQuery {addr} : {e}"))?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
    let prefix = t.prefix.trim().trim_matches('/');
    let path = if prefix.is_empty() {
        "/module".to_string()
    } else {
        format!("/{prefix}/module")
    };
    s.write_all(
        format!("GET {path} HTTP/1.0\r\nHost: {addr}\r\nAccept: application/json\r\n\r\n")
            .as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    // 4 Mo au plus, et 5 s en tout : un serveur qui répond au goutte-à-goutte ne bloque pas le suivi.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = s.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.len() > 4 << 20 || std::time::Instant::now() > deadline {
            return Err("OSCQuery : réponse trop longue".into());
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or("réponse HTTP incomplète")?;
    let status = head.split_whitespace().nth(1).unwrap_or("");
    if status == "404" {
        return Err("aucun module : le préfixe OSC est-il bien celui de JingleStar ?".into());
    }
    if status != "200" {
        return Err(format!("OSCQuery : HTTP {status}"));
    }
    let tree: Value = serde_json::from_str(body).map_err(|e| format!("OSCQuery : {e}"))?;
    Ok(modules(&tree))
}

/// Valeur d'une feuille OSCQuery, en suivant les dossiers de `path`.
fn leaf<'a>(node: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = node;
    for seg in path {
        cur = cur.get("CONTENTS")?.get(*seg)?;
    }
    cur.get("VALUE")?.get(0)
}

fn text(node: &Value, path: &[&str]) -> String {
    leaf(node, path)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn num(node: &Value, path: &[&str]) -> f64 {
    leaf(node, path).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Booléen : OSCQuery donne `true`/`false`, ou 0/1 selon l'appli.
fn flag(node: &Value, path: &[&str]) -> bool {
    match leaf(node, path) {
        Some(Value::Bool(b)) => *b,
        Some(v) => v.as_f64().is_some_and(|n| n != 0.0),
        None => false,
    }
}

/// Nœud « /module » de JingleStar → ce que la page affiche. Les modules Texte n'ont rien à piloter.
pub fn modules(tree: &Value) -> Value {
    let mut keys: Vec<(u64, &String)> = tree
        .get("CONTENTS")
        .and_then(Value::as_object)
        .map(|o| {
            o.keys()
                .filter_map(|k| k.parse::<u64>().ok().map(|n| (n, k)))
                .collect()
        })
        .unwrap_or_default();
    keys.sort();
    let mut out = Vec::new();
    for (n, key) in keys {
        let m = &tree["CONTENTS"][key.as_str()];
        let mode = text(m, &["mode"]);
        let mut o =
            json!({ "n": n, "name": text(m, &["name"]), "mode": mode, "vol": num(m, &["volume"]) });
        match mode.as_str() {
            "jingle" => {
                let mut slots: Vec<(u64, &String)> = m
                    .pointer("/CONTENTS/jingle/CONTENTS")
                    .and_then(Value::as_object)
                    .map(|o| {
                        o.keys()
                            .filter_map(|k| k.parse::<u64>().ok().map(|n| (n, k)))
                            .collect()
                    })
                    .unwrap_or_default();
                slots.sort();
                let jingles: Vec<Value> = slots
                    .into_iter()
                    .map(|(s, k)| {
                        let p = ["jingle", k.as_str()];
                        let at = |leaf_name: &'static str| [p[0], p[1], leaf_name];
                        json!({
                            "s": s,
                            "name": text(m, &at("name")),
                            "color": text(m, &at("color")),
                            "on": flag(m, &at("playing")),
                            "p": num(m, &at("progress")),
                            "r": num(m, &at("remaining")),
                        })
                    })
                    .collect();
                o["jingles"] = json!(jingles);
            }
            "playlist" => {
                o["pl"] = json!({
                    "title": text(m, &["playlist", "title"]),
                    "tracks": num(m, &["playlist", "tracks"]),
                    "track": num(m, &["playlist", "track"]),
                    "on": flag(m, &["playlist", "playing"]),
                    "paused": flag(m, &["playlist", "paused"]),
                    "shuffle": flag(m, &["playlist", "shuffle"]),
                    "loop": flag(m, &["playlist", "loop"]),
                    "p": num(m, &["playlist", "progress"]),
                    "r": num(m, &["playlist", "remaining"]),
                });
            }
            "go" => {
                o["cue"] = json!({
                    "name": text(m, &["cue", "name"]),
                    "count": num(m, &["cue", "count"]),
                    "playing": num(m, &["cue", "playing"]),
                    "playing_name": text(m, &["cue", "playing_name"]),
                    "paused": flag(m, &["cue", "paused"]),
                    "p": num(m, &["cue", "progress"]),
                    "r": num(m, &["cue", "remaining"]),
                });
            }
            _ => continue,
        }
        out.push(o);
    }
    json!({ "ok": true, "modules": out })
}

/// Adresse OSC (sans préfixe) d'un ordre de la page, ou `None` s'il n'est pas dans la liste.
/// `module` : numéro compté à partir de 1 ; 0 pour un ordre qui vise toute l'appli.
pub fn address(module: u64, action: &str) -> Option<String> {
    if action == "stop_all" {
        return Some("stop_all".into());
    }
    if module == 0 || module > MAX_INDEX {
        return None;
    }
    let ok = match action.split('/').collect::<Vec<_>>().as_slice() {
        ["stop"] | ["go"] => true,
        ["cue", "next" | "previous" | "pause"] => true,
        ["playlist", "play" | "stop" | "pause" | "next" | "previous" | "shuffle" | "loop" | "track"] => {
            true
        }
        ["jingle", s, "toggle" | "play" | "stop"] => {
            s.parse::<u64>().is_ok_and(|s| (1..=MAX_INDEX).contains(&s))
        }
        _ => false,
    };
    ok.then(|| format!("module/{module}/{action}"))
}

/// Ordre venu de la page : `{"c":"js","m":module,"a":action,"v":valeur}` (`v` : booléen pour
/// shuffle et loop, numéro de morceau pour track).
pub fn command(hub: &Hub, v: &Value) {
    let cfg = hub.cfg();
    let Some((_, t)) = target(&cfg) else { return };
    let action = v.get("a").and_then(Value::as_str).unwrap_or("");
    let module = v.get("m").and_then(Value::as_u64).unwrap_or(0);
    let Some(addr) = address(module, action) else {
        return;
    };
    let args: Vec<Value> = match (action.rsplit('/').next(), v.get("v")) {
        (Some("shuffle" | "loop"), Some(Value::Bool(b))) => vec![Value::Bool(*b)],
        (Some("track"), Some(n)) if n.as_u64().is_some_and(|n| (1..=9999).contains(&n)) => {
            vec![n.clone()]
        }
        (Some("shuffle" | "loop" | "track"), _) => return,
        _ => vec![],
    };
    if let Err(e) = crate::osc::send(t, &addr, &args) {
        crate::journal::warn(&format!("OSC vers {} : {e}", t.name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_autorisees() {
        assert_eq!(address(0, "stop_all").as_deref(), Some("stop_all"));
        assert_eq!(
            address(2, "playlist/pause").as_deref(),
            Some("module/2/playlist/pause")
        );
        assert_eq!(
            address(1, "jingle/3/toggle").as_deref(),
            Some("module/1/jingle/3/toggle")
        );
        assert_eq!(address(1, "cue/next").as_deref(), Some("module/1/cue/next"));
        assert_eq!(address(0, "go"), None, "un module est obligatoire");
        assert_eq!(address(65, "go"), None);
        assert_eq!(address(1, "jingle/0/toggle"), None);
        assert_eq!(address(1, "jingle/x/toggle"), None);
        assert_eq!(address(1, "../volume"), None);
        assert_eq!(address(1, "mode"), None);
        assert_eq!(address(1, "playlist/pause/extra"), None);
    }

    #[test]
    fn arbre_de_modules() {
        let tree = json!({ "CONTENTS": {
            "1": { "CONTENTS": {
                "name": { "VALUE": ["Jingles"] }, "mode": { "VALUE": ["jingle"] }, "volume": { "VALUE": [-3.0] },
                "jingle": { "CONTENTS": {
                    "1": { "CONTENTS": { "name": { "VALUE": ["Applaus"] }, "color": { "VALUE": ["#ff0000"] }, "playing": { "VALUE": [true] }, "progress": { "VALUE": [0.5] }, "remaining": { "VALUE": [4.2] } } },
                    "2": { "CONTENTS": { "name": { "VALUE": [""] }, "playing": { "VALUE": [false] } } },
                } },
            } },
            "2": { "CONTENTS": { "name": { "VALUE": ["Musique"] }, "mode": { "VALUE": ["playlist"] }, "volume": { "VALUE": [0.0] },
                "playlist": { "CONTENTS": { "title": { "VALUE": ["Morceau"] }, "playing": { "VALUE": [false] }, "paused": { "VALUE": [true] }, "shuffle": { "VALUE": [false] }, "loop": { "VALUE": [true] }, "tracks": { "VALUE": [12] } } } } },
            "3": { "CONTENTS": { "name": { "VALUE": ["Notes"] }, "mode": { "VALUE": ["text"] } } },
        } });
        let v = modules(&tree);
        let m = v["modules"].as_array().unwrap();
        assert_eq!(m.len(), 2, "le module Texte est ignoré");
        assert_eq!(m[0]["jingles"][0]["name"], "Applaus");
        assert_eq!(m[0]["jingles"][0]["on"], true);
        assert_eq!(m[0]["jingles"][1]["name"], "");
        assert_eq!(m[1]["pl"]["title"], "Morceau");
        assert_eq!(m[1]["pl"]["paused"], true);
        assert_eq!(m[1]["pl"]["loop"], true);
        assert_eq!(m[1]["pl"]["tracks"], 12.0);
    }
}
