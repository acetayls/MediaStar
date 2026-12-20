//! Commande OSC de CueStar, sur le serveur commun de `star_remote::osc` (repris de
//! JingleStar) : mêmes adresses que le Diaporama d'origine (préfixe `/diaporama` accepté
//! aussi), plus la Cuelist (et les adresses de l'ancien Lecteur) et le noir général. En option : description OSCQuery
//! de l'état courant et annonce mDNS ; « <préfixe>/subscribe » abonne au retour d'état.

use rosc::{OscMessage, OscType};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use star_remote::osc::{
    bool_type, insert, leaf, trigger_leaf, ServerConfig, ACCESS_READ, ACCESS_RW, ACCESS_WRITE,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OscSettings {
    pub enabled: bool,
    pub port: u16,
    /// Vrai : écoute sur le réseau ; faux : seulement depuis ce PC (127.0.0.1).
    pub network: bool,
    /// Préfixe de toutes les adresses.
    pub prefix: String,
    /// Serveur HTTP OSCQuery qui décrit les adresses et l'état courant.
    pub oscquery: bool,
    pub oscquery_port: u16,
    /// Annonce mDNS (Bonjour) pour la découverte automatique.
    pub zeroconf: bool,
    /// Nom annoncé sur le réseau.
    pub name: String,
    /// Version des réglages par défaut déjà appliqués à ce fichier (voir [`OscSettings::load`]).
    #[serde(skip_serializing_if = "is_zero")]
    pub rev: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// Réglages par défaut en vigueur : OSC, écoute réseau, OSCQuery et annonce mDNS allumés, pour
/// que Companion (ou une autre régie) trouve CueStar et lise son état sans réglage.
const DEFAULTS_REV: u32 = 1;

impl Default for OscSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 9010,
            network: true,
            prefix: "/cuestar".into(),
            oscquery: true,
            oscquery_port: 9011,
            zeroconf: true,
            name: "CueStar Extended".into(),
            rev: 0,
        }
    }
}

pub(crate) fn settings_path() -> Option<std::path::PathBuf> {
    crate::project::APP.config_file("osc.json")
}

impl OscSettings {
    /// Réglages OSC de cette machine. Une fois, les réglages d'avant CueStar 0.0.2 passent aux
    /// nouveaux réglages par défaut (OSC, réseau, OSCQuery, mDNS allumés) ; ensuite les choix de
    /// l'utilisateur sont gardés.
    pub fn load() -> Self {
        let mut s: Self = settings_path()
            .and_then(|p| star_core::prefs::load(&p))
            .unwrap_or_default();
        if s.upgrade() {
            s.save();
        }
        s
    }

    /// Applique les réglages par défaut d'une version plus récente ; vrai si quelque chose a changé.
    fn upgrade(&mut self) -> bool {
        if self.rev >= DEFAULTS_REV {
            return false;
        }
        self.enabled = true;
        self.network = true;
        self.oscquery = true;
        self.zeroconf = true;
        self.rev = DEFAULTS_REV;
        true
    }
    pub fn save(&self) {
        if let Some(p) = settings_path() {
            let _ = star_core::prefs::save(&p, self);
        }
    }
}

/// Message reçu : adresse sans le préfixe (« lecteur/go ») et arguments.
#[derive(Debug, Clone)]
pub struct Msg {
    pub path: String,
    pub args: Vec<OscType>,
}

impl Msg {
    /// Nombre fini (NaN et infini refusés, comme dans JingleStar).
    pub fn f64(&self) -> Option<f64> {
        self.f64_raw().filter(|v| v.is_finite())
    }

    fn f64_raw(&self) -> Option<f64> {
        match self.args.first()? {
            OscType::Float(v) => Some(*v as f64),
            OscType::Double(v) => Some(*v),
            OscType::Int(v) => Some(*v as f64),
            OscType::Long(v) => Some(*v as f64),
            OscType::String(s) => s.trim().replace(',', ".").parse().ok(),
            _ => None,
        }
    }

    /// 0/1, T/F, entier, flottant ou « on/off ». Sans argument : vrai.
    pub fn flag(&self) -> bool {
        match self.args.first() {
            None | Some(OscType::Nil) | Some(OscType::Inf) => true,
            Some(OscType::Bool(b)) => *b,
            Some(OscType::String(s)) => matches!(
                s.trim().to_lowercase().as_str(),
                "1" | "on" | "true" | "oui" | "yes"
            ),
            _ => self.f64().is_some_and(|v| v >= 0.5),
        }
    }

    pub fn text(&self) -> Option<String> {
        match self.args.first()? {
            OscType::String(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// Le même message à partir de l'argument n° `k` (0 : le premier) ; None s'il n'y en a pas.
    pub fn from_arg(&self, k: usize) -> Option<Msg> {
        (k < self.args.len()).then(|| Msg {
            path: self.path.clone(),
            args: self.args[k..].to_vec(),
        })
    }
}

/// Adresse reçue → message de CueStar : préfixe de CueStar, ou celui du Diaporama d'origine.
pub fn parse(prefix: &str, m: &OscMessage) -> Option<Msg> {
    let prefix = star_remote::osc::normalize_prefix(prefix);
    let path = match m.addr.strip_prefix(&prefix).filter(|r| r.starts_with('/')) {
        Some(r) => r.trim_start_matches('/').to_string(),
        None => format!("diaporama/{}", m.addr.strip_prefix("/diaporama/")?),
    };
    (!path.is_empty()).then(|| Msg {
        path,
        args: m.args.clone(),
    })
}

/// État publié pour OSCQuery et le retour d'état.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// Média à l'écran (nom de fichier), vide au noir.
    pub media: String,
    pub paused: bool,
    /// Position et durée du média en secondes (durée 0 : image fixe).
    pub time: f64,
    pub duration: f64,
    pub lecteur: LecteurState,
    pub cuelist: CuelistState,
    /// Diaporama : média n° (à partir de 1) sur le total, 0 sans diaporama.
    pub slide: (usize, usize),
    /// Module qui tient la sortie : « cuelist », « diaporama », « presentation », « autre » ou vide.
    pub owner: String,
    /// Présentation : page à l'écran (à partir de 1, 0 : aucune) sur le nombre de pages.
    pub presentation: (usize, usize),
    /// Présentation : page que « suivante » affichera (à partir de 1 ; 0 : noir de fin, fin ou rien).
    pub presentation_next: usize,
    /// Diaporama : nom du média NEXT (vide : aucun, fin du diaporama ou ordre aléatoire pas encore tiré).
    pub slide_next: String,
    /// Diaporama : secondes avant le média suivant (-1 : passage manuel, arrêté ou inconnu).
    pub slide_next_in: f64,
    /// Sortie NDI demandée (case des Préférences).
    pub ndi_on: bool,
    /// Récepteurs NDI connectés (0 quand la source n'est pas sur le réseau).
    pub ndi_receivers: i32,
    /// Mode Show actif.
    pub show: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LecteurState {
    pub items: usize,
    /// Élément en cours, compté à partir de 1 (0 : aucun).
    pub playing: usize,
    pub shuffle: bool,
    pub looping: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CuelistState {
    pub cues: usize,
    /// Cue en attente, compté à partir de 1 (0 : conduite terminée).
    pub standby: usize,
    pub standby_name: String,
    /// Commentaire du cue en attente.
    pub standby_comment: String,
    /// Dernier cue lancé, compté à partir de 1 (0 : aucun).
    pub running: usize,
    /// Conduite en boucle.
    pub looping: bool,
    /// Dernier cue lancé.
    pub running_name: String,
}

impl Snapshot {
    /// Pause de la Cuelist : la sortie est en pause et c'est la Cuelist qui la tient.
    pub fn cuelist_paused(&self) -> bool {
        self.paused && self.owner == "cuelist" && self.slide.0 == 0
    }

    /// Pause du Diaporama en cours.
    pub fn slide_paused(&self) -> bool {
        self.paused && self.slide.0 > 0
    }

    /// Temps restant en secondes, au dixième ; -1 sans média minuté.
    pub fn remaining(&self) -> f64 {
        if self.duration > 0.0 {
            ((self.duration - self.time).max(0.0) * 10.0).round() / 10.0
        } else {
            -1.0
        }
    }
}

/// Arborescence OSCQuery : toutes les adresses de [`HELP`] et l'état courant.
pub fn tree(prefix: &str, snap: &Snapshot) -> Value {
    let p = star_remote::osc::normalize_prefix(prefix);
    let mut root = star_remote::osc::root("CueStar Extended");
    let mut add = |path: &str, node: Value| insert(&mut root, &format!("{p}/{path}"), node);
    let idx = |d: &str, n: usize| {
        leaf(
            "i",
            ACCESS_WRITE,
            d,
            None,
            Some(json!({ "MIN": 1, "MAX": n.max(1) })),
        )
    };
    let flag = |d: &str, b: bool| leaf(bool_type(b), ACCESS_RW, d, Some(json!(b)), None);
    let read = |ty: &str, d: &str, v: Value| leaf(ty, ACCESS_READ, d, Some(v), None);
    add(
        "noir",
        trigger_leaf("Calque noir : bascule ; 1 le met, 0 fait revenir l'image"),
    );
    add("dmx/blackout", trigger_leaf("Tous les canaux DMX à zéro ; argument facultatif : fondu (s)"));
    for n in 1..=8 {
        add(&format!("layer/{n}/show"), trigger_leaf("Montre la couche ; argument facultatif : fondu (s)"));
        add(&format!("layer/{n}/hide"), trigger_leaf("Masque la couche ; argument facultatif : fondu (s)"));
    }
    for n in 1..=4 {
        for op in ["start", "stop", "reset"] {
            add(&format!("timer/{n}/{op}"), trigger_leaf("Commande du timer"));
        }
    }
    add(
        "output/drops/reset",
        trigger_leaf("Remet à zéro le compteur d'images perdues et retardées"),
    );
    add(
        "subscribe",
        leaf(
            "i",
            ACCESS_WRITE,
            "Abonnement au retour d'état (5 s, à renouveler) ; argument : port de réponse",
            None,
            None,
        ),
    );
    add("media", read("s", "Média à l'écran", json!(snap.media)));
    add(
        "paused",
        read(bool_type(snap.paused), "En pause", json!(snap.paused)),
    );
    add(
        "time",
        read(
            "f",
            "Position du média (s)",
            json!((snap.time * 10.0).round() / 10.0),
        ),
    );
    add(
        "remaining",
        read(
            "f",
            "Temps restant (s, -1 : image fixe ou rien)",
            json!(snap.remaining()),
        ),
    );
    for t in ["go", "pause", "play", "toggle", "stop", "next", "prev"] {
        add(
            &format!("lecteur/{t}"),
            trigger_leaf(&format!("Lecteur : {t}")),
        );
        add(
            &format!("cuelist/{t}"),
            trigger_leaf(&format!("Cuelist : {t}")),
        );
    }
    let l = &snap.lecteur;
    add("lecteur/goto", idx("Lance l'élément n° i", l.items));
    add("lecteur/shuffle", flag("Ordre aléatoire", l.shuffle));
    add("lecteur/loop", flag("Tout boucler", l.looping));
    add(
        "lecteur/transition",
        leaf(
            "sf",
            ACCESS_WRITE,
            "Transition (cut, black, fade, dip, push, cover, uncover, wipe, iris, zoom) et durée",
            None,
            None,
        ),
    );
    add(
        "lecteur/items",
        read("i", "Nombre d'éléments", json!(l.items)),
    );
    add(
        "lecteur/playing",
        read("i", "Élément en cours (0 : aucun)", json!(l.playing)),
    );
    let c = &snap.cuelist;
    add(
        "cuelist/standby",
        leaf(
            "i",
            ACCESS_RW,
            "Cue en attente (0 : conduite terminée)",
            Some(json!(c.standby)),
            Some(json!({ "MIN": 1, "MAX": c.cues.max(1) })),
        ),
    );
    add(
        "cuelist/standby_name",
        read("s", "Nom du cue en attente", json!(c.standby_name)),
    );
    add(
        "cuelist/standby_comment",
        read(
            "s",
            "Commentaire du cue en attente",
            json!(c.standby_comment),
        ),
    );
    add(
        "cuelist/running",
        read("i", "Dernier cue lancé (0 : aucun)", json!(c.running)),
    );
    add(
        "cuelist/running_name",
        read("s", "Dernier cue lancé", json!(c.running_name)),
    );
    add("cuelist/cues", read("i", "Nombre de cues", json!(c.cues)));
    add(
        "cuelist/goto",
        idx("Lance tout de suite le cue n° i", c.cues),
    );
    add(
        "cuelist/goback",
        trigger_leaf(
            "GO BACK : arrête en fondu ce que le dernier GO a lancé et remet ce cue en attente",
        ),
    );
    add("cuelist/loop", flag("Boucler la conduite", c.looping));
    add(
        "cuelist/paused",
        read(
            bool_type(snap.cuelist_paused()),
            "Cuelist en pause",
            json!(snap.cuelist_paused()),
        ),
    );
    add(
        "owner",
        read(
            "s",
            "Module qui tient la sortie (cuelist, diaporama, presentation, autre ; vide : rien)",
            json!(snap.owner),
        ),
    );
    add("cuelist/transition", leaf("sf", ACCESS_WRITE, "Transition du cue en attente (cut, black, fade, dip, push, cover, uncover, wipe, iris, zoom) et durée", None, None));
    for t in ["play", "pause", "toggle", "stop", "next", "prev"] {
        add(
            &format!("diaporama/{t}"),
            trigger_leaf(&format!("Diaporama : {t}")),
        );
    }
    add("diaporama/goto", idx("Média n° i", snap.slide.1));
    add(
        "diaporama/index",
        read("i", "Média en cours (0 : aucun)", json!(snap.slide.0)),
    );
    add(
        "diaporama/count",
        read("i", "Nombre de médias", json!(snap.slide.1)),
    );
    add(
        "diaporama/paused",
        read(
            bool_type(snap.slide_paused()),
            "Diaporama en pause",
            json!(snap.slide_paused()),
        ),
    );
    add(
        "diaporama/next_name",
        read("s", "Média NEXT (vide : aucun)", json!(snap.slide_next)),
    );
    add(
        "diaporama/next_in",
        read(
            "f",
            "Secondes avant le média suivant (-1 : passage manuel ou inconnu)",
            json!(snap.slide_next_in),
        ),
    );
    add("diaporama/hide", leaf("ii", ACCESS_WRITE, "Masque (1) ou réaffiche (0) le média n° i de la liste, masqués compris ; sans valeur : bascule", None, None));
    for s in ["shuffle", "loop", "recursive", "video_sound", "manual"] {
        add(
            &format!("diaporama/settings/{s}"),
            leaf(
                "T",
                ACCESS_WRITE,
                "Réglage du Diaporama (0 ou 1)",
                None,
                None,
            ),
        );
    }
    add(
        "diaporama/settings/photo_duration",
        leaf(
            "f",
            ACCESS_WRITE,
            "Durée des photos (s)",
            None,
            Some(json!({ "MIN": 1, "MAX": 60 })),
        ),
    );
    add(
        "diaporama/settings/fit",
        leaf(
            "s",
            ACCESS_WRITE,
            "Ajustement (contain, cover, auto)",
            None,
            None,
        ),
    );
    add("diaporama/settings/transition", leaf("sf", ACCESS_WRITE, "Transition entre photos (cut, black, fade, dip, push, cover, uncover, wipe, iris, zoom) et durée", None, None));
    add(
        "diaporama/settings/folder",
        leaf("s", ACCESS_WRITE, "Dossier à lire", None, None),
    );
    for (t, d) in PRESENTATION_TRIGGERS {
        add(
            &format!("presentation/{t}"),
            trigger_leaf(&format!("Présentation : {d}")),
        );
    }
    add("presentation/goto", idx("Page n° i", snap.presentation.1));
    add(
        "presentation/index",
        read(
            "i",
            "Page à l'écran (0 : aucune)",
            json!(snap.presentation.0),
        ),
    );
    add(
        "presentation/count",
        read("i", "Nombre de pages", json!(snap.presentation.1)),
    );
    add(
        "presentation/next_page",
        read(
            "i",
            "Page que « suivante » affichera (0 : noir de fin, fin ou rien)",
            json!(snap.presentation_next),
        ),
    );
    add(
        "cuelist/text",
        leaf(
            "is",
            ACCESS_WRITE,
            "Remplace le texte du cue Texte n° i",
            None,
            None,
        ),
    );
    add(
        "show",
        flag(
            "Mode Show : sans valeur il bascule, 1 verrouille l'édition, 0 la rend",
            snap.show,
        ),
    );
    add(
        "ndi/on",
        flag(
            "Sortie NDI : sans valeur elle bascule, 1 l'allume, 0 la coupe",
            snap.ndi_on,
        ),
    );
    add(
        "ndi/receivers",
        read("i", "Récepteurs NDI connectés", json!(snap.ndi_receivers)),
    );
    root
}

/// Commandes de la Présentation (adresse, description).
pub const PRESENTATION_TRIGGERS: &[(&str, &str)] = &[
    ("start", "lancer depuis la première page"),
    ("start_here", "lancer depuis la page sélectionnée"),
    ("next", "page suivante"),
    ("prev", "page précédente"),
    ("first", "première page"),
    ("last", "dernière page"),
    ("black", "écran noir, ou retour à la page"),
    ("stop", "arrêter (noir)"),
];

/// Retour d'état envoyé aux abonnés.
pub fn feedback(prefix: &str, snap: &Snapshot) -> Vec<OscMessage> {
    let p = star_remote::osc::normalize_prefix(prefix);
    let m = |a: &str, v: OscType| OscMessage {
        addr: format!("{p}/{a}"),
        args: vec![v],
    };
    vec![
        m("media", OscType::String(snap.media.clone())),
        m("paused", OscType::Bool(snap.paused)),
        m("time", OscType::Float(snap.time as f32)),
        m("remaining", OscType::Float(snap.remaining() as f32)),
        m("lecteur/playing", OscType::Int(snap.lecteur.playing as i32)),
        m("cuelist/standby", OscType::Int(snap.cuelist.standby as i32)),
        m(
            "cuelist/standby_name",
            OscType::String(snap.cuelist.standby_name.clone()),
        ),
        m(
            "cuelist/standby_comment",
            OscType::String(snap.cuelist.standby_comment.clone()),
        ),
        m("cuelist/running", OscType::Int(snap.cuelist.running as i32)),
        m("diaporama/index", OscType::Int(snap.slide.0 as i32)),
        m("diaporama/paused", OscType::Bool(snap.slide_paused())),
        m("cuelist/paused", OscType::Bool(snap.cuelist_paused())),
        m("owner", OscType::String(snap.owner.clone())),
        m(
            "presentation/index",
            OscType::Int(snap.presentation.0 as i32),
        ),
        m(
            "presentation/next_page",
            OscType::Int(snap.presentation_next as i32),
        ),
        m(
            "diaporama/next_name",
            OscType::String(snap.slide_next.clone()),
        ),
        m(
            "diaporama/next_in",
            OscType::Float(snap.slide_next_in as f32),
        ),
        m("ndi/on", OscType::Bool(snap.ndi_on)),
        m("show", OscType::Bool(snap.show)),
        m("ndi/receivers", OscType::Int(snap.ndi_receivers)),
    ]
}

/// Serveurs réseau en marche ; tout s'arrête quand on le libère.
pub struct OscServer {
    pub server: Option<star_remote::osc::OscServer<Msg, Snapshot>>,
    pub settings: OscSettings,
}

impl OscServer {
    pub fn start(s: &OscSettings, repaint: Arc<dyn Fn() + Send + Sync>) -> Self {
        if !s.enabled {
            return Self {
                server: None,
                settings: s.clone(),
            };
        }
        let cfg = ServerConfig {
            name: s.name.clone(),
            port: s.port,
            network: s.network,
            prefix: s.prefix.clone(),
            oscquery_port: s.oscquery.then_some(s.oscquery_port),
            zeroconf: (s.oscquery && s.zeroconf).then(|| "cuestar-extended.local.".to_string()),
        };
        let (p1, p2) = (s.prefix.clone(), s.prefix.clone());
        let server = star_remote::osc::OscServer::start(
            cfg,
            Arc::new(move |m| Ok(parse(&p1, m))),
            Arc::new(move |snap| tree(&p2, snap)),
            repaint,
        );
        Self {
            server: Some(server),
            settings: s.clone(),
        }
    }

    /// Messages reçus depuis la dernière image.
    pub fn poll(&self) -> Vec<Msg> {
        self.server
            .as_ref()
            .map(|s| s.commands.try_iter().collect())
            .unwrap_or_default()
    }

    /// Publie l'état (OSCQuery) et l'envoie aux abonnés.
    pub fn publish(&self, snap: Snapshot) {
        let Some(s) = self.server.as_ref() else {
            return;
        };
        if s.has_subscribers() {
            s.send_to_subscribers(feedback(&self.settings.prefix, &snap));
        }
        s.publish(snap);
    }
}

/// Liste de référence des adresses (plus affichée dans la fenêtre, comme dans JingleStar).
#[allow(dead_code)]
pub const HELP: &[(&str, &str)] = &[
    ("noir [0|1]", "calque noir : sans valeur il bascule, 1 le met, 0 fait revenir l'image"),
    ("output/drops/reset", "remet à zéro le compteur d'images perdues et retardées"),
    ("ndi/on [0|1]", "sortie NDI : sans valeur elle bascule, 1 l'allume, 0 la coupe (refusé sans bibliothèque NDI)"),
    ("lecteur/go", "lance l'élément sélectionné (ou reprend)"),
    ("lecteur/pause | play | toggle | stop", "ancien Lecteur : transport de la Cuelist"),
    ("lecteur/next | prev", "élément suivant / précédent"),
    ("lecteur/goto <i>", "lance l'élément n° i (1 = premier)"),
    ("lecteur/shuffle <0|1>", "ordre aléatoire"),
    ("lecteur/loop <0|1>", "tout boucler"),
    ("lecteur/transition <cut|black|fade> [s]", "transition et durée"),
    ("cuelist/go", "lance le cue en attente (ou reprend)"),
    ("cuelist/goback", "GO BACK : arrête en fondu ce que le dernier GO a lancé et le remet en attente"),
    ("cuelist/pause | play | toggle | stop", "transport de la Cuelist"),
    ("cuelist/next | prev", "cue en attente suivant / précédent"),
    ("cuelist/standby <i>", "met le cue n° i en attente"),
    ("cuelist/goto <i>", "lance tout de suite le cue n° i"),
    ("cuelist/loop <0|1>", "boucler la conduite"),
    ("cuelist/transition <cut|black|fade|dip|push|cover|uncover|wipe|iris|zoom> [s]", "transition du cue en attente et durée"),
    ("cuelist/text <i> <texte>", "remplace le texte du cue Texte n° i (à l'écran tout de suite s'il est à l'antenne)"),
    ("timer/<n>/start | stop | reset", "timer n° n (1 = premier) : lancer, arrêter, remettre à zéro"),
    ("timer/<n>/set <s>", "fixe la valeur du timer en secondes"),
    ("layer/<n>/show | hide [s]", "montre ou masque la couche n° n, avec un fondu de s secondes (sinon celui de la couche)"),
    ("layer/<n> <0|1>", "masque (0) ou montre (1) la couche n° n"),
    ("dmx/<univers>/<canal> <valeur> [s]", "canal DMX à la valeur 0 à 255, avec un fondu de s secondes"),
    ("dmx/blackout [s]", "tous les canaux DMX à zéro, avec un fondu de s secondes"),
    ("diaporama/play | pause | toggle | stop", "transport du Diaporama"),
    ("diaporama/next | prev", "média suivant / précédent"),
    ("diaporama/goto <i>", "média n° i (1 = premier)"),
    ("diaporama/hide <i> [0|1]", "masque (1) ou réaffiche (0) le média n° i de la liste, masqués compris ; sans valeur : bascule"),
    ("diaporama/settings/shuffle | loop | recursive | video_sound | manual <0|1>", "réglages (manual : passage manuel)"),
    ("diaporama/settings/photo_duration <s>", "durée des photos (1 à 60)"),
    ("diaporama/settings/fit <contain|cover|auto>", "ajustement"),
    ("diaporama/settings/transition <cut|fade|push|…> [s]", "transition entre photos et durée"),
    ("diaporama/settings/folder <chemin>", "dossier à lire"),
    ("presentation/start | start_here", "lancer la présentation (première page, ou page sélectionnée)"),
    ("presentation/next | prev | first | last", "page suivante, précédente, première, dernière"),
    ("presentation/goto <i>", "page n° i (1 = première)"),
    ("presentation/black | stop", "écran noir (bascule) ; arrêter"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(addr: &str) -> OscMessage {
        OscMessage {
            addr: addr.into(),
            args: vec![OscType::Int(3)],
        }
    }

    #[test]
    fn addresses_of_cuestar_and_diaporama() {
        assert_eq!(
            parse("/cuestar", &msg("/cuestar/lecteur/goto")).map(|m| m.path),
            Some("lecteur/goto".into())
        );
        assert_eq!(
            parse("cuestar/", &msg("/cuestar/noir")).map(|m| m.path),
            Some("noir".into())
        );
        assert_eq!(
            parse("/cuestar", &msg("/diaporama/next")).map(|m| m.path),
            Some("diaporama/next".into())
        );
        assert_eq!(
            parse("/diaporama", &msg("/diaporama/next")).map(|m| m.path),
            Some("next".into())
        );
        assert!(parse("/cuestar", &msg("/cuestarx/noir")).is_none());
        assert!(parse("/cuestar", &msg("/autre/noir")).is_none());
        assert!(parse("/cuestar", &msg("/cuestar")).is_none());
    }

    #[test]
    fn arguments_lus_comme_dans_jinglestar() {
        let m = |a: OscType| Msg {
            path: "x".into(),
            args: vec![a],
        };
        assert_eq!(m(OscType::Float(2.0)).f64(), Some(2.0));
        assert_eq!(m(OscType::Int(3)).f64(), Some(3.0));
        assert_eq!(m(OscType::String(" 1,5 ".into())).f64(), Some(1.5));
        // Non finis ou illisibles : refusés (un « goto » NaN ne doit rien faire).
        assert_eq!(m(OscType::Float(f32::NAN)).f64(), None);
        assert_eq!(m(OscType::Double(f64::INFINITY)).f64(), None);
        assert_eq!(m(OscType::String("inf".into())).f64(), None);
        assert_eq!(m(OscType::String("abc".into())).f64(), None);
        assert_eq!(
            Msg {
                path: "x".into(),
                args: vec![]
            }
            .f64(),
            None
        );
        // Interrupteurs : sans argument = vrai ; 0/1, texte, booléen.
        assert!(Msg {
            path: "x".into(),
            args: vec![]
        }
        .flag());
        assert!(m(OscType::String("ON".into())).flag() && m(OscType::String("oui".into())).flag());
        assert!(!m(OscType::String("off".into())).flag() && !m(OscType::Int(0)).flag());
        assert!(m(OscType::Bool(true)).flag() && !m(OscType::Float(f32::NAN)).flag());
        assert_eq!(m(OscType::Int(1)).text(), None);
    }

    #[test]
    fn arguments_suivants() {
        let m = Msg {
            path: "cuelist/text".into(),
            args: vec![OscType::Int(2), OscType::String("Bonjour".into())],
        };
        assert_eq!(m.f64(), Some(2.0));
        assert_eq!(m.from_arg(1).and_then(|r| r.text()), Some("Bonjour".into()));
        assert!(m.from_arg(2).is_none());
        let hide = Msg {
            path: "diaporama/hide".into(),
            args: vec![OscType::Int(3), OscType::Int(0)],
        };
        assert_eq!(hide.from_arg(1).map(|r| r.flag()), Some(false));
        let toggle = Msg {
            path: "diaporama/hide".into(),
            args: vec![OscType::Int(3)],
        };
        assert_eq!(
            toggle.from_arg(1).map(|r| r.flag()),
            None,
            "sans 2e argument : bascule"
        );
        let parsed = parse(
            "/cuestar",
            &OscMessage {
                addr: "/cuestar/ndi/on".into(),
                args: vec![],
            },
        )
        .unwrap();
        assert_eq!(parsed.path, "ndi/on");
        assert!(parsed.args.is_empty());
    }

    #[test]
    fn nouveautes_0_0_5_publiees() {
        let snap = Snapshot {
            presentation: (3, 10),
            presentation_next: 4,
            slide_next: "plage.jpg".into(),
            slide_next_in: 4.5,
            ndi_on: true,
            ndi_receivers: 2,
            ..Default::default()
        };
        let root = tree("/cuestar", &snap);
        let c = &root["CONTENTS"]["cuestar"]["CONTENTS"];
        assert_eq!(
            c["diaporama"]["CONTENTS"]["next_name"]["VALUE"][0],
            "plage.jpg"
        );
        assert_eq!(
            c["diaporama"]["CONTENTS"]["next_in"]["VALUE"][0].as_f64(),
            Some(4.5)
        );
        assert_eq!(c["presentation"]["CONTENTS"]["next_page"]["VALUE"][0], 4);
        assert_eq!(c["ndi"]["CONTENTS"]["on"]["VALUE"][0], true);
        assert_eq!(c["ndi"]["CONTENTS"]["receivers"]["VALUE"][0], 2);
        for a in ["diaporama/hide", "cuelist/text"] {
            let (d, f) = a.split_once('/').unwrap();
            assert!(c[d]["CONTENTS"][f]["FULL_PATH"].is_string(), "{a}");
        }
        // « presentation/next » reste la commande « page suivante ».
        assert!(c["presentation"]["CONTENTS"]["next"]["FULL_PATH"].is_string());
        let fb = feedback("/cuestar", &snap);
        let val = |a: &str| {
            fb.iter()
                .find(|m| m.addr == format!("/cuestar/{a}"))
                .map(|m| m.args[0].clone())
        };
        assert_eq!(
            val("diaporama/next_name"),
            Some(OscType::String("plage.jpg".into()))
        );
        assert_eq!(val("diaporama/next_in"), Some(OscType::Float(4.5)));
        assert_eq!(val("presentation/next_page"), Some(OscType::Int(4)));
        assert_eq!(val("ndi/on"), Some(OscType::Bool(true)));
        assert_eq!(val("ndi/receivers"), Some(OscType::Int(2)));
    }

    #[test]
    fn temps_restant() {
        let s = |time, duration| {
            Snapshot {
                time,
                duration,
                ..Default::default()
            }
            .remaining()
        };
        assert_eq!(s(12.0, 30.04), 18.0);
        assert_eq!(s(40.0, 30.0), 0.0);
        assert_eq!(s(0.0, 0.0), -1.0, "image fixe : pas de temps restant");
        assert!(s(f64::NAN, 10.0).is_finite());
    }

    #[test]
    fn old_settings_get_the_new_defaults_once() {
        let mut old: OscSettings = serde_json::from_str(
            r#"{"enabled": false, "network": false, "oscquery": false, "port": 9100}"#,
        )
        .unwrap();
        assert!(old.upgrade());
        assert!(old.enabled && old.network && old.oscquery && old.zeroconf && old.port == 9100);
        // Choix fait ensuite par l'utilisateur : gardé.
        old.network = false;
        let back: OscSettings =
            serde_json::from_value(serde_json::to_value(&old).unwrap()).unwrap();
        let mut back = back;
        assert!(!back.upgrade() && !back.network);
    }

    #[test]
    fn pause_of_cuelist_and_slideshow_are_separate() {
        let slideshow = Snapshot {
            paused: true,
            slide: (2, 10),
            owner: "diaporama".into(),
            ..Default::default()
        };
        assert!(slideshow.slide_paused() && !slideshow.cuelist_paused());
        let cue = Snapshot {
            paused: true,
            owner: "cuelist".into(),
            ..Default::default()
        };
        assert!(cue.cuelist_paused() && !cue.slide_paused());
        let root = tree("/cuestar", &slideshow);
        assert_eq!(
            root["CONTENTS"]["cuestar"]["CONTENTS"]["diaporama"]["CONTENTS"]["paused"]["VALUE"][0],
            true
        );
        assert_eq!(
            root["CONTENTS"]["cuestar"]["CONTENTS"]["cuelist"]["CONTENTS"]["paused"]["VALUE"][0],
            false
        );
    }

    #[test]
    fn oscquery_describes_help_and_state() {
        let snap = Snapshot {
            media: "intro.mp4".into(),
            time: 12.0,
            duration: 30.04,
            cuelist: CuelistState {
                cues: 3,
                standby: 2,
                standby_name: "Pluie".into(),
                running_name: "Ouverture".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let root = tree("/cuestar", &snap);
        let get = |path: &str| {
            let mut n = &root;
            for seg in path.split('/').filter(|s| !s.is_empty()) {
                n = &n["CONTENTS"][seg];
            }
            n.clone()
        };
        for (a, _) in HELP {
            for (k, addr) in a.split(" | ").enumerate() {
                let first = addr.split(' ').next().unwrap();
                // « lecteur/pause | play » : les suivantes sont relatives au même dossier.
                let full = if k == 0 {
                    first.to_string()
                } else {
                    format!("{}/{first}", a.rsplit_once('/').unwrap().0)
                };
                if full.contains('<') || full.contains("settings/shuffle") {
                    continue;
                }
                assert!(
                    get(&format!("/cuestar/{full}"))["FULL_PATH"].is_string(),
                    "{full} absent de l'arborescence"
                );
            }
        }
        assert_eq!(get("/cuestar/media")["VALUE"][0], "intro.mp4");
        assert_eq!(get("/cuestar/remaining")["VALUE"][0].as_f64(), Some(18.0));
        assert_eq!(get("/cuestar/cuelist/standby_name")["VALUE"][0], "Pluie");
        let (_, info) = star_remote::osc::answer("/?HOST_INFO", "CueStar", 9000, || root.clone());
        assert_eq!(info["NAME"], "CueStar");
        assert_eq!(feedback("/cuestar", &snap)[0].addr, "/cuestar/media");
    }
}
