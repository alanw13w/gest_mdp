//! Presse-papiers : copier un secret, puis l'effacer automatiquement.
//!
//! Un mot de passe laissé dans le presse-papiers peut être collé par
//! erreur n'importe où, ou lu par un autre programme. On l'efface donc après
//! `CLEAR_AFTER`, mais seulement s'il y est toujours : si l'utilisateur a
//! copié autre chose entre-temps, on n'y touche pas.

use std::time::{Duration, Instant};

use anyhow::Result;
use zeroize::Zeroizing;

/// Délai avant l'effacement automatique.
pub const CLEAR_AFTER: Duration = Duration::from_secs(20);

/// Copie `text` dans le presse-papiers système.
///
/// Sous Windows, le secret est exclu de l'historique du presse-papiers
/// (Win+V) et de la synchronisation cloud : sinon il y resterait même après
/// notre effacement.
pub fn copy(text: &str) -> Result<()> {
    let mut clipboard = arboard::Clipboard::new()?;
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        clipboard.set().exclude_from_monitoring().text(text.to_owned())?;
    }
    #[cfg(not(windows))]
    clipboard.set_text(text.to_owned())?;
    Ok(())
}

/// Vide le presse-papiers s'il contient encore exactement `expected`.
/// Renvoie `true` si on l'a vidé.
pub fn clear_if_unchanged(expected: &str) -> Result<bool> {
    let mut clipboard = arboard::Clipboard::new()?;
    // Le contenu lu est peut-être notre secret : on l'efface de la mémoire
    // après comparaison.
    let current = Zeroizing::new(clipboard.get_text().unwrap_or_default());
    if current.as_str() == expected {
        clipboard.clear()?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Minuterie d'effacement : retient le dernier secret copié et l'heure à
/// laquelle il faudra l'effacer. Logique pure (l'heure est passée en
/// paramètre), testée ci-dessous.
#[derive(Default)]
pub struct ClipboardTimer {
    pending: Option<(Instant, Zeroizing<String>)>,
}

impl ClipboardTimer {
    /// Un secret vient d'être copié : effacement prévu dans `CLEAR_AFTER`.
    /// Remplace un éventuel secret précédent (le presse-papiers ne contient
    /// de toute façon plus que le dernier).
    pub fn start(&mut self, secret: Zeroizing<String>, now: Instant) {
        self.pending = Some((now + CLEAR_AFTER, secret));
    }

    /// Temps restant avant l'effacement, s'il y en a un de prévu.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.pending.as_ref().map(|(deadline, _)| deadline.saturating_duration_since(now))
    }

    /// Si l'heure est venue, rend le secret à effacer (et oublie la minuterie).
    pub fn take_due(&mut self, now: Instant) -> Option<Zeroizing<String>> {
        match &self.pending {
            Some((deadline, _)) if now >= *deadline => self.pending.take().map(|(_, s)| s),
            _ => None,
        }
    }

    /// Rend le secret tout de suite (verrouillage, fermeture).
    pub fn take_now(&mut self) -> Option<Zeroizing<String>> {
        self.pending.take().map(|(_, s)| s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(s: &str) -> Zeroizing<String> {
        Zeroizing::new(s.to_owned())
    }

    #[test]
    fn nothing_pending_by_default() {
        let mut timer = ClipboardTimer::default();
        let now = Instant::now();
        assert_eq!(timer.remaining(now), None);
        assert!(timer.take_due(now + CLEAR_AFTER).is_none());
        assert!(timer.take_now().is_none());
    }

    #[test]
    fn secret_is_due_only_after_the_delay() {
        let mut timer = ClipboardTimer::default();
        let t0 = Instant::now();
        timer.start(secret("mdp"), t0);

        assert_eq!(timer.remaining(t0), Some(CLEAR_AFTER));
        assert!(timer.take_due(t0 + CLEAR_AFTER - Duration::from_millis(1)).is_none());

        let due = timer.take_due(t0 + CLEAR_AFTER).expect("échéance atteinte");
        assert_eq!(due.as_str(), "mdp");
        assert_eq!(timer.remaining(t0 + CLEAR_AFTER), None, "une seule fois");
    }

    #[test]
    fn copying_again_restarts_the_timer_with_the_new_secret() {
        let mut timer = ClipboardTimer::default();
        let t0 = Instant::now();
        timer.start(secret("premier"), t0);
        let t1 = t0 + Duration::from_secs(15);
        timer.start(secret("second"), t1);

        assert!(timer.take_due(t0 + CLEAR_AFTER).is_none(), "délai repart de zéro");
        assert_eq!(timer.take_due(t1 + CLEAR_AFTER).unwrap().as_str(), "second");
    }

    #[test]
    fn take_now_empties_the_timer() {
        let mut timer = ClipboardTimer::default();
        timer.start(secret("mdp"), Instant::now());
        assert_eq!(timer.take_now().unwrap().as_str(), "mdp");
        assert!(timer.take_now().is_none());
    }
}
