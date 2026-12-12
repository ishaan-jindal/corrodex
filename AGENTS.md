# corrodex

A native file manager written in Rust with [Rune](https://github.com/anomalyco/rune). It is a
standalone app, not a Rune example and not a member of Rune's workspace.

## Architecture

One state struct, one view function, and workers around them:

- `Fnav` (`src/app.rs`) is the whole app state: the open folder and its listing, the selection
  and history, the sidebar lists, the folder-size cache, the search query and its hits, menus,
  prompts, and the `Latest` workers.
- `view(s, cx) -> El` (`src/ui/mod.rs`) draws one frame from that state. It is split by surface -
  toolbar, sidebar, list, status bar - and then the overlays: context menu and modal dialogs.
- Handlers attached to elements (`on_press`, `on_key`, …) mutate `Fnav`; the next frame shows
  the result. `src/actions.rs` holds the handlers and the app-wide keyboard map.
- Slow work never runs on the UI thread. Folder scans, folder counts, searches and file
  operations go out through Rune's `Latest` workers and land in `poll` (`src/app.rs`), which
  keeps the newest answer and asks for a redraw; a stale answer is dropped, never applied.
- `src/files.rs` owns the filesystem side: pure functions over owned data, run on the workers.

Data flows one way - input → handler → `Fnav` → view → screen - and worker answers enter `Fnav`
only in `poll`.

## Files

| File | Scope |
| --- | --- |
| `src/main.rs` | Wiring: modules, `AppSpec`, window size, scenes, and the `setup`/`poll`/`on_key` hooks. |
| `src/app.rs` | `Fnav` and its lifecycle: navigation and history, listings, folder sizes, search requests, `poll`, snapshot scenes. |
| `src/actions.rs` | User actions: selection, opening, clipboard, prompts, file operations, the keyboard map. |
| `src/files.rs` | Filesystem work: scanning, recursive search, folder stats, file operations, name checks. |
| `src/fuzzy.rs` | Fuzzy name scoring for the search. |
| `src/ui/mod.rs` | The view: composes the surfaces and the overlays. |
| `src/ui/toolbar.rs` | Address bar, search field, history and action buttons. |
| `src/ui/sidebar.rs` | Places, pinned folders, and the recent/frequent tabs. |
| `src/ui/list.rs` | Column header, virtual row list, entry rows, size labels, relative times. |
| `src/ui/menu.rs` | Context menu, its pointer anchor, and the click-away scrim. |
| `src/ui/dialog.rs` | The name prompt and the permanent-delete dialog. |
| `src/ui/status.rs` | The status line and the selected item's actions. |
| `src/ui/theme.rs` | Design tokens: the grey ramp, text styles, metrics. |
| `src/ui/icons.rs` | The Lucide icon set. |
| `src/ui/widgets.rs` | Small controls shared by more than one surface. |
| `src/tests.rs` | Runtime and state tests. |

Keep files under ~1,000 non-test lines, and split when a file stops reading as one concern.

## Rules

- Rune is pinned to one revision in `Cargo.toml`; the six `[patch.crates-io]` entries must use
  the same revision.
- Surface errors in the UI; never panic on filesystem errors.
- Headless scripts may mutate only throwaway fixtures under `/tmp`, never the repo.

## KISS

- Deletion before addition. The smallest diff that makes the feature work wins.
- Std before crates. Ask before adding a dependency.
- No speculative abstractions, traits with one implementation, config layers, or plugin points.
- Keep one state struct, one view function and one filesystem module until a real third concern
  forces a split.
- Boring names, plain data, comments only for non-obvious constraints.
- No `unsafe`.

## Test-first

Every behavior change starts with a test: write the failing test, name the behavior, then make
the smallest implementation that passes, then clean up. A bug fix starts with a test that
reproduces the bug.

- One test per behavior, not per function; names read as sentences
  (`rename_refuses_an_existing_target`).
- Unit tests live beside the code in `#[cfg(test)] mod tests`. Std `#[test]` only, no framework.
- Test branches, loops, parsers and filesystem mutations. Skip one-line pass-throughs.
- UI state and handlers get a `Runtime` test; a visual-only change gets a headless snapshot or
  scripted flow as its acceptance check.
- Deterministic only: no sleeps and no racing workers. If an async path needs testing, extract
  its state transition into a pure function and test that.
- Run the focused test while working; run `cargo test` before claiming done. A feature without
  its test is not done.

## Verify

Write the test first; then:

```sh
cargo test
cargo fmt --check
cargo check
```

UI changes also get a headless snapshot (`cargo run -- --snap /tmp/opencode/corrodex.png --scene
files --scale 2`) or a scripted flow. Run the real window last. Never claim done without the
command and its exit status.

## Git

- `main` on the private `origin`; never force-push or rewrite it.
- Conventional Commits, imperative subject; `git commit -s -S`.
- Ask before committing or pushing.
- Never commit `target/`, screenshots or scratch fixtures.
