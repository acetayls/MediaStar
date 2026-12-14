//! Anti-veille commun aux applis : empêche la mise en veille (écran, inactivité, système)
//! tant que l'appli le demande. Fonction `keep-awake` de la crate (seules les applis qui
//! en ont besoin tirent la dépendance `keepawake`).

use std::time::{Duration, Instant};

/// Verrou anti-veille : tenu tant que `update(true, …)` est appelé, rendu à `update(false, …)`.
#[derive(Default)]
pub struct SleepGuard {
    inner: Option<keepawake::KeepAwake>,
    failed: Option<Instant>,
}

impl SleepGuard {
    /// À appeler à chaque image. `want` : faut-il empêcher la veille maintenant.
    /// Renvoie le message d'erreur quand la prise du verrou vient d'échouer.
    pub fn update(
        &mut self,
        want: bool,
        reason: &str,
        app_name: &str,
        app_reverse_domain: &str,
    ) -> Option<String> {
        // Après un échec (pas de D-Bus, etc.), on ne réessaie qu'au bout de 30 s :
        // la tentative est lente et bloquerait l'interface à chaque image.
        let may_retry = self
            .failed
            .is_none_or(|t| t.elapsed() > Duration::from_secs(30));
        if want && self.inner.is_none() && may_retry {
            self.failed = Some(Instant::now());
            match keepawake::Builder::default()
                .display(true)
                .idle(true)
                .sleep(true)
                .reason(reason)
                .app_name(app_name)
                .app_reverse_domain(app_reverse_domain)
                .create()
            {
                Ok(k) => {
                    self.inner = Some(k);
                    self.failed = None;
                }
                Err(e) => return Some(e.to_string()),
            }
        } else if !want {
            self.inner = None;
        }
        None
    }
}
