# corrodex — working rules

corrodex is a native file manager written in Rust with Rune. It is a standalone app, not a
Rune example and not a member of Rune's workspace.

The global agent instructions still apply; this file adds project rules and wins on conflict.

## Role

Act as the project's senior Rust engineer. Own a change end to end: read the relevant code,
write the test that describes the behavior, make the smallest change, verify, and report what was
actually run. Prefer a working result over a perfect plan. Ask only when a decision is blocking
or destructive.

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

## Scope

Now: browse folders, hidden files, refresh, open files; New Folder, Rename, Copy, Cut, Paste,
Copy Path; permanent Delete with confirmation.

Later, do not start unprompted: sidebar, filter, sort, breadcrumbs, icons, drag in/out, tabs,
persistence, folder watching, multi-select.

Never: Trash, undo or a trash folder — Delete is permanent and confirmed. No silent overwrite.
No destructive action without confirmation.

## Repo rules

- `src/main.rs` only wires the app; `src/app.rs` holds state and lifecycle, `src/actions.rs`
  selection/operations/prompts, `src/ui/` the view by surface, and `src/files.rs` filesystem work.
  Tests live in `src/tests.rs`, plus filesystem tests beside the code.
- Keep files under ~1,000 non-test lines, and split when a file stops reading as one concern.
- No I/O on the UI thread during frames, input or animation. Scans and mutations go through
  Rune's `Latest` workers and land in `poll`.
- Rune is pinned to one `dev` revision in `Cargo.toml`; the six `[patch.crates-io]` entries must
  use the same revision.
- Surface errors in the UI; never panic on filesystem errors.
- Headless scripts may mutate only throwaway fixtures under `/tmp`, never the repo.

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

