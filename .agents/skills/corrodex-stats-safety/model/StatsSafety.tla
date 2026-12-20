---------------------------- MODULE StatsSafety ----------------------------
\* A model of the folder-size workers in src/app.rs: the StatsSlot struct,
\* pump_stats, ensure_sizes, clear_sizes, land_size and the stats part of poll,
\* with Latest's semantics from rune-core/src/latest.rs.
\*
\* The claim under test (StatsSlot's comment): "A request is made only on an
\* idle slot, so Latest's newest-answer-wins rule never drops an answer."

EXTENDS Naturals, Sequences, FiniteSets

\* -- The scenario ----------------------------------------------------------
Paths == {"p", "q"}   \* folders the list can show
\* One slot is modeled: STATS_SLOTS is 2, but each slot owns its own Latest and
\* only shares the queue's membership checks, so the guard is checked per slot.

VARIABLES
    sizes,    \* folders with a landed count (the count itself is irrelevant)
    queued,   \* size_queue's paths, as a set: membership is what the guard reads
    slotPath, \* StatsSlot.path: a folder or "none"
    status,   \* Latest's newest request: "idle", "running" or "answer"
    stale,    \* an older attempt may still finish; its answer will be dropped
    dropped   \* an answer was discarded because a newer request superseded it

vars == <<sizes, queued, slotPath, status, stale, dropped>>

Init ==
    /\ sizes = {}
    /\ queued = {}
    /\ slotPath = "none"
    /\ status = "idle"
    /\ stale = FALSE
    /\ dropped = FALSE

\* -- Latest (rune-core/src/latest.rs) ---------------------------------------
\* The newest attempt's work returns: its answer lands, waiting to be taken.
FinishNew ==
    /\ status = "running"
    /\ status' = "answer"
    /\ UNCHANGED <<sizes, queued, slotPath, stale, dropped>>

\* An older attempt's work returns after being superseded: the answer is lost.
FinishStale ==
    /\ stale
    /\ stale' = FALSE
    /\ dropped' = TRUE
    /\ UNCHANGED <<sizes, queued, slotPath, status>>

\* -- poll's take loop, then ensure_sizes' enqueue --------------------------
\* take: a landed answer is stored and the slot freed.
\* ensure_sizes: a visible folder is queued when it has no count and is not
\* already queued or being counted.
Poll(visible) ==
    LET landed == status = "answer"
        sizes1 == IF landed THEN sizes \cup {slotPath} ELSE sizes
        slot1 == IF landed THEN "none" ELSE slotPath
        counting == queued \cup (IF slot1 = "none" THEN {} ELSE {slot1})
    IN /\ sizes' = sizes1
       /\ slotPath' = slot1
       /\ status' = IF landed THEN "idle" ELSE status
       /\ queued' = queued \cup ((visible \ sizes1) \ counting)
       /\ UNCHANGED <<stale, dropped>>

\* -- pump_stats ------------------------------------------------------------
\* Starts a queued folder on an idle slot. The guard is the claim.
Pump ==
    /\ slotPath = "none"
    /\ queued # {}
    /\ \E p \in queued :
        /\ queued' = queued \ {p}
        /\ slotPath' = p
        /\ status' = "running"
        \* Latest's newest-answer-wins rule: a request supersedes what was there.
        /\ stale' = (stale \/ (status = "running"))
        /\ dropped' = (dropped \/ (status = "answer"))
        /\ UNCHANGED sizes

\* -- clear_sizes (refresh) --------------------------------------------------
\* sizes, queue and every slot's request are dropped on purpose.
Refresh ==
    /\ slotPath' = "none"
    /\ status' = "idle"
    /\ stale' = FALSE
    /\ sizes' = {}
    /\ queued' = {}
    /\ UNCHANGED dropped

Next ==
    \/ Refresh
    \/ \E visible \in SUBSET Paths : Poll(visible)
    \/ Pump
    \/ FinishNew
    \/ FinishStale

Spec == Init /\ [][Next]_vars

\* -- What must hold --------------------------------------------------------
\* No answer is ever discarded because a newer request superseded it.
NoSupersededAnswer == dropped = FALSE

\* The slot's path and Latest agree: a path is held exactly while it is pending.
SlotAgrees ==
    (status = "idle") <=> (slotPath = "none")

=============================================================================
