# Microsoft Store

The Store signs the packages that it distributes: nothing to buy, and no
SmartScreen warning for those who install from it. The installer of the website is
another file: see [code signing](code-signing.md).

## Once: account and name

1. Open <https://storedeveloper.microsoft.com>, choose **Individual developer**
   (free) and check your identity with a document and a selfie.
2. In [Partner Center](https://aka.ms/submitwindowsapp), create an **MSIX or PWA
   app** and reserve the name.
3. Open **Product identity** and copy its values to the variables of the repository
   (Settings > Secrets and variables > Actions > **Variables**). They are public.

| Variable | Value in Partner Center |
|---|---|
| `STORE_IDENTITY_NAME` | Package/Identity/Name |
| `STORE_PUBLISHER` | Package/Identity/Publisher, with `CN=` |
| `STORE_PUBLISHER_NAME` | Package/Properties/PublisherDisplayName |
| `STORE_DISPLAY_NAME` | The reserved name, if it is not `little-box` |

## Each version

The release workflow builds `little-box_x.y.z_x64.msix` and keeps it as the
`store-package` artifact of the run. Download it, unzip it, and add the `.msix` to a new
submission. Microsoft checks it, which may take a few days. Copies then update by
themselves.

## What to answer

- **Category**: Productivity (or Utilities & tools). **Price**: free.
- **Privacy policy**: `https://little-box.site/conditions`. Always required for a
  Windows program.
- **Why `runFullTrust`**:

  > Little Box is a classic Win32 desktop application packaged as MSIX. It needs full
  > trust to register global keyboard shortcuts, insert accented letters and saved texts
  > in the active application, show the clipboard history, search files, place widgets on
  > the desktop, and list the memory used by running applications. What is typed is
  > neither recorded nor sent, and the clipboard history stays on the device.

- **Why `radios`**:

  > The launcher shows a Wi-Fi and a Bluetooth button. A click turns the radio on or off.

- **Why `wiFiControl`**:

  > The launcher lists the Wi-Fi networks nearby, so that the user can pick one and
  > connect to it. The list stays on the device.

- **What goes to the Internet** (and must be in the privacy policy): the check for a new
  version; usage counts, if accepted; the title and the artist of the song to
  `lrclib.net`, once lyrics are turned on; the chosen city to
  `nominatim.openstreetmap.org` and its position to `api.met.no`, for the weather.

- **Notes for certification**:

  > The first launch opens the main window. The application then stays in the notification
  > area. Launcher: Alt+Space. Accents: hold "e" in a text field, then press 1 to 9, or
  > an arrow key and Enter. Widgets: open "Widgets" in the main window and check some; they
  > appear on the desktop. No account is needed. Usage counts and lyrics are optional and
  > asked for in the application.

## Listing

Pictures: [`docs/store`](store) (1920 × 1080, English and French).

### English

Short description:

> Widgets on your desktop, a launcher, accents, ready-made texts and your memory under
> control. Fewer clicks, more speed.

Description:

> Little Box brings the tools you reach for all day into one application.
>
> Put widgets on your desktop: clocks, date, calendar, weather, batteries, and your music
> with its lyrics, one line at a time. They stand on a grid, never cover your icons, and
> pause behind a full screen.
>
> Press Alt+Space and type: applications, files, calculations and web searches answer at
> once. Wi-Fi, Bluetooth, the volume and what is playing are there too. Hold a letter to
> get its accents. Write a short abbreviation and a whole text takes its place. Find
> anything you copied earlier. See what fills your disk and what uses your memory.
>
> You choose what runs: every tool can be switched off. Your texts, your files and what
> you type stay on your computer. Little Box is open source, in English, French, Spanish,
> Portuguese and Arabic.

What's new in this version (1.1.1, for those who come from 1.0.3):

> - Widgets on the desktop: clocks, date, calendar, weather, batteries and music
> - Lyrics in the music widget and in the launcher, one line at a time
> - A digital clock: lines all around it light up as the seconds go by
> - Widgets on any screen. They never cover your icons and pause behind a full screen
> - Launcher: a music player in the colours of the cover, Wi-Fi, Bluetooth, volume and battery
> - Light animations everywhere, with one option to turn them off

Features:

- Widgets: clocks, date, calendar, weather, batteries and music
- Lyrics that follow the song
- Launcher for applications, files, calculations and the web
- Wi-Fi, Bluetooth and volume from the launcher
- Accents by holding a letter, in many languages
- Text expander with your own abbreviations
- Clipboard history with pinned items
- Memory by application, with pause and resume
- Disk usage map
- Key remapping and key display
- Light and dark themes

### Français

Description courte :

> Des widgets sur votre bureau, un lanceur, les accents, vos textes tout prêts et votre
> mémoire sous contrôle. Moins de clics, plus de vitesse.

Description :

> Little Box réunit dans une seule application les outils qui servent toute la journée.
>
> Posez des widgets sur votre bureau : horloges, date, calendrier, météo, batteries, et
> votre musique avec ses paroles, une ligne à la fois. Ils se rangent sur une grille, ne
> cachent jamais vos icônes et se mettent en pause derrière le plein écran.
>
> Appuyez sur Alt+Espace et tapez : applications, fichiers, calculs et recherches web
> répondent aussitôt. Le Wi-Fi, le Bluetooth, le volume et la musique en cours y sont
> aussi. Maintenez une lettre pour obtenir ses accents. Écrivez une abréviation, et un
> texte entier prend sa place. Retrouvez ce que vous avez copié plus tôt. Voyez ce qui
> remplit votre disque et ce qui occupe votre mémoire.
>
> Vous choisissez ce qui tourne : chaque outil peut être désactivé. Vos textes, vos
> fichiers et ce que vous tapez restent sur votre ordinateur. Little Box est un logiciel libre, en
> français, anglais, espagnol, portugais et arabe.

Nouveautés de cette version (1.1.1, pour ceux qui viennent de la 1.0.3) :

> - Des widgets sur le bureau : horloges, date, calendrier, météo, batteries et musique
> - Les paroles dans le widget de musique et dans le lanceur, une ligne à la fois
> - Une horloge numérique : tout autour, des traits s'allument au fil des secondes
> - Des widgets sur l'écran de votre choix, qui ne cachent jamais vos icônes et se mettent en pause derrière le plein écran
> - Lanceur : un lecteur aux couleurs de la pochette, le Wi-Fi, le Bluetooth, le volume et la batterie
> - Des animations légères partout, avec une option pour les couper

Fonctionnalités :

- Widgets : horloges, date, calendrier, météo, batteries et musique
- Paroles qui suivent la chanson
- Lanceur d'applications, de fichiers, de calculs et de recherches web
- Wi-Fi, Bluetooth et volume depuis le lanceur
- Accents en maintenant une lettre, dans de nombreuses langues
- Expanseur de texte avec vos propres abréviations
- Historique du presse-papiers, avec des éléments épinglés
- Mémoire par application, avec pause et reprise
- Carte de l'espace disque
- Touches réaffectées et affichage des touches
- Thèmes clair et sombre

## Selling widgets

Every widget is free for whoever compiles little-box. The ready-made versions can sell some of
them, chosen in the administration of the site, with one payment for all:

1. In Partner Center, open the application, then **Add-ons**: create a **Durable** one, product
   identifier `widgets`, lifetime **Forever**. Choose its price and send it for certification.
2. Once it is published, open the administration, **Interrupteurs**, and check the widgets to sell
   under **Widgets premium**. The running copies follow within six hours.

A widget that is sold stays visible in the settings, with the word "Premium". The Store copy opens
the purchase window of Windows, the one of the site opens the page of little-box in the Store.

## What differs in the Store copy

- Windows 11 only, where WebView2 is always present.
- Automatic start goes through Windows: if it was turned off in the Task Manager, it can
  only be turned on again there.
- The two Windows settings of the "Settings" page (text suggestions, `Win+V` history) are
  not offered: Windows does not see what a package writes in the registry.
- A required update never suspends it: the Store offers a version days after the website.

## Try the package on your computer

The `.msix` made here is not signed, so Windows refuses to install it. With the
developer mode of Windows turned on, its folder can be registered instead:

```powershell
$env:STORE_IDENTITY_NAME = 'LittleBoxTest'; $env:STORE_PUBLISHER = 'CN=Test'; $env:STORE_PUBLISHER_NAME = 'Test'
```

```powershell
node scripts/store-package.mjs --folder-only
```

```powershell
Add-AppxPackage -Register src-tauri\target\store\package\AppxManifest.xml
```

```powershell
Get-AppxPackage LittleBoxTest | Remove-AppxPackage
```

`cargo build -p lb-win --example packaged` gives a small program that reports what
Windows allows from a package: give it to the script with `--exe`, then write
`report.txt` (path of the report) and `outside.txt` (path of a copy of the program)
in the folder.
