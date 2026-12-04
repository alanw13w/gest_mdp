//! Notifications brèves (« Entrée ajoutée », « Copié… ») affichées en bas
//! de la fenêtre, qui disparaissent seules. Remplacent l'ancienne barre
//! d'état, qui gardait indéfiniment le dernier message.

use std::time::{Duration, Instant};

use eframe::egui;

use super::icons::Icon;
use super::theme;

/// Durée d'affichage d'une information, et d'une erreur (plus longue : il
/// faut le temps de la lire).
pub const INFO_DURATION: Duration = Duration::from_secs(4);
pub const ERROR_DURATION: Duration = Duration::from_secs(8);

/// Nature d'une notification : elle choisit l'icône, la couleur et la
/// durée d'affichage. Donnée par l'appelant, jamais devinée d'après le texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    /// Information neutre (copié, rien n'a changé…).
    Info,
    /// La modification est écrite sur le disque.
    Saved,
    /// À lire : quelque chose reste à faire (ex. base à convertir).
    Warning,
    /// Échec.
    Error,
}

impl ToastKind {
    /// L'icône qui accompagne ce genre de notification.
    pub fn icon(self) -> Icon {
        match self {
            ToastKind::Info => Icon::Info,
            ToastKind::Saved => Icon::Check,
            ToastKind::Warning => Icon::Warning,
            ToastKind::Error => Icon::Error,
        }
    }

    /// Les avertissements et les erreurs restent plus longtemps : il faut le
    /// temps de les lire.
    fn duration(self) -> Duration {
        match self {
            ToastKind::Info | ToastKind::Saved => INFO_DURATION,
            ToastKind::Warning | ToastKind::Error => ERROR_DURATION,
        }
    }
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    shown_at: Instant,
}

/// La notification en cours (une seule à la fois : la plus récente).
#[derive(Default)]
pub struct Toasts {
    current: Option<Toast>,
}

impl Toasts {
    pub fn show(&mut self, text: impl Into<String>, kind: ToastKind, now: Instant) {
        self.current = Some(Toast { text: text.into(), kind, shown_at: now });
    }

    pub fn dismiss(&mut self) {
        self.current = None;
    }

    /// La notification à afficher maintenant, s'il y en a une.
    pub fn visible(&self, now: Instant) -> Option<&Toast> {
        self.current.as_ref().filter(|t| now.duration_since(t.shown_at) < t.kind.duration())
    }

    /// Temps avant sa disparition (pour réveiller l'interface à temps).
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.visible(now).map(|t| t.kind.duration().saturating_sub(now.duration_since(t.shown_at)))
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
            let icon = toast.kind.icon();
            let color = match toast.kind {
                ToastKind::Info => p.muted,
                ToastKind::Saved => p.secondary,
                ToastKind::Warning => p.warning,
                ToastKind::Error => p.danger,
            };
            let response = egui::Frame::new()
                .fill(p.raised)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        super::widgets::icon(ui, icon, color);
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
        toasts.show("Entrée ajoutée", ToastKind::Saved, t0);
        let toast = toasts.visible(t0).unwrap();
        assert_eq!(toast.kind, ToastKind::Saved);
        assert_eq!(toasts.remaining(t0), Some(INFO_DURATION));
        assert!(toasts.visible(t0 + INFO_DURATION - Duration::from_millis(1)).is_some());
        assert!(toasts.visible(t0 + INFO_DURATION).is_none());
    }

    #[test]
    fn errors_and_warnings_stay_longer() {
        for kind in [ToastKind::Error, ToastKind::Warning] {
            let mut toasts = Toasts::default();
            let t0 = Instant::now();
            toasts.show("Conversion annulée : écart", kind, t0);
            assert_eq!(toasts.visible(t0).unwrap().kind, kind);
            assert!(toasts.visible(t0 + INFO_DURATION).is_some(), "{kind:?}");
            assert!(toasts.visible(t0 + ERROR_DURATION).is_none(), "{kind:?}");
        }
    }

    #[test]
    fn newest_message_replaces_the_previous_one_and_can_be_dismissed() {
        let mut toasts = Toasts::default();
        let t0 = Instant::now();
        toasts.show("Premier", ToastKind::Info, t0);
        toasts.show("Second", ToastKind::Info, t0 + Duration::from_secs(1));
        assert_eq!(toasts.visible(t0 + Duration::from_secs(1)).unwrap().text, "Second");
        toasts.dismiss();
        assert!(toasts.visible(t0 + Duration::from_secs(1)).is_none());
    }
}
