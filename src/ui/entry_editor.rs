//! Formulaire d'édition d'une entrée (titre, utilisateur, mot de passe, URL, notes).

use zeroize::Zeroizing;

/// Copie de travail d'une entrée : on édite ici, puis on réécrit dans la base
/// quand l'utilisateur valide (permet d'annuler sans toucher aux données).
#[derive(Default)]
pub struct EntryEditor {
    pub title: String,
    pub username: String,
    pub password: Zeroizing<String>,
    pub url: String,
    pub notes: String,
    pub show_password: bool,
}
