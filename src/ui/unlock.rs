//! Écran de déverrouillage : choisir un fichier .kdbx et saisir le mot de passe maître.

use std::path::PathBuf;

use eframe::egui;
use zeroize::Zeroizing;

#[derive(Default)]
pub struct UnlockForm {
    pub path: Option<PathBuf>,
    pub password: Zeroizing<String>,
}

pub enum UnlockAction {
    Open { path: PathBuf, password: Zeroizing<String> },
    Create { path: PathBuf, password: Zeroizing<String> },
}

pub fn show(ui: &mut egui::Ui, form: &mut UnlockForm) -> Option<UnlockAction> {
    ui.heading("Gest MDP");
    ui.label("Écran de déverrouillage — à implémenter.");
    let _ = form;
    None
}
