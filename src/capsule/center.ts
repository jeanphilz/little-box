// The open capsule: one pill, one thing at a time. First the hour, with Wi-Fi and
// Bluetooth. What goes on is stacked behind: its number, the wheel or a drag
// brings it, a click unfolds it, an arrow comes back. Its parts stay the same
// nodes while it is open: only what changes is written again.

import { invoke } from "@tauri-apps/api/core";

import { joinColon, t } from "../i18n";
import { type Lyrics, lyricsPane } from "../launcher/lyrics";
import { curve, moving } from "../motion";
import type { Playing } from "../playing";
import { spent, type TimerState } from "../widgets/extras";
import { ICONS } from "./icons";
import { type Activity, type Card, clock } from "./told";

type Radio = "wifi" | "bluetooth";
/** In the order of the pile. */
const CARDS: Card[] = ["home", "coming", "timer", "music"];

const MINUTE = 60_000;
/** Offered at once, in minutes. */
const DURATIONS = [1, 5, 10, 25];
const LONGEST = 24 * 60;
/** While a player takes a moment to do what it was asked. */
const SETTLE = 1500;
/** Time to read what a switch has done. */
const DONE = 2600;
/** Time to read why there are no lyrics. */
const SAID = 4000;

/** One minute at a time, then by larger steps: a long timer is not far. */
export function nextMinutes(minutes: number, way: 1 | -1) {
  const at = way > 0 ? minutes : minutes - 1;
  const step = at < 10 ? 1 : at < 60 ? 5 : 15;
  const next = way > 0 ? Math.floor(minutes / step) * step + step : Math.ceil(minutes / step) * step - step;
  return Math.min(LONGEST, Math.max(1, next));
}

function make<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", ...children: (Node | string)[]) {
  const node = document.createElement(tag);
  node.className = className;
  node.append(...children);
  return node;
}

function button(className: string, icon: string, label: string, run: () => void) {
  const node = make("button", className);
  node.type = "button";
  node.innerHTML = icon;
  name(node, label);
  node.addEventListener("click", run);
  return node;
}

/** Without a title: its bubble would cover the capsule. */
function name(node: HTMLElement, label: string) {
  node.setAttribute("aria-label", label);
}

/** `changed`: another card, or its height is another one. `row`: the line of an activity.
 * `offers`: what it has here besides its cards. */
export function center(changed: () => void, row: (one: Activity) => string, hour24: () => boolean, saver: (lyrics: boolean) => void, offers: { saver: () => boolean; lyrics: () => boolean }, flip: (change: () => void, way: number) => void, opened: () => void) {
  let card: Card = "home";
  /** The pill, or the whole card. */
  let folded = true;
  let open = false;
  let polling: ReturnType<typeof setTimeout> | undefined;

  /** From a whole card: to where it was unfolded from. */
  const backs = () => button("rb is-plain back", ICONS.back, t("launcher.back"), () => (fromHome ? home() : unfold(false)));
  let fromHome = false;
  /** How many things go on, on each pill of the pile. */
  const counts: HTMLElement[] = [];
  function counter() {
    const node = make("span", "more");
    counts.push(node);
    return node;
  }

  /* ---------- What plays ---------- */

  let now: Playing | null = null;
  let track = "";
  let quiet = 0;
  let held = false;
  let wanting = false;
  let sung = "";
  let excuse: ReturnType<typeof setTimeout> | undefined;

  const pane = lyricsPane((position) => jump(position));
  const title = make("b");
  const artist = make("small");
  const pillTitle = make("b");
  const pillArtist = make("small");
  title.dir = artist.dir = pillTitle.dir = pillArtist.dir = "auto";
  /** The application that plays: its logo on the pill, its name too on the card. A
   * click shows it. */
  const players = ["logo", "player"].map((look) => {
    const label = make("span");
    label.dir = "auto";
    const node = button(look, "", "", reveal);
    const picture = look === "logo" ? node : make("i");
    if (picture !== node) node.append(picture, label);
    return { node, picture, label };
  });
  const pillPlay = button("rb is-plain", ICONS.play, t("media.play"), () => send("toggle"));
  const songPill = make("div", "pill", make("span", "cover"), make("span", "tx", pillTitle, pillArtist), counter(), players[0].node, pillPlay);
  const words = button("rb lyrics-switch", ICONS.lyrics, t("media.lyrics"), () => {
    wanting = !wanting;
    if (!wanting) quietLyrics();
    drawSong();
    sing();
  });
  const restSong = button("rb", ICONS.saver, t("saver.start"), () => saver(wanting));
  const seek = make("input", "seek");
  seek.type = "range";
  seek.min = "0";
  seek.dir = "ltr";
  const passed = make("span");
  const length = make("span");
  const previous = button("sb", ICONS.previous, t("media.previous"), () => send("previous"));
  const main = button("sb is-main", ICONS.play, t("media.play"), () => send("toggle"));
  const next = button("sb", ICONS.next, t("media.next"), () => send("next"));
  const controls = make("div", "controls", seek, make("div", "times", passed, length), make("div", "song-main", previous, main, next));
  const stage = make("div", "stage", controls, pane.node);
  const song = make("div", "song-card", make("div", "song-head", make("span", "cover"), make("span", "tx", title, artist, players[1].node), words, restSong, backs()), stage);

  function along() {
    const total = Number(seek.max);
    seek.style.setProperty("--at", `${total ? (Number(seek.value) / total) * 100 : 0}%`);
    passed.textContent = clock(Number(seek.value));
  }
  seek.addEventListener("input", () => {
    held = true;
    along();
  });
  seek.addEventListener("change", () => {
    held = false;
    jump(Number(seek.value));
  });

  async function reveal() {
    if (!now) return;
    const { source, app, title, icon } = now;
    if (await invoke<boolean>("media_open", { source, app, title, icon }).catch(() => false)) opened();
  }

  async function send(command: string) {
    if (!now) return;
    if (command === "toggle") {
      now.playing = !now.playing;
      quiet = performance.now() + SETTLE;
      drawSong();
    }
    await invoke("media_command", { source: now.source, command }).catch(console.error);
    if (command !== "toggle") setTimeout(readSong, 350);
  }

  async function jump(position: number) {
    if (!now) return;
    now.position = position;
    quiet = performance.now() + SETTLE;
    drawSong();
    await invoke("media_seek", { source: now.source, position }).catch(console.error);
  }

  function drawSong() {
    arrange();
    if (!now) return;
    title.textContent = pillTitle.textContent = now.title || now.app;
    artist.textContent = pillArtist.textContent = now.artist;
    // Without a title, it is already the first line.
    for (const { node, label } of players) {
      node.hidden = !now.app;
      label.textContent = now.app;
      name(node, t("capsule.show", now.app));
    }
    // The lyrics take the place of the controls, and give it back.
    song.classList.toggle("is-singing", wanting);
    controls.inert = wanting;
    pane.node.inert = !wanting;
    words.setAttribute("aria-pressed", String(wanting));
    name(seek, t("media.position"));
    const label = t(now.playing ? "media.pause" : "media.play");
    if (main.getAttribute("aria-label") !== label || !main.childElementCount) {
      for (const one of [main, pillPlay]) {
        one.innerHTML = now.playing ? ICONS.pause : ICONS.play;
        name(one, label);
      }
    }
    main.disabled = pillPlay.disabled = !now.toggle;
    previous.disabled = !now.previous;
    next.disabled = !now.next;
    controls.classList.toggle("is-endless", !now.duration);
    length.textContent = clock(now.duration);
    if (!held) {
      seek.max = String(now.duration);
      seek.value = String(now.position);
      seek.disabled = !now.seek;
      along();
    }
    if (wanting) pane.follow(now.position, now.playing);
  }

  /** The icon of the application, read once for each one. */
  async function readPlayer() {
    if (!now || owner === now.source) return;
    const { source, icon } = now;
    owner = source;
    const bytes = await invoke<ArrayBuffer>("media_picture", { source, icon, cover: false }).catch(() => null);
    if (owner !== source) return;
    if (badge) URL.revokeObjectURL(badge);
    badge = bytes?.byteLength ? URL.createObjectURL(new Blob([bytes])) : "";
    for (const { picture } of players) {
      if (picture.matches("i")) picture.hidden = !badge;
      picture.style.backgroundImage = badge && `url("${badge}")`;
    }
  }
  let owner = "";
  let badge = "";

  function quietLyrics() {
    clearTimeout(excuse);
    sung = "";
    pane.stop();
  }

  /** Asked once for each title, and only when the lyrics are wanted. */
  async function sing() {
    if (!now || !wanting || sung === track) return;
    const wanted = track;
    sung = track;
    clearTimeout(excuse);
    pane.stop();
    const { title, artist, duration } = now;
    let missing = t("media.lyricsNone");
    let agree: HTMLButtonElement | null = null;
    const found = await invoke<Lyrics | null>("media_lyrics", { title, artist, duration }).catch((error) => {
      missing = t(error === "off" ? "media.lyricsAsk" : "media.lyricsFailed");
      if (error === "off") {
        agree = make("button", "agree", t("media.lyricsAllow"));
        agree.addEventListener("click", async () => {
          await invoke("media_lyrics_on", { on: true });
          sung = "";
          sing();
        });
      }
      return null;
    });
    if (sung !== wanted || !wanting) return;
    if (found) {
      pane.show(found);
      if (now) pane.follow(now.position, now.playing);
      return;
    }
    pane.say(missing, ...(agree ? [agree] : []));
    // The controls come back by themselves; the next title may have its lyrics.
    if (!agree) {
      excuse = setTimeout(() => {
        if (sung !== wanted) return;
        wanting = false;
        quietLyrics();
        drawSong();
      }, SAID);
    }
  }

  async function readSong() {
    const media = await invoke<Playing | null>("media_now").catch(() => now);
    if (!open) return;
    if (media && now && performance.now() < quiet) {
      media.playing = now.playing;
      media.position = now.position;
    }
    now = media;
    const key = media ? [media.source, media.title, media.artist].join("\n") : "";
    if (key !== track) {
      track = key;
      quietLyrics();
    }
    drawSong();
    readPlayer();
    sing();
  }

  /* ---------- The timer and the stopwatch ---------- */

  let timer: TimerState = { total: 5 * MINUTE, kept: 0, since: null };
  const act = async (action: { do: string; total?: number }) => {
    timer = (await invoke<TimerState | null>("timer_do", { action }).catch(() => null)) ?? timer;
    drawTimer();
  };
  const pick = (total: number) => act({ do: "set", total });
  const countdown = make("button", "", t("widgets.timer"));
  const stopwatch = make("button", "", t("widgets.stopwatch"));
  /** The duration chosen before the stopwatch was. */
  let minutes = 5;
  countdown.addEventListener("click", () => timer.total || pick(minutes * MINUTE));
  stopwatch.addEventListener("click", () => timer.total && pick(0));
  const count = make("span", "num count");
  const less = button("rb", ICONS.less, t("capsule.less"), () => pick(nextMinutes(minutes, -1) * MINUTE));
  const more = button("rb", ICONS.more, t("capsule.more"), () => pick(nextMinutes(minutes, 1) * MINUTE));
  const start = button("rb is-start", ICONS.play, t("widgets.start"), () => act({ do: timer.since === null ? "start" : "pause" }));
  const stop = button("rb", ICONS.close, t("capsule.stop"), () => act({ do: "reset" }));
  const pillCount = make("span", "num");
  const pillKind = make("small");
  const pillStart = button("rb is-start", ICONS.play, t("widgets.start"), () => act({ do: timer.since === null ? "start" : "pause" }));
  const pillStop = button("rb", ICONS.close, t("capsule.stop"), () => act({ do: "reset" }));
  const timerPill = make("div", "pill", make("span", "tx is-count", pillCount, pillKind), counter(), pillStop, pillStart);
  const chips = make("div", "chips");
  for (const duration of DURATIONS) {
    const chip = make("button", "chip");
    chip.dataset.minutes = String(duration);
    chip.addEventListener("click", () => pick(duration * MINUTE));
    chips.append(chip);
  }
  const set = make("div", "timer-set", less, count, more);
  const counting = make("div", "timer-card", make("div", "timer-head", make("div", "modes", countdown, stopwatch), stop, start, backs()), set, chips);
  // A turn of the wheel over the duration: one step.
  set.addEventListener("wheel", (event) => {
    event.stopPropagation();
    if (!timer.total || timer.since !== null || timer.kept) return;
    pick(nextMinutes(minutes, event.deltaY < 0 ? 1 : -1) * MINUTE);
  }, { passive: true });

  function drawTimer() {
    const going = timer.since !== null;
    const resting = !going && !timer.kept;
    if (timer.total) minutes = Math.max(1, Math.round(timer.total / MINUTE));
    countdown.setAttribute("aria-pressed", String(!!timer.total));
    stopwatch.setAttribute("aria-pressed", String(!timer.total));
    // While it counts, what it counts is not changed by mistake.
    countdown.disabled = stopwatch.disabled = !resting;
    less.hidden = more.hidden = chips.hidden = !resting || !timer.total;
    stop.hidden = pillStop.hidden = resting;
    pillKind.textContent = t(timer.total ? "widgets.timer" : "widgets.stopwatch");
    const other = chips.hidden !== wasShort;
    wasShort = chips.hidden;
    counting.classList.toggle("is-going", !resting);
    for (const one of [start, pillStart]) {
      one.innerHTML = going ? ICONS.pause : ICONS.play;
      name(one, t(going ? "widgets.pause" : "widgets.start"));
    }
    const unit = new Intl.NumberFormat(document.documentElement.lang || "en", { style: "unit", unit: "minute", unitDisplay: "narrow" });
    for (const chip of chips.children as HTMLCollectionOf<HTMLElement>) {
      chip.textContent = unit.format(Number(chip.dataset.minutes));
      chip.setAttribute("aria-pressed", String(timer.total === Number(chip.dataset.minutes) * MINUTE));
    }
    tick();
    drawHome();
    if (other && open && card === "timer" && !folded) changed();
  }
  let wasShort = false;
  function tick() {
    const done = spent(timer);
    count.textContent = pillCount.textContent = clock(timer.total ? Math.ceil(Math.max(0, timer.total - done) / 1000) * 1000 : done);
    drawHour();
  }

  /* ---------- Wi-Fi and Bluetooth ---------- */

  let radios: Record<Radio, boolean | null> = { wifi: null, bluetooth: null };
  let connected: Record<Radio, string | null> = { wifi: null, bluetooth: null };
  const busy = new Set<Radio>();
  const refused = new Set<Radio>();
  /** The radio under the pointer, or the one that has just been switched. */
  let named: Radio | null = null;
  let naming: ReturnType<typeof setTimeout> | undefined;
  const hour = make("b", "num");
  const said = make("small");
  said.dir = "auto";
  said.setAttribute("aria-live", "polite");
  const switches = (["wifi", "bluetooth"] as const).map((radio) => {
    const flip = button("rb radio", ICONS[radio], t(`radio.${radio}`), () => turn(radio));
    flip.addEventListener("pointerenter", () => say(radio));
    flip.addEventListener("pointerleave", () => say(null, naming ? DONE : 0));
    return { radio, flip };
  });
  const toTimer = button("rb", ICONS.watch, t("widgets.timer"), () => go("timer", true));
  /** From the first one: to what goes on. */
  const toActivity = button("rb is-plain back", ICONS.back, t("launcher.back"), () => go(left, false));
  const restHome = button("rb", ICONS.saver, t("saver.start"), () => saver(false));
  const homePill = make("div", "pill home", make("span", "tx", hour, said), ...switches.map(({ flip }) => flip), toTimer, restHome, toActivity);

  function say(radio: Radio | null, during = 0) {
    clearTimeout(naming);
    naming = undefined;
    if (radio || !during) {
      named = radio;
      drawHour();
    }
    if (during) {
      naming = setTimeout(() => {
        naming = undefined;
        named = null;
        drawHour();
      }, during);
    }
  }

  function told(radio: Radio) {
    if (busy.has(radio)) return t("notice.wait");
    if (refused.has(radio)) return t("notice.failed");
    return radios[radio] ? (connected[radio] ?? t("notice.on")) : t("notice.off");
  }

  function drawHour() {
    const at = new Date();
    const language = document.documentElement.lang || "en";
    hour.textContent = new Intl.DateTimeFormat(language, { hour: "numeric", minute: "2-digit", hour12: !hour24() }).format(at);
    // The name of what is connected is enough; a state needs to be told of which one.
    const text = named ? ((!busy.has(named) && !refused.has(named) && radios[named] && connected[named]) || joinColon(t(`radio.${named}`), told(named))) : new Intl.DateTimeFormat(language, { weekday: "short", day: "numeric" }).format(at);
    if (said.textContent !== text) said.textContent = text;
  }

  function drawHome() {
    restHome.hidden = restSong.hidden = !offers.saver();
    words.hidden = !offers.lyrics();
    const number = going();
    // What was left, or what goes on now; without anything, there is nowhere to go.
    if (left === "home" || !offered().includes(left)) left = offered()[1] ?? "home";
    toActivity.hidden = left === "home";
    // The way back is the timer itself.
    toTimer.hidden = !toActivity.hidden && offered().every((one) => one === "home" || one === "timer");
    for (const one of counts) {
      one.hidden = number < 2;
      one.textContent = String(number);
      one.setAttribute("aria-label", t("capsule.ongoing", String(number)));
    }
  }

  async function turn(radio: Radio) {
    const on = !radios[radio];
    if (busy.has(radio)) return;
    busy.add(radio);
    refused.delete(radio);
    say(radio);
    drawRadios();
    const done = await invoke<boolean>("launcher_radio", { radio, on }).catch(() => false);
    busy.delete(radio);
    if (done) {
      radios[radio] = on;
      connected[radio] = null;
    } else refused.add(radio);
    drawRadios();
    say(radio, DONE);
    // The network, or the headphones, take a moment to come back.
    for (const wait of on ? [1500, 4000, 8000] : [1500]) setTimeout(readRadios, wait);
  }

  function drawRadios() {
    for (const { radio, flip } of switches) {
      flip.hidden = radios[radio] === null;
      flip.classList.toggle("is-on", !!radios[radio]);
      flip.setAttribute("aria-pressed", String(!!radios[radio]));
      flip.setAttribute("aria-busy", String(busy.has(radio)));
      name(flip, joinColon(t(`radio.${radio}`), told(radio)));
    }
    drawHour();
  }

  async function readRadios() {
    if (!open || busy.size) return;
    const [state, links] = await Promise.all([
      invoke<typeof radios>("launcher_radios").catch(() => radios),
      invoke<typeof connected>("launcher_connected").catch(() => connected),
    ]);
    if (busy.size) return;
    radios = state;
    connected = links;
    drawRadios();
  }

  /* ---------- One at a time ---------- */

  const first = make("div", "going");
  const coming = make("div", "going");
  const pills: Record<Card, HTMLElement> = { home: homePill, music: songPill, coming: make("div", "pill", first, counter()), timer: timerPill };
  /** The first one has nothing more than its pill. */
  const cards: Partial<Record<Card, HTMLElement>> = { music: song, coming: make("div", "coming-card", make("div", "timer-head", make("b", "", t("capsule.downloading")), backs()), coming), timer: counting };
  const node = make("div", "center", ...Object.values(pills), ...Object.values(cards));
  /** The lines of what is coming. */
  let lines: string[] = [];

  const ongoing = (one: Card) => (one === "timer" ? timer.since !== null || timer.kept > 0 : one === "coming" ? lines.length > 0 : one === "music" && !!now?.playing);
  const going = () => lines.length + Number(ongoing("timer")) + Number(ongoing("music"));

  /** The first one, then those that have something to show. */
  const offered = () => CARDS.filter((one) => one === "home" || ongoing(one) || (one === "music" && !!now) || (one === "timer" && card === "timer"));

  /** The card that was left for the first one. */
  let left: Card = "home";

  function home() {
    if (wanting) stopSinging();
    left = card;
    fromHome = false;
    replace(() => {
      card = "home";
      folded = true;
    }, -1);
  }

  function unfold(on: boolean) {
    if (folded === !on || (on && !unfolds())) return;
    if (!on && wanting) stopSinging();
    fromHome = false;
    replace(() => {
      folded = !on;
    }, 0);
  }

  function go(to: Card, unfolded: boolean) {
    if (to === "home") return;
    fromHome = unfolded;
    replace(() => {
      card = to;
      folded = !unfolded;
    }, 1);
  }

  const unfolds = () => (card === "coming" ? lines.length > 1 : !!cards[card]);
  const shown = () => (!folded && cards[card]) || pills[card];

  /** Only what is looked at is there. */
  function arrange() {
    drawHome();
    const all = offered();
    // Until the first answers, the card that was asked for is waited for.
    if (!all.includes(card) && settled) {
      card = all[0];
      folded = true;
    }
    if (!unfolds()) folded = true;
    const one = shown();
    for (const part of node.children as HTMLCollectionOf<HTMLElement>) if (!part.matches(".ghost")) part.hidden = part !== one;
    const shape = [...all, card, folded, lines.length, now?.artist, now?.app].join();
    if (shape === drawn) return;
    drawn = shape;
    if (open) changed();
  }
  let drawn = "";
  /** The music has been read once. */
  let settled = false;

  /** The one that leaves is a picture of itself: it takes no click. */
  function replace(change: () => void, way: number) {
    const old = shown();
    const ghost = old.cloneNode(true) as HTMLElement;
    change();
    arrange();
    if (!moving() || shown() === old) return;
    ghost.classList.add("ghost");
    ghost.inert = true;
    node.append(ghost);
    const apart = way ? `0 ${way * 46}px` : "0 0";
    const gone = way ? `0 ${way * -46}px` : "0 0";
    ghost.animate([{}, { filter: "blur(6px)", opacity: 0, translate: gone }], { duration: way ? 240 : 150, easing: "ease-in", fill: "forwards" }).finished.finally(() => ghost.remove());
    shown().animate([{ filter: "blur(6px)", opacity: 0, translate: apart }, {}], { duration: 360, easing: curve() });
  }

  function stopSinging() {
    wanting = false;
    quietLyrics();
    drawSong();
  }

  function poll() {
    clearTimeout(polling);
    if (!open) return;
    readSong();
    polling = setTimeout(poll, now?.playing ? 1000 : 2000);
  }

  return {
    node,
    get card() {
      return card;
    },
    get folded() {
      return folded;
    },
    /** How many are stacked behind the one that is shown. */
    get behind() {
      return folded ? offered().length - 1 : 0;
    },
    get height() {
      return shown().offsetHeight;
    },
    /** What goes on, and what has just happened. */
    update(all: Activity[], state: TimerState) {
      timer = state;
      const next = all
        .filter(({ id }) => id.startsWith("download"))
        .slice(0, 5)
        .map(row);
      if (next.join() !== lines.join()) {
        lines = next;
        first.innerHTML = lines[0] ?? "";
        coming.innerHTML = lines.join("");
        arrange();
      }
      drawTimer();
    },
    tick,
    /** The next one of the pile, or the one before. */
    turn(way: 1 | -1) {
      const all = offered();
      if (!folded || all.length < 2) return;
      flip(() => {
        card = all[(all.indexOf(card) + way + all.length) % all.length];
        arrange();
      }, way);
    },
    unfold,
    async open(wanted: Card, whole: boolean) {
      if (open) return;
      open = true;
      settled = false;
      refused.clear();
      card = wanted;
      left = "home";
      fromHome = false;
      say(null);
      folded = !whole;
      drawn = "";
      drawSong();
      drawTimer();
      drawRadios();
      poll();
      await Promise.all([readSong(), readRadios()]);
      settled = true;
      arrange();
    },
    close() {
      open = false;
      wanting = false;
      clearTimeout(polling);
      quietLyrics();
    },
  };
}
