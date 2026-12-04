//! Icônes de l'interface : des fichiers SVG du jeu Lucide (licence ISC,
//! voir `assets/icones/`), intégrés à l'exe à la compilation.
//!
//! Ce module est le seul à connaître les fichiers : le reste de l'interface
//! parle d'`Icon::Copy`, `Icon::Lock`… Une icône a toujours le même sens
//! partout (voir le plan de la version 1.2.0).

// Provisoire : les écrans utilisent les icônes à partir des tâches 4 à 6
// du plan 1.2.0 ; retiré à la tâche 6.
#![allow(dead_code)]

use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// rechercher
    Search,
    /// enregistrer
    Save,
    /// verrouiller
    Lock,
    /// options
    Settings,
    /// nouvelle entrée, nouveau groupe
    Plus,
    /// menu d'un groupe
    More,
    /// modifier, renommer
    Edit,
    /// supprimer, corbeille
    Trash,
    /// copier
    Copy,
    /// afficher un secret
    Show,
    /// masquer un secret
    Hide,
    /// utilisateur
    User,
    /// mot de passe
    Password,
    /// site
    Url,
    /// notes
    Notes,
    /// date de modification
    Clock,
    /// historique
    History,
    /// restaurer une version
    Restore,
    /// groupe
    Folder,
    /// nouveau sous-groupe
    FolderPlus,
    /// choisir un fichier
    FolderOpen,
    /// fermer, effacer, retirer
    Close,
    /// générer un mot de passe
    Generate,
    /// raccourcis clavier
    Keyboard,
    /// notification : enregistré
    Check,
    /// notification : avertissement
    Warning,
    /// notification : erreur
    Error,
    /// notification : information
    Info,
}

/// Toutes les icônes (pour les tests).
pub const ALL: [Icon; 28] = [
    Icon::Search,
    Icon::Save,
    Icon::Lock,
    Icon::Settings,
    Icon::Plus,
    Icon::More,
    Icon::Edit,
    Icon::Trash,
    Icon::Copy,
    Icon::Show,
    Icon::Hide,
    Icon::User,
    Icon::Password,
    Icon::Url,
    Icon::Notes,
    Icon::Clock,
    Icon::History,
    Icon::Restore,
    Icon::Folder,
    Icon::FolderPlus,
    Icon::FolderOpen,
    Icon::Close,
    Icon::Generate,
    Icon::Keyboard,
    Icon::Check,
    Icon::Warning,
    Icon::Error,
    Icon::Info,
];

impl Icon {
    /// Nom du fichier Lucide, sans `.svg`.
    pub fn file_name(self) -> &'static str {
        match self {
            Icon::Search => "search",
            Icon::Save => "save",
            Icon::Lock => "lock",
            Icon::Settings => "settings",
            Icon::Plus => "plus",
            Icon::More => "ellipsis",
            Icon::Edit => "pencil",
            Icon::Trash => "trash",
            Icon::Copy => "copy",
            Icon::Show => "eye",
            Icon::Hide => "eye-off",
            Icon::User => "user",
            Icon::Password => "key-round",
            Icon::Url => "globe",
            Icon::Notes => "notebook-text",
            Icon::Clock => "clock",
            Icon::History => "rotate-ccw-clock",
            Icon::Restore => "rotate-ccw",
            Icon::Folder => "folder",
            Icon::FolderPlus => "folder-plus",
            Icon::FolderOpen => "folder-open",
            Icon::Close => "x",
            Icon::Generate => "dices",
            Icon::Keyboard => "keyboard",
            Icon::Check => "check",
            Icon::Warning => "triangle-exclamation-point",
            Icon::Error => "circle-x",
            Icon::Info => "info",
        }
    }

    /// Le SVG intégré à l'exe. Un fichier manquant fait échouer la
    /// compilation.
    pub fn source(self) -> egui::ImageSource<'static> {
        match self {
            Icon::Search => egui::include_image!("../../assets/icones/search.svg"),
            Icon::Save => egui::include_image!("../../assets/icones/save.svg"),
            Icon::Lock => egui::include_image!("../../assets/icones/lock.svg"),
            Icon::Settings => egui::include_image!("../../assets/icones/settings.svg"),
            Icon::Plus => egui::include_image!("../../assets/icones/plus.svg"),
            Icon::More => egui::include_image!("../../assets/icones/ellipsis.svg"),
            Icon::Edit => egui::include_image!("../../assets/icones/pencil.svg"),
            Icon::Trash => egui::include_image!("../../assets/icones/trash.svg"),
            Icon::Copy => egui::include_image!("../../assets/icones/copy.svg"),
            Icon::Show => egui::include_image!("../../assets/icones/eye.svg"),
            Icon::Hide => egui::include_image!("../../assets/icones/eye-off.svg"),
            Icon::User => egui::include_image!("../../assets/icones/user.svg"),
            Icon::Password => egui::include_image!("../../assets/icones/key-round.svg"),
            Icon::Url => egui::include_image!("../../assets/icones/globe.svg"),
            Icon::Notes => egui::include_image!("../../assets/icones/notebook-text.svg"),
            Icon::Clock => egui::include_image!("../../assets/icones/clock.svg"),
            Icon::History => egui::include_image!("../../assets/icones/rotate-ccw-clock.svg"),
            Icon::Restore => egui::include_image!("../../assets/icones/rotate-ccw.svg"),
            Icon::Folder => egui::include_image!("../../assets/icones/folder.svg"),
            Icon::FolderPlus => egui::include_image!("../../assets/icones/folder-plus.svg"),
            Icon::FolderOpen => egui::include_image!("../../assets/icones/folder-open.svg"),
            Icon::Close => egui::include_image!("../../assets/icones/x.svg"),
            Icon::Generate => egui::include_image!("../../assets/icones/dices.svg"),
            Icon::Keyboard => egui::include_image!("../../assets/icones/keyboard.svg"),
            Icon::Check => egui::include_image!("../../assets/icones/check.svg"),
            Icon::Warning => {
                egui::include_image!("../../assets/icones/triangle-exclamation-point.svg")
            }
            Icon::Error => egui::include_image!("../../assets/icones/circle-x.svg"),
            Icon::Info => egui::include_image!("../../assets/icones/info.svg"),
        }
    }
}

/// Texte de l'info-bulle d'un bouton-icône : le nom de l'action, suivi de
/// son raccourci clavier quand elle en a un.
pub fn tooltip(label: &str, shortcut: Option<&str>) -> String {
    match shortcut {
        Some(keys) => format!("{label} ({keys})"),
        None => label.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn svg_of(icon: Icon) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/icones")
            .join(format!("{}.svg", icon.file_name()));
        std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path:?} manquant"))
    }

    #[test]
    fn every_icon_has_a_svg_file() {
        for icon in ALL {
            assert!(svg_of(icon).contains("<svg"), "{}", icon.file_name());
        }
    }

    /// `resvg` dessine `currentColor` en noir, et la teinte d'egui multiplie
    /// les couleurs : une icône noire resterait noire (invisible sur le fond
    /// noir). Les fichiers sont donc dessinés en blanc.
    #[test]
    fn svg_files_are_white_and_tintable() {
        for icon in ALL {
            assert!(
                !svg_of(icon).contains("currentColor"),
                "{} contient encore currentColor",
                icon.file_name()
            );
        }
    }

    #[test]
    fn icons_have_distinct_files() {
        let files: std::collections::HashSet<&str> = ALL.iter().map(|i| i.file_name()).collect();
        assert_eq!(files.len(), ALL.len());
    }

    #[test]
    fn tooltip_shows_the_shortcut() {
        assert_eq!(
            tooltip("Verrouiller", Some("Ctrl+L")),
            "Verrouiller (Ctrl+L)"
        );
        assert_eq!(tooltip("Modifier", None), "Modifier");
    }
}
