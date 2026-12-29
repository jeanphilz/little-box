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
  > neither recorded nor sent, and the clipboard history stays on the device. The capsule
  > shows the notifications that Windows displays, read through UI Automation; they are
  > neither saved nor sent.

- **Why `radios`**:

  > The capsule shows a Wi-Fi and a Bluetooth button. A click turns the radio on or off.

- **What goes to the Internet** (and must be in the privacy policy): the check for a new
  version; usage counts, if accepted; the title and the artist of the song to
  `lrclib.net`, once lyrics are turned on; the chosen city to
  `nominatim.openstreetmap.org` and its position to `api.met.no`, for the weather; an
  activation key, once sent, with the version, the system and a random number of this
  installation to `little-box.site`; the same three, without a key, when a payment outside
  the Store is started (never from the Store copy).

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
> once. Hold the pointer against the edge of the screen: the capsule brings your music, a
> timer, Wi-Fi and Bluetooth. Hold a letter to get its accents. Write a short abbreviation and a whole text takes its place. Find
> anything you copied earlier. See what fills your disk and what uses your memory.
>
> You choose what runs: every tool can be switched off. Your texts, your files and what
> you type stay on your computer. Little Box is open source, in English, French, Spanish,
> Portuguese and Arabic.

What's new in this version (1.2.1, for those who come from 1.1.1):

> - Capsule: a small shape that tells you what just happened: charger, headphones, download, timer
> - Hold the pointer against the edge of the screen to open it: music, lyrics, timer, Wi-Fi, Bluetooth
> - A screen saver with the time and your music
> - New widgets: timer, note, photos, system, world clock and screen time
> - Color picker: copy any color you see on the screen
> - Clipboard: search in your history
> - Widgets come back to their place after sleep

Features:

- Widgets: clocks, date, calendar, weather, batteries and music
- Lyrics that follow the song
- Launcher for applications, files, calculations and the web
- Music, timer, Wi-Fi and Bluetooth from the capsule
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
> répondent aussitôt. Gardez la souris contre le bord de l'écran : la capsule apporte votre
> musique, un minuteur, le Wi-Fi et le Bluetooth. Maintenez une lettre pour obtenir ses accents. Écrivez une abréviation, et un
> texte entier prend sa place. Retrouvez ce que vous avez copié plus tôt. Voyez ce qui
> remplit votre disque et ce qui occupe votre mémoire.
>
> Vous choisissez ce qui tourne : chaque outil peut être désactivé. Vos textes, vos
> fichiers et ce que vous tapez restent sur votre ordinateur. Little Box est un logiciel libre, en
> français, anglais, espagnol, portugais et arabe.

Nouveautés de cette version (1.2.1, pour ceux qui viennent de la 1.1.1) :

> - La capsule : une petite forme qui dit ce qui vient de se passer : chargeur, casque, téléchargement, minuteur
> - Gardez la souris contre le bord de l'écran pour l'ouvrir : musique, paroles, minuteur, Wi-Fi, Bluetooth
> - Un écran de veille avec l'heure et votre musique
> - De nouveaux widgets : minuteur, note, photos, système, heure du monde et temps d'écran
> - Une pipette : copiez n'importe quelle couleur de l'écran
> - Presse-papiers : une recherche dans l'historique
> - Les widgets reprennent leur place après la veille

Fonctionnalités :

- Widgets : horloges, date, calendrier, météo, batteries et musique
- Paroles qui suivent la chanson
- Lanceur d'applications, de fichiers, de calculs et de recherches web
- Musique, minuteur, Wi-Fi et Bluetooth depuis la capsule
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
the purchase window of Windows. The one of the site pays on the website (see below). While the
website does not take payments, it cannot sell: it explains the way, opens the
page of little-box in the Store and waits. Once the Store copy is installed, in the same version
or a later one, the copy of the site removes itself silently (`/S /STORE=…`, see
`src-tauri/src/moving.rs` and `installer-hooks.nsh`) and opens the other one. The settings stay in
`%APPDATA%`, where the Store copy reads them the first time. While the Store is still behind,
nothing is removed. If the Store copy is already installed, its page only says "Open": while the
copy of the site runs, it is the one that answers, and it then offers to switch.

### Payment outside the Store

The copy of the site sells once the service says a price. Until then, nothing changes for it.
Linux never sells. It also needs `ACTIVATION_PUBLIC_KEY` (see below). The service provides:

| Request | Expected |
|---|---|
| `GET /api/status` | `price`: text of at most 24 bytes, for example `4,99 €`, only while payments are open |
| `POST /api/checkout` `{install, os, version}` | `{key, url}`: a new key reserved for this purchase, and its payment page, on the same origin. `429` if asked too often |
| `POST /api/activation` | For that key: `pending` until it is paid, then `active` with the licence; `refused` if the payment fails or expires |

The key opens the computer where it was bought, and the window says so. The buyer must also receive
it (on the receipt), to enter it in **Activation keys** if this computer forgot it. A purchase that
is not finished stays followed when another key is entered, and is opened again rather than made
twice; a key that waits for its approval also stays followed during a purchase. The licence has the
scope `premium`, so it covers the widgets sold later. A purchase made in the Store is not seen by
the copy of the site: that one offers to move to the Store.

### Activation keys

A key made in the administration, **Activations**, opens everything that is sold on one computer,
once its request is accepted there. The ready-made version checks the answer with the public key of
the service: copy it from the administration to the repository variable `ACTIVATION_PUBLIC_KEY`
(GitHub, **Settings**, **Secrets and variables**, **Actions**, **Variables**) before the release.
Without it, the settings show no page for the keys.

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
