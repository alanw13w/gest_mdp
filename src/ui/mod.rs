//! Écrans et composants de l'interface.
//!
//! Chaque module expose une fonction `show(ui, état…) -> Option<Action>` :
//! il dessine, met à jour son état local (champs de saisie, sélection)
//! et renvoie une action quand l'utilisateur demande quelque chose.

pub mod dialogs;
pub mod icons;
pub mod entry_editor;
pub mod theme;
pub mod toast;
pub mod widgets;
pub mod unlock;
pub mod unsaved;
pub mod vault_view;
