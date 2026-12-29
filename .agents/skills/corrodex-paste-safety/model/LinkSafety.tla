---------------------------- MODULE LinkSafety ----------------------------
\* A model of the Op::Link arm of run_op (src/files.rs). It asks one
\* question: can creating a symbolic or hard link destroy existing content or
\* create something over a taken target?
\*
\* Each action names the Rust code it stands for. Paths are opaque strings;
\* content tokens are None, Orig(p) for pre-existing content, or Link(kind).

EXTENDS Naturals, Sequences, FiniteSets

Paths == {"src", "dest"}

Orig(p) == [token |-> "orig", at |-> p]
None == [token |-> "none"]
Link(k) == [token |-> "link", kind |-> k]

VARIABLES
    initial, \* paths that held content before the link attempt
    content, \* Paths -> Token
    kind,    \* LinkKind::Symbolic or LinkKind::Hard
    pc,      \* "precheck" or "done"
    created, \* OpDone.select names dest
    failed   \* OpDone.error is Some

vars == <<initial, content, kind, pc, created, failed>>

Init ==
    /\ initial \in SUBSET Paths
    /\ content = [p \in Paths |-> IF p \in initial THEN Orig(p) ELSE None]
    /\ kind \in {"symbolic", "hard"}
    /\ pc = "precheck"
    /\ created = FALSE
    /\ failed = FALSE

\* if exists(&to) { ... already exists ... } \* exists = symlink_metadata is_ok
TargetExists ==
    /\ pc = "precheck"
    /\ content["dest"] # None
    /\ pc' = "done"
    /\ failed' = TRUE
    /\ UNCHANGED <<initial, content, kind, created>>

\* else if fs::symlink_metadata(&from).is_err() { ... Can't create link ... }
MissingSource ==
    /\ pc = "precheck"
    /\ content["dest"] = None
    /\ content["src"] = None
    /\ pc' = "done"
    /\ failed' = TRUE
    /\ UNCHANGED <<initial, content, kind, created>>

\* symbolic_link / fs::hard_link returns Ok: target is a new link, source untouched.
CreateOk ==
    /\ pc = "precheck"
    /\ content["dest"] = None
    /\ content["src"] # None
    /\ content' = [content EXCEPT !["dest"] = Link(kind)]
    /\ created' = TRUE
    /\ failed' = FALSE
    /\ pc' = "done"
    /\ UNCHANGED <<initial, kind>>

\* symbolic_link / fs::hard_link returns Err: nothing changes on disk.
CreateFails ==
    /\ pc = "precheck"
    /\ content["dest"] = None
    /\ content["src"] # None
    /\ created' = FALSE
    /\ failed' = TRUE
    /\ pc' = "done"
    /\ UNCHANGED <<initial, content, kind>>

Done ==
    /\ pc = "done"
    /\ UNCHANGED vars

Next == TargetExists \/ MissingSource \/ CreateOk \/ CreateFails \/ Done

Spec == Init /\ [][Next]_vars

\* Existing paths keep their original content; a link never replaces or removes one.
ExistingPreserved ==
    /\ ("src" \in initial) => (content["src"] = Orig("src"))
    /\ ("dest" \in initial) => (content["dest"] = Orig("dest"))

\* A created link only appears when the target was free and the source existed.
CreatedOnlyWhenFree ==
    created =>
        /\ "dest" \notin initial
        /\ "src" \in initial
        /\ content["dest"] = Link(kind)
        /\ content["src"] = Orig("src")

\* A failed link leaves the filesystem exactly as it started.
FailedLeavesUntouched ==
    failed =>
        content = [p \in Paths |-> IF p \in initial THEN Orig(p) ELSE None]

=============================================================================
