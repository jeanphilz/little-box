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

- A softer, quieter design: hairline borders, layered shadows, rounded corners, system fonts. "Simple" is now the default style; "Sketch" stays available in Settings.
- Each accent color is checked for contrast in light and dark, and selected states no longer rely on color alone (check marks, bars, rings).
- Support for increased contrast and Windows high contrast.

### Fixes

- Contrast: green and red accents, and the disk map's media, programs and documents colors, now reach 4.5:1 for their text.
- A single solid focus ring replaces the dashed one; screen readers read the accent color names in the chosen language.

## 0.2.7

<!-- status force="false" min="0.0.0" message="" beta="true" -->

### Features

- Official builds ask the status service about updates and can be required to install a critical one.
- After the terms are accepted, opening or switching on a module adds to an aggregate count. No name, keystroke, window title or clipboard is sent.
- The status service can show or hide a Beta badge on this version.

### Fixes

- None yet.
