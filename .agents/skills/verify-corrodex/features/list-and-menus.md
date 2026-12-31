# List and menus

The file list supports type-ahead selection, column sorting, grouped context menus,
symbolic/hard link creation, the Sort by submenu, and sidebar pins.

## Sub-features

- `list-typeahead` selects the next case-insensitive name-prefix match while typing,
  shortens with Backspace, wraps, and resets after a one-second pause.
- `list-sort-headers` sorts by Name/Modified/Size from the column headers, flips direction
  on re-click, and updates the status bar label.
- `menu-row` opens the grouped row menu with Open, Pin, Rename, Properties (opening the
  docked panel), Cut, Copy, Copy path, Links, Delete, and Settings; unavailable items
  stay visible and disabled.
- `menu-background` opens the folder menu with New folder, Paste, Show hidden, Refresh,
  Terminal, Sort by, and Settings; Paste is disabled without a clipboard.
- `menu-links` creates symbolic and hard links through the Links submenu and prompt; hard
  link is disabled for folders.
- `menu-sort` chooses Name/Modified/Size/Created or toggles Folders first under Sort by.
- `menu-pins` pins/unpins folders from row/status/page controls, shows pinned sidebar
  rows, and offers an unpin-only menu on a pinned row.

## How to get to it (user POV)

- Type a name prefix in the folder list; Backspace shortens it; pause or press an action
  to reset it.
- Click the Name/Modified/Size column headers to sort or flip direction.
- Right-click a row, empty space, or a pinned sidebar row.
- Open Links, choose Create symbolic link or Create hard link, edit the name, and press
  Enter.
- Open Sort by and choose a key or Folders first.
- Pin a folder from its row menu, the status bar, or a Recent/Frequent pin button; click
  `pin-<absolute path>` in the sidebar to navigate; right-click the pin to unpin.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture: `alpha/inner.txt`, `beta-dir/`, `beta.txt`, `gamma.md`, `.hidden.txt`.
- Default window 1120x760.

Script `/tmp/opencode/corrodex-verify/scripts/list-menus.json`:

```json
[
  {"t":0.10,"type":"type","text":"ga"},
  {"t":0.35,"type":"key","name":"Backspace"},
  {"t":1.55,"type":"type","text":"b"},
  {"t":1.85,"type":"key","name":"Down"},
  {"t":2.05,"key":"header-name","type":"tap"},
  {"t":2.45,"key":"header-name","type":"tap"},
  {"t":2.65,"key":"header-size","type":"tap"},
  {"t":3.05,"key":"entry-beta.txt","type":"secondary-click"},
  {"t":3.40,"key":"menu-links","type":"tap"},
  {"t":3.75,"key":"menu-link-symbolic","type":"tap"},
  {"t":4.10,"type":"key","name":"Enter"},
  {"t":4.65,"key":"entry-beta.txt","type":"secondary-click"},
  {"t":4.85,"key":"menu-links","type":"tap"},
  {"t":5.05,"key":"menu-link-hard","type":"tap"},
  {"t":5.40,"type":"key","name":"Enter"},
  {"t":5.95,"key":"entry-alpha","type":"secondary-click"},
  {"t":6.15,"key":"menu-links","type":"tap"},
  {"t":6.35,"key":"menu-link-hard","type":"tap"},
  {"t":6.65,"type":"key","name":"Escape"},
  {"t":6.85,"x":500,"y":370,"type":"secondary-click"},
  {"t":7.20,"key":"menu-paste","type":"tap"},
  {"t":7.50,"key":"menu-sort","type":"tap"},
  {"t":7.80,"key":"menu-sort-created","type":"tap"},
  {"t":8.20,"x":500,"y":370,"type":"secondary-click"},
  {"t":8.40,"key":"menu-sort","type":"tap"},
  {"t":8.55,"key":"menu-sort-folders","type":"tap"},
  {"t":8.75,"x":500,"y":370,"type":"secondary-click"},
  {"t":8.95,"key":"menu-sort","type":"tap"},
  {"t":9.25,"type":"key","name":"Escape"},
  {"t":9.45,"key":"entry-alpha","type":"secondary-click"},
  {"t":9.65,"key":"menu-pin","type":"tap"},
  {"t":10.05,"key":"pin-/tmp/opencode/corrodex-verify/fixture/alpha","type":"tap"},
  {"t":10.40,"key":"pin-/tmp/opencode/corrodex-verify/fixture/alpha","type":"secondary-click"},
  {"t":10.75,"key":"menu-unpin","type":"tap"}
]
```

Capture at checkpoints with `drive.sh list-menus.json list-<at> --at <time>`:

- `0.30`: status text ends `gamma.md selected`; `0.55`: still `gamma.md selected` after
  Backspace shortens the prefix without going up; `1.70`: a `gamma.md` selection remains
  and the address is still the fixture; `2.25`: rows are Name-desc with folders grouped
  (`beta-dir, alpha, gamma.md, beta.txt`) and status `Sorted by name`; `2.85`: `Sorted by
  size`.
- `3.25`: row menu order includes `menu-open, menu-pin, menu-rename, menu-properties,
  menu-cut, menu-copy, menu-copy-path, menu-links, menu-delete, menu-settings`;
  `menu-pin` disabled on a file.
  `3.60`: `context` and `context-links` both present. `3.95`: prompt labeled `New symbolic
  link` with `beta.txt symlink`. `4.55`: row `entry-beta.txt symlink` and fixture symlink.
  `5.25`: `New hard link` prompt with `beta.txt hardlink`; `5.85`: hard-link row and same
  inode. At `6.55`: folder `alpha` has disabled `menu-link-hard`; tapping leaves
  `context-links` open with no prompt.
- `7.05`: background menu has disabled `menu-paste` and no `menu-open`; `7.40`: tapping
  disabled Paste keeps the menu open; `7.70`: `context-sort` lists Name, Modified, Size,
  Created, Folders first; `8.00`: menu closed and status `Sorted by created`; `9.15`:
  Created `Desc`, Folders first `Off`.
- `9.85`: sidebar has `pin-/tmp/opencode/corrodex-verify/fixture/alpha`; `10.25`: address
  ends `/fixture/alpha`; `10.60`: pinned-row menu has `menu-unpin`, no `menu-open`;
  `10.95`: pin row and menu gone, address stays `alpha`.

## Gotchas

- Row menus and empty-space menus differ: `menu-paste` and `menu-new-folder` are on the
  empty-space menu; `menu-open`, `menu-pin`, and `menu-copy-path` are on the row menu.
- Disabled menu items swallow clicks and keep the menu open; they also report disabled in
  the accessibility tree.
- Submenus remain open until a choice is made or Escape closes the whole menu.
- `pin-<path>` uses the absolute path, not the folder name.
- Created has no column header; use the Sort by submenu or `mod+s` cycling.
- Type-ahead only acts on folder pages while search is unfocused; digits and text on
  history pages serve their own behavior. The one-second reset uses wall-clock time, so a
  fast headless script may not elapse it; unit tests cover the timeout deterministically.
