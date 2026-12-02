//! Notifications brèves (« Entrée ajoutée », « Copié… ») affichées en bas
//! de la fenêtre, qui disparaissent seules. Remplacent l'ancienne barre
//! d'état, qui gardait indéfiniment le dernier message.

use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::theme;

/// Durée d'affichage d'une information, et d'une erreur (plus longue : il
/// faut le temps de la lire).
pub const INFO_DURATION: Duration = Duration::from_secs(4);
pub const ERROR_DURATION: Duration = Duration::from_secs(8);

pub struct Toast {
    pub text: String,
    pub is_error: bool,
    shown_at: Instant,
}

/// La notification en cours (une seule à la fois : la plus récente).
#[derive(Default)]
pub struct Toasts {
    current: Option<Toast>,
}

/// Un message d'erreur se reconnaît à son début.
fn looks_like_error(text: &str) -> bool {
    text.starts_with("Erreur") || text.starts_with("Impossible")
}

impl Toasts {
    pub fn show(&mut self, text: impl Into<String>, now: Instant) {
        let text = text.into();
        let is_error = looks_like_error(&text);
        self.current = Some(Toast { text, is_error, shown_at: now });
    }

    pub fn dismiss(&mut self) {
        self.current = None;
    }

    fn duration(toast: &Toast) -> Duration {
        if toast.is_error { ERROR_DURATION } else { INFO_DURATION }
    }

    /// La notification à afficher maintenant, s'il y en a une.
    pub fn visible(&self, now: Instant) -> Option<&Toast> {
        self.current.as_ref().filter(|t| now.duration_since(t.shown_at) < Self::duration(t))
    }

    /// Temps avant sa disparition (pour réveiller l'interface à temps).
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.visible(now).map(|t| Self::duration(t).saturating_sub(now.duration_since(t.shown_at)))
    }
}

/// Dessine la notification en bas au centre ; un clic la ferme.
pub fn show(ctx: &egui::Context, toasts: &mut Toasts) {
    let now = Instant::now();
    let Some(toast) = toasts.visible(now) else { return };
    if let Some(remaining) = toasts.remaining(now) {
        ctx.request_repaint_after(remaining);
    }

    let mut clicked = false;
    egui::Area::new(egui::Id::unique("notification"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -24.0))
        .order(egui::Order::Foreground)
        .interactable(true)
        .show(ctx, |ui| {
            let p = theme::palette(ui);
            let accent = if toast.is_error { p.danger } else { p.accent };
            let response = egui::Frame::new()
                .fill(p.raised)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("●").color(accent));
                        ui.label(&toast.text);
                    });
                })
                .response
                .interact(egui::Sense::click());
            clicked = response.on_hover_text("Cliquer pour fermer").clicked();
        });
    if clicked {
        toasts.dismiss();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_disappears_after_its_duration() {
        let mut toasts = Toasts::default();
        let t0 = Instant::now();
        toasts.show("Entrée ajoutée.", t0);
        let toast = toasts.visible(t0).unwrap();
        assert!(!toast.is_error);
        assert_eq!(toasts.remaining(t0), Some(INFO_DURATION));
        assert!(toasts.visible(t0 + INFO_DURATION - Duration::from_millis(1)).is_some());
        assert!(toasts.visible(t0 + INFO_DURATION).is_none());
    }

    #[test]
    fn errors_stay_longer() {
        let mut toasts = Toasts::default();
        let t0 = Instant::now();
        toasts.show("Erreur : base au format KDBX3.1.", t0);
        assert!(toasts.visible(t0).unwrap().is_error);
        assert!(toasts.visible(t0 + INFO_DURATION).is_some());
        assert!(toasts.visible(t0 + ERROR_DURATION).is_none());

        toasts.show("Impossible d'enregistrer", t0);
        assert!(toasts.visible(t0).unwrap().is_error);
    }

    #[test]
    fn newest_message_replaces_the_previous_one_and_can_be_dismissed() {
        let mut toasts = Toasts::default();
        let t0 = Instant::now();
        toasts.show("Premier", t0);
        toasts.show("Second", t0 + Duration::from_secs(1));
        assert_eq!(toasts.visible(t0 + Duration::from_secs(1)).unwrap().text, "Second");
        toasts.dismiss();
        assert!(toasts.visible(t0 + Duration::from_secs(1)).is_none());
    }
}
