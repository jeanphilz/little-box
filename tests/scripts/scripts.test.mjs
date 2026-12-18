import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

function runScript(relativePath, args = [], env = {}) {
  return execFileSync(process.execPath, [path.join(ROOT, relativePath), ...args], {
    cwd: ROOT,
    env: { ...process.env, ...env },
    encoding: "utf8",
  });
}

function expectFail(relativePath, args = [], env = {}) {
  assert.throws(
    () => runScript(relativePath, args, env),
    (err) => typeof err.status === "number" && err.status !== 0,
  );
}

test("check-version accepts the matching repository version and rejects mismatches", () => {
  const pkg = JSON.parse(readFileSync(path.join(ROOT, "package.json"), "utf8"));
  const out = runScript("scripts/check-version.mjs", [pkg.version]);
  assert.match(out, new RegExp(`version ${pkg.version.replaceAll(".", "\\.")}`));

  expectFail("scripts/check-version.mjs", ["99.99.99"]);
  expectFail("scripts/check-version.mjs", ["not-semver"]);
});

test("changelog extracts structured JSON for released version and filters None yet", () => {
  const json = JSON.parse(runScript("scripts/changelog.mjs", ["0.2.7"]));
  assert.equal(json.version, "0.2.7");
  assert.equal(json.force, false);
  assert.equal(json.minVersion, "0.0.0");
  assert.equal(json.message, "");
  assert.equal(json.beta, true);
  assert.equal(json.features.length, 3);
  assert.deepEqual(json.fixes, []);

  expectFail("scripts/changelog.mjs", ["99.99.99"]);
  expectFail("scripts/changelog.mjs", ["bad"]);
});

test("publish-status validates STATUS_API_URL and ADMIN_TOKEN before network calls", () => {
  const tempDir = mkdtempSync(path.join(tmpdir(), "lb-script-test-"));
  try {
    const notesPath = path.join(tempDir, "notes.json");
    writeFileSync(notesPath, JSON.stringify({ version: "0.2.7" }));

    expectFail("scripts/publish-status.mjs", [notesPath], {
      STATUS_API_URL: "http://insecure.example.com",
      ADMIN_TOKEN: "0123456789abcdef",
    });
    expectFail("scripts/publish-status.mjs", [notesPath], {
      STATUS_API_URL: "https://example.com/",
      ADMIN_TOKEN: "0123456789abcdef",
    });
    expectFail("scripts/publish-status.mjs", [notesPath], {
      STATUS_API_URL: "https://example.com",
      ADMIN_TOKEN: "short",
    });
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});

test("verify-invariants passes on the current repository", () => {
  const out = runScript("scripts/verify-invariants.mjs");
  assert.match(out, /All repository invariants verified/);
});
