//! État global de l'application et aiguillage entre les écrans.
//!
//! Principe : les modules `ui::*` dessinent et renvoient des *actions* ;
//! c'est ici, et seulement ici, que ces actions modifient l'état
//! (ouvrir la base, sauvegarder, copier…). L'UI ne touche jamais au disque.

use eframe::egui;

use crate::ui::{self, unlock::UnlockAction, vault_view::VaultAction};
use crate::vault::Vault;

/// Écran affiché.
pub enum Screen {
    /// Aucune base ouverte : choix du fichier + mot de passe maître.
    Locked(ui::unlock::UnlockForm),
    /// Base déverrouillée : arborescence, liste des entrées, édition.
    Unlocked(ui::vault_view::VaultViewState),
}

pub struct GestMdpApp {
    screen: Screen,
    /// Base actuellement ouverte (None tant que verrouillé).
    vault: Option<Vault>,
    /// Dernier message d'erreur/info à afficher en bas de fenêtre.
    status: Option<String>,
}

impl Default for GestMdpApp {
    fn default() -> Self {
        Self {
            screen: Screen::Locked(Default::default()),
            vault: None,
            status: None,
        }
    }
}

impl GestMdpApp {
    fn handle_unlock(&mut self, action: UnlockAction) {
        let result = match action {
            UnlockAction::Open { path, password } => Vault::open(&path, &password),
            UnlockAction::Create { path, password } => Vault::create(&path, &password),
        };
        match result {
            Ok(vault) => {
                self.vault = Some(vault);
                self.screen = Screen::Unlocked(Default::default());
                self.status = None;
            }
            Err(e) => self.status = Some(format!("Erreur : {e:#}")),
        }
    }

    fn handle_vault(&mut self, action: VaultAction) {
        match action {
            VaultAction::Save => {
                if let Some(vault) = &mut self.vault {
                    self.status = Some(match vault.save() {
                        Ok(()) => "Base enregistrée.".to_owned(),
                        Err(e) => format!("Erreur : {e:#}"),
                    });
                }
            }
            VaultAction::Lock => {
                // Le `Drop` de Vault efface le mot de passe maître.
                self.vault = None;
                self.screen = Screen::Locked(Default::default());
                self.status = None;
            }
            VaultAction::CopyToClipboard(secret) => {
                self.status = Some(match crate::clipboard::copy(&secret) {
                    Ok(()) => "Copié dans le presse-papiers.".to_owned(),
                    Err(e) => format!("Erreur : {e:#}"),
                });
            }
        }
    }
}

impl eframe::App for GestMdpApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            match &mut self.screen {
                Screen::Locked(form) => {
                    if let Some(action) = ui::unlock::show(ui, form) {
                        self.handle_unlock(action);
                    }
                }
                Screen::Unlocked(state) => {
                    if let Some(vault) = &mut self.vault {
                        if let Some(action) = ui::vault_view::show(ui, state, vault) {
                            self.handle_vault(action);
                        }
                    }
                }
            }

            if let Some(status) = &self.status {
                ui.separator();
                ui.label(status);
            }
        });
    }
}
