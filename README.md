# Gest MDP

Gestionnaire de mots de passe de bureau écrit en Rust, compatible avec les
bases **KeePass / KeePassXC** (fichiers `.kdbx`).

Projet de découverte : le but est de voir comment Rust gère une application
de bureau qui manipule des données chiffrées. Le code est commenté en
français et découpé pour être lu. **Ne l'utilisez pas pour vos vrais mots de
passe** : préférez KeePassXC.

## Fonctionnalités

- Ouvrir une base `.kdbx` (KDBX 3.1 et 4) ou en créer une nouvelle (KDBX 4,
  Argon2id)
- Conversion des bases KDBX 3 en KDBX 4 à l'enregistrement, après
  confirmation : l'original est gardé à côté (`base (KDBX 3).kdbx`) et la
  base convertie est relue et comparée à l'originale avant de la remplacer
- Liste des 5 dernières bases ouvertes, la dernière étant présélectionnée
- Arborescence des groupes, liste des entrées, détail d'une entrée
- Recherche dans toutes les entrées (titre, utilisateur, URL)
- Ajouter, modifier, supprimer des entrées et des groupes ; corbeille
  compatible KeePass ; historique des versions conservé
- Générateur de mots de passe (longueur, types de caractères, robustesse)
- Copie de l'utilisateur / du mot de passe ; presse-papiers effacé après 20 s
- Verrouillage automatique après 5 minutes d'inactivité
- `*` dans le titre et question avant de fermer s'il reste des
  modifications non enregistrées
- Thème clair / sombre (ou celui du système), raccourcis clavier
- Interface « coffre-fort » : ardoise et laiton, police Atkinson
  Hyperlegible (aucun caractère confondable), mot de passe affiché avec
  les chiffres et les symboles en couleur, jauge de robustesse

Tout ce que Gest MDP n'affiche pas (champs personnalisés, pièces jointes,
historique, icônes…) est conservé à l'enregistrement : une base modifiée
reste lisible par KeePassXC sans perte.

## Compiler et lancer

Il faut Rust (installer avec [rustup](https://rustup.rs)).

```sh
cargo run                # version de développement
cargo build --release    # version optimisée
```

L'exécutable optimisé est `target/release/gest_mdp.exe`. C'est un fichier
unique, sans DLL à fournir : on peut le copier sur un autre PC Windows 10/11
et le lancer tel quel.

La première compilation est longue (plusieurs minutes) : les dépendances sont
compilées une fois, puis réutilisées.

## Essayer

Deux bases de test sont fournies dans `tests/donnees/` (mot de passe
maître : `test`), décrites dans `tests/donnees/LISEZMOI.txt` :

- `keepassxc.kdbx` : créée par KeePassXC, au format KDBX 3.1. L'enregistrer
  la convertit en KDBX 4 : faites-le sur une **copie**, pour garder la base
  de test au format KDBX 3.
- `keepassxc4.kdbx` : KDBX 4, avec un champ personnalisé, un historique et
  une pièce jointe.

Pour essayer le verrouillage automatique sans attendre 5 minutes :

```bat
set GEST_MDP_VERROUILLAGE_S=10 && cargo run
```

## Raccourcis clavier

| Touches | Action |
|---|---|
| Ctrl+S | Enregistrer la base |
| Ctrl+L | Verrouiller la base |
| Ctrl+F | Rechercher (Échap pour effacer) |
| Ctrl+N | Nouvelle entrée dans le groupe affiché |
| Ctrl+C | Copier le mot de passe de l'entrée sélectionnée |
| Ctrl+B | Copier le nom d'utilisateur de l'entrée sélectionnée |
| F1 | Afficher / masquer l'aide des raccourcis |

Clic droit sur un groupe : nouveau sous-groupe, renommer, supprimer, vider
la corbeille.

## Sécurité

- Le chiffrement et le format KDBX sont gérés par la bibliothèque
  [`keepass`](https://crates.io/crates/keepass) : aucune cryptographie
  maison.
- Enregistrement sûr : écriture dans `base.kdbx.tmp`, copie de l'ancienne
  version en `base.kdbx.bak`, puis remplacement. Un plantage pendant
  l'écriture ne peut pas abîmer la base.
- Les mots de passe sont gardés dans des `Zeroizing<String>`, effacés de la
  mémoire quand ils ne servent plus. Aucun type contenant un secret
  n'implémente `Debug`, pour qu'un secret ne finisse jamais dans un message.
- Le mot de passe copié est exclu de l'historique du presse-papiers de
  Windows (Win+V) et effacé après 20 s.
- Le générateur de mots de passe utilise un hasard cryptographique.
- La liste des bases récentes (`%APPDATA%\Gest MDP\data\app.ron`) ne
  contient que des chemins de fichiers.

## Organisation du code

| Fichier | Rôle |
|---|---|
| `src/main.rs` | Lancement de la fenêtre |
| `src/app.rs` | État de l'application ; seul endroit qui exécute les actions |
| `src/vault.rs` | Seul module qui parle à la bibliothèque `keepass` : ouvrir, lire, modifier, enregistrer |
| `src/ui/` | Écrans egui : ils dessinent et renvoient des *actions*, sans toucher au disque |
| `src/ui/theme.rs` | Identité visuelle : couleurs (ardoise et laiton), polices, espacements |
| `src/ui/widgets.rs` | Composants : lignes de liste, mot de passe coloré, jauge, boutons |
| `src/ui/toast.rs` | Notifications qui s'effacent seules |
| `assets/polices/` | Police Atkinson Hyperlegible et sa licence (OFL) |
| `src/generator.rs` | Générateur de mots de passe |
| `src/clipboard.rs`, `src/idle.rs` | Minuteries du presse-papiers et du verrouillage |
| `src/recent.rs` | Liste des bases récentes |
| `src/icon.rs` | Icône dessinée par le code |

La logique (validation, recherche, minuteries…) est écrite en fonctions
pures, hors du code d'interface, pour pouvoir être testée.
`ETAPES_DEVELOPPEMENT.txt` raconte la construction étape par étape.

## Tests

```sh
cargo test
```

Deux vérifications manuelles produisent des bases à relire avec KeePassXC :

```sh
cargo test -- --ignored --nocapture create_for_keepassxc
cargo test -- --ignored --nocapture modify_keepassxc4
```

## Limites connues

- **KDBX 3** : la bibliothèque n'écrit que du KDBX 4. Une base KDBX 3 est
  donc convertie au premier enregistrement ; KeePass avant 2.35 et KeePassXC
  avant 2.3 ne savent pas lire le résultat (l'original reste disponible).
  Les réglages de chiffrement sont gardés (AES-KDF, pas Argon2).
- Une modification tapée dans l'éditeur d'entrée mais pas encore validée
  est perdue si l'on ferme la fenêtre.
- Avec des modifications non enregistrées, le verrouillage automatique pose
  la question « Enregistrer ? » au lieu de verrouiller : la base reste
  ouverte tant qu'on n'a pas répondu.
- L'historique des entrées n'est pas raccourci (KeePassXC le fera à son
  prochain enregistrement).
- Pas de fichier-clé, de TOTP ni de gestion des pièces jointes.
- egui et la bibliothèque `keepass` copient les chaînes en interne :
  `zeroize` réduit l'exposition des secrets en mémoire sans l'éliminer.
- L'icône est celle de la fenêtre et de la barre des tâches ; le fichier
  `.exe` garde l'icône par défaut dans l'Explorateur.
