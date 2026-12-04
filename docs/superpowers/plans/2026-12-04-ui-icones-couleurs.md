# Icônes et nouvelles couleurs (1.2.0) — plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remplacer les mots des actions par des icônes SVG (Lucide) avec info-bulles, passer le thème sombre en noir / violet / bleu (thème clair accordé), raccourcir les messages.

**Architecture:** La palette reste l'unique source de couleurs (`src/ui/theme.rs`, champ `cyan` renommé `secondary`, nouveau champ `warning`). Un nouveau module `src/ui/icons.rs` est le seul à connaître les fichiers SVG : une `enum Icon` et ses sources intégrées à la compilation ; `src/ui/widgets.rs` fournit les boutons-icônes que les écrans utilisent. Les notifications reçoivent un type explicite (`ToastKind`) au lieu de deviner l'erreur d'après le texte.

**Tech Stack:** Rust 2024, eframe/egui 0.38, `egui_extras` 0.38 (fonction `svg`, moteur `resvg`), icônes Lucide (licence ISC).

**Spec:** `docs/superpowers/specs/2026-12-04-ui-icones-couleurs-design.md`

## Global Constraints

- egui / eframe **0.38** ; ajouter seulement `egui_extras = { version = "0.38", features = ["svg"] }`.
- Code et commentaires en **français** ; `cargo test` et `cargo clippy --all-targets` sans avertissement avant chaque commit.
- Commits **sans** ligne `Co-Authored-By` (règle d'Alan).
- Exe unique : les SVG sont intégrés à la compilation (`egui::include_image!`), jamais lus depuis le disque à l'exécution.
- Licence Lucide (ISC) copiée dans `assets/icones/LICENSE`, version de Lucide notée dans `assets/icones/VERSION.txt`.
- Thème sombre : fond `#000000` ; primaire `#9B7BF7` ; secondaire `#60A5FA` ; `danger` `#E58676` inchangé.
- Le test de contraste WCAG doit passer pour toutes les paires texte / fond des deux thèmes, `secondary` et `warning` compris.
- Chaque bouton-icône a une **info-bulle** ; quand l'action a un raccourci, l'info-bulle le donne entre parenthèses : « Verrouiller (Ctrl+L) ».
- Gardent leurs **mots** : boutons des fenêtres de confirmation et de la question « Enregistrer ? », libellés du formulaire d'une entrée, « Mot de passe maître » / « Déverrouiller », bandeau KDBX 3 et son bouton « Convertir maintenant… ».
- Menus déroulants : lignes **icône + mot**.
- Même icône = même sens partout (table de la tâche 3).
- Comportement inchangé : rien ne change dans ce qui s'enregistre, quand, ni dans les questions posées.

## Review Focus

1. **Icône noire sur fond noir** : les SVG Lucide dessinent en `currentColor`, que `resvg` rend en noir ; teinter du noir donne du noir. → Test `svg_files_are_white_and_tintable` (tâche 3).
2. **Erreur affichée comme une information** : « Conversion annulée : … » ne commence pas par « Erreur » et passait pour une info. → Test `failed_conversion_is_an_error_toast` (tâche 4).
3. **Couleur illisible dans le thème clair** (violet, bleu, ambre sur fond clair). → Test de contraste étendu (tâche 1).
4. **Icônes floues** sur un écran à 125–150 %. → Vérification à la main à 150 % (tâche 7), et taille demandée à l'image calculée en points (egui multiplie par `pixels_per_point`).
5. **Icône sans fichier** : une variante de `Icon` ajoutée sans son SVG ne serait vue qu'à l'exécution (image vide). → `include_image!` échoue à la compilation, et test `every_icon_has_a_svg_file` (tâche 3).

---

### Task 1: Palette noir / violet / bleu

**Files:**
- Modify: `src/ui/theme.rs` (struct `Palette`, `DARK`, `LIGHT`, `visuals`, tests, doc du module)
- Modify: `src/ui/widgets.rs` (`password_job`, `strength_meter`, `text_action`, test `password_job_has_one_section_per_character_with_its_color`)
- Modify: tout autre usage de `p.cyan` (`cargo build` les liste)

**Interfaces:**
- Produces: `Palette { base, sidebar, surface, hover, raised, border, text, muted, accent, on_accent, accent_soft, secondary, warning, danger }` (tous `Color32`) ; `DARK`, `LIGHT`.

- [ ] **Step 1: Écrire les tests qui échouent** dans `theme.rs` :

```rust
#[test]
fn dark_theme_is_black_violet_blue() {
    assert_eq!(DARK.base, Color32::from_rgb(0x00, 0x00, 0x00));
    assert_eq!(DARK.sidebar, Color32::from_rgb(0x00, 0x00, 0x00));
    assert_eq!(DARK.accent, Color32::from_rgb(0x9B, 0x7B, 0xF7));
    assert_eq!(DARK.secondary, Color32::from_rgb(0x60, 0xA5, 0xFA));
    assert_eq!(DARK.danger, Color32::from_rgb(0xE5, 0x86, 0x76));
}
```

et, dans `text_is_readable_on_every_background`, remplacer `("bleu-vert", p.cyan, 4.5)` par `("secondaire", p.secondary, 4.5)` et ajouter `("avertissement", p.warning, 4.5)` ; renommer `("laiton", …)` en `("primaire", …)`.

- [ ] **Step 2: Lancer** `cargo test theme` — attendu : échec de compilation (`secondary`, `warning` inconnus).

- [ ] **Step 3: Implémenter.** Renommer `cyan` → `secondary`, ajouter `warning` (doc : « Ambre : avertissement, jauge “moyen” »). Valeurs de départ (le constructeur ajuste si le test de contraste l'exige, sauf les valeurs épinglées au Step 1) :

| Champ | DARK | LIGHT |
|---|---|---|
| base / sidebar | `#000000` / `#000000` | `#F5F5F7` / `#EDEDF0` |
| surface / raised | `#121214` / `#18181B` | `#FFFFFF` / `#FFFFFF` |
| hover / border | `#1E1E22` / `#26262B` | `#E7E7EB` / `#D4D4DA` |
| text / muted | `#EDEDEF` / `#A1A1AA` | `#18181B` / `#52525B` |
| accent / on_accent | `#9B7BF7` / `#14082E` | `#6D4AD6` / `#FFFFFF` |
| accent_soft | `#2A2142` | `#E6DFFB` |
| secondary | `#60A5FA` | `#1D5FC4` |
| warning | `#F2A93B` | `#9A5B00` |
| danger | `#E58676` | `#B2402F` |

Dans `visuals` : `hyperlink_color = p.secondary`, `warn_fg_color = p.warning`. Dans `widgets.rs` : `password_job` → chiffres `p.accent`, symboles `p.secondary` ; `strength_meter` → `"moyen" => (2, p.warning)`, `"fort"`/très fort `=> p.secondary`. Mettre à jour la doc du module (« Noir, violet et bleu » au lieu de « Ardoise et laiton ») et des champs.

- [ ] **Step 4: Lancer** `cargo test` — attendu : tout passe (dont `tile_letters_are_readable` : si une pastille échoue sur le nouveau `text`, ajuster sa teinte dans `TILES_DARK`/`TILES_LIGHT`).

- [ ] **Step 5: Commit** `git commit -am "Palette noir / violet / bleu, couleur d'avertissement"`

---

### Task 2: Logo violet sur noir

**Files:**
- Modify: `src/icon.rs:9-12` (`BACKGROUND`, `LOCK`, doc), test `corners_are_transparent_and_shapes_have_the_right_colors` (commentaires « fond bleu », « blanc »)
- Regenerate: `assets/gest_mdp.ico`

**Interfaces:**
- Consumes: rien. Produces: `app_icon`, `ico_file` inchangés.

- [ ] **Step 1: Test qui échoue** dans `icon.rs` :

```rust
#[test]
fn logo_is_violet_on_black() {
    assert_eq!(BACKGROUND, [0x00, 0x00, 0x00]);
    assert_eq!(LOCK, [0x9B, 0x7B, 0xF7]);
}
```

- [ ] **Step 2:** `cargo test icon` — attendu : FAIL.
- [ ] **Step 3:** Changer les deux constantes et leur doc (« cadenas violet sur fond noir »).
- [ ] **Step 4:** `cargo test -- --ignored export_ico` puis `cargo test icon` — attendu : PASS, y compris `versioned_ico_matches_the_drawn_icon`.
- [ ] **Step 5: Commit** `git add src/icon.rs assets/gest_mdp.ico && git commit -m "Logo : cadenas violet sur noir"`

---

### Task 3: Icônes SVG (fichiers, module, boutons)

**Files:**
- Create: `assets/icones/*.svg`, `assets/icones/LICENSE`, `assets/icones/VERSION.txt`
- Create: `src/ui/icons.rs` ; Modify: `src/ui/mod.rs` (`pub mod icons;`)
- Modify: `Cargo.toml` (`egui_extras`), `src/ui/theme.rs::install` (chargeurs d'images)
- Modify: `src/ui/widgets.rs` (boutons-icônes)

**Interfaces:**
- Produces (dans `src/ui/icons.rs`) :
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Icon { … }` (variantes ci-dessous) et `pub const ALL: [Icon; N]`.
  - `impl Icon { pub fn file_name(self) -> &'static str; pub fn source(self) -> egui::ImageSource<'static> }`
  - `pub fn tooltip(label: &str, shortcut: Option<&str>) -> String`
- Produces (dans `src/ui/widgets.rs`, remplace l'ancien `icon_button(&str, &str)` et `text_action`) :
  - `pub fn icon(ui: &mut egui::Ui, icon: Icon, color: Color32) -> Response` — icône seule, non cliquable, 16 pt.
  - `pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> Response` — sans cadre, `muted`, `secondary` au survol.
  - `pub fn primary_icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> Response` — fond `accent`, icône `on_accent`.
  - `pub fn danger_icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> Response` — icône `danger`, bordure `border`.
  - `pub fn menu_item(ui: &mut egui::Ui, icon: Icon, text: &str, color: Option<Color32>) -> Response` — ligne de menu icône + mot.

Table des icônes (variante → fichier Lucide → sens) — à respecter partout :

| Variante | Fichier | Sens |
|---|---|---|
| `Search` | `search` | rechercher |
| `Save` | `save` | enregistrer |
| `Lock` | `lock` | verrouiller |
| `Settings` | `settings` | options |
| `Plus` | `plus` | nouvelle entrée / nouveau groupe |
| `More` | `ellipsis` | menu d'un groupe |
| `Edit` | `pencil` | modifier une entrée / renommer |
| `Trash` | `trash-2` | supprimer, corbeille |
| `Copy` | `copy` | copier |
| `Show` / `Hide` | `eye` / `eye-off` | afficher / masquer |
| `User` | `user` | utilisateur |
| `Password` | `key-round` | mot de passe |
| `Url` | `globe` | site |
| `Notes` | `notebook-text` | notes |
| `Clock` | `clock` | date de modification |
| `History` | `history` | historique |
| `Restore` | `rotate-ccw` | restaurer une version |
| `Folder` / `FolderPlus` / `FolderOpen` | `folder` / `folder-plus` / `folder-open` | groupe / nouveau sous-groupe / choisir un fichier |
| `Close` | `x` | fermer, effacer la recherche, retirer de la liste |
| `Generate` | `dices` | générer un mot de passe |
| `Keyboard` | `keyboard` | raccourcis clavier |
| `Check` / `Warning` / `Error` / `Info` | `check` / `triangle-alert` / `circle-x` / `info` | notifications |

- [ ] **Step 1: Télécharger les SVG** (autorisé par Alan). Prendre la dernière version publiée : `gh release view -R lucide-icons/lucide --json tagName -q .tagName` → `TAG`. Pour chaque fichier de la table : `curl -fsSL https://raw.githubusercontent.com/lucide-icons/lucide/$TAG/icons/<nom>.svg -o assets/icones/<nom>.svg` ; idem pour `LICENSE` ; écrire `TAG` dans `assets/icones/VERSION.txt`. Lire un SVG pour vérifier son contenu (balise `<svg`, `stroke="currentColor"`).
- [ ] **Step 2: Rendre les SVG teintables** : remplacer `currentColor` par `white` dans chaque `.svg` (egui teinte ensuite par multiplication ; du noir resterait noir). Noter cette transformation dans `VERSION.txt`.
- [ ] **Step 3: Tests qui échouent** dans `icons.rs` :

```rust
#[test]
fn every_icon_has_a_svg_file() {
    for icon in ALL {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icones").join(format!("{}.svg", icon.file_name()));
        let svg = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path:?} manquant"));
        assert!(svg.contains("<svg"), "{path:?}");
    }
}

#[test]
fn svg_files_are_white_and_tintable() {
    for icon in ALL { /* même lecture */ assert!(!svg.contains("currentColor"), "{}", icon.file_name()); }
}

#[test]
fn icons_have_distinct_files() { /* HashSet des file_name() : même taille que ALL */ }

#[test]
fn tooltip_shows_the_shortcut() {
    assert_eq!(tooltip("Verrouiller", Some("Ctrl+L")), "Verrouiller (Ctrl+L)");
    assert_eq!(tooltip("Modifier", None), "Modifier");
}
```

- [ ] **Step 4:** `cargo test icons` — attendu : échec de compilation (module absent).
- [ ] **Step 5: Implémenter** `icons.rs` (`source` : un `match` sur chaque variante avec `egui::include_image!("../../assets/icones/<nom>.svg")`), ajouter `egui_extras` et appeler `egui_extras::install_image_loaders(ctx)` au début de `theme::install`. Écrire les cinq fonctions de `widgets.rs` (taille d'icône 16 pt ; `egui::Image::new(icon.source()).tint(color).fit_to_exact_size(vec2(16.0, 16.0))` ; un bouton-icône = `egui::Button::image(…)` + `.on_hover_text(tooltip)` + curseur main). Supprimer `text_action` et l'ancien `icon_button` quand plus rien ne les appelle (tâches 5 et 6) — d'ici là, les garder sous un autre nom si la compilation l'exige.
- [ ] **Step 6:** `cargo test` et `cargo clippy --all-targets` — attendu : PASS, aucun avertissement.
- [ ] **Step 7: Commit** `git add assets/icones src/ui Cargo.toml Cargo.lock && git commit -m "Icônes Lucide en SVG : module icons et boutons-icônes"`

---

### Task 4: Notifications typées et messages courts

**Files:**
- Modify: `src/ui/toast.rs` (type, affichage, tests)
- Modify: `src/app.rs` (`notify`, `handle_vault`, `apply_edit`, branche `edit =>`, tests qui comparent des messages, ex. l.699 et l.716)

**Interfaces:**
- Consumes: `Icon::{Check, Warning, Error, Info}`, `widgets::icon` (tâche 3).
- Produces :
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ToastKind { Info, Saved, Warning, Error }`
  - `Toasts::show(&mut self, text: impl Into<String>, kind: ToastKind, now: Instant)` ; `Toast { pub text: String, pub kind: ToastKind, … }` (remplace `is_error` ; la durée longue s'applique à `Error` **et** `Warning`). Supprimer `looks_like_error`.
  - dans `app.rs` : `fn edit_toast(message: &str, outcome: SaveOutcome) -> (String, ToastKind)` ; `fn notify(&mut self, text: impl Into<String>, kind: ToastKind)`.

Messages (sans point final ; `apply_edit` renvoie les mêmes textes qu'aujourd'hui sans le point : « Entrée ajoutée », « Groupe « X » créé »…) :

| Situation | Texte | Type |
|---|---|---|
| Modification + `Saved` | `{message}` | `Saved` |
| `Unchanged` | `{message}` | `Info` |
| `NeedsConversion` | `{message} — non enregistrée : convertir d'abord en KDBX 4` | `Warning` |
| `Failed(e)` | `{message} — non enregistrée : {e}` | `Error` |
| Erreur de `apply_edit` | `Erreur : {e}` | `Error` |
| Bouton Enregistrer réussi | `Enregistré` | `Saved` |
| Conversion réussie | `Convertie en KDBX 4 — original : « {nom} »` | `Saved` |
| Conversion échouée | `Conversion annulée : {e}` | `Error` |
| Copie | `Copié — effacé dans {n} s` | `Info` |
| Presse-papiers effacé | `Presse-papiers effacé` | `Info` |
| Verrouillage auto | inchangé (sans point) | `Info` |

Affichage : l'icône du type remplace le « ● » (`Saved` → `Check` en `secondary`, `Info` → `Info` en `muted`, `Warning` → `Warning` en `warning`, `Error` → `Error` en `danger`).

- [ ] **Step 1: Tests qui échouent** dans `app.rs` :

```rust
#[test]
fn saved_edit_toast_is_short() {
    assert_eq!(edit_toast("Entrée ajoutée", SaveOutcome::Saved), ("Entrée ajoutée".to_owned(), ToastKind::Saved));
}
#[test]
fn conversion_needed_toast_is_a_warning() {
    let (text, kind) = edit_toast("Groupe « A » créé", SaveOutcome::NeedsConversion);
    assert_eq!(kind, ToastKind::Warning);
    assert!(text.contains("non enregistrée") && text.contains("KDBX 4"));
}
#[test]
fn failed_save_toast_is_an_error_with_its_reason() {
    let (text, kind) = edit_toast("Entrée modifiée", SaveOutcome::Failed("disque plein".into()));
    assert_eq!((text.as_str(), kind), ("Entrée modifiée — non enregistrée : disque plein", ToastKind::Error));
}
#[test]
fn unchanged_toast_is_info() {
    assert_eq!(edit_toast("Aucune modification", SaveOutcome::Unchanged).1, ToastKind::Info);
}
#[test]
fn failed_conversion_is_an_error_toast() { /* message de conversion échouée → ToastKind::Error (extraire fn conversion_toast(result) -> (String, ToastKind) si besoin) */ }
```

et dans `toast.rs`, adapter `info_disappears_after_its_duration` / le test d'erreur à `show(text, kind, now)` ; ajouter : un `Warning` reste `ERROR_DURATION`.

- [ ] **Step 2:** `cargo test` — attendu : échec de compilation.
- [ ] **Step 3: Implémenter** (`SaveOutcome` doit dériver `Clone` si `edit_toast` est appelé avec une valeur déjà utilisée). Mettre à jour les tests existants qui comparent des messages (point final retiré).
- [ ] **Step 4:** `cargo test` et `cargo clippy --all-targets` — attendu : PASS.
- [ ] **Step 5: Commit** `git commit -am "Notifications typées avec icône, messages raccourcis"`

---

### Task 5: Écran principal en icônes

**Files:**
- Modify: `src/ui/vault_view.rs` (barre du haut ~l.495-560, barre latérale ~l.355-370 et menu de groupe ~l.600-670, détail ~l.735-940)
- Modify: `src/ui/widgets.rs` (`GroupRow.icon: Option<Icon>` au lieu de `Option<&str>`, dessin de l'icône dans `group_row`)

**Interfaces:**
- Consumes: `Icon`, `icons::tooltip`, `widgets::{icon, icon_button, primary_icon_button, danger_icon_button, menu_item}` (tâche 3).

Remplacements (info-bulle = texte après « → ») :

- Barre du haut : `Enregistrer` → `Save`, « Enregistrer (Ctrl+S) » (primaire si la base est modifiée, comme aujourd'hui) ; `Verrouiller` → `Lock`, « Verrouiller (Ctrl+L) » ; menu `Options` → bouton `Settings` « Options » ouvrant le même menu, dont les lignes deviennent `menu_item` : `Keyboard` « Raccourcis clavier (F1) » ; le choix du thème et la version restent tels quels. Le point `●` « Modifications non enregistrées » reste.
- Recherche : icône `Search` devant le champ ; texte indicatif « Rechercher » ; info-bulle du champ « Rechercher dans toutes les entrées (Ctrl+F) » ; `✕` → `Close` « Effacer la recherche ».
- Barre latérale : `+` → `Plus` « Nouveau groupe » ; chaque groupe affiche `Folder`, la corbeille `Trash`.
- Liste : `⋯` → `More` « Menu du groupe » ; `+  Nouvelle entrée` → `primary_icon_button(Plus, "Nouvelle entrée (Ctrl+N)")`.
- Menu d'un groupe (`group_menu`) : `menu_item(FolderPlus, "Nouveau sous-groupe…")`, `menu_item(Edit, "Renommer…")`, `menu_item(Trash, "Vider la corbeille…")`, `menu_item(Trash, "Supprimer le groupe…", Some(p.danger))`.
- Détail d'une entrée : `Modifier` → `icon_button(Edit, "Modifier")` ; `Supprimer` → `danger_icon_button(Trash, "Supprimer")` (la confirmation qui suit est inchangée) ; libellés de champs remplacés par une icône devant la valeur : `User`, `Password`, `Url`, `Notes`, `Clock` (date), `History` (historique) ; actions : `Copy` « Copier l'utilisateur (Ctrl+B) », `Copy` « Copier le mot de passe (Ctrl+C) », `Show`/`Hide` « Afficher / Masquer le mot de passe ».
- Historique : `Restaurer cette version` → `primary_icon_button(Restore, "Restaurer cette version")` en gardant l'info-bulle existante après ; actions Copier / Afficher d'une version → icônes.
- Bandeau KDBX 3 et `Convertir maintenant…` : inchangés.

- [ ] **Step 1:** Faire les remplacements ci-dessus ; supprimer `text_action` / l'ancien `icon_button(&str)` s'ils ne servent plus qu'à l'écran de la tâche 6 (sinon à la tâche 6).
- [ ] **Step 2:** `cargo test` et `cargo clippy --all-targets` — attendu : PASS (les tests de `vault_view.rs` portent sur l'état, pas sur le dessin).
- [ ] **Step 3:** `cargo run --release`, ouvrir `tests/donnees/test.kdbx` **copiée** dans `target/verif-1.2/` : chaque icône s'affiche (pas de carré vide, pas d'icône noire), chaque info-bulle apparaît au survol.
- [ ] **Step 4: Commit** `git commit -am "Écran principal : icônes à la place des mots"`

---

### Task 6: Formulaire, déverrouillage, fenêtres de confirmation

**Files:**
- Modify: `src/ui/entry_editor.rs` (~l.140-195), `src/ui/unlock.rs` (~l.190-360), `src/ui/dialogs.rs` (~l.95-140), `src/ui/unsaved.rs` (aucun changement de boutons)
- Modify: `src/ui/widgets.rs` (supprimer ce qui ne sert plus)

**Interfaces:**
- Consumes: idem tâche 5.

- Formulaire : libellés des champs **gardés** ; `Afficher/Masquer` → `Show`/`Hide` ; `Générer` → `primary_icon_button(Generate, "Générer un mot de passe aléatoire")` ; `Valider` / `Annuler` gardent leurs mots.
- Déverrouillage : `Afficher/Masquer` → `Show`/`Hide` ; `✕` d'une base récente → `Close` « Retirer de la liste (le fichier n'est pas supprimé) » ; « Choisir un fichier .kdbx… » et « Choisir… » → icône `FolderOpen` **+ mot** (premier écran : on garde le mot, appel du plan) ; « Mot de passe maître », « Déverrouiller », lien « Créer une nouvelle base » inchangés.
- Confirmations (`dialogs.rs`) : boutons inchangés ; phrases raccourcies sans perdre d'information. Conversion KDBX 4, texte visé :
  « Gest MDP ne sait pas enregistrer le format {format}. La base sera convertie en KDBX 4 (KeePass 2.35+, KeePassXC 2.3+, KeePassDX, Strongbox). » / « Original conservé : «  {backup_name} ». » / en discret : « La base convertie est relue et comparée avant de remplacer le fichier. »
- `⚠` devant les messages d'erreur (dialogs, unsaved) → icône `Warning` en `danger`.

- [ ] **Step 1:** Faire les remplacements ; supprimer `text_action` et l'ancien `icon_button(&str, &str)` de `widgets.rs`.
- [ ] **Step 2:** `cargo test` et `cargo clippy --all-targets` — attendu : PASS.
- [ ] **Step 3:** `cargo run --release` : écran de déverrouillage, création d'une base, formulaire d'entrée, chaque fenêtre de confirmation (supprimer, vider la corbeille, conversion avec `keepassxc.kdbx` copiée) — tout s'affiche, les boutons des confirmations ont leurs mots.
- [ ] **Step 4: Commit** `git commit -am "Formulaire, déverrouillage et confirmations : icônes et textes courts"`

---

### Task 7: Version 1.2.0, documentation, vérification à la main

**Files:**
- Modify: `Cargo.toml` (version `1.2.0`), `src/app.rs` (test `version_comes_from_cargo_toml` → « Gest MDP 1.2.0 »), `build.rs` (commentaire « Gest MDP 1.0.0 » → sans numéro), `CHANGELOG.md` (section 1.2.0), `README.md` (fonctionnalités : icônes, thème noir / violet / bleu ; « Version actuelle : **1.2.0** » ; crédit Lucide ISC à côté des polices), `ETAPES_DEVELOPPEMENT.txt` (section VERSION 1.2.0)

- [ ] **Step 1:** Mettre la version à 1.2.0 et le test de version ; `cargo test` — attendu : PASS.
- [ ] **Step 2:** Écrire CHANGELOG / README / ETAPES (UTF-8 avec BOM pour le `.txt`, comme aujourd'hui).
- [ ] **Step 3: Vérification à la main** (`cargo run --release`, copies des bases de test dans `target/verif-1.2/`) :
  - thème sombre **et** thème clair : fond, violet, bleu, jauge (rouge / ambre / bleu), aucune icône invisible ;
  - mise à l'échelle Windows **150 %** : icônes nettes ;
  - chaque info-bulle, raccourcis cités ;
  - notifications : ajout (coche), copie (info), base KDBX 3 (avertissement ambre) ;
  - logo violet dans le titre, la barre des tâches et l'exe (Explorateur).
- [ ] **Step 4: Commit** `git commit -am "Version 1.2.0 : CHANGELOG, README et étapes"`
