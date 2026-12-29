# Shortcuts and tooltips

The `?` overlay lists the live keymap grouped by area. Interactive controls show short
tooltips, with configured shortcuts on toolbar and status actions.

## Sub-features

- `shortcuts-open` opens the `Keyboard shortcuts` sheet with `?` and shows every bound
  action grouped by Navigation, Selection, Search, File operations, View, and Application.
- `shortcuts-live` renders live labels and configured chords; unbound actions are omitted,
  and rebinding or newly binding an action updates the sheet.
- `shortcuts-close` closes the sheet with Escape, the configured Help chord, the close
  button, or an outside click; other keys are swallowed while it is open.
- `shortcuts-search` leaves `?` for typing while the search field has focus.
- `tooltips` gives every interactive role concise help text, with live shortcut labels on
  toolbar and status actions and row name/path tips.

## How to get to it (user POV)

- Press `?` from a folder or history page.
- Move the pointer over toolbar, status, sidebar, list, menu, dialog, or settings controls
  to see their tooltips.
- While the sheet is open, press Escape or the Help chord (`?` by default), click the close
  button, or click outside the sheet.
- Type in the search field to insert `?` as ordinary text instead.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture; no scene required (the `help` scene also exists for direct snapshots).

Script `/tmp/opencode/corrodex-verify/scripts/help.json`:

```json
[
  {"t":0.10,"type":"key","name":"?","shift":true},
  {"t":0.30,"type":"key","name":"Down"},
  {"t":0.40,"type":"key","name":"F2"},
  {"t":0.50,"type":"key","name":"Delete"},
  {"t":0.80,"type":"key","name":"Escape"},
  {"t":1.20,"type":"key","name":"?","shift":true},
  {"t":1.60,"type":"key","name":"?","shift":true},
  {"t":1.70,"type":"key","name":"f","cmd":true},
  {"t":1.80,"type":"type","text":"?"}
]
```

- **Open and swallow keys.** `drive.sh help.json help-open --at 0.70` shows `help-sheet`
  (role `dialog`, label `Keyboard shortcuts`), all six group labels, and
  `help-action-help` with `Keyboard shortcuts` and `?`. `help-action-pin` is absent, no
  `prompt-input` appears, and the selected row is unchanged after Down/F2/Delete.
- **Close paths.** Same script at `--at 1.10` has no active `help-sheet` after Escape; at
  `--at 1.50` `?` reopened it; at `--at 2.20` the second `?` closed it and the focused
  `search` text is `?`.
- **Scene.** Run `drive.sh /tmp/opencode/corrodex-verify/scripts/empty.json help-scene --at 0.5 --scene help`
  to render the sheet directly.
- **Tooltips.** Read `.help` from a tree (for example `search` has `Search`, Back starts
  with `Back  `) or capture a hover with `{"t":0.1,"type":"move","x":69,"y":28}` at
  `--at 0.8`.

## Gotchas

- `?` is ignored while a prompt, menu, settings dialog, address field, or search field
  owns typing; while the search field is focused it inserts `?` instead of opening the
  sheet.
- While the sheet is open, all other keys are swallowed; only Escape, the configured Help
  chord, the close button, or an outside click dismiss it.
- The sheet is generated from the live keymap: `Pin` is unbound by default and hidden, and
  rebinding Help to another chord makes that chord the toggle. A live rebind capture is
  covered in `settings-and-keybindings.md`.
- `--scene` overrides the fixture folder argument; use an actual empty script file, not
  the literal `[]` argument.
