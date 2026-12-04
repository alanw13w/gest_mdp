# Journal des versions

## 1.1.0 — 4 décembre 2026

### Enregistrement automatique

- Chaque modification validée (entrée ajoutée, modifiée, supprimée ou
  restaurée, groupe, corbeille vidée) est écrite sur le disque aussitôt.
  Plus besoin de « Enregistrer » ; le bouton et Ctrl+S restent pour
  réessayer après un échec.
- La copie `.bak` est faite une seule fois par séance : elle garde la base
  telle qu'elle était à l'ouverture ou au déverrouillage.
- Si l'écriture échoue, la modification reste en mémoire, un message
  l'indique et la question « Enregistrer ? » protège toujours à la
  fermeture et au verrouillage.
- Base KDBX 3 : rien n'est écrit avant la conversion en KDBX 4, proposée à
  la première modification (une seule fois par séance).
- La fenêtre se fige un instant à chaque enregistrement (~0,3 s mesurées
  avec les réglages Argon2 de Gest MDP).

## 1.0.0 — 3 décembre 2026

Première version complète. Le détail de la construction, étape par étape,
est dans `ETAPES_DEVELOPPEMENT.txt`.

### Bases KeePass (.kdbx)

- Ouvrir une base KDBX 3.1 ou 4, en créer une nouvelle (KDBX 4, Argon2id).
- Enregistrement sûr : `.tmp`, copie `.bak`, puis remplacement.
- Conversion KDBX 3 -> KDBX 4 après confirmation : la base convertie est
  relue et comparée à la base ouverte, l'original est gardé à côté.
- Tout ce que l'application n'affiche pas (champs personnalisés, pièces
  jointes, icônes…) est conservé : la base reste lisible par KeePassXC.
- Les 5 dernières bases ouvertes, la dernière présélectionnée.

### Consultation et modification

- Arborescence des groupes, liste des entrées, détail d'une entrée.
- Recherche dans toutes les entrées (titre, utilisateur, URL).
- Ajouter, modifier, supprimer des entrées et des groupes ; corbeille
  compatible KeePass.
- Historique des versions d'une entrée : date, champs changés, ancien mot
  de passe à afficher ou copier, « Restaurer ».
- Générateur de mots de passe (longueur, types de caractères) et jauge de
  robustesse.

### Sécurité et confort

- Presse-papiers effacé après 20 s, exclu de l'historique Win+V.
- Verrouillage automatique après 5 minutes d'inactivité.
- Question « Enregistrer ? » avant de verrouiller ou de fermer s'il reste
  des modifications, y compris une entrée en cours d'édition.
- Secrets effacés de la mémoire (`zeroize`), jamais dans un message.
- Site d'une entrée cliquable seulement pour une adresse web.
- Thème clair / sombre, raccourcis clavier, police Atkinson Hyperlegible.
- Un seul exécutable Windows, sans DLL à installer, avec son icône et ses
  informations de version.

### Installation

- Assistant d'installation Windows (`Gest-MDP-setup.exe`, Inno Setup) :
  pour soi seul ou pour tous, raccourcis, désinstalleur.

### Limites connues

Voir la section « Limites connues » du README (fichier-clé, TOTP, pièces
jointes non gérées ; ordre de l'historique dans le fichier…).
