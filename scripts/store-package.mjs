// Builds the Microsoft Store package (.msix) from an already built program.
// The Store signs it: the file made here is not signed and cannot be installed
// by hand. `--folder-only` stops before packing, to register the folder with
// Add-AppxPackage -Register (see docs/microsoft-store.md).
//
//   node scripts/store-package.mjs [--exe path] [--out folder] [--folder-only]
//
// The identity is given by Partner Center once the name is reserved:
//   STORE_IDENTITY_NAME, STORE_PUBLISHER, STORE_PUBLISHER_NAME, STORE_DISPLAY_NAME

import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ICONS = path.join(ROOT, "src-tauri/icons");
/** Icon of the taskbar, without a coloured plate behind it. */
const UNPLATED = { 32: "32x32.png", 64: "64x64.png", 256: "128x128@2x.png" };

const escapeXml = (text) =>
  text.replace(
    /[&<>"]/g,
    (sign) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[sign],
  );

/** Fills the manifest. Every name must be known, and every known name used. */
export function fillManifest(template, values) {
  if (!/^[1-9]\d*\.\d+\.\d+$/.test(values.VERSION ?? "")) {
    throw new Error(`the Store refuses version ${values.VERSION}`);
  }
  if (!/^[A-Za-z0-9.-]{3,50}$/.test(values.NAME ?? ""))
    throw new Error(`identity name: ${values.NAME}`);
  if (!values.PUBLISHER?.startsWith("CN=")) throw new Error(`publisher: ${values.PUBLISHER}`);
  return template.replace(/\{\{([A-Z_]+)\}\}/g, (hole, name) => {
    if (name === "NAMES") return hole;
    if (!values[name]) throw new Error(`missing ${name}`);
    return escapeXml(values[name]);
  });
}

/** The newest Windows SDK that has this tool. */
function sdkTool(name) {
  const bin = path.join(process.env["ProgramFiles(x86)"] ?? "", "Windows Kits/10/bin");
  const versions = existsSync(bin)
    ? readdirSync(bin).filter((entry) => entry.startsWith("10."))
    : [];
  const found = versions
    .sort((a, b) => b.localeCompare(a, "en", { numeric: true }))
    .map((version) => path.join(bin, version, "x64", name))
    .find((file) => existsSync(file));
  if (!found) throw new Error(`${name} not found: install the Windows SDK`);
  return found;
}

function run(tool, args) {
  try {
    execFileSync(sdkTool(tool), args, { stdio: "pipe" });
  } catch (error) {
    throw new Error(`${tool}: ${error.stdout?.toString().trim() || error.message}`);
  }
}

function main() {
  const { values } = parseArgs({
    options: {
      exe: { type: "string", default: path.join(ROOT, "src-tauri/target/release/little-box.exe") },
      out: { type: "string", default: path.join(ROOT, "src-tauri/target/store") },
      "folder-only": { type: "boolean", default: false },
    },
  });
  const { version } = JSON.parse(readFileSync(path.join(ROOT, "package.json"), "utf8"));
  const manifest = fillManifest(
    readFileSync(path.join(ROOT, "src-tauri/store/AppxManifest.xml"), "utf8"),
    {
      NAME: process.env.STORE_IDENTITY_NAME,
      PUBLISHER: process.env.STORE_PUBLISHER,
      PUBLISHER_NAME: process.env.STORE_PUBLISHER_NAME,
      DISPLAY_NAME: process.env.STORE_DISPLAY_NAME || "little-box",
      EXECUTABLE: path.basename(values.exe),
      VERSION: version,
    },
  );

  const out = path.resolve(values.out);
  const folder = path.join(out, "package");
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(path.join(folder, "icons"), { recursive: true });
  writeFileSync(path.join(folder, "AppxManifest.xml"), manifest);
  copyFileSync(values.exe, path.join(folder, path.basename(values.exe)));
  for (const [, icon] of manifest.matchAll(/icons\\([\w.-]+\.png)/g)) {
    copyFileSync(path.join(ICONS, icon), path.join(folder, "icons", icon));
  }
  for (const [size, icon] of Object.entries(UNPLATED)) {
    for (const form of ["unplated", "lightunplated"]) {
      copyFileSync(
        path.join(ICONS, icon),
        path.join(folder, "icons", `Square44x44Logo.targetsize-${size}_altform-${form}.png`),
      );
    }
  }
  // The index that makes Windows find the icons without a plate.
  const config = path.join(out, "priconfig.xml");
  run("makepri.exe", ["createconfig", "/cf", config, "/dq", "en-US", "/o"]);
  run("makepri.exe", [
    "new",
    "/pr",
    folder,
    "/cf",
    config,
    "/of",
    path.join(folder, "resources.pri"),
    "/o",
  ]);
  if (values["folder-only"]) {
    console.log(folder);
    return;
  }
  const file = path.join(out, `little-box_${version}_x64.msix`);
  run("makeappx.exe", ["pack", "/d", folder, "/p", file, "/o"]);
  console.log(file);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
