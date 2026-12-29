---
name: verify-corrodex
description: Verifies corrodex, the native Rune file manager, by driving its real UI headlessly with Rune script events and capturing element-tree, screenshot and filesystem evidence. Use when checking a change to corrodex, reproducing a bug in it, or proving a user-facing feature still works.
---

# Verify corrodex

corrodex is a native GUI file manager (Rust + Rune). The agent cannot see a window, but
Rune's headless tooling runs the same app offscreen: scripted input events, a JSON dump of
the element tree, and a PNG of the frame. That is the verification surface; a real window
is only a human's final look.

## Launch

There is no long-lived server. Each drive is one short-lived process:

```sh
cargo build                      # once; the first build compiles Rune and wgpu and is slow
cargo run -- --snap /tmp/opencode/corrodex-verify/evidence/files.png --scene files --scale 1
```

A run is ready when it exits `0`, prints a `rune: N frames at 60 fps, ...` summary on
stderr, and writes a non-empty PNG/JSON. `--scene files|recent|frequent|help|settings|keybindings`
picks the built-in demo scene; without `--scene` the app opens the folder argument (or the cwd).

A real window, for a human only: `cargo run -- <folder>`. It needs a Wayland/X11 display
and a Vulkan driver, and unlike a capture run it reads and writes the user's
`~/.config/corrodex/settings.toml`. Do not do that during verification.

## Doctor

```sh
.agents/skills/verify-corrodex/scripts/doctor.sh
```

It prints the repo, toolchain and display, then renders the `files` scene headlessly once.
Exit `0` means this checkout is worth driving. On failure: the log at
`/tmp/opencode/corrodex-verify/evidence/doctor.log` has the build or render error. A
missing Vulkan driver is fixed by installing `mesa-vulkan-drivers` or pointing
`VK_ICD_FILENAMES` at the lavapipe ICD, exactly as `.github/workflows/ci.yml` does. If it
just kept compiling, rerun.

## Drive

`scripts/drive.sh` is the harness:

```sh
.agents/skills/verify-corrodex/scripts/drive.sh SCRIPT.json NAME [--at SECONDS] [extra args...]
```

It rebuilds a throwaway fixture at `/tmp/opencode/corrodex-verify/fixture`, opens it,
replays the script, and captures at `--at` (default `2.0`; `--at` may be earlier than
later events to capture an intermediate state).
Use `/tmp/opencode/corrodex-verify/scripts/` for script files; never add them to the repo.

A script is a JSON array of events. The shapes this app uses:

```json
[
  {"t": 0.10, "type": "key", "name": "Down"},
  {"t": 0.20, "type": "key", "name": "f", "cmd": true},
  {"t": 0.30, "type": "type", "text": "gamma"},
  {"t": 0.40, "key": "entry-beta.txt", "type": "tap"},
  {"t": 0.50, "key": "entry-alpha", "type": "double-click"},
  {"t": 0.55, "key": "entry-beta.txt", "type": "secondary-click"},
  {"t": 0.60, "x": 881, "y": 150, "type": "tap"},
  {"t": 0.70, "type": "mark", "name": "done"}
]
```

- `key` names are case-sensitive (`"Enter"`, `"Backspace"`, `"Delete"`, `"F2"`, `"Down"`).
- `"cmd": true` is the platform's primary modifier (Ctrl on Linux), as in `mod+f`.
- `tap`/`double-click`/`secondary-click` take either an element `key` or window `x`/`y`
  in points.
- `type` emits one character every 0.035 s: schedule the next event after the text ends,
  or it truncates the input.

Element keys come from `src/ui/`. The useful stable ones: `entry-<name>` for a row in a
folder (`entry-<absolute path>` while filtering), `address`, `search`, `address-field`,
`address-suggestions`/`address-suggestion-<name>`, `header-name|modified|size`,
`place-Home|Downloads|Documents|Desktop|Root`,
`pin-<absolute path>`, `nav-recent|nav-frequent`, `rail-recent|rail-frequent`,
`recent-page`/`recent-hero`/`recent-resume`/`recent-row-<name>`/`recent-pin-<name>`,
`frequent-page`/`frequent-card-<name>`/`frequent-pin-<name>`/`frequent-suggestion`/
`suggestion-pin`/`suggestion-not-now`, `clear-history`,
`prompt`/`prompt-input`, `menu-anchor`, `context`/`context-links`/`context-sort` and
`menu-*`, `settings-sheet`, `help-sheet`/`help-action-<id>`.
Rows are virtualized: only visible rows are in the tree. Controls without keys (most
settings widgets, toolbar Back/Forward) are driven by `x`/`y`: dump the tree once, take
the element's `rect`, and tap its centre in a second run.

## Evidence

Every drive writes to `/tmp/opencode/corrodex-verify/evidence/`:

- `NAME.png` - what the frame looks like.
- `NAME.tree.json` - what the UI state is: `{viewport, elements: [{path, key, role, rect,
  label, text, selected, ...}]}`. Assert on keys, labels and text with `jq`.
- `NAME.log` - the `rune:` frame summary, or the error when the run failed.
- `NAME.fixture.txt` - the fixture's files after the run, for side effects.

Proof standards:

- Drive the real user path - keys and pointer events through the UI - not test-only
  entry points or internal setters.
- Capture the action and the resulting state: e.g. for a rename, the typed prompt and
  the resulting `entry-renamed.txt` row plus `renamed.txt` on disk.
- Assert side effects (files created, renamed, deleted) from `NAME.fixture.txt`, not only
  from the screen.
- Prefer two captures at different `--at` times from one script over one final screen.
- No mocks are needed: the fixture is a real folder and all work is local.

## Cleanup

Headless runs leave no process behind. The fixture is rebuilt at the start of every drive,
so remove it when done:

```sh
rm -rf /tmp/opencode/corrodex-verify/fixture
```

Keep `/tmp/opencode/corrodex-verify/evidence/` - proof artifacts outlive the run. If a
real window was launched, kill that exact PID; never kill by process name. Never touch
`~/.config/corrodex/settings.toml`.

## Helpers

- `scripts/doctor.sh` - the read-only readiness check above.
- `scripts/drive.sh` - the scripted drive and evidence capture above.

Both are executable and are invoked from the repo root as shown.

The feature map is in [`features/README.md`](features/README.md). For keeping it honest as
the app changes, use `/maintain-verification-skill`.
