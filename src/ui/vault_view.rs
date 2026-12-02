//! Vue principale d'une base ouverte : groupes à gauche, entrées au centre,
//! éditeur de l'entrée sélectionnée à droite.

use eframe::egui;
use zeroize::Zeroizing;

use crate::vault::Vault;

#[derive(Default)]
pub struct VaultViewState {
    /// Filtre de recherche sur les titres.
    pub search: String,
    /// Éditeur ouvert sur l'entrée sélectionnée, s'il y en a une.
    pub editor: Option<super::entry_editor::EntryEditor>,
}

pub enum VaultAction {
    Save,
    Lock,
    CopyToClipboard(Zeroizing<String>),
}

pub fn show(ui: &mut egui::Ui, state: &mut VaultViewState, vault: &mut Vault) -> Option<VaultAction> {
    let mut action = None;

    ui.horizontal(|ui| {
        ui.label(vault.path().display().to_string());
        if ui.button("Enregistrer").clicked() {
            action = Some(VaultAction::Save);
        }
        if ui.button("Verrouiller").clicked() {
            action = Some(VaultAction::Lock);
        }
    });
    ui.separator();
    ui.label("Arborescence et liste des entrées — à implémenter.");
    let _ = state;

    action
}
