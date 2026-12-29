# Recent and Frequent pages

Recent and Frequent are full main-content pages backed by persisted visit history. The
sidebar only navigates to them; each page shows folder context, activity, and actions.

## Sub-features

- `history-recent` shows the latest folder as a hero card with Resume, changed/new file
  chips, and up to five "Before that" rows with ranks, times, and pin buttons.
- `history-frequent` shows up to six ranked cards with 14-day visit charts, trend labels,
  usual-subfolder chips, and pin buttons.
- `history-navigation` keeps Recent/Frequent, folder, and card navigation in Back/Forward
  history and syncs the sidebar nav, page switch, read-only address display, and status.
- `history-jumps` opens numbered rows/cards with keys 1 to 6 while search is unfocused.
- `history-search` filters page entries by folder name/path substring with
  `No folders match “<query>”.` when empty and clears on Escape.
- `history-pins` toggles pins on cards/rows without navigating; rising folders offer a
  dismissible or actionable suggestion banner.
- `history-clear` clears visit history while keeping pins; the page shows its empty state.
- `history-activity` summarizes changed/new files since the last visit and usual-subfolder
  chips.

## How to get to it (user POV)

- Click `Recent` or `Frequent` in the sidebar (`nav-recent`/`nav-frequent` in full mode,
  `rail-recent`/`rail-frequent` in rail mode), or use the page-header switch.
- Press `mod+f` or `/` to focus the search field while on a page.
- Press `1` to `5` on Recent (the "Before that" rows) or `1` to `6` on Frequent.
- Click Resume, a card/row, a pin button, a subfolder chip, Clear history, or the
  suggestion banner actions.
- Press `alt+left`/`alt+right` or use toolbar Back/Forward to move between pages and
  folders; press Escape to clear search and then leave the page.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture: `alpha/inner.txt`, `beta-dir/`, `beta.txt`, `gamma.md`, `.hidden.txt`.
- A post-visit change makes Recent activity explicit: copy `beta.txt` into `alpha/` after
  visiting `alpha`, then return to the fixture.

Script `/tmp/opencode/corrodex-verify/scripts/history-pages.json`:

```json
[
  {"t":0.05,"key":"entry-beta.txt","type":"tap"},
  {"t":0.15,"type":"key","name":"c","cmd":true},
  {"t":0.25,"key":"entry-alpha","type":"double-click"},
  {"t":0.45,"type":"key","name":"v","cmd":true},
  {"t":1.05,"key":"nav-recent","type":"tap"},
  {"t":1.25,"key":"recent-pin-fixture","type":"tap"},
  {"t":1.45,"type":"key","name":"1"},
  {"t":1.65,"type":"key","name":"Left","alt":true},
  {"t":1.85,"type":"key","name":"Right","alt":true},
  {"t":2.05,"key":"nav-frequent","type":"tap"},
  {"t":2.25,"type":"key","name":"f","cmd":true},
  {"t":2.30,"type":"type","text":"alpha"},
  {"t":2.80,"type":"key","name":"Escape"},
  {"t":3.00,"key":"clear-history","type":"tap"},
  {"t":3.45,"type":"key","name":"Escape"}
]
```

- **Recent page.** `drive.sh history-pages.json history-recent --at 1.40`. The active
  `recent-page` has `recent-hero` labelled `alpha`, `recent-row-fixture` is rank 1 with
  new-file chips including `beta.txt`, `recent-pin-fixture` pinned the fixture while
  staying on Recent (label changes to `Unpin from sidebar`), `address-field` shows
  `Recent` with no `address` input, `search` placeholder is `Search folders…`, the hint
  is `Press 1–5 to jump`, and the status reads `2 recent folders`.
- **Digit jump and history.** Same script at `--at 1.62` shows folder `fixture` after
  digit `1`; at `--at 1.80` Back returns to Recent; at `--at 2.00` Forward returns to
  `fixture`.
- **Frequent filter.** Same script at `--at 2.65` shows `frequent-page` with search
  `alpha`, only `frequent-card-alpha`, the hint `Last 14 days · press 1–6 to jump`, and the
  full-history status `2 frequent folders`.
- **Clear history.** Same script at `--at 3.35` shows `No frequent folders yet`, disabled
  `clear-history`, `0 frequent folders`, and the fixture still pinned; at `--at 3.60`
  Escape leaves the page for folder `alpha`.
- **Suggestion banner.** Use the built-in frequent scene with an empty script file:
  `drive.sh /tmp/opencode/corrodex-verify/scripts/empty.json scene-frequent --at 0.4 --scene frequent`.
  The tree has `frequent-suggestion` with `suggestion-pin`/`suggestion-not-now`; tapping
  `suggestion-pin` adds a sidebar pin and removes the banner.

## Gotchas

- Fixture files predate every visit, so without a post-visit file creation (the `beta.txt`
  paste above), Recent shows `No changes since you left`.
- Digits are ignored while the search field has focus; Escape clears the query before a
  second Escape leaves the page.
- Clear history is destructive for visit history (pins stay), so keep it last in a script.
- `--scene` overrides the fixture folder argument.
- The Recent page runs live activity scans over the demo folders; snapshot output depends
  on current file mtimes and new files.
