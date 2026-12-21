# Settings and keybindings

The settings modal opens from the toolbar, the menu or `mod+comma`; its General page
changes preferences as they are made, and its Keybindings page shows and edits every
shortcut.

## Sub-features

- `settings-open` opens the modal over the list with `mod+comma`.
- `settings-general-page` shows the preferences: hidden files, folders first, sort key
  and direction, click mode, UI scale, restore session.
- `settings-toggle-hidden` flips a preference by clicking its switch.
- `settings-keybindings-page` shows every action's chords and conflict warnings.
- `settings-close` leaves the modal with Escape or the close button.

## How to get to it (user POV)

- Press `mod+comma`, click the Settings toolbar button, or choose Settings in the
  context menu (`menu-settings`).
- Switch pages with the General / Keybindings segmented control in the header.
- Escape closes one level at a time (an open sort menu, then the modal).

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- Default window size (1120x760): pointer coordinates below depend on it.

- **Open the modal.** Script `[{"t":0.1,"type":"key","name":",","cmd":true}]`, run with
  `--at 0.40`. The tree has `settings-sheet` (role `dialog`, label `Settings`), and the
  text includes `Show hidden files`, `UI scale`, `Changes apply immediately`.
- **Toggle a preference by pointer.** Extend the script with
  `{"t":0.4,"x":881,"y":150,"type":"tap"}` (the centre of the `Show hidden files`
  switch, from the tree's `rect` of `[862,139,38,22]`) and capture at `--at 0.80`. The
  row `entry-.hidden.txt` appears in the list behind the modal.
- **General page as a scene.** Run `drive.sh '[]' settings-scene --at 0.5 --scene settings`.
  The modal opens on General with hidden files already on.
- **Keybindings page.** Run `drive.sh '[]' keybindings-scene --at 0.5 --scene keybindings`.
  The sheet shows `Pin folder` and `Copy path`, each with a warning line - `Also used by
  Copy path` and `Also used by Pin folder` - because the scene binds Pin to
  `mod+shift+c`.
- **Close.** Add `{"t":0.9,"type":"key","name":"Escape"}` and capture at `--at 1.0`:
  `settings-sheet` is gone from the tree.
- **Proof.** Keep the opening tree + PNG, the toggled tree (showing the hidden row), and
  the keybindings scene tree.

## Gotchas

- Most settings controls have no element keys (only the sheet and its layer do). Tap
  them by coordinates taken from a tree dump: dump once, read the target's `rect`,
  centre it, tap in a second run. The layout is deterministic at a fixed `--size`.
- The `--scene settings` demo turns hidden files on, so it can't prove the toggle; use
  the `mod+comma` run for that.
- The Keybindings `Rebind` pencil buttons are also pointer-only, one per row, all
  labeled `Rebind`: identify the row's button by proximity to the action's text element
  in the tree. This flow is not mapped yet - add a journey before claiming it verified.
- In a real window every change is written to `~/.config/corrodex/settings.toml`
  immediately. Capture runs (`--snap`, `--script`, `--tree`) never read or write it, so
  verification cannot dirty the user's preferences.
- `mod+comma` needs `"cmd": true` with the comma key: `{"type":"key","name":",","cmd":true}`.
