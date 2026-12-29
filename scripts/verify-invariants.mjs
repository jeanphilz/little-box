// Verifies repository-wide contracts and invariants before build/release:
// 1. Version parity across JS, Tauri, Cargo manifests, and settings VERSION_LABEL.
// 2. Five-locale i18n parity, placeholder consistency, HTML key coverage, and Rust locales.
// 3. Frontend invoke() calls against Tauri generate_handler![] commands.
// 4. Tauri CSP, global isolation, updater/status origin parity, and capabilities.

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const errors = [];

function read(relativePath) {
  return readFileSync(path.join(ROOT, relativePath), "utf8");
}

function fail(message) {
  errors.push(message);
}

// 1. Version parity
function checkVersions() {
  const pkg = JSON.parse(read("package.json"));
  const version = pkg.version;
  try {
    execFileSync(process.execPath, [path.join(ROOT, "scripts/check-version.mjs"), version], {
      cwd: ROOT,
      stdio: "pipe",
    });
  } catch (error) {
    fail(`version sync failed: ${error.stderr?.toString() || error.message}`);
  }

  const settingsRs = read("src-tauri/src/settings.rs");
  const labelMatch = settingsRs.match(/const\s+VERSION_LABEL:\s*&str\s*=\s*"([^"]+)";/);
  if (!labelMatch) {
    fail("src-tauri/src/settings.rs: missing VERSION_LABEL constant");
  } else if (!labelMatch[1].startsWith(`${version}.`)) {
    fail(
      `src-tauri/src/settings.rs: VERSION_LABEL "${labelMatch[1]}" does not start with "${version}."`,
    );
  }
}

// Parse a JS/TS dictionary object literal from src/i18n.ts without eval.
function extractDictionary(source, name) {
  const decl = new RegExp(`^const\\s+${name}(?::\\s*Dictionary)?\\s*=\\s*\\{`, "m");
  const match = decl.exec(source);
  if (!match) {
    fail(`src/i18n.ts: missing dictionary "${name}"`);
    return null;
  }
  const start = match.index + match[0].length;
  const end = source.indexOf("\n};", start);
  if (end < 0) {
    fail(`src/i18n.ts: unterminated dictionary "${name}"`);
    return null;
  }
  const body = source.slice(start, end);
  const map = new Map();
  const entryRegex = /^\s*"([^"]+)"\s*:\s*"((?:[^"\\]|\\.)*)"\s*,?\s*$/gm;
  for (const entry of body.matchAll(entryRegex)) {
    const [, key, rawValue] = entry;
    if (map.has(key)) {
      fail(`src/i18n.ts (${name}): duplicate key "${key}"`);
    }
    map.set(key, rawValue);
  }
  return map;
}

function placeholders(text) {
  return [...text.matchAll(/\{([a-zA-Z0-9_]+)\}/g)].map((m) => m[1]).sort();
}

// 2. i18n parity across TS, HTML, and Rust
function checkI18n() {
  const i18nTs = read("src/i18n.ts");
  const dictListMatch = i18nTs.match(
    /const\s+dictionaries:\s*Record<string,\s*Dictionary>\s*=\s*\{([^}]+)\}/,
  );
  if (!dictListMatch) {
    fail("src/i18n.ts: missing dictionaries export map");
    return;
  }
  const tsLocales = dictListMatch[1]
    .split(",")
    .map((part) => part.trim().split(":")[0].trim())
    .filter(Boolean)
    .sort();

  const en = extractDictionary(i18nTs, "en");
  if (!en || en.size === 0) {
    fail("src/i18n.ts: reference dictionary 'en' is empty");
    return;
  }

  for (const locale of tsLocales) {
    if (locale === "en") continue;
    const dict = extractDictionary(i18nTs, locale);
    if (!dict) continue;
    for (const [key, enValue] of en) {
      if (!dict.has(key)) {
        fail(`src/i18n.ts (${locale}): missing key "${key}"`);
        continue;
      }
      const expectedArgs = placeholders(enValue);
      const actualArgs = placeholders(dict.get(key));
      if (JSON.stringify(expectedArgs) !== JSON.stringify(actualArgs)) {
        fail(
          `src/i18n.ts (${locale}): placeholder mismatch for "${key}" (expected [${expectedArgs}], got [${actualArgs}])`,
        );
      }
    }
    for (const key of dict.keys()) {
      if (!en.has(key)) {
        fail(`src/i18n.ts (${locale}): extra key "${key}" not present in en`);
      }
    }
  }

  for (const htmlFile of [
    "index.html",
    "popup.html",
    "update.html",
    "widgets.html",
    "capsule.html",
    "saver.html",
    "color.html",
  ]) {
    const html = read(htmlFile);
    for (const match of html.matchAll(/data-i18n(?:-(?:placeholder|label))?="([^"]+)"/g)) {
      const key = match[1];
      if (!en.has(key)) {
        fail(`${htmlFile}: unknown i18n key "${key}"`);
      }
    }
  }

  const localeRs = read("src-tauri/crates/lb-core/src/locale.rs");
  const supportedMatch = localeRs.match(
    /pub\s+const\s+SUPPORTED:\s*\[&str;\s*\d+\]\s*=\s*\[([^\]]+)\]/,
  );
  if (!supportedMatch) {
    fail("src-tauri/crates/lb-core/src/locale.rs: missing SUPPORTED array");
  } else {
    const rustLocales = [...supportedMatch[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]).sort();
    if (JSON.stringify(rustLocales) !== JSON.stringify(tsLocales)) {
      fail(
        `locale mismatch between lb-core/locale.rs [${rustLocales}] and src/i18n.ts [${tsLocales}]`,
      );
    }
  }

  const tauriI18nRs = read("src-tauri/src/i18n.rs");
  for (const locale of tsLocales) {
    if (locale === "en") continue;
    if (!new RegExp(`"${locale}"\\s*=>\\s*Strings\\s*\\{`).test(tauriI18nRs)) {
      fail(`src-tauri/src/i18n.rs: missing tray strings arm for "${locale}"`);
    }
  }
}

function collectTsFiles(dir) {
  const results = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...collectTsFiles(full));
    } else if (entry.name.endsWith(".ts") && !entry.name.endsWith(".test.ts")) {
      results.push(full);
    }
  }
  return results;
}

// Extract static string literals passed as first argument to invoke(...) or invoke<...>(...).
function findStaticInvokes(source) {
  const commands = [];
  let index = 0;
  while (index < source.length) {
    const hit = source.indexOf("invoke", index);
    if (hit < 0) break;
    const before = hit > 0 ? source[hit - 1] : " ";
    if (/[a-zA-Z0-9_$]/.test(before)) {
      index = hit + 6;
      continue;
    }
    let pos = hit + 6;
    while (pos < source.length && /\s/.test(source[pos])) pos++;
    if (source[pos] === "<") {
      let depth = 1;
      pos++;
      while (pos < source.length && depth > 0) {
        if (source[pos] === "<") depth++;
        else if (source[pos] === ">") depth--;
        pos++;
      }
      while (pos < source.length && /\s/.test(source[pos])) pos++;
    }
    if (source[pos] === "(") {
      pos++;
      while (pos < source.length && /\s/.test(source[pos])) pos++;
      const quote = source[pos];
      if (quote === '"' || quote === "'") {
        const end = source.indexOf(quote, pos + 1);
        if (end > pos + 1) {
          commands.push(source.slice(pos + 1, end));
        }
      }
    }
    index = hit + 6;
  }
  return commands;
}

// 3. Frontend <-> Rust Tauri IPC contract
function checkIpcContract() {
  const libRs = read("src-tauri/src/lib.rs");
  const handlerMatch = libRs.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
  if (!handlerMatch) {
    fail("src-tauri/src/lib.rs: missing tauri::generate_handler![]");
    return;
  }
  const backendCommands = new Set(
    [...handlerMatch[1].matchAll(/[a-z_]+::([a-z0-9_]+)\s*,/g)].map((m) => m[1]),
  );

  for (const file of collectTsFiles(path.join(ROOT, "src"))) {
    const rel = path.relative(ROOT, file);
    const source = readFileSync(file, "utf8");
    for (const command of findStaticInvokes(source)) {
      if (!backendCommands.has(command)) {
        fail(`${rel}: invoke("${command}") is not registered in tauri::generate_handler![]`);
      }
    }
  }
}

// 4. Tauri security & configuration invariants
function checkTauriSecurity() {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
  if (conf.app?.withGlobalTauri !== false) {
    fail("src-tauri/tauri.conf.json: app.withGlobalTauri must be false");
  }
  const csp = conf.app?.security?.csp;
  if (typeof csp !== "string" || csp.trim().length === 0) {
    fail("src-tauri/tauri.conf.json: app.security.csp must be a non-empty string");
  } else if (csp.includes("unsafe-eval")) {
    fail("src-tauri/tauri.conf.json: app.security.csp must not allow 'unsafe-eval'");
  }

  const endpoint = conf.plugins?.updater?.endpoints?.[0];
  const statusRs = read("src-tauri/src/status.rs");
  const originMatch = statusRs.match(/pub\s+const\s+ORIGIN:\s*&str\s*=\s*"([^"]+)";/);
  if (!endpoint || !originMatch) {
    fail("missing updater endpoint or status::ORIGIN constant");
  } else {
    const endpointOrigin = new URL(endpoint).origin;
    if (endpointOrigin !== originMatch[1]) {
      fail(
        `origin mismatch: tauri.conf.json updater endpoint (${endpointOrigin}) != status.rs ORIGIN (${originMatch[1]})`,
      );
    }
  }

  const cap = JSON.parse(read("src-tauri/capabilities/default.json"));
  if (!Array.isArray(cap.windows) || cap.windows.length === 0) {
    fail("src-tauri/capabilities/default.json: windows must be non-empty");
  }
  if (!Array.isArray(cap.permissions) || cap.permissions.length === 0) {
    fail("src-tauri/capabilities/default.json: permissions must be non-empty");
  }
}

checkVersions();
checkI18n();
checkIpcContract();
checkTauriSecurity();

if (errors.length > 0) {
  console.error(`Invariant verification failed (${errors.length} error(s)):`);
  for (const err of errors) {
    console.error(`  - ${err}`);
  }
  process.exit(1);
}

console.log("All repository invariants verified.");
