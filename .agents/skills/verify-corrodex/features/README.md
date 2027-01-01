# corrodex verification map

This directory is the maintained source for verifying the user-facing behavior of
corrodex. Read the index before driving the app, then use the matching feature file as
the recipe.

## Baseline preconditions

- Run `.agents/skills/verify-corrodex/scripts/doctor.sh` and get exit `0`.
- Every drive goes through `scripts/drive.sh`, which recreates the throwaway fixture at
  `/tmp/opencode/corrodex-verify/fixture` before each run: `alpha/inner.txt`,
  `beta-dir/`, `beta.txt`, `gamma.md`, `.hidden.txt`.
- Evidence lands in `/tmp/opencode/corrodex-verify/evidence/`.
- There is no long-lived instance: each drive is its own process, so runs cannot share
  state and two drives may run side by side.
- Never launch the real window (`cargo run` without a capture flag) during verification:
  it reads and writes the user's settings file.

## Driving conventions

- Start every recipe from a fresh `drive.sh` run unless its preconditions say otherwise.
- Prefer element keys over coordinates; a coordinate is only acceptable for a control
  that has no key (see `SKILL.md`).
- Treat every event literally. Key names are case-sensitive.
- Wait for typing to finish: `type` emits one character every 0.035 s.
- Capture at an `--at` time after the event being proven, and read the tree with `jq`.

## Proof and skip reporting

- Capture the user action and the resulting state, not only the final screen. Two
  captures at different `--at` times from the same script is the preferred shape.
- UI proof includes the element tree (keys, labels, text) and a PNG.
- Filesystem proof includes the fixture listing written next to the tree.
- Record the feature ID and entry point with every artifact.
- Report an unreachable path with the attempted command and the unmet precondition.
- Do not report a skipped entry point as verified through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph describing the user-visible
behavior. It then uses exactly four H2 sections in this order:

1. `Sub-features` lists short IDs with one line for each behavior.
2. `How to get to it (user POV)` lists every user entry point.
3. `Driving it with drive.sh` starts with `Preconditions:` and pairs each user action
   with an exact command and an observable result.
4. `Gotchas` lists traps that can waste or invalidate a verification run.

## Features

- [Browse and navigate](./browse-and-navigate.md) covers opening folders, going up,
  address jumps, completion, sidebar places, hidden files and folder/page history.
- [Filter the folder](./filter-folder.md) covers the search field: matching, empty state,
  clearing, opening a hit, and history page filtering.
- [Manage files](./manage-files.md) covers rename, batch rename, new folder, delete, and copy/paste
  with conflict handling.
- [Settings and keybindings](./settings-and-keybindings.md) covers the settings modal,
  its toggles, keybinding editor, reset confirmation, and history persistence.
- [Recent and Frequent pages](./history-pages.md) covers visit history, hero/card pages,
  activity summaries, page search, jumps, pins, suggestions, and Clear history.
- [Address bar completion](./address-completion.md) covers suggestions, keyboard and
  pointer acceptance, path styles, and selected-file errors.
- [Shortcuts and tooltips](./shortcuts-and-tooltips.md) covers the `?` cheat sheet, live
  rebinds, key swallowing, and control tooltips.
- [List and menus](./list-and-menus.md) covers type-ahead, header sorting, row and
  background context menus, Links/Sort submenus, and pins.
- [Terminal launch](./terminal-launch.md) covers opening a terminal in the current folder
  and its missing-terminal error.

Keybinding capture is included in the settings file via a live rebind; other surfaces
such as settings pointer controls beyond the toggles remain outside this seed map. Add a
feature file before claiming them verified.
