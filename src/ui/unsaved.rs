//! Question « Enregistrer les modifications ? » posée avant de verrouiller
//! la base ou de fermer la fenêtre quand des modifications ne sont pas
//! encore enregistrées.

use eframe::egui;

/// Ce que l'utilisateur voulait faire quand on lui a posé la question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingExit {
    Lock,
    Close,
}

/// Réponse de l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Enregistrer, puis verrouiller / fermer.
    Save,
    /// Verrouiller / fermer en abandonnant les modifications.
    Discard,
    /// Ne rien faire : on reste dans la base.
    Cancel,
}

/// Faut-il poursuivre (verrouiller / fermer) après ce choix ?
///
/// - `Save` : on enregistre ; si ça échoue, on NE poursuit PAS (sinon les
///   modifications seraient perdues) et on renvoie le message d'erreur.
/// - `Discard` : on poursuit sans enregistrer.
/// - `Cancel` : on ne poursuit pas.
///
/// `save` n'est appelé que pour `Save`.
pub fn resolve(choice: Choice, save: impl FnOnce() -> Result<(), String>) -> Result<bool, String> {
    match choice {
        Choice::Save => save().map(|()| true),
        Choice::Discard => Ok(true),
        Choice::Cancel => Ok(false),
    }
}

/// Ce qui n'est pas encore enregistré.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsaved {
    /// Une entrée est ouverte dans l'éditeur avec des changements non validés.
    pub entry_in_editor: bool,
    /// La base a des modifications non enregistrées sur le disque.
    pub vault: bool,
}

/// Texte de la question, selon ce qui risque d'être perdu.
pub fn question(pending: PendingExit, unsaved: Unsaved) -> String {
    let action = match pending {
        PendingExit::Lock => "verrouiller",
        PendingExit::Close => "fermer",
    };
    match (unsaved.entry_in_editor, unsaved.vault) {
        (true, false) => format!(
            "Une entrée est en cours de modification et n'a pas été validée. L'enregistrer dans la base avant de {action}\u{a0}?"
        ),
        (true, true) => format!(
            "Une entrée est en cours de modification et la base contient d'autres modifications non enregistrées. Tout enregistrer avant de {action}\u{a0}?"
        ),
        _ => format!("La base contient des modifications qui ne sont pas encore enregistrées. Les enregistrer avant de {action}\u{a0}?"),
    }
}

/// Affiche la question. `error` : échec d'un enregistrement précédent.
pub fn show(ctx: &egui::Context, pending: PendingExit, unsaved: Unsaved, error: Option<&str>) -> Option<Choice> {
    let mut choice = None;

    let modal = egui::Modal::new(egui::Id::unique("modifications_non_enregistrees")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading("Modifications non enregistrées");
        ui.add_space(8.0);
        ui.label(question(pending, unsaved));

        if let Some(error) = error {
            ui.add_space(6.0);
            super::widgets::error_line(ui, &format!("Impossible d'enregistrer : {error}"));
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if super::widgets::primary_button(ui, "Enregistrer").clicked() {
                choice = Some(Choice::Save);
            }
            if super::widgets::danger_button(ui, "Ne pas enregistrer").clicked() {
                choice = Some(Choice::Discard);
            }
            if ui.button("Annuler").clicked() {
                choice = Some(Choice::Cancel);
            }
        });
    });

    // Échap ou clic à côté = Annuler (le choix le plus prudent).
    if choice.is_none() && modal.should_close() {
        choice = Some(Choice::Cancel);
    }
    choice
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn save_then_continue_when_saving_works() {
        let saved = Cell::new(false);
        let result = resolve(Choice::Save, || {
            saved.set(true);
            Ok(())
        });
        assert_eq!(result, Ok(true));
        assert!(saved.get());
    }

    #[test]
    fn failed_save_stops_and_reports_the_error() {
        let result = resolve(Choice::Save, || Err("format KDBX 3".into()));
        assert_eq!(result, Err("format KDBX 3".into()), "on ne verrouille / ferme pas");
    }

    #[test]
    fn discard_continues_without_saving() {
        let result = resolve(Choice::Discard, || panic!("ne doit pas enregistrer"));
        assert_eq!(result, Ok(true));
    }

    #[test]
    fn cancel_stays_without_saving() {
        let result = resolve(Choice::Cancel, || panic!("ne doit pas enregistrer"));
        assert_eq!(result, Ok(false));
    }

    fn unsaved(entry_in_editor: bool, vault: bool) -> Unsaved {
        Unsaved { entry_in_editor, vault }
    }

    #[test]
    fn question_names_the_action() {
        assert!(question(PendingExit::Lock, unsaved(false, true)).ends_with("avant de verrouiller\u{a0}?"));
        assert!(question(PendingExit::Close, unsaved(true, false)).ends_with("avant de fermer\u{a0}?"));
    }

    #[test]
    fn question_says_what_would_be_lost() {
        let base_only = question(PendingExit::Close, unsaved(false, true));
        assert!(base_only.starts_with("La base contient"));
        assert!(!base_only.contains("entrée"));

        let entry_only = question(PendingExit::Close, unsaved(true, false));
        assert!(entry_only.contains("entrée est en cours de modification"));
        assert!(!entry_only.contains("d'autres modifications"));

        let both = question(PendingExit::Close, unsaved(true, true));
        assert!(both.contains("entrée est en cours de modification"));
        assert!(both.contains("Tout enregistrer"));
    }
}
