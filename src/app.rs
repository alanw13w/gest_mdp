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

/// Exécute l'action de l'écran de déverrouillage. Le message d'erreur
/// renvoyé est destiné à être affiché sous le formulaire.
fn unlock(action: UnlockAction) -> Result<Vault, String> {
    match action {
        UnlockAction::Open { path, password } => {
            Vault::open(&path, &password).map_err(|e| format!("Impossible d'ouvrir la base : {e}."))
        }
        UnlockAction::Create { path, password } => {
            Vault::create(&path, &password).map_err(|e| format!("Impossible de créer la base : {e}."))
        }
    }
}

pub const APP_NAME: &str = "Gest MDP";

/// « Perso.kdbx - Gest MDP »
fn window_title(vault: &Vault) -> String {
    match vault.path().file_name() {
        Some(name) => format!("{} - {APP_NAME}", name.to_string_lossy()),
        None => APP_NAME.to_owned(),
    }
}

impl GestMdpApp {
    fn handle_vault(&mut self, ctx: &egui::Context, action: VaultAction) {
        match action {
            VaultAction::Save => {
                if let Some(vault) = &mut self.vault {
                    self.status = Some(match vault.save() {
                        Ok(()) => "Base enregistrée.".to_owned(),
                        Err(e) => format!("Erreur : {e}."),
                    });
                }
            }
            VaultAction::Lock => {
                // Détruire le Vault efface la clé (mot de passe maître) de la mémoire.
                self.vault = None;
                self.screen = Screen::Locked(Default::default());
                self.status = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(APP_NAME.to_owned()));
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
        let ctx = ui.ctx().clone();

        egui::CentralPanel::default().show(ui, |ui| {
            // Écran à afficher à la prochaine image, si on doit en changer.
            // On ne peut pas remplacer `self.screen` pendant le `match`, car
            // `form` / `state` l'empruntent encore.
            let mut next_screen = None;
            let mut vault_action = None;

            match &mut self.screen {
                Screen::Locked(form) => {
                    if let Some(action) = ui::unlock::show(ui, form) {
                        match unlock(action) {
                            Ok(vault) => {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title(&vault)));
                                self.vault = Some(vault);
                                self.status = None;
                                next_screen = Some(Screen::Unlocked(Default::default()));
                            }
                            Err(message) => form.fail(message),
                        }
                    }
                }
                Screen::Unlocked(state) => {
                    if let Some(vault) = &mut self.vault {
                        vault_action = ui::vault_view::show(ui, state, vault);
                    }
                }
            }

            if let Some(screen) = next_screen {
                self.screen = screen;
            }
            if let Some(action) = vault_action {
                self.handle_vault(&ctx, action);
            }

            if let Some(status) = &self.status {
                ui.separator();
                ui.label(status);
            }
        });
    }
}
