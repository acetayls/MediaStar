//! OSC de pptStar, sur le serveur commun de `star-remote` (UDP, OSCQuery, mDNS).
//!
//! Adresses (préfixe `/pptstar` par défaut) :
//! `open <chemin>`, `start [n]`, `stop`, `next`, `prev`, `first`, `last`, `goto <n>`.
//! Retour d'état aux abonnés (`<préfixe>/subscribe`) : `connected`, `running`, `slide`, `total`,
//! `file`, `error`.

use crate::ppt::{Cmd, State};
use rosc::{OscMessage, OscType};
use serde_json::{json, Value};
use star_remote::osc::{insert, leaf, normalize_prefix, root, trigger_leaf, ACCESS_READ, ACCESS_WRITE};

/// Commande portée par un message, `Ok(None)` s'il ne nous concerne pas.
pub fn parse(prefix: &str, m: &OscMessage) -> Result<Option<Cmd>, String> {
    let p = normalize_prefix(prefix);
    let Some(rest) = m.addr.strip_prefix(&p) else {
        return Ok(None);
    };
    let int = || -> Option<i32> {
        match m.args.first()? {
            OscType::Int(v) => Some(*v),
            OscType::Long(v) => i32::try_from(*v).ok(),
            OscType::Float(v) if v.is_finite() => Some(v.round() as i32),
            OscType::Double(v) if v.is_finite() => Some(v.round() as i32),
            OscType::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    };
    Ok(match rest {
        "/open" => match m.args.first() {
            Some(OscType::String(s)) if !s.trim().is_empty() => Some(Cmd::Open(s.trim().to_string())),
            _ => return Err("open : chemin attendu".into()),
        },
        "/start" => Some(Cmd::Start(int().filter(|n| *n >= 1))),
        "/stop" => Some(Cmd::Stop),
        "/next" => Some(Cmd::Next),
        "/prev" => Some(Cmd::Prev),
        "/first" => Some(Cmd::First),
        "/last" => Some(Cmd::Last),
        "/goto" => match int() {
            Some(n) if n >= 1 => Some(Cmd::Goto(n)),
            _ => return Err("goto : numéro de diapo (1 ou plus) attendu".into()),
        },
        _ => None,
    })
}

/// Arborescence OSCQuery.
pub fn tree(prefix: &str, s: &State) -> Value {
    let p = normalize_prefix(prefix);
    let mut r = root("pptStar");
    let mut add = |path: &str, node: Value| insert(&mut r, &format!("{p}/{path}"), node);
    add("open", leaf("s", ACCESS_WRITE, "Ouvre une présentation (chemin complet)", None, None));
    add("start", leaf("i", ACCESS_WRITE, "Lance le diaporama, à partir de la diapo n (sans valeur : la première)", None, None));
    for (a, d) in [
        ("stop", "Arrête le diaporama"),
        ("next", "Diapo ou animation suivante"),
        ("prev", "Diapo ou animation précédente"),
        ("first", "Première diapo"),
        ("last", "Dernière diapo"),
    ] {
        add(a, trigger_leaf(d));
    }
    add("goto", leaf("i", ACCESS_WRITE, "Va à la diapo n", None, None));
    add("connected", leaf("T", ACCESS_READ, "PowerPoint répond", None, None));
    add("running", leaf("i", ACCESS_READ, "1 : diaporama en cours", Some(json!(s.running as i32)), None));
    add("slide", leaf("i", ACCESS_READ, "Diapo à l'écran (0 : aucune)", Some(json!(s.slide)), None));
    add("total", leaf("i", ACCESS_READ, "Nombre de diapos", Some(json!(s.total)), None));
    add("file", leaf("s", ACCESS_READ, "Présentation active", Some(json!(s.file)), None));
    add("error", leaf("s", ACCESS_READ, "Dernière erreur", Some(json!(s.error)), None));
    r
}

/// Retour d'état envoyé aux abonnés.
pub fn feedback(prefix: &str, s: &State) -> Vec<OscMessage> {
    let p = normalize_prefix(prefix);
    let m = |a: &str, v: OscType| OscMessage {
        addr: format!("{p}/{a}"),
        args: vec![v],
    };
    vec![
        m("connected", OscType::Bool(s.connected)),
        m("running", OscType::Int(s.running as i32)),
        m("slide", OscType::Int(s.slide)),
        m("total", OscType::Int(s.total)),
        m("file", OscType::String(s.file.clone())),
        m("error", OscType::String(s.error.clone())),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(addr: &str, args: Vec<OscType>) -> OscMessage {
        OscMessage { addr: addr.into(), args }
    }

    #[test]
    fn commandes() {
        let p = "/pptstar";
        assert_eq!(parse(p, &msg("/pptstar/next", vec![])), Ok(Some(Cmd::Next)));
        assert_eq!(parse(p, &msg("/pptstar/goto", vec![OscType::Int(7)])), Ok(Some(Cmd::Goto(7))));
        assert_eq!(parse(p, &msg("/pptstar/goto", vec![OscType::Float(3.0)])), Ok(Some(Cmd::Goto(3))));
        assert!(parse(p, &msg("/pptstar/goto", vec![OscType::Int(0)])).is_err());
        assert_eq!(parse(p, &msg("/pptstar/start", vec![])), Ok(Some(Cmd::Start(None))));
        assert_eq!(parse(p, &msg("/pptstar/start", vec![OscType::Int(4)])), Ok(Some(Cmd::Start(Some(4)))));
        assert_eq!(
            parse(p, &msg("/pptstar/open", vec![OscType::String(r"C:\a b\c.pptx".into())])),
            Ok(Some(Cmd::Open(r"C:\a b\c.pptx".into())))
        );
        assert!(parse(p, &msg("/pptstar/open", vec![])).is_err());
        // Autre application, autre adresse : ignoré.
        assert_eq!(parse(p, &msg("/cuestar/next", vec![])), Ok(None));
        assert_eq!(parse(p, &msg("/pptstar/inconnu", vec![])), Ok(None));
        // Préfixe personnalisé, avec ou sans barre.
        assert_eq!(parse("salle2", &msg("/salle2/last", vec![])), Ok(Some(Cmd::Last)));
    }
}
