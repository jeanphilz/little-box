# little-box

**Version 0.1.0.031226** · Licence [MIT](LICENSE) · Windows 11

Une boîte à outils légère et open source, pour remplacer les parties utiles
de PowerToys sans leur consommation.

> *A lightweight, open-source keyboard toolbox. First module: macOS-style
> press-and-hold accents. UI in English, French, Spanish, Portuguese and Arabic.*

## Pourquoi

Au repos, little-box tient dans **moins de 10 Mo de mémoire privée**, sans activité
processeur notable : aucune fenêtre ni WebView n'est chargée tant que vous n'ouvrez
pas les réglages. La première ouverture du lanceur construit un index qui reste en
mémoire (environ 30 Mo au total sur la machine d'essai).

## Accueil

Les modules sont rangés en deux familles, « Clavier » et « Outils ». Sous chaque tuile :
l'interrupteur du module et son raccourci ou son réglage principal. Un ⚠ signale un
raccourci refusé par Windows. Chaque page suit le même ordre : activation,
comportement, apparence, exclusions, essai.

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

## Module « Test clavier »

Le clavier est dessiné à l'écran (ANSI ou ISO, avec ou sans pavé numérique) et chaque
touche a trois états : jamais pressée, pressée, déjà testée. Un historique garde les
200 dernières frappes avec leur durée, en mémoire seulement.

Pendant le test, les touches sont interceptées : `Win`, `Tab` ou `Impr. écran`
n'agissent pas tant que la fenêtre est au premier plan. La souris permet de quitter
la page. `Fn` et `Ctrl+Alt+Suppr` ne peuvent pas être détectées.

## Module « Sons »

Dix sons de clavier mécanique joués à chaque frappe, avec volume, son au
relâchement et applications silencieuses. Les sons sont calculés par le code : aucun
fichier audio n'est distribué. Désactivé par défaut.

Vous pouvez aussi importer votre propre fichier audio : choisissez le début et la fin
sur la forme d'onde (deux secondes au plus), écoutez, puis appliquez.

## Module « Remappage »

Une touche peut en envoyer une autre, un raccourci (quatre touches au plus), ou rien.
Le menu de l'icône permet de suspendre toutes les règles. Sans effet dans les
fenêtres lancées en administrateur.

## Module « Presse-papiers »

`Alt+Maj+V` ouvre l'historique près du pointeur (raccourci modifiable).

| Action | Effet |
|---|---|
| `↑` `↓` puis `Entrée`, ou un clic | Colle l'élément dans la fenêtre précédente |
| `Ctrl+P` ou 📌 | Épingle ou désépingle |
| `Suppr` ou ✕ | Supprime |
| « Effacer tout » | Vide l'historique, sauf les éléments épinglés |
| `Échap` | Ferme |

Textes et fichiers sont gardés, pas encore les images. L'historique reste en mémoire ;
seuls les éléments épinglés sont écrits sur le disque. Les contenus que les
gestionnaires de mots de passe marquent comme exclus sont ignorés.

## Module « Lanceur »

`Alt+Espace` ouvre un champ unique (raccourci modifiable) : applications du menu
Démarrer, fichiers et dossiers, calculatrice, recherche Google.

| Action | Effet |
|---|---|
| `Entrée` | Ouvre, ou copie le résultat d'un calcul |
| `Maj+Entrée` | Montre le fichier dans l'Explorateur |
| `Échap` | Ferme |

La recherche porte sur les noms, dans Bureau, Documents, Téléchargements, Images,
Musique et Vidéos, ou dans les dossiers que vous indiquez. Ce n'est pas tout le disque
comme Everything.

## Paramètres de l'application

Bouton en bas de la fenêtre.

- Langue de l'interface : celle de l'appareil, ou français, anglais, espagnol,
  portugais, arabe (de droite à gauche).
- Thème : automatique, clair ou sombre.
- Apparence : style « croquis » ou « simple », couleur d'accent, taille de l'interface
  (80 à 140 %). La fenêtre peut être réduite : la barre latérale passe alors en haut.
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
- `Win+V` et les raccourcis déjà pris par un autre programme sont refusés ; la page
  du module le signale.
- Les applications du Microsoft Store sans raccourci dans le menu Démarrer
  n'apparaissent pas dans le lanceur.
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
| `src-tauri/crates/lb-core` | Accents, remappage, sons, historique, calcul, recherche et configuration (sans dépendance au système) |
| `src-tauri/crates/lb-win` | Hook clavier, injection, audio XAudio2, presse-papiers, raccourcis globaux, fenêtre Direct2D |
| `src-tauri/src` | Application Tauri : icône, réglages, fenêtres flottantes, index des fichiers, menu traduit |
| `src`, `index.html`, `popup.html` | Réglages et fenêtres flottantes (TypeScript sans framework) |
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

**Ajouter un module** : une tuile (dans sa famille) et une section dans `index.html`,
un fichier dans `src/modules`, sa carte dans `src/modules/dashboard.ts`, une section dans
la configuration.

## Feuille de route

Images dans le presse-papiers, optimisation de la barre des tâches, portage Linux.
Détails dans
[docs/plan-modules.md](docs/plan-modules.md).
