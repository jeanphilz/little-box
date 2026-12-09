// Sends a signed release to the status service. Asset URLs point at the GitHub release.
import { readFileSync } from "node:fs";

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

function asset(name, signaturePath) {
  return {
    url: `https://github.com/${repository}/releases/download/${tag}/${name}`,
    signature: readFileSync(signaturePath, "utf8").trim(),
  };
}

const windows = process.argv[3];
const windowsSig = process.argv[4];
const linux = process.argv[5];
const linuxSig = process.argv[6];

const body = {
  ...notes,
  platforms: {
    "windows-x86_64": asset(windows, windowsSig),
    "linux-x86_64": asset(linux, linuxSig),
  },
};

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
