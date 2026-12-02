//! Verrouillage automatique après une période d'inactivité.
//!
//! Logique pure : l'heure est passée en paramètre, ce qui rend les tests
//! instantanés et déterministes.

use std::time::{Duration, Instant};

/// Délai d'inactivité par défaut avant le verrouillage.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Délai minimal accepté (éviter un verrouillage en boucle).
const MIN_TIMEOUT: Duration = Duration::from_secs(5);

/// Variable d'environnement pour changer le délai (en secondes), utile
/// pour essayer la fonctionnalité sans attendre 5 minutes :
///   set GEST_MDP_VERROUILLAGE_S=10 && cargo run
pub const TIMEOUT_ENV_VAR: &str = "GEST_MDP_VERROUILLAGE_S";

pub struct IdleTimer {
    timeout: Duration,
    last_activity: Instant,
}

impl IdleTimer {
    pub fn new(timeout: Duration, now: Instant) -> Self {
        Self { timeout, last_activity: now }
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// L'utilisateur vient de faire quelque chose (souris, clavier…).
    pub fn touch(&mut self, now: Instant) {
        self.last_activity = now;
    }

    /// Le délai d'inactivité est-il dépassé ?
    pub fn expired(&self, now: Instant) -> bool {
        self.remaining(now).is_zero()
    }

    /// Temps restant avant le verrouillage.
    pub fn remaining(&self, now: Instant) -> Duration {
        (self.last_activity + self.timeout).saturating_duration_since(now)
    }
}

/// Délai lu depuis la variable d'environnement (en secondes), ou le délai
/// par défaut si elle est absente ou invalide. Jamais moins de 5 s.
pub fn timeout_from_env(value: Option<&str>) -> Duration {
    value
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
        .map_or(DEFAULT_TIMEOUT, |d| d.max(MIN_TIMEOUT))
}

/// « 5 min », « 30 s », « 1 min 30 s » : pour les messages.
pub fn format_duration(d: Duration) -> String {
    let (min, s) = (d.as_secs() / 60, d.as_secs() % 60);
    match (min, s) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expires_only_after_the_timeout() {
        let t0 = Instant::now();
        let timer = IdleTimer::new(Duration::from_secs(60), t0);
        assert!(!timer.expired(t0));
        assert!(!timer.expired(t0 + Duration::from_secs(59)));
        assert!(timer.expired(t0 + Duration::from_secs(60)));
        assert_eq!(timer.remaining(t0 + Duration::from_secs(45)), Duration::from_secs(15));
        assert_eq!(timer.remaining(t0 + Duration::from_secs(90)), Duration::ZERO);
    }

    #[test]
    fn activity_restarts_the_countdown() {
        let t0 = Instant::now();
        let mut timer = IdleTimer::new(Duration::from_secs(60), t0);
        timer.touch(t0 + Duration::from_secs(50));
        assert!(!timer.expired(t0 + Duration::from_secs(100)));
        assert!(timer.expired(t0 + Duration::from_secs(110)));
    }

    #[test]
    fn timeout_from_environment_variable() {
        assert_eq!(timeout_from_env(None), DEFAULT_TIMEOUT);
        assert_eq!(timeout_from_env(Some("30")), Duration::from_secs(30));
        assert_eq!(timeout_from_env(Some(" 12 ")), Duration::from_secs(12));
        assert_eq!(timeout_from_env(Some("1")), MIN_TIMEOUT, "jamais moins de 5 s");
        assert_eq!(timeout_from_env(Some("abc")), DEFAULT_TIMEOUT);
        assert_eq!(timeout_from_env(Some("-3")), DEFAULT_TIMEOUT);
    }

    #[test]
    fn durations_are_readable() {
        assert_eq!(format_duration(Duration::from_secs(300)), "5 min");
        assert_eq!(format_duration(Duration::from_secs(30)), "30 s");
        assert_eq!(format_duration(Duration::from_secs(90)), "1 min 30 s");
    }
}
