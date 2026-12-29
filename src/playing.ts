// What a program plays, as the capsule, the widget and the screen saver show it.

/** As `Playing` in src-tauri/crates/lb-core/src/media.rs. */
export interface Playing {
  source: string;
  icon: string | null;
  app: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  previous: boolean;
  next: boolean;
  toggle: boolean;
  seek: boolean;
  shuffle: boolean | null;
  repeat: "off" | "all" | "one" | null;
  position: number;
  duration: number;
}

/** 3:07, 1:02:07. */
export function clock(ms: number) {
  const all = Math.floor(ms / 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  const [hours, minutes, seconds] = [Math.floor(all / 3600), Math.floor(all / 60) % 60, all % 60];
  return hours ? `${hours}:${two(minutes)}:${two(seconds)}` : `${minutes}:${two(seconds)}`;
}
