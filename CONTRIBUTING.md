# Contributing

## Branches and commits

Work happens on a branch named `feat/…` or `fix/…`. `main` only moves through a
pull request. The pull request title is the squash commit, and it follows
[Conventional Commits](https://www.conventionalcommits.org/):

`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`, `ci:`, `build:`, `perf:`

An optional scope in parentheses is allowed (`fix(clipboard): …`). The check
named **PR title** rejects anything else. A local hook is not used: it can be
skipped, and the check cannot.

A user-visible fix or feature updates [CHANGELOG.md](CHANGELOG.md) in the same
pull request, under `## Unreleased`.

## What CI runs

On pull requests, affected lanes run automatically based on changed paths (apply
the `full-ci` label to force every lane). Pushes to `main` and `merge_group`
runs always verify the full matrix:

- **frontend**: `pnpm lint` (Biome), `pnpm typecheck`, `pnpm test` (Vitest),
  `pnpm test:scripts`, `pnpm verify:invariants`, and `pnpm build:bundle`
- **audit**: `cargo deny check`, `cargo machete`, `pnpm audit --audit-level=high`,
  `actionlint`, `zizmor`, and `gitleaks`
- **rust-core**: `cargo fmt --check`, `cargo clippy`, and `cargo nextest`
  (unit + property tests) for `lb-core`
- **rust-linux**: cached Linux deps + `mold` linker, `cargo fmt --check`,
  `cargo clippy --workspace`, `cargo nextest run --workspace`, and X11 E2E tests
  under Xvfb (`docker/x11-tests.sh`). Running the ignored `lb-linux` `x11`
  integration test locally requires an EWMH window manager (such as `openbox`)
  inside Xvfb; prefer `sh docker/x11-tests.sh` over bare `xvfb-run`.
- **rust-windows**: Defender exclusion, `cargo clippy --workspace`,
  `cargo nextest run --workspace`, and `lb-win` examples compile check
- **gate**: aggregates all lanes into a single required status check

All CI jobs are in [.github/workflows/ci.yml](.github/workflows/ci.yml), and
weekly CodeQL + supply-chain scans live in
[.github/workflows/security.yml](.github/workflows/security.yml). A pull request
from a fork does not receive repository secrets.

## Merging and tags

Squash-merge. The squash message is the pull request title.

A release is a tag `vX.Y.Z` on a commit that is already in `main`. The same
number is in `package.json`, `src-tauri/tauri.conf.json` and every `Cargo.toml`.
[scripts/check-version.mjs](scripts/check-version.mjs) enforces that.
[CHANGELOG.md](CHANGELOG.md) has a `## X.Y.Z` section. An optional comment on
the next lines tells the status service whether the update is required:

```html
<!-- status force="false" min="0.0.0" message="" beta="false" -->
```

`message` must not contain a double quote. `beta="true"` asks official builds of
this version to show a Beta badge. The badge can later be hidden from the
status service without a new installer. The workflow builds the Windows
installer and the Linux packages, signs them, publishes the GitHub release, then
sends the notes to the status service.

## Secrets that stay out of this repository

The status service is a separate project. This repository never contains its
admin token or the Supabase service role key.

Official installers are signed with minisign. The public key is in
`src-tauri/tauri.conf.json`. The private key is a GitHub Actions secret,
`TAURI_SIGNING_PRIVATE_KEY`. The matching key file is kept outside both
repositories. Its first line says `rsign encrypted secret key`; that is the
usual label, and this key has no password, so
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` stays empty. Fork pull requests cannot
read the secret, so they cannot publish an update that official builds will
install.

One more secret, `ADMIN_TOKEN`, is used only by the release and announce workflows.
They send it to `https://little-box.site`, the address written in both files, in
`src-tauri/src/status.rs` and in `src-tauri/tauri.conf.json`.

## Branch protection

These switches are in the GitHub repository settings. The workflow files cannot
turn them on.

On `main`:

- require a pull request before merging
- require the checks **CI / gate** and **PR title / conventional**
- block force pushes

Restrict who can push tags matching `v*` to the maintainers. A tag from another
branch fails the release workflow, because the tagged commit must be contained
in `main`.
