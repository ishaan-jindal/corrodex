# Filter the folder

Typing in the search field filters the listing as the user types, with fuzzy matching,
an explicit no-match state, Escape to clear, and a way to open a hit. On Recent and
Frequent pages the same field filters folder entries by name or path substring.

## Sub-features

- `filter-open` focuses the search field with `mod+f` or `/`.
- `filter-match` narrows rows to matching names while typing.
- `filter-empty` shows `No matches for “<query>”. Esc to clear.` and no rows.
- `filter-clear` restores the folder listing on Escape.
- `filter-open-hit` enters a matching folder by double-clicking its row.
- `filter-history` on Recent/Frequent filters folder entries by substring and shows
  `No folders match “<query>”.` when none match.

## How to get to it (user POV)

- Press `mod+f` or `/` while the list has focus.
- Type in the search field in the toolbar.
- Press Escape to clear the query.
- Double-click a result row.
- On Recent/Frequent, type in the same field to filter folders; Escape clears the query
  first and a second Escape leaves the page.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture: folder `alpha/`, files `beta.txt`, `gamma.md`.

- **Match.** Script `search.json`:
  `[{"t":0.1,"type":"key","name":"f","cmd":true},{"t":0.2,"type":"type","text":"gamma"}]`.
  Run `drive.sh search.json filter-match --at 0.60`. The `search` element's text is
  `gamma`, and the only row is
  `entry-/tmp/opencode/corrodex-verify/fixture/gamma.md` (absolute-path keys while
  filtering).
- **No match.** Type `zzz` instead and capture at `--at 0.50`. There are no `entry-*`
  rows, and the tree's text includes `No matches for “zzz”. Esc to clear.`
- **Clear.** Extend the script with `{"t":0.6,"type":"key","name":"Escape"}` and capture
  at `--at 0.70`. The `search` text is empty and the full folder listing is back.
- **Open a hit.** Script:
  `[{"t":0.1,"type":"key","name":"f","cmd":true},{"t":0.2,"type":"type","text":"alpha"},{"t":0.6,"key":"entry-/tmp/opencode/corrodex-verify/fixture/alpha","type":"double-click"}]`.
  Run with `--at 0.90`. The address ends with `/fixture/alpha`, the rows are
  `entry-inner.txt`, and the search field is empty again.
- **History filter.** Script `history-search.json`:
  `[{"t":0.1,"key":"nav-recent","type":"tap"},{"t":0.3,"type":"key","name":"f","cmd":true},{"t":0.4,"type":"type","text":"zzz"}]`.
  Run with `--at 0.6`. The placeholder is `Search folders…`, the tree shows
  `No folders match “zzz”.`, and there are no folder rows. Escape clears the query; a
  second Escape leaves Recent for the folder page.
- **Proof.** Keep the matching tree + PNG from two `--at` times (query typed, then
  cleared), the no-match tree, and the history-filter tree.

## Gotchas

- The key in a hit row is the absolute path, not the name: `entry-<path>`.
- The finder runs on a worker with a 60 ms debounce. Capture at least ~0.3 s after the
  last typed character, or the rows are still the old ones.
- Row keys change shape while filtering, so a script cannot reuse a row key from an
  unfiltered run.
- Enter (even after Down) does not open a hit while the search field has focus. The
  verified path is a double-click on the row.
- Escape only clears when there is text; a second Escape leaves the search field, and on
  a history page that second Escape leaves the page.
- History filtering is a case-insensitive substring match on folder name/path, not the
  fuzzy file search, and shows the history empty message (`No folders match …`).
