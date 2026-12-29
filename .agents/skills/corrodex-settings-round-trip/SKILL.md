---
name: corrodex-settings-round-trip
description: Exhaustively round-trips corrodex's settings file (Settings::render then Settings::parse) over generated values, including paths with the format's metacharacters and non-UTF-8 bytes. Use when changing src/settings.rs, its TOML subset, or what the session persists (pins, history, last folder, shortcuts, window).
---

# Settings round trip

Everything corrodex remembers between launches goes through one text format:
`Settings::render` writes it, `Settings::parse` reads it back. A bug there is
silent - a pinned folder, a recent folder, a shortcut or the last open folder
comes back as something else, or as nothing, on the next launch.

The property: **for every generated `Settings` value, `parse(render(s))` equals
`s`, with no warnings.**

This runs the real `src/settings.rs` and `src/history.rs` (the check script includes
both as modules), not a hand model of them. Rust verifiers are not installed on this machine, so
the input space is explored exhaustively up to a bound instead: every string up
to length 3 over the characters the format treats specially, plus a control
character, a non-ASCII letter and a digit, in each string-valued field.

## Run

```sh
.agents/skills/corrodex-settings-round-trip/scripts/check.sh
```

It needs `rustc` and takes a few seconds. Exit `0` means every generated value
round-tripped; exit `1` means at least one did not, and the failing values are
printed. There is no external tool to fetch.

## What it checks

| Field groups | Values |
| --- | --- |
| `pinned`, and a three-item `pinned` list | every generated string as a path |
| `last_dir`, `history` (single entry and two-entry list) | every generated string as a history path |
| `keys` (two actions, one empty chord list) | every generated string as a chord |
| `ui_percent` | 80, 81, 100, 150, 200 (the range the app holds) |
| every other field | one value with all fields set, including `history`, `window`, `pinned`, `last_dir`, and `keys` |
| legacy migration | `[sidebar] recent`/`frequent`/`frequent_counts` maps into `[history]`; mismatched lengths warn and keep recents |
| file I/O | `save_to` writes atomically with no temp file left; `load_from` reads it back, defaults missing paths, and warns on malformed files |

`sort_by` is only checked at values the app can hold
(`name`/`modified`/`size`/`created`); any other string is a warning and a default by
design.

## Current result

**One finding at the sync commit**: a path that is not valid UTF-8 does not
survive the round trip in any path-bearing field.

- `Settings::render` writes paths with `to_string_lossy` (`list` at
  src/settings.rs:371-377, `last_dir` at 327-329). Invalid bytes become U+FFFD,
  so the path read back is a different path - e.g. `/f\x80` comes back as
  `/f�`.
- On Unix a folder name can hold any bytes but `/` and NUL, so a pinned, visited, or
  last-open folder with such a name is corrupted on the next launch and can no longer
  be opened. The probe reports 9 failures: `pinned`, `history`, and `last_dir` for three
  byte sequences.
- A fix would escape the path's bytes (for example `\xNN` escapes decoded by
  `parse_string`) instead of converting lossily. Do not silence this by
  weakening the property; if the behavior is accepted, say so here with the
  reason.

Every UTF-8 string in the generated space round-trips. The `[history]` fields
(`paths`, `counts`, `last_visit`, `events`), legacy migration cases, and file load/save
checks pass.

## Covered code

Confirmed to describe the code at commit
`8fb9a4b392bd9cf4da13d5434054e85c4708c902` (merge of PR #73).

- `src/settings.rs`: `load`/`load_from`/`save`/`save_to` (91-127),
  `Settings::parse` (130-272), `Settings::render` (274-350),
  `set`/`quote`/`list`/`number_list`/`string_list` (352-387),
  `legacy_history` (389-409), `toml_map` (441-469), `strip_comment` (471-484),
  `parse_value` (486-501), `parse_string` (503-529), `parse_list` (531-571),
  `Values` and its readers (573-651).
- `src/history.rs`: `History`/`FolderHistory` (20-35), `History::from_legacy` (164-199),
  `events_to_text` (265-271), `parse_events_text` (273-279).

Not covered: `Keymap` and `Chord` parsing (the shortcut strings are checked only as
strings; `src/keymap.rs` unit tests cover chords), and the settings UI. Legacy migration
and file I/O are checked with representative cases rather than exhaustive generations.

## What the probe leaves out

- Strings up to length 3 over a 15-character alphabet, not every string.
- One field group at a time, plus one all-fields value; arbitrary combinations
  across fields are not enumerated.
- Counts, window coordinates and booleans take representative values only.
- Non-UTF-8 is probed for `pinned`, `history` and `last_dir` with three byte sequences;
  other path-bearing fields share the same lossy conversion.
- Legacy migration and file I/O are fixed representative cases, not part of the generated
  string search.
- Keymap and chord parsing and the settings UI sit outside this probe.
- `probe.rs` includes `src/settings.rs` and `src/history.rs` after the check script
  strips their leading `//!` module comments; a new inner attribute or an unmodeled
  `crate::` reference in either file would need the script updated.

## Changing the check

When the format or the persisted fields change:

1. Add or remove a field group in `scripts/probe.rs` so every field of
   `Settings` is still exercised, and widen the alphabet or the bound when the
   format gains a metacharacter.
2. Run `scripts/check.sh`. A new failing value is a new question: report it, do
   not narrow the generated space to make it pass.
3. Only after confirming the probe still describes the code, move the sync
   commit above to the new commit.

For bringing the check back in line after a change that did not recheck it, use
`/maintain-formal-verification-skill`.
