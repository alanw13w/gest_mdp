//! Éditeur d'une entrée (nouvelle ou existante).
//!
//! On travaille sur une COPIE des champs : rien n'est écrit dans la base
//! tant que l'utilisateur n'a pas cliqué sur « Valider ». « Annuler » jette
//! simplement la copie.

use eframe::egui::{self, RichText};
use zeroize::Zeroizing;

use super::{theme, widgets};

use crate::generator::{self, GeneratorError, GeneratorOptions, MAX_LENGTH, MIN_LENGTH};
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
    /// Champs au moment de l'ouverture de l'éditeur, pour savoir si
    /// l'utilisateur a changé quelque chose.
    original: EntryFields,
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
            original: EntryFields::default(),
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
            original: EntryFields::from(details),
            show_password: false,
            error: None,
            focus_title: true,
        }
    }

    pub fn is_new(&self) -> bool {
        matches!(self.target, EditTarget::New(_))
    }

    /// L'utilisateur a-t-il changé quelque chose depuis l'ouverture ?
    /// Pour une nouvelle entrée : dès qu'un champ n'est plus vide.
    /// Taper puis effacer un caractère ne compte pas.
    pub fn has_changes(&self) -> bool {
        self.fields != self.original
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

    /// Message affiché après une validation refusée.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Place un mot de passe généré dans le champ, en clair pour que
    /// l'utilisateur le voie ; ou affiche pourquoi la génération a échoué.
    pub fn apply_generated(&mut self, result: Result<Zeroizing<String>, GeneratorError>) {
        match result {
            Ok(password) => {
                self.fields.password = password;
                self.show_password = true;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Génération impossible : {e}.")),
        }
    }
}

pub fn show(ui: &mut egui::Ui, editor: &mut EntryEditor, options: &mut GeneratorOptions) -> Option<EditorOutcome> {
    let mut outcome = None;

    ui.label(RichText::new(if editor.is_new() { "Nouvelle entrée" } else { "Modifier l'entrée" }).text_style(theme::title_style()));
    ui.add_space(12.0);

    // Chaque libellé au-dessus de son champ, champs sur toute la largeur :
    // reste lisible même si le panneau est étroit.
    let full = f32::INFINITY;
    let margin = egui::vec2(10.0, 7.0);

    widgets::field_label(ui, "Titre");
    let title = ui.add(egui::TextEdit::singleline(&mut editor.fields.title).margin(margin).desired_width(full));
    if editor.focus_title {
        title.request_focus();
        editor.focus_title = false;
    }
    ui.add_space(6.0);

    widgets::field_label(ui, "Utilisateur");
    ui.add(egui::TextEdit::singleline(&mut editor.fields.username).margin(margin).desired_width(full));
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        widgets::field_label(ui, "Mot de passe");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggle = if editor.show_password { "Masquer" } else { "Afficher" };
            if widgets::text_action(ui, toggle, "Afficher ou masquer le mot de passe").clicked() {
                editor.show_password = !editor.show_password;
            }
        });
    });
    ui.horizontal(|ui| {
        let generate = widgets::primary_button(ui, "Générer").on_hover_text("Remplacer par un mot de passe aléatoire");
        ui.add(
            egui::TextEdit::singleline(&mut *editor.fields.password)
                .password(!editor.show_password)
                .font(egui::TextStyle::Monospace)
                .margin(margin)
                .desired_width(ui.available_width()),
        );
        if generate.clicked() {
            editor.apply_generated(generator::generate(options));
        }
    });
    widgets::strength_meter(ui, generator::estimate_entropy(&editor.fields.password));
    generator_options(ui, options);
    ui.add_space(6.0);

    widgets::field_label(ui, "Site (URL)");
    ui.add(
        egui::TextEdit::singleline(&mut editor.fields.url)
            .hint_text("https://")
            .margin(margin)
            .desired_width(full),
    );
    ui.add_space(6.0);

    widgets::field_label(ui, "Notes");
    ui.add(
        egui::TextEdit::multiline(&mut editor.fields.notes)
            .margin(margin)
            .desired_rows(4)
            .desired_width(full),
    );

    if let Some(error) = &editor.error {
        ui.add_space(6.0);
        ui.colored_label(ui.visuals().error_fg_color, format!("⚠ {error}"));
    }

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        if widgets::primary_button(ui, "Valider").clicked() {
            outcome = editor.submit();
        }
        if ui.button("Annuler").clicked() {
            outcome = Some(EditorOutcome::Cancel);
        }
    });

    outcome
}

/// Réglages du générateur, dans un volet replié par défaut.
fn generator_options(ui: &mut egui::Ui, options: &mut GeneratorOptions) {
    egui::CollapsingHeader::new(RichText::new("Réglages du générateur").size(13.5))
        .id_salt("options_generateur")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut options.length, MIN_LENGTH..=MAX_LENGTH));
                ui.label("caractères");
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut options.lowercase, "a-z");
                ui.checkbox(&mut options.uppercase, "A-Z");
                ui.checkbox(&mut options.digits, "0-9");
                ui.checkbox(&mut options.symbols, "!#$…");
            });
            ui.checkbox(&mut options.exclude_ambiguous, "Sans caractères ambigus (0 O 1 l I |)");

            if options.entropy_bits() > 0.0 {
                widgets::strength_meter(ui, options.entropy_bits());
            } else {
                ui.colored_label(ui.visuals().warn_fg_color, "Cochez au moins un type de caractères.");
            }
        });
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
    fn generated_password_replaces_the_field_and_is_shown() {
        let mut e = EntryEditor::edit(EntryId::new(), &details("Banque", "ancien"));
        e.apply_generated(Ok(Zeroizing::new("N0uve@u-mdp".into())));
        assert_eq!(e.fields.password.as_str(), "N0uve@u-mdp");
        assert!(e.show_password, "on montre le mot de passe généré");
        assert!(e.error.is_none());
    }

    #[test]
    fn generation_failure_keeps_password_and_explains() {
        let mut e = EntryEditor::edit(EntryId::new(), &details("Banque", "ancien"));
        e.apply_generated(Err(GeneratorError::NoCharacterClass));
        assert_eq!(e.fields.password.as_str(), "ancien");
        assert!(e.error.as_deref().unwrap().contains("au moins un type"));
    }

    #[test]
    fn fresh_editors_have_no_changes() {
        assert!(!EntryEditor::new_entry(GroupId::new()).has_changes());
        assert!(!EntryEditor::edit(EntryId::new(), &details("Banque", "secret")).has_changes());
    }

    #[test]
    fn any_typed_field_counts_as_a_change() {
        let mut e = EntryEditor::new_entry(GroupId::new());
        e.fields.notes = "à finir".into();
        assert!(e.has_changes(), "nouvelle entrée : un seul champ rempli suffit");

        let mut e = EntryEditor::edit(EntryId::new(), &details("Banque", "secret"));
        e.fields.password = Zeroizing::new("nouveau".into());
        assert!(e.has_changes());
    }

    #[test]
    fn typing_then_undoing_is_not_a_change() {
        let mut e = EntryEditor::edit(EntryId::new(), &details("Banque", "secret"));
        e.fields.title.push('!');
        e.fields.title.pop();
        assert!(!e.has_changes());
    }

    #[test]
    fn generated_password_is_a_change() {
        let mut e = EntryEditor::edit(EntryId::new(), &details("Banque", "ancien"));
        e.apply_generated(Ok(Zeroizing::new("N0uve@u-mdp".into())));
        assert!(e.has_changes());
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
