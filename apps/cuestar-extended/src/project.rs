//! Projet CueStar (fichier `.cuestar`, JSON), même mécanisme que JingleStar :
//! enregistrement sûr (fichier temporaire forcé sur le disque puis renommé), session
//! restaurée au lancement avec copie de secours, copies datées, projet déplacé retrouvé.

use crate::protocol::{Clip, Fit, Framing, Transition, TransitionKind};
use serde::{Deserialize, Serialize};
use star_core::document::{self, Document};
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "cuestar";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    /// Nom donné par l'utilisateur (sinon le nom du fichier).
    pub name: String,
    /// Playlist de l'ancien module Lecteur (supprimé) : relue pour les anciens projets, et
    /// versée dans la Cuelist à l'ouverture.
    pub lecteur: LecteurData,
    pub diaporama: DiaporamaData,
    pub cuelist: CuelistData,
    /// Réglages du module Présentation (PDF, diapositive, transition, noir à la fin, cadrage).
    #[serde(skip_serializing_if = "PresentationData::is_default")]
    pub presentation: PresentationData,
    /// Panneau Texte de l'onglet Cuelist : la conduite écrite (balisage léger de JingleStar).
    pub notes: String,
    /// Panneau Texte de l'onglet Diaporama.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes_diaporama: String,
    /// Panneau Texte de l'onglet Présentation.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes_presentation: String,
    /// Couches d'habillage et timers (CueStar Extended ; absent d'un projet CueStar).
    #[serde(skip_serializing_if = "crate::ext::layers::ExtProject::is_default")]
    pub ext: crate::ext::layers::ExtProject,
}

/// Suite à donner à la fin d'un cue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CueFollow {
    /// On attend le prochain GO.
    #[default]
    Stop,
    /// Le cue suivant part tout seul à la fin de celui-ci.
    Continue,
    /// Groupe de cues : le cue suivant part en même temps que celui-ci, au même GO.
    WithNext,
}

/// Comment un groupe lance ses cues.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupMode {
    /// Tous partent au même GO (chacun après son attente).
    #[default]
    Simultaneous,
    /// Ils partent l'un après l'autre : chacun à la fin du précédent.
    Sequence,
}

/// Un cue de la conduite : un média (ou du noir si `path` est vide).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CueData {
    pub name: String,
    pub path: Option<PathBuf>,
    /// Boucle (`looping`), points, fondus, volume, EQ et durée d'image : clic droit « Éditer… ».
    #[serde(flatten)]
    pub clip: Clip,
    pub transition: crate::protocol::Transition,
    pub follow: CueFollow,
    /// Cue qui s'arrête à la fin (sans enchaîner) : la sortie passe au noir au lieu de garder
    /// sa dernière image.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub end_black: bool,
    /// Commentaire ou remarques de la régie sur ce cue (texte libre, jamais à l'antenne).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// Cue Texte : le texte et sa mise en forme. `path` désigne alors l'image dessinée (cache
    /// refait au besoin, voir `ui::text_cue`), jamais un média de l'utilisateur.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<TextCue>,
    /// Actions déclenchées avec le cue : DMX, couches, timers (CueStar Extended).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<crate::ext::action::Action>,
    /// Cue de contrôle : ne touche pas à l'image à l'écran, ne lance que ses actions.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub control: bool,
    /// En-tête de groupe : les `members` cues qui suivent en font partie.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupMode>,
    #[serde(skip_serializing_if = "is_zero")]
    pub members: u32,
    /// Attente avant le lancement du cue, en secondes (dans un groupe : après le GO du groupe).
    #[serde(skip_serializing_if = "is_zero_f")]
    pub prewait: f32,
    /// Numéro affiché du cue (« 12 », « 3.5 »…) ; vide : sa position dans la liste.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub number: String,
    /// Cue pptStar : tant qu'il est à l'antenne, le GO fait avancer le diaporama d'une diapo.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub go_slides: bool,
    /// Nombre de diapos du diaporama (0 : inconnu, le GO ne quitte jamais le cue).
    #[serde(skip_serializing_if = "is_zero")]
    pub slides: u32,
}

fn is_zero_f(n: &f32) -> bool {
    *n == 0.0
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Texte d'un cue Texte, sa mise en forme et son image de fond facultative.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextCue {
    pub text: String,
    pub style: star_text::TextStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CuelistData {
    pub cues: Vec<CueData>,
    /// Reprendre au premier cue après le dernier.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub loop_all: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LecteurItem {
    pub path: PathBuf,
    /// Boucle (`looping`), points, fondus, volume, EQ et durée d'image : clic droit « Éditer… ».
    #[serde(flatten)]
    pub clip: Clip,
}

impl Default for LecteurItem {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            clip: Clip::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LecteurData {
    pub items: Vec<LecteurItem>,
    pub loop_all: bool,
    pub shuffle: bool,
    pub transition: crate::protocol::Transition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiaporamaData {
    pub folder: Option<PathBuf>,
    /// Dossiers et fichiers glissés-déposés en plus du dossier principal (dossiers relus à chaque fois).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<PathBuf>,
    pub recursive: bool,
    pub shuffle: bool,
    pub looping: bool,
    pub photo_seconds: f64,
    /// Passage manuel : chaque photo reste affichée jusqu'à « suivant » (la durée est gardée
    /// pour le jour où on repasse en automatique).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub manual: bool,
    pub fit: Fit,
    pub video_sound: bool,
    /// Passage d'un média au suivant.
    #[serde(skip_serializing_if = "is_default_transition")]
    pub transition: Transition,
    /// Ancien réglage (0.0.1) : fondu enchaîné entre photos, en secondes (0 : coupe).
    /// Relu seulement : devient `transition` à l'ouverture (voir `Project::sanitize`).
    #[serde(skip_serializing)]
    pub fade: f64,
    /// Liste des médias affichée en vignettes plutôt qu'en lignes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub thumbnails: bool,
    /// Médias masqués (clic droit) : restent dans la liste, sautés à la lecture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<PathBuf>,
    /// Ajustement « Personnalisé » : taille, position et rognage de tous les médias sans cadrage propre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<Framing>,
    /// Cadrage propre à certains médias (clic droit) : ajustement, taille, position, rognage.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub framings: Vec<(PathBuf, Framing)>,
}

fn is_default_transition(t: &Transition) -> bool {
    *t == Transition::default()
}

/// Réglages du module Présentation enregistrés dans le projet, avec le PDF ouvert et la diapositive sélectionnée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationData {
    /// Passage d'une page à la suivante.
    pub transition: Transition,
    /// Après la dernière page, « suivante » passe au noir (avec la transition) au lieu de
    /// rester sur la dernière page.
    pub end_black: bool,
    /// Ajustement de toutes les diapositives (comme celui du Diaporama).
    pub fit: Fit,
    /// Ajustement « Personnalisé » : taille, position et rognage communs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<Framing>,
    /// Cadrage propre à certaines diapositives (clic droit), par numéro de page (à partir de 0).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slide_framings: Vec<(usize, Framing)>,
    /// PDF ouvert, rouvert avec le projet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf: Option<PathBuf>,
    /// Diapositive sélectionnée (à partir de 0).
    #[serde(skip_serializing_if = "is_zero_usize")]
    pub page: usize,
}

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

impl Default for PresentationData {
    fn default() -> Self {
        Self {
            transition: Transition::new(TransitionKind::Cut, 0.5),
            end_black: false,
            fit: Fit::Contain,
            custom: None,
            slide_framings: Vec::new(),
            pdf: None,
            page: 0,
        }
    }
}

impl PresentationData {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Durée maximale d'une transition (s).
pub const TRANSITION_MAX_SECS: f64 = 10.0;

impl Default for DiaporamaData {
    fn default() -> Self {
        Self {
            folder: None,
            extra: Vec::new(),
            recursive: true,
            shuffle: false,
            looping: true,
            photo_seconds: 5.0,
            manual: false,
            fit: Fit::Auto,
            video_sound: false,
            transition: Transition::default(),
            fade: 0.0,
            thumbnails: false,
            hidden: Vec::new(),
            custom: None,
            framings: Vec::new(),
        }
    }
}

impl Project {
    /// Lit un projet, réparé au besoin (voir `star_core::document::load_checked`).
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        document::load(path)
    }

    pub fn load_checked(path: &Path) -> anyhow::Result<(Self, bool)> {
        document::load_checked(path)
    }

    /// Remet dans leurs bornes les valeurs aberrantes.
    pub fn sanitize(&mut self) {
        let d = &mut self.diaporama;
        d.photo_seconds = if d.photo_seconds.is_finite() {
            d.photo_seconds.clamp(0.5, 3600.0)
        } else {
            5.0
        };
        // Projet 0.0.1 : l'ancien « fondu entre photos » devient un fondu enchaîné de même durée.
        if d.fade.is_finite() && d.fade > 0.0 && d.transition == Transition::default() {
            d.transition = Transition::new(TransitionKind::Crossfade, d.fade);
        }
        d.fade = 0.0;
        d.transition.sanitize(TRANSITION_MAX_SECS);
        self.presentation.transition.sanitize(TRANSITION_MAX_SECS);
        for c in self.cuelist.cues.iter_mut() {
            c.transition.sanitize(TRANSITION_MAX_SECS);
        }
        for c in self
            .lecteur
            .items
            .iter_mut()
            .map(|i| &mut i.clip)
            .chain(self.cuelist.cues.iter_mut().map(|c| &mut c.clip))
        {
            c.sanitize();
        }
    }

    /// Enregistre sur le disque de façon sûre (fichier temporaire puis renommage).
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        document::save(self, path, false)
    }

    /// Comme `save`, en gardant la version précédente en `.bak`.
    pub fn save_with_backup(&self, path: &Path) -> anyhow::Result<()> {
        document::save(self, path, true)
    }

    /// Médias introuvables (sans doublon).
    pub fn missing_files(&mut self) -> Vec<PathBuf> {
        document::missing_files(self)
    }

    /// Projet copié ailleurs : médias cherchés à la même place par rapport au fichier projet.
    pub fn resolve_moved(&mut self, project_file: &Path) -> usize {
        document::resolve_moved(self, project_file)
    }

    /// Médias introuvables cherchés par leur nom dans `folder` et ses sous-dossiers.
    pub fn relocate(&mut self, folder: &Path) -> usize {
        document::relocate(self, folder)
    }
}

impl Document for Project {
    fn sanitize(&mut self) {
        Project::sanitize(self);
    }

    /// Chemins de tous les médias du projet.
    fn media_paths(&mut self) -> Vec<&mut PathBuf> {
        self.lecteur
            .items
            .iter_mut()
            .map(|i| &mut i.path)
            .chain(self.diaporama.folder.iter_mut())
            // Cue Texte : son image de fond (son image dessinée n'est qu'un cache).
            .chain(
                self.cuelist
                    .cues
                    .iter_mut()
                    .filter_map(|c| match &mut c.text {
                        Some(t) => t.background.as_mut(),
                        None => c.path.as_mut(),
                    }),
            )
            .chain(self.presentation.pdf.iter_mut())
            .collect()
    }
}

/// CueStar et ses dossiers sur cette machine.
pub const APP: star_core::app::App = star_core::app::App::new("CueStarExtended");

/// Session restaurée au lancement (voir `star_core::session`).
pub type SessionLoad = star_core::session::SessionLoad<Project>;

pub use star_core::session::snapshot_session;

pub fn load_session(path: &Path) -> SessionLoad {
    star_core::session::load_session(path)
}

/// Fichier de session restauré automatiquement au lancement.
pub fn autosave_path() -> Option<PathBuf> {
    APP.session_path()
}

/// Dernier projet enregistré (pour « Enregistrer » au lancement suivant).
pub fn last_project_path() -> Option<PathBuf> {
    let f = autosave_path()?.with_file_name("dernier-projet.txt");
    let s = std::fs::read_to_string(f).ok()?;
    let p = PathBuf::from(s.trim());
    (!p.as_os_str().is_empty()).then_some(p)
}

pub fn remember_project_path(p: Option<&Path>) {
    if let Some(f) = autosave_path().map(|a| a.with_file_name("dernier-projet.txt")) {
        let _ = std::fs::write(
            f,
            p.map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
    }
}

#[cfg(test)]
mod golden {
    //! Fichiers de référence écrits par CueStar avant la mise en commun du code : ils doivent
    //! toujours se relire et se réécrire à l'identique (format stable).
    //! `STAR_UPDATE_FIXTURES=1 cargo test` les régénère : seulement pour un changement voulu.
    use super::*;
    use crate::remote::{
        ActionKind, ConsoleSettings, M32Settings, Mapping, MidiSettings, RemoteSettings, Trigger,
    };

    fn check(name: &str, value: serde_json::Value) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        if std::env::var_os("STAR_UPDATE_FIXTURES").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap() + "\n").unwrap();
        }
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let expected: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value, expected, "format de {name} modifié");
    }

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
        )
        .unwrap()
    }

    fn looped(on: bool) -> Clip {
        Clip {
            sound: star_core::sound::SoundSettings {
                looping: on,
                ..Default::default()
            },
            image_secs: None,
            rotate: 0,
            framing: None,
        }
    }

    /// Projet de la 0.0.1, d'avant l'éditeur d'élément.
    fn project_0_0_1() -> Project {
        let fade = Transition::new(TransitionKind::Crossfade, 2.0);
        Project {
            name: "Gala".into(),
            lecteur: LecteurData {
                items: vec![
                    LecteurItem {
                        path: "/v/intro.mp4".into(),
                        clip: looped(true),
                    },
                    LecteurItem {
                        path: "/v/logo.png".into(),
                        clip: looped(false),
                    },
                ],
                loop_all: true,
                shuffle: true,
                transition: fade,
            },
            diaporama: DiaporamaData {
                folder: Some("/photos".into()),
                extra: Vec::new(),
                recursive: false,
                shuffle: true,
                looping: false,
                photo_seconds: 7.5,
                manual: false,
                fit: Fit::Cover,
                video_sound: true,
                transition: Transition::default(),
                fade: 0.0,
                thumbnails: false,
                hidden: Vec::new(),
                custom: None,
                framings: Vec::new(),
            },
            cuelist: CuelistData {
                cues: vec![
                    CueData {
                        name: "Ouverture".into(),
                        path: Some("/v/ouverture.mov".into()),
                        clip: looped(false),
                        transition: fade,
                        follow: CueFollow::Continue,
                        end_black: false,
                        comment: String::new(),
                        text: None,
                        actions: Vec::new(),
                        control: false,
                        go_slides: false,
                        slides: 0,
                        number: String::new(),
                        group: None,
                        members: 0,
                        prewait: 0.0,
                    },
                    CueData {
                        name: "Noir".into(),
                        path: None,
                        clip: looped(true),
                        transition: Transition::new(TransitionKind::Black, 1.0),
                        follow: CueFollow::Stop,
                        end_black: false,
                        comment: String::new(),
                        text: None,
                        actions: Vec::new(),
                        control: false,
                        go_slides: false,
                        slides: 0,
                        number: String::new(),
                        group: None,
                        members: 0,
                        prewait: 0.0,
                    },
                ],
                loop_all: false,
            },
            presentation: PresentationData::default(),
            notes: "**Acte 1**\nTop vidéo".into(),
            notes_diaporama: String::new(),
            notes_presentation: String::new(),
            ext: Default::default(),
        }
    }

    #[test]
    fn extended_fields_are_absent_from_a_plain_project_and_survive_a_round_trip() {
        use crate::ext::action::{Action, ActionKind};
        let plain = serde_json::to_value(Project::default()).unwrap();
        assert!(plain.get("ext").is_none());
        let mut p = Project::default();
        let mut c = CueData::new(PathBuf::from("/v/a.mp4"));
        // Un cue sans extension s'écrit comme dans CueStar.
        let v = serde_json::to_value(&c).unwrap();
        assert!(v.get("actions").is_none() && v.get("control").is_none());
        c.follow = CueFollow::WithNext;
        c.control = true;
        c.actions = vec![Action { delay: 2.0, kind: ActionKind::DmxBlackout { fade: 1.0 } }];
        p.cuelist.cues.push(c);
        p.ext.timers.push(crate::ext::layers::TimerDef::default());
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn manual_slideshow_round_trip() {
        let mut d = DiaporamaData::default();
        assert!(!serde_json::to_string(&d).unwrap().contains("manual"));
        d.manual = true;
        let back: DiaporamaData =
            serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert!(back.manual);
    }

    #[test]
    fn old_project_still_loads() {
        let back = Project::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/projet-0.0.1.cuestar"),
        )
        .unwrap();
        assert_eq!(back, project_0_0_1());
    }

    #[test]
    fn project_format_is_stable() {
        let mut p = project_0_0_1();
        // Élément édité : points, boucle, fondus au noir, volume, EQ ; image à durée réglée.
        let s = &mut p.lecteur.items[0].clip.sound;
        s.volume_db = -4.5;
        s.start = 2.0;
        s.end = Some(40.0);
        s.loop_start = Some(10.0);
        s.loop_end = Some(30.0);
        s.fade_in = 1.5;
        s.fade_out = 2.0;
        s.eq.low_cut.on = true;
        s.eq.peak1.on = true;
        s.eq.peak1.gain_db = -3.0;
        p.lecteur.items[1].clip.image_secs = Some(8.0);
        p.lecteur.items[1].clip.sound.fade_out = 1.0;
        p.cuelist.cues[0].clip.sound.fade_in = 0.5;
        check("projet-0.0.2.cuestar", serde_json::to_value(&p).unwrap());
        let back = Project::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/projet-0.0.2.cuestar"),
        )
        .unwrap();
        assert_eq!(back, p);
    }

    /// Lot 2 (0.0.2) : transitions du Diaporama et de la Présentation. L'ancien `fade` en
    /// secondes d'un projet 0.0.1 devient un fondu enchaîné de même durée.
    #[test]
    fn old_slideshow_fade_becomes_crossfade() {
        let dir = std::env::temp_dir().join(format!("cuestar-fade-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("p.cuestar");
        std::fs::write(
            &f,
            r#"{"name":"x","diaporama":{"photo_seconds":6.0,"fade":1.5}}"#,
        )
        .unwrap();
        let p = Project::load(&f).unwrap();
        assert_eq!(
            p.diaporama.transition,
            Transition::new(TransitionKind::Crossfade, 1.5)
        );
        assert_eq!(p.diaporama.fade, 0.0);
        // Réécrit sans l'ancien champ, relu à l'identique.
        p.save(&f).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(!text.contains("\"fade\""), "{text}");
        assert_eq!(Project::load(&f).unwrap(), p);
        // Fondu à 0 (coupe) : transition par défaut.
        std::fs::write(&f, r#"{"diaporama":{"fade":0.0}}"#).unwrap();
        assert_eq!(
            Project::load(&f).unwrap().diaporama.transition,
            Transition::default()
        );
        // Nouvelles transitions et Présentation : relues à l'identique.
        let mut p = p;
        p.diaporama.transition = Transition {
            kind: TransitionKind::Push,
            secs: 0.8,
            direction: crate::protocol::Direction::Up,
            color: [255, 255, 255],
        };
        p.presentation = PresentationData {
            transition: Transition {
                kind: TransitionKind::Dip,
                secs: 1.2,
                direction: Default::default(),
                color: [0, 0, 128],
            },
            end_black: true,
            fit: Fit::Cover,
            custom: Some(Framing {
                scale: 1.5,
                pan: [0.1, -0.2],
                crop: [0.1, 0.0, 0.05, 0.0],
                ..Default::default()
            }),
            slide_framings: vec![(
                2,
                Framing {
                    fit: Some(Fit::Contain),
                    scale: 0.8,
                    ..Default::default()
                },
            )],
            pdf: Some("/decks/show.pdf".into()),
            page: 3,
        };
        p.diaporama.custom = Some(Framing {
            scale: 1.2,
            ..Default::default()
        });
        p.notes_diaporama = "Photos : *musique 2*".into();
        p.notes_presentation = "Diapo 3 : vidéo".into();
        p.save(&f).unwrap();
        assert_eq!(Project::load(&f).unwrap(), p);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn machine_prefs_format_is_stable() {
        use crate::prefs::*;
        let m = MachinePrefs {
            decode: Decode::Cpu,
            render: RenderApi::OpenGL,
            light: true,
            screen: Some("DELL U2720Q".into()),
            windowed_if_single: false,
            cadence: Cadence::Resample,
            keep_refresh: false,
            fps: Some(50.0),
            interpolation: true,
            blend_offered: false,
            adapt_refresh: true,
            warp: Warp {
                enabled: true,
                corners: [[0.1, 0.0], [0.9, 0.05], [1.0, 1.0], [0.0, 0.95]],
                ..Default::default()
            },
            audio_device: Some("wasapi/Haut-parleurs".into()),
            volume: 80.0,
            audio_delay_ms: 40.0,
            audio_delay_unit: DelayUnit::Frames,
            prevent_sleep: false,
            language: star_core::i18n::Lang::En,
            escape_black: false,
            double_go_ms: 450,
            timecode: false,
            log_levels: DEFAULT_LOG_LEVELS,
            ndi: NdiPrefs::default(),
        };
        check("machine-0.1.1.json", serde_json::to_value(&m).unwrap());
        assert_eq!(
            serde_json::from_str::<MachinePrefs>(&fixture("machine-0.1.1.json")).unwrap(),
            m
        );
        // Fichier d'avant le choix du FPS : relu à l'identique, FPS automatique.
        let old: MachinePrefs = serde_json::from_str(&fixture("machine-0.0.2.json")).unwrap();
        assert_eq!(
            old,
            MachinePrefs {
                fps: None,
                audio_delay_ms: 0.0,
                audio_delay_unit: DelayUnit::Ms,
                prevent_sleep: true,
                escape_black: true,
                double_go_ms: 300,
                ..m.clone()
            }
        );
        // Fichier d'avant le choix de la langue : relu à l'identique, en français.
        let old: MachinePrefs = serde_json::from_str(&fixture("machine-0.0.1.json")).unwrap();
        assert_eq!(
            old,
            MachinePrefs {
                language: star_core::i18n::Lang::Fr,
                fps: None,
                audio_delay_ms: 0.0,
                audio_delay_unit: DelayUnit::Ms,
                prevent_sleep: true,
                escape_black: true,
                double_go_ms: 300,
                ..m
            }
        );
    }

    #[test]
    fn remote_and_osc_format_is_stable() {
        let r = RemoteSettings {
            midi: MidiSettings {
                enabled: true,
                port: Some("nanoKONTROL".into()),
            },
            console: ConsoleSettings {
                enabled: true,
                host: "10.0.0.2".into(),
                port: 49281,
            },
            m32: M32Settings {
                enabled: true,
                host: "10.0.0.3".into(),
                port: 10024,
            },
            mappings: vec![
                Mapping {
                    trigger: Trigger::Note {
                        channel: 1,
                        note: 60,
                    },
                    action: ActionKind::CueGo,
                },
                Mapping {
                    trigger: Trigger::Cc { channel: 2, cc: 7 },
                    action: ActionKind::LecteurPause,
                },
                Mapping {
                    trigger: Trigger::Program {
                        channel: 1,
                        program: 5,
                    },
                    action: ActionKind::LecteurItem,
                },
                Mapping {
                    trigger: Trigger::Console {
                        address: "MIXER:Current/InCh/Fader/On".into(),
                        x: 3,
                        y: 0,
                    },
                    action: ActionKind::Black,
                },
                Mapping {
                    trigger: Trigger::Scene { number: 12 },
                    action: ActionKind::DiaporamaPlay,
                },
                Mapping::default(),
            ],
        };
        check("remote-0.0.1.json", serde_json::to_value(&r).unwrap());
        assert_eq!(
            serde_json::from_str::<RemoteSettings>(&fixture("remote-0.0.1.json")).unwrap(),
            r
        );
        // Réglages OSC d'avant OSCQuery : relus avec les valeurs par défaut des nouveaux champs.
        let o = crate::osc::OscSettings {
            enabled: true,
            port: 9100,
            network: true,
            prefix: "/diaporama".into(),
            ..Default::default()
        };
        assert_eq!(
            serde_json::from_str::<crate::osc::OscSettings>(&fixture("osc-0.0.1.json")).unwrap(),
            o
        );
        let o = crate::osc::OscSettings {
            oscquery: true,
            oscquery_port: 9101,
            zeroconf: true,
            name: "Régie vidéo".into(),
            ..o
        };
        check("osc-0.0.2.json", serde_json::to_value(&o).unwrap());
        assert_eq!(
            serde_json::from_str::<crate::osc::OscSettings>(&fixture("osc-0.0.2.json")).unwrap(),
            o
        );
    }

    #[test]
    fn config_paths_are_stable() {
        let d = directories::ProjectDirs::from("com", "acetayls", "CueStarExtended").unwrap();
        assert_eq!(
            autosave_path().unwrap(),
            d.config_dir().join("session.json")
        );
        assert_eq!(
            crate::prefs::path().unwrap(),
            d.config_dir().join("machine.json")
        );
        assert_eq!(
            crate::remote::settings_path().unwrap(),
            d.config_dir().join("remote.json")
        );
        assert_eq!(
            crate::osc::settings_path().unwrap(),
            d.config_dir().join("osc.json")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("cuestar-test-{}", std::process::id()));
        let f = dir.join("p.cuestar");
        let mut p = Project::default();
        p.name = "Spectacle".into();
        p.lecteur.items.push(LecteurItem {
            path: "/v/a.mp4".into(),
            clip: Clip {
                sound: star_core::sound::SoundSettings {
                    looping: true,
                    ..Default::default()
                },
                image_secs: None,
                rotate: 0,
                framing: None,
            },
        });
        p.cuelist.loop_all = true;
        p.cuelist.cues.push(CueData {
            name: "Portrait".into(),
            path: Some("/v/b.mp4".into()),
            clip: Clip {
                rotate: 90,
                ..Default::default()
            },
            ..Default::default()
        });
        p.lecteur.shuffle = true;
        p.save_with_backup(&f).unwrap();
        p.save_with_backup(&f).unwrap();
        assert!(star_core::document::with_suffix(&f, ".bak").exists());
        assert_eq!(Project::load(&f).unwrap(), p);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Projet avec les nouveautés (cue Texte, cadrages par média et par diapositive, commentaire,
    /// fin au noir) : enregistré puis relu à l'identique.
    #[test]
    fn nouveautes_enregistrees_et_relues() {
        let dir = std::env::temp_dir().join(format!("cuestar-nouv-{}", std::process::id()));
        let f = dir.join("p.cuestar");
        let mut p = Project::default();
        let framing = Framing {
            fit: Some(Fit::Cover),
            scale: 1.25,
            pan: [0.1, 0.0],
            crop: [0.0, 0.1, 0.0, 0.0],
        };
        p.diaporama.custom = Some(Framing {
            scale: 0.9,
            ..Default::default()
        });
        p.diaporama.framings = vec![("/photos/a.jpg".into(), framing)];
        p.presentation.slide_framings = vec![(4, framing)];
        let style = star_text::TextStyle {
            size: 12.0,
            bold: true,
            outline: 5.0,
            shadow: true,
            align: star_text::HAlign::Left,
            valign: star_text::VAlign::Bottom,
            ..Default::default()
        };
        p.cuelist.cues.push(CueData {
            name: "Titre".into(),
            path: Some(std::env::temp_dir().join("cuestar-texte/texte-0-1920x1080.png")),
            text: Some(TextCue {
                text: "Bienvenue\nà « tous »".into(),
                style,
                background: Some("/fonds/scène.jpg".into()),
            }),
            comment: "Attendre le noir salle".into(),
            end_black: true,
            follow: CueFollow::Continue,
            clip: Clip {
                image_secs: Some(6.0),
                framing: Some(framing),
                ..Default::default()
            },
            ..Default::default()
        });
        p.save(&f).unwrap();
        assert_eq!(Project::load(&f).unwrap(), p);
        // Seul le fond de l'utilisateur compte comme média (pour « Rassembler », « introuvables »).
        assert_eq!(p.missing_files(), vec![PathBuf::from("/fonds/scène.jpg")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Projet enregistré par une version plus récente (champs inconnus) : il s'ouvre quand même.
    #[test]
    fn projet_d_une_version_plus_recente() {
        let dir = std::env::temp_dir().join(format!("cuestar-futur-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("p.cuestar");
        std::fs::write(&f, r#"{"name":"x","champ_futur":{"a":1},"cuelist":{"cues":[{"name":"c","path":"/v/a.mp4","nouveau":true,"text":{"text":"t","style":{"size":9.0,"effet_futur":"x"}}}]}}"#).unwrap();
        let p = Project::load(&f).unwrap();
        assert_eq!(p.cuelist.cues[0].text.as_ref().unwrap().style.size, 9.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Valeur non finie dans le projet en mémoire (calcul raté) : le fichier écrit reste lisible.
    #[test]
    fn valeurs_non_finies_jamais_illisibles() {
        let dir = std::env::temp_dir().join(format!("cuestar-nan-{}", std::process::id()));
        let f = dir.join("p.cuestar");
        let mut p = Project::default();
        p.presentation.custom = Some(Framing {
            scale: f32::NAN,
            ..Default::default()
        });
        p.cuelist.cues.push(CueData {
            text: Some(TextCue {
                text: "x".into(),
                style: star_text::TextStyle {
                    size: f32::INFINITY,
                    ..Default::default()
                },
                background: None,
            }),
            ..Default::default()
        });
        p.save(&f).unwrap();
        let (back, _) = Project::load_checked(&f).unwrap();
        assert_eq!(back.cuelist.cues.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn nulls_are_repaired() {
        let dir = std::env::temp_dir().join(format!("cuestar-null-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("p.cuestar");
        std::fs::write(&f, r#"{"name":"x","diaporama":{"photo_seconds":null}}"#).unwrap();
        let (p, repaired) = Project::load_checked(&f).unwrap();
        assert!(repaired);
        assert_eq!(p.diaporama.photo_seconds, 5.0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
