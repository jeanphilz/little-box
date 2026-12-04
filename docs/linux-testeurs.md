# little-box sous Linux : guide des testeurs

Première version Linux. Elle a été compilée et ses fonctions essayées dans un
conteneur, **jamais sur un vrai bureau** : vos retours sont les premiers.

Visée : Ubuntu 22.04 et plus récent, et ses proches (Linux Mint, Pop!_OS…),
processeur 64 bits (x86-64).

## Ce qu'elle contient

Presse-papiers, lanceur, espace disque et mémoire. **Pas encore les modules
clavier** (accents, test, sons, remappage).

## Installer

Paquet Debian (conseillé) :

```sh
sudo apt install ./little-box_0.1.0_amd64.deb
```

Ou l'AppImage, sans installation (il faut `libfuse2`, ou `libfuse2t64` sur Ubuntu
24.04) :

```sh
sudo apt install libfuse2
chmod +x little-box_0.1.0_amd64.AppImage
./little-box_0.1.0_amd64.AppImage
```

Lancez-la depuis un terminal pour vos essais : les messages d'erreur s'y affichent.

## Les raccourcis

| Fenêtre | Raccourci par défaut |
|---|---|
| Presse-papiers | `Alt+Maj+V` |
| Lanceur | `Ctrl+Alt+Espace` (`Alt+Espace` sert au système) |

Ils se changent dans la page de chaque module. Un ⚠ signale un raccourci déjà pris.

## Wayland ou X11 ?

```sh
echo $XDG_SESSION_TYPE
```

Ubuntu ouvre le plus souvent une session `wayland`. little-box y fait moins de choses :

| | X11 | Wayland |
|---|---|---|
| Raccourcis | pris par little-box | à créer dans les réglages du système |
| Collage depuis l'historique | automatique | `Ctrl+V` à la main |
| Historique du presse-papiers | complet | des copies peuvent manquer |
| Fermer une application (Mémoire) | oui | non |
| Profil mémoire depuis l'icône | oui | non, depuis la fenêtre |

Sous Wayland, créez les raccourcis dans **Paramètres → Clavier → Voir et personnaliser
les raccourcis → Raccourcis personnalisés**, avec les commandes affichées sur les
pages « Presse-papiers » et « Lanceur » :

```sh
little-box --clipboard
little-box --launcher
```

(avec l'AppImage, c'est le chemin complet du fichier).

L'écran de connexion permet souvent de choisir une session « Ubuntu on Xorg » pour
comparer.

## L'icône

little-box vit dans la zone de notification. Ubuntu l'affiche d'origine ; d'autres
bureaux GNOME demandent l'extension « AppIndicator ». Sans icône, relancez little-box :
cela rouvre sa fenêtre.

## Points à vérifier

Cochez ce qui marche, notez ce qui ne marche pas.

**Général**

- [ ] La fenêtre s'ouvre, texte lisible, thème clair et sombre.
- [ ] L'icône apparaît ; son menu ouvre les réglages et quitte.
- [ ] « Démarrer avec l'ordinateur » fonctionne après une reconnexion.

**Presse-papiers**

- [ ] Texte, image (capture d'écran) et fichiers copiés apparaissent.
- [ ] Choisir un élément le recolle (ou le copie, sous Wayland).
- [ ] Les fichiers recopiés se collent bien dans le gestionnaire de fichiers.
- [ ] Un mot de passe copié depuis KeePassXC n'apparaît **pas**.

**Lanceur**

- [ ] Le raccourci ouvre la barre et elle prend le clavier.
- [ ] Les applications, vos fichiers, un calcul et la recherche web répondent.
- [ ] Une application ouverte par le lanceur reste ouverte après avoir quitté
      little-box.

**Espace disque**

- [ ] L'analyse de votre dossier personnel se termine, tailles cohérentes avec
      l'outil « Analyseur d'utilisation des disques ».
- [ ] « Montrer dans le gestionnaire de fichiers » ouvre le bon dossier.
- [ ] « Envoyer à la Corbeille » : le fichier s'y trouve et peut être restauré.
      Essayez sur un fichier sans importance.

**Mémoire**

Enregistrez votre travail avant ces essais.

- [ ] La liste montre vos applications, avec des noms lisibles, et aucun élément du
      bureau lui-même.
- [ ] Pause puis Reprendre sur une application sans importance.
- [ ] Quitter little-box remet en marche les applications en pause.
- [ ] Même chose si vous tuez little-box (`pkill -x little-box`).
- [ ] (X11) « Fermer » ferme proprement l'application.
- [ ] Arrêter un service demande votre mot de passe ; le refuser ne change rien.

## Signaler un problème

À la personne qui vous a transmis le paquet, avec : la distribution et sa version,
`wayland` ou `x11`, ce que vous avez fait, ce qui s'est passé, et les messages du
terminal.

## Désinstaller

```sh
sudo apt remove little-box
```

Les réglages restent dans `~/.config/com.little-box.app/` ; supprimez ce dossier pour
repartir de zéro.
