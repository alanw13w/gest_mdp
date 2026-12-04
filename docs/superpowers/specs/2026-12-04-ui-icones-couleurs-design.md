# Design : icônes et nouvelles couleurs (version 1.2.0)

Date : 2026-12-04. Projet : Gest MDP (Rust, egui 0.38). Version visée : 1.2.0
(changement visible, sans rupture : voir le versionnage du `CHANGELOG.md`).

## Intention

Alan trouve qu'il y a **trop à lire** dans l'application : beaucoup d'actions
sont écrites en mots (« Enregistrer », « Copier », « Afficher »…), alors
qu'une icône ferait le même travail plus vite. Il aime le thème sombre, mais
veut un autre fond et d'autres couleurs d'accent.

Réussite : on reconnaît chaque action d'un coup d'œil, sans lire ; l'écran
principal est en noir, violet et bleu ; rien ne devient ambigu pour les
actions dangereuses (supprimer, convertir, ne pas enregistrer).

## Ce qui change pour l'utilisateur

### Couleurs (choisies sur maquettes)

Thème sombre :

| Rôle | Avant | Après |
|---|---|---|
| Fond (`base`) et barre latérale (`sidebar`) | ardoise verte `#172426` / `#132022` | **noir pur `#000000`** (les deux) |
| Surfaces (`surface`, `raised`), survol (`hover`), bordures (`border`) | verts foncés | gris très foncés neutres : surface ≈ `#121214`, bordure ≈ `#26262B` (le constructeur ajuste `hover`/`raised` dans la même famille) |
| Texte / texte secondaire | `#E6EEEC` / `#93A9A6` | neutres : ≈ `#EDEDEF` / `#A1A1AA` |
| **Primaire** (`accent`) | laiton `#D9AE52` | **violet `#9B7BF7`**, texte dessus (`on_accent`) foncé ≈ `#14082E` |
| `accent_soft` | laiton sombre | version sombre du violet |
| **Secondaire** (`cyan`) | cyan `#6FC3C8` | **bleu `#60A5FA`** |
| `danger` | rouge `#E58676` | inchangé |

Sans fond coloré, les panneaux se distinguent par les **bordures** et les
surfaces gris très foncé (maquette « noir pur » validée).

Rôles inchangés : primaire = bouton principal (« + » nouvelle entrée, Valider…),
entrée sélectionnée, cadenas du titre ; secondaire = groupe sélectionné,
actions Copier / Afficher, jauge de robustesse ; rouge = supprimer et erreurs.

Thème clair : **gardé**, accordé aux nouvelles couleurs (violet et bleu plus
foncés pour rester lisibles sur fond clair). Proposé par l'agent, non contesté.

Le champ `cyan` peut être renommé (ex. `secondary`) : il ne sera plus cyan.

### Icônes à la place des mots (option « icônes seules »)

- Les boutons d'action deviennent des **icônes seules**. Le nom du bouton
  s'affiche en **info-bulle** au survol, avec son raccourci quand il en a un
  (ex. « Verrouiller (Ctrl+L) »).
- Concerné au minimum : barre du haut (Enregistrer, Verrouiller, Options),
  « + Nouvelle entrée », menu « ⋯ », Modifier / Supprimer d'une entrée,
  Copier / Afficher des champs, « + » des groupes, Générer, Effacer la
  recherche, fermer (« ✕ »), menu des groupes (Renommer, Nouveau
  sous-groupe, Supprimer le groupe, Vider la corbeille) et Restaurer une
  version de l'historique.
- Les **titres de champs** du détail d'une entrée (Utilisateur, Mot de passe,
  Site, Notes, date de modification, historique) deviennent des icônes devant
  la valeur.
- Le champ de recherche garde un texte indicatif court : « Rechercher ».
- Les **messages** en bas de l'écran sont raccourcis et précédés d'une icône
  (ex. coche + « Enregistré », « Copié », croix + message d'erreur). Les
  messages d'erreur gardent leur explication : on ne raccourcit pas ce qui
  dit *pourquoi* ça a échoué.

### Logo de l'application (décidé par Alan)

Le cadenas (dessiné en code dans `src/icon.rs` : logo du titre, icône de la
fenêtre, `assets/gest_mdp.ico` intégré à l'exe par `build.rs`) passe en
**violet sur noir**, accordé à la nouvelle palette. Régénérer le `.ico` et
adapter les tests de `icon.rs`.

### Menus déroulants (appel de l'agent)

Les menus (menu d'un groupe ouvert par « ⋯ » ou clic droit, contenu du menu
Options) gardent des **lignes « icône + mot »**, format habituel des menus :
une liste d'icônes sans mot serait illisible, et « Supprimer le groupe » ou
« Vider la corbeille » ne doivent pas être réduits à une icône. Seuls les
boutons qui ouvrent ces menus (« ⋯ », engrenage) sont des icônes seules.

### Jauge de robustesse et mot de passe affiché (appel de l'agent)

La jauge garde son code « feu tricolore » : faible = `danger` (rouge),
moyen = **nouvelle couleur `warning` ambre** (ajoutée à la palette des deux
thèmes et au test de contraste), fort / très fort = secondaire (bleu).
Dans un mot de passe affiché, chiffres et symboles prennent simplement les
nouvelles couleurs primaire / secondaire.

### Ce qui garde des mots

- **Fenêtres de confirmation** (supprimer, vider la corbeille, convertir en
  KDBX 4, « Modifications non enregistrées ») : la phrase reste, plus courte
  si possible, et **leurs boutons gardent leurs mots** (« Supprimer »,
  « Ne pas enregistrer », « Annuler »…). Appel de l'agent : sur une action
  qu'on ne peut pas défaire, un mot évite l'erreur ; une icône seule ne
  suffit pas.
- Le **formulaire** d'une entrée (création / modification) garde ses libellés
  de champs : on y écrit, il faut savoir dans quel champ. Le bouton
  « Générer » devient une icône (dé ou baguette) avec info-bulle.
- L'écran de déverrouillage garde « Mot de passe maître » et « Déverrouiller »
  (premier écran, une seule action) ; « Choisir un fichier » devient icône +
  info-bulle si ça reste clair, sinon reste en mot (au constructeur de juger).
- Le bandeau KDBX 3 garde sa phrase (information, pas une action).

## Objectifs

1. Nouvelle palette sombre (noir / violet / bleu) et palette claire accordée.
2. Icônes SVG partout où un mot décrit une action ou un champ affiché (liste
   ci-dessus), avec info-bulle.
3. Textes raccourcis : messages, phrases des confirmations.

## Non-objectifs

- Pas de nouvelle fonctionnalité, pas de changement de comportement (ce qui
  s'enregistre, quand, et les questions posées restent identiques).
- Pas de changement de mise en page (trois colonnes, tailles) au-delà de ce
  que les icônes imposent.
- Pas d'icônes pour les groupes choisies par l'utilisateur, ni d'icônes
  d'entrée lues depuis la base.

## Anti-objectifs (ce qui serait un échec même si « ça marche »)

- Une action qu'on ne peut plus reconnaître : chaque bouton-icône a une
  info-bulle, et la même icône veut toujours dire la même chose partout.
- Un bouton dangereux (supprimer, ne pas enregistrer, vider la corbeille)
  réduit à une icône dans une confirmation.
- Un contraste insuffisant : le test de contraste WCAG existant
  (`ui/theme.rs`) doit passer pour **toutes** les paires texte / fond des deux
  thèmes, icônes comprises (une icône est traitée comme du texte).
- Une icône qui s'affiche en carré vide ou floue (l'ancienne raison d'écrire
  en mots).

## Contraintes

- egui / eframe 0.38. Code commenté en français, `cargo test` et
  `cargo clippy --all-targets` sans avertissement avant chaque commit.
- La logique reste hors du code egui quand elle est testable (ex. table
  action → icône + info-bulle, contrastes).
- Exe unique, sans fichier à côté : les SVG sont **intégrés à la compilation**
  (`include_bytes!` / `egui::include_image!`), pas lus depuis le disque.
- Licences : jeu d'icônes sous licence libre, fichier de licence ajouté à
  `assets/` (comme les polices).

## Approches considérées

1. **Police d'icônes Phosphor** (`egui-phosphor` 0.15, compatible egui 0.38) :
   ~1 500 icônes, une icône est un caractère (couleur et taille du texte
   automatiques), +~0,5 Mo. Recommandée par l'agent.
2. **Fichiers SVG** affichés par egui (`egui_extras` 0.38, fonction `svg`,
   moteur `resvg`) : on choisit chaque dessin exactement ; dépendance plus
   lourde et compilation plus longue ; ce sont des images, donc couleur et
   taille demandent plus de code.
3. **Icônes dessinées à la main** avec le pinceau egui : aucune dépendance,
   mais une vingtaine d'icônes à programmer, résultat moins net.

**Choix d'Alan : 2, les fichiers SVG.**

### Conséquences de ce choix pour la construction

- Ajouter `egui_extras = { version = "0.38", features = ["svg"] }` (et
  installer ses chargeurs d'images au démarrage).
- Jeu d'icônes : **Lucide** (licence ISC, trait régulier, proche des
  maquettes validées) — appel de l'agent. Ne copier que les SVG utilisés,
  dans `assets/icones/`, avec la licence. Alan a **autorisé** le
  téléchargement des SVG depuis le dépôt officiel `lucide-icons/lucide`
  (une version précise, figée et notée dans `assets/icones/`).
- **Couleur** : les SVG Lucide dessinent en `currentColor` ; egui les
  rasterise en blanc et on les **teinte** (`Image::tint`) avec la couleur du
  thème, ce qui garde une seule source par icône pour les deux thèmes.
- **Netteté** : rasteriser à la bonne taille pour l'échelle de l'écran
  (`pixels_per_point`), sinon les icônes sont floues sur un écran à 125–150 %.
- Un seul module (ex. `src/ui/icons.rs`) qui connaît les icônes : une `enum`
  des icônes, leur source SVG, et une fonction « bouton-icône avec
  info-bulle » utilisée partout. Le reste de l'interface ne voit jamais de
  chemin de fichier.

## Ce qui reste au constructeur

- Les teintes exactes de `hover`, `raised`, `accent_soft`, et toute la
  palette claire, tant que le test de contraste passe.
- Le choix précis de chaque icône Lucide (une par action, la même partout).
- La taille des icônes (proche du texte : ~16 px) et des zones cliquables.
- La formulation exacte des messages raccourcis et des phrases de
  confirmation.
- Garder ou non « Choisir un fichier » en mot sur l'écran de déverrouillage.
- Mise à jour du README (captures, raccourcis), du `CHANGELOG.md`, du
  `ETAPES_DEVELOPPEMENT.txt` et de la version (1.2.0).
- La vérification à la main finale (deux thèmes, écran à 100 % et 150 %).
