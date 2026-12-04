# little-box

**Version 0.1.0.031226** · Licence [MIT](LICENSE) · Windows 11

Une boîte à outils clavier légère et open source, pour remplacer les parties utiles
de PowerToys sans leur consommation.

> *A lightweight, open-source keyboard toolbox. First module: macOS-style
> press-and-hold accents. UI in English, French, Spanish, Portuguese and Arabic.*

## Pourquoi

Au repos, little-box tient dans **moins de 10 Mo de mémoire privée**, sans activité
processeur notable : aucune fenêtre ni WebView n'est chargée tant que vous n'ouvrez
pas les réglages.

## Module « Accents »

Maintenez une lettre : une fenêtre propose ses variantes près du curseur.

| Action | Effet |
|---|---|
| `1` à `9` (rangée du haut ou pavé numérique) | Remplace la lettre |
| `←` `→` puis `Entrée`, ou un clic | Remplace la lettre |
| `Échap` | Ferme la fenêtre |
| `Maj` ou `Verr. Maj` | Propose les majuscules |

Réglages :

- durée de maintien avant l'ouverture (200 à 1000 ms) ;
- fermeture automatique après 1 à 30 secondes (désactivée par défaut) ;
- taille de la fenêtre (75 à 200 %), avec aperçu en direct ;
- langues et leur ordre de priorité : français, latin étendu (comme macOS),
  espagnol, allemand, portugais, italien, polonais, tchèque, roumain, turc,
  langues nordiques ;
- applications exclues, désactivation en plein écran.

## Paramètres de l'application

Bouton en bas de la fenêtre.

- Langue de l'interface : celle de l'appareil, ou français, anglais, espagnol,
  portugais, arabe (de droite à gauche).
- Thème : automatique, clair ou sombre.
- À l'ouverture : afficher la fenêtre, ou rester dans les icônes de la zone de
  notification (par défaut ; le premier lancement affiche toujours la fenêtre).
- Démarrage avec l'ordinateur.

Les réglages s'ouvrent depuis l'icône de la zone de notification et sont enregistrés
dans `%APPDATA%\com.little-box.app\config.json`.

## Limites connues

- Les lettres qui ont des variantes ne se répètent plus quand on les maintient.
- Aucun effet dans les fenêtres lancées en administrateur (restriction de Windows).
- Les « suggestions de texte sur le clavier physique » de Windows peuvent recouvrir
  la fenêtre ; elles se désactivent dans les paramètres de saisie.
- Désactivez « Quick Accent » de PowerToys pour éviter les doublons.
- Windows uniquement pour l'instant. Linux (GNOME Wayland) est prévu.

## Installation depuis les sources

Prérequis : [Rust](https://rustup.rs), [Node.js](https://nodejs.org), [pnpm](https://pnpm.io)
et les [outils de compilation C++ de Microsoft](https://tauri.app/start/prerequisites/).

```powershell
pnpm install
```

```powershell
pnpm tauri dev
```

Installeur Windows (par utilisateur, sans droits administrateur), produit dans
`src-tauri/target/release/bundle/nsis` :

```powershell
pnpm tauri build
```

Le démarrage automatique enregistre le chemin de l'exécutable en cours : activez-le
depuis la version installée, pas depuis `pnpm tauri dev`.

## Contribuer

| Dossier | Contenu |
|---|---|
| `src-tauri/crates/lb-core` | Machine à états, tables d'accents, configuration (sans dépendance au système) |
| `src-tauri/crates/lb-win` | Hook clavier, injection, fenêtre Direct2D, position du curseur |
| `src-tauri/src` | Application Tauri : icône, réglages, menu traduit |
| `src`, `index.html` | Page des réglages (TypeScript sans framework) |
| `src/design-system.css` | Design system : monochrome « papier et encre » |

Tests, depuis `src-tauri` :

```powershell
cargo test --workspace
```

Essai de bout en bout : il prend le premier plan une trentaine de secondes, ne
touchez alors ni au clavier ni à la souris.

```powershell
cargo run -p lb-win --example selftest
```

**Ajouter une langue d'interface** : un dictionnaire dans `src/i18n.ts`, les textes
du menu dans `src-tauri/src/i18n.rs`, le code dans `SUPPORTED`
(`crates/lb-core/src/locale.rs`) et une option dans `index.html`. Les traductions
espagnole, portugaise et arabe gagneraient à être relues par des locuteurs natifs.

**Ajouter une langue d'accents** : une entrée dans
`crates/lb-core/src/accents/tables.rs`.

**Ajouter un module** : une tuile et une section dans `index.html`, un fichier dans
`src/modules`, une section dans la configuration.

## Feuille de route

Remappage des touches et test du clavier, historique du presse-papiers, lanceur
(fichiers, calculatrice, recherche web), optimisation de la barre des tâches,
portage Linux.
