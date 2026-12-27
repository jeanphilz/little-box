// The cover of what is played, continued around itself and blurred: the
// background of its bar. Drawn once per cover in a very small image, which the
// graphics card then stretches: showing it costs nothing more than a picture.

/** Pixels of the small image for one side of the cover. */
const SIDE = 36;
/** Brightest background, as a relative luminance: on it, the white text and the
 * softer one (88 %) keep a contrast of 4.5:1. */
export const BRIGHTEST = 0.145;

const linear = (value: number) => {
  const part = value / 255;
  return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
};
const encoded = (part: number) =>
  Math.round(255 * (part <= 0.0031308 ? part * 12.92 : 1.055 * part ** (1 / 2.4) - 0.055));

export const luminance = (red: number, green: number, blue: number) =>
  0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);

/** Three passes of a mean: close to a real blur, on any browser. */
export function soften(data: Uint8ClampedArray, width: number, height: number, radius: number) {
  const pass = (length: number, lines: number, next: number, line: number) => {
    const row = new Float32Array(length);
    for (let index = 0; index < lines; index++) {
      for (let channel = 0; channel < 3; channel++) {
        const start = index * line + channel;
        for (let at = 0; at < length; at++) row[at] = data[start + at * next];
        for (let at = 0; at < length; at++) {
          let sum = 0;
          for (let by = -radius; by <= radius; by++) sum += row[Math.min(length - 1, Math.max(0, at + by))];
          data[start + at * next] = sum / (2 * radius + 1);
        }
      }
    }
  };
  for (let turn = 0; turn < 3; turn++) {
    pass(width, height, 4, width * 4);
    pass(height, width, width * 4, 4);
  }
}

/** Stronger colours, and never too bright for the white text on them. */
export function tone(data: Uint8ClampedArray) {
  for (let at = 0; at < data.length; at += 4) {
    const grey = 0.3 * data[at] + 0.59 * data[at + 1] + 0.11 * data[at + 2];
    for (let channel = 0; channel < 3; channel++) {
      data[at + channel] = grey + (data[at + channel] - grey) * 1.45;
    }
    const bright = luminance(data[at], data[at + 1], data[at + 2]);
    // What is dark hardly changes, what is bright comes close to the limit: the
    // shapes of a light cover stay. Just below, for the rounding.
    const scale = bright ? (BRIGHTEST * 0.97 * (1 - Math.exp((-1.1 * bright) / BRIGHTEST))) / bright : 1;
    for (let channel = 0; channel < 3; channel++) {
      data[at + channel] = encoded(linear(data[at + channel]) * scale);
    }
    data[at + 3] = 255;
  }
}

/** `size`: side of the cover shown sharp in the corner of a surface of `width` ×
 * `height`. The background goes on from its edges, as in a mirror. */
export function paint(canvas: HTMLCanvasElement, cover: HTMLImageElement, width: number, height: number, size: number) {
  const work = document.createElement("canvas");
  work.width = Math.max(1, Math.round((width / size) * SIDE));
  work.height = Math.max(1, Math.round((height / size) * SIDE));
  const drawing = work.getContext("2d", { willReadFrequently: true });
  const target = canvas.getContext("2d");
  if (!drawing || !target) return;
  const { naturalWidth, naturalHeight } = cover;
  const side = Math.min(naturalWidth, naturalHeight);
  const [x, y] = [(naturalWidth - side) / 2, (naturalHeight - side) / 2];
  for (let row = 0; row * SIDE < work.height; row++) {
    for (let column = 0; column * SIDE < work.width; column++) {
      const [across, down] = [column % 2, row % 2];
      drawing.setTransform(across ? -1 : 1, 0, 0, down ? -1 : 1, (column + across) * SIDE, (row + down) * SIDE);
      drawing.drawImage(cover, x, y, side, side, 0, 0, SIDE, SIDE);
    }
  }
  const pixels = drawing.getImageData(0, 0, work.width, work.height);
  soften(pixels.data, work.width, work.height, 4);
  tone(pixels.data);
  drawing.putImageData(pixels, 0, 0);
  canvas.width = work.width;
  canvas.height = work.height;
  target.drawImage(work, 0, 0);
}
