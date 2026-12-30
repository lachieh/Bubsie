use std::collections::HashMap;

use chrono::{Datelike, TimeDelta};
#[cfg(any(target_os = "android", test))]
use chrono::{Days, Local, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use url::form_urlencoded;

use super::State;
#[cfg(any(target_os = "android", test))]
use crate::model::{DAYTIME, dark_mode, local_day};
use crate::{
    model::{Day, Details, Event, Id, Instant, Kind, Theme, midnight, recency},
    reports::{NONE, Summary, slept, spoken},
    ui::{concise, detail, running_name, shape_count},
};

const UNDO: TimeDelta = TimeDelta::seconds(10);
const HANDLED_TAPS: usize = 32;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct HandledTap {
    entry: Id,
    at: Instant,
    undone: bool,
}

struct Tap {
    at: Instant,
    id: Option<Id>,
    end: Option<Instant>,
    expired: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Facts {
    scope: String,
    clock_offset_ms: i64,
    day: Day,
    theme: Theme,
    baby: Option<String>,
    #[serde(default)]
    several: Option<bool>,
    stats: Vec<Stat>,
    actions: Vec<Action>,
}

#[derive(Serialize, Deserialize)]
struct Stat {
    kind: Kind,
    title: String,
    value: String,
    finished_sleep_ms: i64,
    last: Option<Last>,
}

#[derive(Serialize, Deserialize)]
struct Last {
    started: Instant,
    ended: Option<Instant>,
    detail: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Action {
    kind: Kind,
    name: String,
    variant: String,
    running: String,
    instant: bool,
    start: Option<String>,
    undo: Option<String>,
    timer: Option<Timer>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Timer {
    id: Id,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    started: Instant,
    elapsed_seconds: Option<i64>,
    finish: String,
}

#[cfg(any(target_os = "android", test))]
#[derive(Serialize)]
struct View<'a> {
    scope: Option<&'a str>,
    baby: Option<&'a str>,
    several: bool,
    current: bool,
    dark: [bool; 2],
    next: i64,
    stats: Vec<StatView>,
    actions: Vec<Action>,
}

#[derive(Serialize)]
struct StatView {
    kind: Kind,
    shape: usize,
    title: String,
    value: String,
    since: Option<String>,
    detail: Option<String>,
    running: bool,
    spoken: String,
}

impl State {
    pub(super) fn home_widgets(&self, events: &[Event]) -> Option<Facts> {
        let baby = self.baby()?;
        let totals = Summary::day(self.today(), events, self.now);
        let finished: Vec<_> = events.iter().filter(|e| !e.running()).cloned().collect();
        let finished = Summary::day(self.today(), &finished, self.now).sleep;
        let prefs = &self.journal.prefs;
        Some(Facts {
            scope: self.control_scope(baby.id)?,
            clock_offset_ms: self.journal.clock_offset_ms,
            day: self.today(),
            theme: prefs.theme,
            baby: Some(baby.name.clone()),
            several: Some(self.journal.profile.as_ref()?.my_babies.len() > 1),
            stats: Kind::HOME
                .map(|kind| Stat {
                    kind,
                    title: totals.title(kind).into(),
                    value: totals.value(kind, prefs),
                    finished_sleep_ms: finished.num_milliseconds(),
                    last: events
                        .iter()
                        .find(|e| e.kind() == kind && e.started_at <= self.now)
                        .map(|e| Last {
                            started: e.started_at,
                            ended: e.effective_end(),
                            detail: detail(prefs, e),
                        }),
                })
                .into(),
            actions: Kind::HOME.map(|kind| self.home_action(kind, events)).into(),
        })
    }

    fn home_action(&self, kind: Kind, events: &[Event]) -> Action {
        let details = self.suggested(kind, events);
        let mut action = Action::idle(kind, &details);
        let Some(prefix) = self.log_prefix(kind) else {
            return action;
        };
        if let Some(event) = self.timer(events, kind) {
            let paused = event
                .ended_at
                .map(|end| (end - event.started_at).num_seconds());
            let state = if paused.is_some() { "paused" } else { "live" };
            action.timer = Some(Timer {
                id: event.id,
                started: event.started_at,
                elapsed_seconds: paused,
                finish: format!("{prefix}/{}/{state}/finish", event.id),
            });
            return action;
        }
        let details = serde_json::to_string(&details).unwrap_or_default();
        action.start = Some(format!(
            "{prefix}/log/{}",
            form_urlencoded::byte_serialize(details.as_bytes()).collect::<String>()
        ));
        action.undo = Some(format!("{prefix}/{{id}}/undo"));
        action
    }

    fn log_prefix(&self, kind: Kind) -> Option<String> {
        let baby = self.baby().filter(|_| self.ready())?;
        Some(format!("{}/{}", self.scope(baby)?, kind.key()))
    }

    pub(super) fn tap(&mut self, command: &str, query: &str) -> bool {
        let query: HashMap<_, _> = form_urlencoded::parse(query.as_bytes()).collect();
        let now = self.now;
        let time = |key| {
            let millis = query.get(key)?.parse().ok()?;
            let time = Instant::from_timestamp_millis(millis)?;
            Some(self.journal.corrected(time))
        };
        let Some(at) = time("at") else {
            return false;
        };
        let tap = Tap {
            at: at.min(now),
            id: query.get("id").and_then(|id| Id::parse_str(id).ok()),
            end: time("end").map(|end| end.min(now)),
            expired: time("until").is_some_and(|until| now > until),
        };
        self.now = tap.at;
        let done = match command.split('/').collect::<Vec<_>>()[..] {
            [scope, kind, "log", details] | [scope, kind, _, "log", details] => {
                self.log_tap(&format!("{scope}/{kind}"), details, &tap)
            }
            [scope, kind, id, "undo"] => self.undo_tap(scope, kind, id, tap.expired),
            [_, _, id, _, "finish"] => self.finish_tap(command, id, &tap),
            _ => false,
        };
        self.now = self.now.max(now);
        done
    }

    fn log_tap(&mut self, prefix: &str, details: &str, tap: &Tap) -> bool {
        let Some(id) = tap.id else {
            return false;
        };
        let handled = self.handled_tap(id);
        if handled.is_some_and(|tap| tap.undone) {
            return false;
        }
        if let Some(event) = self.entry_anywhere(id) {
            let Some(end) = tap.end.filter(|_| event.running()) else {
                return true;
            };
            self.now = end;
            return !tap.expired && self.control(&format!("{prefix}/{id}/live/finish"));
        }
        if handled.is_some() {
            return true;
        }
        let details = form_urlencoded::parse(details.as_bytes()).next();
        let Some(details) = details.and_then(|(d, _)| serde_json::from_str::<Details>(&d).ok())
        else {
            return false;
        };
        let kind = details.kind();
        if self.log_prefix(kind).as_deref() != Some(prefix) {
            return false;
        }
        let events = self.events();
        let end = tap.end.or(details.instant().then_some(tap.at));
        let refused = tap.expired
            || if end.is_some() {
                events.iter().any(|e| {
                    e.kind() == kind && (e.started_at - tap.at).abs() < TimeDelta::seconds(3)
                })
            } else {
                self.timer(&events, kind).is_some() || self.just_ended(&events, kind)
            };
        if refused {
            return false;
        }
        self.remember_tap(id, false);
        let logged = self.start_segment(id, details, end);
        if !logged {
            self.journal.handled_taps.pop();
        }
        logged
    }

    fn undo_tap(&mut self, scope: &str, kind: &str, id: &str, expired: bool) -> bool {
        let Ok(id) = Id::parse_str(id) else {
            return false;
        };
        let babies = self.journal.profile.iter().flat_map(|p| &p.my_babies);
        if !babies
            .into_iter()
            .any(|baby| self.scope(baby).as_deref() == Some(scope))
        {
            return false;
        }
        let event = self.entry_anywhere(id);
        match self.handled_tap(id) {
            Some(tap) if tap.undone => return true,
            _ if expired => return false,
            Some(tap) if self.now - tap.at > UNDO => return false,
            None if event.is_some() => return false,
            _ => {}
        }
        if let Some(event) = event {
            if self.control_scope(event.baby_id).as_deref() != Some(scope)
                || event.kind().key() != kind
                || !event.details.instant()
                || self.journal.blocked(id)
            {
                return false;
            }
            self.journal
                .queue(crate::journal::Change::Delete(event), self.now);
        }
        self.remember_tap(id, true);
        self.toast = None;
        self.persist();
        true
    }

    fn finish_tap(&mut self, command: &str, id: &str, tap: &Tap) -> bool {
        if !tap.expired && self.control(command) {
            return true;
        }
        let event = Id::parse_str(id)
            .ok()
            .and_then(|id| self.entry_anywhere(id));
        event.is_some_and(|e| !e.running() && !self.journal.paused.contains(&e.id))
    }

    fn handled_tap(&self, entry: Id) -> Option<HandledTap> {
        let taps = &self.journal.handled_taps;
        taps.iter().find(|tap| tap.entry == entry).copied()
    }

    fn remember_tap(&mut self, entry: Id, undone: bool) {
        let at = self.now;
        let taps = &mut self.journal.handled_taps;
        taps.retain(|tap| tap.entry != entry);
        taps.push(HandledTap { entry, at, undone });
        let extra = taps.len().saturating_sub(HANDLED_TAPS);
        taps.drain(..extra);
    }
}

impl Action {
    fn idle(kind: Kind, details: &Details) -> Self {
        Self {
            kind,
            name: kind.label().into(),
            variant: concise(details),
            running: running_name(kind).into(),
            instant: details.instant(),
            start: None,
            undo: None,
            timer: None,
        }
    }
}

impl Stat {
    fn empty(kind: Kind) -> Self {
        let totals = Summary::default();
        Self {
            kind,
            title: totals.title(kind).into(),
            value: NONE.into(),
            finished_sleep_ms: 0,
            last: None,
        }
    }

    fn view(
        &self,
        index: usize,
        today: Day,
        current: bool,
        seen: Instant,
        now: Instant,
    ) -> StatView {
        let empty;
        let (title, mut value) = if current {
            (&self.title, self.value.clone())
        } else {
            empty = Self::empty(self.kind);
            (&empty.title, empty.value.clone())
        };
        let running = self.last.as_ref().filter(|last| last.ended.is_none());
        if self.kind == Kind::Sleep
            && let Some(last) = running
        {
            let finished = if current { self.finished_sleep_ms } else { 0 };
            let since = seen - last.started.max(midnight(today));
            value = slept(TimeDelta::milliseconds(finished) + since.max(TimeDelta::zero()));
        }
        let trusted = running.is_none() || seen == now;
        let last = self.last.as_ref().filter(|_| trusted);
        let since = last.map(|l| recency(self.kind, l.started, l.ended, now).to_lowercase());
        let detail = last.map(|l| l.detail.clone()).filter(|d| !d.is_empty());
        StatView {
            kind: self.kind,
            shape: (today.day() as usize + index) % shape_count(),
            title: title.clone(),
            running: running.is_some() && trusted,
            spoken: spoken(title, &value, since.as_deref(), detail.as_deref()),
            value,
            since,
            detail,
        }
    }
}

#[cfg(any(target_os = "android", test))]
fn next_change(theme: Theme, now: Instant) -> Instant {
    let today = local_day(now);
    let hours = [DAYTIME.start, DAYTIME.end];
    [today, today + Days::new(1)]
        .into_iter()
        .flat_map(|day| {
            hours.map(|hour| day.and_time(NaiveTime::from_hms_opt(hour, 0, 0).unwrap()))
        })
        .filter(|_| theme == Theme::Auto)
        .filter_map(|time| Local.from_local_datetime(&time).earliest())
        .map(|time| time.to_utc())
        .chain([midnight(today + Days::new(1))])
        .filter(|time| *time > now)
        .min()
        .unwrap_or(now + TimeDelta::hours(1))
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn present(facts: Option<&str>, now: i64, seen: i64, hidden: bool) -> String {
    let facts: Option<Facts> = facts.and_then(|text| serde_json::from_str(text).ok());
    let theme = facts.as_ref().map_or(Theme::Auto, |f| f.theme);
    let offset = TimeDelta::milliseconds(facts.as_ref().map_or(0, |f| f.clock_offset_ms));
    let time = |ms| Instant::from_timestamp_millis(ms).unwrap_or_default() + offset;
    let (now, seen) = (time(now), time(seen));
    let today = local_day(now);
    let facts = facts.filter(|_| !hidden);
    let empty: Vec<_> = Kind::HOME.map(Stat::empty).into();
    let current = facts.as_ref().is_none_or(|f| f.day == today);
    let mut actions = facts.as_ref().map_or_else(
        || {
            Kind::HOME
                .map(|kind| Action::idle(kind, &Details::inferred(kind, &[])))
                .into()
        },
        |f| f.actions.clone(),
    );
    for timer in actions.iter_mut().filter_map(|a| a.timer.as_mut()) {
        timer.started -= offset;
    }
    let view = View {
        scope: facts.as_ref().map(|f| f.scope.as_str()),
        baby: facts.as_ref().and_then(|f| f.baby.as_deref()),
        several: facts
            .as_ref()
            .is_some_and(|f| f.several.unwrap_or(f.baby.is_some())),
        current,
        dark: [false, true].map(|system| dark_mode(theme, now, system)),
        next: (next_change(theme, now) - offset).timestamp_millis(),
        stats: facts
            .as_ref()
            .map_or(&empty, |f| &f.stats)
            .iter()
            .enumerate()
            .map(|(i, stat)| stat.view(i, today, current, seen, now))
            .collect(),
        actions,
    };
    serde_json::to_string(&view).unwrap_or_default()
}

#[cfg(any(target_os = "ios", test))]
#[path = "ios_home.rs"]
mod ios;

#[cfg(test)]
#[path = "home_widget_tests.rs"]
mod tests;
