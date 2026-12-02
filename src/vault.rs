//! Couche « données » : tout ce qui touche au fichier .kdbx passe par ici.
//!
//! On enveloppe `keepass::Database` pour que le reste de l'application
//! n'ait pas à connaître l'API de la bibliothèque.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read};
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use keepass::config::{DatabaseVersion, KdfConfig};
use keepass::db::{DatabaseOpenError, GroupRef, fields};
use keepass::{Database, DatabaseKey};
use zeroize::Zeroizing;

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

// ---------------------------------------------------------------------------
// Lecture : vues simplifiées de la base, prêtes à afficher.
//
// L'interface ne manipule que ces structures (et les identifiants), jamais
// directement les types de la bibliothèque.
// ---------------------------------------------------------------------------

/// Identifiants stables (UUID) des groupes et entrées. L'interface mémorise
/// la sélection avec eux plutôt qu'avec des références, qui seraient
/// invalidées à chaque modification de la base.
pub use keepass::db::{EntryId, GroupId};

/// Un groupe et ses sous-groupes, dans l'ordre du fichier.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupNode {
    pub id: GroupId,
    pub name: String,
    /// Nombre d'entrées directement dans ce groupe (hors sous-groupes).
    pub entry_count: usize,
    pub children: Vec<GroupNode>,
}

/// Ce qu'on affiche d'une entrée dans la liste.
#[derive(Debug, Clone, PartialEq)]
pub struct EntrySummary {
    pub id: EntryId,
    pub title: String,
    pub username: String,
}

/// Tout ce qu'on affiche d'une entrée sélectionnée.
/// Pas de `Debug` : il révélerait le mot de passe.
pub struct EntryDetails {
    pub title: String,
    pub username: String,
    pub password: Zeroizing<String>,
    pub url: String,
    pub notes: String,
    /// Date de dernière modification, en UTC (format KeePass).
    pub modified: Option<NaiveDateTime>,
}

impl Vault {
    pub fn root_id(&self) -> GroupId {
        self.db.root().id()
    }

    /// Arborescence complète des groupes à partir de la racine.
    pub fn group_tree(&self) -> GroupNode {
        fn build(group: GroupRef<'_>) -> GroupNode {
            GroupNode {
                id: group.id(),
                name: group.name.clone(),
                entry_count: group.entry_ids().count(),
                // Appel récursif pour chaque sous-groupe.
                children: group.groups().map(build).collect(),
            }
        }
        build(self.db.root())
    }

    /// Entrées directement contenues dans `group`, triées par titre
    /// (sans tenir compte de la casse). Vide si le groupe n'existe pas.
    pub fn entries_in(&self, group: GroupId) -> Vec<EntrySummary> {
        let Some(group) = self.db.group(group) else {
            return Vec::new();
        };
        let mut entries: Vec<EntrySummary> = group
            .entries()
            .map(|e| EntrySummary {
                id: e.id(),
                title: e.get_title().unwrap_or_default().to_owned(),
                username: e.get_username().unwrap_or_default().to_owned(),
            })
            .collect();
        entries.sort_by_key(|e| e.title.to_lowercase());
        entries
    }

    /// Détail d'une entrée, ou `None` si elle n'existe pas (ou plus).
    pub fn entry_details(&self, id: EntryId) -> Option<EntryDetails> {
        let e = self.db.entry(id)?;
        let text = |field: &str| e.get(field).unwrap_or_default().to_owned();
        Some(EntryDetails {
            title: text(fields::TITLE),
            username: text(fields::USERNAME),
            password: Zeroizing::new(text(fields::PASSWORD)),
            url: text(fields::URL),
            notes: text(fields::NOTES),
            modified: e.times.last_modification,
        })
    }

    /// Recherche dans TOUS les groupes. Chaque mot de `query` doit
    /// apparaître (sans tenir compte de la casse) dans le titre,
    /// l'utilisateur ou l'URL. Comme KeePass, on ignore la corbeille et les
    /// groupes marqués « exclus de la recherche ». Résultats triés par titre.
    pub fn search(&self, query: &str) -> Vec<SearchResult> {
        let words = search_words(query);
        if words.is_empty() {
            return Vec::new();
        }
        let excluded = self.groups_excluded_from_search();

        let mut results: Vec<SearchResult> = self
            .db
            .iter_all_entries()
            .filter(|e| !excluded.contains(&e.parent().id()))
            .filter(|e| {
                let fields = [e.get_title(), e.get_username(), e.get_url()];
                matches_all_words(&words, fields.into_iter().flatten())
            })
            .map(|e| SearchResult {
                group_name: e.parent().name.clone(),
                entry: EntrySummary {
                    id: e.id(),
                    title: e.get_title().unwrap_or_default().to_owned(),
                    username: e.get_username().unwrap_or_default().to_owned(),
                },
            })
            .collect();
        results.sort_by_key(|r| r.entry.title.to_lowercase());
        results
    }

    /// Corbeille + groupes « enable_searching = false », avec tous leurs
    /// sous-groupes.
    fn groups_excluded_from_search(&self) -> HashSet<GroupId> {
        let bin = self.db.meta.recyclebin_uuid;
        let mut pending: Vec<GroupId> = self
            .db
            .iter_all_groups()
            .filter(|g| Some(g.id().uuid()) == bin || g.enable_searching == Some(false))
            .map(|g| g.id())
            .collect();

        let mut excluded = HashSet::new();
        while let Some(id) = pending.pop() {
            if excluded.insert(id)
                && let Some(group) = self.db.group(id)
            {
                pending.extend(group.group_ids());
            }
        }
        excluded
    }
}

/// Une entrée trouvée par la recherche, avec le nom de son groupe.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchResult {
    pub entry: EntrySummary,
    pub group_name: String,
}

/// Découpe la recherche en mots, en minuscules. « Mail  Alice » -> [mail, alice]
fn search_words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// Vrai si CHAQUE mot apparaît dans au moins un des champs.
fn matches_all_words<'a>(words: &[String], fields: impl Iterator<Item = &'a str>) -> bool {
    let haystack: Vec<String> = fields.map(str::to_lowercase).collect();
    words.iter().all(|w| haystack.iter().any(|f| f.contains(w.as_str())))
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

    /// Base d'exemple :
    ///   racine
    ///   ├── Internet        (entrées « mail » et « Banque », ajoutées dans cet ordre)
    ///   │   └── Réseaux     (entrée « Forum »)
    ///   └── Vide
    /// Renvoie aussi l'id du groupe Internet et celui de l'entrée « mail ».
    fn sample(dir: &Path) -> (Vault, GroupId, EntryId) {
        let mut vault = create_fast(&dir.join("exemple.kdbx"));
        let mut root = vault.db_mut().root_mut();

        let mut internet = root.add_group();
        internet.name = "Internet".into();
        let internet_id = internet.id();

        let mail_id = internet
            .add_entry()
            .edit(|e| {
                e.set_unprotected(fields::TITLE, "mail");
                e.set_unprotected(fields::USERNAME, "alice@exemple.ch");
                e.set_protected(fields::PASSWORD, "m0t-de-passe");
                e.set_unprotected(fields::URL, "https://mail.exemple.ch");
                e.set_unprotected(fields::NOTES, "ligne 1\nligne 2");
            })
            .id();
        internet.add_entry().set_unprotected(fields::TITLE, "Banque");

        let mut reseaux = internet.add_group();
        reseaux.name = "Réseaux".into();
        reseaux.add_entry().set_unprotected(fields::TITLE, "Forum");

        root.add_group().name = "Vide".into();

        (vault, internet_id, mail_id)
    }

    #[test]
    fn group_tree_reflects_structure_in_file_order() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, internet_id, _) = sample(dir.path());

        let tree = vault.group_tree();
        assert_eq!(tree.id, vault.root_id());
        assert_eq!(tree.entry_count, 0);

        let names: Vec<&str> = tree.children.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Internet", "Vide"]);

        let internet = &tree.children[0];
        assert_eq!(internet.id, internet_id);
        assert_eq!(internet.entry_count, 2);
        assert_eq!(internet.children.len(), 1);
        assert_eq!(internet.children[0].name, "Réseaux");
        assert_eq!(internet.children[0].entry_count, 1);
        assert!(tree.children[1].children.is_empty());
    }

    #[test]
    fn entries_are_sorted_by_title_ignoring_case() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, internet_id, mail_id) = sample(dir.path());

        let entries = vault.entries_in(internet_id);
        let titles: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
        // Seulement les entrées du groupe lui-même, pas « Forum » (sous-groupe).
        assert_eq!(titles, ["Banque", "mail"]);
        assert_eq!(entries[1].id, mail_id);
        assert_eq!(entries[1].username, "alice@exemple.ch");
        assert_eq!(entries[0].username, "", "champ absent -> chaîne vide");
    }

    #[test]
    fn unknown_ids_give_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, _, _) = sample(dir.path());
        assert!(vault.entries_in(GroupId::new()).is_empty());
        assert!(vault.entry_details(EntryId::new()).is_none());
    }

    #[test]
    fn entry_details_expose_all_displayed_fields() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, _, mail_id) = sample(dir.path());

        let d = vault.entry_details(mail_id).unwrap();
        assert_eq!(d.title, "mail");
        assert_eq!(d.username, "alice@exemple.ch");
        assert_eq!(d.password.as_str(), "m0t-de-passe");
        assert_eq!(d.url, "https://mail.exemple.ch");
        assert_eq!(d.notes, "ligne 1\nligne 2");
        assert!(d.modified.is_some());
    }

    fn titles(results: &[SearchResult]) -> Vec<&str> {
        results.iter().map(|r| r.entry.title.as_str()).collect()
    }

    #[test]
    fn search_words_are_lowercased_and_split() {
        assert_eq!(search_words("  Mail  ALICE "), ["mail", "alice"]);
        assert!(search_words("   ").is_empty());
    }

    #[test]
    fn every_word_must_match_some_field() {
        let words = search_words("ali mail");
        assert!(matches_all_words(&words, ["mail", "alice@x.ch"].into_iter()));
        assert!(!matches_all_words(&words, ["mail", "bob"].into_iter()));
        // Insensible à la casse, y compris les lettres accentuées.
        assert!(matches_all_words(&search_words("ÉCOLE"), ["école"].into_iter()));
    }

    #[test]
    fn search_looks_in_all_groups_and_reports_group_name() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, _, _) = sample(dir.path());

        // « FOR » trouve Forum, rangé dans le sous-groupe Réseaux.
        let results = vault.search("FOR");
        assert_eq!(titles(&results), ["Forum"]);
        assert_eq!(results[0].group_name, "Réseaux");

        // Utilisateur et URL sont aussi cherchés.
        assert_eq!(titles(&vault.search("alice")), ["mail"]);
        assert_eq!(titles(&vault.search("mail.exemple")), ["mail"]);
    }

    #[test]
    fn empty_search_or_no_match_gives_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, _, _) = sample(dir.path());
        assert!(vault.search("").is_empty());
        assert!(vault.search("   ").is_empty());
        assert!(vault.search("introuvable").is_empty());
    }

    #[test]
    fn search_results_are_sorted_by_title() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, _, _) = sample(dir.path());
        // « a » apparaît dans mail, Banque (titre) ; Forum n'en a pas.
        assert_eq!(titles(&vault.search("a")), ["Banque", "mail"]);
    }

    #[test]
    fn recycle_bin_and_excluded_groups_are_not_searched() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, _) = sample(dir.path());

        let mut root = vault.db_mut().root_mut();
        let mut bin = root.add_group();
        bin.name = "Corbeille".into();
        let bin_uuid = bin.id().uuid();
        // Sous-groupe de la corbeille : exclu lui aussi.
        bin.add_group().add_entry().set_unprotected(fields::TITLE, "mail supprimé");

        let mut hidden = root.add_group();
        hidden.enable_searching = Some(false);
        hidden.add_entry().set_unprotected(fields::TITLE, "mail caché");

        vault.db_mut().meta.recyclebin_uuid = Some(bin_uuid);

        assert_eq!(titles(&vault.search("mail")), ["mail"]);
    }

    #[test]
    fn keepassxc_database_tree_and_entry() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc.kdbx");
        let vault = Vault::open(&path, "test").unwrap();

        let tree = vault.group_tree();
        let internet = tree.children.iter().find(|g| g.name == "Internet").unwrap();
        let entries = vault.entries_in(internet.id);
        assert_eq!(entries.len(), 1);

        let d = vault.entry_details(entries[0].id).unwrap();
        assert_eq!(d.title, "Exemple");
        assert_eq!(d.username, "bob");
        assert_eq!(d.password.as_str(), "mdp-exemple");
        assert_eq!(d.url, "https://exemple.ch");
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
