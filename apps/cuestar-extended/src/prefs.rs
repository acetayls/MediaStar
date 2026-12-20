//! Préférences propres à cette machine (moteur de décodage, rendu, écran de sortie).
//! Elles ne voyagent pas avec le spectacle : un même projet tourne sur deux PC réglés différemment.

use serde::{Deserialize, Serialize};
use star_core::i18n::tr;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decode {
    /// GPU si possible, repli automatique sur le CPU.
    #[default]
    Auto,
    /// Décodage matériel forcé (NVIDIA, Intel, AMD, Apple…).
    Gpu,
    /// Décodage logiciel uniquement.
    Cpu,
}

impl Decode {
    pub const ALL: [Decode; 3] = [Decode::Auto, Decode::Gpu, Decode::Cpu];
    pub fn label(self) -> &'static str {
        match self {
            Decode::Auto => tr("Auto (GPU, repli CPU)", "Auto (GPU, CPU fallback)"),
            Decode::Gpu => tr("GPU forcé", "GPU forced"),
            Decode::Cpu => tr("CPU seul", "CPU only"),
        }
    }
    /// Valeur de l'option `hwdec` de mpv.
    pub fn mpv_hwdec(self) -> &'static str {
        match self {
            Decode::Auto => "auto-safe",
            Decode::Gpu => {
                if cfg!(windows) {
                    "d3d11va,nvdec,dxva2"
                } else if cfg!(target_os = "macos") {
                    "videotoolbox"
                } else {
                    "vaapi,nvdec,vdpau"
                }
            }
            Decode::Cpu => "no",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RenderApi {
    #[default]
    Auto,
    Direct3D11,
    Vulkan,
    OpenGL,
}

impl RenderApi {
    pub fn available() -> &'static [RenderApi] {
        if cfg!(windows) {
            &[
                RenderApi::Auto,
                RenderApi::Direct3D11,
                RenderApi::Vulkan,
                RenderApi::OpenGL,
            ]
        } else {
            &[RenderApi::Auto, RenderApi::Vulkan, RenderApi::OpenGL]
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            RenderApi::Auto => "Auto",
            RenderApi::Direct3D11 => "Direct3D 11",
            RenderApi::Vulkan => "Vulkan",
            RenderApi::OpenGL => "OpenGL",
        }
    }
    /// Valeur de l'option `gpu-api` de mpv (None = choix de mpv).
    pub fn mpv_gpu_api(self) -> Option<&'static str> {
        match self {
            RenderApi::Auto => None,
            RenderApi::Direct3D11 => Some("d3d11"),
            RenderApi::Vulkan => Some("vulkan"),
            RenderApi::OpenGL => Some("opengl"),
        }
    }
}

/// Façon de caler les images de la vidéo sur les rafraîchissements de l'écran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cadence {
    /// Choix par fichier : recalage de vitesse quand l'écran tombe presque juste, sinon synchro audio.
    #[default]
    Auto,
    /// Comme Auto, et quand la cadence ne tombe pas juste sur l'écran (24 i/s sur 60 Hz), les
    /// deux images voisines sont fondues au lieu d'en répéter une (interpolation de mpv).
    Blend,
    /// Minutage sur l'horloge du son, sans correction.
    Audio,
    /// Vidéo très légèrement accélérée ou ralentie (moins de 1 %) pour tomber juste sur l'écran.
    Resample,
}

/// Unité du délai de sortie audio (il est toujours enregistré en millisecondes ; les trois
/// unités sont affichées côte à côte, la dernière modifiée est retenue).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DelayUnit {
    #[default]
    Ms,
    /// Images, à la cadence du FPS choisi (25 i/s en automatique).
    Frames,
    /// Mètres de propagation du son dans l'air (343 m/s).
    Meters,
}

/// Vitesse du son dans l'air à 20 °C, en m/s.
pub const SOUND_SPEED: f64 = 343.0;

impl DelayUnit {
    pub const ALL: [DelayUnit; 3] = [DelayUnit::Ms, DelayUnit::Frames, DelayUnit::Meters];
    /// Millisecondes → valeur dans cette unité.
    pub fn from_ms(self, ms: f64, fps: f64) -> f64 {
        match self {
            DelayUnit::Ms => ms,
            DelayUnit::Frames => {
                ms * if fps.is_finite() && fps >= 1.0 {
                    fps
                } else {
                    25.0
                } / 1000.0
            }
            DelayUnit::Meters => ms * SOUND_SPEED / 1000.0,
        }
    }
    /// Valeur dans cette unité → millisecondes.
    pub fn to_ms(self, v: f64, fps: f64) -> f64 {
        match self {
            DelayUnit::Ms => v,
            DelayUnit::Frames => {
                v * 1000.0
                    / if fps.is_finite() && fps >= 1.0 {
                        fps
                    } else {
                        25.0
                    }
            }
            DelayUnit::Meters => v * 1000.0 / SOUND_SPEED,
        }
    }
}

/// Fréquences proposées dans le choix « FPS » des Préférences (Hz, entières comme sous Windows).
pub const FPS_CHOICES: [f64; 9] = [24.0, 25.0, 30.0, 48.0, 50.0, 60.0, 100.0, 120.0, 144.0];

/// Libellé d'un choix « FPS » : le nombre seul.
pub fn fps_label(fps: f64) -> String {
    format!("{fps:.0}")
}

impl Cadence {
    pub const ALL: [Cadence; 4] = [
        Cadence::Blend,
        Cadence::Auto,
        Cadence::Audio,
        Cadence::Resample,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Cadence::Blend => tr(
                "Mélange d'images (conseillé)",
                "Frame blending (recommended)",
            ),
            Cadence::Auto => tr("Automatique, sans mélange", "Automatic, no blending"),
            Cadence::Audio => tr("Sur le son", "On the sound"),
            Cadence::Resample => tr(
                "Sur l'écran (vitesse ajustée)",
                "On the screen (speed adjusted)",
            ),
        }
    }
    /// Explication affichée sous le choix.
    pub fn help(self) -> &'static str {
        match self {
            Cadence::Blend => tr("Mélange d'images : comme Automatique, et quand la cadence de la vidéo ne tombe pas juste sur l'écran (24 i/s sur 60 Hz), CueStar fond les deux images voisines au lieu d'en répéter une. Sans effet quand les cadences correspondent, et jamais sur les mires de test.", "Frame blending: like Automatic, and when the video frame rate does not match the screen (24 fps on 60 Hz), CueStar blends the two neighbouring frames instead of repeating one. No effect when the rates match, and never on test patterns."),
            Cadence::Auto => tr("Automatique : CueStar choisit pour chaque vidéo entre « Sur le son » et « Sur l'écran », selon sa cadence et la fréquence de l'écran.", "Automatic: CueStar picks “On the sound” or “On the screen” for each video, from its frame rate and the screen refresh rate."),
            Cadence::Audio => tr("Sur le son : la vidéo suit l'horloge du son, à sa vitesse exacte. Si la cadence ne tombe pas juste sur l'écran (24 i/s sur 60 Hz), une image reste de temps en temps un peu plus longtemps.", "On the sound: the video follows the audio clock, at its exact speed. If the frame rate does not match the screen (24 fps on 60 Hz), a frame now and then stays a little longer."),
            Cadence::Resample => tr("Sur l'écran : la vidéo est très légèrement accélérée ou ralentie (moins de 1 %) pour que chaque image tombe juste sur un rafraîchissement de l'écran. Mouvements plus réguliers, son recalé.", "On the screen: the video is very slightly sped up or slowed down (less than 1 %) so that each frame lands exactly on a screen refresh. Smoother motion, sound resampled."),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MachinePrefs {
    pub decode: Decode,
    pub render: RenderApi,
    /// Rendu léger (vo=gpu, profil rapide) pour les petites machines.
    pub light: bool,
    /// Écran de sortie, par nom de moniteur. None = premier écran secondaire.
    pub screen: Option<String>,
    /// Quand l'ordinateur n'a qu'un écran : sortie dans une fenêtre plutôt qu'en plein écran sur la régie.
    /// Retenu par le bouton « Plein écran » de la barre du haut (plus de case dans les Préférences).
    pub windowed_if_single: bool,
    /// Calage des images sur l'écran.
    pub cadence: Cadence,
    /// FPS de sortie : l'écran de sortie est forcé sur cette fréquence à l'ouverture de la sortie
    /// (rétablie en quittant). None = pas encore choisi : l'écran garde sa fréquence.
    pub fps: Option<f64>,
    /// L'écran reste sur le FPS de sortie quand la sortie se ferme (pas de resynchronisation).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_refresh: bool,
    /// Interpolation : fond deux images voisines pour lisser un rythme irrégulier (24 i/s sur 60 Hz…).
    pub interpolation: bool,
    /// Le mélange d'images a déjà été proposé : il remplace une seule fois l'ancien choix
    /// « Automatique » des réglages existants.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub blend_offered: bool,
    /// Ancienne option « Adapter la fréquence de l'écran à la vidéo », retirée : le FPS de sortie
    /// la remplace. Gardée pour relire et réécrire machine.json à l'identique.
    pub adapt_refresh: bool,
    /// Mapping 4 coins de l'image sur l'écran de sortie.
    pub warp: Warp,
    /// Sortie audio (nom mpv `audio-device`) ; None = sortie par défaut du système.
    pub audio_device: Option<String>,
    /// Volume général de la sortie (0 à 100).
    pub volume: f64,
    /// Délai de la sortie audio, en millisecondes (son retardé par rapport à l'image).
    pub audio_delay_ms: f64,
    /// Unité d'affichage du délai.
    pub audio_delay_unit: DelayUnit,
    /// Empêche la mise en veille de l'écran et du système tant que CueStar est ouvert.
    pub prevent_sleep: bool,
    /// Langue de l'interface.
    pub language: star_core::i18n::Lang,
    /// Échap met la sortie au noir.
    pub escape_black: bool,
    /// Anti double-GO : un second GO dans ce délai (ms) est ignoré (0 = désactivé).
    pub double_go_ms: u32,
    /// Temps affichés en timecode HH:MM:SS:FF au lieu de minutes:secondes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timecode: bool,
    /// Niveaux du journal cochés (Debug, Info, Alerte, Critique) : ils décident aussi de ce que
    /// montre la barre du bas. Première installation : ni Info ni Debug.
    #[serde(skip_serializing_if = "is_default_levels")]
    pub log_levels: [bool; 4],
    /// Sortie NDI : l'image de la sortie est aussi envoyée sur le réseau (réglée à chaud).
    #[serde(skip_serializing_if = "NdiPrefs::is_default")]
    pub ndi: NdiPrefs,
}

/// Réglages de la sortie NDI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NdiPrefs {
    pub enabled: bool,
    /// Nom de la source sur le réseau (les récepteurs voient « MACHINE (nom) »).
    pub name: String,
    /// Taille personnalisée (sinon celle de l'écran de sortie).
    pub custom_size: bool,
    /// Taille personnalisée en pixels, gardée même quand elle n'est pas choisie.
    pub width: u32,
    pub height: u32,
    /// Le mapping 4 coins est appliqué à l'image NDI (sinon elle part droite).
    pub mapping: bool,
    /// Cadence NDI en fraction (25/1, 30000/1001…) ; None : celle de l'écran de sortie.
    pub fps: Option<(i32, i32)>,
}

/// Cadences NDI proposées (numérateur, dénominateur).
pub const NDI_RATES: [(i32, i32); 8] = [
    (24000, 1001),
    (24, 1),
    (25, 1),
    (30000, 1001),
    (30, 1),
    (50, 1),
    (60000, 1001),
    (60, 1),
];

/// « 25 i/s », « 29,97 i/s »…
pub fn ndi_rate_label(r: (i32, i32)) -> String {
    let v = r.0 as f64 / r.1.max(1) as f64;
    let s = if r.1 == 1 {
        format!("{}", r.0)
    } else {
        format!("{v:.3}").trim_end_matches('0').to_string()
    };
    let s = if star_core::i18n::is_en() {
        s
    } else {
        s.replace('.', ",")
    };
    format!("{s} {}", star_core::i18n::tr("i/s", "fps"))
}

impl Default for NdiPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            name: "CueStar Extended".into(),
            custom_size: false,
            width: 1920,
            height: 1080,
            mapping: false,
            fps: None,
        }
    }
}

/// Taille personnalisée NDI admise : de 64 à 7680 pixels, en nombres pairs.
pub fn ndi_dim(v: u32) -> u32 {
    v.clamp(64, 7680) & !1
}

impl NdiPrefs {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn format(&self) -> crate::protocol::NdiFormat {
        crate::protocol::NdiFormat {
            size: self
                .custom_size
                .then(|| (ndi_dim(self.width), ndi_dim(self.height))),
            mapping: self.mapping,
            fps: self.fps.filter(|r| r.0 > 0 && r.1 > 0),
        }
    }

    /// Demande au moteur de sortie : (nom, image envoyée), ou None si la sortie NDI est coupée.
    pub fn request(&self) -> Option<(String, crate::protocol::NdiFormat)> {
        self.enabled.then(|| (self.name.clone(), self.format()))
    }

    pub fn command(&self) -> crate::protocol::Command {
        crate::protocol::Command::Ndi {
            on: self.enabled,
            name: self.name.clone(),
            format: self.format(),
        }
    }
}

/// Niveaux du journal à la première installation : Alerte et Critique seulement.
pub const DEFAULT_LOG_LEVELS: [bool; 4] = [false, false, true, true];

fn is_default_levels(l: &[bool; 4]) -> bool {
    *l == DEFAULT_LOG_LEVELS
}

/// Mapping 4 coins : position des coins de l'image (haut-gauche, haut-droit, bas-droit,
/// bas-gauche), en fraction de l'écran (0 à 1, origine en haut à gauche).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Warp {
    pub enabled: bool,
    pub corners: [[f32; 2]; 4],
    /// Points intermédiaires (milieux des bords et centre) en service.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mesh: bool,
    /// Décalage des points intermédiaires par rapport à leur place sur la perspective des
    /// coins (haut, droite, bas, gauche, centre), en fraction de l'écran : ils suivent les coins.
    #[serde(skip_serializing_if = "no_offset")]
    pub mesh_offsets: [[f32; 2]; 5],
    /// Bord adouci de l'image déformée, en pixels (contre le crénelage).
    #[serde(skip_serializing_if = "default_feather")]
    pub feather: f32,
}

fn no_offset(v: &[[f32; 2]; 5]) -> bool {
    v.iter().all(|p| p[0] == 0.0 && p[1] == 0.0)
}

fn default_feather(v: &f32) -> bool {
    *v == Warp::FEATHER
}

impl Warp {
    pub const IDENTITY: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    pub const FEATHER: f32 = 3.0;
    /// Déformation réglée (même inactive).
    pub fn geom(&self) -> crate::protocol::WarpGeom {
        crate::protocol::WarpGeom {
            corners: self.corners,
            mesh: self.mesh.then_some(self.mesh_offsets),
            feather: self.feather,
        }
    }
    /// Déformation à appliquer, ou None si le mapping est inactif ou neutre.
    pub fn active(&self) -> Option<crate::protocol::WarpGeom> {
        let bent = self.mesh && !no_offset(&self.mesh_offsets);
        (self.enabled && (self.corners != Self::IDENTITY || bent)).then(|| self.geom())
    }
}

impl Default for Warp {
    fn default() -> Self {
        Self {
            enabled: false,
            corners: Self::IDENTITY,
            mesh: false,
            mesh_offsets: [[0.0; 2]; 5],
            feather: Self::FEATHER,
        }
    }
}

impl Default for MachinePrefs {
    fn default() -> Self {
        Self {
            decode: Decode::Auto,
            render: RenderApi::Auto,
            light: false,
            screen: None,
            windowed_if_single: true,
            cadence: Cadence::Blend,
            fps: None,
            keep_refresh: false,
            interpolation: false,
            blend_offered: false,
            adapt_refresh: false,
            warp: Warp::default(),
            audio_device: None,
            volume: 100.0,
            audio_delay_ms: 0.0,
            audio_delay_unit: DelayUnit::Ms,
            prevent_sleep: true,
            language: star_core::i18n::Lang::Fr,
            escape_black: true,
            double_go_ms: 300,
            timecode: false,
            log_levels: DEFAULT_LOG_LEVELS,
            ndi: NdiPrefs::default(),
        }
    }
}

pub(crate) fn path() -> Option<PathBuf> {
    crate::project::APP.config_file("machine.json")
}

impl MachinePrefs {
    /// Mêmes réglages de moteur (ceux qui demandent de relancer la sortie).
    pub fn same_engine(&self, o: &Self) -> bool {
        let mut a = self.clone();
        a.warp = o.warp;
        a.audio_device = o.audio_device.clone();
        a.volume = o.volume;
        a.audio_delay_ms = o.audio_delay_ms;
        a.audio_delay_unit = o.audio_delay_unit;
        a.prevent_sleep = o.prevent_sleep;
        a.language = o.language;
        a.escape_black = o.escape_black;
        a.double_go_ms = o.double_go_ms;
        a.log_levels = o.log_levels;
        a.windowed_if_single = o.windowed_if_single;
        a.ndi = o.ndi.clone();
        a == *o
    }

    pub fn load() -> Self {
        let mut m: Self = path()
            .and_then(|p| star_core::prefs::load(&p))
            .unwrap_or_default();
        // Réglages d'avant le mélange d'images : « Automatique » passe au nouveau choix conseillé.
        if !m.blend_offered {
            m.blend_offered = true;
            if m.cadence == Cadence::Auto {
                m.cadence = Cadence::Blend;
            }
            m.save();
        }
        m
    }
    pub fn save(&self) {
        if let Some(p) = path() {
            let _ = star_core::prefs::save(&p, self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delai_audio_dans_les_trois_unites() {
        // 40 ms = 1 image à 25 i/s = 13,72 m de propagation.
        assert_eq!(DelayUnit::Frames.from_ms(40.0, 25.0), 1.0);
        assert!((DelayUnit::Meters.from_ms(40.0, 25.0) - 13.72).abs() < 1e-9);
        for unit in DelayUnit::ALL {
            for fps in [23.976, 25.0, 50.0, 59.94, 144.0] {
                for ms in [0.0, 1.0, 40.0, 333.3, 2000.0] {
                    let back = unit.to_ms(unit.from_ms(ms, fps), fps);
                    assert!((back - ms).abs() < 1e-9, "{unit:?} {fps} {ms} → {back}");
                }
            }
            // Cadence inconnue ou absurde : 25 i/s, jamais un délai infini.
            for fps in [0.0, -1.0, f64::NAN] {
                assert!(unit.to_ms(1.0, fps).is_finite() && unit.from_ms(40.0, fps).is_finite());
            }
        }
    }
}
