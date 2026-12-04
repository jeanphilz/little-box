# little-box

**Version 0.1.0.031226** · Licence [MIT](LICENSE) · Windows 11 · Linux (première version, à tester)

Une boîte à outils légère et open source, pour remplacer les parties utiles
de PowerToys sans leur consommation.

> *A lightweight, open-source toolbox: press-and-hold accents, key tester, key sounds,
> remapping, clipboard history, launcher, disk space and memory. UI in English, French,
> Spanish, Portuguese and Arabic.*

## Pourquoi

Au repos, little-box tient dans **moins de 10 Mo de mémoire privée**, sans activité
processeur notable : aucune fenêtre ni WebView n'est chargée tant que vous n'ouvrez
pas les réglages. La première ouverture du lanceur construit un index qui reste en
mémoire (environ 30 Mo au total sur la machine d'essai).

## La fenêtre

Un menu à gauche range les modules en trois familles : « Clavier », « Outils » et
« Système ». L'accueil montre pour chacun son rôle, son interrupteur et son réglage
principal ; la version est affichée en tête du menu. Dans chaque page, les options
sont repliées sous des titres précis.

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
- **caractères ajoutés au maintien** (par exemple `@ # < >`) sur la touche de votre
  choix, pour une disposition de clavier Windows ou pour toutes ;
- programmes où les accents sont désactivés (choisis parmi les programmes ouverts ou
  avec « Parcourir »), désactivation en plein écran.

## Module « Test clavier »

Le clavier est dessiné à l'écran (ANSI ou ISO, avec ou sans pavé numérique) et chaque
touche a trois états : jamais pressée, pressée, déjà testée. Un historique garde les
200 dernières frappes avec leur durée, en mémoire seulement.

Pendant le test, les touches sont interceptées : `Win`, `Tab` ou `Impr. écran`
n'agissent pas tant que la fenêtre est au premier plan. La souris permet de quitter
la page. `Fn` et `Ctrl+Alt+Suppr` ne peuvent pas être détectées.

## Module « Sons »

Dix sons de clavier mécanique joués à chaque frappe, avec volume, son au
relâchement et programmes silencieux. Les sons sont calculés par le code : aucun
fichier audio n'est distribué. Désactivé par défaut.

Vous pouvez aussi importer votre propre fichier audio : choisissez le début et la fin
sur la forme d'onde (deux secondes au plus), écoutez, puis appliquez.

## Module « Remappage »

Une touche peut en envoyer une autre, un raccourci (quatre touches au plus), ou rien.
Un clavier dessiné montre les touches remappées et leur destination ; un clic choisit
la touche. Le menu de l'icône permet de suspendre toutes les règles. Sans effet dans
les fenêtres lancées en administrateur.

## Module « Presse-papiers »

`Alt+Maj+V` ouvre l'historique près du pointeur (raccourci modifiable).

| Action | Effet |
|---|---|
| `↑` `↓` puis `Entrée`, ou un clic | Colle l'élément dans la fenêtre précédente |
| `Ctrl+P` ou 📌 | Épingle ou désépingle |
| `Suppr` ou ✕ | Supprime |
| « Effacer tout » | Vide l'historique, sauf les éléments épinglés |
| `Échap` | Ferme |

Textes, images et fichiers sont gardés (images : 10 Mo au plus chacune, 100 Mo au
total, désactivables). L'historique reste en mémoire ; seuls les éléments épinglés sont
écrits sur le disque. Les contenus que les gestionnaires de mots de passe marquent
comme exclus sont ignorés.

## Module « Lanceur »

`Alt+Espace` (`Ctrl+Alt+Espace` sous Linux) ouvre une barre compacte, raccourci
modifiable, qui se déplie avec les résultats : applications, fichiers et dossiers,
calculatrice, recherche Google.

| Action | Effet |
|---|---|
| `Entrée` | Ouvre, ou copie le résultat d'un calcul |
| `Maj+Entrée` | Montre le fichier dans son dossier |
| `Échap` | Ferme |

Au démarrage, il reste réduit dans les icônes cachées ; décochez l'option pour qu'une
barre compacte s'affiche. La recherche porte sur les noms, dans Bureau, Documents,
Téléchargements, Images, Musique et Vidéos, ou dans les dossiers que vous indiquez.
Ce n'est pas tout le disque comme Everything.

## Module « Espace disque »

Dans l'esprit de WinDirStat : analyse d'un disque, de votre dossier personnel ou d'un
dossier choisi, avec progression et annulation. Contenu trié par taille, carte
proportionnelle, types de fichiers et plus gros fichiers. Vous pouvez montrer un
élément dans l'Explorateur ou l'**envoyer à la Corbeille** après confirmation ; les
racines et les dossiers système sont refusés.

Les liens ne sont pas suivis et les fichiers cloud non téléchargés ne sont pas comptés.
Sans droits administrateur, les dossiers protégés manquent et un grand disque prend
quelques minutes.

## Module « Mémoire »

Les applications triées par mémoire consommée, avec leurs processus : **Pause**,
**Reprendre**, **Efficacité** (priorité réduite, sous Windows) et **Fermer**
(proprement, jamais de force). Un **profil petit PC** met en pause les applications choisies et arrête les
services choisis, d'un bouton ou depuis le menu de l'icône.

La pause libère le processeur et laisse Windows récupérer une partie de la mémoire ;
seule la fermeture la libère entièrement.

- Jamais touchés : système, Explorateur, son, antivirus, application au premier plan,
  little-box et outils clavier (PowerToys, AutoHotkey).
- Les applications en pause reprennent quand little-box se ferme, même s'il plante.
- Services proposés, et aucun autre : indexation de la recherche, SysMain,
  diagnostics, impression, Xbox, cartes hors connexion. Ils sont arrêtés sans changer
  leur démarrage, avec autorisation administrateur ; un redémarrage remet tout en état.

## Raccourcis

little-box passe avant Windows : `Win+V`, `Win+S`… peuvent lui être attribués.
`Win+L` et `Ctrl+Alt+Suppr` restent à Windows.

## Paramètres de l'application

Bouton en bas du menu.

- Langue de l'interface : celle de l'appareil, ou français, anglais, espagnol,
  portugais, arabe (de droite à gauche).
- Thème : automatique, clair ou sombre.
- Apparence : style « croquis » ou « simple », couleur d'accent, taille de l'interface
  (80 à 140 %).
- Au lancement : afficher la fenêtre, ou rester dans les icônes cachées (par défaut ;
  le premier lancement affiche toujours la fenêtre).
- En fermant la fenêtre : rester dans les icônes cachées (par défaut) ou quitter.
- Démarrage avec l'ordinateur.
- Réglages de Windows : couper les suggestions de texte au clavier et l'historique
  `Win+V`. L'ancienne valeur est notée et remise si vous décochez ou désinstallez.

Les réglages s'ouvrent depuis l'icône de la zone de notification et sont enregistrés
dans `%APPDATA%\com.little-box.app\config.json`.

## Linux

Première version, pour des testeurs : Ubuntu 22.04 et plus récent (et proches), en
paquet `.deb` ou AppImage. Presse-papiers, lanceur, espace disque et mémoire ; **pas
encore les modules clavier**. Sous Wayland, plusieurs fonctions sont réduites et la
fenêtre le signale. Voir le [guide des testeurs](docs/linux-testeurs.md).

## Limites connues

- Les lettres qui ont des variantes ne se répètent plus quand on les maintient.
- Aucun effet dans les fenêtres lancées en administrateur (restriction de Windows).
- Désactivez « Quick Accent » de PowerToys pour éviter les doublons.
- Les applications du Microsoft Store sans raccourci dans le menu Démarrer
  n'apparaissent pas dans le lanceur.
- L'installateur n'est pas encore signé : Windows peut avertir au lancement.

## Installation depuis les sources

Prérequis : [Rust](https://rustup.rs), [Node.js](https://nodejs.org), [pnpm](https://pnpm.io)
et les [outils de compilation C++ de Microsoft](https://tauri.app/start/prerequisites/).

```powershell
pnpm install
```

```powershell
pnpm tauri dev
```

Les versions de développement ont leurs propres réglages
(`com.little-box.app.dev`).

Installeur Windows (par utilisateur, sans droits administrateur), produit dans
`src-tauri/target/release/bundle/nsis` :

```powershell
pnpm tauri build
```

Le démarrage automatique enregistre le chemin de l'exécutable en cours : activez-le
depuis la version installée, pas depuis `pnpm tauri dev`.

Linux se construit avec Docker, à partir de `docker/linux.Dockerfile` (Ubuntu 22.04) :

```powershell
docker build -f docker/linux.Dockerfile -t little-box-linux docker
```

```powershell
docker run --rm -v "${PWD}:/src:ro" little-box-linux sh /src/docker/linux.sh sh -c "pnpm build && cd src-tauri && cargo test --workspace"
```

## Contribuer

| Dossier | Contenu |
|---|---|
| `src-tauri/crates/lb-core` | Accents, remappage, sons, historique, calcul, recherche, disque, mémoire et configuration (sans dépendance au système) |
| `src-tauri/crates/lb-win` | Windows : hook clavier, injection, audio XAudio2, presse-papiers, raccourcis, fenêtre Direct2D, Corbeille, processus, services |
| `src-tauri/crates/lb-linux` | Linux : presse-papiers, raccourcis X11, applications, Corbeille, processus, services |
| `src-tauri/src` | Application Tauri : icône, réglages, fenêtres flottantes, index des fichiers, menu traduit |
| `src`, `index.html`, `popup.html` | Réglages et fenêtres flottantes (TypeScript sans framework) |
| `src/design-system.css` | Design system : monochrome « papier et encre » |

Tests, depuis `src-tauri` :

```powershell
cargo test --workspace
```

Essai de bout en bout sous Windows : il prend le premier plan une trentaine de
secondes, ne touchez alors ni au clavier ni à la souris.

```powershell
cargo run -p lb-win --example selftest
```

Essai de bout en bout sous Linux, sur un serveur X virtuel :

```powershell
docker run --rm -v "${PWD}:/src:ro" little-box-linux sh /src/docker/linux.sh sh docker/essais-x11.sh
```

**Ajouter une langue d'interface** : un dictionnaire dans `src/i18n.ts`, les textes
du menu dans `src-tauri/src/i18n.rs`, le code dans `SUPPORTED`
(`crates/lb-core/src/locale.rs`) et une option dans `index.html`. Les traductions
espagnole, portugaise et arabe gagneraient à être relues par des locuteurs natifs.

**Ajouter une langue d'accents** : une entrée dans
`crates/lb-core/src/accents/tables.rs`.

**Ajouter un module** : une entrée du menu et une section dans `index.html`, un fichier
dans `src/modules`, sa carte dans `src/modules/dashboard.ts`, une section dans la
configuration.

## Feuille de route

Installateur Windows aux couleurs de l'application et version signée, modules clavier
sous Linux, optimisation de la barre des tâches. Voir aussi
[docs/plan-modules.md](docs/plan-modules.md).
