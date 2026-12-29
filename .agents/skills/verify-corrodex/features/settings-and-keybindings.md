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
- `settings-reset` confirms Reset all settings, then restores defaults while keeping pins
  and visit history.
- `settings-rebind` captures a new shortcut with the pencil button, reports capture errors
  for invalid keys, and Escape cancels capture without closing Settings.
- `settings-history` persists `[history]` entries and Clear history; Settings can open over
  Recent/Frequent.

## How to get to it (user POV)

- Press `mod+comma`, click the Settings toolbar button, or choose Settings in the folder
  context menu (`menu-settings`).
- Switch pages with the General / Keybindings segmented control in the header.
- Escape unwinds one level at a time (key capture, then an open sort menu, then a prompt
  such as Reset all settings, then the modal).
- Recent/Frequent pages can open Settings with `mod+comma`; Clear history is the page
  header button, not inside Settings.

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
- **General page as a scene.** Create an empty script
  `/tmp/opencode/corrodex-verify/scripts/empty.json` containing `[]`, then run
  `drive.sh /tmp/opencode/corrodex-verify/scripts/empty.json settings-scene --at 0.5 --scene settings`.
  The modal opens on General with hidden files already on.
- **Keybindings page.** Run
  `drive.sh /tmp/opencode/corrodex-verify/scripts/empty.json keybindings-scene --at 0.5 --scene keybindings`.
  The sheet shows `Pin folder` and `Copy path`, each with a warning line - `Also used by
  Copy path` and `Also used by Pin folder` - because the scene binds Pin to
  `mod+shift+c`.
- **Close.** Add `{"t":0.9,"type":"key","name":"Escape"}` and capture at `--at 1.0`:
  `settings-sheet` is gone from the tree.
- **Reset confirmation.** Open Settings (`mod+comma`), tap the footer `Reset all settings`
  button by its rect centre, capture the `prompt` labeled `Reset all settings?`, then press
  Escape: the prompt closes and `settings-sheet` remains. Confirming resets preferences and
  keybindings but keeps pins and history.
- **History persistence.** Visit folders or open Recent/Frequent and press `clear-history`;
  in a real window these writes update `[history]` in `settings.toml`. Capture runs disable
  settings I/O entirely.
- **Keybinding rebind.** With `--scene keybindings`, the first `Rebind` pencil is at
  `(887,149)` beside `Move down`. Script `rebind.json`:
  `[{"t":0.20,"x":887,"y":149,"type":"tap"},{"t":0.55,"type":"key","name":"F1"},{"t":0.85,"type":"key","name":"Escape"},{"t":1.15,"type":"key","name":"?","shift":true}]`.
  At `--at 0.45` the tree shows `Press a key…` and `Esc to cancel` (capture mode); at
  `--at 1.35` Settings closed, the help sheet opened, and `help-action-move_down` shows
  `Move down` with keycap `F1`.
- **Proof.** Keep the opening tree + PNG, the toggled tree (showing the hidden row), and
  the keybindings scene tree.

## Gotchas

- Most settings controls have no element keys (only the sheet and its layer do). Tap
  them by coordinates taken from a tree dump: dump once, read the target's `rect`,
  centre it, tap in a second run. The layout is deterministic at a fixed `--size`.
- The `--scene settings` demo turns hidden files on, so it can't prove the toggle; use
  the `mod+comma` run for that.
- The Keybindings `Rebind` pencil buttons are pointer-only, one per row, all labeled
  `Rebind`: identify the row's button by proximity to the action's text element in the
  tree. The `--scene keybindings` recipe above uses the first row (`Move down`); capture
  it and verify the new chord in the help sheet, which reads the live keymap.
- In a real window every change is written to `~/.config/corrodex/settings.toml`
  immediately, including visit history under `[history]`; Linux honors
  `XDG_CONFIG_HOME`. Capture runs (`--snap`, `--script`, `--tree`) never read or write it,
  so verification cannot dirty the user's preferences.
- `mod+comma` needs `"cmd": true` with the comma key: `{"type":"key","name":",","cmd":true}`.
- The toolbar Settings button exists only at `Width::Large`; use `mod+comma` at narrow
  widths or on history pages. `Show hidden files` calls `toggle_hidden`, which is a no-op
  on Recent/Frequent, so flip it from a folder page.
- Reset confirmation is a separate `Prompt::ResetSettings` dialog above the sheet; Escape
  consumes the prompt first and leaves Settings open.
- Keyboard shortcuts and tooltips are covered in `shortcuts-and-tooltips.md`; history page
  behavior is covered in `history-pages.md`.
