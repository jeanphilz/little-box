// The bars of the screen saver: the sound of this moment in the middle, that of
// the moments before going away on both sides. Only the real level is drawn.

/** Kept on each side of the middle. */
export const SIDE = 34;

/** What is quiet is still seen, and what is loud does not fill everything. */
export const height = (level: number) => Math.min(1, Math.max(0, level)) ** 0.8;

/** Goes up at once, comes down softly. */
export function follow(before: number, level: number) {
  return level > before ? before + (level - before) * 0.75 : before + (level - before) * 0.22;
}

export function bars(canvas: HTMLCanvasElement) {
  const past = new Float32Array(SIDE);
  let last = 0;
  return {
    /** A new level: the others move away by one bar. */
    push(level: number) {
      last = follow(last, level);
      past.copyWithin(1, 0);
      past[0] = last;
    },
    /** `false`: nothing is left to draw. */
    draw(colour: string) {
      const drawing = canvas.getContext("2d");
      if (!drawing) return false;
      const scale = Math.min(2, devicePixelRatio || 1);
      const [wide, high] = [Math.round(canvas.clientWidth * scale), Math.round(canvas.clientHeight * scale)];
      if (canvas.width !== wide || canvas.height !== high) [canvas.width, canvas.height] = [wide, high];
      drawing.clearRect(0, 0, wide, high);
      drawing.fillStyle = colour;
      const step = wide / (2 * SIDE - 1);
      const thick = step * 0.46;
      let seen = false;
      for (let at = 0; at < SIDE; at++) {
        const tall = height(past[at]) * high * (1 - (at / SIDE) * 0.55);
        if (tall < 1) continue;
        seen = true;
        for (const way of at ? [1, -1] : [1]) {
          drawing.globalAlpha = 0.85 * (1 - at / SIDE) + 0.12;
          drawing.beginPath();
          drawing.roundRect(wide / 2 + way * at * step - thick / 2, high - tall, thick, tall + thick, thick / 2);
          drawing.fill();
        }
      }
      return seen;
    },
  };
}
