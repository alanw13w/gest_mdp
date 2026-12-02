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
    /// Filtre de recherche sur les titres (étape 4).
    pub search: String,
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
        ui.heading("Entrées");
        let entries = vault.entries_in(state.current_group(vault.root_id()));
        entry_list(ui, &entries, state);
    });

    action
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

/// Liste des entrées du groupe : titre + utilisateur, un clic sélectionne.
fn entry_list(ui: &mut egui::Ui, entries: &[EntrySummary], state: &mut VaultViewState) {
    if entries.is_empty() {
        ui.weak("Ce groupe ne contient aucune entrée.");
        return;
    }
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("entrees")
            .num_columns(2)
            .striped(true)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.strong("Titre");
                ui.strong("Utilisateur");
                ui.end_row();

                for entry in entries {
                    let selected = state.selected_entry == Some(entry.id);
                    let title = if entry.title.is_empty() { "(sans titre)" } else { entry.title.as_str() };
                    if ui.selectable_label(selected, title).clicked() {
                        state.select_entry(entry.id);
                    }
                    ui.label(&entry.username);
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
}
