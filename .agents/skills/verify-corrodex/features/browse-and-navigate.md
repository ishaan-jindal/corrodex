# Browse and navigate

A user opens a folder from the list, walks back up, jumps through the address bar (with
path completion) or sidebar places/pins, peeks at hidden files, opens the Recent/Frequent
history pages, and steps back through where they have been.

## Sub-features

- `browse-open-row` enters a folder with Enter on the selected row, or a double-click.
- `browse-up` goes to the parent folder with Backspace.
- `browse-address` focuses the address bar, jumps to a typed path, and Escape cancels.
- `browse-address-complete` suggests matching folders/files while typing, with Up/Down,
  Tab, click, and Enter fallback.
- `browse-sidebar` jumps to a place (Home, Downloads, Documents, Desktop, Root) or a pinned
  folder by clicking it.
- `browse-pages` opens the Recent or Frequent page from the sidebar and returns with
  Back/Forward.
- `browse-hidden` toggles dotfiles with `mod+h`.
- `browse-history` steps Back and Forward through visited folders and history pages.

## How to get to it (user POV)

- Select a row with the arrow keys or a click, then press Enter or double-click.
- Press Backspace to leave the current folder.
- Press `mod+l` (or click the address field), type a path, pick a suggestion, press Enter.
- Click a sidebar place, pin, or the `Recent`/`Frequent` page buttons.
- Press `mod+h` to show or hide hidden files.
- Click the Back/Forward buttons in the toolbar or press `alt+left`/`alt+right`.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture (drive.sh builds it): folders `alpha/` and `beta-dir/`, files
  `beta.txt`, `gamma.md`, `.hidden.txt`, and `alpha/inner.txt`.

- **Open a folder.** Press Down then Enter. Script `open.json`:
  `[{"t":0.1,"type":"key","name":"Down"},{"t":0.2,"type":"key","name":"Enter"}]`.
  Run `drive.sh open.json browse-open --at 0.30`. The `address` element's text ends with
  `/fixture/alpha`, and the rows are exactly `entry-inner.txt`.
- **Go up.** Add `{"t":0.4,"type":"key","name":"Backspace"}` and capture with
  `--at 0.50`. The address is the fixture again, and `entry-alpha`, `entry-beta-dir`,
  `entry-beta.txt` and `entry-gamma.md` are rows.
- **Show hidden files.** Add `{"t":0.6,"type":"key","name":"h","cmd":true}` and capture
  with `--at 0.70`. `entry-.hidden.txt` joins the rows (sorted between `beta-dir` and
  `beta.txt`). Repeat the run without the event: it is absent.
- **Address jump.** Script `address.json`:
  `[{"t":0.1,"type":"key","name":"l","cmd":true},{"t":0.2,"type":"type","text":"alpha"},{"t":0.5,"type":"key","name":"Enter"}]`.
  Run `drive.sh address.json browse-address --at 0.70`. The address ends with
  `/fixture/alpha` and `entry-inner.txt` is listed.
- **Sidebar place.** Script `[{"t":0.1,"key":"place-Root","type":"tap"}]`; run with
  `--at 0.30`. The address is `/` and its rows are the root listing.
- **History Back.** Script `history.json`: Down, Enter, Backspace, then
  `{"t":0.5,"x":69,"y":28,"type":"tap"}` (the Back button's centre at 1120x760) or
  `{"t":0.5,"type":"key","name":"Left","alt":true}`. Run with `--at 0.70`. The address is
  `/fixture/alpha` again.
- **Address completion path.** Script `browse.json`: Down, Enter, Backspace, `mod+h`,
  `mod+l`, type `alp`, Tab, Enter, then tap `(69,28)`. Capture at `--at 0.35` (open
  `alpha`), `--at 0.72` (hidden rows after `mod+h`), and `--at 1.70` (Back to the fixture
  with `entry-.hidden.txt` present). `address-suggestions` appears while typing and Tab
  accepts the selected folder before Enter.
- **Proof.** Keep the tree + PNG + fixture listing per journey; for history keep both the
  two `--at` captures from one script.

## Gotchas

- `--scene files` overrides the folder argument: in a fixture-driven journey, pass no
  `--scene`.
- Rows are virtualized: only visible rows appear in the tree. Scroll or resize with
  `--size` before asserting a row far down a listing.
- A row's key is `entry-<name>` inside a folder but `entry-<absolute path>` while the
  search field has text.
- Enter on a file row hands the file to the desktop's default app (it can spawn an
  editor or terminal). In automated runs, only open folder rows.
- Back/Forward/Up toolbar buttons have no element keys. Drive them by coordinates from a
  tree dump, or use `alt+left`/`alt+right`: at 1120x760 the first button is Toggle sidebar
  at `(31,28)`, Back at `(69,28)`, Forward at `(107,28)`, Up at `(145,28)`.
- Hidden-file order is folders first, then files, both by name - `.hidden.txt` sorts
  after `beta-dir` and before `beta.txt`.
- The sidebar's Recent/Frequent entries are gone; `nav-recent`/`nav-frequent` open full
  history pages instead. `Downloads`, `Documents`, and `Desktop` places appear only when
  those folders exist under `$HOME`; `Root` is the reliable fixture target.
- Address suggestions are a separate overlay: Escape restores the folder path and clears
  suggestions, and Enter with a half-typed path can open the selected suggestion.
