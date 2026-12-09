# Changelog

The release workflow reads the section whose title is the tag, without the leading `v`.
Optional status fields sit in an HTML comment on the line after the title:

<!-- status force="false" min="0.0.0" message="" beta="false" -->

`force` asks official builds that are still behind this version to install it.
`min` does the same for every build older than that version. `message` is the
sentence shown above the lists. `beta` shows a badge on official builds of this
version. It can be changed later on the status service.

## Unreleased

### Features

- None yet.

### Fixes

- None yet.

## 0.2.7

<!-- status force="false" min="0.0.0" message="" beta="true" -->

### Features

- Official builds ask the status service about updates and can be required to install a critical one.
- After the terms are accepted, opening or switching on a module adds to an aggregate count. No name, keystroke, window title or clipboard is sent.
- The status service can show or hide a Beta badge on this version.

### Fixes

- None yet.
