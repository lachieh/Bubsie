use chrono::{NaiveDate, TimeDelta, TimeZone};
pub use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use crate::model::{Baby, Details, Event, Feed, Side};
use crate::model::{Instant, Kind, ML_PER_OZ, decimal};

#[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
pub(crate) mod history;

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Timer {
    Sleep,
    Feed,
    Pump,
}
impl Timer {
    fn name(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Feed => "feed",
            Self::Pump => "pump",
        }
    }
    fn active(self, e: &Event) -> bool {
        e.running()
            && e.kind()
                == match self {
                    Self::Feed => Kind::Feed,
                    Self::Sleep => Kind::Sleep,
                    Self::Pump => Kind::Pump,
                }
    }
}

#[derive(Deserialize)]
#[serde(tag = "query", rename_all = "camelCase")]
pub enum Query {
    LastFeed,
    LastSide,
    Timer { kind: Timer },
    DiapersToday,
    Overnight,
    Since { start: Instant },
    SinceLastEntry,
    UndoTarget,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub baby_id: Uuid,
    pub spoken: String,
    pub data: Data,
}
#[derive(Serialize, Debug)]
#[serde(
    tag = "result",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Data {
    Empty,
    Feed {
        at: Instant,
        feed: Feed,
    },
    Side {
        at: Instant,
        side: Side,
    },
    Timer {
        kind: Timer,
        start: Instant,
        elapsed_seconds: i64,
    },
    Diapers {
        start: Instant,
        counts: Diapers,
    },
    Summary(Summary),
    UndoTarget {
        id: Uuid,
        created_at: Instant,
    },
    Undone {
        id: Uuid,
    },
}

#[derive(Default, Serialize, Debug)]
pub struct Diapers {
    pub total: usize,
    pub wet: usize,
    pub dirty: usize,
}
impl Diapers {
    fn add(&mut self, a: &Details) {
        if let Details::Diaper { wet, soiled, .. } = a {
            self.total += 1;
            self.wet += usize::from(*wet);
            self.dirty += usize::from(*soiled);
        }
    }
}
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub start: Instant,
    pub end: Instant,
    pub feeds: usize,
    pub bottles: usize,
    pub measured_bottles: usize,
    pub recorded_ml: u64,
    pub diapers: Diapers,
    pub sleep_seconds: i64,
    pub asleep_seconds: Option<i64>,
    pub pumps: usize,
    pub notes: usize,
}

pub struct Log<'a> {
    pub babies: &'a [Baby],
    pub caller: Uuid,
    pub entries: &'a [Event],
    pub now: Instant,
    pub zone: Tz,
    pub ounces: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    ChooseBaby,
    UnknownBaby,
    FutureStart,
    InvalidBoundary,
    StaleUndo,
    DeleteFailed,
}

fn boundary(zone: Tz, date: NaiveDate, hour: u32) -> Result<Instant, Error> {
    let local = date.and_hms_opt(hour, 0, 0).ok_or(Error::InvalidBoundary)?;
    (0..1440)
        .find_map(|minute| {
            let at = local.checked_add_signed(TimeDelta::minutes(minute))?;
            zone.from_local_datetime(&at).earliest().map(|t| t.to_utc())
        })
        .ok_or(Error::InvalidBoundary)
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

pub(crate) fn duration(seconds: i64) -> String {
    let minutes = seconds / 60;
    if minutes == 0 {
        return count(seconds as usize, "second");
    }
    let mut parts = Vec::new();
    if minutes >= 60 {
        parts.push(count((minutes / 60) as usize, "hour"));
    }
    if minutes % 60 != 0 {
        parts.push(count((minutes % 60) as usize, "minute"));
    }
    parts.join(" and ")
}

impl Log<'_> {
    fn time(&self, t: Instant) -> String {
        let local = t.with_timezone(&self.zone);
        let pattern = if local.date_naive() == self.now.with_timezone(&self.zone).date_naive() {
            "%-I:%M %p"
        } else {
            "%b %-d at %-I:%M %p"
        };
        local.format(pattern).to_string()
    }
    fn volume(&self, ml: u64) -> String {
        if self.ounces {
            format!("{} oz", decimal(ml as f64 / ML_PER_OZ, 1))
        } else {
            format!("{ml} ml")
        }
    }
    fn baby(&self, id: Option<Uuid>) -> Result<&Baby, Error> {
        match (id, self.babies) {
            (None, [only]) => Ok(only),
            (None, _) => Err(Error::ChooseBaby),
            (Some(id), babies) => babies.iter().find(|b| b.id == id).ok_or(Error::UnknownBaby),
        }
    }
    fn last_mine(&self, baby: Uuid) -> Option<&Event> {
        self.entries
            .iter()
            .filter(|e| {
                e.baby_id == baby && e.logged_by_id == Some(self.caller) && e.created_at.is_some()
            })
            .max_by_key(|e| (e.created_at, e.id))
    }
    pub fn undo(
        &self,
        baby_id: Uuid,
        expected: Uuid,
        delete: impl FnOnce(&Event) -> bool,
    ) -> Result<Answer, Error> {
        let baby = self.baby(Some(baby_id))?;
        let entry = self
            .last_mine(baby_id)
            .filter(|e| e.id == expected)
            .ok_or(Error::StaleUndo)?;
        if !delete(entry) {
            return Err(Error::DeleteFailed);
        }
        Ok(Answer {
            baby_id,
            spoken: format!("Undid your last entry for {}.", baby.name),
            data: Data::Undone { id: expected },
        })
    }
    pub fn ask(&self, id: Option<Uuid>, query: Query) -> Result<Answer, Error> {
        let baby = self.baby(id)?;
        let name = &baby.name;
        let answer = |data, spoken| {
            Ok(Answer {
                baby_id: baby.id,
                data,
                spoken,
            })
        };
        let mut rows: Vec<_> = self
            .entries
            .iter()
            .filter(|e| e.baby_id == baby.id && e.started_at <= self.now)
            .collect();
        rows.sort_unstable_by_key(|e| (e.started_at, e.created_at, e.id));
        let today = self.now.with_timezone(&self.zone).date_naive();
        let mut latest = rows.iter().rev();
        let overnight = matches!(query, Query::Overnight);
        let (start, end, exclude, heading) = match query {
            Query::LastFeed => {
                for e in latest {
                    if let Details::Feed { feed, .. } = &e.details {
                        let amount = e
                            .details
                            .amount()
                            .and_then(|ml| u64::try_from(ml).ok())
                            .map(|ml| format!(", {}", self.volume(ml)))
                            .unwrap_or_default();
                        return answer(
                            Data::Feed {
                                at: e.started_at,
                                feed: feed.clone(),
                            },
                            format!(
                                "{name}’s last feed started at {}{amount}.",
                                self.time(e.started_at)
                            ),
                        );
                    }
                }
                return answer(Data::Empty, format!("No feeds recorded for {name}."));
            }
            Query::LastSide => {
                for e in latest {
                    if let Details::Feed {
                        feed: Feed::Breast { side: Some(side) },
                        ..
                    } = e.details
                    {
                        let label = match side {
                            Side::Left => "the left",
                            Side::Right => "the right",
                            Side::Both => "both sides",
                        };
                        return answer(
                            Data::Side {
                                at: e.started_at,
                                side,
                            },
                            format!("{name} last nursed on {label}."),
                        );
                    }
                }
                return answer(Data::Empty, format!("No feeding side recorded for {name}."));
            }
            Query::Timer { kind } => {
                let label = kind.name();
                let Some(e) = latest.find(|e| kind.active(e)) else {
                    return answer(
                        Data::Empty,
                        format!("No {label} timer is running for {name}."),
                    );
                };
                let elapsed_seconds = (self.now - e.started_at).num_seconds();
                return answer(
                    Data::Timer {
                        kind,
                        start: e.started_at,
                        elapsed_seconds,
                    },
                    format!(
                        "{name}’s {label} timer has been running for {}.",
                        duration(elapsed_seconds)
                    ),
                );
            }
            Query::DiapersToday => {
                let start = boundary(self.zone, today, 0)?;
                let mut counts = Diapers::default();
                for e in rows.iter().filter(|e| e.started_at >= start) {
                    counts.add(&e.details);
                }
                let spoken = format!(
                    "Today {name} had {} wet and {} dirty diapers.",
                    counts.wet, counts.dirty
                );
                return answer(Data::Diapers { start, counts }, spoken);
            }
            Query::Overnight => {
                let evening = boundary(self.zone, today, 22)?;
                let date = if evening <= self.now {
                    today
                } else {
                    today.pred_opt().ok_or(Error::InvalidBoundary)?
                };
                let morning =
                    boundary(self.zone, date.succ_opt().ok_or(Error::InvalidBoundary)?, 7)?;
                (
                    boundary(self.zone, date, 22)?,
                    morning,
                    None,
                    "Overnight".to_string(),
                )
            }
            Query::Since { start } => {
                if start > self.now {
                    return Err(Error::FutureStart);
                }
                (start, self.now, None, format!("Since {}", self.time(start)))
            }
            Query::SinceLastEntry | Query::UndoTarget => {
                let Some(e) = self.last_mine(baby.id) else {
                    return answer(Data::Empty, format!("You have no entries for {name}."));
                };
                let created_at = e.created_at.ok_or(Error::StaleUndo)?;
                if matches!(query, Query::UndoTarget) {
                    return answer(
                        Data::UndoTarget {
                            id: e.id,
                            created_at,
                        },
                        format!(
                            "Undo the {} entry for {name} from {}?",
                            e.kind().key(),
                            self.time(e.started_at)
                        ),
                    );
                }
                (
                    created_at.min(self.now),
                    self.now,
                    Some(e.id),
                    "Since your last entry".to_string(),
                )
            }
        };
        let summary = self.summary(&rows, start, end, exclude, overnight);
        let spoken = self.describe(&summary, name, &heading);
        answer(Data::Summary(summary), spoken)
    }
    fn summary(
        &self,
        rows: &[&Event],
        start: Instant,
        until: Instant,
        exclude: Option<Uuid>,
        overnight: bool,
    ) -> Summary {
        let end = until.min(self.now);
        let mut s = Summary {
            start,
            end,
            feeds: 0,
            bottles: 0,
            measured_bottles: 0,
            recorded_ml: 0,
            diapers: Diapers::default(),
            sleep_seconds: 0,
            asleep_seconds: None,
            pumps: 0,
            notes: 0,
        };
        let mut covered = start;
        let mut sleep = TimeDelta::zero();
        for e in rows {
            if matches!(e.details, Details::Sleep { .. }) {
                if e.ended_at.is_none() && (!overnight || until > self.now) {
                    s.asleep_seconds = Some((self.now - e.started_at).num_seconds());
                }
                let from = covered.max(e.started_at);
                let to = e.ended_at.unwrap_or(end).min(end);
                if to > from {
                    sleep += to - from;
                    covered = to;
                }
                continue;
            }
            if e.started_at < start || (overnight && e.started_at >= until) || Some(e.id) == exclude
            {
                continue;
            }
            match e.details {
                Details::Feed { .. } => {
                    s.feeds += 1;
                    if e.details.takes_amount() {
                        s.bottles += 1;
                        if let Some(ml) = e.details.amount().and_then(|ml| u64::try_from(ml).ok()) {
                            s.measured_bottles += 1;
                            s.recorded_ml += ml;
                        }
                    }
                }
                Details::Diaper { .. } => s.diapers.add(&e.details),
                Details::Note { .. } => s.notes += 1,
                Details::Pump { .. } => s.pumps += 1,
                Details::Sleep { .. } => unreachable!(),
            }
        }
        s.sleep_seconds = sleep.num_seconds();
        s
    }
    fn describe(&self, s: &Summary, name: &str, heading: &str) -> String {
        let mut parts = vec![];
        if s.bottles > 0 {
            let mut bottles = count(s.bottles, "bottle");
            if s.measured_bottles > 0 {
                let amount = self.volume(s.recorded_ml);
                if s.measured_bottles == s.bottles {
                    bottles.push_str(&format!(" totaling {amount}"));
                } else {
                    bottles.push_str(&format!(" with {amount} recorded"));
                }
            }
            parts.push(bottles);
        }
        for (n, label) in [
            (
                s.feeds - s.bottles,
                if s.bottles > 0 { "other feed" } else { "feed" },
            ),
            (s.diapers.total, "diaper change"),
            (s.pumps, "pumping session"),
            (s.notes, "note"),
        ] {
            if n > 0 {
                parts.push(count(n, label));
            }
        }
        if s.sleep_seconds > 0 {
            parts.push(format!("{} of sleep", duration(s.sleep_seconds)));
        }
        let mut text = if let Some(last) = parts.pop() {
            let list = if parts.is_empty() {
                last
            } else {
                format!("{} and {last}", parts.join(", "))
            };
            format!("{heading}, {name} had {list}.")
        } else {
            format!("{heading}, no activity was recorded for {name}.")
        };
        if let Some(seconds) = s.asleep_seconds {
            text.push_str(&format!(
                " {name} has been asleep for {}.",
                duration(seconds)
            ));
        }
        text
    }
}
