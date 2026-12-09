// Exits if the tag and the version fields disagree.
import { readFileSync } from "node:fs";

const version = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) {
  console.error("usage: node scripts/check-version.mjs 0.2.7");
  process.exit(1);
}

const files = [
  "package.json",
  "src-tauri/tauri.conf.json",
  "src-tauri/Cargo.toml",
  "src-tauri/crates/lb-core/Cargo.toml",
  "src-tauri/crates/lb-win/Cargo.toml",
  "src-tauri/crates/lb-linux/Cargo.toml",
];

let failed = false;
for (const file of files) {
  const text = readFileSync(file, "utf8");
  const found = text.match(/"version": "([^"]+)"/)?.[1] ?? text.match(/^version = "([^"]+)"/m)?.[1];
  if (found !== version) {
    console.error(`${file}: ${found ?? "missing"} (expected ${version})`);
    failed = true;
  }
}
if (failed) process.exit(1);
console.log(`version ${version}`);
