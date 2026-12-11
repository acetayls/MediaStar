//! Affichage des temps de la régie : minutes:secondes (« 1:23 »), ou timecode « HH:MM:SS:FF »
//! (Préférences > Système). Réglage de la machine, lu partout sans le faire passer en paramètre.

use std::sync::atomic::{AtomicBool, Ordering};

static TIMECODE: AtomicBool = AtomicBool::new(false);

pub fn set_timecode(on: bool) {
    TIMECODE.store(on, Ordering::Relaxed);
}

/// Position ou durée : « 1:23 », ou « 00:01:23:12 » à la cadence `fps` du média (inconnue,
/// image fixe ou son : « 00:01:23.48 », au centième).
pub fn fmt(secs: f64, fps: f64) -> String {
    if TIMECODE.load(Ordering::Relaxed) && secs.is_finite() {
        super::media_editor::fmt_tc(secs, fps)
    } else {
        star_ui::widgets::fmt_time(secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_seconds_or_timecode() {
        set_timecode(false);
        assert_eq!(fmt(83.5, 25.0), "1:24");
        set_timecode(true);
        assert_eq!(fmt(83.5, 25.0), "00:01:23:12");
        assert_eq!(fmt(83.5, 0.0), "00:01:23.50");
        set_timecode(false);
    }
}
