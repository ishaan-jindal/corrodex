# Manage files

Rename, create a folder, delete, and move things around with copy/paste - each proven
from both the UI state and the filesystem it changed.

## Sub-features

- `files-rename` renames the selected row with F2, the name preselected.
- `files-batch-rename` renames a multi-selection with a pattern over `{n}`, `{name}`, and `{ext}`.
- `files-new-folder` creates a folder with `mod+shift+n` and a typed name.
- `files-delete` deletes the selection after the confirmation dialog (permanent, no
  trash).
- `files-copy-paste` copies the selection and pastes it into another folder.
- `files-conflict` asks before overwriting an existing name on paste.
- `files-properties` toggles the docked read-only Properties panel by holding Alt for
  350 ms or from the row context menu.

## How to get to it (user POV)

- Select a row, press F2, edit the name, press Enter (Escape cancels).
- Select several rows, press F2, type a pattern, press Enter (Escape cancels).
- Press `mod+shift+n`, type a name, press Enter.
- Select rows, press Delete, confirm the dialog.
- Press `mod+c` / `mod+x`, navigate, press `mod+v`.
- Hold Alt for 350 ms while a row is selected to toggle its Properties panel: the first
  hold opens it, releasing Alt keeps it open, and a second hold closes it. Right-click
  a row and choose `menu-properties` to open it, or press the status-bar Properties
  button to toggle it; Escape, X, navigation, or clearing the selection closes it.
- The row context menu has `menu-open`, `menu-pin`, `menu-rename`, `menu-properties`,
  `menu-cut`, `menu-copy`, `menu-copy-path`, `menu-links`, `menu-delete`; the empty-space
  menu has `menu-new-folder`, `menu-paste`, `menu-hidden`, `menu-refresh`,
  `menu-terminal`, `menu-sort`, and `menu-settings`. Links and Sort by are covered in
  `list-and-menus.md`.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture: `alpha/inner.txt`, `beta-dir/`, `beta.txt`, `gamma.md`.

- **Rename.** Script `rename.json`:
  `[{"t":0.1,"key":"entry-beta.txt","type":"tap"},{"t":0.25,"type":"key","name":"F2"},{"t":0.35,"type":"type","text":"renamed.txt"},{"t":0.9,"type":"key","name":"Enter"}]`.
  Run `drive.sh rename.json file-rename --at 1.2`. The tree rows include
  `entry-renamed.txt` and no `entry-beta.txt`, and `file-rename.fixture.txt` has
  `/fixture/renamed.txt` instead of `/fixture/beta.txt`.
- **Batch rename.** Script `batch-rename.json`:
  `[{"t":0.1,"key":"entry-beta.txt","type":"tap"},{"t":0.25,"type":"key","name":"Down","shift":true},{"t":0.35,"type":"key","name":"F2"},{"t":0.5,"type":"type","text":"{n}-{name}.{ext}"}]`.
  Run `drive.sh batch-rename.json file-batch-rename --at 1.2` to capture the preview:
  `beta.txt` to `1-beta.txt`, `gamma.md` to `2-gamma.md`, and no filesystem
  changes. Append `{"t":1.1,"type":"key","name":"Enter"}` and run with
  `--at 1.6` to confirm; `file-batch-rename.fixture.txt` has `1-beta.txt` and
  `2-gamma.md` instead of `beta.txt` and `gamma.md`.
- **New folder.** Script:
  `[{"t":0.1,"type":"key","name":"n","cmd":true,"shift":true},{"t":0.25,"type":"type","text":"made"},{"t":0.5,"type":"key","name":"Enter"}]`.
  Run with `--at 0.9`. `file-new-folder.fixture.txt` contains `/fixture/made`.
- **Delete.** Script:
  `[{"t":0.1,"key":"entry-gamma.md","type":"tap"},{"t":0.25,"type":"key","name":"Delete"},{"t":0.45,"type":"key","name":"Enter"}]`.
  Run with `--at 0.9`. `gamma.md` is gone from both the tree rows and the fixture
  listing. At `--at 0.35` (dialog open, before Enter) the tree contains `prompt` (a
  dialog labeled `Delete permanently: gamma.md`) with the text
  `This permanently removes the file. It can't be undone.` - capture that too, so the
  proof shows the confirmation.
- **Copy/paste.** Script:
  `[{"t":0.1,"type":"key","name":"Down"},{"t":0.2,"type":"key","name":"Enter"},{"t":0.4,"key":"entry-inner.txt","type":"tap"},{"t":0.5,"type":"key","name":"c","cmd":true},{"t":0.6,"type":"key","name":"Backspace"},{"t":0.8,"type":"key","name":"v","cmd":true}]`.
  Run with `--at 1.2`. `file-copy-paste.fixture.txt` contains
  `/fixture/inner.txt` next to `/fixture/alpha/inner.txt`.
- **Conflict.** Copy `beta.txt` into `beta-dir`, then copy `beta.txt` into `beta-dir`
  again and capture after the second paste. The tree has `prompt` labeled
  `Paste conflicts` and `1 item already exists here. Overwrite it, skip it, or keep
  both.`; the fixture has both `beta.txt` and `beta-dir/beta.txt`.
- **Properties.** Script:
  `[{"t":0.1,"key":"entry-beta.txt","type":"tap"},{"t":0.25,"hold":"alt"},{"t":0.75,"hold":""},{"t":0.9,"hold":"alt"},{"t":1.4,"hold":""},{"t":1.5,"key":"entry-beta.txt","type":"secondary-click"},{"t":1.75,"key":"menu-properties","type":"tap"},{"t":2.0,"type":"key","name":"Escape"},{"t":2.15,"key":"entry-beta.txt","type":"secondary-click"},{"t":2.4,"key":"menu-properties","type":"tap"},{"t":2.65,"key":"properties-close","type":"tap"}]`.
  Run with `--at 0.70` to capture the first Alt-hold after the 350 ms delay while
  `hold` is still `"alt"`: the docked `properties-panel` is open beside the
  still-visible list, with no `prompt` or scrim, and has `properties-close`,
  `properties-open`, and `properties-copy-path`. Its text includes `Properties`,
  `Text document`, `Size` with `0 B 0 bytes` for empty `beta.txt`, `Location`
  (paths under your home folder abbreviate with `~`), `DATES`, and `PERMISSIONS`
  (`Owner`, `Group`, and the Read/Write/Run matrix on Unix). Run with `--at 0.85`
  to prove release at 0.75 keeps the panel open. Run with `--at 1.35` to prove a
  second Alt-hold from 0.9 closes it after the 350 ms delay, still while `hold`
  is `"alt"`. Run with `--at 1.85` to see `menu-properties` open the panel again
  after Alt was released at 1.4, and `--at 2.10` to prove Escape closes it. Run
  with `--at 2.75` to prove the X button closes the panel reopened at 2.4:
  `properties-panel`, `properties-close`, `properties-open`, and
  `properties-copy-path` are gone, the fixture listing is unchanged, and the
  list remains usable.
- **Proof.** Keep the tree + PNG + fixture listing per journey; for delete keep both
  the dialog capture and the after capture.

## Gotchas

- `type` emits one character every 0.035 s. A following Enter truncates the name: the
  first attempt renamed to `rename` because Enter fired mid-word. Space events by more
  than `0.035 × len(text)`.
- Key names are case-sensitive: `"F2"` works, `"f2"` fails with `unknown key f2`.
- The fixture is rebuilt by drive.sh at the start of every run, but a single run keeps
  its mutations: don't reuse a fixture between hand-run commands.
- Delete is permanent (a confirmation dialog, then unlink). Only ever do it in the
  throwaway fixture.
- Pasting into the folder the item came from reports `Already in this folder` in the
  status bar instead of a no-op; conflict detection skips that destination. Paste into a
  different folder holding the same name to exercise `files-conflict`.
- File operations are folder-page only: on Recent/Frequent the shortcuts and toolbar
  actions are gated, and the background context menu is suppressed.
- Row and empty-space context menus differ in their entries; `menu-paste` is present on
  the empty-space menu even when disabled without a clipboard.
- Operations finish on workers. Capture after the operation, not just after the key:
  ~0.3 s is enough, or assert on the refreshed rows.
- Enter on a file row in the list opens the file with the desktop handler. In scripts,
  Enter is only for prompts and folder rows.
- The batch rename preview shows invalid names, existing targets, and duplicate
  targets. The dialog disables Rename and Enter leaves the prompt open.
- The Properties panel has no scrim or modal prompt: the list stays interactive, and
  clicking another row moves an open panel to that row. Alt is a toggle: holding it
  for 350 ms opens a closed panel or closes an open one; releasing it before the
  delay cancels the toggle.
