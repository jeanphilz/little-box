// Lyrics of what is being played: the line sung now is lit and stays in the
// middle. They come from a service, thus only once the user has agreed.

import { spring } from "../motion";

/** As `Lyrics` in src-tauri/crates/lb-core/src/lyrics.rs. */
export interface Lyrics {
  timed: boolean;
  lines: { at: number; text: string }[];
}

/** The line sung at this moment; -1 before the first one. */
export function lineAt(lines: Lyrics["lines"], ms: number) {
  let found = -1;
  for (let index = 0; index < lines.length && lines[index].at <= ms; index++) found = index;
  return found;
}

/** A line is lit just before it is sung. */
const AHEAD = 150;
/** The hand that scrolls keeps its place for this long. */
const HAND = 3500;

export function lyricsPane(seek: (ms: number) => void) {
  const node = document.createElement("div");
  node.className = "media-lyrics";
  node.tabIndex = -1;
  let lyrics: Lyrics | null = null;
  let current = -1;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let touched = -HAND;
  let held: ReturnType<typeof setTimeout> | undefined;
  /** Where the playback was, and when it was read. */
  let clock = { position: 0, read: 0, playing: false };
  const scroll = spring((value) => {
    node.scrollTop = value;
  });

  for (const event of ["wheel", "pointerdown"] as const) {
    node.addEventListener(event, () => {
      touched = performance.now();
      scroll.set(node.scrollTop);
      // Read by hand: every line is sharp for as long as the pane waits.
      node.classList.add("is-held");
      clearTimeout(held);
      held = setTimeout(() => node.classList.remove("is-held"), HAND);
    }, { passive: true });
  }

  function light(jump = false) {
    clearTimeout(timer);
    if (!lyrics?.timed) return;
    const now = clock.position + (clock.playing ? performance.now() - clock.read : 0) + AHEAD;
    const index = lineAt(lyrics.lines, now);
    if (index !== current || jump) {
      node.children[current]?.removeAttribute("aria-current");
      current = index;
      const line = node.children[Math.max(0, index)] as HTMLElement | undefined;
      if (index >= 0) line?.setAttribute("aria-current", "true");
      if (line && performance.now() - touched > HAND) {
        const to = Math.max(0, Math.min(node.scrollHeight - node.clientHeight, line.offsetTop - node.clientHeight * 0.32));
        if (jump) scroll.set(to);
        else {
          if (Math.abs(scroll.target - node.scrollTop) > 1) scroll.set(node.scrollTop);
          scroll.to(to);
        }
      }
    }
    // Nothing runs between two lines.
    const next = lyrics.lines[index + 1];
    if (clock.playing && next) timer = setTimeout(light, Math.max(16, next.at - now));
  }

  return {
    node,
    /** A sentence in place of the lyrics, with what it offers. */
    say(text: string, ...more: Node[]) {
      clearTimeout(timer);
      lyrics = null;
      const words = document.createElement("p");
      words.textContent = text;
      node.classList.add("is-message");
      node.replaceChildren(words, ...more);
    },
    show(next: Lyrics) {
      lyrics = next;
      current = -1;
      touched = -HAND;
      node.classList.remove("is-message");
      node.classList.toggle("is-timed", next.timed);
      node.replaceChildren(
        ...next.lines.map(({ at, text }) => {
          const line = document.createElement(next.timed ? "button" : "p");
          line.className = "lyric";
          line.dir = "auto";
          line.textContent = text || (next.timed ? "♪" : "\u00a0");
          if (next.timed) {
            line.tabIndex = -1;
            line.addEventListener("click", () => {
              touched = -HAND;
              node.classList.remove("is-held");
              seek(at);
            });
          }
          return line;
        }),
      );
      node.scrollTop = 0;
      scroll.set(0);
      light(true);
    },
    follow(position: number, playing: boolean) {
      clock = { position, read: performance.now(), playing };
      light();
    },
    stop() {
      clearTimeout(timer);
      lyrics = null;
      node.replaceChildren();
    },
  };
}
