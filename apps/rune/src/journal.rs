//! The server snapshot and unacknowledged changes have separate lifetimes. A poll
//! replaces only the snapshot. Replaying the journal on top keeps the UI optimistic.
use std::collections::HashMap;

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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pending {
    pub id: Id,
    pub change: Change,
    pub due: Instant,
    pub error: Option<String>,
}

impl rune::offline::Operation for Pending {
    type Key = Id;
    type Entity = Id;

    fn key(&self) -> Id {
        self.id
    }
    fn entity(&self) -> Id {
        self.change.event().id
    }
    fn supersedes(&self) -> bool {
        matches!(self.change, Change::Delete(_))
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Journal {
    pub profile: Option<Profile>,
    pub selected: Option<Id>,
    pub recent: HashMap<Id, Vec<Event>>,
    pub growth: HashMap<Id, Vec<Measurement>>,
    pub outbox: Vec<Pending>,
    pub prefs: Preferences,
    pub skipped_amounts: Vec<Id>,
}

impl Journal {
    /// A partner may have stopped a server timer while this device was
    /// asleep. Only the outbox can restore unconfirmed local timers.
    pub fn snapshot(&self) -> Self {
        let mut cached = self.clone();
        for events in cached.recent.values_mut() {
            events.retain(|event| !event.running());
        }
        cached
    }

    pub fn set_profile(&mut self, profile: Profile) {
        let allowed = |id: &Id| profile.my_babies.iter().any(|b| b.id == *id);
        self.recent.retain(|id, _| allowed(id));
        self.growth.retain(|id, _| allowed(id));
        self.selected = self
            .selected
            .filter(allowed)
            .or_else(|| profile.my_babies.first().map(|b| b.id));
        self.profile = Some(profile);
    }

    pub fn queue(&mut self, change: Change, due: Instant) -> Id {
        let id = Id::new_v4();
        let event = change.event().id;
        rune::offline::enqueue(
            &mut self.outbox,
            Pending {
                id,
                change,
                due,
                error: None,
            },
        );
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
        let mut corrected = last.clone();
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

    pub fn ready(&self, now: Instant) -> Option<&Pending> {
        rune::offline::ready(&self.outbox, |p| {
            // Only Undo needs a future deadline. A clock rollback must not
            // strand writes dated by the device before the correction.
            let due = !matches!(p.change, Change::Delete(_))
                || p.due <= now
                || p.due - now > chrono::TimeDelta::seconds(5);
            due && p.error.is_none()
                && self.profile.as_ref().is_some_and(|profile| {
                    profile
                        .my_babies
                        .iter()
                        .any(|b| b.id == p.change.event().baby_id)
                })
        })
    }

    pub fn visible(&self, baby: Id, snapshot: &[Event]) -> Vec<Event> {
        let mut by_id: HashMap<_, _> = snapshot
            .iter()
            .filter(|e| e.baby_id == baby)
            .map(|e| (e.id, e.clone()))
            .collect();
        for pending in &self.outbox {
            let e = pending.change.event();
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

    pub fn pending(&self, event: Id) -> Option<&Pending> {
        self.outbox.iter().find(|p| p.change.event().id == event)
    }

    pub fn undo_delete(&mut self, pending_id: Id, now: Instant) -> bool {
        let count = self.outbox.len();
        self.outbox.retain(|p| {
            !(p.id == pending_id
                && p.due > now
                && p.due - now <= chrono::TimeDelta::seconds(5)
                && matches!(p.change, Change::Delete(_)))
        });
        count != self.outbox.len()
    }

    pub fn retry(&mut self, event: Option<Id>) {
        for pending in &mut self.outbox {
            if event.is_none_or(|id| pending.change.event().id == id) {
                pending.error = None;
            }
        }
    }

    pub fn acknowledge(&mut self, pending_id: Id, saved: Option<Event>) -> Option<(Id, Id)> {
        let index = self.outbox.iter().position(|p| p.id == pending_id)?;
        let pending = self.outbox.remove(index);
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
    events.retain(|e| e.id != id);
    if let Some(event) = saved {
        events.push(event);
        sort_events(events);
    }
}
