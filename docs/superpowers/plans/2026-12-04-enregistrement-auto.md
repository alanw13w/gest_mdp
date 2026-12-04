# Enregistrement automatique — plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal :** chaque modification validée de la base est écrite sur disque aussitôt ; la copie `.bak` n'est faite qu'une fois par séance.

**Architecture :** `Vault` retient si la `.bak` de la séance est faite (`replace_file` ne copie qu'une fois). Dans `app.rs`, la branche `edit =>` de `handle_vault` appelle une nouvelle fonction `save_after_edit` juste après `apply_edit`, dans le fil de l'interface. Une base KDBX 3 n'est pas écrite : la question de conversion existante est proposée une fois.

**Tech Stack :** Rust, egui/eframe, bibliothèque `keepass`, tests `cargo test` avec `tempfile`.

**Spec :** `docs/superpowers/specs/2026-12-04-enregistrement-auto-design.md`

## Global Constraints

- Version : `1.1.0` dans `Cargo.toml`.
- Textes de l'interface, commentaires et messages de commit en français, comme le reste du projet.
- Aucune perte de sûreté d'écriture : `.tmp` puis renommage, inchangés.
- Une modification qui ne change rien (« Aucune modification. », version identique) n'écrit rien sur disque.
- Commits sans ligne `Co-Authored-By` (préférence de l'utilisateur).
- Avant chaque commit : `cargo test` vert et `cargo clippy --all-targets` sans avertissement.

## Review Focus

1. Base KDBX 3 refusée à la conversion puis encore modifiée : la question ne doit pas revenir à chaque modification, la base reste marquée modifiée (`●`, `*`), rien n'est écrit. → test `conversion_is_offered_only_once` (Tâche 2).
2. Échec d'écriture (fichier `.tmp` impossible) : la modification reste en mémoire, `is_dirty()` vrai, message d'erreur. → test `save_after_edit_reports_a_failed_write` (Tâche 2).
3. Échec de la copie `.bak` au premier enregistrement : retentée au suivant, jamais marquée faite à tort. → test `failed_backup_is_retried_on_next_save` (Tâche 1).
4. Verrouiller puis déverrouiller = nouvelle séance : nouvelle `.bak` contenant l'état au déverrouillage. → test `backup_is_made_once_per_session` (Tâche 1).
5. Modification sans effet : aucune écriture (le fichier reste identique octet pour octet). → test `save_after_edit_writes_nothing_when_nothing_changed` (Tâche 2).

---

### Tâche 1 : `.bak` une fois par séance (`vault.rs`) + mesure de durée

**Files :**
- Modify : `src/vault.rs` (struct `Vault` l.70-82, `open` l.98, `create_with_kdf` l.136-141, `replace_file` l.225-242, tests)

**Interfaces :**
- Produces : comportement de `Vault::save()` inchangé en signature ; nouveau champ privé `session_backup_done: bool`.

- [ ] **Step 1 : tests qui échouent**, dans le module de tests de `vault.rs` (utiliser `create_fast`, `with_suffix`, `PASSWORD` existants) :

```rust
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
```

Attention : `create_fast` enregistre déjà une fois à la création (sans `.bak`, le fichier n'existait pas). Le premier enregistrement *suivant* doit donc encore faire la `.bak` : le drapeau ne passe à vrai que quand la copie a réellement eu lieu.

- [ ] **Step 2 :** `cargo test backup_` → `backup_is_made_once_per_session` échoue (la `.bak` contient l'état après « Un »).

- [ ] **Step 3 : implémenter.**
  - Champ `session_backup_done: bool` (doc : « La copie `.bak` de cette séance est-elle faite ? Une séance = cette instance, de l'ouverture au verrouillage. »), `false` dans `open` et `create_with_kdf`.
  - Nouvelle méthode `fn backup_once(&mut self) -> Result<(), VaultError>` : si `self.path.exists() && !self.session_backup_done`, copie le fichier en `.bak` puis met le drapeau à vrai (seulement si la copie a réussi).
  - `replace_file` ne copie plus en `.bak` (il garde `&self`). `save` et `convert_to_kdbx4` appellent `self.backup_once()?` juste avant `self.replace_file(…)`. La `.bak` est donc faite avant l'écriture du `.tmp` : si l'écriture échoue ensuite, la `.bak` contient l'original, ce qui reste correct.
  - Mettre à jour la doc de `save` et de `replace_file` (ordre : `.bak` à la première écriture de la séance seulement, puis `.tmp`, puis renommage).

- [ ] **Step 4 :** `cargo test` → tout vert (y compris `save_keeps_backup_and_leaves_no_temp_file` et les tests de conversion).

- [ ] **Step 5 : mesure.** Ajouter à côté de `create_for_keepassxc` un test `#[ignore]` `save_duration_with_real_settings` : `Vault::create` avec les vrais réglages dans un `tempdir`, puis 3 × (`add_group` + `save`) en chronométrant chaque `save` avec `Instant`, `println!` des durées. Lancer `cargo test --release -- --ignored --nocapture save_duration` et noter le résultat (pour le rapport final et `ETAPES_DEVELOPPEMENT.txt`).

- [ ] **Step 6 :** `cargo clippy --all-targets`, puis commit `Copie .bak une seule fois par séance`.

---

### Tâche 2 : enregistrer après chaque modification (`app.rs`, `vault_view.rs`)

**Files :**
- Modify : `src/app.rs` (branche `edit =>` de `handle_vault` l.360-374, nouvelle fonction, tests)
- Modify : `src/ui/vault_view.rs` (`VaultViewState` l.24-49, `ask_conversion` l.195, tests)

**Interfaces :**
- Consumes : `Vault::save() -> Result<(), VaultError>`, `Vault::is_dirty()`, `Vault::old_format()`.
- Produces :
  - `enum SaveOutcome { Unchanged, Saved, NeedsConversion, Failed(String) }` dans `app.rs` (`#[derive(Debug, PartialEq)]`).
  - `fn save_after_edit(vault: &mut Vault) -> SaveOutcome` dans `app.rs` : `Unchanged` si `!is_dirty()`, `NeedsConversion` si `old_format().is_some()` (sans écrire), sinon `save()` → `Saved` / `Failed(e.to_string())`.
  - `pub fn offer_conversion_once(&mut self, vault: &Vault)` sur `VaultViewState` : appelle `ask_conversion` la première fois seulement (nouveau champ `conversion_offered: bool`, `Default` = false ; le `VaultViewState` est recréé à chaque déverrouillage, donc une fois par séance).

- [ ] **Step 1 : tests qui échouent** dans `app.rs` (helpers existants `kdbx4_copy`) :

```rust
#[test]
fn save_after_edit_writes_the_change_to_disk() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = kdbx4_copy(dir.path());
    let id = vault.add_group(vault.root_id(), "Auto").unwrap();

    assert_eq!(save_after_edit(&mut vault), SaveOutcome::Saved);
    assert!(!vault.is_dirty());
    let reopened = Vault::open(vault.path(), "Pa$$w0rd").unwrap();
    assert_eq!(reopened.group_name(id).as_deref(), Some("Auto"));
}

#[test]
fn save_after_edit_writes_nothing_when_nothing_changed() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = kdbx4_copy(dir.path());
    let before = std::fs::read(vault.path()).unwrap();
    let id = vault.search("adobe")[0].entry.id;
    let same = crate::vault::EntryFields::from(&vault.entry_details(id).unwrap());
    apply_edit(&mut vault, &mut VaultViewState::default(), VaultAction::SaveEntry(EditTarget::Existing(id), same)).unwrap();

    assert_eq!(save_after_edit(&mut vault), SaveOutcome::Unchanged);
    assert_eq!(std::fs::read(vault.path()).unwrap(), before);
}

#[test]
fn save_after_edit_reports_a_failed_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = kdbx4_copy(dir.path());
    std::fs::create_dir(dir.path().join("test.kdbx.tmp")).unwrap();
    vault.add_group(vault.root_id(), "Bloqué").unwrap();

    assert!(matches!(save_after_edit(&mut vault), SaveOutcome::Failed(_)));
    assert!(vault.is_dirty(), "la modification reste en mémoire");
}

#[test]
fn save_after_edit_does_not_write_a_kdbx3_database() {
    // copie de tests/donnees/keepassxc.kdbx (KDBX 3.1, mot de passe « test »)
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ancienne.kdbx");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc.kdbx"), &path).unwrap();
    let before = std::fs::read(&path).unwrap();
    let mut vault = Vault::open(&path, "test").unwrap();
    vault.add_group(vault.root_id(), "Nouveau").unwrap();

    assert_eq!(save_after_edit(&mut vault), SaveOutcome::NeedsConversion);
    assert!(vault.is_dirty());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
```

et dans `vault_view.rs` :

```rust
#[test]
fn conversion_is_offered_only_once() {
    let vault = fixture("keepassxc.kdbx"); // KDBX 3.1, lecture seule ici
    let mut state = VaultViewState::default();
    state.offer_conversion_once(&vault);
    assert!(matches!(state.dialog, Some(Dialog::ConvertToKdbx4 { .. })));
    state.dialog = None; // l'utilisateur refuse
    state.offer_conversion_once(&vault);
    assert!(state.dialog.is_none(), "pas reposée à chaque modification");
}
```

- [ ] **Step 2 :** `cargo test save_after_edit conversion_is_offered` → échec de compilation (fonctions absentes).

- [ ] **Step 3 : implémenter** `SaveOutcome`, `save_after_edit`, `offer_conversion_once`, puis brancher dans la branche `edit =>` de `handle_vault` :
  - `Ok(message)` → selon `save_after_edit(vault)` :
    - `Unchanged` → `message`
    - `Saved` → `format!("{message} Base enregistrée.")`
    - `NeedsConversion` → `state.offer_conversion_once(vault)` ; message `format!("{message} Pas encore enregistrée : la base doit d'abord être convertie en KDBX 4.")`
    - `Failed(e)` → `format!("{message} Impossible d'enregistrer : {e}.")`
  - `Err(e)` → inchangé (`"Erreur : {e}."`).
  - Supprimer « Pensez à enregistrer. ». Le `forget_missing` reste après.

- [ ] **Step 4 :** `cargo test` → tout vert.

- [ ] **Step 5 : vérification à la main.** `cargo run --release` sur une **copie** de `tests/donnees/test.kdbx` (mot de passe `Pa$$w0rd`) : ajouter, modifier, supprimer une entrée → message « … Base enregistrée. », pas de `*` dans le titre ni de `●` ; fermer la fenêtre → aucune question ; rouvrir → modifications présentes ; `.bak` = fichier d'avant la séance. Sur une copie de `keepassxc.kdbx` (mot de passe `test`) : première modification → question de conversion ; refuser ; deuxième modification → pas de question, `●` affiché ; fermer → question « Enregistrer ? ».

- [ ] **Step 6 :** `cargo clippy --all-targets`, puis commit `Enregistrement automatique après chaque modification`.

---

### Tâche 3 : documentation et version 1.1.0

**Files :**
- Modify : `Cargo.toml` (version), `CHANGELOG.md`, `README.md`, `ETAPES_DEVELOPPEMENT.txt`

- [ ] **Step 1 :** `Cargo.toml` → `version = "1.1.0"` ; `cargo build` (met `Cargo.lock` à jour).
- [ ] **Step 2 :** `CHANGELOG.md` : section `## 1.1.0 — <date du jour>` en tête : enregistrement automatique après chaque modification, `.bak` = état à l'ouverture de la séance, KDBX 3 : conversion proposée à la première modification, « Enregistrer » / Ctrl+S gardés pour réessayer après un échec. Mentionner la courte pause mesurée en Tâche 1.
- [ ] **Step 3 :** `README.md` : Fonctionnalités (l.~31-60 : enregistrement auto, `.bak` par séance), Sécurité si elle décrit `.bak`, Limites connues l.211-213 (la question au verrouillage automatique ne concerne plus qu'une entrée en cours d'édition ou un enregistrement raté ; ajouter : l'interface se fige un instant à chaque enregistrement).
- [ ] **Step 4 :** `ETAPES_DEVELOPPEMENT.txt` : nouvelle section « Version 1.1 — enregistrement automatique » avec les cases cochées des tâches, la durée mesurée et le nombre de tests.
- [ ] **Step 5 :** `cargo test` et `cargo clippy --all-targets` verts ; commit `Version 1.1.0 : CHANGELOG, README et étapes`.

Pas de tag ni de release : l'utilisateur décidera quand publier (installateur à reconstruire avec `installer\construire.ps1`).
