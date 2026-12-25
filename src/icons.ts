// Interface icons and web search logos, drawn as inline SVG.
//
// Menus and cards reference an icon of the sprite with `<use href="#i-name">`;
// `installIcons` adds that sprite to the page. Anywhere else, `iconElement`
// draws one icon on its own.

import { colorSymbols } from "./color-icons";
import { LOGOS } from "./engine-logos";
import { ICONS } from "./icon-set";

export type IconName = keyof typeof ICONS;

const SVG = "http://www.w3.org/2000/svg";

/** Adds the sprite of all the icons to the page, once. */
export function installIcons() {
  if (document.getElementById("icon-sprite")) return;
  const sprite = document.createElementNS(SVG, "svg");
  sprite.id = "icon-sprite";
  sprite.setAttribute("width", "0");
  sprite.setAttribute("height", "0");
  sprite.setAttribute("aria-hidden", "true");
  sprite.style.position = "absolute";
  sprite.innerHTML = Object.entries(ICONS)
    .map(([name, markup]) => `<symbol id="i-${name}" viewBox="0 0 24 24">${markup}</symbol>`)
    .join("");
  sprite.innerHTML += colorSymbols();
  document.body.prepend(sprite);
}

/** An icon of the sprite, as an element. */
export function iconElement(name: IconName, className = "line-icon") {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("class", className);
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS(SVG, "use");
  use.setAttribute("href", `#i-${name}`);
  svg.append(use);
  return svg;
}

/** Logo of a web search engine; an unknown one gets a magnifying glass. */
export function engineLogo(engine: string, className = "engine-logo") {
  const logo = LOGOS[engine];
  if (!logo) return iconElement("search", `line-icon ${className}`);
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("class", className);
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", logo.path);
  path.setAttribute("fill", logo.color);
  svg.append(path);
  return svg;
}

/** Icon of a file by its extension. */
export function fileIcon(name: string): IconName {
  const extension = name.includes(".") ? (name.split(".").pop() ?? "").toLowerCase() : "";
  if (["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "ico", "heic", "avif"].includes(extension)) {
    return "image";
  }
  if (["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus"].includes(extension)) return "music";
  if (["mp4", "mkv", "avi", "mov", "webm", "wmv"].includes(extension)) return "video";
  if (["zip", "7z", "rar", "tar", "gz", "xz", "bz2", "iso"].includes(extension)) return "archive";
  if (
    ["js", "ts", "tsx", "jsx", "rs", "py", "c", "cpp", "h", "cs", "java", "go", "json", "html", "css", "sh", "ps1"].includes(extension)
  ) {
    return "code";
  }
  if (["txt", "md", "pdf", "doc", "docx", "odt", "rtf", "xls", "xlsx", "csv", "ppt", "pptx"].includes(extension)) {
    return "text";
  }
  return "file";
}
