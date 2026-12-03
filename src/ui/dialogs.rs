//! Fenêtres modales : demander un nom de groupe, confirmer une suppression.
//!
//! Chaque dialogue sait produire l'action à exécuter (`Dialog::confirm`),
//! ce qui permet de tester la logique sans egui.

use eframe::egui;

use super::vault_view::VaultAction;
use crate::vault::{EntryId, GroupId};

pub enum Dialog {
    NewGroup { parent: GroupId, name: String },
    RenameGroup { id: GroupId, name: String },
    /// `permanent` : la suppression sera définitive (déjà dans la corbeille).
    DeleteEntry { id: EntryId, title: String, permanent: bool },
    DeleteGroup { id: GroupId, name: String, permanent: bool },
    EmptyRecycleBin,
    /// Base KDBX 3 : la convertir en KDBX 4 pour pouvoir l'enregistrer.
    /// `format` : « KDBX 3.1 » ; `backup_name` : nom de la copie de l'original.
    ConvertToKdbx4 { format: String, backup_name: String },
}

/// Résultat d'une image du dialogue.
pub enum DialogResult {
    /// Toujours ouvert.
    Pending,
    /// Fermé sans rien faire (Annuler, Échap, clic à côté).
    Cancelled,
    /// Confirmé : exécuter cette action.
    Confirmed(VaultAction),
}

impl Dialog {
    /// Action correspondant à la confirmation, ou message d'erreur si la
    /// saisie est invalide (nom vide).
    pub fn confirm(&self) -> Result<VaultAction, String> {
        Ok(match self {
            Dialog::NewGroup { parent, name } => VaultAction::AddGroup { parent: *parent, name: group_name(name)? },
            Dialog::RenameGroup { id, name } => VaultAction::RenameGroup { id: *id, name: group_name(name)? },
            Dialog::DeleteEntry { id, .. } => VaultAction::DeleteEntry(*id),
            Dialog::DeleteGroup { id, .. } => VaultAction::DeleteGroup(*id),
            Dialog::EmptyRecycleBin => VaultAction::EmptyRecycleBin,
            Dialog::ConvertToKdbx4 { .. } => VaultAction::ConvertToKdbx4,
        })
    }

    fn title(&self) -> &'static str {
        match self {
            Dialog::NewGroup { .. } => "Nouveau groupe",
            Dialog::RenameGroup { .. } => "Renommer le groupe",
            Dialog::DeleteEntry { .. } => "Supprimer l'entrée",
            Dialog::DeleteGroup { .. } => "Supprimer le groupe",
            Dialog::EmptyRecycleBin => "Vider la corbeille",
            Dialog::ConvertToKdbx4 { .. } => "Convertir en KDBX 4",
        }
    }
}

/// Nom de groupe nettoyé (espaces retirés), refusé s'il est vide.
pub fn group_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        Err("Le nom ne peut pas être vide.".into())
    } else {
        Ok(name.to_owned())
    }
}

/// État d'affichage d'un dialogue, conservé entre deux images.
#[derive(Default)]
pub struct DialogUi {
    /// Message de validation (nom vide…).
    pub error: Option<String>,
    /// Le curseur a déjà été placé dans le champ. On ne le fait qu'une fois :
    /// sinon on le reprendrait au moment même où Entrée le libère, et la
    /// validation par Entrée ne serait jamais détectée.
    focused: bool,
}

impl DialogUi {
    /// Saisie refusée : on affiche l'erreur et on remet le curseur dans le
    /// champ (Entrée le lui avait retiré) pour que l'on puisse corriger.
    fn reject(&mut self, message: String) {
        self.error = Some(message);
        self.focused = false;
    }
}

/// Dessine le dialogue.
pub fn show(ui: &mut egui::Ui, dialog: &mut Dialog, state: &mut DialogUi) -> DialogResult {
    let mut cancel = false;
    let mut confirm = false;

    let modal = egui::Modal::new(egui::Id::unique("dialogue")).show(ui.ctx(), |ui| {
        ui.set_width(360.0);
        ui.heading(dialog.title());
        ui.add_space(8.0);

        let confirm_label = match dialog {
            Dialog::NewGroup { name, .. } | Dialog::RenameGroup { name, .. } => {
                let response = ui.add(egui::TextEdit::singleline(name).hint_text("Nom du groupe"));
                // Curseur dans le champ à l'ouverture du dialogue.
                if !state.focused {
                    state.focused = true;
                    response.request_focus();
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    confirm = true;
                }
                "Valider"
            }
            Dialog::DeleteEntry { title, permanent, .. } => {
                ui.label(format!("Supprimer l'entrée « {title} » ?"));
                deletion_note(ui, *permanent, "Elle sera déplacée dans la corbeille.");
                "Supprimer"
            }
            Dialog::DeleteGroup { name, permanent, .. } => {
                ui.label(format!("Supprimer le groupe « {name} » et tout son contenu ?"));
                deletion_note(ui, *permanent, "Il sera déplacé dans la corbeille, avec son contenu.");
                "Supprimer"
            }
            Dialog::EmptyRecycleBin => {
                ui.label("Effacer définitivement tout le contenu de la corbeille ?");
                ui.colored_label(ui.visuals().warn_fg_color, "Cette action est irréversible.");
                "Vider"
            }
            Dialog::ConvertToKdbx4 { format, backup_name } => {
                ui.label(format!(
                    "Cette base est au format {format}, que Gest MDP ne sait pas enregistrer. \
                     Elle va être convertie au format KDBX 4, lu par KeePass 2.35 et plus, \
                     KeePassXC 2.3 et plus, KeePassDX et Strongbox."
                ));
                ui.add_space(6.0);
                // Espaces insécables : les guillemets restent collés au nom.
                ui.label(format!("Le fichier d'origine est conservé à côté, sous le nom «\u{a0}{backup_name}\u{a0}»."));
                ui.add_space(6.0);
                ui.weak(
                    "Avant de remplacer le fichier, la base convertie est relue et comparée à la base ouverte \
                     (avec vos modifications) : au moindre écart, le fichier n'est pas modifié.",
                );
                "Convertir et enregistrer"
            }
        };

        if let Some(message) = state.error.as_deref() {
            ui.colored_label(ui.visuals().error_fg_color, format!("⚠ {message}"));
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            // Rouge plein pour confirmer une suppression, laiton sinon.
            let destructive = matches!(dialog, Dialog::DeleteEntry { .. } | Dialog::DeleteGroup { .. } | Dialog::EmptyRecycleBin);
            let confirm_button = if destructive {
                super::widgets::danger_filled_button(ui, confirm_label)
            } else {
                super::widgets::primary_button(ui, confirm_label)
            };
            if confirm_button.clicked() {
                confirm = true;
            }
            if ui.button("Annuler").clicked() {
                cancel = true;
            }
        });
    });

    // Une confirmation (bouton ou Entrée) passe par la validation.
    if confirm {
        return match dialog.confirm() {
            Ok(action) => DialogResult::Confirmed(action),
            Err(message) => {
                state.reject(message);
                DialogResult::Pending
            }
        };
    }
    if cancel || modal.should_close() {
        return DialogResult::Cancelled;
    }
    DialogResult::Pending
}

fn deletion_note(ui: &mut egui::Ui, permanent: bool, to_bin: &str) {
    if permanent {
        ui.colored_label(ui.visuals().warn_fg_color, "La suppression sera définitive.");
    } else {
        ui.weak(to_bin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_input_shows_error_and_refocuses_the_field() {
        let mut ui = DialogUi { error: None, focused: true };
        ui.reject("Le nom ne peut pas être vide.".into());
        assert_eq!(ui.error.as_deref(), Some("Le nom ne peut pas être vide."));
        assert!(!ui.focused, "le focus sera redonné au champ à la prochaine image");
    }

    #[test]
    fn group_name_is_trimmed_and_required() {
        assert_eq!(group_name("  Banque ").unwrap(), "Banque");
        assert!(group_name("").is_err());
        assert!(group_name("   ").is_err());
    }

    #[test]
    fn confirming_name_dialogs_validates_the_name() {
        let parent = GroupId::new();
        let empty = Dialog::NewGroup { parent, name: " ".into() };
        assert!(empty.confirm().is_err());

        let ok = Dialog::NewGroup { parent, name: " Perso ".into() };
        let Ok(VaultAction::AddGroup { parent: p, name }) = ok.confirm() else {
            panic!("AddGroup attendu");
        };
        assert_eq!((p, name.as_str()), (parent, "Perso"));

        let id = GroupId::new();
        let rename = Dialog::RenameGroup { id, name: "Nouveau".into() };
        assert!(matches!(rename.confirm(), Ok(VaultAction::RenameGroup { id: i, .. }) if i == id));
    }

    #[test]
    fn confirming_deletions_gives_matching_actions() {
        let (e, g) = (EntryId::new(), GroupId::new());
        let d = Dialog::DeleteEntry { id: e, title: "x".into(), permanent: false };
        assert!(matches!(d.confirm(), Ok(VaultAction::DeleteEntry(i)) if i == e));
        let d = Dialog::DeleteGroup { id: g, name: "x".into(), permanent: true };
        assert!(matches!(d.confirm(), Ok(VaultAction::DeleteGroup(i)) if i == g));
        assert!(matches!(Dialog::EmptyRecycleBin.confirm(), Ok(VaultAction::EmptyRecycleBin)));
    }

    #[test]
    fn confirming_conversion_gives_convert_action() {
        let d = Dialog::ConvertToKdbx4 { format: "KDBX 3.1".into(), backup_name: "x (KDBX 3).kdbx".into() };
        assert!(matches!(d.confirm(), Ok(VaultAction::ConvertToKdbx4)));
    }
}
