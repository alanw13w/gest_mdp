//! Couche « données » : tout ce qui touche au fichier .kdbx passe par ici.
//!
//! On enveloppe `keepass::Database` pour que le reste de l'application
//! n'ait pas à connaître l'API de la bibliothèque.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read};
use std::path::{Path, PathBuf};

use keepass::config::{DatabaseVersion, KdfConfig};
use keepass::db::DatabaseOpenError;
use keepass::{Database, DatabaseKey};

/// Erreurs présentées à l'utilisateur.
#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("mot de passe incorrect")]
    WrongPassword,

    #[error("le mot de passe maître ne peut pas être vide")]
    EmptyPassword,

    #[error("fichier introuvable : {0}")]
    NotFound(PathBuf),

    #[error("ce fichier n'est pas une base KeePass")]
    NotKeepass,

    #[error("version de base KeePass non supportée")]
    UnsupportedVersion,

    #[error("base au format {0} : l'enregistrement n'est possible qu'en KDBX 4")]
    ReadOnlyFormat(String),

    #[error("fichier illisible ou corrompu ({0})")]
    Corrupted(String),

    #[error("échec du chiffrement de la base ({0})")]
    Encrypt(String),

    #[error("erreur d'accès au fichier : {0}")]
    Io(#[from] io::Error),
}

/// Réglages de dérivation de clé (Argon2) pour les nouvelles bases.
///
/// Plus c'est coûteux, plus une attaque par force brute est lente… mais plus
/// l'ouverture l'est aussi. 64 Mio / 10 passes ≈ 0,5 s sur un PC récent, proche
/// des valeurs par défaut de KeePassXC.
const KDF_MEMORY: u64 = 64 * 1024 * 1024;
const KDF_ITERATIONS: u64 = 10;
const KDF_PARALLELISM: u32 = 2;

pub struct Vault {
    /// Chemin du fichier .kdbx sur disque.
    path: PathBuf,
    /// Clé composite (ici : le mot de passe maître). Le type de la
    /// bibliothèque efface son contenu de la mémoire quand il est détruit.
    key: DatabaseKey,
    /// Base déchiffrée en mémoire.
    db: Database,
}

impl Vault {
    /// Ouvre et déchiffre une base existante.
    pub fn open(path: &Path, password: &str) -> Result<Self, VaultError> {
        let mut file = File::open(path).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => VaultError::NotFound(path.to_owned()),
            _ => VaultError::Io(e),
        })?;

        let mut data = Vec::new();
        file.read_to_end(&mut data)?;

        let key = DatabaseKey::new().with_password(password);
        let db = Database::parse(&data, key.clone()).map_err(|e| open_error(e, &data))?;

        Ok(Self { path: path.to_owned(), key, db })
    }

    /// Crée une nouvelle base vide (KDBX 4, Argon2id) et l'écrit sur disque.
    pub fn create(path: &Path, password: &str) -> Result<Self, VaultError> {
        Self::create_with_kdf(path, password, KDF_MEMORY, KDF_ITERATIONS, KDF_PARALLELISM)
    }

    /// Variante de `create` aux réglages Argon2 explicites (les tests
    /// utilisent des valeurs minuscules pour rester rapides).
    fn create_with_kdf(
        path: &Path,
        password: &str,
        memory: u64,
        iterations: u64,
        parallelism: u32,
    ) -> Result<Self, VaultError> {
        if password.is_empty() {
            return Err(VaultError::EmptyPassword);
        }

        let mut db = Database::new();
        // La config par défaut de la bibliothèque est Argon2d avec 1 Gio de
        // mémoire et 50 passes : beaucoup trop lent. On ne garde que la
        // version de l'algorithme et on remplace le reste.
        let version = match &db.config.kdf_config {
            KdfConfig::Argon2 { version, .. } | KdfConfig::Argon2id { version, .. } => *version,
            _ => unreachable!("la config par défaut utilise Argon2"),
        };
        db.config.kdf_config = KdfConfig::Argon2id { iterations, memory, parallelism, version };

        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Base".to_owned());
        db.meta.database_name = Some(name.clone());
        db.root_mut().name = name;

        let mut vault = Self {
            path: path.to_owned(),
            key: DatabaseKey::new().with_password(password),
            db,
        };
        vault.save()?;
        Ok(vault)
    }

    /// Chiffre et réécrit la base sur disque, sans jamais laisser le fichier
    /// d'origine dans un état intermédiaire :
    ///   1. écriture complète dans `<fichier>.tmp`
    ///   2. copie de l'ancien fichier en `<fichier>.bak`
    ///   3. renommage `.tmp` -> fichier final
    /// Si le programme plante en 1 ou 2, l'original est intact.
    pub fn save(&mut self) -> Result<(), VaultError> {
        if !matches!(self.db.config.version, DatabaseVersion::KDB4(_)) {
            return Err(VaultError::ReadOnlyFormat(self.db.config.version.to_string()));
        }

        let tmp = with_suffix(&self.path, ".tmp");
        let bak = with_suffix(&self.path, ".bak");

        if let Err(e) = self.write_to(&tmp) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if self.path.exists() {
            fs::copy(&self.path, &bak)?;
        }
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    fn write_to(&self, target: &Path) -> Result<(), VaultError> {
        let mut writer = BufWriter::new(File::create(target)?);
        self.db
            .save(&mut writer, self.key.clone())
            .map_err(|e| VaultError::Encrypt(e.to_string()))?;
        // Vider le tampon puis forcer l'écriture physique sur le disque.
        let file = writer.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Accès en lecture à la base (utilisé par l'UI pour l'affichage).
    pub fn db(&self) -> &Database {
        &self.db
    }

    /// Accès en écriture (ajout / modification / suppression d'entrées).
    pub fn db_mut(&mut self) -> &mut Database {
        &mut self.db
    }
}

/// Traduit les erreurs de la bibliothèque en erreurs compréhensibles.
/// `data` (le contenu du fichier) sert à connaître la version du format.
fn open_error(e: DatabaseOpenError, data: &[u8]) -> VaultError {
    match e {
        // Avec un simple mot de passe, la seule erreur de clé possible est
        // « clé incorrecte » (la vérification HMAC/hash de l'en-tête échoue).
        DatabaseOpenError::Key(_) => VaultError::WrongPassword,
        // KDBX 3 n'a pas d'empreinte de clé dans l'en-tête : la bibliothèque
        // déchiffre tout le contenu, et avec une mauvaise clé le déchiffrement
        // AES échoue (erreur de padding) avant la vérification de la clé.
        DatabaseOpenError::Cryptography(_) if is_kdbx3(data) => VaultError::WrongPassword,
        DatabaseOpenError::VersionParse(_) => VaultError::NotKeepass,
        DatabaseOpenError::UnsupportedVersion => VaultError::UnsupportedVersion,
        DatabaseOpenError::Io(e) => VaultError::Io(e),
        other => VaultError::Corrupted(other.to_string()),
    }
}

fn is_kdbx3(data: &[u8]) -> bool {
    let mut reader = data;
    matches!(Database::get_version(&mut reader), Ok(DatabaseVersion::KDB3(_)))
}

/// `base.kdbx` + `.tmp` -> `base.kdbx.tmp`
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = OsString::from(path.as_os_str());
    s.push(suffix);
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keepass::db::fields;

    const PASSWORD: &str = "correct horse battery staple";

    /// Création rapide pour les tests : Argon2 avec 1 Mio et 1 passe.
    fn create_fast(path: &Path) -> Vault {
        Vault::create_with_kdf(path, PASSWORD, 1024 * 1024, 1, 1).expect("création")
    }

    #[test]
    fn create_then_reopen_gives_same_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx");

        let mut vault = create_fast(&path);
        let mut root = vault.db_mut().root_mut();
        let mut entry = root.add_entry();
        entry.set_unprotected(fields::TITLE, "Messagerie");
        entry.set_unprotected(fields::USERNAME, "alice");
        entry.set_protected(fields::PASSWORD, "s3cr3t!");
        vault.save().unwrap();

        let reopened = Vault::open(&path, PASSWORD).unwrap();
        assert_eq!(reopened.db(), vault.db());
    }

    #[test]
    fn create_names_root_after_file() {
        let dir = tempfile::tempdir().unwrap();
        let vault = create_fast(&dir.path().join("Perso.kdbx"));
        assert_eq!(vault.db().root().name, "Perso");
        assert_eq!(vault.db().meta.database_name.as_deref(), Some("Perso"));
    }

    #[test]
    fn wrong_password_is_reported_as_such() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx");
        create_fast(&path);

        let err = Vault::open(&path, "mauvais").err().unwrap();
        assert!(matches!(err, VaultError::WrongPassword), "{err:?}");
    }

    #[test]
    fn missing_file_is_reported_as_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let err = Vault::open(&dir.path().join("absent.kdbx"), PASSWORD).err().unwrap();
        assert!(matches!(err, VaultError::NotFound(_)), "{err:?}");
    }

    #[test]
    fn non_keepass_file_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("faux.kdbx");
        fs::write(&path, b"ceci n'est pas une base KeePass").unwrap();

        let err = Vault::open(&path, PASSWORD).err().unwrap();
        assert!(matches!(err, VaultError::NotKeepass), "{err:?}");
    }

    #[test]
    fn empty_password_is_refused_on_create() {
        let dir = tempfile::tempdir().unwrap();
        let err = Vault::create(&dir.path().join("x.kdbx"), "").err().unwrap();
        assert!(matches!(err, VaultError::EmptyPassword));
    }

    #[test]
    fn save_keeps_backup_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx");
        let mut vault = create_fast(&path);
        let before = fs::read(&path).unwrap();

        vault.db_mut().root_mut().add_entry();
        vault.save().unwrap();

        assert_eq!(fs::read(with_suffix(&path, ".bak")).unwrap(), before);
        assert!(!with_suffix(&path, ".tmp").exists());
    }

    /// Vérification manuelle dans l'autre sens : crée `target/verif_keepassxc.kdbx`
    /// avec les VRAIS réglages Argon2, à ouvrir ensuite dans KeePassXC
    /// (mot de passe : `test`). Lancer avec :
    ///   cargo test -- --ignored --nocapture create_for_keepassxc
    #[test]
    #[ignore]
    fn create_for_keepassxc() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/verif_keepassxc.kdbx");
        let _ = fs::remove_file(&path);

        let start = std::time::Instant::now();
        let mut vault = Vault::create(&path, "test").unwrap();
        println!("création (Argon2id réel) : {:?}", start.elapsed());

        let mut root = vault.db_mut().root_mut();
        let mut group = root.add_group();
        group.name = "Banque".into();
        let mut entry = group.add_entry();
        entry.set_unprotected(fields::TITLE, "Ma banque");
        entry.set_unprotected(fields::USERNAME, "alice");
        entry.set_protected(fields::PASSWORD, "mdp-depuis-gest-mdp");
        vault.save().unwrap();

        let start = std::time::Instant::now();
        Vault::open(&path, "test").unwrap();
        println!("ouverture : {:?}", start.elapsed());
        println!("fichier : {}", path.display());
    }

    /// En KDBX 3, aucune empreinte ne permet de vérifier la clé avant de
    /// déchiffrer : un mauvais mot de passe produit une « erreur de padding ».
    /// Il doit quand même être signalé comme mot de passe incorrect.
    #[test]
    fn wrong_password_on_kdbx3_is_reported_as_such() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc.kdbx");
        let err = Vault::open(&path, "faux").err().unwrap();
        assert!(matches!(err, VaultError::WrongPassword), "{err:?}");
    }

    /// Base créée par KeePassXC (voir tests/donnees/LISEZMOI.txt).
    #[test]
    fn opens_database_created_by_keepassxc() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc.kdbx");
        let vault = Vault::open(&path, "test").unwrap();

        let titles: Vec<String> = vault
            .db()
            .iter_all_entries()
            .filter_map(|e| e.get(fields::TITLE).map(str::to_owned))
            .collect();
        assert!(titles.contains(&"Exemple".to_owned()), "entrées trouvées : {titles:?}");
    }
}
