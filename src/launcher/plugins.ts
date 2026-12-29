// Plugins of the launcher: what each one answers to a query. The searches that
// need the system (files, windows, history, snippets, calculation) are done in
// Rust, `launcher_search`; the others are here. To add one: an entry in
// `PLUGINS`, a function in `ANSWERS`, its two strings in i18n.ts.

import type { ColorIconName } from "../color-icons";
import { t, type Key } from "../i18n";
import type { Config } from "../state";
import { colorTexts, parseColor } from "./colors";
import { emoji } from "./emoji";
import { fold, match } from "./match";
import { useTool } from "./text-tools";
import { isoDate, readTime, week } from "./time";
import { convert, numberText } from "./units";

export type Action =
  /** Copies the text; the other key pastes it. */
  | { do: "copy"; text: string }
  /** Pastes the text into the previous window; the other key copies it. */
  | { do: "paste"; text: string }
  | { do: "address"; address: string }
  | { do: "link"; keyword: string; query: string }
  | { do: "session"; id: string; confirm: boolean }
  /** Colour picker. */
  | { do: "pick" }
  | { do: "page"; page: string }
  | { do: "module"; module: string }
  /** To what plays: a command of `media_command`. */
  | { do: "music"; command: string }
  /** Volume of the computer, `level` in percent. */
  | { do: "sound"; command: "up" | "down" | "mute" | "set"; level?: number }
  | { do: "radio"; radio: Radio; on: boolean }
  /** Replaces what is typed. */
  | { do: "fill"; text: string }
  | { do: "web"; query: string }
  | { do: "open"; path: string }
  | { do: "window"; id: number }
  | { do: "clip"; id: number }
  | { do: "snippet"; id: number }
  /** Only says something. */
  | { do: "none" };

export interface Suggestion {
  /** The same thing keeps the same key from one search to the next. */
  key: string;
  plugin: PluginId;
  icon: ColorIconName;
  /** Sign shown instead of the icon. */
  sign?: string;
  /** Colour shown instead of the icon. */
  swatch?: string;
  /** Sign typed first to search only there, shown at the end of the row. */
  prefix?: string;
  /** Copied image shown instead of the icon. */
  clip?: number;
  /** Rows of the same program are shown together. */
  group?: string;
  /** Application whose own icon is shown. */
  app?: string;
  title: string;
  detail: string;
  score: number;
  action: Action;
}

/** `prefix`: typed first, searches this plugin only. */
export const PLUGINS = [
  { id: "files", icon: "folder", prefix: "/" },
  { id: "windows", icon: "window", prefix: "<" },
  { id: "calculator", icon: "calculator", prefix: "=" },
  { id: "units", icon: "units", prefix: "" },
  { id: "clipboard", icon: "clipboard", prefix: "," },
  { id: "snippets", icon: "snippets", prefix: ";" },
  { id: "emoji", icon: "emoji", prefix: ":" },
  { id: "commands", icon: "system", prefix: ">" },
  { id: "controls", icon: "controls", prefix: "" },
  { id: "media", icon: "music", prefix: "" },
  { id: "modules", icon: "general", prefix: "" },
  { id: "system", icon: "general", prefix: "" },
  { id: "links", icon: "link", prefix: "" },
  { id: "time", icon: "time", prefix: "" },
  { id: "colors", icon: "color", prefix: "" },
  { id: "tools", icon: "text", prefix: "" },
  { id: "web", icon: "globe", prefix: "" },
] as const satisfies { id: string; icon: ColorIconName; prefix: string }[];

export type PluginId = (typeof PLUGINS)[number]["id"];

/** Plugins that exist on this system. */
export function plugins(os: string) {
  return PLUGINS.filter(({ id }) => id !== "system" || os === "windows");
}

export type Radio = "wifi" | "bluetooth";

export interface Context {
  config: Config;
  language: string;
  os: string;
  /** Modules turned off from the administration. */
  hidden?: string[];
  /** Radios of the computer; `null`: it cannot switch this one. */
  radios?: Record<Radio, boolean | null>;
}

/** An answer to exactly what is typed comes before any search result. */
const ANSWER = 5000;

const SESSION: { id: string; confirm: boolean; words: string }[] = [
  { id: "lock", confirm: false, words: "lock verrouiller bloquear قفل" },
  { id: "sleep", confirm: false, words: "sleep suspend veille dormir suspender hibernar" },
  { id: "restart", confirm: true, words: "restart reboot redemarrer reiniciar" },
  { id: "shutdown", confirm: true, words: "shutdown poweroff eteindre arreter apagar desligar" },
  { id: "signout", confirm: true, words: "logout signout logoff deconnexion session sesion sair" },
  { id: "trash", confirm: true, words: "trash recycle bin vider corbeille papelera lixeira empty" },
];

const MUSIC: { id: string; words: string }[] = [
  { id: "pause", words: "pause stop musique music pausa pausar إيقاف" },
  { id: "play", words: "play resume lecture lire musique music reprendre reproducir tocar تشغيل" },
  { id: "next", words: "next skip suivant suivante musique music siguiente proxima التالي" },
  { id: "previous", words: "previous precedent precedente musique music anterior السابق" },
  { id: "shuffle", words: "shuffle random aleatoire melanger musique music aleatorio عشوائي" },
  { id: "repeat", words: "repeat loop repeter boucle musique music repetir تكرار" },
];

const RADIOS: { id: Radio; words: string }[] = [
  { id: "wifi", words: "wifi wi-fi wireless sans fil internet reseau red rede activer desactiver on off واي فاي" },
  { id: "bluetooth", words: "bluetooth casque headphones activer desactiver on off بلوتوث" },
];

const SOUND: { id: "up" | "down" | "mute"; words: string }[] = [
  { id: "up", words: "volume up louder sound son plus fort augmenter monter subir aumentar صوت" },
  { id: "down", words: "volume down quieter sound son moins fort diminuer baisser bajar diminuir صوت" },
  { id: "mute", words: "mute unmute silence muet couper volume sound son silenciar mudo كتم" },
];
/** "le wifi": what is not said by the names. */
const ARTICLES = /(?<![\p{L}\p{N}])(?:l[ea]s?|the|el|los|os?)(?![\p{L}\p{N}])/giu;
/** "activer le wifi": it switches anyway. */
const VERBS = /(?<!\p{L})(?:des)?(?:activ[ae]r|connecter|allumer|couper|ligar|desligar|enable|disable|turn|on|off)(?!\p{L})/gu;
/** "volume 40", "vol 40 %". */
const VOLUME = /^(?:volume|vol|volumen|صوت)\s*(\d{1,3})\s*%?$/i;

const PAGES: { page: ColorIconName; title: Key; toggle?: (config: Config) => boolean }[] = [
  { page: "launcher", title: "launcher.title" },
  { page: "accents", title: "accents.title", toggle: (config) => config.accents.enabled },
  { page: "clipboard", title: "clipboard.title" },
  { page: "snippets", title: "snippets.title", toggle: (config) => config.snippets.enabled },
  { page: "widgets", title: "widgets.title", toggle: (config) => config.widgets.enabled },
  { page: "keytest", title: "keytest.title" },
  { page: "remap", title: "remap.title", toggle: (config) => config.remap.enabled },
  { page: "keydisplay", title: "keydisplay.title", toggle: (config) => config.keyDisplay.enabled },
  { page: "disk", title: "disk.title" },
  { page: "memory", title: "memory.title" },
  { page: "hotcoffee", title: "hotcoffee.title", toggle: (config) => config.hotCoffee.enabled },
  { page: "colorpicker", title: "colorpicker.title" },
  { page: "general", title: "general.title" },
];

export const moduleOf = (module: string) => PAGES.find(({ page }) => page === module);

/** Pages of the Windows settings (`ms-settings:` addresses). */
const SYSTEM_PAGES: { page: string; title: Key; words: string }[] = [
  { page: "display", title: "system.display", words: "screen brightness resolution ecran luminosite pantalla brillo tela brilho" },
  { page: "sound", title: "system.sound", words: "volume audio speaker micro son haut-parleur sonido som" },
  { page: "bluetooth", title: "system.bluetooth", words: "device appareil casque headphones" },
  { page: "network-status", title: "system.network", words: "internet ethernet connection reseau red rede" },
  { page: "network-wifi", title: "system.wifi", words: "wifi wireless sans fil internet" },
  { page: "notifications", title: "system.notifications", words: "focus disturb deranger avisos" },
  { page: "powersleep", title: "system.power", words: "battery sleep batterie alimentation energie veille bateria energia" },
  { page: "storagesense", title: "system.storage", words: "disk space stockage espace almacenamiento armazenamento" },
  { page: "appsfeatures", title: "system.apps", words: "uninstall remove desinstaller programmes desinstalar programas" },
  { page: "startupapps", title: "system.startup", words: "boot autostart demarrage inicio inicializacao" },
  { page: "defaultapps", title: "system.defaults", words: "browser navigateur navegador" },
  { page: "personalization-background", title: "system.background", words: "wallpaper papier peint bureau fondo papel de parede" },
  { page: "colors", title: "system.colors", words: "dark light theme sombre clair oscuro escuro" },
  { page: "dateandtime", title: "system.date", words: "clock timezone horloge fuseau reloj relogio" },
  { page: "regionlanguage", title: "system.language", words: "keyboard layout region clavier disposition teclado idioma" },
  { page: "mousetouchpad", title: "system.mouse", words: "pointer touchpad souris pave raton" },
  { page: "privacy", title: "system.privacy", words: "permissions camera microphone confidentialite autorisations" },
  { page: "windowsupdate", title: "system.update", words: "update upgrade mise a jour actualizacion atualizacao" },
  { page: "about", title: "system.about", words: "computer name version info ordinateur specs" },
];

/** Endings that make an address of a typed name; a file name must not. */
const SITES = /^(?:[a-z0-9-]+\.)+(?:com|org|net|io|dev|app|ai|co|eu|info|me|tv|edu|gov|fr|be|ch|ca|lu|de|es|pt|br|mx|ar|uk|it|nl|ma|tn|dz|sn|ci|tg|bj|cm)(?::\d+)?(?:[/?#]\S*)?$/i;

type Answer = (query: string, context: Context) => Omit<Suggestion, "plugin">[];

/** Recycle Bin or Trash: a folder without a path. */
export const trashFolder = (os: string) => (os === "windows" ? "shell:RecycleBinFolder" : "trash:///");

const ANSWERS: Partial<Record<PluginId, Answer>> = {
  files(query, { os }) {
    const title = t("folder.trash");
    const score = match(query, title, "corbeille trash recycle bin poubelle papelera lixeira deleted supprimes");
    if (score === undefined) return [];
    return [{ key: "trash", icon: "trash", title, detail: t("folder.trashAbout"), score: score + 200, action: { do: "open", path: trashFolder(os) } }];
  },

  // Its items come from Rust; here, the way to all of them.
  clipboard(query, { config }) {
    if (!query || !config.clipboard.enabled) return [];
    const title = t("plugin.clipboard");
    const score = match(query, title, "clipboard history copy paste presse papiers historique copier coller copies portapapeles transferencia الحافظة");
    if (score === undefined) return [];
    return [{ key: "clips", icon: "clipboard", title, detail: t("plugin.clipboard.about"), score: score + 40, action: { do: "fill", text: "," } }];
  },

  units(query, { language }) {
    const { chosen, results } = convert(query);
    return results.map(({ value, unit }, index) => ({
      key: `units:${index}`,
      icon: "units",
      title: `${numberText(value, language)} ${unit}`,
      detail: query,
      score: (chosen ? ANSWER : 900) - index,
      action: { do: "copy", text: numberText(value, language, false) },
    }));
  },

  colors(query) {
    const color = parseColor(query);
    if (!color) return [];
    const texts = colorTexts(color);
    return Object.entries(texts).map(([name, text], index) => ({
      key: `colors:${name}`,
      icon: "color",
      swatch: texts.hex,
      title: text,
      detail: name.toUpperCase(),
      score: ANSWER - index,
      action: { do: "copy", text },
    }));
  },

  time(query, { language }) {
    const answer = readTime(query);
    if (!answer) return [];
    const { date } = answer;
    const long = new Intl.DateTimeFormat(language, { dateStyle: "full" });
    const row = (id: string, title: string, detail: string, index: number, text = title) => ({
      key: `time:${id}`,
      icon: "time" as const,
      title,
      detail,
      score: ANSWER - index,
      action: { do: "copy" as const, text },
    });
    if (answer.kind === "city") {
      const { city, zone } = answer;
      const clock = new Intl.DateTimeFormat(language, { timeStyle: "short", timeZone: zone });
      const day = new Intl.DateTimeFormat(language, { dateStyle: "full", timeZone: zone });
      return [row("city", `${city} · ${clock.format(date)}`, day.format(date), 0, clock.format(date))];
    }
    if (answer.kind === "day") {
      const away = new Intl.RelativeTimeFormat(language, { numeric: "auto" }).format(answer.days, "day");
      return [row("day", long.format(date), away, 0), row("iso", isoDate(date), "ISO 8601", 1)];
    }
    const clock = new Intl.DateTimeFormat(language, { timeStyle: "medium" }).format(date);
    if (answer.kind === "moment") {
      return [{ ...row("moment", `${long.format(date)} · ${clock}`, "Unix", 0), score: 300 }];
    }
    const seconds = String(Math.floor(date.getTime() / 1000));
    return [
      row("clock", clock, t("time.clock"), 0),
      row("day", long.format(date), t("time.week", String(week(date))), 1),
      row("iso", isoDate(date), "ISO 8601", 2),
      row("unix", seconds, "Unix", 3),
    ];
  },

  tools(query) {
    const answer = useTool(query);
    if (!answer) return [];
    return [
      {
        key: "tools",
        icon: "text",
        title: answer.text,
        detail: t(`text.${answer.tool}`),
        score: ANSWER,
        action: { do: "copy", text: answer.text },
      },
    ];
  },

  links(query, { config }) {
    const rows: Omit<Suggestion, "plugin">[] = [];
    const typed = query.trim();
    const [, keyword = "", words = ""] = /^(\S+)\s*(.*)$/.exec(typed) ?? [];
    for (const link of config.launcher.links) {
      const row = { key: `link:${link.keyword}`, icon: "link" as const, detail: link.keyword };
      if (link.keyword === keyword.toLowerCase() && words) {
        const action = { do: "link" as const, keyword: link.keyword, query: words };
        rows.push({ ...row, title: `${link.name} · ${words}`, score: ANSWER, action });
        continue;
      }
      const score = link.keyword === typed.toLowerCase() ? 1200 : match(typed, link.name);
      if (score === undefined) continue;
      const action = { do: "fill" as const, text: `${link.keyword} ` };
      rows.push({ ...row, title: t("links.search", link.name), score, action });
    }
    const complete = /^https?:\/\/[^\s/]+\S*$/i.test(typed);
    if (complete || SITES.test(typed)) {
      const address = complete ? typed : `https://${typed}`;
      rows.push({
        key: "address",
        icon: "globe",
        title: typed,
        detail: t("links.open"),
        score: ANSWER,
        action: { do: "address", address },
      });
    }
    return rows;
  },

  emoji(query) {
    return emoji().flatMap(({ sign, name, words }) => {
      const score = match(query, name, words);
      // Whole words only among the other results: ":" searches for real.
      if (score === undefined) return [];
      const nameWords = new Set(name.split(" "));
      const detail = words
        .split(" ")
        .filter((word) => !nameWords.has(word))
        .join(" · ");
      return [{ key: `emoji:${sign}`, icon: "emoji", sign, title: name, detail, score, action: { do: "paste", text: sign } }];
    });
  },

  commands(query) {
    return SESSION.flatMap(({ id, confirm, words }) => {
      const title = t(`session.${id}` as Key);
      const score = match(query, title, words);
      if (score === undefined) return [];
      return [{ key: `session:${id}`, icon: "system", title, detail: t("plugin.commands"), score, action: { do: "session", id, confirm } }];
    });
  },

  controls(typed, { radios }) {
    const detail = "little-box";
    const query = typed.replace(ARTICLES, " ");
    // Its own name comes before the files that have the same one.
    const letters = (text: string) => fold(text).replace(/[^\p{L}]/gu, "");
    const asked = letters(fold(query).replace(VERBS, " "));
    const first = (...names: string[]) => (asked.length >= 3 && names.some((name) => letters(name).startsWith(asked)) ? ANSWER : 0);
    const wanted = VOLUME.exec(query.trim());
    if (wanted) {
      const level = Math.min(100, Number(wanted[1]));
      return [{ key: "sound:set", icon: "volume", title: t("sound.set", String(level)), detail, score: ANSWER, action: { do: "sound", command: "set", level } }];
    }
    const switches = RADIOS.flatMap(({ id, words }): Omit<Suggestion, "plugin">[] => {
      const on = radios?.[id];
      if (on === null || on === undefined) return [];
      const name = t(`radio.${id}`);
      const score = match(query, name, words);
      if (score === undefined) return [];
      const title = t(on ? "modules.off" : "modules.on", name);
      // Before the page of the settings that has the same name.
      return [{ key: `radio:${id}`, icon: id, title, detail: t(on ? "notice.on" : "notice.off"), score: score + 20 + first(id, name), action: { do: "radio", radio: id, on: !on } }];
    });
    const sound = SOUND.flatMap(({ id, words }, index): Omit<Suggestion, "plugin">[] => {
      const title = t(`sound.${id}`);
      const score = match(query, title, words);
      if (score === undefined) return [];
      return [{ key: `sound:${id}`, icon: "volume", title, detail, score: score + 20 - index + first("volume", t("notice.volume")), action: { do: "sound", command: id } }];
    });
    return [...switches, ...sound];
  },

  media(query, { config }) {
    if (!config.launcher.media) return [];
    const detail = t("plugin.media");
    return MUSIC.flatMap(({ id, words }) => {
      const title = t(`music.${id}` as Key);
      const score = match(query, title, words);
      if (score === undefined) return [];
      return [{ key: `music:${id}`, icon: "music", title, detail, score, action: { do: "music", command: id } }];
    });
  },

  modules(query, { config, hidden }) {
    return PAGES.flatMap(({ page, title, toggle }) => {
      if (hidden?.includes(page)) return [];
      const name = t(title);
      const score = match(query, name, `little-box ${page}${page === "colorpicker" ? ` ${t("colorpicker.pick")} color pipette` : ""}`);
      if (score === undefined) return [];
      const rows: Omit<Suggestion, "plugin">[] = [
        { key: `page:${page}`, icon: page, title: name, detail: t("modules.open"), score, action: { do: "page", page } },
      ];
      if (toggle) {
        rows.push({
          key: `module:${page}`,
          icon: page,
          title: t(toggle(config) ? "modules.off" : "modules.on", name),
          detail: "little-box",
          // Before its page: the settings are one row lower.
          score: score + 20,
          action: { do: "module", module: page },
        });
      }
      if (page === "colorpicker") {
        rows.push({ key: "pick", icon: page, title: t("colorpicker.pick"), detail: "little-box", score: score + 20, action: { do: "pick" } });
      }
      return rows;
    });
  },

  system(query) {
    return SYSTEM_PAGES.flatMap(({ page, title, words }) => {
      const name = t(title);
      const score = match(query, name, words);
      if (score === undefined) return [];
      const action = { do: "address" as const, address: `ms-settings:${page}` };
      return [{ key: `system:${page}`, icon: "general", title: name, detail: t("plugin.system"), score, action }];
    });
  },
};

/** What a search is limited to: a plugin, or the list of the prefixes. */
export type Scope = PluginId | "help" | null;

/** ":heart" searches the emoji for "heart". */
export function parse(query: string, { config, os }: Context): { scope: Scope; text: string } {
  const text = query.trimStart();
  if (text.startsWith("?")) return { scope: "help", text: "" };
  const plugin = plugins(os).find(({ prefix }) => prefix && text.startsWith(prefix));
  if (!plugin || config.launcher.disabledPlugins.includes(plugin.id)) return { scope: null, text: text.trim() };
  return { scope: plugin.id, text: text.slice(1).trim() };
}

/** Plugins asked in Rust; the other scopes need no search there. */
export const NATIVE: readonly Scope[] = [null, "files", "windows", "calculator", "clipboard", "snippets"];

/** Windows of one program: one row, or two when there are only two. */
const WINDOW_GROUPS = 4;

/** Brings the rows of a same program together, where the best of them is: its
 * windows, then the way to the other ones, then the application itself. */
export function together(rows: Suggestion[]) {
  const done = new Set<string>();
  let programs = 0;
  return rows.flatMap((row) => {
    if (!row.group) return [row];
    if (done.has(row.group)) return [];
    done.add(row.group);
    const all = rows.filter(({ group }) => group === row.group);
    const apps = all.filter(({ plugin }) => plugin !== "windows");
    const windows = all.filter(({ plugin }) => plugin === "windows");
    if (!windows.length) return apps;
    if (++programs > WINDOW_GROUPS) return apps;
    if (windows.length < 3) return [...windows, ...apps];
    const [first] = windows;
    const program = first.detail.replace(/\.exe$/i, "");
    const others: Suggestion = {
      key: `windows:${row.group}`,
      plugin: "windows",
      icon: "window",
      title: t("launcher.otherWindows", String(windows.length - 1)),
      detail: apps[0]?.title ?? program,
      score: first.score,
      action: { do: "fill", text: `<${program}` },
    };
    return [first, others, ...apps];
  });
}

/** Answers of the plugins of this page, in no order. */
export function suggest(scope: Scope, text: string, context: Context): Suggestion[] {
  const { config, os } = context;
  if (scope === "help") {
    return plugins(os)
      .filter(({ id }) => !config.launcher.disabledPlugins.includes(id))
      .map(({ id, icon, prefix }, index) => ({
        key: `help:${id}`,
        plugin: id,
        icon,
        prefix: prefix || undefined,
        title: t(`plugin.${id}`),
        detail: t(`plugin.${id}.about`),
        score: -index,
        action: { do: "fill", text: prefix },
      }));
  }
  // The commands scope also shows the controls, the music, the modules and the system settings.
  const wanted: PluginId[] = scope === "commands" ? ["commands", "controls", "media", "modules", "system"] : scope ? [scope] : PLUGINS.map(({ id }) => id);
  if (!text && !scope) return [];
  const available = plugins(os);
  const found = wanted
    .filter((id) => available.some((plugin) => plugin.id === id) && !config.launcher.disabledPlugins.includes(id))
    .flatMap((id) => {
      const answers = (ANSWERS[id]?.(text, context) ?? []).map((answer) => ({ ...answer, plugin: id }));
      if (scope || id !== "emoji") return answers;
      // Everywhere else, a few emoji and only when the word is nearly whole.
      return text.length < 3 ? [] : answers.sort((x, y) => y.score - x.score).slice(0, 2).map((answer) => ({ ...answer, score: answer.score - 350 }));
    });
  // Nothing to compare yet: the order of the lists.
  return text ? found : found.map((answer, index) => ({ ...answer, score: -index }));
}
