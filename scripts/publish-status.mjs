// Sends a signed release to the status service. Asset URLs point at the GitHub release.
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

export function buildReleaseBody({
  notes,
  repository,
  tag,
  windows,
  windowsSig,
  linux,
  linuxSig,
  linuxDeb,
  linuxDebSig,
}) {
  const asset = (name, signaturePath) => ({
    url: `https://github.com/${repository}/releases/download/${tag}/${name}`,
    signature: readFileSync(signaturePath, "utf8").trim(),
  });

  const linuxAppImage = asset(linux, linuxSig);
  const platforms = {
    "windows-x86_64": asset(windows, windowsSig),
    "linux-x86_64": linuxAppImage,
    "linux-x86_64-appimage": linuxAppImage,
  };
  if (linuxDeb && linuxDebSig) {
    platforms["linux-x86_64-deb"] = asset(linuxDeb, linuxDebSig);
  }

  return { ...notes, platforms };
}

async function main() {
  const origin = process.env.STATUS_API_URL ?? "";
  const token = process.env.ADMIN_TOKEN ?? "";
  const repository = process.env.GITHUB_REPOSITORY ?? "";
  const tag = process.env.TAG ?? "";
  const notes = JSON.parse(readFileSync(process.argv[2], "utf8"));

  if (!origin.startsWith("https://") || origin.endsWith("/")) {
    console.error("STATUS_API_URL must be an https origin without a trailing slash");
    process.exit(1);
  }
  if (token.length < 16) {
    console.error("ADMIN_TOKEN is missing");
    process.exit(1);
  }

  const body = buildReleaseBody({
    notes,
    repository,
    tag,
    windows: process.argv[3],
    windowsSig: process.argv[4],
    linux: process.argv[5],
    linuxSig: process.argv[6],
    linuxDeb: process.argv[7],
    linuxDebSig: process.argv[8],
  });

  const response = await fetch(`${origin}/api/admin/release`, {
    method: "POST",
    headers: {
      authorization: `Bearer ${token}`,
      "content-type": "application/json",
    },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    console.error(`status service answered ${response.status}`);
    process.exit(1);
  }
  console.log(`published ${notes.version}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main();
}
