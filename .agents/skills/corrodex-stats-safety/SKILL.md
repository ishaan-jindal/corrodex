---
name: corrodex-stats-safety
description: Model-checks corrodex's folder-size worker slots with TLA+ (TLC) to prove that Latest never drops an answer because a newer request superseded it. Use when changing StatsSlot, pump_stats, ensure_sizes, clear_sizes, land_size or the stats part of poll in src/app.rs.
---

# Stats safety

`StatsSlot` carries a claim in its comment: "A request is made only on an idle
slot, so Latest's newest-answer-wins rule never drops an answer." That claim is
the only reason a folder count can't be lost between the worker and the row,
and it is a concurrency argument that tests cannot reach.

The property: **no answer is ever discarded because a newer request
superseded it.** A refresh may cancel a request on purpose; that is not a
supersede.

## Run

```sh
.agents/skills/corrodex-stats-safety/scripts/check.sh
```

It fetches the pinned TLA+ tools once into `~/.cache/corrodex-tla/` (needs
network on the first run and a Java 11 runtime), then runs TLC with one worker
and no fingerprint collisions. It exits `0` only when every invariant holds.
The full run takes a second. Set `TLA2TOOLS` to an existing `tla2tools.jar` to
run offline.

Read every TLC result with the pstack `/statechart` skill: it turns an invariant
violation into its shortest path in plain words. In TLC's own output, each state
of a counterexample names the model action that produced it (`Poll`, `Pump`,
`FinishStale`, ...), and the coverage table below maps it back to the Rust code.

## What it checks

| Invariant | Plain words | Harm it prevents |
| --- | --- | --- |
| `NoSupersededAnswer` | No answer was discarded because a newer request replaced its request. | A folder's count silently never appears, or an old answer lands for a path no longer being counted. |
| `SlotAgrees` | A slot holds a path exactly while its `Latest` is pending. | `StatsSlot.path` and its `Latest` drift apart, so the idle-slot guard checks the wrong thing. |

The check is sensitive to the guard: deleting `slotPath = "none"` from `Pump`
makes `NoSupersededAnswer` fail with a request made over a running attempt,
whose answer is then dropped.

## Current result

Both invariants hold at the sync commit. Nothing is being reported as a bug.

## Covered code

Confirmed to describe the code at commit
`771d200495feb95824772807e25100f84a3256c8`.

| Rust (src/app.rs) | Model |
| --- | --- |
| `StatsSlot` (325-328) | `slotPath`, `status`, `stale` |
| `needs_size` (784-786) | `Poll`'s `sizes1` filter |
| `is_counting` (789-794) | `Poll`'s `counting` |
| `ensure_sizes` (798-809) | `Poll`'s enqueue |
| `pump_stats` (812-823) | `Pump` |
| `land_size` (826-836) | `Poll`'s take |
| `clear_sizes` (705-713) | `Refresh` |
| stats part of `poll` (926-935) | `Poll` then `Pump` |

`Latest` is Rune's, at the pinned revision in `Cargo.toml`
(`rune-core/src/latest.rs`): `Request` supersedes, `cancel` drops, `take` hands
an answer over once.

Not covered: the rest of `poll`, navigation, the file operations, and the UI.

## What the model leaves out

- One slot is modeled (`STATS_SLOTS` is 2). Slots own separate `Latest`s and
  only share the queue's membership checks, so the guard is checked per slot.
- Two folders. The queue is a set, so FIFO order and starvation are not
  modeled; only membership, which is what the guard reads.
- Counts and their display are not modeled, only whether a folder has one.
- Worker completion is nondeterministic; the ages of several superseded
  attempts collapse into one `stale` flag, enough to witness a dropped answer.
- `refresh` is modeled by its stats effect; the scan and search it also starts
  are other checks.

## Changing the verification

When a change touches the covered code:

1. Read the Rust functions again and compare each action in
   `model/StatsSafety.tla` with the code it names. Guards, order and error
   paths must match; the abstraction list above must stay true.
2. Update the scenario block at the top of the model if the worker inputs
   changed.
3. Run `scripts/check.sh`. A new counterexample is a new question: report it,
   do not weaken an invariant to make it pass.
4. Only after confirming the model still describes the code, move the sync
   commit above to the new commit.

For bringing the check back in line after a change that did not recheck it, use
`/maintain-formal-verification-skill`.
