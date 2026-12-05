# Gest MDP

Gestionnaire de mots de passe de bureau écrit en Rust, compatible avec les
bases **KeePass / KeePassXC** (fichiers `.kdbx`).

Projet de découverte : le but est de voir comment Rust gère une application
de bureau qui manipule des données chiffrées. Le code est commenté en
français et découpé pour être lu. **Ne l'utilisez pas pour vos vrais mots de
passe** : préférez KeePassXC.

Version actuelle : **1.2.0**. Les changements sont listés dans
[`CHANGELOG.md`](CHANGELOG.md).

## Télécharger

**[Télécharger l'installateur pour Windows 10/11 (Gest-MDP-setup.exe, 7 Mo)](https://github.com/alanw13w/gest_mdp/releases/latest/download/Gest-MDP-setup.exe)**

L'assistant installe Gest MDP pour vous seul (sans droits
administrateur) ou pour tous les utilisateurs, ajoute un raccourci au
menu Démarrer (bureau en option) et un désinstalleur dans « Applications
installées ». Vos bases `.kdbx` ne sont jamais touchées.

L'installateur n'est pas signé : Windows SmartScreen peut afficher
« Windows a protégé votre ordinateur ». Cliquez sur « Informations
complémentaires » puis « Exécuter quand même ». L'empreinte SHA-256 du
fichier est indiquée sur la [page de la version](https://github.com/alanw13w/gest_mdp/releases/latest)
pour vérifier le téléchargement (`Get-FileHash Gest-MDP-setup.exe`).

![Vue principale : groupes à gauche, entrées au centre, détail de l'entrée à droite avec le mot de passe affiché](docs/captures/vue-principale.png)

## Fonctionnalités

- Ouvrir une base `.kdbx` (KDBX 3.1 et 4) ou en créer une nouvelle (KDBX 4,
  Argon2id)
- Conversion des bases KDBX 3 en KDBX 4 à l'enregistrement, après
  confirmation : l'original est gardé à côté (`base (KDBX 3).kdbx`) et la
  base convertie est relue et comparée à la base ouverte avant de remplacer
  le fichier
- Liste des 5 dernières bases ouvertes, la dernière étant présélectionnée
- Arborescence des groupes, liste des entrées, détail d'une entrée
- Recherche dans toutes les entrées (titre, utilisateur, URL)
- Ajouter, modifier, supprimer des entrées et des groupes ; corbeille
  compatible KeePass
- Historique des versions d'une entrée : date et champs changés, ancien
  mot de passe à afficher ou copier, « Restaurer » (la version actuelle
  est d'abord gardée dans l'historique)
- Générateur de mots de passe (longueur, types de caractères, robustesse)
- Copie de l'utilisateur / du mot de passe ; presse-papiers effacé après 20 s
- Verrouillage automatique après 5 minutes d'inactivité
- Enregistrement automatique : chaque modification validée est écrite
  sur le disque aussitôt, sans avoir à cliquer sur « Enregistrer »
- Copie de sécurité `base.kdbx.bak` faite une fois par séance : elle garde
  la base telle qu'elle était à l'ouverture (ou au déverrouillage)
- Question avant de fermer ou de verrouiller s'il reste une entrée en
  cours d'édition pas encore validée, ou un enregistrement raté (`*` dans
  le titre)
- Thème clair / sombre (ou celui du système), raccourcis clavier
- Des icônes plutôt que des mots : le nom de l'action et son raccourci
  s'affichent au survol ; les confirmations gardent leurs mots
- Interface noire, violette et bleue, police Atkinson
  Hyperlegible (aucun caractère confondable), mot de passe affiché avec
  les chiffres et les symboles en couleur, jauge de robustesse

Tout ce que Gest MDP n'affiche pas (champs personnalisés, pièces jointes,
icônes…) est conservé à l'enregistrement : une base modifiée
reste lisible par KeePassXC sans perte.

## Captures d'écran

| | |
|---|---|
| ![Écran de déverrouillage avec la liste des bases récentes](docs/captures/deverrouillage.png) | ![Éditeur d'entrée avec un mot de passe généré et la jauge de robustesse](docs/captures/editeur.png) |
| Déverrouillage : bases récentes, mot de passe maître | Éditeur : générateur et jauge de robustesse |
| ![Vue principale en thème clair](docs/captures/theme-clair.png) | ![Bandeau et confirmation de conversion d'une base KDBX 3](docs/captures/conversion-kdbx3.png) |
| Thème clair | Base KDBX 3 : bandeau et confirmation de conversion |
| ![Historique d'une entrée : ancienne version dépliée, ancien mot de passe affiché, info-bulle du bouton Restaurer](docs/captures/historique.png) | |
| Historique : ancienne version, « Restaurer » | |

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

Pour construire l'installateur (il faut [Inno Setup 6](https://jrsoftware.org/isinfo.php) :
`winget install JRSoftware.InnoSetup`) :

```powershell
powershell -ExecutionPolicy Bypass -File installer\construire.ps1
```

Il compile la version optimisée, reprend la version de `Cargo.toml` et
produit `target/installateur/Gest-MDP-setup.exe`.

## Essayer

Trois bases de test, avec des données factices, sont fournies dans
`tests/donnees/` et décrites dans `tests/donnees/LISEZMOI.txt` :

| Base | Mot de passe maître | Contenu |
|---|---|---|
| `keepassxc.kdbx` | `test` | Créée par KeePassXC, KDBX 3.1. L'enregistrer la convertit en KDBX 4 : faites-le sur une **copie** (voir plus bas). |
| `keepassxc4.kdbx` | `test` | KDBX 4, avec un champ personnalisé, un historique et une pièce jointe. |
| `test.kdbx` | `Pa$$w0rd` | Créée par Gest MDP : KDBX 4.1, Argon2id. |

Pourquoi une copie pour `keepassxc.kdbx` : les tests ont besoin d'une base
KDBX 3. Convertie sur place, elle passerait en KDBX 4, trois tests
échoueraient (`cargo test`) et la copie de l'original,
`keepassxc (KDBX 3).kdbx`, apparaîtrait comme fichier non suivi dans git.
Pour la remettre en état : `git checkout tests/donnees/keepassxc.kdbx`.

Dans un terminal, écrivez `'Pa$$w0rd'` entre apostrophes : entre guillemets
doubles, le shell remplace `$$` par un numéro de processus.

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
- Enregistrement sûr : écriture dans `base.kdbx.tmp`, puis remplacement.
  Un plantage pendant l'écriture ne peut pas abîmer la base. Au premier
  enregistrement de la séance, l'ancienne version est copiée en
  `base.kdbx.bak` ; les enregistrements suivants n'y touchent plus.
- Conversion KDBX 3 -> KDBX 4 vérifiée : le fichier converti est relu avec
  le mot de passe et comparé à toute la base en mémoire (entrées, mots de
  passe, historique, pièces jointes) avant de remplacer l'original, dont une
  copie est gardée.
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
| `src/ui/theme.rs` | Identité visuelle : couleurs (noir, violet, bleu), polices, espacements |
| `src/ui/icons.rs` | Les icônes de l'interface et leurs fichiers SVG |
| `src/ui/widgets.rs` | Composants : lignes de liste, mot de passe coloré, jauge, boutons |
| `src/ui/toast.rs` | Notifications qui s'effacent seules |
| `assets/polices/` | Police Atkinson Hyperlegible et sa licence (OFL) |
| `assets/icones/` | Icônes Lucide (SVG) et leur licence (ISC) |
| `src/generator.rs` | Générateur de mots de passe |
| `src/clipboard.rs`, `src/idle.rs` | Minuteries du presse-papiers et du verrouillage |
| `src/recent.rs` | Liste des bases récentes |
| `src/icon.rs` | Icône dessinée par le code, et le fichier `assets/gest_mdp.ico` qui en est tiré |
| `build.rs` | Intègre l'icône et la version au `.exe` Windows |
| `installer/` | Assistant d'installation (Inno Setup) et script de construction |
| `tests/donnees/` | Bases de test (données factices) |
| `docs/captures/` | Captures d'écran de ce README |

La logique (validation, recherche, minuteries…) est écrite en fonctions
pures, hors du code d'interface, pour pouvoir être testée.
`ETAPES_DEVELOPPEMENT.txt` raconte la construction étape par étape,
`CHANGELOG.md` résume chaque version.

## Tests

```sh
cargo test
```

Les tests couvrent la couche données (ouverture, enregistrement,
modification, recherche, conversion KDBX 3 sans perte), le générateur, les
minuteries, et la logique des écrans (formulaires, dialogues, raccourcis),
écrite hors egui pour être testable.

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
- L'enregistrement automatique se fait dans le fil de l'interface : la
  fenêtre se fige un instant après chaque modification (environ 0,3 s avec
  les réglages d'une base créée par Gest MDP, davantage pour une base aux
  réglages de chiffrement plus lourds).
- Une base KDBX 3 n'est pas enregistrée automatiquement tant qu'elle n'a
  pas été convertie en KDBX 4 (proposé à la première modification).
- Avec une entrée en cours d'édition, un enregistrement raté ou une base
  KDBX 3 pas encore convertie, le verrouillage automatique pose la question
  « Enregistrer ? » au lieu de verrouiller : la base reste ouverte tant
  qu'on n'a pas répondu.
- Gest MDP ne détecte pas qu'un autre programme (KeePassXC, outil de
  synchronisation) a modifié le fichier pendant qu'il est ouvert : la
  modification suivante l'écrase. La copie `.bak` gardant l'état à
  l'ouverture, ce changement extérieur est alors perdu. Ne pas ouvrir la
  même base dans deux programmes à la fois.
- L'historique des entrées n'est pas raccourci (KeePassXC le fera à son
  prochain enregistrement).
- Dans le fichier, l'historique n'est plus rangé par date après une
  modification : la bibliothèque `keepass` place la version archivée en
  tête, KeePass la met à la fin. Gest MDP trie l'affichage par date, et
  KeePassXC lit la base sans erreur ; mais s'il raccourcit l'historique,
  il pourrait retirer une version récente plutôt que la plus ancienne.
- « Restaurer » ne remet que les champs standards (titre, utilisateur,
  mot de passe, site, notes), pas les champs personnalisés ni les pièces
  jointes de l'ancienne version.
- L'application peut s'arrêter net quand un autre programme redimensionne
  sa fenêtre (outil de capture, gestionnaire de fenêtres) : le moteur de
  rendu (wgpu) reçoit une hauteur aberrante (65 496 pixels) et refuse de
  continuer. Les modifications déjà enregistrées ne sont pas perdues.
  Redimensionner la fenêtre à la souris ou l'agrandir ne pose pas de
  problème.
- Pas de fichier-clé, de TOTP ni de gestion des pièces jointes.
- egui et la bibliothèque `keepass` copient les chaînes en interne :
  `zeroize` réduit l'exposition des secrets en mémoire sans l'éliminer.
- L'installateur n'est pas signé numériquement (avertissement SmartScreen,
  voir « Télécharger »).
