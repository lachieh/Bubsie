//! The server snapshot and unacknowledged changes have separate lifetimes. A poll
//! replaces only the snapshot. Replaying the journal on top keeps the UI optimistic.
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::{Event, Id, Instant, Kind, Measurement, Preferences, Profile};

pub const RECENT_LIMIT: usize = 100;

/// Older active timers follow the newest-first page and do not extend its coverage.
pub fn recent_floor(events: &[Event]) -> Option<Instant> {
    events.get(RECENT_LIMIT - 1).map(|event| event.started_at)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Change {
    Create(Event),
    Edit { before: Event, after: Event },
    Delete(Event),
}

impl Change {
    fn starts_timer(&self) -> bool {
        matches!(self, Self::Create(e) if e.running())
    }

    fn closes_timer(&self) -> bool {
        match self {
            Self::Edit { before, after } => {
                before.running() && !after.running() || before.paused && !after.paused
            }
            Self::Delete(e) => e.active_timer(),
            Self::Create(_) => false,
        }
    }

    pub fn event(&self) -> &Event {
        match self {
            Self::Create(e) | Self::Delete(e) | Self::Edit { after: e, .. } => e,
        }
    }

    pub fn variables(&self) -> Value {
        let e = self.event();
        let mut vars = json!({"id":e.id});
        let previous = match self {
            Self::Create(_) => {
                vars["babyId"] = json!(e.baby_id);
                vars["type"] = json!(e.kind());
                None
            }
            Self::Edit { before, .. } => Some(before),
            Self::Delete(_) => return vars,
        };
        if previous.is_none_or(|b| b.started_at != e.started_at) {
            vars["startedAt"] = json!(e.started_at);
        }
        if previous.is_none_or(|b| b.ended_at != e.ended_at) {
            vars["endedAt"] = json!(e.ended_at);
        }
        if previous.is_some_and(|b| b.paused != e.paused) {
            vars["paused"] = json!(e.paused);
        }
        if previous.is_none_or(|b| b.details != e.details) {
            vars[format!("{}Meta", e.kind().key())] = e.details.metadata();
        }
        vars
    }

    pub fn sync_variables(&self, now: Instant) -> Value {
        let mut vars = self.variables();
        if let Self::Create(event) = self
            && let Some(created) = event.created_at
        {
            vars["queuedMs"] = json!((now - created).num_milliseconds().max(0));
            if event.details.instant() && event.started_at == created {
                vars["startedAt"] = Value::Null;
            }
        }
        vars
    }

    fn apply(&self, events: &mut HashMap<Id, Event>) {
        match self {
            Self::Create(e) => {
                events.entry(e.id).or_insert_with(|| e.clone());
            }
            Self::Edit { before, after } => {
                let e = events.entry(after.id).or_insert_with(|| before.clone());
                if before.started_at != after.started_at {
                    e.started_at = after.started_at;
                }
                if before.ended_at != after.ended_at {
                    e.ended_at = after.ended_at;
                }
                if before.paused != after.paused {
                    e.paused = after.paused;
                }
                if before.details != after.details {
                    e.details = after.details.clone();
                }
            }
            Self::Delete(e) => {
                events.remove(&e.id);
            }
        }
    }
}

pub type Pending = offline_sync::Command<Change, Instant>;

impl offline_sync::Mutation for Change {
    type Key = Id;
    fn key(&self) -> Id {
        self.event().id
    }
    fn base(&self) -> Option<u32> {
        match self {
            Self::Create(_) => Some(0),
            Self::Edit { before, .. } | Self::Delete(before) => before.version,
        }
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Journal {
    pub clock_offset_ms: i64,
    pub profile: Option<Profile>,
    pub selected: Option<Id>,
    pub recent: HashMap<Id, Vec<Event>>,
    pub growth: HashMap<Id, Vec<Measurement>>,
    // Automations can log events as this caregiver too. Remember the last
    // segment started on this phone per child and kind, even after sync.
    #[cfg(any(target_os = "android", test))]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub local_starts: HashMap<Id, HashMap<Kind, Id>>,
    pub outbox: Vec<Pending>,
    // Pending timer IDs that disappeared after a confirmed read. Keep
    // replaying their operations, but never redraw them from a late receipt.
    #[serde(skip_serializing_if = "HashSet::is_empty")]
    withdrawn: HashSet<Id>,
    pub prefs: Preferences,
    #[serde(skip_serializing_if = "HashSet::is_empty")]
    pub paused: HashSet<Id>,
    pub skipped_amounts: Vec<Id>,
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub handled_taps: Vec<crate::app::HandledTap>,
}

#[derive(Default)]
struct TimerTransitions {
    waiting: HashSet<Id>,
    // Event -> conflicted event that also holds its follow-up edits.
    conflicts: HashMap<Id, Id>,
    // A closing timer blocks starts. Its event ID is recorded on conflict.
    closing: HashMap<(Id, Kind), Option<Id>>,
}

impl TimerTransitions {
    fn hold_for_review(&mut self, event: Id) {
        self.conflicts.entry(event).or_insert(event);
    }
}

fn conflict(p: &Pending) -> bool {
    p.error.as_deref().is_some_and(|e| e.starts_with("SYNC_"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn migrate(commands: &mut [Pending]) {
    use offline_sync::Mutation;
    let mut previous = HashMap::new();
    for p in commands {
        let key = p.change.key();
        if let Some(&(id, base)) = previous.get(&key) {
            p.predecessor = Some(id);
            p.base = base;
        } else {
            p.base = p.change.base();
        }
        if p.base.is_none() {
            p.error = Some("SYNC_CONFLICT Older change needs review".into());
        }
        previous.insert(key, (p.id, p.base.and_then(|n| n.checked_add(1))));
    }
}

impl Journal {
    // The API's predecessor belongs to one event. A replacement starts at
    // version zero with a fresh event ID. Derive its local dependency from
    // durable queue order so it survives retries, reloads and older queues.
    fn timer_transitions(&self) -> TimerTransitions {
        let mut timers = TimerTransitions::default();
        let mut failed = HashSet::new();
        for op in &self.outbox {
            let e = op.change.event();
            let key = (e.baby_id, e.kind());
            if conflict(op) {
                failed.insert(e.id);
                if e.active_timer() {
                    timers.hold_for_review(e.id);
                }
            }
            if op.change.closes_timer() {
                let stop = timers.closing.entry(key).or_default();
                if failed.contains(&e.id) {
                    stop.get_or_insert(e.id);
                    timers.hold_for_review(e.id);
                } else if op.error.is_some() && matches!(op.change, Change::Delete(_)) {
                    // A refused discard restores the old timer. Keep Retry
                    // available, but never show two live timers meanwhile.
                    stop.get_or_insert(e.id);
                }
            } else if op.change.starts_timer()
                && let Some(stop) = timers.closing.get(&key)
            {
                timers.waiting.insert(e.id);
                if let Some(id) = *stop {
                    timers.hold_for_review(id);
                    timers.conflicts.insert(e.id, id);
                }
            }
        }
        timers
    }

    pub fn timer_conflict(&self, baby: Id, kind: Kind) -> bool {
        matches!(
            self.timer_transitions().closing.get(&(baby, kind)),
            Some(Some(_))
        )
    }

    /// Keep the last server timer even after resolving a conflict offline.
    /// The next successful read replaces it on every platform.
    pub fn snapshot(&self) -> Self {
        self.clone()
    }

    pub fn set_profile(&mut self, profile: Profile) {
        let allowed = |id: &Id| profile.my_babies.iter().any(|b| b.id == *id);
        for event in self
            .recent
            .values()
            .flatten()
            .chain(self.outbox.iter().map(|op| op.change.event()))
        {
            if !allowed(&event.baby_id) {
                self.paused.remove(&event.id);
                self.skipped_amounts.retain(|id| *id != event.id);
            }
        }
        self.recent.retain(|id, _| allowed(id));
        self.prefs.reminders.retain(|id, _| allowed(id));
        self.growth.retain(|id, _| allowed(id));
        #[cfg(any(target_os = "android", test))]
        self.local_starts.retain(|id, _| allowed(id));
        self.selected = self
            .selected
            .filter(allowed)
            .or_else(|| profile.my_babies.first().map(|b| b.id));
        self.profile = Some(profile);
    }

    pub fn queue(&mut self, change: Change, due: Instant) -> Id {
        #[cfg(any(target_os = "android", test))]
        if let Change::Create(timer) = &change
            && timer.running()
        {
            self.local_starts
                .entry(timer.baby_id)
                .or_default()
                .insert(timer.kind(), timer.id);
        }
        let event = change.event().id;
        let id = Pending::enqueue(&mut self.outbox, change, due);
        // A definitively refused edit did not advance the revision. Keep it
        // behind the delete for Undo, without skipping uncertain writes.
        if let Some(index) = self
            .outbox
            .iter()
            .position(|p| p.change.event().id == event)
            && matches!(self.outbox.last().unwrap().change, Change::Delete(_))
            && let Change::Edit { before, .. } = &self.outbox[index].change
            && self.outbox[index]
                .error
                .as_deref()
                .is_some_and(|e| !e.starts_with("SYNC_"))
        {
            // Discard targets the original server row, which may still be
            // running even though the refused edit shows it as finished.
            let original = before.clone();
            let mut delete = self.outbox.pop().unwrap();
            delete.change = Change::Delete(original);
            delete.base = self.outbox[index].base;
            delete.predecessor = self.outbox[index].predecessor;
            delete.unversioned = self.outbox[index].unversioned;
            self.outbox.insert(index, delete);
        }
        self.merge_correction(event);
        id
    }

    // Only a definitive refusal can be replaced by a correction. If a reply
    // was lost, the original idempotent create must still precede its edit.
    fn merge_correction(&mut self, event: Id) {
        let Some(index) = self
            .outbox
            .iter()
            .position(|p| p.change.event().id == event)
        else {
            return;
        };
        let failed = &self.outbox[index];
        if failed.error.is_none() || conflict(failed) {
            return;
        }
        let Some(last) = self
            .outbox
            .iter()
            .rev()
            .find(|p| p.change.event().id == event)
        else {
            return;
        };
        if last.id == failed.id || !matches!(last.change, Change::Edit { .. }) {
            return;
        }
        // A draft opened before a switch still has an empty end time.
        // Reapply field changes in order so editing notes preserves the stop.
        let mut rows = HashMap::new();
        for op in self.outbox[index..]
            .iter()
            .filter(|p| p.change.event().id == event)
        {
            op.change.apply(&mut rows);
        }
        let Some(after) = rows.remove(&event) else {
            return;
        };
        let mut corrected = last.clone();
        corrected.base = failed.base;
        corrected.predecessor = failed.predecessor;
        corrected.unversioned = failed.unversioned;
        corrected.change = match &failed.change {
            Change::Create(_) => Change::Create(after),
            Change::Edit { before, .. } | Change::Delete(before) => Change::Edit {
                before: before.clone(),
                after,
            },
        };
        // Keep the corrected stop ahead of any replacement timer.
        self.outbox.retain(|p| p.change.event().id != event);
        self.outbox.insert(index, corrected);
    }

    pub fn reject(&mut self, id: Id, message: &str) {
        let Some(pending) = self.outbox.iter_mut().find(|p| p.id == id) else {
            return;
        };
        pending.error = Some(message.to_owned());
        let event = pending.change.event().id;
        if matches!(pending.change, Change::Delete(_)) {
            self.outbox
                .retain(|p| p.id == id || p.change.event().id != event);
        } else {
            self.merge_correction(event);
        }
    }

    pub fn active_child(&self, change: &Change) -> bool {
        self.profile
            .as_ref()
            .is_some_and(|p| p.my_babies.iter().any(|b| b.id == change.event().baby_id))
    }

    pub fn replayable(&self) -> impl Iterator<Item = &Pending> {
        let waiting = self.timer_transitions().waiting;
        Pending::replayable(&self.outbox).filter(move |p| {
            !waiting.contains(&p.change.event().id) && self.active_child(&p.change)
        })
    }

    pub fn ready(&self, now: Instant) -> Option<&Pending> {
        self.replayable().find(|p| p.due <= now)
    }

    pub fn replace_recent(&mut self, baby: Id, rows: Vec<Event>) {
        let outstanding = |id| self.outbox.iter().any(|p| p.change.event().id == id);
        self.withdrawn
            .retain(|id| outstanding(*id) && !rows.iter().any(|e| e.id == *id));
        if !self.outbox.is_empty()
            && let Some(previous) = self.recent.get(&baby)
        {
            for timer in previous.iter().filter(|e| e.active_timer()) {
                if outstanding(timer.id) && !rows.iter().any(|e| e.id == timer.id) {
                    self.withdrawn.insert(timer.id);
                }
            }
        }
        self.recent.insert(baby, rows);
    }

    pub fn withdrawn(&self, event: Id) -> bool {
        self.withdrawn.contains(&event)
    }

    pub fn acknowledge_superseded(&mut self, id: Id) -> Option<Id> {
        let pending = Pending::acknowledge(&mut self.outbox, id)?;
        let event = pending.change.event();
        if self.pending(event.id).is_none() {
            self.withdrawn.remove(&event.id);
        }
        self.active_child(&pending.change).then_some(event.baby_id)
    }

    pub fn visible(&self, baby: Id, snapshot: &[Event]) -> Vec<Event> {
        if self
            .profile
            .as_ref()
            .is_some_and(|profile| !profile.my_babies.iter().any(|b| b.id == baby))
        {
            return vec![];
        }
        let mut by_id: HashMap<_, _> = snapshot
            .iter()
            .filter(|e| e.baby_id == baby)
            .map(|e| (e.id, e.clone()))
            .collect();
        let conflicts = self.timer_transitions().conflicts;
        let mut hidden = self.withdrawn.clone();
        for pending in &self.outbox {
            let e = pending.change.event();
            if e.baby_id != baby || conflicts.contains_key(&e.id) || hidden.contains(&e.id) {
                continue;
            }
            // A notification may beat a write receipt. Do not draw an extra
            // optimistic start beside the winning timer, or reapply a pause
            // on top of a newer finish. Leave the commands intact for replay.
            if pending.change.starts_timer()
                && by_id.values().any(|row| {
                    row.version.is_some()
                        && row.id != e.id
                        && row.kind() == e.kind()
                        && row.active_timer()
                })
            {
                hidden.insert(e.id);
                continue;
            }
            if let Change::Edit { before, .. } = &pending.change
                && before.active_timer()
                && before.version.is_some()
                && by_id
                    .get(&e.id)
                    .is_some_and(|row| row.version > pending.base)
            {
                continue;
            }
            if matches!(pending.change, Change::Delete(_)) && pending.error.is_none() {
                hidden.insert(e.id);
            }
            if matches!(pending.change, Change::Delete(_)) && pending.error.is_some() {
                by_id.entry(e.id).or_insert_with(|| e.clone());
            } else {
                pending.change.apply(&mut by_id);
            }
        }
        let mut events: Vec<_> = by_id.into_values().collect();
        sort_events(&mut events);
        // Android releases before shared pauses kept only the latest segment's
        // ID locally. Never infer a pause for an older interval or a conflict.
        if !self.paused.is_empty() {
            let mut seen = HashSet::new();
            for e in &mut events {
                if seen.insert(e.kind())
                    && self.paused.contains(&e.id)
                    && !self.blocked(e.id)
                    && !e.details.instant()
                    && !e.running()
                {
                    e.paused = true;
                }
            }
        }
        events
    }

    pub fn blocked(&self, id: Id) -> bool {
        self.pending(id)
            .is_some_and(|p| conflict(p) || self.timer_transitions().conflicts.contains_key(&id))
    }

    pub fn may_be_only_copy(&self, event: Id) -> bool {
        self.outbox
            .iter()
            .find(|p| p.change.event().id == event)
            .is_some_and(|p| matches!(p.change, Change::Create(_)))
    }

    pub fn conflict_entries(&self, operation: Id) -> Vec<&Event> {
        let Some(root) = self
            .outbox
            .iter()
            .find(|p| p.id == operation && p.error.is_some())
        else {
            return vec![];
        };
        let failed = root.change.event().id;
        let conflicts = self.timer_transitions().conflicts;
        // Show the latest local details in the order the segments began.
        let mut entries: HashMap<_, _> = self
            .outbox
            .iter()
            .map(|p| p.change.event())
            .filter(|e| e.id == failed || conflicts.get(&e.id) == Some(&failed))
            .map(|e| (e.id, e))
            .collect();
        self.outbox
            .iter()
            .filter_map(|p| entries.remove(&p.change.event().id))
            .collect()
    }

    pub fn discard_conflict(&mut self, operation: Id) -> bool {
        let ids: HashSet<_> = self
            .conflict_entries(operation)
            .iter()
            .map(|e| e.id)
            .collect();
        if ids.is_empty() {
            return false;
        }
        self.outbox.retain(|p| !ids.contains(&p.change.event().id));
        self.withdrawn.retain(|id| !ids.contains(id));
        self.paused.retain(|id| !ids.contains(id));
        self.skipped_amounts.retain(|id| !ids.contains(id));
        true
    }

    pub fn corrected(&self, raw: Instant) -> Instant {
        chrono::TimeDelta::try_milliseconds(self.clock_offset_ms)
            .and_then(|d| raw.checked_add_signed(d))
            .unwrap_or(raw)
    }

    pub fn pending(&self, event: Id) -> Option<&Pending> {
        self.outbox.iter().find(|p| p.change.event().id == event)
    }

    pub fn undo_delete(&mut self, pending_id: Id, now: Instant) -> bool {
        let Some(index) = self.outbox.iter().position(|p| {
            p.id == pending_id
                && p.attempts == 0
                && p.due > now
                && matches!(p.change, Change::Delete(_))
        }) else {
            return false;
        };
        // A stale Undo must not restore a running timer underneath a new one.
        let old = self.outbox[index].change.event();
        if old.active_timer() {
            for op in &self.outbox[index + 1..] {
                let e = op.change.event();
                if e.id == old.id && op.change.closes_timer() {
                    break;
                }
                if op.change.starts_timer() && e.baby_id == old.baby_id && e.kind() == old.kind() {
                    return false;
                }
            }
        }
        self.outbox.remove(index);
        true
    }

    pub fn retry(&mut self, event: Option<Id>) {
        for pending in &mut self.outbox {
            if event.is_none_or(|id| pending.change.event().id == id) && !conflict(pending) {
                pending.error = None;
            }
        }
    }

    // The server keeps no receipt for an unversioned change. Edits queued
    // behind it start a new chain at the revision it returned.
    fn continue_from(&mut self, event: Id, version: Option<u32>) {
        let mut previous = (None, version);
        for p in &mut self.outbox {
            if p.change.event().id == event && !p.unversioned {
                (p.predecessor, p.base) = previous;
                previous = (Some(p.id), p.base.and_then(|n| n.checked_add(1)));
            }
        }
    }

    pub fn acknowledge(&mut self, pending_id: Id, saved: Option<Event>) -> Option<(Id, Id)> {
        let op = Pending::replayable(&self.outbox).find(|p| p.id == pending_id)?;
        let e = op.change.event();
        let id = e.id;
        // An unversioned edit may not have known which child the entry is for.
        let baby = match &saved {
            Some(row) if op.unversioned => row.baby_id,
            _ => e.baby_id,
        };
        if self.timer_transitions().waiting.contains(&id)
            || saved.is_none() != matches!(op.change, Change::Delete(_))
            || saved
                .as_ref()
                .is_some_and(|row| row.id != id || row.baby_id != baby)
        {
            return None;
        }
        // A delayed receipt may have been superseded in another period.
        // Publish the newer row and persist the conflict in the same save.
        if op.change.closes_timer()
            && saved
                .as_ref()
                .is_some_and(|row| row.running() || row.paused && !e.paused)
        {
            self.reject(pending_id, "SYNC_CONFLICT Timer is still running");
        } else {
            let pending = Pending::acknowledge(&mut self.outbox, pending_id)?;
            if matches!(pending.change, Change::Delete(_)) {
                self.outbox.retain(|p| p.change.event().id != id);
            } else if pending.unversioned {
                self.continue_from(id, saved.as_ref().and_then(|row| row.version));
            }
        }
        if let Some(recent) = self.recent.get_mut(&baby) {
            update_snapshot(recent, id, saved);
            let mut position = 0;
            recent.retain(|event| {
                position += 1;
                position <= RECENT_LIMIT || event.active_timer()
            });
        }
        Some((id, baby))
    }
}

fn sort_events(events: &mut [Event]) {
    events.sort_unstable_by_key(|e| std::cmp::Reverse((e.started_at, e.id)));
}

pub fn update_snapshot(events: &mut Vec<Event>, id: Id, saved: Option<Event>) {
    if let Some(new) = &saved
        && events.iter().any(|e| e.id == id && e.version > new.version)
    {
        return;
    }
    events.retain(|e| e.id != id);
    if let Some(event) = saved {
        events.push(event);
        sort_events(events);
    }
}
