# little-box : plan des prochains modules

Rédigé le 4 décembre 2026.

**État :** les étapes 1 à 6 sont implémentées sur la branche `feat/clavier`. Écarts
avec le plan :

- les dix sons sont synthétisés par le code, et l'utilisateur peut importer le sien ;
- la suspension du remappage passe par le menu de l'icône, sans raccourci de secours ;
- le presse-papiers ne garde pas les images, n'a ni recherche ni limite d'ancienneté ;
- le lanceur a son propre index (menu Démarrer et dossiers personnels ou choisis) ;
- les deux fenêtres flottantes utilisent la WebView, détruite à la fermeture.

Ajoutés en plus : apparence personnalisable et fenêtre des réglages adaptable.
L'étape 7 reste à faire.

À essayer au clavier (non testé : l'écran était verrouillé) : capture des copies,
collage depuis l'historique, raccourcis réels, saisie d'un raccourci, écoute des sons,
`cargo run -p lb-win --example selftest` après la réécriture des sons.

Les points marqués **[à vérifier]** n'ont pas été testés.

## Ordre

1. Socle clavier commun
2. Test du clavier
3. Sons mécaniques
4. Remappage des touches
5. Historique du presse-papiers
6. Lanceur
7. Barre des tâches

Les étapes 1 à 4 forment la priorité « Clavier ». L'ordre des étapes 5 à 7 reste
à confirmer.

## 1. Socle clavier commun

Aujourd'hui, `crates/lb-win/src/hook.rs` ne sert que les accents : le hook est
retiré quand ils sont désactivés ou quand l'application active est exclue. Il faut
un hook unique qui distribue chaque frappe dans cet ordre :

1. remappage (peut transformer la touche) ;
2. test du clavier (observe, uniquement quand sa page est active) ;
3. sons (observe) ;
4. accents (peut avaler la touche).

Le hook reste installé tant qu'au moins un module en a besoin. Chaque module garde
ses propres exclusions.

Point d'attention : le hook ignore les frappes marquées `inject::MAGIC`. Une touche
remappée doit porter une autre marque, sinon les accents ne la verraient pas.

## 2. Test du clavier

### Les trois états d'une touche

| État | Quand | Rendu proposé (monochrome) |
|---|---|---|
| Initiale | Jamais pressée | Fond papier, contour fin |
| Pressée | Tant qu'elle est maintenue | Fond encre, texte inversé, touche enfoncée |
| Testée | Relâchée au moins une fois | Fond gris, contour encre |

Un bouton « Réinitialiser » remet tout à l'état initial. Un compteur indique le
nombre de touches testées sur le total.

### Historique

Liste des dernières frappes, la plus récente en haut : nom de la touche, scancode,
durée de maintien, heure. Limite : 200 entrées, gardées en mémoire seulement.
**L'historique n'est jamais écrit sur le disque**, car il peut contenir un mot de
passe.

### Reconnaître toutes les touches

- Les frappes viennent du hook natif, pas de la page web : celle-ci ne reçoit pas
  `Windows`, `Impr. écran` ni `Alt+Tab`.
- Une touche est identifiée par son scancode et son drapeau « étendu », ce qui
  distingue gauche et droite ainsi que le pavé numérique.
- Les étiquettes suivent la disposition active (le clavier actuel est en QWERTY US).
- Dessins proposés : 100 %, 80 %, portable ; formes ANSI et ISO.
- Pendant le test, `Windows` et `Alt+Tab` sont bloqués pour ne pas quitter la page.
  Le blocage cesse dès que la fenêtre perd le premier plan.
- Une touche absente du dessin s'affiche dans une zone « Autres touches ».

Impossible à détecter : `Fn` (gérée par le clavier lui-même) et la séquence
`Ctrl+Alt+Suppr` (réservée par Windows).

## 3. Sons mécaniques

- Dix sons au choix, avec écoute avant application. Le son choisi s'applique à
  toute la frappe, dans toutes les applications.
- Réglages : activer, volume, son au relâchement, applications exclues.
- Pas de répétition sonore quand une touche reste enfoncée.
- Lecture native à faible latence (WASAPI ou XAudio2), sans WebView. Le flux audio
  s'arrête après quelques secondes de silence pour ne rien consommer au repos.

Origine des dix sons (à choisir avant l'étape) :

| Option | Pour | Contre |
|---|---|---|
| Enregistrements sous licence CC0 | Réalistes | Fichiers à trouver et à vérifier un par un |
| Synthèse par le code | Aucun fichier ni licence | Moins réaliste |

Le projet étant open source sous MIT, aucun son sans licence claire.

## 4. Remappage des touches

- Une liste de règles : touche d'origine → autre touche, raccourci, ou désactivée.
- Saisie d'une règle en appuyant sur la touche voulue.
- Un interrupteur général et un raccourci de secours qui suspend toutes les règles.
- Refus des règles qui rendraient impossible de cliquer sur « désactiver ».
- Sans effet dans les fenêtres lancées en administrateur et sur l'écran
  `Ctrl+Alt+Suppr`.

## 5. Historique du presse-papiers

- Texte, images et fichiers copiés.
- Raccourci qui ouvre la liste près du curseur ; recherche, épinglage, suppression.
- Écoute par `AddClipboardFormatListener`, sans interrogation périodique.
- Les contenus que les gestionnaires de mots de passe marquent comme exclus ne sont
  pas enregistrés.
- Stockage local, limite de taille et d'ancienneté, bouton « Tout effacer ».

## 6. Lanceur

- Un champ unique ouvert par un raccourci (par exemple `Alt+Espace`).
- Calculatrice : le résultat s'affiche pendant la saisie.
- Recherche Google : ouvre le navigateur par défaut.
- Applications et fichiers.

La recherche instantanée d'Everything repose sur la lecture de la table NTFS, qui
demande les droits administrateur. Choix à faire avant l'étape :

| Option | Pour | Contre |
|---|---|---|
| Interroger Everything s'il est installé | Très rapide, peu de code | Dépend d'un autre logiciel |
| Index propre, dossiers choisis | Sans droits ni dépendance | Pas tout le disque |
| Service administrateur lisant NTFS | Comparable à Everything | Bien plus lourd à écrire et à installer |

## 7. Barre des tâches

Demande : repenser le groupe des trois icônes (Wi-Fi, volume et, selon notre
lecture, batterie) et la zone des notifications.

Windows 11 ne permet pas de modifier ces panneaux par une interface officielle.
Les outils qui le font injectent du code dans `explorer.exe` : fragile à chaque mise
à jour et souvent signalé par les antivirus.

**Proposition :** un panneau little-box, ouvert par un raccourci ou par son icône,
sans toucher à `explorer.exe`.

```
┌──────────────────────────────┐
│ 22:14        ven. 4 décembre │
├──────────────────────────────┤
│ Wi-Fi     Maison       ▂▄▆   │
│ Volume    ──────●────  64 %  │
│  └ par application      ▸    │
│ Batterie  ████████░░   82 %  │
│           environ 3 h 10     │
├──────────────────────────────┤
│ Notifications     [effacer]  │
│  Courrier · 2 nouveaux       │
│  Agenda · réunion à 9 h      │
└──────────────────────────────┘
```

- Fenêtre native, créée à l'ouverture et détruite à la fermeture.
- Volume par application et par sortie audio en un clic.
- La lecture des notifications des autres applications demande peut-être un paquet
  MSIX **[à vérifier]**. Sans cela, le panneau se limite à l'heure, au Wi-Fi, au
  volume et à la batterie.

## Contraintes communes

- Au repos, rester proche de la consommation actuelle (environ 7 Mo privés).
- Un module désactivé ne consomme rien.
- Chaque module : une tuile, une section dans la configuration, ses traductions
  (français, anglais, espagnol, portugais, arabe) et ses tests.
