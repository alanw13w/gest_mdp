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
use keepass::db::{DatabaseOpenError, GroupRef, Times, Value, fields};
use keepass::{CURRENT_TARGET_DATABASE_VERSION, Database, DatabaseKey};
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

    #[error("base au format {0} : elle doit d'abord être convertie en KDBX 4")]
    NeedsConversion(String),

    #[error("la base est déjà au format KDBX 4")]
    NotOldFormat,

    #[error("la base convertie relue ne correspond pas à la base ouverte : le fichier n'a pas été modifié")]
    ConversionCheck,

    #[error("fichier illisible ou corrompu ({0})")]
    Corrupted(String),

    #[error("échec du chiffrement de la base ({0})")]
    Encrypt(String),

    #[error("erreur d'accès au fichier : {0}")]
    Io(#[from] io::Error),

    #[error("élément introuvable (il a peut-être été supprimé)")]
    Missing,

    #[error("le groupe racine ne peut pas être supprimé")]
    RootGroup,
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
    /// Vrai si la base en mémoire contient des modifications pas encore
    /// enregistrées sur disque. Levé par chaque modification réussie,
    /// baissé par `save()`.
    dirty: bool,
    /// La copie `.bak` de cette séance est-elle faite ? Une séance = cette
    /// instance, de l'ouverture (ou du déverrouillage) au verrouillage : la
    /// `.bak` garde la base telle qu'elle était à l'ouverture.
    session_backup_done: bool,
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

        Ok(Self { path: path.to_owned(), key, db, dirty: false, session_backup_done: false })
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
            dirty: false,
            session_backup_done: false,
        };
        vault.save()?;
        Ok(vault)
    }

    /// Chiffre et réécrit la base sur disque, sans jamais laisser le fichier
    /// d'origine dans un état intermédiaire :
    ///   1. à la première écriture de la séance seulement, copie de l'ancien
    ///      fichier en `<fichier>.bak` (voir `backup_once`)
    ///   2. écriture complète dans `<fichier>.tmp`
    ///   3. renommage `.tmp` -> fichier final
    ///
    /// Si le programme plante en 1 ou 2, l'original est intact.
    pub fn save(&mut self) -> Result<(), VaultError> {
        if let Some(format) = self.old_format() {
            return Err(VaultError::NeedsConversion(format));
        }
        // La bibliothèque n'écrit que la dernière version mineure (KDBX 4.1).
        // KeePassXC crée souvent des bases KDBX 4.0 : on les met à niveau,
        // ce que KeePass et KeePassXC lisent sans problème.
        self.db.upgrade().map_err(|e| VaultError::Encrypt(e.to_string()))?;

        self.backup_once()?;
        self.replace_file(&self.db, false)?;
        self.dirty = false;
        Ok(())
    }

    /// Format ancien (« KDBX 3.1 ») si la base ne peut pas être enregistrée
    /// telle quelle et doit d'abord être convertie en KDBX 4.
    pub fn old_format(&self) -> Option<String> {
        match self.db.config.version {
            DatabaseVersion::KDB4(_) => None,
            DatabaseVersion::KDB3(minor) => Some(format!("KDBX 3.{minor}")),
            ref other => Some(other.to_string()),
        }
    }

    /// Convertit une base KDBX 3 en KDBX 4 et l'enregistre (avec les
    /// modifications en cours). La bibliothèque ne sait écrire que du KDBX 4 ;
    /// les réglages de chiffrement (AES-KDF, Salsa20…) restent valides en
    /// KDBX 4 et sont gardés tels quels.
    ///
    /// Garde-fous, dans l'ordre :
    ///   1. le fichier d'origine est copié à côté (« base (KDBX 3).kdbx »),
    ///      sans jamais écraser une copie existante, et la copie est vérifiée ;
    ///   2. la base convertie est écrite dans `.tmp`, puis RELUE avec le mot
    ///      de passe et comparée à la base en mémoire : au moindre écart,
    ///      on s'arrête et le fichier d'origine n'a pas été touché ;
    ///   3. seulement alors, `.tmp` remplace le fichier.
    ///
    /// Renvoie le chemin de la copie de l'original.
    pub fn convert_to_kdbx4(&mut self) -> Result<PathBuf, VaultError> {
        if !matches!(self.db.config.version, DatabaseVersion::KDB3(_)) {
            return Err(VaultError::NotOldFormat);
        }

        let backup = self.conversion_backup_path();
        fs::copy(&self.path, &backup)?;
        if fs::read(&backup)? != fs::read(&self.path)? {
            let _ = fs::remove_file(&backup);
            return Err(VaultError::Io(io::Error::other("la copie de l'original est incomplète")));
        }

        let mut converted = self.db.clone();
        converted.config.version = CURRENT_TARGET_DATABASE_VERSION;
        if let Err(e) = self.backup_once().and_then(|()| self.replace_file(&converted, true)) {
            // L'original n'a pas été touché : sa copie ne sert à rien, et la
            // garder en ajouterait une nouvelle à chaque essai.
            let _ = fs::remove_file(&backup);
            return Err(e);
        }

        self.db = converted;
        self.dirty = false;
        Ok(backup)
    }

    /// Chemin où `convert_to_kdbx4` copiera l'original (pour l'annoncer).
    pub fn conversion_backup_path(&self) -> PathBuf {
        free_backup_path(&self.path)
    }

    /// Copie le fichier actuel en `.bak`, une seule fois par séance : les
    /// enregistrements suivants (un par modification) n'y touchent plus, et
    /// la `.bak` reste la base telle qu'elle était à l'ouverture. Si la copie
    /// échoue, elle sera retentée au prochain enregistrement.
    fn backup_once(&mut self) -> Result<(), VaultError> {
        if self.path.exists() && !self.session_backup_done {
            fs::copy(&self.path, with_suffix(&self.path, ".bak"))?;
            self.session_backup_done = true;
        }
        Ok(())
    }

    /// Écrit `db` à la place du fichier, sans jamais laisser le fichier
    /// d'origine dans un état intermédiaire : `.tmp` puis renommage (la
    /// `.bak` est faite avant, par `backup_once`). Avec `check`, le fichier
    /// écrit est relu et comparé à `db` avant de remplacer l'original.
    fn replace_file(&self, db: &Database, check: bool) -> Result<(), VaultError> {
        let tmp = with_suffix(&self.path, ".tmp");

        let mut written = self.write_to(db, &tmp);
        if check && written.is_ok() {
            written = self.check_written(&tmp, db);
        }
        if let Err(e) = written {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Relit le fichier `path` avec la clé de la base et vérifie qu'il redonne
    /// exactement `expected` : groupes, entrées, mots de passe, historique,
    /// pièces jointes, métadonnées et réglages.
    fn check_written(&self, path: &Path, expected: &Database) -> Result<(), VaultError> {
        let data = fs::read(path)?;
        let reread = Database::parse(&data, self.key.clone()).map_err(|_| VaultError::ConversionCheck)?;
        if &reread == expected { Ok(()) } else { Err(VaultError::ConversionCheck) }
    }

    /// Des modifications attendent-elles d'être enregistrées ?
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn write_to(&self, db: &Database, target: &Path) -> Result<(), VaultError> {
        let mut writer = BufWriter::new(File::create(target)?);
        db.save(&mut writer, self.key.clone())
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

    /// Accès direct en écriture, réservé aux tests (l'application passe par
    /// les méthodes ci-dessous). Par prudence, la base est alors « modifiée ».
    #[cfg(test)]
    pub fn db_mut(&mut self) -> &mut Database {
        self.dirty = true;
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

/// Une ancienne version d'une entrée (historique KeePass).
/// Pas de `Debug` : il révélerait le mot de passe.
pub struct HistoryVersion {
    pub fields: EntryFields,
    /// Date à laquelle cette version a été enregistrée, en UTC.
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

    /// Anciennes versions d'une entrée, de la plus récente à la plus
    /// ancienne. Vide si l'entrée n'existe pas ou n'a pas d'historique.
    ///
    /// Triées par date : on ne se fie pas à l'ordre de la liste. Les
    /// fichiers KeePass la rangent de la plus ancienne à la plus récente,
    /// mais la bibliothèque insère en tête la version qu'elle archive.
    /// À date égale (deux modifications dans la même seconde), le tri
    /// stable garde l'ordre de la bibliothèque : la plus récente en tête.
    pub fn entry_history(&self, id: EntryId) -> Vec<HistoryVersion> {
        let Some(entry) = self.db.entry(id) else {
            return Vec::new();
        };
        let count = entry.history.as_ref().map_or(0, |h| h.get_entries().len());
        let mut versions: Vec<HistoryVersion> = (0..count)
            .filter_map(|i| entry.historical(i))
            .map(|v| {
                let text = |field: &str| v.get(field).unwrap_or_default().to_owned();
                HistoryVersion {
                    fields: EntryFields {
                        title: text(fields::TITLE),
                        username: text(fields::USERNAME),
                        password: Zeroizing::new(text(fields::PASSWORD)),
                        url: text(fields::URL),
                        notes: text(fields::NOTES),
                    },
                    modified: v.times.last_modification,
                }
            })
            .collect();
        // `Reverse` : du plus récent au plus ancien ; `None` (date absente) à la fin.
        versions.sort_by_key(|v| std::cmp::Reverse(v.modified));
        versions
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

// ---------------------------------------------------------------------------
// Écriture : ajout, modification, suppression (via la corbeille).
//
// Règle d'or : on MODIFIE les objets existants, on ne les recrée jamais.
// Ainsi tout ce que Gest MDP n'affiche pas (champs personnalisés, pièces
// jointes, historique, icônes, données de plugins…) est conservé.
// ---------------------------------------------------------------------------

/// Les champs d'une entrée que l'utilisateur peut modifier.
/// Pas de `Debug` : il révélerait le mot de passe.
#[derive(Clone, Default, PartialEq)]
pub struct EntryFields {
    pub title: String,
    pub username: String,
    pub password: Zeroizing<String>,
    pub url: String,
    pub notes: String,
}

impl EntryFields {
    /// (nom du champ KeePass, valeur) pour chacun des champs standards.
    fn pairs(&self) -> [(&'static str, &str); 5] {
        [
            (fields::TITLE, &self.title),
            (fields::USERNAME, &self.username),
            (fields::PASSWORD, &self.password),
            (fields::URL, &self.url),
            (fields::NOTES, &self.notes),
        ]
    }
}

impl EntryFields {
    /// Noms (en français) des champs qui diffèrent entre `self` et `other`,
    /// dans l'ordre de l'affichage. Vide si tout est identique.
    pub fn differences(&self, other: &EntryFields) -> Vec<&'static str> {
        let names = ["titre", "utilisateur", "mot de passe", "site", "notes"];
        names
            .into_iter()
            .zip(self.pairs().into_iter().zip(other.pairs()))
            .filter(|(_, ((_, a), (_, b)))| a != b)
            .map(|(name, _)| name)
            .collect()
    }
}

impl From<&EntryDetails> for EntryFields {
    fn from(d: &EntryDetails) -> Self {
        Self {
            title: d.title.clone(),
            username: d.username.clone(),
            password: d.password.clone(),
            url: d.url.clone(),
            notes: d.notes.clone(),
        }
    }
}

/// Ce qu'a réellement fait une suppression (pour informer l'utilisateur).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deletion {
    MovedToRecycleBin,
    Permanent,
}

/// Nom de la corbeille quand on doit la créer.
pub const RECYCLE_BIN_NAME: &str = "Corbeille";
/// Icône « corbeille » parmi les icônes intégrées de KeePass.
const RECYCLE_BIN_ICON: usize = 43;

/// Valeur d'un champ, protégée en mémoire si elle l'était déjà ; pour un
/// nouveau champ, seul le mot de passe est protégé (défaut de KeePass).
fn field_value(existing: Option<&Value<String>>, key: &str, text: &str) -> Value<String> {
    let protect = existing.map_or(key == fields::PASSWORD, Value::is_protected);
    if protect { Value::protected(text) } else { Value::unprotected(text) }
}

impl Vault {
    /// Ajoute une entrée dans `group` et renvoie son identifiant.
    pub fn add_entry(&mut self, group: GroupId, f: &EntryFields) -> Result<EntryId, VaultError> {
        let mut group = self.db.group_mut(group).ok_or(VaultError::Missing)?;
        let mut entry = group.add_entry();
        for (key, text) in f.pairs() {
            let value = field_value(None, key, text);
            entry.set(key, value);
        }
        let id = entry.id();
        self.dirty = true;
        Ok(id)
    }

    /// Met à jour les champs standards d'une entrée existante. L'ancienne
    /// version est d'abord copiée dans l'historique (comme KeePass) et la
    /// date de modification est mise à jour. Si rien n'a changé, la base
    /// n'est pas touchée. Renvoie `true` si quelque chose a changé.
    pub fn update_entry(&mut self, id: EntryId, f: &EntryFields) -> Result<bool, VaultError> {
        let current = self.entry_details(id).ok_or(VaultError::Missing)?;
        if EntryFields::from(&current) == *f {
            return Ok(false);
        }

        let mut entry = self.db.entry_mut(id).ok_or(VaultError::Missing)?;
        // Protection actuelle de chaque champ, lue AVANT de suivre les changements.
        let values: Vec<(&str, Value<String>)> = f
            .pairs()
            .into_iter()
            .map(|(key, text)| (key, field_value(entry.fields.get(key), key, text)))
            .collect();

        entry.edit_tracking(|e| {
            for (key, value) in values {
                e.set(key, value);
            }
        });
        self.dirty = true;
        Ok(true)
    }

    /// Supprime une entrée : elle va dans la corbeille, ou est effacée
    /// définitivement si elle y est déjà (ou si la corbeille est désactivée).
    pub fn delete_entry(&mut self, id: EntryId) -> Result<Deletion, VaultError> {
        let parent = self.db.entry(id).ok_or(VaultError::Missing)?.parent().id();

        let deletion = match self.recycle_bin_for_deletion(parent) {
            Some(bin) => {
                let mut entry = self.db.entry_mut(id).ok_or(VaultError::Missing)?;
                entry.move_to(bin).map_err(|_| VaultError::Missing)?;
                entry.times.location_changed = Some(Times::now());
                Deletion::MovedToRecycleBin
            }
            None => {
                let mut entry = self.db.entry_mut(id).ok_or(VaultError::Missing)?;
                entry.track_changes().remove();
                Deletion::Permanent
            }
        };
        self.dirty = true;
        Ok(deletion)
    }

    /// Crée un sous-groupe de `parent` et renvoie son identifiant.
    pub fn add_group(&mut self, parent: GroupId, name: &str) -> Result<GroupId, VaultError> {
        let mut parent = self.db.group_mut(parent).ok_or(VaultError::Missing)?;
        let mut group = parent.add_group();
        group.name = name.to_owned();
        let id = group.id();
        self.dirty = true;
        Ok(id)
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) -> Result<(), VaultError> {
        let mut group = self.db.group_mut(id).ok_or(VaultError::Missing)?;
        if group.name != name {
            group.name = name.to_owned();
            group.times.last_modification = Some(Times::now());
            self.dirty = true;
        }
        Ok(())
    }

    /// Supprimer le groupe `id` l'effacera-t-il définitivement ? Oui s'il est
    /// déjà dans la corbeille, si la corbeille est désactivée, ou s'il
    /// CONTIENT la corbeille (ou l'est) : on ne peut pas déplacer un groupe
    /// dans l'un de ses propres sous-groupes.
    pub fn group_deletion_is_permanent(&self, id: GroupId) -> bool {
        self.deletes_permanently(id) || self.recycle_bin().is_some_and(|bin| self.is_inside(bin, id))
    }

    /// Supprime un groupe avec son contenu : il va dans la corbeille, ou est
    /// effacé définitivement (voir `group_deletion_is_permanent`). La racine
    /// ne peut pas être supprimée.
    pub fn delete_group(&mut self, id: GroupId) -> Result<Deletion, VaultError> {
        if id == self.root_id() {
            return Err(VaultError::RootGroup);
        }
        let group = self.db.group(id).ok_or(VaultError::Missing)?;
        let parent = group.parent().map(|p| p.id()).ok_or(VaultError::Missing)?;

        // On calcule tout ce qu'il faut savoir AVANT d'emprunter le groupe en
        // écriture : pendant cet emprunt, `self` n'est plus lisible.
        let bin = if self.group_deletion_is_permanent(id) { None } else { self.recycle_bin_for_deletion(parent) };

        let mut group = self.db.group_mut(id).ok_or(VaultError::Missing)?;
        let deletion = match bin {
            Some(bin) => {
                group.move_to(bin).map_err(|_| VaultError::Missing)?;
                group.times.location_changed = Some(Times::now());
                Deletion::MovedToRecycleBin
            }
            None => {
                group.track_changes().remove().map_err(|_| VaultError::RootGroup)?;
                Deletion::Permanent
            }
        };

        // Si la corbeille vient d'être effacée (elle-même ou un groupe qui la
        // contenait), la base ne doit plus y faire référence.
        if self.db.meta.recyclebin_uuid.is_some() && self.recycle_bin().is_none() {
            self.db.meta.recyclebin_uuid = None;
            self.db.meta.recyclebin_changed = Some(Times::now());
        }
        self.dirty = true;
        Ok(deletion)
    }

    /// Efface définitivement tout le contenu de la corbeille (qui reste).
    /// Renvoie le nombre d'éléments (entrées + groupes) effacés.
    pub fn empty_recycle_bin(&mut self) -> usize {
        let Some(bin) = self.recycle_bin().and_then(|id| self.db.group(id)) else {
            return 0;
        };
        let entries: Vec<EntryId> = bin.entry_ids().collect();
        let groups: Vec<GroupId> = bin.group_ids().collect();
        let count = entries.len() + groups.len();

        for id in entries {
            if let Some(mut e) = self.db.entry_mut(id) {
                e.track_changes().remove();
            }
        }
        for id in groups {
            if let Some(mut g) = self.db.group_mut(id) {
                let _ = g.track_changes().remove();
            }
        }
        if count > 0 {
            self.dirty = true;
        }
        count
    }

    /// Identifiant de la corbeille, si la base en a une.
    pub fn recycle_bin(&self) -> Option<GroupId> {
        let uuid = self.db.meta.recyclebin_uuid?;
        self.db.iter_all_groups().map(|g| g.id()).find(|id| id.uuid() == uuid)
    }

    /// Nom d'un groupe.
    pub fn group_name(&self, id: GroupId) -> Option<String> {
        self.db.group(id).map(|g| g.name.clone())
    }

    /// Groupe qui contient l'entrée `id`.
    pub fn entry_group(&self, id: EntryId) -> Option<GroupId> {
        self.db.entry(id).map(|e| e.parent().id())
    }

    /// Supprimer un élément situé dans `location` l'effacera-t-il
    /// définitivement (au lieu de le mettre à la corbeille) ?
    pub fn deletes_permanently(&self, location: GroupId) -> bool {
        self.db.meta.recyclebin_enabled == Some(false) || self.is_in_recycle_bin(location)
    }

    /// Vrai si `group` est la corbeille ou se trouve dedans.
    pub fn is_in_recycle_bin(&self, group: GroupId) -> bool {
        self.recycle_bin().is_some_and(|bin| self.is_inside(group, bin))
    }

    /// Vrai si `group` est `ancestor` ou l'un de ses descendants (on remonte
    /// les parents de `group`).
    fn is_inside(&self, group: GroupId, ancestor: GroupId) -> bool {
        let mut current = Some(group);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.db.group(id).and_then(|g| g.parent().map(|p| p.id()));
        }
        false
    }

    /// Corbeille où déplacer un élément situé dans `location`, en la créant
    /// si besoin. `None` = effacer définitivement (corbeille désactivée, ou
    /// élément déjà dans la corbeille).
    fn recycle_bin_for_deletion(&mut self, location: GroupId) -> Option<GroupId> {
        if self.deletes_permanently(location) {
            return None;
        }
        if let Some(bin) = self.recycle_bin() {
            return Some(bin);
        }

        let mut root = self.db.root_mut();
        let mut bin = root.add_group();
        bin.name = RECYCLE_BIN_NAME.to_owned();
        bin.set_icon_builtin(RECYCLE_BIN_ICON);
        bin.enable_searching = Some(false);
        bin.enable_autotype = Some(false);
        let id = bin.id();

        self.db.meta.recyclebin_enabled = Some(true);
        self.db.meta.recyclebin_uuid = Some(id.uuid());
        self.db.meta.recyclebin_changed = Some(Times::now());
        Some(id)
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

/// Chemin libre pour la copie d'une base avant conversion :
/// `base.kdbx` -> `base (KDBX 3).kdbx`, ou `base (KDBX 3) 2.kdbx` si le
/// premier existe déjà, etc. Extension .kdbx : la copie s'ouvre telle quelle
/// dans KeePass ou Gest MDP.
fn free_backup_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    (1..)
        .map(|n| {
            let number = if n == 1 { String::new() } else { format!(" {n}") };
            path.with_file_name(format!("{stem} (KDBX 3){number}.kdbx"))
        })
        .find(|candidate| !candidate.exists())
        .expect("un nom libre finit par être trouvé")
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
    fn group_name_and_entry_group() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, internet_id, mail_id) = sample(dir.path());
        assert_eq!(vault.entry_group(mail_id), Some(internet_id));
        assert_eq!(vault.group_name(internet_id).as_deref(), Some("Internet"));
        assert_eq!(vault.group_name(GroupId::new()), None);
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

    fn fields(title: &str, username: &str, password: &str) -> EntryFields {
        EntryFields {
            title: title.into(),
            username: username.into(),
            password: Zeroizing::new(password.into()),
            url: String::new(),
            notes: String::new(),
        }
    }

    fn history_len(vault: &Vault, id: EntryId) -> usize {
        let e = vault.db().entry(id).unwrap();
        e.history.as_ref().map_or(0, |h| h.get_entries().len())
    }

    #[test]
    fn add_entry_appears_in_its_group() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, internet_id, _) = sample(dir.path());

        let id = vault.add_entry(internet_id, &fields("Wifi", "admin", "routeur")).unwrap();
        assert!(vault.entries_in(internet_id).iter().any(|e| e.id == id));

        let d = vault.entry_details(id).unwrap();
        assert_eq!((d.title.as_str(), d.username.as_str()), ("Wifi", "admin"));
        assert_eq!(d.password.as_str(), "routeur");
        let entry = vault.db().entry(id).unwrap();
        assert!(entry.fields[fields::PASSWORD].is_protected());
        assert!(!entry.fields[fields::TITLE].is_protected());
    }

    #[test]
    fn add_entry_in_unknown_group_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, _) = sample(dir.path());
        let err = vault.add_entry(GroupId::new(), &fields("x", "", "")).err().unwrap();
        assert!(matches!(err, VaultError::Missing));
    }

    #[test]
    fn update_entry_keeps_previous_version_in_history() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, mail_id) = sample(dir.path());
        let before = vault.entry_details(mail_id).unwrap().modified;
        assert_eq!(history_len(&vault, mail_id), 0);

        let mut new = EntryFields::from(&vault.entry_details(mail_id).unwrap());
        new.password = Zeroizing::new("nouveau".into());
        assert!(vault.update_entry(mail_id, &new).unwrap());

        let d = vault.entry_details(mail_id).unwrap();
        assert_eq!(d.password.as_str(), "nouveau");
        assert_eq!(d.notes, "ligne 1\nligne 2", "les autres champs ne bougent pas");
        assert!(d.modified >= before);

        assert_eq!(history_len(&vault, mail_id), 1);
        let entry = vault.db().entry(mail_id).unwrap();
        let old = &entry.history.as_ref().unwrap().get_entries()[0];
        assert_eq!(old.get_password(), Some("m0t-de-passe"));
        assert!(entry.fields[fields::PASSWORD].is_protected());
    }

    fn passwords(history: &[HistoryVersion]) -> Vec<&str> {
        history.iter().map(|v| v.fields.password.as_str()).collect()
    }

    #[test]
    fn history_lists_previous_versions_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, mail_id) = sample(dir.path());
        assert!(vault.entry_history(mail_id).is_empty());

        for password in ["deuxième", "troisième"] {
            let mut f = EntryFields::from(&vault.entry_details(mail_id).unwrap());
            f.password = Zeroizing::new(password.into());
            vault.update_entry(mail_id, &f).unwrap();
        }

        let history = vault.entry_history(mail_id);
        assert_eq!(passwords(&history), ["deuxième", "m0t-de-passe"]);
        let oldest = &history[1].fields;
        assert_eq!(oldest.title, "mail");
        assert_eq!(oldest.username, "alice@exemple.ch");
        assert_eq!(oldest.url, "https://mail.exemple.ch");
        assert_eq!(oldest.notes, "ligne 1
ligne 2");
    }

    #[test]
    fn history_is_sorted_by_date_whatever_the_stored_order() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc4.kdbx");
        let mut vault = Vault::open(&path, "test").unwrap();
        let id = vault.search("Exemple")[0].entry.id;
        let stored = |vault: &Vault| -> Vec<String> {
            let entry = vault.db().entry(id).unwrap();
            entry.history.as_ref().unwrap().get_entries().iter().map(|e| e.get_password().unwrap().to_owned()).collect()
        };

        // Le fichier de KeePassXC range de la plus ancienne à la plus récente…
        assert_eq!(stored(&vault), ["ancien-mdp", "mdp-exemple"]);
        assert_eq!(passwords(&vault.entry_history(id)), ["mdp-exemple", "ancien-mdp"]);

        // … mais la bibliothèque archive la version actuelle EN TÊTE.
        let mut f = EntryFields::from(&vault.entry_details(id).unwrap());
        f.password = Zeroizing::new("tout-neuf".into());
        vault.update_entry(id, &f).unwrap();
        assert_eq!(stored(&vault), ["mdp-exemple", "ancien-mdp", "mdp-exemple"]);

        // Triées par date : la version qu'on vient d'archiver est la première.
        let history = vault.entry_history(id);
        assert_eq!(passwords(&history), ["mdp-exemple", "mdp-exemple", "ancien-mdp"]);
        assert!(history.windows(2).all(|w| w[0].modified >= w[1].modified));
        assert!(history[0].modified > history[1].modified, "c'est bien la nouvelle en tête");
    }

    #[test]
    fn differences_name_the_changed_fields_in_display_order() {
        let a = fields("Banque", "bob", "1234");
        assert!(a.differences(&a.clone()).is_empty());

        let mut b = a.clone();
        b.notes = "nouvelle note".into();
        b.password = Zeroizing::new("5678".into());
        assert_eq!(a.differences(&b), ["mot de passe", "notes"]);
        assert_eq!(b.differences(&a), ["mot de passe", "notes"], "symétrique");

        let mut c = a.clone();
        c.title = "Banque ".into(); // un espace suffit
        c.url = "https://banque.ch".into();
        c.username = "alice".into();
        assert_eq!(a.differences(&c), ["titre", "utilisateur", "site"]);
    }

    #[test]
    fn unknown_entry_has_no_history() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, _, _) = sample(dir.path());
        assert!(vault.entry_history(EntryId::new()).is_empty());
    }

    #[test]
    fn update_entry_without_change_does_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, mail_id) = sample(dir.path());
        let same = EntryFields::from(&vault.entry_details(mail_id).unwrap());
        assert!(!vault.update_entry(mail_id, &same).unwrap());
        assert_eq!(history_len(&vault, mail_id), 0);
    }

    #[test]
    fn deleted_entry_goes_to_recycle_bin_then_is_erased() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, mail_id) = sample(dir.path());
        assert!(vault.recycle_bin().is_none());

        // 1re suppression : corbeille créée, entrée déplacée dedans.
        assert_eq!(vault.delete_entry(mail_id).unwrap(), Deletion::MovedToRecycleBin);
        let bin = vault.recycle_bin().expect("corbeille créée");
        assert_eq!(vault.db().group(bin).unwrap().name, RECYCLE_BIN_NAME);
        assert!(vault.entries_in(bin).iter().any(|e| e.id == mail_id));
        assert!(vault.search("mail").is_empty(), "la corbeille n'est pas cherchée");

        // 2e suppression (depuis la corbeille) : effacement définitif.
        assert_eq!(vault.entry_group(mail_id), Some(bin));
        assert!(vault.deletes_permanently(bin));
        assert_eq!(vault.delete_entry(mail_id).unwrap(), Deletion::Permanent);
        assert!(vault.entry_details(mail_id).is_none());
        assert!(vault.db().deleted_objects.contains_key(&mail_id.uuid()));
    }

    #[test]
    fn recycle_bin_is_reused_and_survives_save() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, internet_id, mail_id) = sample(dir.path());
        vault.delete_entry(mail_id).unwrap();
        let bin = vault.recycle_bin().unwrap();

        let other = vault.entries_in(internet_id)[0].id;
        vault.delete_entry(other).unwrap();
        assert_eq!(vault.recycle_bin(), Some(bin), "une seule corbeille");
        assert_eq!(vault.entries_in(bin).len(), 2);

        vault.save().unwrap();
        let reopened = Vault::open(vault.path(), PASSWORD).unwrap();
        assert_eq!(reopened.recycle_bin(), Some(bin));
    }

    #[test]
    fn disabled_recycle_bin_means_permanent_deletion() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, mail_id) = sample(dir.path());
        vault.db_mut().meta.recyclebin_enabled = Some(false);

        assert_eq!(vault.delete_entry(mail_id).unwrap(), Deletion::Permanent);
        assert!(vault.recycle_bin().is_none());
        assert!(vault.entry_details(mail_id).is_none());
    }

    #[test]
    fn groups_can_be_added_renamed_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, internet_id, mail_id) = sample(dir.path());

        let banque = vault.add_group(vault.root_id(), "Banques").unwrap();
        vault.rename_group(banque, "Banque").unwrap();
        assert_eq!(vault.db().group(banque).unwrap().name, "Banque");

        // Supprimer « Internet » le déplace dans la corbeille AVEC son contenu.
        assert_eq!(vault.delete_group(internet_id).unwrap(), Deletion::MovedToRecycleBin);
        assert!(vault.is_in_recycle_bin(internet_id));
        assert!(vault.entry_details(mail_id).is_some(), "le contenu est conservé");

        // Le supprimer à nouveau (il est dans la corbeille) l'efface.
        assert_eq!(vault.delete_group(internet_id).unwrap(), Deletion::Permanent);
        assert!(vault.db().group(internet_id).is_none());
        assert!(vault.entry_details(mail_id).is_none());
    }

    /// Base où la corbeille a été rangée dans un groupe « Archives »
    /// (possible dans KeePass). Renvoie (vault, archives, corbeille).
    fn bin_inside_group(dir: &Path) -> (Vault, GroupId, GroupId) {
        let (mut vault, _, mail_id) = sample(dir);
        vault.delete_entry(mail_id).unwrap(); // crée la corbeille
        let bin = vault.recycle_bin().unwrap();
        let archives = vault.add_group(vault.root_id(), "Archives").unwrap();
        vault.db_mut().group_mut(bin).unwrap().move_to(archives).unwrap();
        (vault, archives, bin)
    }

    #[test]
    fn group_containing_the_recycle_bin_is_deleted_permanently() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, archives, bin) = bin_inside_group(dir.path());
        assert!(vault.group_deletion_is_permanent(archives));

        // Avant : déplacer Archives dans sa propre sous-corbeille échouait
        // et l'erreur devenait « élément introuvable ».
        assert_eq!(vault.delete_group(archives).unwrap(), Deletion::Permanent);
        assert!(vault.db().group(archives).is_none());
        assert!(vault.db().group(bin).is_none());
        assert!(vault.recycle_bin().is_none());
        assert_eq!(vault.db().meta.recyclebin_uuid, None, "plus de référence à la corbeille effacée");
    }

    #[test]
    fn erasing_the_bin_with_recycling_disabled_clears_its_reference() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, archives, _) = bin_inside_group(dir.path());
        vault.db_mut().meta.recyclebin_enabled = Some(false);

        assert_eq!(vault.delete_group(archives).unwrap(), Deletion::Permanent);
        assert_eq!(vault.db().meta.recyclebin_uuid, None);
    }

    #[test]
    fn freshly_opened_or_created_vault_is_clean() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("propre.kdbx");
        assert!(!create_fast(&path).is_dirty());
        assert!(!Vault::open(&path, PASSWORD).unwrap().is_dirty());
    }

    #[test]
    fn every_real_change_marks_dirty_and_save_clears_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, internet_id, mail_id) = sample(dir.path());
        vault.save().unwrap();
        assert!(!vault.is_dirty());

        // Chaque opération qui change quelque chose lève l'indicateur…
        let check = |vault: &mut Vault, what: &str, op: &dyn Fn(&mut Vault)| {
            op(vault);
            assert!(vault.is_dirty(), "{what} doit marquer la base comme modifiée");
            vault.save().unwrap();
            assert!(!vault.is_dirty(), "save() doit effacer l'indicateur");
        };
        check(&mut vault, "add_entry", &|v| {
            v.add_entry(internet_id, &fields("Wifi", "", "")).unwrap();
        });
        check(&mut vault, "update_entry", &|v| {
            v.update_entry(mail_id, &fields("mail", "autre", "x")).unwrap();
        });
        check(&mut vault, "add_group", &|v| {
            v.add_group(internet_id, "Perso").unwrap();
        });
        check(&mut vault, "rename_group", &|v| v.rename_group(internet_id, "Web").unwrap());
        check(&mut vault, "delete_entry", &|v| {
            v.delete_entry(mail_id).unwrap();
        });
        check(&mut vault, "empty_recycle_bin", &|v| {
            assert_eq!(v.empty_recycle_bin(), 1);
        });
        let perso = vault.add_group(internet_id, "Temporaire").unwrap();
        vault.save().unwrap();
        check(&mut vault, "delete_group", &|v| {
            v.delete_group(perso).unwrap();
        });
    }

    #[test]
    fn no_op_or_failed_operations_leave_vault_clean() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, internet_id, mail_id) = sample(dir.path());
        vault.save().unwrap();

        let same = EntryFields::from(&vault.entry_details(mail_id).unwrap());
        assert!(!vault.update_entry(mail_id, &same).unwrap());
        vault.rename_group(internet_id, "Internet").unwrap(); // même nom
        assert_eq!(vault.empty_recycle_bin(), 0); // pas de corbeille
        assert!(vault.add_entry(GroupId::new(), &fields("x", "", "")).is_err());
        assert!(vault.delete_group(vault.root_id()).is_err());
        assert!(vault.delete_entry(EntryId::new()).is_err());

        assert!(!vault.is_dirty());
    }

    #[test]
    fn failed_save_keeps_changes_marked_as_unsaved() {
        // KDBX 3 : la bibliothèque ne sait pas l'enregistrer.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kdbx3.kdbx");
        fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc.kdbx"), &path).unwrap();
        let mut vault = Vault::open(&path, "test").unwrap();

        vault.add_group(vault.root_id(), "Nouveau").unwrap();
        assert!(matches!(vault.save(), Err(VaultError::NeedsConversion(_))));
        assert!(vault.is_dirty(), "les modifications ne sont toujours pas sur disque");
    }

    /// Copie la base KeePassXC au format KDBX 3 dans `dir`.
    fn kdbx3_copy(dir: &Path) -> PathBuf {
        let path = dir.join("ancienne.kdbx");
        fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc.kdbx"), &path).unwrap();
        path
    }

    #[test]
    fn kdbx3_is_reported_as_old_format() {
        let dir = tempfile::tempdir().unwrap();
        let old = Vault::open(&kdbx3_copy(dir.path()), "test").unwrap();
        assert_eq!(old.old_format().as_deref(), Some("KDBX 3.1"));

        let new = create_fast(&dir.path().join("neuve.kdbx"));
        assert_eq!(new.old_format(), None);
    }

    /// Le cœur de la conversion : rien ne doit se perdre, ni dans la base
    /// convertie, ni dans la copie de l'original.
    #[test]
    fn converting_kdbx3_loses_nothing_and_keeps_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = kdbx3_copy(dir.path());
        let original_bytes = fs::read(&path).unwrap();
        let mut vault = Vault::open(&path, "test").unwrap();

        // Des modifications pas encore enregistrées, avec ce que Gest MDP
        // n'affiche pas : champ personnalisé protégé et pièce jointe.
        let group = vault.add_group(vault.root_id(), "Ajouté avant conversion").unwrap();
        let id = vault.add_entry(group, &fields("Nouvelle", "carol", "mdp-nouveau")).unwrap();
        {
            let mut entry = vault.db_mut().entry_mut(id).unwrap();
            entry.set_protected("Code PIN", "4321");
            entry.add_attachment("note.txt", Value::protected(b"contenu".to_vec()));
        }
        let mut expected = vault.db().clone();

        let backup = vault.convert_to_kdbx4().unwrap();
        assert!(!vault.is_dirty());
        assert_eq!(vault.old_format(), None);

        // L'original est intact, octet pour octet, et s'ouvre toujours.
        assert_eq!(backup, dir.path().join("ancienne (KDBX 3).kdbx"));
        assert_eq!(fs::read(&backup).unwrap(), original_bytes);
        assert_eq!(Vault::open(&backup, "test").unwrap().old_format().as_deref(), Some("KDBX 3.1"));

        // La base convertie contient exactement la même chose (entrées,
        // mots de passe, historique, pièces jointes…) ; seul le format change.
        let reopened = Vault::open(&path, "test").unwrap();
        assert_eq!(reopened.old_format(), None);
        expected.config.version = reopened.db().config.version.clone();
        assert_eq!(reopened.db(), &expected);

        let d = reopened.search("Exemple")[0].entry.id;
        assert_eq!(reopened.entry_details(d).unwrap().password.as_str(), "mdp-exemple");
        let e = reopened.db().entry(id).unwrap();
        assert_eq!(e.get_password(), Some("mdp-nouveau"));
        assert_eq!(e.get("Code PIN"), Some("4321"));
        assert_eq!(e.attachments().count(), 1);

        // Les enregistrements suivants fonctionnent normalement.
        let mut reopened = reopened;
        reopened.add_group(reopened.root_id(), "Après").unwrap();
        reopened.save().unwrap();
        assert_eq!(fs::read(&backup).unwrap(), original_bytes, "la copie de l'original n'est jamais réécrite");
    }

    #[test]
    fn conversion_never_overwrites_an_earlier_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = kdbx3_copy(dir.path());
        let earlier = dir.path().join("ancienne (KDBX 3).kdbx");
        fs::write(&earlier, b"ancienne copie").unwrap();

        let backup = Vault::open(&path, "test").unwrap().convert_to_kdbx4().unwrap();
        assert_eq!(backup, dir.path().join("ancienne (KDBX 3) 2.kdbx"));
        assert_eq!(fs::read(&earlier).unwrap(), b"ancienne copie");
    }

    #[test]
    fn failed_conversion_leaves_no_backup_and_original_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = kdbx3_copy(dir.path());
        let original_bytes = fs::read(&path).unwrap();
        let mut vault = Vault::open(&path, "test").unwrap();
        vault.add_group(vault.root_id(), "Modifié").unwrap();

        // Un dossier à la place du fichier temporaire : l'écriture échoue.
        fs::create_dir(with_suffix(&path, ".tmp")).unwrap();
        for _ in 0..2 {
            assert!(vault.convert_to_kdbx4().is_err());
        }

        assert!(!dir.path().join("ancienne (KDBX 3).kdbx").exists(), "pas de copie inutile");
        assert!(!dir.path().join("ancienne (KDBX 3) 2.kdbx").exists());
        assert_eq!(fs::read(&path).unwrap(), original_bytes, "original intact");
        assert_eq!(vault.old_format().as_deref(), Some("KDBX 3.1"));
        assert!(vault.is_dirty(), "les modifications attendent toujours");
    }

    #[test]
    fn converting_a_kdbx4_database_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = create_fast(&dir.path().join("neuve.kdbx"));
        assert!(matches!(vault.convert_to_kdbx4(), Err(VaultError::NotOldFormat)));
    }

    /// Le garde-fou de la conversion : un fichier écrit qui ne redonne pas
    /// exactement la base attendue est refusé.
    #[test]
    fn written_file_is_checked_against_expected_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx");
        let (vault, _, _) = sample(dir.path());
        vault.write_to(vault.db(), &path).unwrap();
        assert!(vault.check_written(&path, vault.db()).is_ok());

        let mut different = vault.db().clone();
        different.root_mut().name = "Autre".into();
        assert!(matches!(vault.check_written(&path, &different), Err(VaultError::ConversionCheck)));
    }

    #[test]
    fn root_group_cannot_be_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _, _) = sample(dir.path());
        let root = vault.root_id();
        assert!(matches!(vault.delete_group(root), Err(VaultError::RootGroup)));
    }

    #[test]
    fn emptying_and_deleting_the_recycle_bin() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, internet_id, mail_id) = sample(dir.path());
        assert_eq!(vault.empty_recycle_bin(), 0, "pas de corbeille : rien à faire");

        vault.delete_entry(mail_id).unwrap();
        let vide = vault.add_group(vault.root_id(), "Temporaire").unwrap();
        vault.delete_group(vide).unwrap();
        let bin = vault.recycle_bin().unwrap();

        assert_eq!(vault.empty_recycle_bin(), 2);
        assert!(vault.entries_in(bin).is_empty());
        assert!(vault.entry_details(mail_id).is_none());
        assert!(vault.db().group(vide).is_none());
        assert!(!vault.entries_in(internet_id).is_empty(), "le reste est intact");

        // Supprimer la corbeille elle-même l'efface et la « désinscrit ».
        assert_eq!(vault.delete_group(bin).unwrap(), Deletion::Permanent);
        assert!(vault.recycle_bin().is_none());
    }

    /// Le cœur de l'étape 5 : modifier une entrée d'une base KeePassXC
    /// (KDBX 4) ne doit rien perdre de ce que Gest MDP n'affiche pas.
    #[test]
    fn editing_keepassxc_entry_preserves_unknown_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kpxc4.kdbx");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc4.kdbx");
        fs::copy(fixture, &path).unwrap();

        let mut vault = Vault::open(&path, "test").unwrap();
        let id = vault.search("Exemple")[0].entry.id;
        let history_before = history_len(&vault, id);
        assert!(history_before >= 1, "la base de test contient un historique");

        let mut f = EntryFields::from(&vault.entry_details(id).unwrap());
        f.title = "Exemple modifié".into();
        vault.update_entry(id, &f).unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&path, "test").unwrap();
        let e = reopened.db().entry(id).unwrap();
        assert_eq!(e.get_title(), Some("Exemple modifié"));
        assert_eq!(e.get("Code PIN"), Some("1234"), "champ personnalisé conservé");
        assert!(e.fields["Code PIN"].is_protected());
        assert_eq!(e.attachments().count(), 1, "pièce jointe conservée");
        assert!(e.custom_data.contains_key("gest_mdp_test"), "CustomData conservées");
        assert_eq!(history_len(&reopened, id), history_before + 1);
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

    #[test]
    fn backup_is_made_once_per_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seance.kdbx");
        let mut vault = create_fast(&path);
        let at_opening = fs::read(&path).unwrap();

        vault.add_group(vault.root_id(), "Un").unwrap();
        vault.save().unwrap();
        vault.add_group(vault.root_id(), "Deux").unwrap();
        vault.save().unwrap();
        assert_eq!(fs::read(with_suffix(&path, ".bak")).unwrap(), at_opening, "état à l'ouverture");

        // Nouvelle séance (déverrouillage) : la .bak prend l'état à ce moment.
        let at_reopening = fs::read(&path).unwrap();
        let mut vault = Vault::open(&path, PASSWORD).unwrap();
        vault.add_group(vault.root_id(), "Trois").unwrap();
        vault.save().unwrap();
        assert_eq!(fs::read(with_suffix(&path, ".bak")).unwrap(), at_reopening);
    }

    #[test]
    fn failed_backup_is_retried_on_next_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seance.kdbx");
        let mut vault = create_fast(&path);
        let at_opening = fs::read(&path).unwrap();
        // Un dossier à la place de la .bak : la copie échoue.
        fs::create_dir(with_suffix(&path, ".bak")).unwrap();

        vault.add_group(vault.root_id(), "Un").unwrap();
        assert!(vault.save().is_err());
        assert!(vault.is_dirty());
        assert_eq!(fs::read(&path).unwrap(), at_opening, "original intact");

        fs::remove_dir(with_suffix(&path, ".bak")).unwrap();
        vault.save().unwrap();
        assert_eq!(fs::read(with_suffix(&path, ".bak")).unwrap(), at_opening);
    }

    /// Mesure : durée d'un enregistrement avec les VRAIS réglages Argon2
    /// (l'interface se fige ce temps-là après chaque modification). Lancer avec :
    ///   cargo test --release -- --ignored --nocapture save_duration
    #[test]
    #[ignore]
    fn save_duration_with_real_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&dir.path().join("mesure.kdbx"), "test").unwrap();
        for i in 1..=3 {
            vault.add_group(vault.root_id(), &format!("Groupe {i}")).unwrap();
            let start = std::time::Instant::now();
            vault.save().unwrap();
            println!("enregistrement {i} : {:?}", start.elapsed());
        }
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

    /// Vérification manuelle : modifie une copie de keepassxc4.kdbx
    /// (titre changé, nouvelle entrée, une entrée dans la corbeille) et
    /// l'écrit dans `target/verif_modif.kdbx`, à relire avec KeePassXC.
    ///   cargo test -- --ignored --nocapture modify_keepassxc4
    #[test]
    #[ignore]
    fn modify_keepassxc4_for_manual_check() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let path = root.join("target/verif_modif.kdbx");
        fs::copy(root.join("tests/donnees/keepassxc4.kdbx"), &path).unwrap();

        let mut vault = Vault::open(&path, "test").unwrap();
        let exemple = vault.search("Exemple")[0].clone();
        let mut f = EntryFields::from(&vault.entry_details(exemple.entry.id).unwrap());
        f.title = "Exemple modifié".into();
        f.password = Zeroizing::new("nouveau-mdp".into());
        vault.update_entry(exemple.entry.id, &f).unwrap();

        let internet = vault.group_tree().children[0].id;
        let wifi = vault.add_entry(internet, &fields("Wifi", "admin", "routeur")).unwrap();
        let jetable = vault.add_entry(internet, &fields("Jetable", "", "")).unwrap();
        vault.delete_entry(jetable).unwrap();
        vault.save().unwrap();
        println!("fichier : {} (entrée ajoutée : {:?})", path.display(), wifi.uuid());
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
