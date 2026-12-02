//! Vue principale d'une base ouverte (lecture seule pour l'instant) :
//!
//! ```text
//! | Enregistrer | Verrouiller |                     <- barre du haut
//! | Groupes (arbre) | Entrées du groupe | Détail |
//! ```
//!
//! La sélection (groupe, entrée) est mémorisée par identifiant dans
//! `VaultViewState` ; sa logique est testée en bas du fichier.

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use eframe::egui;
use zeroize::Zeroizing;

use crate::vault::{EntryDetails, EntryId, EntrySummary, GroupId, GroupNode, Vault};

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
    /// Éditeur ouvert sur l'entrée sélectionnée (étape 5).
    pub editor: Option<super::entry_editor::EntryEditor>,
}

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
}

/// Identifiant du champ de recherche (pour lui donner le focus avec Ctrl+F).
fn search_field_id() -> egui::Id {
    egui::Id::new("champ_recherche")
}

pub enum VaultAction {
    Save,
    Lock,
    CopyToClipboard(Zeroizing<String>),
}

/// Texte affiché à la place d'un mot de passe masqué. Longueur fixe :
/// on ne révèle pas la longueur du vrai mot de passe.
pub const MASK: &str = "••••••••";

pub fn show(ui: &mut egui::Ui, state: &mut VaultViewState, vault: &Vault) -> Option<VaultAction> {
    let mut action = None;

    egui::Panel::top("barre").show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Enregistrer").clicked() {
                action = Some(VaultAction::Save);
            }
            if ui.button("Verrouiller").clicked() {
                action = Some(VaultAction::Lock);
            }
            ui.separator();
            ui.weak(vault.path().display().to_string());
        });
    });

    egui::Panel::left("groupes")
        .resizable(true)
        .default_size(220.0)
        .show(ui, |ui| {
            ui.heading("Groupes");
            egui::ScrollArea::vertical().show(ui, |ui| {
                group_tree(ui, &vault.group_tree(), state, vault.root_id());
            });
        });

    egui::Panel::right("detail")
        .resizable(true)
        .default_size(340.0)
        .show(ui, |ui| {
            ui.heading("Détail");
            ui.add_space(4.0);
            match state.selected_entry.and_then(|id| vault.entry_details(id)) {
                Some(details) => {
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
        search_bar(ui, state);
        ui.add_space(6.0);

        if state.is_searching() {
            let results = vault.search(&state.search);
            ui.heading(format!("Résultats ({})", results.len()));
            let rows = results.iter().map(|r| (&r.entry, Some(r.group_name.as_str())));
            entry_table(ui, rows, true, state, "Aucune entrée ne correspond à la recherche.");
        } else {
            ui.heading("Entrées");
            let entries = vault.entries_in(state.current_group(vault.root_id()));
            let rows = entries.iter().map(|e| (e, None));
            entry_table(ui, rows, false, state, "Ce groupe ne contient aucune entrée.");
        }
    });

    action
}

/// Champ de recherche. Ctrl+F y place le curseur, Échap l'efface.
fn search_bar(ui: &mut egui::Ui, state: &mut VaultViewState) {
    let id = search_field_id();
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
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

/// Arbre des groupes, dessiné récursivement. Les groupes ayant des
/// sous-groupes sont repliables (ouverts par défaut).
fn group_tree(ui: &mut egui::Ui, node: &GroupNode, state: &mut VaultViewState, root: GroupId) {
    let selected = state.current_group(root) == node.id;
    let name = if node.name.is_empty() { "(racine)" } else { node.name.as_str() };
    let label = format!("{name} ({})", node.entry_count);

    if node.children.is_empty() {
        ui.horizontal(|ui| {
            // Décalage pour s'aligner avec les groupes qui ont une flèche.
            ui.add_space(ui.spacing().indent);
            if ui.selectable_label(selected, label).clicked() {
                state.select_group(node.id);
            }
        });
    } else {
        let id = ui.make_persistent_id(node.id);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
            .show_header(ui, |ui| {
                if ui.selectable_label(selected, label).clicked() {
                    state.select_group(node.id);
                }
            })
            .body(|ui| {
                for child in &node.children {
                    group_tree(ui, child, state, root);
                }
            });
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
}
