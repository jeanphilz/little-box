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

  > little-box is a classic Win32 desktop application packaged as MSIX. It needs full
  > trust to register global keyboard shortcuts, insert accented letters and saved texts
  > in the active application, show the clipboard history, search files, and list the
  > memory used by running applications. Everything stays on the device. Nothing typed is
  > recorded or sent.

- **Notes for certification**:

  > The first launch opens the main window. The application then stays in the notification
  > area. Launcher: Alt+Space. Accents: hold "e" in a text field, then press 1 to 9, or
  > an arrow key and Enter. No account is needed. Usage counts are optional and asked for
  > in the application.

## Listing

Pictures: [`docs/store`](store) (1920 × 1080, English and French).

### English

Short description:

> Launch an app, find a file, type an accent or a whole sentence without leaving the
> keyboard. Under 10 MB at rest.

Description:

> little-box brings the tools you reach for all day into one light application.
>
> Open the launcher and type: applications, files, calculations and web searches answer
> at once. Hold a letter to get its accents. Write a short abbreviation and a whole text
> takes its place. Find anything you copied earlier. See what fills your disk and what
> uses your memory.
>
> Nothing loads until you need it. Your texts, your files and what you type stay on your
> computer. little-box is free and open source, in English, French, Spanish, Portuguese
> and Arabic.

Features:

- Launcher for applications, files, calculations and the web
- Accents by holding a letter, in many languages
- Text expander with your own abbreviations
- Clipboard history with pinned items
- Memory by application, with pause and resume
- Disk usage map
- Key remapping, key display and typing sounds
- Light and dark themes

### Français

Description courte :

> Lancez une application, retrouvez un fichier, écrivez un accent ou une phrase entière
> sans quitter le clavier. Moins de 10 Mo au repos.

Description :

> little-box réunit dans une seule application légère les outils qui servent toute la
> journée.
>
> Ouvrez le lanceur et tapez : applications, fichiers, calculs et recherches web répondent
> aussitôt. Maintenez une lettre pour obtenir ses accents. Écrivez une abréviation, et un
> texte entier prend sa place. Retrouvez ce que vous avez copié plus tôt. Voyez ce qui
> remplit votre disque et ce qui occupe votre mémoire.
>
> Rien ne se charge tant que vous n'en avez pas besoin. Vos textes, vos fichiers et ce que
> vous tapez restent sur votre ordinateur. little-box est libre et gratuit, en français,
> anglais, espagnol, portugais et arabe.

Fonctionnalités :

- Lanceur d'applications, de fichiers, de calculs et de recherches web
- Accents en maintenant une lettre, dans de nombreuses langues
- Expanseur de texte avec vos propres abréviations
- Historique du presse-papiers, avec des éléments épinglés
- Mémoire par application, avec pause et reprise
- Carte de l'espace disque
- Touches réaffectées, affichage des touches et sons de frappe
- Thèmes clair et sombre

## Selling widgets

Every widget is free for whoever compiles little-box. The ready-made versions can sell some of
them, chosen in the administration of the site, with one payment for all:

1. In Partner Center, open the application, then **Add-ons**: create a **Durable** one, product
   identifier `widgets`, lifetime **Forever**. Choose its price and send it for certification.
2. Once it is published, open the administration, **Interrupteurs**, and check the widgets to sell
   under **Widgets premium**. The running copies follow within a few minutes.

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
