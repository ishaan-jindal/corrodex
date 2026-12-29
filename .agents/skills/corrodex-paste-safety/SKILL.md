---
name: corrodex-paste-safety
description: Model-checks corrodex's paste, copy, cut, overwrite and link operations with TLA+ for data loss. Use when changing run_op, paste_one, paste, move_path, copy_path, free_name, taken_destinations, symbolic_link or hard_link in src/files.rs, or when investigating a paste, overwrite, keep-both, cut or link bug.
---

# Paste safety

The paste path is where corrodex can destroy a user's files. A test checks the
cases someone wrote down; this check explores every interleaving of the paste
protocol up to a small bound: every conflict mode, copy or cut, every clipboard
item, and every filesystem answer (success or I/O failure) at each step.

The property: **when a paste ends, no content that existed before it is gone,
unless a paste that landed replaced it.** A second model, `LinkSafety`, proves that
creating a symbolic or hard link never replaces existing content and only creates a link
between an existing source and a free target.

## Run

```sh
.agents/skills/corrodex-paste-safety/scripts/check.sh
```

It fetches the pinned TLA+ tools once into `~/.cache/corrodex-tla/` (needs
network on the first run and a Java 11 runtime), then runs TLC with one worker
and no fingerprint collisions. It exits `0` only when every invariant holds.
The full run takes a second. Set `TLA2TOOLS` to an existing `tla2tools.jar` to
run offline.

Read every TLC result with the pstack `/statechart` skill: it turns an invariant
violation into its shortest path in plain words. In TLC's own output, each state
of a counterexample names the model action that produced it
(`OverwriteRemove`, `PasteFails`, ...), and each action's comment and the
coverage table below map it back to the Rust code.

## What it checks

| Invariant | Plain words | Harm it prevents |
| --- | --- | --- |
| `NoLoss` | After the paste ends, every path that existed before still holds its content somewhere, or a completed paste replaced it. | An overwrite or cut destroys the old item and the new one never lands. |
| `AskConflictIsReadOnly` | A paste that stops to ask about conflicts has changed nothing. | The conflict prompt appears after some items were already pasted. |

The check script runs `PasteSafety.cfg` and `AskOnly.cfg` over `PasteSafety.tla`, and
`LinkSafety.cfg` over `LinkSafety.tla`; TLC stops at the first violation.

| Invariant | Plain words | Harm it prevents |
| --- | --- | --- |
| `NoLoss` (paste) | After the paste ends, every path that existed before still holds its content somewhere, or a completed paste replaced it. | An overwrite or cut destroys the old item and the new one never lands. |
| `AskConflictIsReadOnly` (paste) | A paste that stops to ask about conflicts has changed nothing. | The conflict prompt appears after some items were already pasted. |
| `ExistingPreserved` (link) | Existing paths keep their original content; a link never replaces or removes one. | A link creation clobbers an existing target or source. |
| `CreatedOnlyWhenFree` (link) | A created link only appears when the target was free and the source existed. | A failed check leaves a link at an occupied target. |
| `FailedLeavesUntouched` (link) | A failed link leaves the filesystem exactly as it started. | A failed operation partially mutates content. |

## Current result

`NoLoss` and `AskConflictIsReadOnly` both hold, and all three `LinkSafety` invariants
hold.

- `src/files.rs`, `paste_one`'s `Conflict::Overwrite` arm: the existing target
  is renamed to a free sibling (`free_name`) instead of removed, then the paste
  runs, and only then is the aside dropped (best effort). A failed paste
  renames the aside back; if that restore fails, the error names the path where
  the old item now lives. The destination is never destroyed before its
  replacement lands.
- TLC explores `OverwriteArchive`, then `PasteOkDropAside` /
  `PasteOkKeepAside` or `PasteFailsRestore` / `PasteFailsRestoreFails` (and the
  `PasteCutRemoveFails*` variants). The held item stays in `content` at `aside`
  until it is dropped into `replaced` or restored.

## Covered code

Confirmed to describe the code at commit
`8fb9a4b392bd9cf4da13d5434054e85c4708c902` (merge of PR #73). The paste code is
unchanged since `dde5d0f`; the new `Op::Link` arm sits beside the covered `Op::Paste` arm and
is outside this check.

| Rust (src/files.rs) | Model |
| --- | --- |
| `run_op`'s `Op::Paste` arm | `PrecheckDone`, the paste loop, `PasteLoopDone`, `Done` |
| `taken_destinations` | `PrecheckItem` |
| `paste_target` | `To` |
| `paste_one` | `PasteSame`, `PasteIntoSelf`, `PasteAskTaken`, `PasteSkip`, `OverwriteArchive`, `OverwriteArchiveFails`, `PasteOk`, `PasteOkDropAside`, `PasteOkKeepAside`, `PasteFails`, `PasteFailsRestore`, `PasteFailsRestoreFails`, `PasteCutRemoveFails`, `PasteCutRemoveFailsRestore`, `PasteCutRemoveFailsKeepAside`, `Target` |
| `free_name` | `FreeAt` over the scenario's `Keep` |
| `exists` | `content[p] # None` |
| `remove` | `PasteOkDropAside` / `PasteOkKeepAside` |
| `paste`, `move_path`, `copy_path` | `PasteOk`, `PasteCutRemoveFails`, `PasteFails` |
| `run_op`'s `Op::Link` arm | `LinkSafety` `TargetExists`, `MissingSource`, `CreateOk`, `CreateFails` |
| `symbolic_link`, `hard_link` | `CreateOk` / `CreateFails` with `kind` in `{"symbolic", "hard"}` |
| `exists` | target/source occupancy checks in `LinkSafety` |

Not covered: the `NewFolder`, `Rename` and `Delete` arms, scanning, searching, folder
sizes, activity scans, and the UI layer. Those destructive operations have different
properties and are covered by runtime tests rather than the paste model.

## What the model leaves out

- A path holds one content token: folders are atomic, and their contents are not
  modeled. A failed recursive copy or a partial `remove_dir_all` is one step.
- `free_name`'s name splitting (the dot, `from.is_dir()`) is abstracted: the
  scenario supplies the candidate sequence, whose last entry is reserved free.
- Symlinks are not modeled, though `exists` does not follow them and
  `copy_path` does.
- No other process changes the filesystem during a paste; the clipboard is the
  scenario's two items with one name.
- I/O failures are nondeterministic at every remove, rename and copy step, but
  success is only allowed where the code's guards allow it.
- `LinkSafety` models one source and one target path with atomic link creation; it
  abstracts symlink targets to a `Link(kind)` token and treats files and folders alike.

## Changing the verification

When a change touches the covered code:

1. Read the Rust functions again and compare each action in
   `model/PasteSafety.tla` and `model/LinkSafety.tla` with the code it names. Guards,
   order and error paths must match; the abstraction list above must stay true.
2. Update the scenario block at the top of the model (paths, initial choices,
   clipboard, `Keep`, `PrefixSet`) if the paste's inputs changed.
3. Run `scripts/check.sh`. A new counterexample is a new question: report it,
   do not weaken an invariant to make it pass.
4. Only after confirming the model still describes the code, move the sync
   commit above to the new commit.

For bringing the check back in line after a change that did not recheck it, use
`/maintain-formal-verification-skill`.
