//! Groups of the applications, for the "all applications" view of the launcher.
//! Windows does not know what an application is for: its name and its Start menu
//! folder tell. On Linux, the categories of the `.desktop` file do.

use crate::search::fold;

/// Groups in the order they are shown; the page translates them.
pub const GROUPS: [&str; 9] = [
    "internet",
    "productivity",
    "development",
    "creation",
    "media",
    "games",
    "utilities",
    "system",
    "other",
];

/// Folded names or words of names. The first group that knows one wins, so the
/// precise names come before the general words.
const NAMES: [(&str, &[&str]); 8] = [
    (
        "development",
        &[
            "antigravity",
            "trae",
            "alacritty",
            "spyder",
            "staruml",
            "ngrok",
            "inno setup",
            "application verifier",
            "gpuview",
            "windows performance",
            "app cert kit",
            "software development kit",
            "java",
            "wireshark",
            "gns3",
            "dynamips",
            "vpcs",
            "vmware",
            "virtualbox",
            "mobaxterm",
            "mobatexteditor",
            "mobadiff",
            "zap",
            "burp suite",
            "grok build",
            "kiro",
            "neovim",
            "helix",
            "dev home",
            "visual studio",
            "vs code",
            "vscode",
            "vscodium",
            "cursor",
            "windsurf",
            "zed",
            "sublime text",
            "notepad++",
            "git",
            "github",
            "gitkraken",
            "sourcetree",
            "docker",
            "postman",
            "insomnia",
            "bruno",
            "android studio",
            "intellij",
            "pycharm",
            "webstorm",
            "phpstorm",
            "rider",
            "goland",
            "clion",
            "rubymine",
            "datagrip",
            "rustrover",
            "jetbrains",
            "eclipse",
            "netbeans",
            "xampp",
            "wamp",
            "wampserver",
            "laragon",
            "node.js",
            "python",
            "idle",
            "anaconda",
            "jupyter",
            "mysql",
            "pgadmin",
            "dbeaver",
            "mongodb",
            "tableplus",
            "heidisql",
            "filezilla",
            "winscp",
            "putty",
            "arduino",
            "unity",
            "unity hub",
            "unreal",
            "godot",
            "claude",
            "codex",
            "ollama",
            "lm studio",
            "wsl",
            "ubuntu",
            "debian",
            "warp",
            "developer",
            "sdk",
            "cmake",
            "x64 native",
            "x86 native",
            "code",
        ],
    ),
    (
        "internet",
        &[
            "duckduckgo",
            "dia",
            "zen",
            "localsend",
            "internet download manager",
            "parsec",
            "linkedin",
            "icloud",
            "openvpn",
            "vypn",
            "nordvpn",
            "protonvpn",
            "remote desktop",
            "microsoft news",
            "free download manager",
            "google chrome",
            "chrome",
            "chromium",
            "firefox",
            "edge",
            "brave",
            "opera",
            "vivaldi",
            "arc",
            "zen browser",
            "tor browser",
            "thunderbird",
            "outlook",
            "mail",
            "courrier",
            "whatsapp",
            "telegram",
            "signal",
            "discord",
            "slack",
            "teams",
            "zoom",
            "skype",
            "messenger",
            "viber",
            "anydesk",
            "teamviewer",
            "rustdesk",
            "dropbox",
            "google drive",
            "onedrive",
            "mega",
            "nextcloud",
            "qbittorrent",
            "utorrent",
            "transmission",
            "vpn",
            "wireguard",
            "tailscale",
            "browser",
            "navigateur",
            "phone link",
            "mobile connecte",
        ],
    ),
    (
        "creation",
        &[
            "cinema 4d",
            "artcraft",
            "maya",
            "3ds max",
            "zbrush",
            "substance",
            "excalidraw",
            "photoshop",
            "illustrator",
            "indesign",
            "premiere",
            "after effects",
            "lightroom",
            "audition",
            "adobe xd",
            "creative cloud",
            "figma",
            "canva",
            "gimp",
            "inkscape",
            "krita",
            "blender",
            "davinci resolve",
            "capcut",
            "audacity",
            "fl studio",
            "ableton",
            "reaper",
            "obs",
            "obs studio",
            "handbrake",
            "paint",
            "paint.net",
            "affinity",
            "coreldraw",
            "sketchup",
            "autocad",
            "fusion",
            "freecad",
            "clipchamp",
            "camtasia",
            "3d viewer",
        ],
    ),
    (
        "media",
        &[
            "airplayer",
            "media center",
            "spotify",
            "vlc",
            "media player",
            "lecteur multimedia",
            "itunes",
            "apple music",
            "deezer",
            "tidal",
            "youtube",
            "netflix",
            "prime video",
            "disney+",
            "plex",
            "kodi",
            "mpv",
            "foobar2000",
            "winamp",
            "potplayer",
            "photos",
            "camera",
            "sound recorder",
            "voice recorder",
            "enregistreur",
            "movies",
            "films",
            "music",
            "musique",
            "jellyfin",
            "stremio",
        ],
    ),
    (
        "games",
        &[
            "bluestacks",
            "clash royale",
            "tlauncher",
            "google play games",
            "red dead",
            "minecraft launcher",
            "steam",
            "epic games",
            "gog galaxy",
            "battle.net",
            "ubisoft",
            "ea app",
            "origin",
            "riot",
            "valorant",
            "league of legends",
            "minecraft",
            "roblox",
            "xbox",
            "game bar",
            "solitaire",
            "rockstar",
            "itch",
            "playnite",
            "lutris",
            "heroic",
            "retroarch",
            "dolphin emulator",
            "geforce now",
            "games",
            "game",
            "jeux",
        ],
    ),
    (
        "productivity",
        &[
            "power bi",
            "power automate",
            "spreadsheet compare",
            "linear",
            "loop",
            "word",
            "excel",
            "powerpoint",
            "onenote",
            "access",
            "publisher",
            "office",
            "microsoft 365",
            "copilot",
            "libreoffice",
            "openoffice",
            "onlyoffice",
            "wps",
            "notion",
            "obsidian",
            "evernote",
            "todoist",
            "trello",
            "asana",
            "clickup",
            "to do",
            "calendar",
            "calendrier",
            "acrobat",
            "pdf",
            "sumatrapdf",
            "foxit",
            "calibre",
            "zotero",
            "joplin",
            "logseq",
            "anki",
            "sticky notes",
            "pense-bete",
            "chatgpt",
            "perplexity",
            "gemini",
            "deepl",
        ],
    ),
    (
        "system",
        &[
            "administrative tools",
            "samsung update",
            "galaxy book",
            "easeus",
            "feedback hub",
            "get started",
            "obtenir de l'aide",
            "rechercher les mises a jour",
            "loopback manager",
            "virtual network adapter",
            "network device list",
            "vmnet manager",
            "control panel",
            "panneau de configuration",
            "settings",
            "parametres",
            "task manager",
            "gestionnaire",
            "registry",
            "registre",
            "powershell",
            "command prompt",
            "invite de commandes",
            "terminal",
            "event viewer",
            "observateur",
            "services",
            "device manager",
            "disk cleanup",
            "nettoyage",
            "defragment",
            "defragmenter",
            "system information",
            "informations systeme",
            "configuration",
            "firewall",
            "pare-feu",
            "security",
            "securite",
            "windows update",
            "backup",
            "sauvegarde",
            "run",
            "executer",
            "file explorer",
            "explorateur",
            "microsoft store",
            "resource monitor",
            "moniteur",
            "performance monitor",
            "analyseur",
            "computer management",
            "memory diagnostic",
            "diagnostic",
            "odbc",
            "iscsi",
            "component services",
            "print management",
            "recovery",
            "nvidia",
            "geforce",
            "amd",
            "intel",
            "realtek",
            "driver",
            "bios",
        ],
    ),
    (
        "utilities",
        &[
            "raycast",
            "flow launcher",
            "command palette",
            "wallpaper engine",
            "lively wallpaper",
            "fluentflyout",
            "logi options",
            "3utools",
            "vysor",
            "internet speed",
            "live captions",
            "livecaptions",
            "voiceaccess",
            "magnify",
            "steps recorder",
            "character",
            "7-zip",
            "winrar",
            "winzip",
            "peazip",
            "everything",
            "powertoys",
            "little-box",
            "sharex",
            "greenshot",
            "lightshot",
            "snipping",
            "capture",
            "calculator",
            "calculatrice",
            "clock",
            "horloge",
            "notepad",
            "bloc-notes",
            "wordpad",
            "magnifier",
            "loupe",
            "narrator",
            "narrateur",
            "keyboard",
            "clavier",
            "character map",
            "table des caracteres",
            "bitwarden",
            "keepass",
            "keepassxc",
            "1password",
            "ccleaner",
            "revo",
            "cpu-z",
            "gpu-z",
            "hwinfo",
            "crystaldiskinfo",
            "crystaldiskmark",
            "rufus",
            "balenaetcher",
            "ventoy",
            "autohotkey",
            "ditto",
            "treesize",
            "wiztree",
            "windirstat",
            "malwarebytes",
            "maps",
            "cartes",
            "weather",
            "meteo",
            "scan",
            "scanner",
            "quick assist",
            "assistance rapide",
        ],
    ),
];

/// Main categories of the freedesktop menu specification.
const CATEGORIES: [(&str, &str); 12] = [
    ("Development", "development"),
    ("Game", "games"),
    ("Office", "productivity"),
    ("Network", "internet"),
    ("Graphics", "creation"),
    ("AudioVideo", "media"),
    ("Audio", "media"),
    ("Video", "media"),
    ("Education", "productivity"),
    ("Settings", "system"),
    ("System", "system"),
    ("Utility", "utilities"),
];

/// Folders of the Start menu that say enough by themselves.
const FOLDERS: [(&str, &str); 7] = [
    ("administrative tools", "system"),
    ("system tools", "system"),
    ("windows powershell", "system"),
    ("maintenance", "system"),
    ("accessibility", "utilities"),
    ("accessories", "utilities"),
    ("games", "games"),
];

/// `words` stands in `name` as whole words.
fn has(name: &str, words: &str) -> bool {
    name.match_indices(words).any(|(at, _)| {
        let edge = |side: Option<char>| side.is_none_or(|c| !c.is_alphanumeric());
        edge(name[..at].chars().next_back()) && edge(name[at + words.len()..].chars().next())
    })
}

/// Group of an application. `path` is its shortcut, `categories` those of its
/// `.desktop` file (empty on Windows).
pub fn group(name: &str, path: &str, categories: &str) -> &'static str {
    for (category, group) in CATEGORIES {
        if categories.split(';').any(|known| known == category) {
            return group;
        }
    }
    let name = fold(name);
    for (group, names) in NAMES {
        if names.iter().any(|words| has(&name, words)) {
            return group;
        }
    }
    let folders = fold(path);
    let parents = folders.rsplit_once('\\').map_or("", |(folder, _)| folder);
    for (folder, group) in FOLDERS {
        if parents.split('\\').any(|known| known == folder) {
            return group;
        }
    }
    "other"
}

/// Applications that most people open every day, to fill the first screen of the
/// launcher before it knows the habits.
const COMMON: [&str; 16] = [
    "google chrome",
    "firefox",
    "microsoft edge",
    "file explorer",
    "explorateur de fichiers",
    "whatsapp",
    "visual studio code",
    "word",
    "spotify",
    "discord",
    "excel",
    "outlook",
    "microsoft teams",
    "steam",
    "notepad",
    "calculator",
];

/// The lower, the more likely it is wanted.
pub fn rank(name: &str) -> usize {
    let name = fold(name);
    COMMON
        .iter()
        .position(|common| *common == name)
        .unwrap_or(COMMON.len())
}

/// Whether an application of the list is the one of this program. `target`: what
/// its shortcut opens. Compares files and identifiers, never names.
pub fn is_program(app: &str, target: Option<&str>, program: &str) -> bool {
    let program = program.to_lowercase();
    if program.is_empty() {
        return false;
    }
    // Microsoft Store: "Name_publisher!App" runs from "Name_1.0_x64__publisher".
    if let Some((family, _)) = app
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(app)
        .split_once('!')
    {
        let Some((name, publisher)) = family.rsplit_once('_') else {
            return false;
        };
        let (name, publisher) = (name.to_lowercase(), publisher.to_lowercase());
        return program
            .split_once(r"\windowsapps\")
            .and_then(|(_, rest)| rest.split('\\').next())
            .is_some_and(|folder| {
                folder.starts_with(&format!("{name}_"))
                    && folder.ends_with(&format!("__{publisher}"))
            });
    }
    let target = target.unwrap_or(app).to_lowercase();
    if target == program {
        return true;
    }
    // Discord, Slack...: the shortcut opens an updater, one folder above the
    // program ("Discord\Update.exe" and "Discord\app-1.0\Discord.exe").
    target
        .strip_suffix("update.exe")
        .is_some_and(|folder| folder.ends_with('\\') && program.starts_with(folder))
}

/// Shortcuts of the Start menu that do not start an application.
pub fn is_document(name: &str) -> bool {
    const WORDS: [&str; 37] = [
        "uninstall",
        "desinstaller",
        "uninstaller",
        "desinstallateur",
        "readme",
        "read me",
        "lisez-moi",
        "license",
        "licence",
        "release notes",
        "revision history",
        "changelog",
        "website",
        "web site",
        "site web",
        "homepage",
        "le site",
        "visiter",
        "documentation",
        "manual",
        "manuals",
        "docs",
        "help",
        "faq",
        "faqs",
        "howto",
        "wiki",
        "tutorials",
        "a propos",
        "support center",
        "openvpn support",
        "windows notes",
        "file directory",
        "sample configuration",
        "example scripts",
        "sample desktop apps",
        "sample uwp apps",
    ];
    let name = fold(name);
    WORDS.iter().any(|words| has(&name, words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_folders_and_categories_give_the_group() {
        let menu = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs";
        let of = |name: &str| group(name, &format!(r"{menu}\{name}.lnk"), "");
        assert_eq!(of("Visual Studio Code"), "development");
        assert_eq!(of("Google Chrome"), "internet");
        assert_eq!(of("Paint"), "creation");
        assert_eq!(of("Paramètres"), "system");
        assert_eq!(of("Calculatrice"), "utilities");
        // Whole words only: not "word", not "arc".
        assert_eq!(of("Swordfish"), "other");
        assert_eq!(of("Archive Tool"), "other");
        let tool = format!(r"{menu}\Administrative Tools\Zz.lnk");
        assert_eq!(group("Zz", &tool, ""), "system");
        assert_eq!(group("Zz", "/usr/zz.desktop", "GTK;Game;"), "games");
        for (group, _) in NAMES {
            assert!(GROUPS.contains(&group));
        }
    }

    #[test]
    fn a_window_finds_its_application() {
        let lnk = r"C:\Menu\Discord.lnk";
        let updater = Some(r"C:\Users\me\AppData\Local\Discord\Update.exe");
        let discord = r"C:\Users\me\AppData\Local\Discord\app-1.0.9\Discord.exe";
        assert!(is_program(lnk, updater, discord));
        assert!(!is_program(
            lnk,
            updater,
            r"C:\Users\me\AppData\Local\DiscordPTB\app-1.0.9\DiscordPTB.exe"
        ));
        let code = r"C:\Programs\Microsoft VS Code\Code.exe";
        assert!(is_program("c.lnk", Some(&code.to_uppercase()), code));
        assert!(!is_program("c.lnk", None, code));
        assert!(!is_program("c.lnk", Some(code), ""));
        let paint = r"shell:AppsFolder\Microsoft.Paint_8wekyb3d8bbwe!App";
        let folder = r"C:\Program Files\WindowsApps\Microsoft.Paint_11.2_x64__8wekyb3d8bbwe\PaintApp\mspaint.exe";
        assert!(is_program(paint, None, folder));
        assert!(!is_program(
            r"shell:AppsFolder\Microsoft.PaintStudio_8wekyb3d8bbwe!App",
            None,
            folder
        ));
    }

    #[test]
    fn documents_are_not_applications() {
        assert!(rank("Google Chrome") < rank("Steam") && rank("Steam") < rank("Zz"));
        assert!(is_document("Désinstaller Foo"));
        assert!(is_document("Git Release Notes"));
        assert!(!is_document("Foo"));
    }
}
