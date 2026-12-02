//! État global de l'application et aiguillage entre les écrans.
//!
//! Principe : les modules `ui::*` dessinent et renvoient des *actions* ;
//! c'est ici, et seulement ici, que ces actions modifient l'état
//! (ouvrir la base, sauvegarder, copier…). L'UI ne touche jamais au disque.

use std::path::PathBuf;

use eframe::egui;
use zeroize::Zeroizing;

use crate::recent::RecentFiles;
use crate::ui::{self, unlock::UnlockAction, vault_view::VaultAction};
use crate::vault::Vault;

pub const APP_NAME: &str = "Gest MDP";

/// Clé sous laquelle la liste des bases récentes est sauvegardée par eframe
/// (fichier %APPDATA%\Gest MDP\data\app.ron).
const RECENT_KEY: &str = "bases_recentes";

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
    /// Bases ouvertes récemment (chemins uniquement), sauvegardées entre
    /// deux lancements.
    recent: RecentFiles,
    /// Dernier message d'erreur/info à afficher en bas de fenêtre.
    status: Option<String>,
}

impl GestMdpApp {
    /// Appelé une fois au démarrage : relit la liste des bases récentes et
    /// présélectionne la dernière utilisée.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let recent: RecentFiles = cc
            .storage
            .and_then(|storage| eframe::get_value(storage, RECENT_KEY))
            .unwrap_or_default();

        Self {
            screen: Screen::Locked(locked_form(&recent)),
            vault: None,
            recent,
            status: None,
        }
    }
}

/// Formulaire de déverrouillage avec la dernière base utilisée déjà
/// choisie, si son fichier existe encore.
fn locked_form(recent: &RecentFiles) -> ui::unlock::UnlockForm {
    ui::unlock::UnlockForm::preselected(recent.most_recent().filter(|p| p.exists()))
}

/// Ouvre ou crée une base. Le message d'erreur renvoyé est destiné à être
/// affiché sous le formulaire.
fn open_or_create(path: PathBuf, password: Zeroizing<String>, create: bool) -> Result<Vault, String> {
    if create {
        Vault::create(&path, &password).map_err(|e| format!("Impossible de créer la base : {e}."))
    } else {
        Vault::open(&path, &password).map_err(|e| format!("Impossible d'ouvrir la base : {e}."))
    }
}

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
                self.screen = Screen::Locked(locked_form(&self.recent));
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

        // Barre d'état en bas de la fenêtre (les panneaux latéraux doivent
        // être ajoutés avant le panneau central).
        if let Some(status) = &self.status {
            egui::Panel::bottom("statut").show(ui, |ui| {
                ui.label(status);
            });
        }

        // Écran à afficher à la prochaine image, si on doit en changer.
        // On ne peut pas remplacer `self.screen` pendant le `match`, car
        // `form` / `state` l'empruntent encore.
        let mut next_screen = None;
        let mut vault_action = None;

        match &mut self.screen {
            Screen::Locked(form) => {
                let recent = &self.recent;
                let request = egui::CentralPanel::default()
                    .show(ui, |ui| ui::unlock::show(ui, form, recent))
                    .inner;
                let request = match request {
                    Some(UnlockAction::Forget(path)) => {
                        self.recent.remove(&path);
                        None
                    }
                    Some(UnlockAction::Open { path, password }) => Some((path, password, false)),
                    Some(UnlockAction::Create { path, password }) => Some((path, password, true)),
                    None => None,
                };

                // `form` emprunte `self.screen` ; on ne touche donc ici qu'aux
                // AUTRES champs (vault, recent, status) : Rust accepte ces
                // emprunts de champs distincts.
                if let Some((path, password, create)) = request {
                    match open_or_create(path, password, create) {
                        Ok(vault) => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title(&vault)));
                            // Retenue seulement après une ouverture réussie.
                            self.recent.push(vault.path());
                            self.vault = Some(vault);
                            self.status = None;
                            next_screen = Some(Screen::Unlocked(Default::default()));
                        }
                        Err(message) => form.fail(message),
                    }
                }
            }
            Screen::Unlocked(state) => {
                if let Some(vault) = &self.vault {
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
    }

    /// Appelé par eframe à la fermeture (et toutes les 30 s) : on y
    /// sauvegarde la liste des bases récentes. Jamais de mot de passe ici.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, RECENT_KEY, &self.recent);
    }
}
