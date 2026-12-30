use chrono::TimeDelta;

use super::{Page, State, Undo};
use crate::{
    api::Request,
    forms::{Edge, Entry, When},
    journal::Change,
    model::{Details, Event, Feed, Id, Kind, Preferences, Side, duration},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimerAction {
    Pause,
    Resume,
    Switch,
    Finish,
}

fn toggle(kinds: &mut Vec<Kind>, kind: Kind, order: &[Kind]) {
    if kinds.contains(&kind) {
        kinds.retain(|k| *k != kind);
    } else {
        kinds.push(kind);
        kinds.sort_by_key(|kind| order.iter().position(|k| k == kind));
    }
}

impl State {
    pub fn preferences(&mut self, change: impl FnOnce(&mut Preferences)) {
        change(&mut self.journal.prefs);
        self.persist();
    }

    pub fn toggle_action(&mut self, kind: Kind) {
        self.error = None;
        self.preferences(|p| toggle(&mut p.actions, kind, &Kind::ALL));
    }

    pub fn toggle_timer(&mut self, kind: Kind) {
        self.error = None;
        self.preferences(|p| toggle(&mut p.timers, kind, &Kind::TIMED));
    }

    pub fn baby_form(&mut self, id: Option<Id>) {
        if id.is_none() && self.baby().is_none() {
            self.fields.start_setup(self.today());
            self.open(Page::Setup);
            return;
        }
        let baby = self
            .journal
            .profile
            .as_ref()
            .and_then(|p| p.my_babies.iter().find(|b| Some(b.id) == id));
        self.fields
            .load_baby(baby, self.today(), self.journal.prefs.imperial);
        self.open(Page::Baby(id));
    }

    pub fn measurement_unit(&mut self, imperial: bool) {
        if self.journal.prefs.imperial == imperial {
            return;
        }
        if matches!(self.page, Page::Baby(_) | Page::Measurement(_))
            && let Err(error) = self.fields.convert_units(imperial)
        {
            self.warn(error);
            return;
        }
        self.preferences(|p| p.imperial = imperial);
    }

    pub fn save_baby(&mut self, id: Option<Id>) {
        let partner = self.fields.get("partner");
        if !partner.is_empty() && !super::valid_email(partner) {
            self.warn("Check your partner’s email address.");
            return;
        }
        match self
            .fields
            .baby(id, self.today(), self.journal.prefs.imperial)
        {
            Ok(fields) => self.submit(Request::SaveBaby { id, fields }),
            Err(message) => self.warn(message),
        }
    }

    pub fn measure(&mut self, id: Option<Id>) {
        let item = self
            .measurements()
            .iter()
            .find(|m| Some(m.id) == id)
            .cloned();
        self.fields
            .load_measurement(item.as_ref(), self.today(), self.journal.prefs.imperial);
        self.open(Page::Measurement(id));
    }

    pub fn save_measurement(&mut self, id: Option<Id>) {
        let Some(baby) = self.journal.selected else {
            return;
        };
        match self
            .fields
            .measurement(id, baby, self.today(), self.journal.prefs.imperial)
        {
            Ok(fields) => self.submit(Request::SaveMeasurement { id, fields }),
            Err(message) => self.warn(message),
        }
    }

    pub fn suggested(&self, kind: Kind, events: &[Event]) -> Details {
        if kind == Kind::Pump {
            return Details::Pump {
                side: self.side,
                amount_ml: None,
                notes: None,
            };
        }
        self.variants
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| Details::inferred(kind, events))
    }

    pub fn cancel_station_note(&mut self) {
        self.station_note = false;
        self.fields.set("station-note", "");
    }

    pub fn save_station_note(&mut self) {
        let Some(text) = self.fields.optional("station-note") else {
            return;
        };
        let Some(baby_id) = self.journal.selected else {
            return;
        };
        if self.station_note
            && self.page == Page::Station
            && self.log(Event {
                paused: false,
                version: None,
                logged_by_id: None,
                created_at: None,
                id: Id::new_v4(),
                baby_id,
                started_at: self.now,
                ended_at: Some(self.now),
                details: Details::Note { text },
            })
        {
            self.cancel_station_note();
        }
    }

    pub fn quick(&mut self, kind: Kind) {
        if kind == Kind::Note && self.page == Page::Station {
            self.station_note = true;
            self.field("station-note").focused = true;
            return;
        }
        if kind == Kind::Note {
            self.new_entry(kind, true);
            return;
        }
        let Some(baby_id) = self.journal.selected else {
            return;
        };
        let details = self.suggested(kind, &self.events());
        let event = Event {
            paused: false,
            version: None,
            logged_by_id: None,
            created_at: None,
            id: Id::new_v4(),
            baby_id,
            started_at: self.now,
            ended_at: details.instant().then_some(self.now),
            details,
        };
        self.log(event);
    }

    pub(super) fn log(&mut self, mut event: Event) -> bool {
        if !self.ready() || Some(event.baby_id) != self.journal.selected {
            self.warn("Wait for your baby’s recent logs to load.");
            return false;
        }
        let kind = event.kind();
        let id = event.id;
        if event.running() && self.journal.timer_conflict(event.baby_id, kind) {
            self.warn("Resolve the previous timer’s sync conflict before starting another.");
            return false;
        }
        if event.running()
            && self
                .events()
                .iter()
                .any(|e| e.kind() == kind && e.active_timer())
        {
            self.warn("Finish the current timer first.");
            return false;
        }
        self.variants.remove(&kind);
        let action = if event.running() { "started" } else { "logged" };
        event.logged_by_id = self.journal.profile.as_ref().map(|profile| profile.me.id);
        event.created_at = Some(self.now);
        self.journal.queue(Change::Create(event), self.now);
        self.persist();
        self.toast(format!("{} {action}", kind.label()), Some(Undo::Logged(id)));
        true
    }

    pub fn new_entry(&mut self, kind: Kind, quick: bool) {
        let details = if quick {
            self.suggested(kind, &self.events())
        } else {
            Details::inferred(kind, &[])
        };
        self.entry = Entry::new(details, quick);
        self.entry
            .load(&mut self.fields, &self.journal.prefs, self.now);
        self.open(Page::Entry);
    }

    pub fn add_entry(&mut self) {
        self.new_entry(Kind::Feed, false);
    }

    pub fn change_kind(&mut self, kind: Kind) {
        if self.entry.original.is_some() || self.entry.details.kind() == kind {
            return;
        }
        self.entry.details = Details::inferred(kind, &[]);
        if kind == Kind::Pump {
            self.set_side(Side::Left);
        }
        self.entry.running = false;
        self.entry.amount_picker = false;
        self.fields.set("notes", "");
        self.fields.set("food", "");
        self.fields.set("amount", "");
        self.error = None;
    }

    pub fn delete_current(&mut self) {
        let now = if self.engine.is_some() {
            self.journal.corrected(chrono::Utc::now())
        } else {
            self.now
        };
        if self.delete_until.is_none_or(|until| until <= now) {
            self.delete_until = Some(now + TimeDelta::seconds(4));
            return;
        }
        self.delete_until = None;
        match self.page {
            Page::Entry => {
                let Some(original) = self.entry.original.clone() else {
                    return;
                };
                if self.blocked(original.id) {
                    return;
                }
                self.back();
                self.discard_original(original);
            }
            Page::Measurement(Some(id)) => self.submit(Request::DeleteMeasurement(id)),
            _ => {}
        }
    }

    pub(super) fn blocked(&mut self, id: Id) -> bool {
        if self.journal.blocked(id) {
            self.warn("Resolve this entry’s sync conflict before changing it.");
            return true;
        }
        false
    }

    pub fn edit(&mut self, id: Id) {
        if self.blocked(id) {
            return;
        }
        let Some(event) = self.event(id) else { return };
        self.entry = Entry::existing(event);
        self.entry
            .load(&mut self.fields, &self.journal.prefs, self.now);
        self.open(Page::Entry);
    }

    pub fn set_feed(&mut self, feed: Feed) {
        if let Details::Feed { feed: choice, .. } = &mut self.entry.details {
            *choice = feed;
            if !self.entry.details.takes_amount() {
                self.fields.set("amount", "");
                self.entry.amount_picker = false;
            }
            if self.entry.quick {
                self.entry.running = !self.entry.details.instant();
            }
        }
    }

    pub fn set_side(&mut self, value: Side) {
        match &mut self.entry.details {
            Details::Feed {
                feed: Feed::Breast { side },
                ..
            } => *side = Some(value),
            Details::Pump { side, .. } => *side = value,
            _ => {}
        }
    }

    pub fn choose_variant(&mut self, mut details: Details) {
        self.entry.running = !details.instant();
        self.entry.details = details.clone();
        self.entry.amount_picker = false;
        self.error = None;
        details.set_amount(None);
        details.set_notes("");
        if let Details::Pump { side, .. } = details {
            self.side = side;
        }
        self.variants.insert(details.kind(), details);
    }

    pub fn set_when(&mut self, edge: Edge, when: When) {
        match edge {
            Edge::Start => self.entry.start = when,
            Edge::End => self.entry.end = when,
        }
        self.error = None;
    }

    pub fn save_entry(&mut self) {
        let Some(baby) = self.journal.selected else {
            return;
        };
        let event = match self
            .entry
            .build(baby, &self.fields, &self.journal.prefs, self.now)
        {
            Ok(event) => event,
            Err(message) => {
                self.warn(message);
                return;
            }
        };
        if let Some(id) = self.entry.original.as_ref().map(|e| e.id)
            && self.blocked(id)
        {
            return;
        }
        if let Some(before) = self.entry.original.as_ref() {
            if before.baby_id != baby || self.event(before.id).is_none() {
                self.warn("This entry is no longer available.");
                return;
            }
            if before != &event {
                self.journal.queue(
                    Change::Edit {
                        before: before.clone(),
                        after: event,
                    },
                    self.now,
                );
                self.persist();
                self.toast("Entry updated", None);
            }
        } else if !self.log(event) {
            return;
        }
        self.back();
    }

    pub fn stop(&mut self, id: Id) {
        if self.blocked(id) {
            return;
        }
        let Some(before) = self.event(id).filter(Event::active_timer) else {
            return;
        };
        let ask = self.queue_stop(before);
        self.persist();
        if ask {
            self.toast = None;
        } else {
            self.confirm_timer(id);
        }
    }

    pub(super) fn queue_stop(&mut self, before: Event) -> bool {
        let id = before.id;
        let ask = self.close_interval(before, false);
        if ask {
            self.finished = Some((id, self.now));
        }
        ask
    }

    fn close_interval(&mut self, before: Event, pause: bool) -> bool {
        let mut after = before.clone();
        // A timer can be stopped before the next clock tick. Equal timestamps
        // denote a direct, already-finished log and would suppress its prompt.
        let stopped = if self.engine.is_some() {
            self.journal.corrected(chrono::Utc::now())
        } else {
            self.now
        };
        self.now = stopped.max(self.now);
        if before.running() {
            if self.now == after.started_at {
                self.now += TimeDelta::milliseconds(1);
            }
            after.ended_at = Some(self.now.max(after.started_at));
        }
        after.paused = pause;
        let ask = after.details.takes_amount() && after.details.amount().is_none();
        // A local-only pause from an older Android build is already finished
        // on the server. It has no shared pause to clear.
        if !self.journal.paused.remove(&before.id) || before.running() {
            self.journal.queue(Change::Edit { before, after }, self.now);
        }
        ask
    }

    pub fn timer_action(&mut self, id: Id, action: TimerAction) -> bool {
        let Some(event) = self.events().into_iter().find(|e| e.id == id) else {
            return false;
        };
        if self.blocked(id) || !event.active_timer() {
            return false;
        }
        if action == TimerAction::Finish {
            self.stop(id);
            return true;
        }
        if !self.ready() {
            return false;
        }
        self.change_timer(event, action)
    }

    pub(super) fn change_timer(&mut self, event: Event, action: TimerAction) -> bool {
        use TimerAction::*;
        if !event.active_timer()
            || self.journal.blocked(event.id)
            || (action == Resume && !event.paused)
            || (matches!(action, Pause | Switch) && !event.running())
            || (matches!(action, Switch | Resume)
                && self.journal.timer_conflict(event.baby_id, event.kind()))
        {
            return false;
        }
        let baby_id = event.baby_id;
        let mut details = event.details.clone();
        if action == Switch {
            let opposite = |side| {
                if side == Side::Left {
                    Side::Right
                } else {
                    Side::Left
                }
            };
            match &mut details {
                Details::Feed {
                    feed: Feed::Breast { side },
                    ..
                } => {
                    *side = Some(opposite(side.unwrap_or(Side::Both)));
                }
                Details::Pump { side, .. } => *side = opposite(*side),
                _ => return false,
            }
        }
        self.close_interval(event, action == Pause);
        if matches!(action, Switch | Resume) {
            details.set_notes("");
            details.set_amount(None);
            self.journal.queue(
                Change::Create(Event {
                    paused: false,
                    version: None,
                    logged_by_id: self.journal.profile.as_ref().map(|profile| profile.me.id),
                    created_at: Some(self.now),
                    id: Id::new_v4(),
                    baby_id,
                    started_at: self.now,
                    ended_at: None,
                    details,
                }),
                self.now,
            );
        }
        self.persist();
        true
    }

    pub(super) fn confirm_timer(&mut self, id: Id) {
        let Some(event) = self.event(id) else { return };
        let Some(end) = event.ended_at else { return };
        let span = duration(end - event.started_at);
        let mut message = format!("{} finished · {span}", event.kind().label());
        if let Some(ml) = event.details.amount() {
            message.push_str(" · ");
            message.push_str(&self.journal.prefs.volume(ml));
        }
        self.toast(message, None);
    }

    pub fn discard(&mut self, id: Id) {
        if self.blocked(id) {
            return;
        }
        let Some(event) = self.event(id) else { return };
        self.discard_original(event);
    }

    fn discard_original(&mut self, event: Event) {
        let pending = self
            .journal
            .queue(Change::Delete(event), self.now + TimeDelta::seconds(5));
        self.persist();
        self.toast("Entry discarded", Some(Undo::Removed(pending)));
    }

    pub fn undo(&mut self) {
        let Some(undo) = self
            .toast
            .take()
            .filter(|t| t.until > self.now)
            .and_then(|t| t.undo)
        else {
            return;
        };
        match undo {
            Undo::Removed(pending) => {
                self.journal.undo_delete(pending, self.now);
            }
            Undo::Logged(id) => {
                if self.blocked(id) {
                    return;
                }
                if let Some(event) = self.event(id) {
                    self.journal.queue(Change::Delete(event), self.now);
                }
            }
        }
        self.persist();
    }
}
