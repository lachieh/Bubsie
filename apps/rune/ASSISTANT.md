# Answer caregiver questions

Use [the shared Rust API](src/assistant.rs) from the platform adapter. Pass
the signed-in caregiver, the babies on the active server, and a snapshot of
their visible entries. Capture the clock once per request. Use the device's
IANA time zone and the caregiver's volume setting.

```rust
use bubsie::assistant::{Log, Query};

let log = Log {
    babies: &profile.my_babies,
    caller: profile.me.id,
    entries: &events,
    now,
    zone: "America/New_York".parse().unwrap(),
    ounces: preferences.ounces,
};
let answer = log.ask(Some(baby_id), Query::Overnight)?;
```

Pass a baby UUID. Omit it only when the account has one baby. On
`ChooseBaby`, ask the caregiver to select a profile, even if two children
share a name. On `UnknownBaby`, refresh the profile. Keep the returned
`babyId` with the answer. Only display or speak it when the surface has
permission to reveal family information.

## Supply the history

Use the journal's `visible` view to apply pending changes to the server
snapshot. Include each event once. For time windows, load overlapping events
so a sleep that began before the window contributes its time inside it.
The recent cache holds at most 100 server events. If a query could need
older records, load them first. The library only knows the supplied history.
A disconnected cache omits unconfirmed remote timers.

## Request and response

Deserialize a request into `Query` or construct it directly. Serialize
`Answer` to get `babyId`, `spoken`, and `data`. Read `data.result` to
dispatch the structured answer. Times are UTC instants, durations are
seconds, and recorded volumes are milliliters. Speech uses local time and
either ml or oz. Missing facts return `empty` with an explanation.
Counts and summaries can be zero.

| Request                                            | Meaning                                                                                                                     |
| -------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `{"query":"lastFeed"}`                             | Latest feed by start time, including method and recorded amount                                                             |
| `{"query":"lastSide"}`                             | Latest recorded nursing side, skipping bottles and unspecified sides                                                        |
| `{"query":"timer","kind":"sleep"}`                 | Elapsed time for a running sleep, feed or pump timer                                                                        |
| `{"query":"diapersToday"}`                         | Changes since local midnight. A mixed change counts once in total and once in each category                                 |
| `{"query":"overnight"}`                            | Most recent local 10 PM through now or 7 AM, whichever comes first. Exactly 7 AM belongs to the next day’s daytime activity |
| `{"query":"since","start":"2026-03-08T03:00:00Z"}` | Activity from the given instant through now, including both endpoints                                                       |
| `{"query":"sinceLastEntry"}`                       | Activity since the caller created their latest entry for this baby, excluding that entry from counts                        |
| `{"query":"undoTarget"}`                           | Identify the caller's last entry for confirmation                                                                           |

Summaries count formula as bottles. Compare `measuredBottles` with
`bottles` before presenting `recordedMl` as a total. Overlapping sleep
intervals count once. When the window is still open, `asleepSeconds`
reports the entire running sleep, including time before the window.

## Confirm undo

Keep the baby and event IDs from `UndoTarget`. After confirmation, rebuild
the log from current records and call `log.undo(baby_id, event_id, delete)`.
The callback receives the matching event only if it is still the caller's
latest creation for that baby. Queue `Change::Delete(event.clone())` through
the journal, persist the change and return true on success. A false result
returns `DeleteFailed`. Retry with the same IDs. On `StaleUndo`, stop and
ask again before targeting a different event.

Creation time determines entry order even when a caregiver backdates a feed.
Refresh old cached rows without `loggedById` or `createdAt` before requesting
a caller-specific answer. They cannot establish ownership.

Rune sends the elapsed time each create waited to sync. The server subtracts
that delay from its receipt time to date creation and instant quick logs.
Timer starts and stops use the device clock so sync preserves their duration.
Explicit activity times stay unchanged. Queries exclude future starts, so a
timer on a fast device may appear later on another caregiver’s device. Older servers that reject this argument receive a compatible
retry and use receipt time, so delayed sync can change entry order there.

### Removal during a question

Build each log from the latest active profiles. Retain the requested ID
through asynchronous reads. Before speaking, showing a handover or committing
an undo, check the answer's ID against the current active list again. Discard
the answer and pending confirmation if the child has been removed. Never
retry that request with the newly selected child. The shared Rust API stores
no answer history. Adapters must invalidate their own cached responses.
