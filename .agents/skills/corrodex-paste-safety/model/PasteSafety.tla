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
    victim,   \* the token an overwrite removed, until its paste lands
    replaced, \* tokens destroyed by a paste that did land
    select    \* OpDone.select

vars == <<initial, content, mode, cut, pc, idx, planned, taken, victim, replaced, select>>

Init ==
    /\ initial \in InitialChoices
    /\ content = [p \in Paths |-> IF p \in initial THEN Orig(p) ELSE None]
    /\ mode \in {"ask", "overwrite", "skip", "keep"}
    /\ cut \in BOOLEAN
    /\ pc = "precheck"
    /\ idx = 1
    /\ planned = {}
    /\ taken = {}
    /\ victim = None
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
       /\ UNCHANGED <<initial, content, mode, cut, pc, victim, replaced, select>>

\* The loop ends: conflicts hold the whole paste back, otherwise paste_one runs.
PrecheckDone ==
    /\ pc = "precheck"
    /\ idx > Len(Src)
    /\ IF taken = {}
       THEN pc' = "paste" /\ idx' = 1
       ELSE pc' = "done" /\ idx' = idx
    /\ UNCHANGED <<initial, content, mode, cut, planned, taken, victim, replaced, select>>

\* Only Conflict::Ask runs the checks above.
SkipPrecheck ==
    /\ pc = "precheck"
    /\ mode # "ask"
    /\ pc' = "paste"
    /\ idx' = 1
    /\ UNCHANGED <<initial, content, mode, cut, planned, taken, victim, replaced, select>>

\* -- paste_one -------------------------------------------------------------
\* `if to == from` and `else if to.starts_with(from)` stop the loop untouched.
Reachable(i) == Src[i] # To[i] /\ ~IsPrefix(Src[i], To[i])

PasteSame ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Src[idx] = To[idx]
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, victim, replaced, select>>

PasteIntoSelf ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Src[idx] # To[idx]
    /\ IsPrefix(Src[idx], To[idx])
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, victim, replaced, select>>

\* -- the destination is taken ----------------------------------------------
\* Conflict::Ask reports it (only reachable when the precheck let it through).
PasteAskTaken ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ mode = "ask"
    /\ content[To[idx]] # None
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, victim, replaced, select>>

\* Conflict::Skip leaves it and pastes the rest.
PasteSkip ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ mode = "skip"
    /\ content[To[idx]] # None
    /\ idx' = idx + 1
    /\ UNCHANGED <<initial, content, mode, cut, pc, planned, taken, victim, replaced, select>>

\* Conflict::Overwrite: `remove(&to)?` succeeds, and the old token is held.
OverwriteRemove ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ mode = "overwrite"
    /\ victim = None
    /\ content[To[idx]] # None
    /\ content' = [content EXCEPT ![To[idx]] = None]
    /\ victim' = content[To[idx]]
    /\ UNCHANGED <<initial, mode, cut, pc, idx, planned, taken, replaced, select>>

\* ... or the remove fails, and the paste ends with an error.
OverwriteRemoveFails ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ mode = "overwrite"
    /\ victim = None
    /\ content[To[idx]] # None
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, victim, replaced, select>>

\* free_name: the first candidate that does not exist. The last one is reserved.
RECURSIVE FreeAt(_, _)
FreeAt(i, n) ==
    IF content[Keep[i][n]] = None THEN Keep[i][n] ELSE FreeAt(i, n + 1)

\* The path this paste writes: `to`, or free_name's pick under KeepBoth.
Target(i) ==
    IF mode = "keep" /\ content[To[i]] # None THEN FreeAt(i, 1) ELSE To[i]

\* -- paste / move_path / copy_path ------------------------------------------
\* The paste lands: copy writes Copy, a cut moves the source token.
PasteOk ==
    LET t == Target(idx)
        src == Src[idx]
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ content[src] # None
       /\ content[t] = None
       /\ IF cut
          THEN content' = [content EXCEPT ![t] = content[src], ![src] = None]
          ELSE content' = [content EXCEPT ![t] = Copy]
       /\ select' = select \cup {t}
       /\ replaced' = IF victim = None THEN replaced ELSE replaced \cup {victim}
       /\ victim' = None
       /\ idx' = idx + 1
       /\ UNCHANGED <<initial, mode, cut, pc, planned, taken>>

\* A cross-device move's copy landed but removing the source failed: both stay.
PasteCutRemoveFails ==
    LET t == Target(idx)
    IN /\ pc = "paste"
       /\ idx <= Len(Src)
       /\ Reachable(idx)
       /\ cut
       /\ content[Src[idx]] # None
       /\ content[t] = None
       /\ content' = [content EXCEPT ![t] = Copy]
       /\ pc' = "done"
       /\ UNCHANGED <<initial, mode, cut, idx, planned, taken, victim, replaced, select>>

\* The paste fails: rename, copy or the source's metadata. Nothing lands.
PasteFails ==
    /\ pc = "paste"
    /\ idx <= Len(Src)
    /\ Reachable(idx)
    /\ content[Target(idx)] = None
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, victim, replaced, select>>

\* `for path in from` ends: the paste is over.
PasteLoopDone ==
    /\ pc = "paste"
    /\ idx > Len(Src)
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, mode, cut, idx, planned, taken, victim, replaced, select>>

Done ==
    /\ pc = "done"
    /\ UNCHANGED vars

Next ==
    PrecheckItem \/ PrecheckDone \/ SkipPrecheck
    \/ PasteSame \/ PasteIntoSelf \/ PasteAskTaken \/ PasteSkip
    \/ OverwriteRemove \/ OverwriteRemoveFails
    \/ PasteOk \/ PasteCutRemoveFails \/ PasteFails
    \/ PasteLoopDone
    \/ Done

Spec == Init /\ [][Next]_vars

\* -- What must hold --------------------------------------------------------
\* No content that existed before the paste is gone without a landed replacement.
\* Checked once the paste is over: while it runs, an Overwrite holds the removed
\* token aside, and a paste that lands puts its replacement in place.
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
