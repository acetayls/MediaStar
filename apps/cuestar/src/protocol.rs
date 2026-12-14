//! Messages entre la régie et le moteur de sortie : une ligne JSON par message,
//! sur l'entrée standard (commandes) et la sortie standard (événements) du moteur.

use serde::{Deserialize, Serialize};
use star_core::i18n::tr;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    /// Charge un média (vidéo, image, son) et le lance, ou le met en attente sur sa première image.
    /// `looping` : en boucle ; `hold` : garde la dernière image à la fin (sinon fin = Ended).
    Load {
        path: String,
        paused: bool,
        looping: bool,
        hold: bool,
        #[serde(default)]
        transition: Transition,
        /// Réglages d'édition du média : points, boucle, fondus au noir, volume, EQ.
        #[serde(default)]
        clip: Clip,
        /// Avec `hold` : la dernière image reste, mais la fin est quand même signalée (Ended),
        /// pour enchaîner sur le cue suivant sans passer par le noir.
        #[serde(default)]
        signal_end: bool,
    },
    /// Prépare un média sans l'afficher : ouvert sur le lecteur en attente, arrêté sur sa
    /// première image. Le `Load` suivant du même média (coupe ou fondu enchaîné) part alors
    /// tout de suite. Sans effet avec un seul lecteur (affichage de secours).
    Prepare {
        path: String,
        looping: bool,
        #[serde(default)]
        clip: Clip,
    },
    /// Réglages d'édition du média en cours, modifiés pendant la lecture : volume, EQ et
    /// fondus s'appliquent tout de suite ; les points au prochain chargement.
    SetClip {
        clip: Clip,
    },
    Play,
    Pause,
    /// Arrête la lecture : écran noir.
    Stop,
    /// Arrête la lecture après un fondu au noir de l'image et du son (GO BACK) ; sans fondu
    /// possible (rien à l'écran, affichage de secours), comme `Stop`.
    FadeStop {
        secs: f64,
    },
    /// Calque noir au-dessus des médias : l'image disparaît, la lecture continue dessous ;
    /// `on` faux la fait revenir telle qu'elle est à ce moment-là.
    Blackout {
        on: bool,
    },
    Seek {
        seconds: f64,
    },
    /// Volume 0 à 100.
    Volume {
        value: f64,
    },
    /// Affiche une mire de test (None : la retire, écran noir).
    Pattern {
        kind: Option<PatternKind>,
    },
    /// Mapping de l'image (None : image droite) et repères affichés sur la sortie pendant le
    /// réglage (None : rien).
    Warp {
        geom: Option<WarpGeom>,
        guides: Option<WarpGuides>,
    },
    /// Lance un diaporama : le moteur de sortie tient le minutage et l'enchaînement.
    /// `transition` : passage d'un média au suivant quand celui qui part est une photo.
    /// `photo_seconds` à 0 : passage manuel (chaque photo reste jusqu'à `Next`).
    Slideshow {
        items: Vec<String>,
        photo_seconds: f64,
        looping: bool,
        shuffle: bool,
        fit: Fit,
        video_sound: bool,
        #[serde(default)]
        transition: Transition,
        /// Cadrage propre à chaque média (None : celui du diaporama), dans l'ordre de `items`.
        #[serde(default)]
        framings: Vec<Option<Framing>>,
        /// Position de départ dans la lecture (double-clic sur un média, sortie relancée).
        #[serde(default)]
        start: usize,
    },
    /// Nouvelle liste du diaporama en cours (média masqué ou réaffiché, cadrage changé) : le
    /// média affiché reste, sauf s'il n'y est plus (on passe alors au suivant).
    SlideshowItems {
        items: Vec<String>,
        #[serde(default)]
        framings: Vec<Option<Framing>>,
    },
    /// Cadrage de l'image affichée, changé à chaud (None : aucun).
    SetFraming {
        framing: Option<Framing>,
    },
    /// Réglages du diaporama en cours, appliqués à chaud (sans recharger le média affiché).
    SlideshowSettings {
        photo_seconds: f64,
        looping: bool,
        shuffle: bool,
        video_sound: bool,
        #[serde(default)]
        transition: Transition,
    },
    /// Sortie audio (nom mpv `audio-device` ; None = automatique), à chaud.
    AudioDevice {
        name: Option<String>,
    },
    /// Délai de la sortie audio en millisecondes, à chaud.
    AudioDelay {
        ms: f64,
    },
    /// Change l'ajustement des images en cours de diaporama.
    SetFit {
        fit: Fit,
    },
    Next,
    Prev,
    /// Va au média n° `index` (0 = premier) du diaporama.
    Goto {
        index: usize,
    },
    /// Retour image vers la régie, à la cadence de la vidéo.
    Monitor {
        on: bool,
    },
    /// Fenêtre de sortie en plein écran ou dans une fenêtre (None : bascule), sans toucher à la lecture.
    Fullscreen {
        on: Option<bool>,
    },
    Quit,
    /// Sortie NDI (image de la sortie envoyée sur le réseau), à chaud : nom de la source et
    /// hauteur maximale de l'image (0 : celle de l'écran de sortie).
    Ndi {
        on: bool,
        name: String,
        #[serde(default)]
        format: NdiFormat,
    },
}

/// Réglages d'édition d'un cue, comme ceux d'un jingle de
/// JingleStar : volume, points d'entrée et de sortie, boucle, fondus (au noir pour l'image)
/// et égaliseur de la bande son. Enregistré tel quel dans le projet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    #[serde(flatten)]
    pub sound: star_core::sound::SoundSettings,
    /// Durée d'affichage d'une image fixe en secondes (None : jusqu'au média suivant).
    pub image_secs: Option<f64>,
    /// Rotation de l'image en degrés, dans le sens des aiguilles d'une montre (0, 90, 180, 270).
    #[serde(skip_serializing_if = "is_zero")]
    pub rotate: u16,
    /// Cadrage de l'image (Présentation) : ajustement, taille, position, rognage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framing: Option<Framing>,
}

/// Cadrage d'une image sur la sortie : ajustement, taille, position et rognage.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Framing {
    /// Ajustement propre (None : celui du module).
    pub fit: Option<Fit>,
    /// Taille (1 : normale).
    pub scale: f32,
    /// Décalage horizontal et vertical, en fraction de la taille de l'image (0 : centrée).
    pub pan: [f32; 2],
    /// Rognage à gauche, en haut, à droite, en bas, en fraction de l'image.
    pub crop: [f32; 4],
}

impl Default for Framing {
    fn default() -> Self {
        Self {
            fit: None,
            scale: 1.0,
            pan: [0.0; 2],
            crop: [0.0; 4],
        }
    }
}

impl Framing {
    /// Rognage borné : il reste toujours au moins 10 % de l'image dans chaque sens.
    pub fn crop_clamped(&self) -> [f32; 4] {
        let c = self.crop.map(|v| {
            if v.is_finite() {
                v.clamp(0.0, 0.45)
            } else {
                0.0
            }
        });
        c
    }

    pub fn has_crop(&self) -> bool {
        self.crop_clamped().iter().any(|v| *v > 0.0005)
    }

    /// Ni taille, ni position, ni rognage (l'ajustement seul peut être choisi).
    pub fn is_neutral(&self) -> bool {
        (self.scale - 1.0).abs() < 0.001 && self.pan == [0.0; 2] && !self.has_crop()
    }
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

impl Clip {
    /// Vrai si l'élément est lu tel quel (aucun réglage d'édition).
    pub fn is_plain(&self) -> bool {
        let s = &self.sound;
        s.volume_db == 0.0
            && s.start <= 0.0
            && s.end.is_none()
            && s.fade_in <= 0.0
            && s.fade_out <= 0.0
            && s.eq.is_flat()
            && self.image_secs.is_none()
            && self.rotation() == 0
    }

    /// Rotation ramenée à 0, 90, 180 ou 270 degrés.
    pub fn rotation(&self) -> u16 {
        (self.rotate % 360) / 90 * 90
    }

    /// Remet dans leurs bornes les valeurs aberrantes.
    pub fn sanitize(&mut self) {
        self.sound.sanitize(10.0);
        self.image_secs = self
            .image_secs
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.clamp(0.1, 86_400.0));
        self.rotate = self.rotation();
    }
}

/// Déformation de l'image sur l'écran de sortie : quatre coins (haut-gauche, haut-droit,
/// bas-droit, bas-gauche, en fraction de l'écran), et en option les points intermédiaires
/// (milieux des bords haut, droit, bas, gauche, puis centre), donnés comme décalage par rapport
/// à leur place sur la perspective des quatre coins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WarpGeom {
    pub corners: [[f32; 2]; 4],
    pub mesh: Option<[[f32; 2]; 5]>,
    /// Bord adouci, en pixels de l'écran (0 : bord net).
    pub feather: f32,
}

/// Repères du réglage sur la sortie : contour, poignées numérotées (9 avec les points
/// intermédiaires), grille en option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WarpGuides {
    /// Poignée choisie (0 à 3 : coins, 4 à 8 : points intermédiaires).
    pub selected: usize,
    pub grid: bool,
}

/// Passage d'un média au suivant.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transition {
    pub kind: TransitionKind,
    /// Durée totale en secondes (pour « Noir » : moitié en fondu sortant, moitié en entrant).
    pub secs: f64,
    /// Sens du mouvement (Pousser, Couvrir, Découvrir, Volet).
    #[serde(skip_serializing_if = "is_default")]
    pub direction: Direction,
    /// Couleur traversée par « Fondu par une couleur » (RVB).
    #[serde(skip_serializing_if = "is_white")]
    pub color: [u8; 3],
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn is_white(c: &[u8; 3]) -> bool {
    *c == WHITE
}

const WHITE: [u8; 3] = [255, 255, 255];

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: TransitionKind::Cut,
            secs: 1.0,
            direction: Direction::default(),
            color: WHITE,
        }
    }
}

impl Transition {
    pub const fn new(kind: TransitionKind, secs: f64) -> Self {
        Self {
            kind,
            secs,
            direction: Direction::Left,
            color: WHITE,
        }
    }

    /// Transition qui mélange deux images (deux lecteurs et l'affichage composé).
    pub fn is_composite(&self) -> bool {
        self.kind.is_composite() && self.secs > 0.0
    }

    /// Remet dans leurs bornes les valeurs aberrantes.
    pub fn sanitize(&mut self, max_secs: f64) {
        self.secs = if self.secs.is_finite() {
            self.secs.clamp(0.0, max_secs)
        } else {
            1.0
        };
    }

    /// Code de la transition pour le compositeur (`fx.x` du shader).
    pub fn shader_code(&self) -> f32 {
        match self.kind {
            TransitionKind::Cut | TransitionKind::Black | TransitionKind::Crossfade => 0.0,
            TransitionKind::Dip => 1.0,
            TransitionKind::Push => 2.0,
            TransitionKind::Cover => 3.0,
            TransitionKind::Uncover => 4.0,
            TransitionKind::Wipe => 5.0,
            TransitionKind::Iris => 6.0,
            TransitionKind::Zoom => 7.0,
        }
    }

    /// Nom court (liste de la conduite).
    pub fn short_label(&self) -> String {
        let secs = format!("{:.1} s", self.secs);
        match self.kind {
            TransitionKind::Cut => self.kind.label().to_string(),
            k if k.has_direction() => format!("{} {} {secs}", k.label(), self.direction.arrow()),
            k => format!("{} {secs}", k.label()),
        }
    }
}

/// Types de transition. Les noms anglais (Cut, Black, Crossfade) sont ceux des projets 0.0.1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionKind {
    /// Coupe franche.
    #[default]
    Cut,
    /// Fondu au noir puis fondu d'ouverture.
    Black,
    /// Fondu enchaîné (demande le moteur de composition).
    Crossfade,
    /// Fondu par une couleur : l'image part vers la couleur, puis la nouvelle en sort.
    Dip,
    /// La nouvelle image pousse l'ancienne hors de l'écran.
    Push,
    /// La nouvelle image glisse par-dessus l'ancienne.
    Cover,
    /// L'ancienne image glisse hors de l'écran et découvre la nouvelle.
    Uncover,
    /// Volet : un bord adouci balaie l'écran.
    Wipe,
    /// Cercle qui s'ouvre depuis le centre.
    Iris,
    /// L'ancienne image avance vers le spectateur en s'effaçant, la nouvelle arrive derrière.
    Zoom,
}

impl TransitionKind {
    pub const ALL: [TransitionKind; 10] = [
        TransitionKind::Cut,
        TransitionKind::Crossfade,
        TransitionKind::Black,
        TransitionKind::Dip,
        TransitionKind::Push,
        TransitionKind::Cover,
        TransitionKind::Uncover,
        TransitionKind::Wipe,
        TransitionKind::Iris,
        TransitionKind::Zoom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TransitionKind::Cut => tr("Coupe", "Cut"),
            TransitionKind::Black => tr("Fondu au noir", "Fade to black"),
            TransitionKind::Crossfade => tr("Fondu enchaîné", "Crossfade"),
            TransitionKind::Dip => tr("Fondu par une couleur", "Dip to colour"),
            TransitionKind::Push => tr("Pousser", "Push"),
            TransitionKind::Cover => tr("Couvrir", "Cover"),
            TransitionKind::Uncover => tr("Découvrir", "Uncover"),
            TransitionKind::Wipe => tr("Volet", "Wipe"),
            TransitionKind::Iris => "Iris",
            TransitionKind::Zoom => "Zoom",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            TransitionKind::Cut => tr(
                "Passage direct au média suivant",
                "Straight to the next media",
            ),
            TransitionKind::Black => tr(
                "Fondu au noir, puis fondu d'ouverture (le média suivant démarre au noir)",
                "Fade to black, then fade in (the next media starts from black)",
            ),
            TransitionKind::Crossfade => tr(
                "Le média suivant apparaît pendant que le précédent disparaît",
                "The next media appears while the previous one fades out",
            ),
            TransitionKind::Dip => tr(
                "L'image passe par une couleur (blanc, noir…), puis le média suivant en sort",
                "The picture dips to a colour (white, black…), then the next media comes out of it",
            ),
            TransitionKind::Push => tr(
                "Le média suivant pousse le précédent hors de l'écran",
                "The next media pushes the previous one off the screen",
            ),
            TransitionKind::Cover => tr(
                "Le média suivant glisse par-dessus le précédent",
                "The next media slides over the previous one",
            ),
            TransitionKind::Uncover => tr(
                "Le média précédent glisse hors de l'écran et découvre le suivant",
                "The previous media slides off the screen and reveals the next one",
            ),
            TransitionKind::Wipe => tr(
                "Un bord adouci balaie l'écran",
                "A soft edge sweeps across the screen",
            ),
            TransitionKind::Iris => tr(
                "Un cercle s'ouvre depuis le centre",
                "A circle opens from the centre",
            ),
            TransitionKind::Zoom => tr(
                "Le média précédent avance en s'effaçant, le suivant arrive derrière",
                "The previous media moves forward as it fades, the next one arrives behind",
            ),
        }
    }

    /// Mélange deux images : demande les deux lecteurs de l'affichage composé (sinon, la
    /// sortie se replie sur un fondu par le noir).
    pub fn is_composite(self) -> bool {
        !matches!(self, TransitionKind::Cut | TransitionKind::Black)
    }

    pub fn has_direction(self) -> bool {
        matches!(
            self,
            TransitionKind::Push
                | TransitionKind::Cover
                | TransitionKind::Uncover
                | TransitionKind::Wipe
        )
    }

    /// Nom reçu par OSC (`cuelist/transition push`…), en anglais ou en français.
    pub fn from_name(s: &str) -> Option<TransitionKind> {
        Some(match s.to_lowercase().as_str() {
            "cut" | "coupe" => TransitionKind::Cut,
            "black" | "noir" => TransitionKind::Black,
            "fade" | "crossfade" | "fondu" => TransitionKind::Crossfade,
            "dip" | "couleur" | "color" => TransitionKind::Dip,
            "push" | "pousser" => TransitionKind::Push,
            "cover" | "slide" | "couvrir" | "glisser" => TransitionKind::Cover,
            "uncover" | "decouvrir" | "découvrir" => TransitionKind::Uncover,
            "wipe" | "volet" | "balayage" => TransitionKind::Wipe,
            "iris" | "cercle" | "circle" => TransitionKind::Iris,
            "zoom" => TransitionKind::Zoom,
            _ => return None,
        })
    }
}

/// Sens du mouvement d'une transition : celui de la nouvelle image (« vers la gauche » : elle
/// entre par la droite).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Direction::Left => tr("Vers la gauche", "To the left"),
            Direction::Right => tr("Vers la droite", "To the right"),
            Direction::Up => tr("Vers le haut", "Upwards"),
            Direction::Down => tr("Vers le bas", "Downwards"),
        }
    }

    pub fn arrow(self) -> &'static str {
        match self {
            Direction::Left => "←",
            Direction::Right => "→",
            Direction::Up => "↑",
            Direction::Down => "↓",
        }
    }

    /// Vecteur du mouvement dans l'image (y vers le bas).
    pub fn vector(self) -> [f32; 2] {
        match self {
            Direction::Left => [-1.0, 0.0],
            Direction::Right => [1.0, 0.0],
            Direction::Up => [0.0, -1.0],
            Direction::Down => [0.0, 1.0],
        }
    }
}

/// Mires de test de la sortie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternKind {
    Bars,
    Moving,
    /// Mire de synchro (timecode, mouvement, images perdues, bip son / image) à 25 i/s.
    Sync25,
    /// Même mire à 50 i/s (équivalent progressif du 1080i50).
    Sync50,
    /// Même mire à 60 i/s.
    Sync60,
    Grid,
    White,
    Grey,
    Black,
    Red,
    Green,
    Blue,
}

impl PatternKind {
    pub const ALL: [PatternKind; 12] = [
        PatternKind::Bars,
        PatternKind::Moving,
        PatternKind::Sync25,
        PatternKind::Sync50,
        PatternKind::Sync60,
        PatternKind::Grid,
        PatternKind::White,
        PatternKind::Grey,
        PatternKind::Black,
        PatternKind::Red,
        PatternKind::Green,
        PatternKind::Blue,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PatternKind::Bars => tr("Barres SMPTE", "SMPTE bars"),
            PatternKind::Moving => tr("Mire animée", "Moving pattern"),
            PatternKind::Sync25 => tr("Synchro 25 i/s", "Sync 25 fps"),
            PatternKind::Sync50 => tr("Synchro 50 i/s", "Sync 50 fps"),
            PatternKind::Sync60 => tr("Synchro 60 i/s", "Sync 60 fps"),
            PatternKind::Grid => tr("Grille", "Grid"),
            PatternKind::White => tr("Blanc", "White"),
            PatternKind::Grey => tr("Gris 50 %", "Grey 50 %"),
            PatternKind::Black => tr("Noir", "Black"),
            PatternKind::Red => tr("Rouge", "Red"),
            PatternKind::Green => tr("Vert", "Green"),
            PatternKind::Blue => tr("Bleu", "Blue"),
        }
    }
    /// Source mpv (filtre lavfi) à la taille de la sortie.
    pub fn lavfi(self, w: u32, h: u32) -> String {
        let solid = |c: &str| format!("av://lavfi:color=c={c}:size={w}x{h}:rate=25");
        match self {
            PatternKind::Bars => format!("av://lavfi:smptehdbars=size={w}x{h}:rate=25"),
            PatternKind::Moving => format!("av://lavfi:testsrc2=size={w}x{h}:rate=60"),
            PatternKind::Sync25 => format!("av://lavfi:{}", sync_graph(w, h, 25)),
            PatternKind::Sync50 => format!("av://lavfi:{}", sync_graph(w, h, 50)),
            PatternKind::Sync60 => format!("av://lavfi:{}", sync_graph(w, h, 60)),
            PatternKind::Grid => format!(
                "av://lavfi:color=c=black:size={w}x{h}:rate=25,drawgrid=w={}:h={}:t=2:c=white,drawbox=x=0:y=0:w={w}:h={h}:t=4:c=white",
                (w / 16).max(1),
                (h / 9).max(1)
            ),
            PatternKind::White => solid("white"),
            PatternKind::Grey => solid("0x808080"),
            PatternKind::Black => solid("black"),
            PatternKind::Red => solid("red"),
            PatternKind::Green => solid("0x00ff00"),
            PatternKind::Blue => solid("blue"),
        }
    }
}

/// Mire de synchro, en graphe lavfi (image `out0`, son `out1`) :
/// - barres de couleur, zones de sécurité 93 % et 90 %, repères au milieu des bords (recadrage),
///   carré en bas à gauche (proportions) ;
/// - petites barres qui vont et viennent (fluidité du mouvement) et timecode ;
/// - carrés allumés une image sur 2, 3, 4 et 5 (images perdues ou doublées) ;
/// - carré « bip » allumé une image par seconde, en même temps qu'un bip de 1 kHz à −18 dBFS ;
///   le reste du temps, un son continu de 440 Hz à −20 dBFS (coupures du son).
pub fn sync_graph(w: u32, h: u32, fps: u32) -> String {
    let s = h as f64 / 1080.0;
    let px = |v: f64| (v * s).round().max(1.0) as i64;
    let (w, h) = (w as i64, h as i64);
    let (q, fs) = (px(80.0), px(36.0));
    let rh = px(130.0);
    let rw = (rh as f64 * 16.0 / 9.0).round() as i64;
    let band_y = (h as f64 * 0.20).round() as i64;
    let band_h = (h as f64 * 0.44).round() as i64;
    let line = px(3.0).max(2);
    let pct = |v: i64, p: f64| (v as f64 * p).round() as i64;
    let mut g = vec![
        format!("smptehdbars=size={w}x{h}:rate={fps}[b]"),
        format!("smptebars=size={rw}x{rh}:rate={fps}[r]"),
    ];
    for k in 0..5 {
        g.push(format!("color=c=white:size={q}x{q}:rate={fps}[c{k}]"));
    }
    let (m, t) = (px(60.0), px(12.0));
    let sq = pct(h, 0.16);
    g.push(format!(
        "[b]drawbox=x=0:y={band_y}:w={w}:h={band_h}:c=black:t=fill,\
         drawbox=x={}:y={}:w={}:h={}:c=yellow:t={line},\
         drawbox=x={}:y={}:w={}:h={}:c=cyan:t={line},\
         drawbox=x={}:y=0:w={t}:h={m}:c=white:t=fill,drawbox=x={}:y={}:w={t}:h={m}:c=white:t=fill,\
         drawbox=x=0:y={}:w={m}:h={t}:c=white:t=fill,drawbox=x={}:y={}:w={m}:h={t}:c=white:t=fill,\
         drawbox=x={}:y={}:w={sq}:h={sq}:c=white:t={}[v0]",
        pct(w, 0.035),
        pct(h, 0.035),
        pct(w, 0.93),
        pct(h, 0.93),
        pct(w, 0.05),
        pct(h, 0.05),
        pct(w, 0.9),
        pct(h, 0.9),
        (w - t) / 2,
        (w - t) / 2,
        h - m,
        (h - t) / 2,
        w - m,
        (h - t) / 2,
        pct(h, 0.07),
        h - pct(h, 0.07) - sq,
        px(6.0).max(2),
    ));
    let rect_y = band_y + px(60.0);
    g.push(format!(
        "[v0][r]overlay=x='(W-w)*(0.5+0.45*sin(2*PI*t/4))':y={rect_y}[v1]"
    ));
    let gap = px(30.0);
    let x0 = (w - (5 * q + 4 * gap)) / 2;
    let y0 = band_y + band_h - q - px(25.0);
    let mut last = "v1".to_string();
    for (k, every) in [2, 3, 4, 5, fps].into_iter().enumerate() {
        g.push(format!(
            "[{last}][c{k}]overlay=x={}:y={y0}:enable='eq(mod(n,{every}),0)'[w{k}]",
            x0 + k as i64 * (q + gap)
        ));
        last = format!("w{k}");
    }
    // Textes (timecode, légendes) seulement si le FFmpeg livré a drawtext : celui de Homebrew,
    // embarqué dans le paquet macOS, est compilé sans libfreetype depuis FFmpeg 9 et refuserait
    // tout le graphe (« Filter not found »). Sur Mac, la mire garde donc ses motifs, sans texte.
    if DRAWTEXT {
        let font = mire_font();
        let mut txt = format!(
            "[{last}]drawtext={font}timecode='00\\:00\\:00\\:00':rate={fps}:fontsize={}:fontcolor=white:x=(w-tw)/2:y={}",
            px(64.0),
            rect_y + rh + px(10.0)
        );
        for (k, label) in ["1/2", "1/3", "1/4", "1/5", "bip"].iter().enumerate() {
            txt += &format!(
                ",drawtext={font}text='{label}':fontsize={fs}:fontcolor=white:x={}+({q}-tw)/2:y={}",
                x0 + k as i64 * (q + gap),
                y0 - fs - px(6.0)
            );
        }
        txt += &format!(",drawtext={font}text='CueStar  {fps} i/s':fontsize={fs}:fontcolor=white:x=(w-tw)/2:y={}[out0]", band_y + px(10.0));
        g.push(txt);
    } else {
        g.push(format!("[{last}]null[out0]"));
    }
    g.push(format!(
        "aevalsrc='if(lt(mod(t\\,1)\\,1/{fps})\\,0.126*sin(2*PI*1000*t)\\,0.1*sin(2*PI*440*t))':s=48000:c=stereo[out1]"
    ));
    g.join(";")
}

/// drawtext présent dans le FFmpeg livré avec CueStar (voir `sync_graph`).
const DRAWTEXT: bool = !cfg!(target_os = "macos");

/// Option `fontfile` des textes de la mire, à placer devant les autres options de drawtext.
/// Sans elle, ffmpeg cherche la police « Sans » par fontconfig, absent de la libmpv Windows :
/// tout le graphe est alors refusé et la mire ne s'affiche pas. On donne donc à drawtext une
/// police embarquée (Hack, à chasse fixe pour que le timecode ne bouge pas), écrite une fois dans
/// le cache de CueStar (ou le dossier temporaire). Vide si aucun dossier ne convient.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn mire_font() -> &'static str {
    static FONT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let defs = egui::FontDefinitions::default();
        let bytes: &[u8] = match defs.font_data.get("Hack") {
            Some(f) => (*f.font).as_ref(),
            None => {
                include_bytes!("../../../crates/star-ui/assets/fonts/BarlowCondensed-SemiBold.ttf")
            }
        };
        // Un chemin avec une apostrophe (nom d'utilisateur « O'Brien ») ne passe pas dans le
        // graphe : on essaie alors un autre dossier.
        let candidates = [
            crate::project::APP.cache_file("mire.ttf"),
            Some(std::env::temp_dir().join("cuestar-mire.ttf")),
            std::env::var_os("PUBLIC")
                .map(|d| std::path::PathBuf::from(d).join("cuestar-mire.ttf")),
        ];
        for path in candidates.into_iter().flatten() {
            // Chemin entre apostrophes, deux-points échappés (« C\:/… ») : forme admise par le graphe lavfi.
            let p = path.to_string_lossy().replace('\\', "/");
            if p.contains('\'') {
                continue;
            }
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let fresh = std::fs::read(&path).map(|b| b == bytes).unwrap_or(false);
            if fresh || std::fs::write(&path, bytes).is_ok() {
                return format!("fontfile='{}':", p.replace(':', "\\:"));
            }
        }
        String::new()
    })
}

/// Ajustement d'une image à l'écran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    /// Image entière, bandes noires si besoin.
    #[default]
    Contain,
    /// Remplit l'écran en recadrant.
    Cover,
    /// Remplit si le format est proche de celui de l'écran, sinon image entière.
    Auto,
}

impl Fit {
    pub const ALL: [Fit; 3] = [Fit::Contain, Fit::Cover, Fit::Auto];
    pub fn label(self) -> &'static str {
        match self {
            Fit::Contain => tr(
                "Image entière (bandes noires)",
                "Whole picture (black bars)",
            ),
            Fit::Cover => tr("Remplir l'écran (recadrer)", "Fill the screen (crop)"),
            Fit::Auto => tr("Automatique", "Automatic"),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Monitor {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: f64,
    pub primary: bool,
    /// Fréquences que l'écran propose à sa définition actuelle (vide : inconnues, Wayland).
    #[serde(default)]
    pub modes: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Event {
    /// Fenêtre de sortie ouverte. `mpv` = version chargée, ou None si libmpv est introuvable.
    Ready {
        mpv: Option<String>,
        monitor: Monitor,
        fullscreen: bool,
        monitors: Vec<Monitor>,
    },
    MpvMissing {
        detail: String,
    },
    Loaded {
        path: String,
    },
    Position {
        time: f64,
        duration: f64,
    },
    Paused {
        paused: bool,
    },
    /// Décodeur réellement utilisé (« d3d11va », « no »…).
    Hwdec {
        name: String,
    },
    /// Images perdues ou retardées par le moteur de rendu. `busy` : ce que le moteur faisait en
    /// même temps (transition, chargement, préparation du suivant…), pour le journal.
    Drops {
        dropped: i64,
        delayed: i64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        busy: String,
    },
    /// Images par seconde : vidéo affichée et rafraîchissement de l'écran.
    Fps {
        video: f64,
        display: f64,
    },
    /// La première image du média chargé vient d'être affichée sur l'écran de sortie.
    OnScreen,
    Ended,
    /// Fin d'un média gardé à l'écran (sa dernière image reste) : compté comme une fin, mais
    /// le média reste chargé (réglages, rotation et retour en arrière possibles).
    Held,
    Idle,
    /// Position dans le diaporama (index à partir de 0). `count` = 0 : diaporama terminé.
    Slide {
        index: usize,
        count: usize,
        path: String,
    },
    /// Minutage du diaporama, envoyé à chaque changement (média, pause, réglages) : média
    /// suivant (None : fin), passage manuel, et pour une photo minutée sa durée, son temps
    /// restant à l'envoi et si le décompte tourne (faux : pause, ou photo en chargement).
    SlideTimer {
        next: Option<String>,
        manual: bool,
        timer: Option<(f64, f64, bool)>,
    },
    /// Sorties audio disponibles : (nom mpv, description).
    AudioDevices {
        list: Vec<(String, String)>,
    },
    Error {
        message: String,
    },
    /// Média illisible (fichier abîmé, format non pris en charge) : la régie le marque dans ses
    /// listes et le journal. `restored` : le média resté à l'antenne à sa place (le précédent,
    /// qui attendait la première image du nouveau) ; None : la sortie a dit ce qu'elle montre
    /// (Idle, ou média suivant du diaporama).
    Unreadable {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        restored: Option<String>,
    },
    /// Touche appuyée dans la fenêtre de sortie (télécommande de présentation, clavier).
    Key {
        key: RemoteKey,
    },
    /// La fenêtre de sortie vient de passer en plein écran (true) ou dans une fenêtre (false).
    Fullscreen {
        on: bool,
    },
    /// Signe de vie, chaque seconde : sans lui, la régie signale une sortie figée.
    Alive,
    /// Fermeture voulue (demandée par la régie, ou fenêtre de sortie fermée). Une sortie qui
    /// disparaît sans l'avoir envoyé a planté : la régie la relance.
    Closing,
    /// État de la sortie NDI, à chaque changement (et nombre de récepteurs).
    Ndi {
        state: NdiState,
    },
}

/// Image envoyée en NDI : taille (None : celle de l'écran de sortie ; sinon largeur × hauteur,
/// l'image de la sortie y est mise à l'échelle sans déformation, bandes noires au besoin) et
/// mapping 4 coins appliqué ou non, cadence (None : celle de l'écran de sortie, 60 i/s au plus ;
/// sinon images par seconde en fraction, 25/1, 30000/1001…, tenues par une horloge à part).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NdiFormat {
    pub size: Option<(u32, u32)>,
    pub mapping: bool,
    pub fps: Option<(i32, i32)>,
}

/// État de la sortie NDI vu par la régie.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum NdiState {
    #[default]
    Off,
    /// Bibliothèque NDI introuvable ou source impossible à créer.
    Missing { detail: String },
    /// Affichage de secours (mpv dessine seul) : pas d'image à envoyer.
    Unavailable,
    /// Source sur le réseau : nom vu par les récepteurs, taille envoyée, récepteurs connectés.
    On {
        source: String,
        version: String,
        width: u32,
        height: u32,
        connections: i32,
        /// Images par seconde envoyées.
        #[serde(default)]
        fps: f64,
    },
}

/// Touches d'une télécommande de présentation (type télécommande PowerPoint), reçues par la
/// fenêtre de sortie quand elle a le focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteKey {
    Next,
    Prev,
    First,
    Last,
    /// Écran noir (B, point, W, virgule), et retour à la diapositive.
    Black,
    /// F5 : depuis la première diapositive.
    StartFirst,
    /// Maj+F5 : depuis la diapositive sélectionnée.
    StartHere,
    Escape,
}

#[cfg(test)]
mod tests_mire {
    /// Le graphe de la mire de synchro passe dans ffmpeg (test sauté sans ffmpeg).
    #[test]
    fn sync_graph_runs() {
        for (w, h, fps) in [(1920, 1080, 25), (1920, 1080, 50), (1280, 720, 60)] {
            let g = super::sync_graph(w, h, fps);
            let Ok(out) = std::process::Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    &g,
                    "-map",
                    "0:v",
                    "-map",
                    "0:a",
                    "-t",
                    "0.2",
                    "-f",
                    "null",
                    "-",
                ])
                .output()
            else {
                return;
            };
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
}

#[cfg(test)]
mod tests_aller_retour {
    use super::*;

    /// Chaque message passe sur une ligne de JSON entre la régie et le moteur de sortie : relu,
    /// il redonne exactement le même texte (aucun champ perdu ou mal nommé).
    fn same<T: Serialize + serde::de::DeserializeOwned>(v: &T) {
        let a = serde_json::to_string(v).unwrap();
        assert!(!a.contains('\n'), "une seule ligne : {a}");
        let back: T = serde_json::from_str(&a).unwrap_or_else(|e| panic!("{a} : {e}"));
        assert_eq!(serde_json::to_string(&back).unwrap(), a);
    }

    #[test]
    fn toutes_les_commandes() {
        let framing = Framing {
            fit: Some(Fit::Cover),
            scale: 1.5,
            pan: [0.1, -0.2],
            crop: [0.1, 0.0, 0.05, 0.0],
        };
        let clip = Clip {
            image_secs: Some(8.0),
            rotate: 90,
            framing: Some(framing),
            ..Default::default()
        };
        let tr = Transition::new(TransitionKind::Dip, 1.2);
        let path = "C:\\Vidéos\\clip « été »\nligne.mp4".to_string();
        let cmds = [
            Command::Load {
                path: path.clone(),
                paused: true,
                looping: false,
                hold: true,
                transition: tr,
                clip: clip.clone(),
                signal_end: true,
            },
            Command::Prepare {
                path: path.clone(),
                looping: true,
                clip: clip.clone(),
            },
            Command::SetClip { clip },
            Command::Play,
            Command::Pause,
            Command::Stop,
            Command::FadeStop { secs: 0.5 },
            Command::Blackout { on: true },
            Command::Seek { seconds: 12.5 },
            Command::Volume { value: 80.0 },
            Command::Pattern {
                kind: Some(PatternKind::Sync25),
            },
            Command::Pattern { kind: None },
            Command::Warp {
                geom: Some(WarpGeom::default()),
                guides: Some(WarpGuides::default()),
            },
            Command::Slideshow {
                items: vec![path.clone(), "b.jpg".into()],
                photo_seconds: 0.0,
                looping: true,
                shuffle: false,
                fit: Fit::Auto,
                video_sound: true,
                transition: tr,
                framings: vec![None, Some(framing)],
                start: 1,
            },
            Command::SlideshowItems {
                items: vec![path.clone()],
                framings: vec![Some(framing)],
            },
            Command::SetFraming {
                framing: Some(framing),
            },
            Command::SetFraming { framing: None },
            Command::SlideshowSettings {
                photo_seconds: 5.0,
                looping: false,
                shuffle: true,
                video_sound: false,
                transition: tr,
            },
            Command::AudioDevice {
                name: Some("wasapi/{x}".into()),
            },
            Command::AudioDelay { ms: -40.0 },
            Command::SetFit { fit: Fit::Contain },
            Command::Next,
            Command::Prev,
            Command::Goto { index: 3 },
            Command::Monitor { on: true },
            Command::Fullscreen { on: None },
            Command::Quit,
            Command::Ndi {
                on: true,
                name: "Régie « A »".into(),
                format: NdiFormat {
                    size: Some((1280, 720)),
                    mapping: true,
                    fps: Some((25, 1)),
                },
            },
        ];
        for c in &cmds {
            same(c);
        }
    }

    #[test]
    fn tous_les_evenements() {
        let m = Monitor {
            name: "DELL".into(),
            width: 1920,
            height: 1080,
            ..Default::default()
        };
        let evs = [
            Event::Ready {
                mpv: Some("mpv 0.40".into()),
                monitor: m.clone(),
                fullscreen: true,
                monitors: vec![m.clone(), m],
            },
            Event::Ready {
                mpv: None,
                monitor: Monitor::default(),
                fullscreen: false,
                monitors: vec![],
            },
            Event::MpvMissing { detail: "x".into() },
            Event::Loaded {
                path: "a.mp4".into(),
            },
            Event::Position {
                time: 1.5,
                duration: 10.0,
            },
            Event::Paused { paused: true },
            Event::Hwdec {
                name: "d3d11va".into(),
            },
            Event::Drops {
                dropped: 3,
                delayed: 1,
                busy: String::new(),
            },
            Event::Drops {
                dropped: 3,
                delayed: 1,
                busy: "transition".into(),
            },
            Event::Fps {
                video: 25.0,
                display: 50.0,
            },
            Event::OnScreen,
            Event::Ended,
            Event::Held,
            Event::Idle,
            Event::Slide {
                index: 1,
                count: 4,
                path: "b.jpg".into(),
            },
            Event::SlideTimer {
                next: Some("c.jpg".into()),
                manual: false,
                timer: Some((5.0, 2.5, true)),
            },
            Event::SlideTimer {
                next: None,
                manual: true,
                timer: None,
            },
            Event::AudioDevices {
                list: vec![("auto".into(), "Automatique".into())],
            },
            Event::Error {
                message: "erreur « x »".into(),
            },
            Event::Unreadable {
                path: "/a.mp4".into(),
                restored: Some("/b.mp4".into()),
            },
            Event::Key {
                key: RemoteKey::StartHere,
            },
            Event::Fullscreen { on: false },
            Event::Alive,
            Event::Closing,
            Event::Ndi {
                state: NdiState::Off,
            },
            Event::Ndi {
                state: NdiState::Missing {
                    detail: "introuvable".into(),
                },
            },
            Event::Ndi {
                state: NdiState::Unavailable,
            },
            Event::Ndi {
                state: NdiState::On {
                    source: "PC (CueStar)".into(),
                    version: "6.1".into(),
                    width: 1920,
                    height: 1080,
                    connections: 2,
                    fps: 25.0,
                },
            },
        ];
        for e in &evs {
            same(e);
        }
    }

    #[test]
    fn ancienne_regie_ou_ancien_moteur() {
        // Champs ajoutés depuis (transition, clip, signal_end, framings, start) : absents, valeur
        // par défaut ; la commande est comprise.
        let c: Command = serde_json::from_str(
            r#"{"Load":{"path":"a.mp4","paused":false,"looping":false,"hold":false}}"#,
        )
        .unwrap();
        assert!(matches!(
            c,
            Command::Load {
                signal_end: false,
                ..
            }
        ));
        let c: Command = serde_json::from_str(r#"{"Slideshow":{"items":["a.jpg"],"photo_seconds":5.0,"looping":true,"shuffle":false,"fit":"Auto","video_sound":false}}"#).unwrap();
        assert!(
            matches!(c, Command::Slideshow { start: 0, ref framings, .. } if framings.is_empty())
        );
        let e: Event = serde_json::from_str(r#"{"Drops":{"dropped":1,"delayed":0}}"#).unwrap();
        assert!(matches!(e, Event::Drops { ref busy, .. } if busy.is_empty()));
    }
}
