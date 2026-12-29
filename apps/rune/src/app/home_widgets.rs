//! Android's Day stats and Timer starter widgets redraw while the app is closed.
//! `Facts` is what the last running app knew. `present` turns it into wording for
//! the moment of drawing, so a redraw needs no journal, account or network.
use chrono::{Datelike, Days, Local, NaiveTime, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};
use url::form_urlencoded;

use super::State;
use crate::{
    model::{
        DAYTIME, Day, Details, Event, Id, Instant, Kind, Theme, dark_mode, local_day, midnight,
        recency,
    },
    reports::{NONE, Summary, slept, spoken},
    ui::{concise, detail, running_name, shape_count},
};

// The widget offers Undo for eight seconds. Allow for a slow tap, never more.
const UNDO_SECONDS: i64 = 10;
const TAP_LIFETIME: TimeDelta = TimeDelta::seconds(60);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Undoable {
    event: Id,
    until: Instant,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Facts {
    scope: String,
    clock_offset_ms: i64,
    day: Day,
    theme: Theme,
    baby: Option<String>,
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
    /// The newest entry of this kind, which tells a tap whether it was saved.
    last: Option<Id>,
    start: Option<String>,
    /// Commands for an entry the widget has just named. `{id}` stands for it.
    finish: Option<String>,
    undo: Option<String>,
    timer: Option<Timer>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Timer {
    id: Id,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    started: Instant,
    /// Set while paused.
    elapsed_seconds: Option<i64>,
    finish: String,
}

#[derive(Serialize)]
struct View<'a> {
    scope: Option<&'a str>,
    baby: Option<&'a str>,
    /// False once the local day has moved past the saved totals.
    current: bool,
    /// The palette while the system is light, then while it is dark.
    dark: [bool; 2],
    /// When the day or the palette next changes.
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
        let several = self.journal.profile.as_ref()?.my_babies.len() > 1;
        Some(Facts {
            scope: self.control_scope(baby.id)?,
            clock_offset_ms: self.journal.clock_offset_ms,
            day: self.today(),
            theme: prefs.theme,
            baby: several.then(|| baby.name.clone()),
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
        action.last = events.iter().find(|e| e.kind() == kind).map(|e| e.id);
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
            "{prefix}/{}/log/{}",
            action.last.unwrap_or_default(),
            form_urlencoded::byte_serialize(details.as_bytes()).collect::<String>()
        ));
        action.finish = Some(format!("{prefix}/{{id}}/live/finish"));
        action.undo = Some(format!("{prefix}/{{id}}/undo"));
        action
    }

    fn log_prefix(&self, kind: Kind) -> Option<String> {
        let baby = self.baby().filter(|_| self.ready())?;
        Some(format!("{}/{}", self.scope(baby)?, kind.key()))
    }

    /// Runs a command at the moment it was tapped. A cold start can take
    /// seconds, and the widget has been counting since the tap.
    pub(super) fn tap(&mut self, command: &str, tap: &str) -> bool {
        let (mut at, mut id) = (None, None);
        for (key, value) in form_urlencoded::parse(tap.as_bytes()) {
            match &*key {
                "at" => at = value.parse().ok().and_then(Instant::from_timestamp_millis),
                "id" => id = Id::parse_str(&value).ok(),
                _ => {}
            }
        }
        let Some(at) = at.map(|at| self.journal.corrected(at)) else {
            return false;
        };
        let now = self.now;
        if now - at > TAP_LIFETIME {
            return false;
        }
        self.now = at.min(now);
        let done = self.log_once(command, id) || self.undo_logged(command) || self.control(command);
        self.now = self.now.max(now);
        done
    }

    fn log_once(&mut self, command: &str, id: Option<Id>) -> bool {
        let events = self.events();
        let Some((kind, details)) = Kind::HOME.into_iter().find_map(|kind| {
            let last = events.iter().find(|e| e.kind() == kind).map(|e| e.id);
            let start = format!(
                "{}/{}/log/",
                self.log_prefix(kind)?,
                last.unwrap_or_default()
            );
            let details = form_urlencoded::parse(command.strip_prefix(&start)?.as_bytes())
                .next()?
                .0;
            let details: Details = serde_json::from_str(&details).ok()?;
            (details.kind() == kind).then_some((kind, details))
        }) else {
            return false;
        };
        let Some(id) = id.filter(|id| self.event(*id).is_none()) else {
            return false;
        };
        if self.timer(&events, kind).is_some() || self.just_ended(&events, kind) {
            return false;
        }
        let previous = self.journal.undoable;
        self.journal.undoable = details.instant().then_some(Undoable {
            event: id,
            until: self.now + TimeDelta::seconds(UNDO_SECONDS),
        });
        let logged = self.start_segment(id, details);
        if !logged {
            self.journal.undoable = previous;
        }
        logged
    }

    fn undo_logged(&mut self, command: &str) -> bool {
        let Some(undoable) = self.journal.undoable.filter(|u| self.now <= u.until) else {
            return false;
        };
        let Some(event) = self.events().into_iter().find(|e| e.id == undoable.event) else {
            return false;
        };
        let expected = self
            .log_prefix(event.kind())
            .map(|prefix| format!("{prefix}/{}/undo", event.id));
        if expected.as_deref() != Some(command) || self.journal.blocked(event.id) {
            return false;
        }
        self.journal.undoable = None;
        self.journal
            .queue(crate::journal::Change::Delete(event), self.now);
        self.toast = None;
        self.persist();
        true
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
            last: None,
            start: None,
            finish: None,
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

    /// `seen` stops at the last publish once that is too old to trust a timer.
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

/// Times cross to the widget in the device's own clock. `hidden` drops everything
/// but the names of the stats and buttons, and the theme.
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

#[cfg(test)]
#[path = "home_widget_tests.rs"]
mod tests;
