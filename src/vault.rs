//! Couche « données » : tout ce qui touche au fichier .kdbx passe par ici.
//!
//! On enveloppe `keepass::Database` pour que le reste de l'application
//! n'ait pas à connaître l'API de la bibliothèque.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use zeroize::Zeroizing;

pub struct Vault {
    /// Chemin du fichier .kdbx sur disque.
    path: PathBuf,
    /// Mot de passe maître, effacé de la mémoire à la destruction.
    master_password: Zeroizing<String>,
    /// Base déchiffrée en mémoire.
    db: keepass::Database,
}

impl Vault {
    /// Ouvre et déchiffre une base existante.
    pub fn open(path: &Path, password: &str) -> Result<Self> {
        let _ = (path, password);
        bail!("ouverture pas encore implémentée")
    }

    /// Crée une nouvelle base vide (KDBX4) et l'écrit sur disque.
    pub fn create(path: &Path, password: &str) -> Result<Self> {
        let _ = (path, password);
        bail!("création pas encore implémentée")
    }

    /// Chiffre et réécrit la base sur disque.
    pub fn save(&mut self) -> Result<()> {
        bail!("sauvegarde pas encore implémentée")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Accès en lecture à la base (utilisé par l'UI pour l'affichage).
    pub fn db(&self) -> &keepass::Database {
        &self.db
    }

    /// Accès en écriture (ajout / modification / suppression d'entrées).
    pub fn db_mut(&mut self) -> &mut keepass::Database {
        &mut self.db
    }
}
