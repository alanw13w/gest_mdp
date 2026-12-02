//! Liste des bases récemment ouvertes.
//!
//! Logique pure (aucune dépendance à egui ni au disque) : l'application la
//! sauvegarde entre deux lancements grâce à la persistance d'eframe.
//! On n'y stocke QUE des chemins de fichiers, jamais de mot de passe.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Nombre maximal de bases retenues.
pub const MAX_RECENT: usize = 5;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentFiles {
    /// La plus récente en premier.
    paths: Vec<PathBuf>,
}

impl RecentFiles {
    /// Place `path` en tête de liste (en retirant un éventuel doublon) et
    /// oublie les plus anciennes au-delà de `MAX_RECENT`.
    pub fn push(&mut self, path: &Path) {
        self.remove(path);
        self.paths.insert(0, path.to_owned());
        self.paths.truncate(MAX_RECENT);
    }

    /// Retire `path` de la liste (sans effet s'il n'y est pas).
    pub fn remove(&mut self, path: &Path) {
        self.paths.retain(|p| !same_path(p, path));
    }

    /// Base utilisée en dernier, s'il y en a une.
    pub fn most_recent(&self) -> Option<&Path> {
        self.paths.first().map(PathBuf::as_path)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Path> {
        self.paths.iter().map(PathBuf::as_path)
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}

/// Deux chemins désignent-ils le même fichier ?
///
/// Sous Windows, les chemins ne tiennent pas compte de la casse et acceptent
/// `/` comme `\` : `C:\Bases\Perso.kdbx` == `c:/bases/perso.KDBX`.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        normalize_windows(a) == normalize_windows(b)
    } else {
        a == b
    }
}

fn normalize_windows(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> RecentFiles {
        let mut r = RecentFiles::default();
        // On pousse dans l'ordre inverse pour que `items[0]` soit en tête.
        for p in items.iter().rev() {
            r.push(Path::new(p));
        }
        r
    }

    fn names(r: &RecentFiles) -> Vec<String> {
        r.iter().map(|p| p.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn empty_by_default() {
        let r = RecentFiles::default();
        assert!(r.is_empty());
        assert_eq!(r.most_recent(), None);
    }

    #[test]
    fn push_puts_newest_first() {
        let mut r = RecentFiles::default();
        r.push(Path::new("a.kdbx"));
        r.push(Path::new("b.kdbx"));
        assert_eq!(names(&r), ["b.kdbx", "a.kdbx"]);
        assert_eq!(r.most_recent(), Some(Path::new("b.kdbx")));
    }

    #[test]
    fn reopening_moves_to_front_without_duplicate() {
        let mut r = list(&["a.kdbx", "b.kdbx", "c.kdbx"]);
        r.push(Path::new("c.kdbx"));
        assert_eq!(names(&r), ["c.kdbx", "a.kdbx", "b.kdbx"]);
    }

    #[test]
    fn keeps_at_most_max_recent() {
        let mut r = RecentFiles::default();
        for i in 0..MAX_RECENT + 3 {
            r.push(Path::new(&format!("{i}.kdbx")));
        }
        assert_eq!(r.iter().count(), MAX_RECENT);
        // Les plus anciennes (0, 1, 2) ont été oubliées.
        assert_eq!(r.most_recent(), Some(Path::new("7.kdbx")));
        assert!(!names(&r).contains(&"0.kdbx".to_owned()));
    }

    #[test]
    fn remove_forgets_a_file() {
        let mut r = list(&["a.kdbx", "b.kdbx"]);
        r.remove(Path::new("a.kdbx"));
        assert_eq!(names(&r), ["b.kdbx"]);
        r.remove(Path::new("absent.kdbx")); // sans effet
        assert_eq!(names(&r), ["b.kdbx"]);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_ignore_case_and_slash_direction() {
        let mut r = list(&[r"C:\Bases\Perso.kdbx"]);
        r.push(Path::new("c:/bases/perso.KDBX"));
        assert_eq!(r.iter().count(), 1);
        // On garde l'écriture la plus récente.
        assert_eq!(r.most_recent(), Some(Path::new("c:/bases/perso.KDBX")));
    }

    /// La liste doit survivre à un aller-retour par le format de sauvegarde
    /// d'eframe (RON).
    #[test]
    fn survives_serialization_round_trip() {
        let r = list(&[r"C:\Bases\Perso.kdbx", "b.kdbx"]);
        let text = ron::to_string(&r).unwrap();
        let back: RecentFiles = ron::from_str(&text).unwrap();
        assert_eq!(back, r);
    }
}
