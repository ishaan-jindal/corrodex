# Address bar completion

Focusing the address bar prefills the current folder and shows matching folders/files as
the user types. Suggestions preserve the typed path style and can be accepted or submitted
to navigate.

## Sub-features

- `address-open` focuses the address bar with `mod+l` or by clicking the field, prefilled
  with the current folder and selected.
- `address-suggest` shows fuzzy, case-insensitive suggestions for matching folders/files
  after a short debounce, with dotfiles hidden unless the segment starts with `.`.
- `address-keyboard` moves and wraps selection with Up/Down, accepts with Tab, opens with
  Enter, and clears/hides with Escape.
- `address-click` accepts a suggestion by clicking it and keeps field focus.
- `address-styles` resolves `~`/`~/…` against home and relative paths against the current
  folder while preserving the typed prefix.
- `address-file-error` reports `Can't open <path>: not a folder` when Enter targets a
  selected or typed file.

## How to get to it (user POV)

- Press `mod+l` or click the address field in the toolbar.
- Type a folder or file name; use Up/Down or click a suggestion, Tab to complete, Enter to
  open, or Escape to cancel.
- Type `~` or a relative/absolute path and press Enter.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture: `alpha/inner.txt`, `beta-dir/`, `beta.txt`, `gamma.md`, `.hidden.txt`.

Script `/tmp/opencode/corrodex-verify/scripts/address-complete.json`:

```json
[
  {"t":0.10,"type":"key","name":"l","cmd":true},
  {"t":0.20,"type":"type","text":"be"},
  {"t":0.80,"type":"key","name":"Up"},
  {"t":1.05,"type":"key","name":"Down"},
  {"t":1.20,"type":"key","name":"Tab"},
  {"t":1.50,"type":"key","name":"Enter"},
  {"t":1.95,"type":"key","name":"Backspace"},
  {"t":2.10,"type":"key","name":"l","cmd":true},
  {"t":2.20,"type":"type","text":".h"},
  {"t":2.75,"type":"key","name":"Escape"},
  {"t":2.90,"type":"key","name":"l","cmd":true},
  {"t":3.00,"type":"type","text":"al"},
  {"t":3.60,"type":"tap","key":"address-suggestion-alpha"},
  {"t":3.90,"type":"key","name":"Enter"},
  {"t":4.35,"type":"key","name":"Backspace"},
  {"t":4.50,"type":"key","name":"l","cmd":true},
  {"t":4.60,"type":"type","text":"be"},
  {"t":5.05,"type":"key","name":"Down"},
  {"t":5.20,"type":"key","name":"Enter"},
  {"t":5.60,"type":"key","name":"Escape"},
  {"t":5.75,"type":"key","name":"l","cmd":true},
  {"t":5.85,"type":"type","text":"~"},
  {"t":6.35,"type":"key","name":"Enter"},
  {"t":6.80,"type":"key","name":"l","cmd":true},
  {"t":6.90,"type":"type","text":"/tmp/opencode/corrodex-verify/fixture/alpha"},
  {"t":8.70,"type":"key","name":"Enter"}
]
```

- `drive.sh address-complete.json address-suggestions --at 0.70` shows `address-suggestions`
  with `beta-dir` and `beta.txt` for `be`, omitting `.hidden.txt`.
- `address-up` at `--at 0.95` selects `beta.txt` after Up wraps; `address-tabbed` at
  `--at 1.35` completes `…/beta-dir/` and hides the panel; `address-opened` at `--at 1.80`
  shows the address ending `/fixture/beta-dir` with no rows (empty folder).
- `address-hidden` at `--at 2.60` shows `.hidden.txt` for `.h` and cancels on Escape.
- `address-fuzzy` at `--at 3.45` shows `alpha` for `al`; `address-clicked` at `--at 3.75`
  completes `alpha/`; `address-opened-alpha` at `--at 4.20` lists `entry-inner.txt`.
- `address-file-error` at `--at 5.40` keeps the fixture listing and shows
  `Can't open /tmp/opencode/corrodex-verify/fixture/beta.txt: not a folder`.
- `address-tilde` at `--at 6.20` shows home suggestions for `~`; `address-tilde-home` at
  `--at 6.65` opens the home directory; `address-absolute` at `--at 9.00` opens the
  absolute `fixture/alpha` path.

## Gotchas

- Suggestions are debounced ~60 ms; capture after a short wait following typing.
- Up/Down wraps: Up from the first suggestion selects the last one.
- Tab accepts the selected suggestion into the field without navigating; Enter is still
  needed to open it.
- Escape restores the folder path, clears suggestions, and leaves field focus.
- Search history pages (`Search folders…`) use substring filtering, not this fuzzy address
  completion.
- Do not type into a file row and press Enter; use an explicit folder path or suggestion.
