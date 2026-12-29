# Native offline replay

This is a protocol model. A TLC run checks the finite system below. It cannot
establish filesystem behavior, platform scheduling or SQL isolation.

## Contract

Each installation has a durable queue partitioned by server and authenticated
caregiver. A command binds the child, event, operation UUID, payload and expected
event revision at creation. A retry uses that same identity. New events start
at revision zero. A successful create advances to one. Edits and deletes compare
the expected revision under the same transaction as the write and increment it.
All writers advance the revision, including legacy clients. A chained edit
depends on its predecessor succeeding. Never silently rebase a rejected edit
or use the current selection to redirect it.

1. Enqueue serializes writers across processes in the shared application
   container. Commit the command and optimistic state before acknowledging.
   File replacement requires syncing the temporary file, renaming within one
   directory and syncing the parent. Read the latest state under lock before
   changing it. Acknowledge storage errors visibly and keep the previous durable
   state recoverable. Preserve running timers and suspended accounts on migration.
2. Send the oldest unresolved command for an event. Independent events can
   proceed while a command waits. Transport failures retain the command with
   capped exponential jitter. Foreground, network recovery and OS scheduling
   can wake replay. A suspended process has no progress guarantee. Correct new device
   times using server time samples. Ordering and conflicts never depend on clocks.
3. Deliver authenticates and checks access. Serialize by operation and event.
   Atomically commit the outcome receipt and mutation. A replay must match
   the original command and returns its receipt without mutating again.
   Keep delete tombstones for as long as offline creation is possible. Serialize
   against child archival. The remove-child branch uses babies.archivedAt.
   Reject further writes and surface stranded work without changing its owner.
4. Ack consumes only the matching operation. Retain terminal conflicts and
   failures for review outside the replayable queue. Show the server state
   independently. Discard explicitly or edit the refreshed record as a new
   command. A stale receipt cannot replace newer server data. Pull refreshes
   the snapshot while pending commands remain overlaid.
5. Legacy journal entries keep their original IDs. An edit with no trustworthy
   revision requires reconciliation before sending. Never guess the current
   revision for a stale write.
6. Changes imported from the web app before Rune are marked unversioned. That
   app recorded no revisions and expected the server to match by event ID, so
   they are sent without an operation ID or expected revision. A repeated
   create returns the existing row, a repeated delete succeeds, and an edit
   overwrites the fields it names. Commands queued behind one start a new chain
   at the revision the server returns. New changes are never unversioned.

## Timer transitions in Rune

Rune derives an extra ordering rule from the stored queue. Before sending a
timer start, Rune waits for the server to acknowledge earlier commands that stop
or delete a running timer of the same kind for the same child. This includes
switches, resumes and restarts across different event IDs. The new event
starts at revision zero. The API predecessor still refers only to a write
on the same event. Finished logs, other kinds and other children can proceed
during backoff or conflict.

A conflicting stop, or a conflict earlier in that event’s queue, removes
the optimistic transition from the view. The journal retains the changes,
including later edits to linked segments, until the caregiver reviews and
discards them together. A refresh alone cannot release the start. This rule
orders one client’s commands. It cannot make writes from different clients
atomic. The Rust tests in `apps/rune/src/app/timer_transition_tests.rs`
cover these cross-event cases outside the single-event model below.

## Bounded experiment

Run from this directory with TLA+ tools 1.7.4 and Java 21. Put TLC state
outside the source tree.

```sh
java -Xmx2g -XX:+UseParallelGC -jar /tmp/bubs-tlc.jar -lncheck final -workers 3 -metadir /tmp/bub-tlc-v2 Offline
```

Two devices represent two caregivers of one child. The contested event has
four immutable command IDs. Device one creates then stops a timer. Device two
attempts an edit based on revision one then deletes based on its successful
edit. The stale edit can arrive even before creation. Base revisions are
inputs, so the model overapproximates what a caregiver could have observed.
Removal can interleave at any step. History is a ghost log of applied IDs.
A removed view is encoded by the sentinel sequence <<5>>.

Requests can be delivered in any order, dropped, or retained for redelivery.
One already acknowledged request can linger alongside all outstanding ones.
Replies are sets keyed by immutable receipt ID. Duplicate replies to completed
work are ignored. Crashes discard volatile replies and disable a device.
Enqueue and Ack abstract atomic durable transactions. Arbitrary partial disk
writes, corrupt storage, migration, authorization, undo, retry timing and clock
sampling need separate implementation tests.

Durable partitions acknowledged local submissions between pending and resolved
IDs. ExactlyOnce checks uniqueness and receipt agreement. Versioned checks
each applied base against the preceding history length. Ordered checks that
a predecessor resolved before a successor reached the server. Deleted and
Frozen prohibit subsequent application after deletion or removal.

Recover eventually ends faults and brings both devices online. Weak fairness
then requires continuously enabled sends, deliveries, acknowledgements and
refreshes to run. With finite submissions and eventual authorization, Resolves
requires each accepted command to reach a terminal result, including conflict
or removal. Converges requires both views to remain equal to the final server
state with no replayable writes. This is a temporal property. During a partition
views may differ. Terminal stuttering is intentional.

TLC 2.19 on the MacBook Pro explored 4,677,899 generated states, 538,317
distinct states and depth 24 in 67 seconds. All configured checks passed.
