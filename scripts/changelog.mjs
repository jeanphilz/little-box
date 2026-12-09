// Prints the changelog section for one version as JSON:
// { version, force, minVersion, message, beta, features, fixes }
import { readFileSync } from "node:fs";

const version = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) {
  console.error("usage: node scripts/changelog.mjs 0.2.7");
  process.exit(1);
}

const text = readFileSync(new URL("../CHANGELOG.md", import.meta.url), "utf8");
const heading = new RegExp(`^## ${version.replaceAll(".", "\\.")}\\s*$`, "m");
const start = text.search(heading);
if (start < 0) {
  console.error(`CHANGELOG.md has no section ## ${version}`);
  process.exit(1);
}
const rest = text.slice(start).split("\n").slice(1).join("\n");
const next = rest.search(/^## /m);
const section = next < 0 ? rest : rest.slice(0, next);

const status = section.match(
  /<!--\s*status\s+force="(true|false)"\s+min="(\d+\.\d+\.\d+)"\s+message="([^"]*)"(?:\s+beta="(true|false)")?\s*-->/,
);

function list(title) {
  const block = section.split(/^### /m).find((part) => part.startsWith(title));
  if (!block) return [];
  return block
    .split("\n")
    .filter((line) => line.startsWith("- "))
    .map((line) => line.slice(2).trim())
    .filter((line) => line.length > 0 && line !== "None yet.");
}

process.stdout.write(
  JSON.stringify({
    version,
    force: status?.[1] === "true",
    minVersion: status?.[2] ?? "0.0.0",
    message: status?.[3] ?? "",
    beta: status?.[4] === "true",
    features: list("Features"),
    fixes: list("Fixes"),
  }),
);
