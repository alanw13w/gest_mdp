# Enregistrement automatique à chaque modification — design

Date : 4 décembre 2026 · Version visée : 1.1.0

## Intention

Ne plus avoir à penser à enregistrer. Chaque modification validée de la base
est écrite sur le disque aussitôt, au lieu d'attendre « Enregistrer » ou la
question posée au verrouillage / à la fermeture.

## Ce qui change pour l'utilisateur

- Après chaque modification validée (entrée ajoutée, modifiée, supprimée,
  restaurée ; groupe ajouté, renommé, supprimé ; vidage de corbeille…), la
  base est enregistrée. Le message devient par exemple « Entrée modifiée et
  enregistrée. » au lieu de « … Pensez à enregistrer. ».
- Le `*` du titre de fenêtre n'apparaît plus qu'en cas d'échec.
- La question « Enregistrer ? » ne sert plus que dans deux cas : une entrée en
  cours d'édition non validée, ou un enregistrement qui a échoué.
- Copie de sécurité `.bak` : **une par séance**. Elle est faite au premier
  enregistrement après l'ouverture (ou le déverrouillage) de la base, puis
  n'est plus touchée jusqu'à la fermeture / au verrouillage. Elle contient
  donc la base telle qu'elle était à l'ouverture.

## Objectifs / non-objectifs

- Objectif : aucune modification validée ne reste uniquement en mémoire.
- Objectif : aucune perte de sûreté de l'écriture actuelle (`.tmp`, `.bak`,
  renommage).
- Non-objectif : enregistrer une entrée en cours d'édition non validée.
- Non-objectif : enregistrement en arrière-plan (voir Approches).
- Anti-objectif : une `.bak` qui ne permettrait plus de revenir à l'état
  d'ouverture ; une erreur d'écriture silencieuse.

## Approches

1. **Enregistrement immédiat dans le fil de l'interface** — retenue.
   Appel de `Vault::save` juste après `apply_edit` (`src/app.rs`, branche
   `edit =>` de `handle_vault`). Simple, peu de code, la base sur disque est à
   jour dès que le message s'affiche, erreurs connues tout de suite.
   Coût : la fenêtre se fige le temps du calcul Argon2 (de l'ordre de 0,5 à
   1 s selon la base et la machine), juste après le clic.
2. Enregistrement en arrière-plan (fil séparé, copie de la base). Interface
   fluide, mais : attendre la fin avant de verrouiller/fermer, gérer les
   modifications rapprochées, erreurs signalées après coup, copie des secrets
   en mémoire. Beaucoup plus de code sur la partie la plus sensible. Écartée ;
   possible plus tard si la pause gêne.
3. Enregistrement différé de quelques secondes : figeages imprévisibles et
   fenêtre de perte. Écartée.

Choix de l'utilisateur : approche 1.

## Comportements décidés

- **Échec d'écriture** (disque plein, fichier verrouillé…) : la modification
  reste en mémoire, message d'erreur, `*` dans le titre, la question
  « Enregistrer ? » au verrouillage / à la fermeture continue de protéger.
- **Base KDBX 3** : rien n'est écrit tant que la conversion en KDBX 4 n'est
  pas acceptée. À la première modification, la question de conversion
  existante est proposée (comme aujourd'hui pour « Enregistrer »). Tant
  qu'elle est refusée, la base reste modifiée en mémoire (`*`).
- **« Enregistrer » et Ctrl+S restent**, pour relancer un enregistrement qui a
  échoué.
- **`.bak` par séance** : une séance = une instance de `Vault` (ouverture ou
  déverrouillage → verrouillage ou fermeture). `Vault` retient si la `.bak`
  de la séance est faite ; `replace_file` ne copie l'ancien fichier en `.bak`
  que la première fois. Si cette copie échoue, l'enregistrement échoue (comme
  aujourd'hui) et elle sera retentée au suivant.

## Laissé au constructeur

- Mesurer la durée réelle d'un enregistrement (base créée par Gest MDP et
  base KeePassXC) en début de travail, et la noter.
- Formulation exacte des messages.
- Tests : enregistrement après chaque type de modification, `.bak` faite une
  seule fois par séance puis refaite après verrouillage/déverrouillage,
  comportement en cas d'échec et pour une base KDBX 3.
- Mettre à jour README (Fonctionnalités, Sécurité, Limites connues : la
  limite sur le verrouillage automatique ne concerne plus que l'éditeur
  ouvert ou un échec), CHANGELOG (1.1.0), `ETAPES_DEVELOPPEMENT.txt`,
  version dans `Cargo.toml`.
