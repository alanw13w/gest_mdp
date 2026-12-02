//! Éditeur d'une entrée (nouvelle ou existante).
//!
//! On travaille sur une COPIE des champs : rien n'est écrit dans la base
//! tant que l'utilisateur n'a pas cliqué sur « Valider ». « Annuler » jette
//! simplement la copie.

use eframe::egui;


use crate::vault::{EntryDetails, EntryFields, EntryId, GroupId};

/// Ce que l'éditeur modifie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTarget {
    /// Nouvelle entrée, à créer dans ce groupe.
    New(GroupId),
    /// Entrée existante.
    Existing(EntryId),
}

pub struct EntryEditor {
    pub target: EditTarget,
    /// Copie de travail des champs.
    pub fields: EntryFields,
    show_password: bool,
    /// Message affiché si la validation échoue.
    error: Option<String>,
    /// Placer le curseur dans le titre à la première image.
    focus_title: bool,
}

/// Choix de l'utilisateur dans l'éditeur.
pub enum EditorOutcome {
    /// Valider : écrire ces champs dans la base.
    Save(EditTarget, EntryFields),
    Cancel,
}

impl EntryEditor {
    /// Éditeur vide pour une nouvelle entrée dans `group`.
    pub fn new_entry(group: GroupId) -> Self {
        Self {
            target: EditTarget::New(group),
            fields: EntryFields::default(),
            show_password: false,
            error: None,
            focus_title: true,
        }
    }

    /// Éditeur pré-rempli avec une entrée existante.
    pub fn edit(id: EntryId, details: &EntryDetails) -> Self {
        Self {
            target: EditTarget::Existing(id),
            fields: EntryFields::from(details),
            show_password: false,
            error: None,
            focus_title: true,
        }
    }

    pub fn is_new(&self) -> bool {
        matches!(self.target, EditTarget::New(_))
    }

    /// Vérifie les champs et prépare l'écriture.
    ///
    /// - Une NOUVELLE entrée doit avoir un titre (sinon elle serait
    ///   introuvable dans une liste).
    /// - Une entrée existante peut rester sans titre : KeePass l'autorise, et
    ///   on doit pouvoir en changer le mot de passe sans lui en inventer un.
    /// - Le titre est gardé tel quel (pas de suppression des espaces) : sinon
    ///   « Valider » sans rien toucher modifierait un titre comme « Banque »
    ///   suivi d'un espace, et créerait une version inutile dans l'historique.
    pub fn submit(&mut self) -> Option<EditorOutcome> {
        if self.is_new() && self.fields.title.trim().is_empty() {
            self.error = Some("Le titre est obligatoire.".into());
            return None;
        }
        Some(EditorOutcome::Save(self.target, self.fields.clone()))
    }
}

pub fn show(ui: &mut egui::Ui, editor: &mut EntryEditor) -> Option<EditorOutcome> {
    let mut outcome = None;

    ui.heading(if editor.is_new() { "Nouvelle entrée" } else { "Modifier l'entrée" });
    ui.add_space(6.0);

    // Chaque libellé au-dessus de son champ, champs sur toute la largeur :
    // reste lisible même si le panneau est étroit.
    let full = f32::INFINITY;

    ui.label("Titre");
    let title = ui.add(egui::TextEdit::singleline(&mut editor.fields.title).desired_width(full));
    if editor.focus_title {
        title.request_focus();
        editor.focus_title = false;
    }

    ui.label("Utilisateur");
    ui.add(egui::TextEdit::singleline(&mut editor.fields.username).desired_width(full));

    ui.label("Mot de passe");
    ui.add(
        egui::TextEdit::singleline(&mut *editor.fields.password)
            .password(!editor.show_password)
            .font(egui::TextStyle::Monospace)
            .desired_width(full),
    );
    ui.checkbox(&mut editor.show_password, "Afficher le mot de passe");

    ui.label("URL");
    ui.add(egui::TextEdit::singleline(&mut editor.fields.url).desired_width(full));

    ui.label("Notes");
    ui.add(
        egui::TextEdit::multiline(&mut editor.fields.notes)
            .desired_rows(4)
            .desired_width(full),
    );

    if let Some(error) = &editor.error {
        ui.add_space(4.0);
        ui.colored_label(ui.visuals().error_fg_color, format!("⚠ {error}"));
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Valider").clicked() {
            outcome = editor.submit();
        }
        if ui.button("Annuler").clicked() {
            outcome = Some(EditorOutcome::Cancel);
        }
    });

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeroize::Zeroizing;

    fn details(title: &str, password: &str) -> EntryDetails {
        EntryDetails {
            title: title.into(),
            username: "bob".into(),
            password: Zeroizing::new(password.into()),
            url: String::new(),
            notes: String::new(),
            modified: None,
        }
    }

    #[test]
    fn new_entry_editor_is_empty() {
        let group = GroupId::new();
        let e = EntryEditor::new_entry(group);
        assert!(e.is_new());
        assert_eq!(e.target, EditTarget::New(group));
        assert!(e.fields == EntryFields::default());
    }

    #[test]
    fn edit_editor_is_prefilled() {
        let id = EntryId::new();
        let e = EntryEditor::edit(id, &details("Banque", "secret"));
        assert!(!e.is_new());
        assert_eq!(e.fields.title, "Banque");
        assert_eq!(e.fields.password.as_str(), "secret");
    }

    #[test]
    fn new_entry_requires_a_title() {
        let mut e = EntryEditor::new_entry(GroupId::new());
        e.fields.title = "   ".into();
        assert!(e.submit().is_none());
        assert!(e.error.is_some());
    }

    #[test]
    fn existing_untitled_entry_can_be_saved() {
        let mut e = EntryEditor::edit(EntryId::new(), &details("", "ancien"));
        e.fields.password = Zeroizing::new("nouveau".into());
        assert!(matches!(e.submit(), Some(EditorOutcome::Save(..))));
    }

    #[test]
    fn unchanged_fields_are_submitted_exactly_as_loaded() {
        // Titre avec espaces (possible dans KeePass) : surtout ne pas le
        // « nettoyer », sinon Valider sans rien toucher modifierait l'entrée.
        let id = EntryId::new();
        let loaded = details("  Banque  ", "secret");
        let mut e = EntryEditor::edit(id, &loaded);
        let Some(EditorOutcome::Save(target, fields)) = e.submit() else {
            panic!("Save attendu");
        };
        assert_eq!(target, EditTarget::Existing(id));
        assert!(fields == EntryFields::from(&loaded));
    }
}
