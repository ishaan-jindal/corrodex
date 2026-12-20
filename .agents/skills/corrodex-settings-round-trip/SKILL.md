---
name: corrodex-settings-round-trip
description: Exhaustively round-trips corrodex's settings file (Settings::render then Settings::parse) over generated values, including paths with the format's metacharacters and non-UTF-8 bytes. Use when changing src/settings.rs, its TOML subset, or what the session persists (pins, recents, frequent folders, last folder, shortcuts, window).
---

# Settings round trip

Everything corrodex remembers between launches goes through one text format:
`Settings::render` writes it, `Settings::parse` reads it back. A bug there is
silent - a pinned folder, a recent folder, a shortcut or the last open folder
comes back as something else, or as nothing, on the next launch.

The property: **for every generated `Settings` value, `parse(render(s))` equals
`s`, with no warnings.**

This runs the real `src/settings.rs` (the check script includes it as a module),
not a hand model of it. Rust verifiers are not installed on this machine, so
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
| `last_dir`, `visits` (two entries, one count 0) | every generated string as a path |
| `keys` (two actions, one empty chord list) | every generated string as a chord |
| `ui_percent` | 80, 81, 100, 150, 200 (the range the app holds) |
| every other field | one value with all fields set |

`sort_by` and `sidebar_tab` are only checked at values the app can hold
(`name`/`modified`/`size`/`created`, `recent`/`frequent`); any other string is a
warning and a default by design.

## Current result

**One finding at the sync commit**: a path that is not valid UTF-8 does not
survive the round trip.

- `Settings::render` writes paths with `to_string_lossy` (`list` at
  src/settings.rs:316-322, `last_dir` at 274-276). Invalid bytes become U+FFFD,
  so the path read back is a different path - e.g. `/f\x80` comes back as
  `/f�`.
- On Unix a folder name can hold any bytes but `/` and NUL, so a pinned or
  recently opened folder with such a name is corrupted on the next launch and
  can no longer be opened.
- A fix would escape the path's bytes (for example `\xNN` escapes decoded by
  `parse_string`) instead of converting lossily. Do not silence this by
  weakening the property; if the behavior is accepted, say so here with the
  reason.

Every UTF-8 string in the generated space round-trips.

## Covered code

Confirmed to describe the code at commit
`771d200495feb95824772807e25100f84a3256c8`.

- `src/settings.rs`: `Settings::parse` (129-242), `Settings::render` (244-294),
  `quote` (301-314), `list` (316-322), `number_list` (324-327), `toml_map`
  (359-387), `strip_comment` (389-402), `parse_value` (404-419), `parse_string`
  (421-447), `parse_list` (449-487), `Values` and its readers (494-579).

Not covered: `Keymap` and `Chord` (the shortcut strings are checked only as
strings), file loading and saving (`load_from`, `save_to`), and the settings UI.

## What the probe leaves out

- Strings up to length 3 over a 15-character alphabet, not every string.
- One field group at a time, plus one all-fields value; arbitrary combinations
  across fields are not enumerated.
- Counts, window coordinates and booleans take representative values only.
- Non-UTF-8 is probed for `pinned` with three byte sequences, as the
  representative of every path-bearing field.
- `probe.rs` includes `src/settings.rs` after the check script strips its
  leading `//!` module comment; a new inner attribute or a `crate::` reference
  in that file would need the script updated.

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
