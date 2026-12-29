//! The server snapshot and unacknowledged changes have separate lifetimes. A poll
//! replaces only the snapshot. Replaying the journal on top keeps the UI optimistic.
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::{Event, Id, Instant, Measurement, Preferences, Profile};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Change {
    Create(Event),
    Edit { before: Event, after: Event },
    Delete(Event),
}

impl Change {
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
    pub outbox: Vec<Pending>,
    pub prefs: Preferences,
    #[serde(skip_serializing_if = "HashSet::is_empty")]
    pub paused: HashSet<Id>,
    pub skipped_amounts: Vec<Id>,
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
    /// Native actions and offline restarts need acknowledged timers.
    pub fn snapshot(&self) -> Self {
        self.snapshot_for_controls(!cfg!(target_arch = "wasm32"))
    }

    pub fn snapshot_for_controls(&self, retain_timers: bool) -> Self {
        // Android notification actions need the last known timer even if
        // the first refresh fails. The next successful read replaces it.
        if retain_timers {
            return self.clone();
        }
        let mut cached = self.clone();
        for events in cached.recent.values_mut() {
            events.retain(|event| !event.running());
        }
        cached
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
        self.growth.retain(|id, _| allowed(id));
        self.selected = self
            .selected
            .filter(allowed)
            .or_else(|| profile.my_babies.first().map(|b| b.id));
        self.profile = Some(profile);
    }

    pub fn queue(&mut self, change: Change, due: Instant) -> Id {
        let event = change.event().id;
        let id = Pending::enqueue(&mut self.outbox, change, due);
        // A definitively refused edit did not advance the revision. Keep it
        // behind the delete for Undo, without skipping uncertain writes.
        if let Some(index) = self
            .outbox
            .iter()
            .position(|p| p.change.event().id == event)
            && matches!(self.outbox.last().unwrap().change, Change::Delete(_))
            && matches!(self.outbox[index].change, Change::Edit { .. })
            && self.outbox[index]
                .error
                .as_deref()
                .is_some_and(|e| !e.starts_with("SYNC_"))
        {
            let mut delete = self.outbox.pop().unwrap();
            delete.base = self.outbox[index].base;
            delete.predecessor = self.outbox[index].predecessor;
            self.outbox.insert(index, delete);
        }
        self.merge_correction(event);
        id
    }

    // Only a definitive refusal can be replaced by a correction. If a reply
    // was lost, the original idempotent create must still precede its edit.
    fn merge_correction(&mut self, event: Id) {
        let Some(failed) = self.pending(event).filter(|p| p.error.is_some()) else {
            return;
        };
        let Some(last) = self
            .outbox
            .iter()
            .rev()
            .find(|p| p.change.event().id == event)
        else {
            return;
        };
        let Change::Edit { after, .. } = &last.change else {
            return;
        };
        if last.id == failed.id {
            return;
        }
        if failed
            .error
            .as_deref()
            .is_some_and(|e| e.starts_with("SYNC_"))
        {
            return;
        }
        let mut corrected = last.clone();
        corrected.base = failed.base;
        corrected.predecessor = failed.predecessor;
        corrected.change = match &failed.change {
            Change::Create(_) => Change::Create(after.clone()),
            Change::Edit { before, .. } | Change::Delete(before) => Change::Edit {
                before: before.clone(),
                after: after.clone(),
            },
        };
        self.outbox.retain(|p| p.change.event().id != event);
        self.outbox.push(corrected);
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

    pub fn ready(&self, now: Instant) -> Option<&Pending> {
        Pending::ready(&self.outbox, now, |change| self.active_child(change))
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
        let mut deleted = HashSet::new();
        for pending in &self.outbox {
            let e = pending.change.event();
            if deleted.contains(&e.id) {
                continue;
            }
            if matches!(pending.change, Change::Delete(_)) && pending.error.is_none() {
                deleted.insert(e.id);
            }
            if e.baby_id != baby {
                continue;
            }
            if matches!(pending.change, Change::Delete(_)) && pending.error.is_some() {
                by_id.entry(e.id).or_insert_with(|| e.clone());
            } else {
                pending.change.apply(&mut by_id);
            }
        }
        let mut events: Vec<_> = by_id.into_values().collect();
        sort_events(&mut events);
        events
    }

    pub fn blocked(&self, id: Id) -> bool {
        self.pending(id)
            .and_then(|p| p.error.as_deref())
            .is_some_and(|e| e.starts_with("SYNC_"))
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
        let count = self.outbox.len();
        self.outbox.retain(|p| {
            !(p.id == pending_id
                && p.attempts == 0
                && p.due > now
                && matches!(p.change, Change::Delete(_)))
        });
        count != self.outbox.len()
    }

    pub fn retry(&mut self, event: Option<Id>) {
        for pending in &mut self.outbox {
            if event.is_none_or(|id| pending.change.event().id == id)
                && !pending
                    .error
                    .as_deref()
                    .is_some_and(|e| e.starts_with("SYNC_"))
            {
                pending.error = None;
            }
        }
    }

    pub fn acknowledge(&mut self, pending_id: Id, saved: Option<Event>) -> Option<(Id, Id)> {
        let pending = Pending::acknowledge(&mut self.outbox, pending_id)?;
        let e = pending.change.event();
        if matches!(pending.change, Change::Delete(_)) {
            self.outbox.retain(|p| p.change.event().id != e.id);
        }
        if let Some(recent) = self.recent.get_mut(&e.baby_id) {
            update_snapshot(recent, e.id, saved);
            recent.truncate(100);
        }
        Some((e.id, e.baby_id))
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
