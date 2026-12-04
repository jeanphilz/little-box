# Comment PowerToys organise ses réglages, comparé à little-box

Relevé le 4 décembre 2026 : documentation Microsoft, code source de
`microsoft/PowerToys` (branche `main`) et réglages d'un PowerToys 0.102 installé.

## 1. L'interface

| Sujet | PowerToys | little-box |
|---|---|---|
| Navigation | Barre latérale : Accueil, Général, puis des groupes repliables (System Tools, Windowing & Layouts, Input/Output, File Management, Advanced) | Grille de tuiles, puis rail d'icônes à plat |
| Accueil | Tableau de bord : tous les modules avec leur état, aperçu des raccourcis, conflits de raccourcis, accès rapides | Six tuiles, sans état ni raccourci |
| Recherche | Champ dans la barre de titre (`Ctrl+F`) | Aucune |
| Page d'un module | En-tête, interrupteur d'activation en haut, puis des groupes de cartes, certaines dépliables ; liens vers la documentation | Titre, description, panneaux |
| Saisie d'un raccourci | Composant commun, avec avertissement de conflit | Bouton commun (`hotkey.ts`), message si Windows refuse |

Pages « Général » : PowerToys y met les mises à jour, le démarrage et le mode
administrateur, la langue et le thème, la sauvegarde des réglages, le diagnostic.
little-box y met la langue, le thème, l'apparence, le démarrage et la version.

## 2. Les réglages, module par module

### Accents (Quick Accent)

| Groupe PowerToys | Réglages PowerToys | Chez little-box |
|---|---|---|
| Activation | Touche d'activation : flèches, espace, les deux (défaut), ou maintien de la lettre ; durée ; ignoré en mode jeu | Maintien seulement (200 à 1000 ms) ; plein écran |
| Langues | Boîte de dialogue à choix multiple, guide des caractères | Liste ordonnée par priorité |
| Barre | 9 positions, code et nom Unicode, tri par fréquence d'usage, sélection depuis la gauche | Près du curseur ; taille de 75 à 200 % avec aperçu |
| Comportement | Délai de saisie (300 ms), applications exclues | Fermeture automatique, applications exclues |

### Remappage (Keyboard Manager)

| PowerToys | little-box |
|---|---|
| Touche vers touche, raccourci ou texte | Touche vers touche, raccourci ou rien |
| Raccourci vers touche, raccourci, texte, lancement d'application ou adresse | Non |
| Raccourci limité à une application | Non |
| Avertit quand une touche n'est plus accessible (« orphaned key ») | Non |
| Raccourcis pour activer le module et ouvrir l'éditeur | Suspension par le menu de l'icône |
| Raccourci : commence par un modificateur, 4 touches au plus (5 avec accord) | 4 touches au plus |

### Lanceur (PowerToys Run et Command Palette)

| PowerToys Run | little-box |
|---|---|
| `Alt+Espace`, ignoré en plein écran (option) | `Alt+Espace` |
| Nombre de résultats, effacer la saisie à l'ouverture, délai de recherche | 8 résultats, fixe |
| Écran d'affichage : curseur, principal ou fenêtre active | Écran du curseur |
| Extensions activables une par une, avec préfixe : `=` calcul, `.` programmes, `??` web, `>` commandes, `%%` unités, `$` paramètres Windows, `<` fenêtres | Applications, fichiers, calcul et web, sans préfixe |
| Ordre ajusté selon les choix passés | Ordre selon la correspondance du nom, sans mémoire des choix |

Command Palette, son successeur (`Win+Alt+Espace`), sépare ses réglages en
« Général », « Personnalisation » et « Disposition », avec éléments récents et épinglés.

### Presse-papiers (Advanced Paste)

PowerToys n'a pas d'historique propre : Advanced Paste (`Win+Maj+V`) transforme le
contenu collé (texte brut, Markdown, JSON, fichier, texte d'une image, actions avec IA)
et peut afficher l'historique de Windows. little-box garde son propre historique.

À savoir : un texte collé depuis l'historique de little-box perd sa mise en forme, car
seul le texte brut est conservé.

### Test du clavier et sons

PowerToys n'a pas d'équivalent.

## 3. La logique

| Sujet | PowerToys | little-box |
|---|---|---|
| Processus | Un programme principal (`PowerToys.exe`) avec l'icône ; les réglages dans un processus séparé, reliés par des canaux nommés échangeant du JSON | Un seul processus ; la fenêtre des réglages est créée à la demande |
| Contrat d'un module | Une DLL avec une interface commune : `enable`, `disable`, `get_config`, `set_config`, `get_hotkeys`, `on_hotkey` | Pas de contrat commun : `settings::update` appelle chaque partie directement |
| Configuration | `settings.json` général (dont la liste activé/désactivé), puis un dossier par module | Un `config.json` avec une section par module, valeurs ramenées dans leurs bornes |
| Raccourcis | Gérés au centre par le programme principal, avec un seul hook clavier partagé | Un seul hook partagé ; `RegisterHotKey` pour les deux fenêtres |
| Module désactivé | Sa DLL n'est pas chargée au démarrage | Hook retiré s'il ne sert à rien ; index construit à la première ouverture |

## 4. Ce que nous pourrions reprendre

Les propositions 1 à 3 ont été appliquées le 4 décembre 2026, après ce relevé : les
tableaux des sections 1 à 3 décrivent little-box tel qu'il était avant.

| Priorité | Proposition | Effort |
|---|---|---|
| 1 | Accueil en tableau de bord : état, interrupteur et raccourci sur chaque tuile | Petit |
| 2 | Même ordre sur chaque page : activation, comportement, apparence, exclusions, essai | Petit |
| 3 | Deux groupes dans le rail : Clavier (accents, test, sons, remappage) et Outils (presse-papiers, lanceur) | Petit |
| 4 | Un contrat commun des modules (trait Rust et liste côté interface) : ajouter un module touche moins de fichiers | Moyen |
| 5 | Table centrale des raccourcis avec détection des conflits, remappage compris | Moyen |
| 6 | Remappage : avertissement de touche devenue inaccessible, raccourci de suspension | Petit |
| 7 | Lanceur : nombre de résultats, préfixes, ignoré en plein écran, ordre selon l'usage | Moyen |
| 8 | Accents : choix de la touche d'activation et de la position | Moyen |

À ne pas copier : la découpe en DLL et en plusieurs processus, la télémétrie, les
stratégies d'entreprise. Pour six modules, cela coûterait de la mémoire et du code sans
bénéfice. Une recherche dans les réglages n'est pas utile à cette taille.

## Sources et limites

- <https://learn.microsoft.com/en-us/windows/powertoys/> : pages `general`,
  `quick-accent`, `keyboard-manager`, `run`, `command-palette`, `advanced-paste`.
- <https://github.com/microsoft/PowerToys> : `ShellPage.xaml`, `DashboardPage.xaml`,
  `GeneralPage.xaml`, les pages XAML des modules ci-dessus,
  `powertoy_module_interface.h`, `doc/devdocs/core/runner.md`.
- L'interface de PowerToys n'a pas été observée à l'écran : sa structure est déduite du
  code, et les libellés français des groupes n'ont pas été relevés.
