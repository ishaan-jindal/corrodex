---------------------------- MODULE PasteSafety ----------------------------
\* A model of the Paste arm of run_op (src/files.rs) over an abstract
\* filesystem: every path holds at most one content token. It asks one
\* question: can a paste destroy content that existed before it, without a
\* completed replacement?
\*
\* Each action names the Rust code it stands for. Paths are opaque strings;
\* PrefixSet says which pairs are Path::starts_with; Keep[i] is the sequence
\* free_name walks for item i (its first entry is To[i], its last is reserved
\* and always free).

EXTENDS Naturals, Sequences, FiniteSets

\* -- The scenario ----------------------------------------------------------
\* Two clipboard items with one file name, pasted into a folder that may
\* already hold that name. Edit these six definitions to model another paste.

Paths == {"dest", "s1/a", "s2/a", "dest/a", "dest/a (1)", "dest/a (2)", "dest/a (r1)", "dest/a (r2)"}

InitialChoices ==
    {{"s1/a", "s2/a", "dest/a"},
     {"s1/a", "s2/a"},
     {"s1/a", "s2/a", "dest/a", "dest/a (1)"},
     {"s1/a"}}

Src == <<"s1/a", "s2/a">>
To == <<"dest/a", "dest/a">>

Keep ==
    [i \in 1..2 |-> IF i = 1
                   THEN <<"dest/a", "dest/a (1)", "dest/a (2)", "dest/a (r1)">>
                   ELSE <<"dest/a", "dest/a (1)", "dest/a (2)", "dest/a (r2)">>]

PrefixSet == {}

\* -- The model -------------------------------------------------------------

Items == 1..Len(Src)

IsPrefix(p, q) == <<p, q>> \in PrefixSet

\* Content tokens. An original token names the path it started at, so a move
\* keeps it and a copy gets Copy: only pre-existing content can be lost.
None == [kind |-> "none"]
Copy == [kind |-> "copy"]
Orig(p) == [kind |-> "orig", at |-> p]

VARIABLES
    initial,  \* the starting filesystem this branch picked
    content,  \* Paths -> Token
    mode,     \* Conflict: "ask", "overwrite", "skip" or "keep"
    cut,      \* the clipboard's cut flag
    pc,       \* "precheck", "paste" or "done"
    idx,      \* the clipboard item being handled
    planned,  \* taken_destinations' planned list, as a set
    taken,    \* taken_destinations' taken list
    aside,    \* where an overwrite holds the old target, until it is dropped or restored
    replaced, \* tokens destroyed by a paste that did land
    select    \* OpDone.select

\* aside's "nothing held" value. It is not one of Paths.
NoPath == "none"

vars == <<initial, content, mode, cut, pc, idx, planned, taken, aside, replaced, select>>

Init ==
    /\ initial \in InitialChoices
    /\ content = [p \in Paths |-> IF p \in initial THEN Orig(p) ELSE None]
    /\ mode \in {"ask", "overwrite", "skip", "keep"}
    /\ cut \in BOOLEAN
    /\ pc = "precheck"
    /\ idx = 1
    /\ planned = {}
    /\ taken = {}
    /\ aside = NoPath
    /\ replaced = {}
    /\ select = {}

\* -- taken_destinations ----------------------------------------------------
\* One clipboard item per step: `for path in from { ... }`.
PrecheckItem ==
    LET i == idx
        to == To[i]
    IN /\ pc = "precheck"
       /\ mode = "ask"
       /\ idx <= Len(Src)
       /\ IF IsPrefix(Src[i], to)  \* .filter(|to| !to.starts_with(path))
          THEN /\ planned' = planned
               /\ taken' = taken
          ELSE /\ planned' = planned \cup {to}
               /\ taken' = taken \cup (IF content[to] # None \/ to \in planned THEN {to} ELSE {})
       /\ idx' = idx + 1
       /\ UNCHANGED <<initial, content, mode, cut, pc, aside, replaced, select>>

\* The loop ends: conflicts hold the whole paste back, otherwise paste_one runs.
PrecheckDone ==
    /\ pc = "precheck"
    /\ idx > Len(Src)
    /\ IF taken = {}
       THEN pc' = "paste" /\ idx' = 1
       ELSE pc' = "done" /\ idx' = idx
    /\ UNCHANGED <<initial, content, mode, cut, planned, taken, aside, replaced, select>>

\* Only Conflict::Ask runs the checks above.
SkipPrecheck ==
    /\ pc = "precheck"
    /\ mode # "ask"
    /\ pc' = "paste"
    /\ idx' = 1
    /\ UNCHANGED <<initial, content, mode, cut, planned, taken, aside, replaced, select>>

\* -- paste_one -------------------------------------------------------------
\* `if to == from` and `else if to.starts_with(from)` stop the loop untouched.
Reachable(i) == Src[i] # To[i] /\ ~IsPrefix(Src[i], To[i])

PasteSame ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Src[idx] = To[idx]
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, aside, replaced, select>>

PasteIntoSelf ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Src[idx] # To[idx]
    /\ IsPrefix(Src[idx], To[idx])
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, aside, replaced, select>>

\* -- the destination is taken ----------------------------------------------
\* Conflict::Ask reports it (only reachable when the precheck let it through).
PasteAskTaken ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ mode = "ask"
    /\ content[To[idx]] # None
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, aside, replaced, select>>

\* Conflict::Skip leaves it and pastes the rest.
PasteSkip ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ mode = "skip"
    /\ content[To[idx]] # None
    /\ idx' = idx + 1
    /\ UNCHANGED <<initial, content, mode, cut, pc, planned, taken, aside, replaced, select>>

\* free_name: the first candidate that does not exist. The last one is reserved.
RECURSIVE FreeAt(_, _)
FreeAt(i, n) ==
    IF content[Keep[i][n]] = None THEN Keep[i][n] ELSE FreeAt(i, n + 1)

\* Conflict::Overwrite: the old target is renamed to a free sibling, not removed:
\* `fs::rename(&to, &free_name(&to, from.is_dir()))`. The token is held at aside.
OverwriteArchive ==
    LET i == idx
        a == FreeAt(i, 1)
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ mode = "overwrite"
       /\ aside = NoPath
       /\ content[To[idx]] # None
       /\ content' = [content EXCEPT ![a] = content[To[idx]], ![To[idx]] = None]
       /\ aside' = a
       /\ UNCHANGED <<initial, mode, cut, pc, idx, planned, taken, replaced, select>>

\* ... or the rename fails, and the paste ends with the target untouched.
OverwriteArchiveFails ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ mode = "overwrite"
    /\ aside = NoPath
    /\ content[To[idx]] # None
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, aside, replaced, select>>

\* The path this paste writes: `to`, or free_name's pick under KeepBoth.
Target(i) ==
    IF mode = "keep" /\ content[To[i]] # None THEN FreeAt(i, 1) ELSE To[i]

\* -- paste / move_path / copy_path ------------------------------------------
\* The paste lands with nothing held aside: copy writes Copy, a cut moves the
\* source token.
PasteOk ==
    LET t == Target(idx)
        src == Src[idx]
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside = NoPath
       /\ content[src] # None
       /\ content[t] = None
       /\ IF cut
          THEN content' = [content EXCEPT ![t] = content[src], ![src] = None]
          ELSE content' = [content EXCEPT ![t] = Copy]
       /\ select' = select \cup {t}
       /\ idx' = idx + 1
       /\ UNCHANGED <<initial, mode, cut, pc, planned, taken, aside, replaced>>

\* The paste lands with an old item held aside, and `remove(&aside)` drops it.
PasteOkDropAside ==
    LET t == Target(idx)
        src == Src[idx]
        landed == IF cut
                  THEN [content EXCEPT ![t] = content[src], ![src] = None]
                  ELSE [content EXCEPT ![t] = Copy]
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside # NoPath
       /\ content[aside] # None
       /\ content[src] # None
       /\ content[t] = None
       /\ content' = [landed EXCEPT ![aside] = None]
       /\ replaced' = replaced \cup {content[aside]}
       /\ select' = select \cup {t}
       /\ aside' = NoPath
       /\ idx' = idx + 1
       /\ UNCHANGED <<initial, mode, cut, pc, planned, taken>>

\* ... or the best-effort remove fails, and the old item is left at aside.
PasteOkKeepAside ==
    LET t == Target(idx)
        src == Src[idx]
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside # NoPath
       /\ content[src] # None
       /\ content[t] = None
       /\ IF cut
          THEN content' = [content EXCEPT ![t] = content[src], ![src] = None]
          ELSE content' = [content EXCEPT ![t] = Copy]
       /\ select' = select \cup {t}
       /\ aside' = NoPath
       /\ idx' = idx + 1
       /\ UNCHANGED <<initial, mode, cut, pc, planned, taken, replaced>>

\* A cross-device move's copy landed but removing the source failed: both stay.
PasteCutRemoveFails ==
    LET t == Target(idx)
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside = NoPath
       /\ cut
       /\ content[Src[idx]] # None
       /\ content[t] = None
       /\ content' = [content EXCEPT ![t] = Copy]
       /\ pc' = "done"
       /\ UNCHANGED <<initial, mode, cut, idx, planned, taken, aside, replaced, select>>

\* Same, with an old item held aside: the rename back over the copy succeeds.
PasteCutRemoveFailsRestore ==
    LET t == Target(idx)
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside # NoPath
       /\ content[aside] # None
       /\ cut
       /\ content[Src[idx]] # None
       /\ content[t] = None
       /\ content' = [content EXCEPT ![t] = content[aside], ![aside] = None]
       /\ aside' = NoPath
       /\ pc' = "done"
       /\ UNCHANGED <<initial, mode, cut, idx, planned, taken, replaced, select>>

\* ... or the rename back fails (the landed copy is in the way), so both stay.
PasteCutRemoveFailsKeepAside ==
    LET t == Target(idx)
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside # NoPath
       /\ cut
       /\ content[Src[idx]] # None
       /\ content[t] = None
       /\ content' = [content EXCEPT ![t] = Copy]
       /\ aside' = NoPath
       /\ pc' = "done"
       /\ UNCHANGED <<initial, mode, cut, idx, planned, taken, replaced, select>>

\* The paste fails with nothing held aside: rename, copy or the source's
\* metadata. Nothing lands.
PasteFails ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ aside = NoPath
    /\ content[Target(idx)] = None
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, aside, replaced, select>>

\* The paste fails with an old item held aside, and the rename back succeeds.
PasteFailsRestore ==
    LET t == Target(idx)
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside # NoPath
       /\ content[aside] # None
       /\ content[t] = None
       /\ content' = [content EXCEPT ![t] = content[aside], ![aside] = None]
       /\ aside' = NoPath
       /\ pc' = "done"
       /\ UNCHANGED <<initial, mode, cut, idx, planned, taken, replaced, select>>

\* ... or the rename back fails, and the old item stays at aside (the error names it).
PasteFailsRestoreFails ==
    LET t == Target(idx)
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ aside # NoPath
       /\ content[aside] # None
       /\ content[t] = None
       /\ aside' = NoPath
       /\ pc' = "done"
       /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, replaced, select>>

\* `for path in from` ends: the paste is over.
PasteLoopDone ==
    /\ pc = "paste"
    /\ idx > Len(Src)
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, aside, replaced, select>>

Done ==
    /\ pc = "done"
    /\ UNCHANGED vars

Next ==
    PrecheckItem \/ PrecheckDone \/ SkipPrecheck
    \/ PasteSame \/ PasteIntoSelf \/ PasteAskTaken \/ PasteSkip
    \/ OverwriteArchive \/ OverwriteArchiveFails
    \/ PasteOk \/ PasteOkDropAside \/ PasteOkKeepAside
    \/ PasteCutRemoveFails \/ PasteCutRemoveFailsRestore \/ PasteCutRemoveFailsKeepAside
    \/ PasteFails \/ PasteFailsRestore \/ PasteFailsRestoreFails
    \/ PasteLoopDone
    \/ Done

Spec == Init /\ [][Next]_vars

\* -- What must hold --------------------------------------------------------
\* No content that existed before the paste is gone without a landed replacement.
\* Checked once the paste is over: while it runs, an Overwrite holds the old
\* target at aside; a landed paste drops it into replaced, a failed one renames
\* it back, and either step may fail and leave the token at aside.
NoLoss ==
    pc = "done" =>
        \A p \in initial :
            (\E q \in Paths : content[q] = Orig(p)) \/ Orig(p) \in replaced

\* A paste that stops to ask about conflicts has touched nothing.
AskConflictIsReadOnly ==
    (pc = "done" /\ taken # {}) =>
        content = [p \in Paths |-> IF p \in initial THEN Orig(p) ELSE None]

\* The reserved candidate is free in every configuration: free_name terminates.
ASSUME \A i \in Items :
    Keep[i][Len(Keep[i])] \notin {To[j] : j \in Items}
    /\ \A j \in Items : \A n \in 1..Len(Keep[j]) - 1 : Keep[i][Len(Keep[i])] # Keep[j][n]
    /\ \A start \in InitialChoices : Keep[i][Len(Keep[i])] \notin start

ASSUME Len(Src) >= 1 /\ DOMAIN Keep = Items

=============================================================================
