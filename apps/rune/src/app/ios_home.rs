use std::hash::{DefaultHasher, Hash, Hasher};

use chrono::{Days, TimeDelta};
use serde_json::{Value, json};

use super::{Action, StatView};
use crate::{
    app::{Page, State, shortcuts::bridge::verified_scope},
    model::{Event, Id, Instant, Kind, local_day, midnight},
    ui::RADII,
};

// WidgetKit recommends at least five minutes between timeline entries. Don't
// extend the life of cached care data just because a screen or preference changed.
const STEP: TimeDelta = TimeDelta::minutes(5);
const LIFETIME: TimeDelta = TimeDelta::minutes(30);

impl State {
    #[cfg(all(target_os = "ios", not(test)))]
    pub(in crate::app) fn home_read(&self) -> Option<Instant> {
        self.home_seen
            .as_ref()
            .filter(|_| self.home_profile_verified)
            .map(|(_, seen)| *seen)
    }

    pub(in crate::app) fn observe_home(&mut self, baby: Id) {
        let Some(scope) = self.control_scope(baby) else {
            return;
        };
        if self.journal.selected != Some(baby)
            || self.home_seen.as_ref().is_some_and(|(previous, seen)| {
                *previous == scope
                    && self.now >= *seen
                    && self.now - *seen < STEP
                    && local_day(*seen) == self.today()
            })
        {
            return;
        }
        self.home_seen = Some((scope, self.now));
    }

    fn home_scope(&self, seen: Instant) -> Option<String> {
        if !self.ready()
            || self.page == Page::Loading
            || self.recovering()
            || self.now < seen
            || self.now - seen >= LIFETIME
            || local_day(seen) != self.today()
        {
            return None;
        }
        verified_scope(self)
    }

    // Rebuild the displayed action from current Rune state. No URL, credential,
    // journal entry or editable care payload needs to cross the App Group.
    fn home_command(
        &self,
        scope: &str,
        seen: Instant,
        action: &Action,
        events: &[Event],
    ) -> Option<String> {
        let profile = self.journal.profile.as_ref()?;
        let kind = action.kind;
        let mut hash = DefaultHasher::new();
        profile.my_household.as_ref()?.id.hash(&mut hash);
        self.baby()?.name.hash(&mut hash);
        self.today().hash(&mut hash);
        if let Some(latest) = events.iter().find(|e| e.kind() == kind) {
            (latest.id, latest.started_at, latest.effective_end()).hash(&mut hash);
        }
        if let Some(timer) = &action.timer {
            if self.journal.blocked(timer.id) {
                return None;
            }
            (&timer.finish, timer.started).hash(&mut hash);
        } else {
            if !action.instant && self.journal.timer_conflict(self.journal.selected?, kind) {
                return None;
            }
            action.start.as_ref()?.hash(&mut hash);
        }
        Some(format!(
            "{scope}/home/{}/{}/{:x}",
            kind.key(),
            seen.timestamp_millis(),
            hash.finish()
        ))
    }

    pub(in crate::app) fn ios_home(&self) -> Option<Value> {
        let (previous, seen) = self.home_seen.as_ref()?;
        let seen = *seen;
        let scope = self.home_scope(seen)?;
        if self.saving
            || !self.home_profile_verified
            || previous != &scope
            || self.timer_gaps.contains_key(&self.journal.selected?)
        {
            return None;
        }
        let events = self.events();
        let facts = self.home_widgets(&events)?;
        let device_time = |time: Instant| time.timestamp_millis() - facts.clock_offset_ms;
        let expires = (seen + LIFETIME).min(midnight(facts.day + Days::new(1)));
        let actions: Vec<_> = facts
            .actions
            .iter()
            .map(|action| {
                let timer = action.timer.as_ref();
                json!({
                    "kind": action.kind,
                    "name": action.name,
                    "variant": action.variant,
                    "instant": action.instant,
                    "running": action.running,
                    "start": timer.map(|t| device_time(t.started)),
                    "paused": timer.and_then(|t| t.elapsed_seconds),
                    "command": self.home_command(&scope, seen, action, &events)
                })
            })
            .collect();
        let mut frames = Vec::new();
        let mut at = seen;
        while at < expires {
            let stats: Vec<StatView> = facts
                .stats
                .iter()
                .enumerate()
                .map(|(i, stat)| stat.view(i, facts.day, true, at, at))
                .collect();
            frames.push(json!({"at": device_time(at), "stats": stats}));
            at += STEP;
        }
        let shapes: Vec<_> = RADII.iter().map(|r| r.map(|v| v / 100.)).collect();
        Some(json!({
            "scope": scope, "baby": facts.baby, "expires": device_time(expires),
            "actions": actions, "frames": frames, "shapes": shapes
        }))
    }

    pub(in crate::app) fn run_home_action(&mut self, command: &str, offline: bool) -> String {
        const STALE: &str = "Open Bubsie to refresh this widget.";
        let Some((command, revision)) = command.rsplit_once('/') else {
            return STALE.into();
        };
        let Ok(id) = Id::parse_str(revision) else {
            return STALE.into();
        };
        let [_, "home", key, seen, _] = command.split('/').collect::<Vec<_>>()[..] else {
            return STALE.into();
        };
        let Some(kind) = Kind::HOME.into_iter().find(|kind| kind.key() == key) else {
            return STALE.into();
        };
        let Some(seen) = seen.parse().ok().and_then(Instant::from_timestamp_millis) else {
            return STALE.into();
        };
        let Some(scope) = self.home_scope(seen) else {
            return STALE.into();
        };
        let events = self.events();
        let action = self.home_action(kind, &events);
        if self.handled_tap(id).is_some()
            || self.entry_anywhere(id).is_some()
            || self.home_command(&scope, seen, &action, &events).as_deref() != Some(command)
        {
            return STALE.into();
        }
        let uncertain = offline
            || self
                .timer_gaps
                .contains_key(&self.journal.selected.unwrap());
        let accepted = if let Some(timer) = action.timer {
            if uncertain
                && !events
                    .iter()
                    .any(|e| e.id == timer.id && self.local_timer(e))
            {
                return "Reconnect to Bubsie to check for timers.".into();
            }
            if self.now - timer.started < TimeDelta::seconds(2) {
                return "Wait a moment before finishing this timer.".into();
            }
            self.control(&timer.finish)
        } else if let Some(start) = action.start {
            if uncertain && !action.instant {
                return "Reconnect to Bubsie to check for timers.".into();
            }
            let at = self.now.timestamp_millis() - self.journal.clock_offset_ms;
            self.tap(&start, &format!("at={at}&id={id}"))
        } else {
            false
        };
        if accepted {
            // Only the persisted host reply can acknowledge a widget tap.
            self.toast = None;
            "Accepted".into()
        } else {
            STALE.into()
        }
    }
}

#[cfg(test)]
#[path = "ios_home_tests.rs"]
mod tests;
