# Code signing policy

**Today**: the packages of the Microsoft Store are signed by Microsoft. The installers of
the [releases](https://github.com/jeanphilz/little-box/releases) carry no Windows
certificate yet, so SmartScreen may warn. Updates are always checked against the public
key built into the application, and refused if the signature does not match.

**Planned**: free signing by the [SignPath Foundation](https://signpath.org), which signs
open-source programs under its own name. It has to accept the project first. This page
will then carry the attribution that it asks for.

## Roles

- Authors, reviewers and approvers: [jeanphilz](https://github.com/jeanphilz). Changes by
  other people go through a reviewed pull request.
- Every release is built by [GitHub Actions](../.github/workflows/release.yml) from a tag
  of `main`, and is approved by hand.
- Two-factor authentication is required for those who approve.

## Privacy

little-box asks `little-box.site` whether a new version exists. It sends how often each
module is used only if you accept, and nothing else: see the
[terms and privacy](https://little-box.site/conditions). What you type, copy or search
stays on your computer. The notifications shown in the capsule are read from the screen, kept in
memory while they are shown, and neither saved nor sent. If you send an activation key, or pay for
the premium widgets on the website, it also sends the key or the request with the version, the
system and a random number of this installation. If you turn on the lyrics of the launcher, which
are off by default,
the title and the artist of what you play are sent to `lrclib.net`. If you choose a city for
the weather widget, its position, to about a kilometre, is sent to `api.met.no` (MET Norway); the name you
look for is sent to `nominatim.openstreetmap.org`.

## Changes to the system, and removal

Automatic start and the two Windows settings change only when you ask for it. Uninstall
from Windows Settings > Apps: the previous values are put back.
