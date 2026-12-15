//! Réglages d'OldStar : un fichier JSON lisible et modifiable à la main (oldstar.json, dans le
//! dossier de réglages de la suite, ou celui passé par `--config`). Tous les champs ont une
//! valeur par défaut : un fichier partiel est complété.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Langue de la fenêtre du PC et de la page des tablettes : « en » ou « fr ».
    pub language: star_core::i18n::Lang,
    /// Port HTTP de la page iPad (et du WebSocket, même port).
    pub http_port: u16,
    /// Console pilotée : « yamaha » (CL/QL), « m32 » (Midas M32 / Behringer X32) ou « none »
    /// (aucune : seulement les onglets Applis et Fenêtres), une seule à la fois.
    pub console: ConsoleKind,
    pub yamaha: YamahaConfig,
    pub m32: M32Config,
    pub osc: Vec<OscTarget>,
    pub windows: Vec<WindowConfig>,
    /// La page peut afficher n'importe quelle fenêtre ouverte du PC (en plus de `windows`).
    pub free_windows: bool,
    pub drag: DragConfig,
    /// Récepteurs de micros HF suivis dans l'onglet Micros.
    pub wireless: Vec<WirelessRx>,
    /// Point d'accès Wi-Fi créé par ce PC pour les tablettes.
    pub hotspot: HotspotConfig,
    /// Onglet de la page qui affiche l'émulateur web de Bitfocus Companion.
    pub companion: CompanionConfig,
}

/// Lien vers l'émulateur web de Companion (http://adresse:port/emulator).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CompanionConfig {
    /// Onglet « Companion » affiché sur la page.
    pub show: bool,
    /// Adresse du PC de Companion (vide : le PC d'OldStar, à l'adresse tapée sur la tablette).
    pub host: String,
    /// Port de l'interface web de Companion (8000 par défaut).
    pub port: u16,
}

impl Default for CompanionConfig {
    fn default() -> Self {
        Self {
            show: true,
            host: String::new(),
            port: 8000,
        }
    }
}

impl CompanionConfig {
    /// Adresse nettoyée : sans « http:// », sans chemin, sans port collé (vide si rien de valable).
    pub fn clean_host(&self) -> String {
        let h = self.host.trim();
        let h = h
            .strip_prefix("http://")
            .or_else(|| h.strip_prefix("https://"))
            .unwrap_or(h);
        let h = h.split('/').next().unwrap_or("");
        let h = if h.matches(':').count() == 1 {
            h.split(':').next().unwrap_or("")
        } else {
            h
        };
        if h.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'))
        {
            h.to_string()
        } else {
            String::new()
        }
    }
}

/// Point d'accès Wi-Fi (Windows : Point d'accès mobile ; Linux : NetworkManager ; macOS : à la main).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HotspotConfig {
    /// Nom du réseau (SSID), 32 caractères au plus.
    pub ssid: String,
    /// Mot de passe WPA2, 8 à 63 caractères.
    pub password: String,
    /// Démarré au lancement d'OldStar.
    pub auto_start: bool,
    /// Arrêté à la fermeture d'OldStar (s'il a été démarré par OldStar).
    pub stop_on_exit: bool,
    /// Bande 2,4 GHz : les vieilles tablettes ne voient pas toujours le 5 GHz.
    pub band_24: bool,
    /// Linux : carte Wi-Fi à utiliser (vide : celle que choisit NetworkManager).
    pub interface: String,
}

impl Default for HotspotConfig {
    fn default() -> Self {
        // Mot de passe différent d'un PC à l'autre, tiré de l'heure de création des réglages.
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() ^ d.as_secs() as u32)
            .unwrap_or(0);
        Self {
            ssid: "OldStar".into(),
            password: format!("oldstar{:04}", n % 10000),
            auto_start: false,
            stop_on_exit: true,
            band_24: true,
            interface: String::new(),
        }
    }
}

/// Marque (et protocole) d'un récepteur HF.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum WirelessKind {
    /// Sennheiser ew 300/500 G3, 2000/2050 : texte sur UDP 53212, un récepteur par adresse.
    #[default]
    Sennheiser,
    /// Shure Axient Digital (AD4D, AD4Q), ULX-D… : texte sur TCP 2202, plusieurs voies.
    Shure,
}

impl WirelessKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sennheiser => "Sennheiser ew G3 / 2000",
            Self::Shure => "Shure Axient Digital",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Self::Sennheiser => 53212,
            Self::Shure => 2202,
        }
    }
}

/// Un récepteur HF à suivre.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WirelessRx {
    pub kind: WirelessKind,
    pub host: String,
    /// 0 : port habituel de la marque.
    pub port: u16,
    pub enabled: bool,
    /// Couleur de fond de chaque voie (« #rrggbb », vide : aucune), dans l'ordre des voies.
    pub colors: Vec<String>,
}

impl Default for WirelessRx {
    fn default() -> Self {
        Self {
            kind: WirelessKind::Sennheiser,
            host: String::new(),
            port: 0,
            enabled: true,
            colors: vec![],
        }
    }
}

/// « #rrggbb » → composantes.
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([v(0)?, v(2)?, v(4)?])
}

pub fn to_hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

impl WirelessRx {
    /// Couleur de fond de la voie `ch` (comptée à partir de 1), ou chaîne vide.
    pub fn bg(&self, ch: u32) -> String {
        self.colors
            .get(ch.saturating_sub(1) as usize)
            .filter(|c| parse_hex(c).is_some())
            .cloned()
            .unwrap_or_default()
    }

    pub fn port(&self) -> u16 {
        if self.port == 0 {
            self.kind.default_port()
        } else {
            self.port
        }
    }
}

/// Glisser dans une fenêtre capturée (déplacer un module dans Lake…).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DragConfig {
    /// Les glissers passent toujours par de vrais mouvements de souris (premier plan), même
    /// en mode arrière-plan : les messages envoyés à la fenêtre ne savent pas faire glisser.
    pub always_real: bool,
    pub before_down_ms: u64,
    pub hold_ms: u64,
    pub step_px: i32,
    pub step_ms: u64,
    pub before_up_ms: u64,
    pub after_up_ms: u64,
}

impl Default for DragConfig {
    fn default() -> Self {
        let t = crate::capture::DragTiming::default();
        Self {
            always_real: true,
            before_down_ms: t.before_down_ms,
            hold_ms: t.hold_ms,
            step_px: t.step_px,
            step_ms: t.step_ms,
            before_up_ms: t.before_up_ms,
            after_up_ms: t.after_up_ms,
        }
    }
}

impl DragConfig {
    pub fn timing(&self) -> crate::capture::DragTiming {
        crate::capture::DragTiming {
            before_down_ms: self.before_down_ms.min(2000),
            hold_ms: self.hold_ms.min(3000),
            step_px: self.step_px.clamp(1, 200),
            step_ms: self.step_ms.min(200),
            before_up_ms: self.before_up_ms.min(2000),
            after_up_ms: self.after_up_ms.min(3000),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: star_core::i18n::Lang::En,
            http_port: 8080,
            console: ConsoleKind::Yamaha,
            yamaha: YamahaConfig::default(),
            m32: M32Config::default(),
            osc: default_targets(),
            windows: default_windows(),
            free_windows: true,
            drag: DragConfig::default(),
            wireless: vec![],
            hotspot: HotspotConfig::default(),
            companion: CompanionConfig::default(),
        }
    }
}

impl Config {
    /// Vu-mètres de la console choisie : (actifs, images par seconde vers la page).
    pub fn meters(&self) -> (bool, u32) {
        match self.console {
            ConsoleKind::Yamaha => (
                self.yamaha.meters.mode != MeterMode::Off,
                self.yamaha.meters.fps.clamp(1, 30),
            ),
            ConsoleKind::M32 => (self.m32.meters, self.m32.meter_fps.clamp(1, 30)),
            ConsoleKind::None => (false, 1),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConsoleKind {
    #[default]
    Yamaha,
    M32,
    /// Pas de console : OldStar ne sert qu'aux applis et aux fenêtres.
    None,
}

impl ConsoleKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Yamaha => "Yamaha CL/QL",
            Self::M32 => "Midas M32 / X32",
            Self::None => star_core::i18n::tr("Aucune", "None"),
        }
    }
}

impl std::str::FromStr for ConsoleKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "yamaha" | "cl" | "ql" => Ok(Self::Yamaha),
            "m32" | "x32" | "midas" | "behringer" => Ok(Self::M32),
            "none" | "aucune" | "non" | "no" => Ok(Self::None),
            other => Err(format!(
                "console inconnue : {other} (yamaha, m32 ou aucune)"
            )),
        }
    }
}

/// Midas M32 / Behringer X32 : OSC sur UDP 10023.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct M32Config {
    pub host: String,
    pub port: u16,
    /// Voies d'entrée affichées (M32 : 32).
    pub channels: u32,
    /// Bus de mixage (M32 : 16).
    pub buses: u32,
    pub meters: bool,
    /// Images par seconde des vu-mètres envoyées à la page.
    pub meter_fps: u32,
}

impl Default for M32Config {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 10023,
            channels: 32,
            buses: 16,
            meters: true,
            meter_fps: 12,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct YamahaConfig {
    pub enabled: bool,
    /// Adresse IP de la console.
    pub host: String,
    pub port: u16,
    /// Modèle : « auto » (voies et mix pris du modèle annoncé par la console), un nom de
    /// `YAMAHA_MODELS` (préréglage) ou « custom » (nombres choisis à la main).
    pub model: String,
    /// Nombre de voies d'entrée affichées (QL1 : 40, CL5 : 80, voies stéréo comprises).
    pub channels: u32,
    /// Nombre de mix (bus Aux / Mix).
    pub mixes: u32,
    /// Échelles des valeurs brutes de l'EQ : valeur brute = valeur × échelle.
    /// Gain en dB × 100 ; fréquence en Hz × freq_scale ; Q × q_scale. À vérifier sur la vraie console.
    pub freq_scale: f64,
    pub q_scale: f64,
    pub meters: MeterConfig,
}

impl Default for YamahaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            host: "127.0.0.1".into(),
            port: 49280,
            model: "auto".into(),
            channels: 40,
            mixes: 16,
            freq_scale: 10.0,
            q_scale: 1000.0,
            meters: MeterConfig::default(),
        }
    }
}

/// Préréglages Yamaha : (nom, voies d'entrée, mix). CL/QL : voies stéréo comprises, comme
/// avant. DM3 / DM3 Standard : 16 voies mono (ses 2 entrées stéréo ont leurs propres adresses,
/// que la page n'affiche pas) et 6 mix.
pub const YAMAHA_MODELS: &[(&str, u32, u32)] = &[
    // QL1 : 32 voies mono sous « InCh » (prminfo) ; ses entrées stéréo ont d'autres adresses.
    ("QL1", 32, 16),
    ("QL5", 72, 16),
    ("CL1", 56, 24),
    ("CL3", 72, 24),
    ("CL5", 80, 24),
    ("DM3", 16, 6),
];

/// La DM3 n'expose par le réseau ni vu-mètres, ni EQ, ni HPF : sa spécification OSC/RCP
/// (docs/DM3_osc_specs_v100_en.pdf) ne contient que faders, ON, panoramiques, envois, noms,
/// couleurs, liens, groupes de mute et scènes. `detected` : modèle annoncé par la console.
pub fn is_dm3(configured: &str, detected: &str) -> bool {
    configured.trim().eq_ignore_ascii_case("DM3")
        || detected.trim().to_uppercase().starts_with("DM3")
}

/// QL1 : elle ne donne pas l'EQ ni le coupe-bas des voies par le protocole texte (257 paramètres,
/// aucun d'EQ ; relevé du 15/12/2026) : l'Editor les lit dans des blocs binaires propriétaires.
pub fn is_ql1(configured: &str, detected: &str) -> bool {
    configured.trim().eq_ignore_ascii_case("QL1")
        || detected
            .trim()
            .trim_matches('"')
            .to_uppercase()
            .starts_with("QL1")
}

/// Voies et mix d'un modèle annoncé par la console (« DM3 Standard » → DM3).
pub fn yamaha_model_size(name: &str) -> Option<(u32, u32)> {
    let up = name.trim().trim_matches('"').to_uppercase();
    YAMAHA_MODELS
        .iter()
        .find(|(n, _, _)| up.starts_with(n))
        .map(|&(_, c, m)| (c, m))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum MeterMode {
    /// Commandes d'abonnement envoyées à la connexion ; la console pousse des lignes « NOTIFY mtr ».
    Subscribe,
    /// « get » périodique de l'adresse de niveau, voie par voie.
    Poll,
    Off,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MeterConfig {
    pub mode: MeterMode,
    /// Commandes envoyées à la connexion en mode Subscribe.
    pub subscribe: Vec<String>,
    /// Adresses interrogées en mode Poll (x = voie ou mix, y = 0).
    pub poll_inch: String,
    pub poll_mix: String,
    pub poll_ms: u64,
    /// Plage des valeurs brutes reçues (min = silence, max = crête).
    pub raw_min: f64,
    pub raw_max: f64,
    /// Images par seconde envoyées à l'iPad (10 à 15).
    pub fps: u32,
}

impl Default for MeterConfig {
    fn default() -> Self {
        Self {
            mode: MeterMode::Subscribe,
            // QL1 (V5.91a) : seuls les mix (et les matrices) ont des vu-mètres par le réseau,
            // sous « MIXER:Current/Mix/PostOn » (relevé du 15/12/2026). Pas ceux des voies.
            subscribe: vec!["mtrstart MIXER:Current/Mix/PostOn 100".into()],
            poll_inch: "MIXER:Current/Meter/InCh/PostOn".into(),
            poll_mix: "MIXER:Current/Meter/Mix/PostOn".into(),
            poll_ms: 100,
            // Silence = 0x1f (31) sur la QL1 ; le haut de l'échelle reste à vérifier.
            raw_min: 31.0,
            raw_max: 127.0,
            fps: 12,
        }
    }
}

/// Une appli pilotée en OSC (UDP).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OscTarget {
    pub name: String,
    pub host: String,
    pub port: u16,
    /// Préfixe des adresses (« /cuestar »).
    pub prefix: String,
    /// Port HTTP d'OSCQuery (JingleStar : décrit ses modules, pads et playlists) ; 0 : port OSC + 1.
    pub query_port: u16,
    /// Abonnement au retour d'état (« <préfixe>/subscribe <port> », renouvelé toutes les 3 s).
    pub subscribe: bool,
    /// Valeurs du retour d'état affichées sur l'iPad (adresse sans le préfixe → libellé).
    pub feedback: Vec<Feedback>,
    pub buttons: Vec<OscButton>,
}

impl Default for OscTarget {
    fn default() -> Self {
        Self {
            name: "Appli".into(),
            host: "127.0.0.1".into(),
            port: 9000,
            prefix: String::new(),
            query_port: 0,
            subscribe: false,
            feedback: vec![],
            buttons: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Feedback {
    pub address: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OscButton {
    pub label: String,
    /// Adresse sans le préfixe de la cible (« cuelist/go »).
    pub address: String,
    /// Arguments : nombres (entiers ou flottants), booléens ou textes.
    pub args: Vec<serde_json::Value>,
    /// go, stop, accent ou vide.
    pub style: String,
    /// Bouton large (deux colonnes).
    pub wide: bool,
}

impl Default for OscButton {
    fn default() -> Self {
        Self {
            label: String::new(),
            address: String::new(),
            args: vec![],
            style: String::new(),
            wide: false,
        }
    }
}

fn b(label: &str, address: &str, style: &str, wide: bool) -> OscButton {
    OscButton {
        label: label.into(),
        address: address.into(),
        args: vec![],
        style: style.into(),
        wide,
    }
}

fn f(address: &str, label: &str) -> Feedback {
    Feedback {
        address: address.into(),
        label: label.into(),
    }
}

/// Adresses de CueStar (apps/cuestar/src/osc.rs) et de JingleStar (apps/jinglestar/src/osc.rs),
/// ports par défaut de leurs réglages OSC.
fn default_targets() -> Vec<OscTarget> {
    vec![
        OscTarget {
            name: "CueStar".into(),
            host: "127.0.0.1".into(),
            port: 9000,
            query_port: 0,
            prefix: "/cuestar".into(),
            subscribe: true,
            feedback: vec![
                f("cuelist/standby_name", "En attente"),
                f("media", "À l'écran"),
                f("remaining", "Reste (s)"),
            ],
            buttons: vec![
                b("GO", "cuelist/go", "go", true),
                b("Stop", "cuelist/stop", "stop", false),
                b("Pause", "cuelist/toggle", "", false),
                b("◀ Cue préc.", "cuelist/prev", "", false),
                b("Cue suiv. ▶", "cuelist/next", "", false),
                b("Noir", "noir", "accent", true),
            ],
        },
        OscTarget {
            name: "JingleStar".into(),
            host: "127.0.0.1".into(),
            port: 8000,
            query_port: 8001,
            prefix: "/jinglestar".into(),
            subscribe: true,
            feedback: jinglestar_feedback(),
            // Adresses sans numéro de module : JingleStar prend sa première Cuelist ou sa première
            // playlist, où qu'elles soient dans le projet.
            buttons: vec![
                b("GO", "go", "go", true),
                b("Tout arrêter", "stop_all", "stop", true),
                b("◀ Cue préc.", "cue/previous", "", false),
                b("Cue suiv. ▶", "cue/next", "", false),
                b("Pause cues", "cue/pause", "", false),
                b("Playlist ▶/❚❚", "playlist/pause", "", false),
            ],
        },
    ]
}

fn jinglestar_feedback() -> Vec<Feedback> {
    vec![
        f("cue/name", "En attente"),
        f("cue/remaining", "Reste (s)"),
        f("playlist/title", "Morceau"),
    ]
}

/// Réglages JingleStar écrits par OldStar 0.0.1 avant la correction : boutons visant les modules 1
/// (Cuelist) et 2 (Playlist), sans retour d'état. Un projet JingleStar neuf n'a que des modules
/// Jingles, si bien que ces boutons restaient sans effet et la pastille rouge. On les remplace par
/// les adresses sans numéro de module, si l'utilisateur ne les a pas modifiés.
fn upgrade_jinglestar(t: &mut OscTarget) {
    if t.prefix.trim().trim_matches('/') != "jinglestar" {
        return;
    }
    let mut old = false;
    for btn in &mut t.buttons {
        let new = match btn.address.trim().trim_start_matches('/') {
            "module/1/cue/previous" => "cue/previous",
            "module/1/cue/next" => "cue/next",
            "module/1/cue/pause" => "cue/pause",
            "module/2/playlist/pause" => "playlist/pause",
            _ => continue,
        };
        btn.address = new.into();
        old = true;
    }
    if old && !t.subscribe && t.feedback.is_empty() {
        t.subscribe = true;
        t.feedback = jinglestar_feedback();
    }
}

/// Réglages de vu-mètres écrits par les versions d'avant (adresses « Meter/InCh » et « Meter/Mix »
/// qu'aucune console Yamaha testée ne connaît, échelle 0 à 127) : remplacés par les valeurs
/// actuelles tant que l'utilisateur ne les a pas changés.
fn upgrade_meters(m: &mut MeterConfig) {
    let old = [
        "mtrstart MIXER:Current/Meter/InCh 100",
        "mtrstart MIXER:Current/Meter/Mix 100",
    ];
    if m.subscribe.iter().map(String::as_str).eq(old) {
        m.subscribe = MeterConfig::default().subscribe;
    }
    if m.raw_min == 0.0 && m.raw_max == 127.0 {
        m.raw_min = MeterConfig::default().raw_min;
    }
}

/// Une fenêtre capturée, retrouvée par un bout de son titre.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    /// Nom affiché sur l'iPad.
    pub name: String,
    /// Texte cherché dans le titre, sans tenir compte des majuscules ; plusieurs possibles
    /// séparés par « | ». Vide : le titre n'est pas regardé.
    pub title: String,
    /// Noms possibles du programme, avec * et ? (« lake*.exe ») ; vide : pas regardé.
    pub exe: Vec<String>,
    /// Bout du chemin du programme (« \Lake\ ») ; vide : pas regardé.
    /// Tous les critères remplis doivent correspondre ; si plusieurs fenêtres conviennent,
    /// la plus grande non réduite est prise.
    pub path: String,
    /// Images par seconde au plus.
    pub fps: u32,
    /// Largeur maximale de l'image envoyée (pixels), pour soulager le Wi-Fi et l'iPad 2.
    pub max_width: u32,
    pub jpeg_quality: u8,
    /// sendinput : clics réels (la fenêtre passe au premier plan) ;
    /// postmessage : messages envoyés à la fenêtre, qui peut rester derrière (selon l'appli).
    pub input: String,
    /// Recadrages affichés en grand (pixels de la zone cliente de la fenêtre).
    pub zones: Vec<Zone>,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            name: "Fenêtre".into(),
            title: String::new(),
            exe: vec![],
            path: String::new(),
            fps: 4,
            max_width: 1024,
            jpeg_quality: 60,
            input: "sendinput".into(),
            zones: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Zone {
    pub name: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

fn default_windows() -> Vec<WindowConfig> {
    vec![
        // Lake Controller : relevé en 8.1.7 (« Lake Controller.exe », titre « Lake Controller 8.1.7 »).
        // Le motif couvre les autres versions tant que l'exe commence par « Lake ».
        WindowConfig {
            name: "Lake".into(),
            exe: vec!["lake*.exe".into()],
            ..Default::default()
        },
        // Titres supposés des éditeurs Yamaha (à vérifier sur un PC où ils sont installés).
        WindowConfig {
            name: "Yamaha Editor".into(),
            title: "CL Editor|QL Editor|CL/QL Editor".into(),
            ..Default::default()
        },
        WindowConfig {
            name: "Bloc-notes".into(),
            title: "Bloc-notes|Notepad".into(),
            zones: vec![Zone {
                name: "Haut gauche".into(),
                x: 0,
                y: 0,
                w: 400,
                h: 300,
            }],
            ..Default::default()
        },
    ]
}

pub fn default_path() -> Option<PathBuf> {
    crate::APP.config_file("oldstar.json")
}

impl Config {
    /// Lit le fichier ; s'il manque, l'écrit avec les valeurs par défaut pour qu'on puisse le modifier.
    pub fn load_or_create(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut c: Self =
                    serde_json::from_str(&text).map_err(|e| format!("{} : {e}", path.display()))?;
                c.osc.iter_mut().for_each(upgrade_jinglestar);
                upgrade_meters(&mut c.yamaha.meters);
                Ok(c)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let c = Self::default();
                c.save(path)?;
                Ok(c)
            }
            Err(e) => Err(format!("{} : {e}", path.display())),
        }
    }

    /// Enregistrement sûr : fichier temporaire forcé sur le disque puis renommé, l'ancien gardé
    /// en `.bak` (une coupure de courant ne laisse jamais un fichier tronqué).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        star_core::document::write_atomic(path, text.as_bytes(), true)
            .map_err(|e| format!("{} : {e}", path.display()))
    }

    /// Réglages illisibles : le fichier est mis de côté (« oldstar.illisible-<date>.json »), pas
    /// écrasé, puis la copie `.bak` est essayée ; à défaut, les valeurs par défaut. Renvoie aussi
    /// le message à journaliser.
    pub fn recover(path: &Path, err: &str) -> (Self, String) {
        let aside = path.with_file_name(format!(
            "oldstar.illisible-{}.json",
            star_core::time::now(true)
        ));
        let kept = std::fs::copy(path, &aside).is_ok();
        let kept = if kept {
            format!(" ; fichier gardé : {}", aside.display())
        } else {
            String::new()
        };
        let bak = star_core::document::with_suffix(path, ".bak");
        match std::fs::read_to_string(&bak)
            .ok()
            .and_then(|t| serde_json::from_str::<Self>(&t).ok())
        {
            Some(mut c) => {
                c.osc.iter_mut().for_each(upgrade_jinglestar);
                (
                    c,
                    format!("Réglages illisibles ({err}), copie de secours chargée{kept}"),
                )
            }
            None => (
                Self::default(),
                format!("Réglages illisibles ({err}), valeurs par défaut{kept}"),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Réglages tronqués (coupure pendant l'écriture) : mis de côté, la copie .bak reprend.
    #[test]
    fn unreadable_settings_are_kept_and_backup_used() {
        let dir = std::env::temp_dir().join(format!("oldstar-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("oldstar.json");
        let mut c = Config::default();
        c.http_port = 8123;
        c.save(&path).unwrap();
        c.save(&path).unwrap();
        std::fs::write(&path, "{ tronqué").unwrap();
        let err = Config::load_or_create(&path).unwrap_err();
        let (back, msg) = Config::recover(&path, &err);
        assert_eq!(back.http_port, 8123, "{msg}");
        assert!(std::fs::read_dir(&dir).unwrap().flatten().any(|e| e
            .file_name()
            .to_string_lossy()
            .starts_with("oldstar.illisible-")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_jinglestar_buttons_are_upgraded() {
        let mut t = default_targets().remove(1);
        t.subscribe = false;
        t.feedback.clear();
        t.buttons[2].address = "module/1/cue/previous".into();
        t.buttons[5].address = "/module/2/playlist/pause".into();
        upgrade_jinglestar(&mut t);
        assert_eq!(t.buttons[2].address, "cue/previous");
        assert_eq!(t.buttons[5].address, "playlist/pause");
        assert!(t.subscribe);
        assert_eq!(t.feedback.len(), 3);
        // Un bouton choisi par l'utilisateur ne bouge pas.
        t.buttons[3].address = "module/3/cue/next".into();
        upgrade_jinglestar(&mut t);
        assert_eq!(t.buttons[3].address, "module/3/cue/next");
    }
}

#[cfg(test)]
mod tests_model {
    use super::*;

    #[test]
    fn la_dm3_est_reconnue() {
        assert!(is_dm3("DM3", ""));
        assert!(is_dm3("auto", "DM3 Standard"));
        assert!(!is_dm3("QL5", "QL5"));
        assert!(!is_dm3("auto", ""));
        assert!(is_ql1("auto", "QL1"));
        assert!(is_ql1("QL1", ""));
        assert!(!is_ql1("auto", "QL5"));
    }

    #[test]
    fn taille_des_modeles() {
        assert_eq!(yamaha_model_size("DM3 Standard"), Some((16, 6)));
        assert_eq!(yamaha_model_size("DM3"), Some((16, 6)));
        assert_eq!(yamaha_model_size("QL1"), Some((32, 16)));
        assert_eq!(yamaha_model_size("CL5"), Some((80, 24)));
        assert_eq!(yamaha_model_size("TF5"), None);
    }
}
