# Terminal launch

The empty-space context menu opens a terminal in the current folder.

## Sub-features

- `terminal-open` opens the user's terminal in the open folder with the folder as its
  working directory.
- `terminal-none` reports `No terminal found to open` in the status bar when no launcher
  is available.
- `terminal-folder-only` suppresses the action on Recent/Frequent pages.

## How to get to it (user POV)

- Right-click empty space in a folder and choose `Open terminal here`
  (`menu-terminal`), or click the terminal toolbar button.
- The app uses `$TERMINAL` when set, otherwise `xdg-terminal-exec` or a detected common
  terminal emulator.

## Driving it with drive.sh

Preconditions:

- `doctor.sh` exits `0`.
- A fresh fixture.
- A terminal launcher on `PATH`, or `TERMINAL` set to an executable. For a safe headless
  proof without opening a real window, create a stub that records its working directory:

```sh
cat > /tmp/opencode/corrodex-verify/terminal-stub.sh <<'EOF'
#!/bin/sh
pwd > /tmp/opencode/corrodex-verify/evidence/terminal-launch.cwd
EOF
chmod +x /tmp/opencode/corrodex-verify/terminal-stub.sh
```

Script `/tmp/opencode/corrodex-verify/scripts/terminal.json`:

```json
[
  {"t":0.10,"x":500,"y":370,"type":"secondary-click"},
  {"t":0.40,"key":"menu-terminal","type":"tap"}
]
```

Run:

```sh
TERMINAL=/tmp/opencode/corrodex-verify/terminal-stub.sh \
  .agents/skills/verify-corrodex/scripts/drive.sh \
  /tmp/opencode/corrodex-verify/scripts/terminal.json terminal-launch --at 0.70
```

The tree had the background context menu with `menu-terminal`, the menu closed after the
tap, no `error` status appeared, and `/tmp/opencode/corrodex-verify/evidence/terminal-launch.cwd`
contains `/tmp/opencode/corrodex-verify/fixture`.

## Gotchas

- Only drive terminal launch with `TERMINAL` pointed at a short-lived stub; a real
  emulator spawns a window that outlives the headless drive.
- The action is gated to folder pages; the background context menu is suppressed on
  Recent/Frequent.
- If no terminal can be found, the status bar reports `No terminal found to open`; if
  spawning fails, it reports `Can't open a terminal: ...`.
