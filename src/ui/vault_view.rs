//! Vue principale d'une base ouverte :
//!
//! ```text
//! | Enregistrer | Verrouiller |                     <- barre du haut
//! | Groupes (arbre) | Entrées du groupe | Détail / Éditeur |
//! ```
//!
//! La sélection (groupe, entrée) est mémorisée par identifiant dans
//! `VaultViewState` ; sa logique est testée en bas du fichier. Les
//! modifications ne sont jamais faites ici : on renvoie une `VaultAction`
//! que `app.rs` exécute.

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use eframe::egui;
use zeroize::Zeroizing;

use super::dialogs::{self, Dialog, DialogResult};
use super::entry_editor::{self, EditTarget, EditorOutcome, EntryEditor};
use crate::generator::GeneratorOptions;
use crate::vault::{EntryDetails, EntryFields, EntryId, EntrySummary, GroupId, GroupNode, Vault};

#[derive(Default)]
pub struct VaultViewState {
    /// Groupe affiché (None = la racine).
    selected_group: Option<GroupId>,
    /// Entrée dont on affiche le détail.
    selected_entry: Option<EntryId>,
    /// Mot de passe de l'entrée sélectionnée affiché en clair ?
    show_password: bool,
    /// Texte de recherche ; non vide = on affiche les résultats de tous les
    /// groupes au lieu des entrées du groupe sélectionné.
    search: String,
    /// Éditeur ouvert (nouvelle entrée ou modification). Tant qu'il est
    /// ouvert, le reste de la vue est désactivé.
    editor: Option<EntryEditor>,
    /// Fenêtre modale ouverte (nom de groupe, confirmation…).
    dialog: Option<Dialog>,
    /// État d'affichage de la fenêtre modale (erreur, focus).
    dialog_ui: dialogs::DialogUi,
    /// Réglages du générateur de mots de passe, gardés d'une entrée à l'autre.
    generator: GeneratorOptions,
    /// Fenêtre d'aide « Raccourcis clavier » ouverte ?
    show_shortcuts: bool,
}

/// Raccourcis clavier de la vue principale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Save,
    Lock,
    NewEntry,
    CopyPassword,
    CopyUsername,
    Help,
}

/// Effet d'un raccourci, à appliquer par `show` (qui a accès à la base).
/// Pas de `Debug` : `VaultAction` peut contenir un secret.
pub enum ShortcutEffect {
    Action(VaultAction),
    NewEntry(GroupId),
    Copy { entry: EntryId, password: bool },
    ToggleHelp,
}

/// Liste affichée dans la fenêtre d'aide (et reprise dans le README).
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+S", "Enregistrer la base"),
    ("Ctrl+L", "Verrouiller la base"),
    ("Ctrl+F", "Rechercher (Échap pour effacer)"),
    ("Ctrl+N", "Nouvelle entrée dans le groupe affiché"),
    ("Ctrl+C", "Copier le mot de passe de l'entrée sélectionnée"),
    ("Ctrl+B", "Copier le nom d'utilisateur de l'entrée sélectionnée"),
    ("F1", "Afficher / masquer cette aide"),
];

impl VaultViewState {
    /// Groupe affiché, la racine par défaut.
    pub fn current_group(&self, root: GroupId) -> GroupId {
        self.selected_group.unwrap_or(root)
    }

    /// Changer de groupe désélectionne l'entrée (elle n'est plus visible).
    pub fn select_group(&mut self, group: GroupId) {
        if self.selected_group != Some(group) {
            self.selected_group = Some(group);
            self.selected_entry = None;
            self.show_password = false;
        }
    }

    /// Changer d'entrée re-masque le mot de passe.
    pub fn select_entry(&mut self, entry: EntryId) {
        if self.selected_entry != Some(entry) {
            self.selected_entry = Some(entry);
            self.show_password = false;
        }
    }

    #[cfg(test)]
    pub fn selected_entry(&self) -> Option<EntryId> {
        self.selected_entry
    }

    /// Une recherche est active dès qu'il y a autre chose que des espaces.
    pub fn is_searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    pub fn clear_search(&mut self) {
        self.search.clear();
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    /// Les raccourcis de la vue (Ctrl+F…) ne sont actifs que si aucun
    /// éditeur ni dialogue n'est ouvert.
    pub fn shortcuts_enabled(&self) -> bool {
        self.editor.is_none() && self.dialog.is_none()
    }

    /// Ce que fait un raccourci dans l'état actuel (logique pure, testée).
    /// `None` : le raccourci ne fait rien ici (pas d'entrée sélectionnée,
    /// éditeur ou dialogue ouvert…).
    pub fn shortcut_effect(&self, shortcut: Shortcut, root: GroupId) -> Option<ShortcutEffect> {
        if !self.shortcuts_enabled() {
            return None;
        }
        Some(match shortcut {
            Shortcut::Save => ShortcutEffect::Action(VaultAction::Save),
            Shortcut::Lock => ShortcutEffect::Action(VaultAction::Lock),
            Shortcut::NewEntry => ShortcutEffect::NewEntry(self.current_group(root)),
            Shortcut::CopyPassword => ShortcutEffect::Copy { entry: self.selected_entry?, password: true },
            Shortcut::CopyUsername => ShortcutEffect::Copy { entry: self.selected_entry?, password: false },
            Shortcut::Help => ShortcutEffect::ToggleHelp,
        })
    }

    fn open_dialog(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.dialog_ui = dialogs::DialogUi::default();
    }

    // --- Appelées par app.rs après l'exécution d'une action ---------------

    /// Une entrée vient d'être créée ou modifiée : on ferme l'éditeur et on
    /// la sélectionne.
    pub fn entry_saved(&mut self, id: EntryId) {
        self.editor = None;
        self.select_entry(id);
    }

    /// Une entrée vient d'être supprimée (ou mise à la corbeille).
    pub fn entry_deleted(&mut self, id: EntryId) {
        if self.selected_entry == Some(id) {
            self.selected_entry = None;
            self.show_password = false;
        }
    }

    /// Un groupe vient d'être supprimé : s'il était affiché, on revient à
    /// la racine.
    pub fn group_deleted(&mut self, id: GroupId) {
        if self.selected_group == Some(id) {
            self.selected_group = None;
            self.selected_entry = None;
        }
    }

    /// Oublie la sélection d'un groupe ou d'une entrée qui n'existe plus
    /// (sous-groupe d'un groupe supprimé, corbeille vidée…). Appelée après
    /// chaque modification de la base.
    pub fn forget_missing(&mut self, group_exists: impl Fn(GroupId) -> bool, entry_exists: impl Fn(EntryId) -> bool) {
        if self.selected_group.is_some_and(|g| !group_exists(g)) {
            self.selected_group = None;
            self.selected_entry = None;
        }
        if self.selected_entry.is_some_and(|e| !entry_exists(e)) {
            self.selected_entry = None;
            self.show_password = false;
        }
    }
}

/// Identifiant du champ de recherche (pour lui donner le focus avec Ctrl+F).
fn search_field_id() -> egui::Id {
    egui::Id::unique("champ_recherche")
}

/// Ce que l'utilisateur demande ; exécuté par `app.rs`.
pub enum VaultAction {
    Save,
    Lock,
    CopyToClipboard(Zeroizing<String>),
    SaveEntry(EditTarget, EntryFields),
    DeleteEntry(EntryId),
    AddGroup { parent: GroupId, name: String },
    RenameGroup { id: GroupId, name: String },
    DeleteGroup(GroupId),
    EmptyRecycleBin,
}

/// Texte affiché à la place d'un mot de passe masqué. Longueur fixe :
/// on ne révèle pas la longueur du vrai mot de passe.
pub const MASK: &str = "••••••••";

pub fn show(ui: &mut egui::Ui, state: &mut VaultViewState, vault: &Vault) -> Option<VaultAction> {
    let mut action = None;
    let editing = state.is_editing();
    let root = vault.root_id();
    let bin = vault.recycle_bin();

    // Raccourcis clavier (désactivés pendant l'édition et dans les dialogues).
    if let Some(effect) = read_shortcut(ui, state).and_then(|s| state.shortcut_effect(s, root)) {
        match effect {
            ShortcutEffect::Action(a) => action = Some(a),
            ShortcutEffect::NewEntry(group) => state.editor = Some(EntryEditor::new_entry(group)),
            ShortcutEffect::Copy { entry, password } => {
                if let Some(d) = vault.entry_details(entry) {
                    let secret = if password { d.password.clone() } else { Zeroizing::new(d.username.clone()) };
                    action = Some(VaultAction::CopyToClipboard(secret));
                }
            }
            ShortcutEffect::ToggleHelp => state.show_shortcuts = !state.show_shortcuts,
        }
    }
    shortcuts_window(ui, &mut state.show_shortcuts);

    egui::Panel::top("barre").show(ui, |ui| {
        ui.add_enabled_ui(!editing, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Enregistrer").on_hover_text("Ctrl+S").clicked() {
                    action = Some(VaultAction::Save);
                }
                if ui.button("Verrouiller").on_hover_text("Ctrl+L").clicked() {
                    action = Some(VaultAction::Lock);
                }
                ui.separator();
                ui.weak(vault.path().display().to_string());
                // À droite : aide des raccourcis et thème clair / sombre.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::widgets::global_theme_preference_buttons(ui);
                    if ui.button("Raccourcis").on_hover_text("F1").clicked() {
                        state.show_shortcuts = !state.show_shortcuts;
                    }
                });
            });
        });
    });

    egui::Panel::left("groupes")
        .resizable(true)
        .default_size(220.0)
        .min_size(160.0)
        .show(ui, |ui| {
            ui.add_enabled_ui(!editing, |ui| {
                ui.heading("Groupes");
                ui.weak("Clic droit : nouveau, renommer, supprimer");
                ui.add_space(4.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let ctx = TreeContext { root, bin, vault };
                    group_tree(ui, &vault.group_tree(), state, &ctx);
                });
            });
        });

    egui::Panel::right("detail")
        .resizable(true)
        .default_size(340.0)
        .min_size(300.0)
        .show(ui, |ui| {
            if let Some(editor) = &mut state.editor {
                match entry_editor::show(ui, editor, &mut state.generator) {
                    Some(EditorOutcome::Save(target, fields)) => {
                        action = Some(VaultAction::SaveEntry(target, fields));
                    }
                    Some(EditorOutcome::Cancel) => state.editor = None,
                    None => {}
                }
                return;
            }

            ui.heading("Détail");
            ui.add_space(4.0);
            let selected = state.selected_entry.and_then(|id| Some((id, vault.entry_details(id)?)));
            match selected {
                Some((id, details)) => {
                    ui.horizontal(|ui| {
                        if ui.button("Modifier").clicked() {
                            state.editor = Some(EntryEditor::edit(id, &details));
                        }
                        if ui.button("Supprimer").clicked() {
                            let permanent = vault.entry_group(id).is_some_and(|g| vault.deletes_permanently(g));
                            state.open_dialog(Dialog::DeleteEntry { id, title: details.title.clone(), permanent });
                        }
                    });
                    ui.add_space(6.0);
                    if let Some(a) = entry_details(ui, &details, &mut state.show_password) {
                        action = Some(a);
                    }
                }
                None => {
                    ui.weak("Sélectionnez une entrée.");
                }
            }
        });

    egui::CentralPanel::default().show(ui, |ui| {
        ui.add_enabled_ui(!editing, |ui| {
            search_bar(ui, state);
            ui.add_space(6.0);

            if state.is_searching() {
                let results = vault.search(&state.search);
                ui.heading(format!("Résultats ({})", results.len()));
                let rows = results.iter().map(|r| (&r.entry, Some(r.group_name.as_str())));
                entry_table(ui, rows, true, state, "Aucune entrée ne correspond à la recherche.");
            } else {
                let group = state.current_group(root);
                ui.horizontal(|ui| {
                    ui.heading("Entrées");
                    if ui.button("+ Nouvelle entrée").clicked() {
                        state.editor = Some(EntryEditor::new_entry(group));
                    }
                });
                let entries = vault.entries_in(group);
                let rows = entries.iter().map(|e| (e, None));
                entry_table(ui, rows, false, state, "Ce groupe ne contient aucune entrée.");
            }
        });
    });

    if let Some(dialog) = &mut state.dialog {
        match dialogs::show(ui, dialog, &mut state.dialog_ui) {
            DialogResult::Pending => {}
            DialogResult::Cancelled => state.dialog = None,
            DialogResult::Confirmed(a) => {
                state.dialog = None;
                action = Some(a);
            }
        }
    }

    action
}

/// Lit le raccourci clavier pressé dans cette image, s'il y en a un.
fn read_shortcut(ui: &mut egui::Ui, state: &VaultViewState) -> Option<Shortcut> {
    if !state.shortcuts_enabled() {
        return None;
    }
    // Si un champ de texte a le focus, Ctrl+C / Ctrl+B doivent garder leur
    // sens habituel dans ce champ (copier le texte sélectionné…).
    let typing = ui.ctx().egui_wants_keyboard_input();
    let cmd = egui::Modifiers::COMMAND;
    ui.input_mut(|i| {
        // Particularité : la couche fenêtre (egui-winit) transforme Ctrl+C en
        // un événement `Copy` et NE transmet PAS la touche C elle-même.
        let copy_event = i.events.iter().position(|e| matches!(e, egui::Event::Copy));
        if i.consume_key(cmd, egui::Key::S) {
            Some(Shortcut::Save)
        } else if i.consume_key(cmd, egui::Key::L) {
            Some(Shortcut::Lock)
        } else if i.consume_key(cmd, egui::Key::N) {
            Some(Shortcut::NewEntry)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::F1) {
            Some(Shortcut::Help)
        } else if let (false, Some(index)) = (typing, copy_event) {
            i.events.remove(index);
            Some(Shortcut::CopyPassword)
        } else if !typing && i.consume_key(cmd, egui::Key::B) {
            Some(Shortcut::CopyUsername)
        } else {
            None
        }
    })
}

/// Fenêtre d'aide listant les raccourcis clavier.
fn shortcuts_window(ui: &mut egui::Ui, open: &mut bool) {
    egui::Window::new("Raccourcis clavier")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .show(ui.ctx(), |ui| {
            egui::Grid::new("raccourcis").num_columns(2).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
                for (keys, what) in SHORTCUTS {
                    ui.monospace(*keys);
                    ui.label(*what);
                    ui.end_row();
                }
            });
        });
}

/// Champ de recherche. Ctrl+F y place le curseur, Échap l'efface.
fn search_bar(ui: &mut egui::Ui, state: &mut VaultViewState) {
    let id = search_field_id();
    // Pendant l'édition ou dans un dialogue, Ctrl+F ne doit pas voler le
    // curseur au champ en cours de saisie.
    if state.shortcuts_enabled() && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        ui.memory_mut(|m| m.request_focus(id));
    }

    ui.horizontal(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .id(id)
                .hint_text("Rechercher (Ctrl+F)")
                .desired_width(ui.available_width() - 40.0),
        );
        if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.clear_search();
        }
        if state.is_searching() && ui.small_button("✕").on_hover_text("Effacer la recherche").clicked() {
            state.clear_search();
        }
    });
}

/// Informations communes à tout l'arbre.
struct TreeContext<'a> {
    root: GroupId,
    bin: Option<GroupId>,
    vault: &'a Vault,
}

/// Arbre des groupes, dessiné récursivement. Les groupes ayant des
/// sous-groupes sont repliables (ouverts par défaut). Clic droit = menu.
fn group_tree(ui: &mut egui::Ui, node: &GroupNode, state: &mut VaultViewState, ctx: &TreeContext<'_>) {
    let selected = state.current_group(ctx.root) == node.id;
    let name = if node.name.is_empty() { "(racine)" } else { node.name.as_str() };
    let icon = if Some(node.id) == ctx.bin { "🗑 " } else { "" };
    let label = format!("{icon}{name} ({})", node.entry_count);

    let group_label = |ui: &mut egui::Ui, state: &mut VaultViewState| {
        let response = ui.selectable_label(selected, label.clone());
        if response.clicked() {
            state.select_group(node.id);
        }
        response.context_menu(|ui| group_menu(ui, node, state, ctx));
    };

    if node.children.is_empty() {
        ui.horizontal(|ui| {
            // Décalage pour s'aligner avec les groupes qui ont une flèche.
            ui.add_space(ui.spacing().indent);
            group_label(ui, state);
        });
    } else {
        let id = ui.make_persistent_id(node.id);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
            .show_header(ui, |ui| group_label(ui, state))
            .body(|ui| {
                for child in &node.children {
                    group_tree(ui, child, state, ctx);
                }
            });
    }
}

/// Menu contextuel (clic droit) d'un groupe.
fn group_menu(ui: &mut egui::Ui, node: &GroupNode, state: &mut VaultViewState, ctx: &TreeContext<'_>) {
    if ui.button("Nouveau sous-groupe…").clicked() {
        state.open_dialog(Dialog::NewGroup { parent: node.id, name: String::new() });
    }
    if ui.button("Renommer…").clicked() {
        state.open_dialog(Dialog::RenameGroup { id: node.id, name: node.name.clone() });
    }
    if node.id != ctx.root && ui.button("Supprimer…").clicked() {
        let permanent = ctx.vault.group_deletion_is_permanent(node.id);
        state.open_dialog(Dialog::DeleteGroup { id: node.id, name: node.name.clone(), permanent });
    }
    if Some(node.id) == ctx.bin {
        ui.separator();
        if ui.button("Vider la corbeille…").clicked() {
            state.open_dialog(Dialog::EmptyRecycleBin);
        }
    }
}

/// Tableau d'entrées : titre + utilisateur (+ groupe pendant une
/// recherche). Un clic sur le titre sélectionne l'entrée.
fn entry_table<'a>(
    ui: &mut egui::Ui,
    rows: impl ExactSizeIterator<Item = (&'a EntrySummary, Option<&'a str>)>,
    show_group: bool,
    state: &mut VaultViewState,
    empty_message: &str,
) {
    if rows.len() == 0 {
        ui.weak(empty_message);
        return;
    }
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("entrees")
            .num_columns(if show_group { 3 } else { 2 })
            .striped(true)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.strong("Titre");
                ui.strong("Utilisateur");
                if show_group {
                    ui.strong("Groupe");
                }
                ui.end_row();

                for (entry, group) in rows {
                    let selected = state.selected_entry == Some(entry.id);
                    let title = if entry.title.is_empty() { "(sans titre)" } else { entry.title.as_str() };
                    if ui.selectable_label(selected, title).clicked() {
                        state.select_entry(entry.id);
                    }
                    ui.label(&entry.username);
                    if let Some(group) = group {
                        ui.weak(group);
                    }
                    ui.end_row();
                }
            });
    });
}

/// Panneau de détail d'une entrée. Renvoie une action de copie si
/// l'utilisateur clique sur un bouton « Copier ».
fn entry_details(ui: &mut egui::Ui, d: &EntryDetails, show_password: &mut bool) -> Option<VaultAction> {
    let mut action = None;

    egui::Grid::new("detail_entree")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.weak("Titre");
            ui.strong(&d.title);
            ui.end_row();

            ui.weak("Utilisateur");
            ui.horizontal(|ui| {
                ui.label(&d.username);
                if !d.username.is_empty() && ui.small_button("Copier").clicked() {
                    action = Some(VaultAction::CopyToClipboard(Zeroizing::new(d.username.clone())));
                }
            });
            ui.end_row();

            ui.weak("Mot de passe");
            ui.horizontal(|ui| {
                if *show_password {
                    ui.monospace(d.password.as_str());
                } else {
                    ui.monospace(MASK);
                }
                let toggle = if *show_password { "Masquer" } else { "Afficher" };
                if ui.small_button(toggle).clicked() {
                    *show_password = !*show_password;
                }
                if ui.small_button("Copier").clicked() {
                    action = Some(VaultAction::CopyToClipboard(d.password.clone()));
                }
            });
            ui.end_row();

            ui.weak("URL");
            if d.url.starts_with("http://") || d.url.starts_with("https://") {
                ui.hyperlink(&d.url);
            } else {
                ui.label(&d.url);
            }
            ui.end_row();

            ui.weak("Modifiée le");
            ui.label(d.modified.map(format_local).unwrap_or_default());
            ui.end_row();
        });

    if !d.notes.is_empty() {
        ui.add_space(8.0);
        ui.weak("Notes");
        ui.label(&d.notes);
    }

    action
}

/// Les dates KeePass sont en UTC : on les affiche en heure locale.
fn format_local(utc: NaiveDateTime) -> String {
    Utc.from_utc_datetime(&utc)
        .with_timezone(&Local)
        .format("%d.%m.%Y %H:%M")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_is_the_default_group() {
        let root = GroupId::new();
        let state = VaultViewState::default();
        assert_eq!(state.current_group(root), root);
        assert_eq!(state.selected_entry(), None);
    }

    #[test]
    fn selecting_another_group_clears_entry_and_hides_password() {
        let mut state = VaultViewState::default();
        let (g1, g2, e) = (GroupId::new(), GroupId::new(), EntryId::new());

        state.select_group(g1);
        state.select_entry(e);
        state.show_password = true;

        state.select_group(g1); // même groupe : rien ne change
        assert_eq!(state.selected_entry(), Some(e));
        assert!(state.show_password);

        state.select_group(g2);
        assert_eq!(state.current_group(GroupId::new()), g2);
        assert_eq!(state.selected_entry(), None);
        assert!(!state.show_password);
    }

    #[test]
    fn selecting_another_entry_hides_password() {
        let mut state = VaultViewState::default();
        let (e1, e2) = (EntryId::new(), EntryId::new());

        state.select_entry(e1);
        state.show_password = true;
        state.select_entry(e1);
        assert!(state.show_password, "re-cliquer la même entrée ne masque pas");

        state.select_entry(e2);
        assert_eq!(state.selected_entry(), Some(e2));
        assert!(!state.show_password);
    }

    #[test]
    fn search_is_active_only_with_real_text() {
        let mut state = VaultViewState::default();
        assert!(!state.is_searching());

        state.search = "   ".into();
        assert!(!state.is_searching(), "des espaces ne lancent pas de recherche");

        state.search = "mail".into();
        assert!(state.is_searching());

        state.clear_search();
        assert!(!state.is_searching() && state.search.is_empty());
    }

    #[test]
    fn saving_an_entry_closes_editor_and_selects_it() {
        let mut state = VaultViewState::default();
        state.editor = Some(EntryEditor::new_entry(GroupId::new()));
        assert!(state.is_editing());

        let id = EntryId::new();
        state.entry_saved(id);
        assert!(!state.is_editing());
        assert_eq!(state.selected_entry(), Some(id));
    }

    #[test]
    fn deleting_the_selected_entry_clears_selection() {
        let mut state = VaultViewState::default();
        let (e1, e2) = (EntryId::new(), EntryId::new());
        state.select_entry(e1);

        state.entry_deleted(e2); // une autre entrée : sélection inchangée
        assert_eq!(state.selected_entry(), Some(e1));

        state.entry_deleted(e1);
        assert_eq!(state.selected_entry(), None);
    }

    #[test]
    fn shortcut_effects_depend_on_the_state() {
        let mut state = VaultViewState::default();
        let (root, group, entry) = (GroupId::new(), GroupId::new(), EntryId::new());

        assert!(matches!(state.shortcut_effect(Shortcut::Save, root), Some(ShortcutEffect::Action(VaultAction::Save))));
        assert!(matches!(state.shortcut_effect(Shortcut::Lock, root), Some(ShortcutEffect::Action(VaultAction::Lock))));
        assert!(matches!(state.shortcut_effect(Shortcut::Help, root), Some(ShortcutEffect::ToggleHelp)));

        // Nouvelle entrée : dans le groupe affiché (la racine par défaut).
        assert!(matches!(state.shortcut_effect(Shortcut::NewEntry, root), Some(ShortcutEffect::NewEntry(g)) if g == root));
        state.select_group(group);
        assert!(matches!(state.shortcut_effect(Shortcut::NewEntry, root), Some(ShortcutEffect::NewEntry(g)) if g == group));

        // Copier : seulement avec une entrée sélectionnée.
        assert!(state.shortcut_effect(Shortcut::CopyPassword, root).is_none());
        state.select_entry(entry);
        assert!(matches!(
            state.shortcut_effect(Shortcut::CopyPassword, root),
            Some(ShortcutEffect::Copy { entry: e, password: true }) if e == entry
        ));
        assert!(matches!(
            state.shortcut_effect(Shortcut::CopyUsername, root),
            Some(ShortcutEffect::Copy { entry: e, password: false }) if e == entry
        ));

        // Pendant l'édition : aucun raccourci.
        state.editor = Some(EntryEditor::new_entry(root));
        assert!(state.shortcut_effect(Shortcut::Save, root).is_none());
    }

    #[test]
    fn help_lists_every_shortcut() {
        let keys: Vec<&str> = SHORTCUTS.iter().map(|(k, _)| *k).collect();
        for k in ["Ctrl+S", "Ctrl+L", "Ctrl+F", "Ctrl+N", "Ctrl+C", "Ctrl+B", "F1"] {
            assert!(keys.contains(&k), "{k} absent de l'aide");
        }
    }

    #[test]
    fn shortcuts_are_disabled_while_editing_or_in_a_dialog() {
        let mut state = VaultViewState::default();
        assert!(state.shortcuts_enabled());

        state.editor = Some(EntryEditor::new_entry(GroupId::new()));
        assert!(!state.shortcuts_enabled());
        state.editor = None;

        state.open_dialog(Dialog::EmptyRecycleBin);
        assert!(!state.shortcuts_enabled());
    }

    #[test]
    fn selection_of_vanished_group_or_entry_is_forgotten() {
        let mut state = VaultViewState::default();
        let (root, sub, e) = (GroupId::new(), GroupId::new(), EntryId::new());
        state.select_group(sub);
        state.select_entry(e);

        // Tout existe encore : rien ne change.
        state.forget_missing(|_| true, |_| true);
        assert_eq!((state.current_group(root), state.selected_entry()), (sub, Some(e)));

        // Le sous-groupe a disparu (ex. corbeille vidée) : retour à la racine.
        state.forget_missing(|g| g != sub, |_| true);
        assert_eq!(state.current_group(root), root);
        assert_eq!(state.selected_entry(), None);

        // Seule l'entrée a disparu : le groupe reste sélectionné.
        state.select_group(sub);
        state.select_entry(e);
        state.forget_missing(|_| true, |id| id != e);
        assert_eq!((state.current_group(root), state.selected_entry()), (sub, None));
    }

    #[test]
    fn deleting_the_displayed_group_goes_back_to_root() {
        let mut state = VaultViewState::default();
        let (root, g) = (GroupId::new(), GroupId::new());
        state.select_group(g);
        state.select_entry(EntryId::new());

        state.group_deleted(g);
        assert_eq!(state.current_group(root), root);
        assert_eq!(state.selected_entry(), None);
    }
}
