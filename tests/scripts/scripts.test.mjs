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

  const stable = JSON.parse(runScript("scripts/changelog.mjs", ["1.0.0"]));
  assert.equal(stable.version, "1.0.0");
  assert.equal(stable.beta, false);
  assert.ok(
    stable.features.some(
      (line) => line.startsWith("Launcher: 15 plugins") && line.endsWith("`?` lists them."),
    ),
  );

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
      ADMIN_TOKEN: "a".repeat(16),
    });
    expectFail("scripts/publish-status.mjs", [notesPath], {
      STATUS_API_URL: "https://example.com/",
      ADMIN_TOKEN: "a".repeat(16),
    });
    expectFail("scripts/publish-status.mjs", [notesPath], {
      STATUS_API_URL: "https://example.com",
      ADMIN_TOKEN: "short",
    });
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});

test("publish-status builds updater payload including Linux deb and AppImage targets", async () => {
  const { buildReleaseBody } = await import("../../scripts/publish-status.mjs");
  const tempDir = mkdtempSync(path.join(tmpdir(), "lb-publish-body-"));
  try {
    const winSig = path.join(tempDir, "win.sig");
    const appImageSig = path.join(tempDir, "appimage.sig");
    const debSig = path.join(tempDir, "deb.sig");
    writeFileSync(winSig, "sig-win\n");
    writeFileSync(appImageSig, "sig-appimage\n");
    writeFileSync(debSig, "sig-deb\n");

    const body = buildReleaseBody({
      notes: { version: "0.3.0", features: [], fixes: [] },
      repository: "jeanphilz/little-box",
      tag: "v0.3.0",
      windows: "little-box_0.3.0_x64-setup.exe",
      windowsSig: winSig,
      linux: "little-box_0.3.0_amd64.AppImage",
      linuxSig: appImageSig,
      linuxDeb: "little-box_0.3.0_amd64.deb",
      linuxDebSig: debSig,
    });

    assert.equal(
      body.platforms["windows-x86_64"].url,
      "https://github.com/jeanphilz/little-box/releases/download/v0.3.0/little-box_0.3.0_x64-setup.exe",
    );
    assert.equal(body.platforms["windows-x86_64"].signature, "sig-win");
    assert.equal(
      body.platforms["linux-x86_64"].url,
      "https://github.com/jeanphilz/little-box/releases/download/v0.3.0/little-box_0.3.0_amd64.AppImage",
    );
    assert.deepEqual(body.platforms["linux-x86_64-appimage"], body.platforms["linux-x86_64"]);
    assert.equal(
      body.platforms["linux-x86_64-deb"].url,
      "https://github.com/jeanphilz/little-box/releases/download/v0.3.0/little-box_0.3.0_amd64.deb",
    );
    assert.equal(body.platforms["linux-x86_64-deb"].signature, "sig-deb");
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});

test("verify-invariants passes on the current repository", () => {
  const out = runScript("scripts/verify-invariants.mjs");
  assert.match(out, /All repository invariants verified/);
});
