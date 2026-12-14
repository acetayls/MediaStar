//! Déroulé du diaporama, tenu par le moteur de sortie : le minutage des photos ne dépend
//! pas de la régie.

use crate::protocol::{Fit, Framing, Transition};
use std::time::{Duration, Instant};

const VIDEO_EXT: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "webm", "m4v", "mxf", "mpg", "mpeg", "ts", "wmv", "gif",
];

pub fn is_video(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .map(|e| VIDEO_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
        .unwrap_or(false)
}

fn clamped(mut t: Transition) -> Transition {
    t.sanitize(10.0);
    t
}

/// Durée d'une photo ; 0 (ou moins) : passage manuel, la photo reste jusqu'au « suivant »
/// (une échéance à dix ans, jamais atteinte, garde le reste du minutage inchangé).
fn photo_duration(secs: f64) -> Duration {
    if secs > 0.0 {
        Duration::from_secs_f64(secs.clamp(0.5, 3600.0))
    } else {
        Duration::from_secs(10 * 365 * 24 * 3600)
    }
}

pub struct Show {
    pub items: Vec<String>,
    order: Vec<usize>,
    pub pos: usize,
    pub photo: Duration,
    pub looping: bool,
    pub shuffle: bool,
    pub fit: Fit,
    /// Cadrage propre à chaque média (None : `fit` et rien d'autre), dans l'ordre de `items`.
    pub framings: Vec<Option<Framing>>,
    pub video_sound: bool,
    /// Passage d'une photo au média suivant.
    pub transition: Transition,
    /// Fin de la photo affichée (None : vidéo en cours, ou pause).
    pub deadline: Option<Instant>,
    /// Temps restant de la photo pendant une pause.
    remaining: Option<Duration>,
    /// Début d'affichage de la photo en cours (hors pauses), pour changer sa durée à chaud.
    shown_since: Option<Instant>,
    /// Ordre du tour suivant, mélangé d'avance en fin de tour (aléatoire + boucle) pour que
    /// la régie voie le média suivant.
    next_order: Option<Vec<usize>>,
    /// Passage manuel (durée des photos à 0).
    pub manual: bool,
    /// Échecs de lecture consécutifs (évite de tourner en rond sur un dossier illisible).
    pub failures: usize,
    rng: u64,
}

impl Show {
    pub fn new(
        items: Vec<String>,
        photo_seconds: f64,
        looping: bool,
        shuffle: bool,
        fit: Fit,
        video_sound: bool,
        transition: Transition,
    ) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
            | 1;
        let mut s = Self {
            order: (0..items.len()).collect(),
            items,
            pos: 0,
            photo: photo_duration(photo_seconds),
            looping,
            shuffle,
            fit,
            framings: Vec::new(),
            video_sound,
            transition: clamped(transition),
            deadline: None,
            remaining: None,
            shown_since: None,
            next_order: None,
            manual: photo_seconds <= 0.0,
            failures: 0,
            rng: seed,
        };
        if shuffle {
            s.reshuffle();
        }
        s
    }

    fn rand(&mut self) -> u64 {
        // xorshift64 : largement suffisant pour mélanger des photos.
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn reshuffle(&mut self) {
        for i in (1..self.order.len()).rev() {
            let j = (self.rand() % (i as u64 + 1)) as usize;
            self.order.swap(i, j);
        }
    }

    /// Cadrage du média affiché : le sien, sinon celui du diaporama.
    pub fn current_fit(&self) -> Fit {
        self.current_framing()
            .and_then(|f| f.fit)
            .unwrap_or(self.fit)
    }

    /// Cadrage propre au média affiché.
    /// Cadrage du média affiché changé en direct (réglage en cours dans la régie).
    pub fn set_current_framing(&mut self, f: Option<Framing>) {
        if let Some(i) = self.order.get(self.pos).copied() {
            if self.framings.len() <= i {
                self.framings.resize(i + 1, None);
            }
            self.framings[i] = f;
        }
    }

    pub fn current_framing(&self) -> Option<Framing> {
        self.order
            .get(self.pos)
            .and_then(|i| self.framings.get(*i).copied().flatten())
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn current(&self) -> Option<&str> {
        self.order.get(self.pos).map(|i| self.items[*i].as_str())
    }

    /// Passe au média suivant. Faux quand le diaporama est fini (pas de boucle).
    pub fn advance(&mut self) -> bool {
        if self.pos + 1 < self.order.len() {
            self.pos += 1;
            true
        } else if self.looping && !self.order.is_empty() {
            if self.shuffle {
                match self.next_order.take() {
                    Some(o) if o.len() == self.order.len() => self.order = o,
                    _ => self.reshuffle(),
                }
            }
            self.pos = 0;
            true
        } else {
            false
        }
    }

    /// Média qui passera au prochain « suivant » (None : fin du diaporama). En fin de tour
    /// mélangé, le tour suivant est tiré tout de suite (et gardé pour `advance`).
    pub fn peek_next(&mut self) -> Option<String> {
        if self.pos + 1 < self.order.len() {
            return Some(self.items[self.order[self.pos + 1]].clone());
        }
        if !self.looping || self.order.is_empty() {
            return None;
        }
        if !self.shuffle {
            return Some(self.items[self.order[0]].clone());
        }
        if self.next_order.as_ref().map(|o| o.len()) != Some(self.order.len()) {
            let keep = std::mem::take(&mut self.order);
            self.order = keep.clone();
            self.reshuffle();
            // Pas deux fois la même photo d'affilée au changement de tour.
            if self.order.len() > 1 && self.order[0] == keep[self.pos] {
                self.order.swap(0, 1);
            }
            self.next_order = Some(std::mem::replace(&mut self.order, keep));
        }
        self.next_order.as_ref().map(|o| self.items[o[0]].clone())
    }

    /// Minutage de la photo affichée : (durée, temps restant, décompte en marche).
    /// None : vidéo, passage manuel, ou photo pas encore à l'écran.
    pub fn timer(&self) -> Option<(f64, f64, bool)> {
        if self.manual {
            return None;
        }
        let total = self.photo.as_secs_f64();
        if let Some(d) = self.deadline {
            Some((
                total,
                d.saturating_duration_since(Instant::now()).as_secs_f64(),
                true,
            ))
        } else {
            self.remaining.map(|r| (total, r.as_secs_f64(), false))
        }
    }

    pub fn back(&mut self) {
        if self.pos > 0 {
            self.pos -= 1;
        } else if self.looping && !self.order.is_empty() {
            self.pos = self.order.len() - 1;
        }
    }

    pub fn goto(&mut self, index: usize) {
        if index < self.order.len() {
            self.pos = index;
        }
    }

    /// Le média courant vient de s'afficher : lance le minutage s'il s'agit d'une photo.
    pub fn started(&mut self, paused: bool) {
        self.failures = 0;
        let photo = self.current().map(|p| !is_video(p)).unwrap_or(false);
        self.deadline = None;
        self.remaining = None;
        self.shown_since = photo.then(Instant::now);
        if photo {
            if paused {
                self.remaining = Some(self.photo);
            } else {
                self.deadline = Some(Instant::now() + self.photo);
            }
        }
    }

    /// Liste remplacée pendant la lecture. Vrai si le média affiché en a été retiré : la
    /// position est alors sur le média qui le suivait (à afficher tout de suite).
    pub fn set_items(&mut self, items: Vec<String>, framings: Vec<Option<Framing>>) -> bool {
        self.framings = framings;
        let cur = self.current().map(str::to_string);
        // Ce qui suivait le média affiché, dans l'ordre en cours (pour un média retiré).
        let after: Vec<String> = self
            .order
            .iter()
            .skip(self.pos + 1)
            .map(|i| self.items[*i].clone())
            .collect();
        self.items = items;
        self.order = (0..self.items.len()).collect();
        self.next_order = None;
        let found = cur
            .as_ref()
            .and_then(|c| self.items.iter().position(|p| p == c));
        if self.shuffle {
            self.reshuffle();
            // Le média affiché en tête du nouvel ordre ; la suite est mélangée.
            if let Some(i) = found {
                let k = self.order.iter().position(|x| *x == i).unwrap_or(0);
                self.order.swap(0, k);
            }
            self.pos = 0;
        } else {
            self.pos = found.unwrap_or(0);
        }
        if found.is_some() || cur.is_none() {
            return false;
        }
        if !self.shuffle {
            self.pos = after
                .iter()
                .find_map(|a| self.items.iter().position(|p| p == a))
                .unwrap_or(0);
        }
        true
    }

    /// Réglages modifiés pendant la lecture : le média affiché reste à l'écran.
    pub fn update(
        &mut self,
        photo_seconds: f64,
        looping: bool,
        shuffle: bool,
        video_sound: bool,
        transition: Transition,
    ) {
        self.transition = clamped(transition);
        let photo = photo_duration(photo_seconds);
        if photo != self.photo {
            // La photo affichée prend la nouvelle durée, comptée depuis son apparition.
            if let (Some(since), Some(_)) = (self.shown_since, self.deadline) {
                self.deadline = Some(since + photo);
            }
            if let Some(r) = self.remaining {
                let shown = self.photo.saturating_sub(r);
                self.remaining = Some(photo.saturating_sub(shown));
            }
            self.photo = photo;
        }
        self.manual = photo_seconds <= 0.0;
        if looping != self.looping {
            self.next_order = None;
        }
        self.looping = looping;
        self.video_sound = video_sound;
        if shuffle != self.shuffle {
            self.next_order = None;
            self.shuffle = shuffle;
            let cur = self.order.get(self.pos).copied();
            if shuffle {
                // La suite est mélangée, le média courant ne bouge pas.
                let rest = self.pos + 1;
                for i in (rest + 1..self.order.len()).rev() {
                    let j = rest + (self.rand() % (i - rest + 1) as u64) as usize;
                    self.order.swap(i, j);
                }
            } else {
                self.order = (0..self.items.len()).collect();
                self.pos = cur.unwrap_or(0);
            }
        }
    }

    pub fn pause(&mut self) {
        if let Some(d) = self.deadline.take() {
            self.remaining = Some(d.saturating_duration_since(Instant::now()));
        }
    }

    pub fn resume(&mut self) {
        if let Some(r) = self.remaining.take() {
            self.deadline = Some(Instant::now() + r);
            // Le temps de pause ne compte pas dans la durée affichée.
            self.shown_since = self.deadline.and_then(|d| d.checked_sub(self.photo));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(n: usize, secs: f64, looping: bool, shuffle: bool) -> Show {
        Show::new(
            (0..n).map(|i| format!("p{i}.jpg")).collect(),
            secs,
            looping,
            shuffle,
            Fit::Contain,
            false,
            Transition::default(),
        )
    }

    #[test]
    fn next_media_is_announced_even_across_a_shuffled_loop() {
        let mut s = show(5, 5.0, true, true);
        for _ in 0..20 {
            let next = s.peek_next();
            assert!(next.is_some());
            assert!(s.advance());
            assert_eq!(s.current().map(str::to_string), next);
        }
        let mut s = show(3, 5.0, false, false);
        s.goto(2);
        assert_eq!(s.peek_next(), None);
        let mut s = show(3, 5.0, true, false);
        s.goto(2);
        assert_eq!(s.peek_next().as_deref(), Some("p0.jpg"));
    }

    #[test]
    fn hiding_media_while_playing_keeps_or_skips_the_current_one() {
        let mut s = show(4, 5.0, true, false);
        s.goto(1);
        // Un autre média masqué : le média affiché reste.
        assert!(!s.set_items(
            vec!["p0.jpg".into(), "p1.jpg".into(), "p3.jpg".into()],
            Vec::new()
        ));
        assert_eq!(s.current(), Some("p1.jpg"));
        assert_eq!(s.peek_next().as_deref(), Some("p3.jpg"));
        // Le média affiché masqué : on passe à celui qui le suivait.
        assert!(s.set_items(
            vec!["p0.jpg".into(), "p3.jpg".into()],
            vec![
                None,
                Some(Framing {
                    fit: Some(Fit::Cover),
                    ..Default::default()
                })
            ]
        ));
        assert_eq!(s.current(), Some("p3.jpg"));
        assert_eq!(s.current_fit(), Fit::Cover);
        let mut s = show(4, 5.0, true, true);
        let cur = s.current().unwrap().to_string();
        assert!(!s.set_items(
            (0..4)
                .map(|i| format!("p{i}.jpg"))
                .filter(|p| *p != "p9.jpg")
                .collect(),
            Vec::new()
        ));
        assert_eq!(s.current(), Some(cur.as_str()));
    }

    #[test]
    fn live_framing_applies_to_the_current_media_only() {
        let mut s = show(3, 5.0, true, false);
        s.goto(1);
        let f = Framing {
            scale: 1.5,
            crop: [0.1, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        s.set_current_framing(Some(f));
        assert_eq!(s.current_framing(), Some(f));
        assert!(s.advance());
        assert_eq!(s.current_framing(), None);
    }

    #[test]
    fn manual_mode_has_no_countdown_and_pause_freezes_it() {
        let mut s = show(2, 0.0, false, false);
        s.started(false);
        assert!(s.manual && s.timer().is_none());
        s.update(4.0, false, false, false, Transition::default());
        assert!(!s.manual);
        let (total, left, run) = s.timer().unwrap();
        assert!(run && total == 4.0 && left <= 4.0);
        s.pause();
        assert!(!s.timer().unwrap().2);
        s.update(0.0, false, false, false, Transition::default());
        assert!(s.timer().is_none());
    }
}
