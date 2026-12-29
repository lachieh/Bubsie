use std::{collections::HashMap, sync::LazyLock};

use chrono::{Datelike, Days, TimeDelta};
use serde::Deserialize;

use crate::model::{
    Baby, Day, Event, Instant, Kind, Measurement, Preferences, decimal, duration, local_day,
    midnight,
};

pub fn sunday(day: Day) -> Day {
    day - Days::new(day.weekday().num_days_from_sunday().into())
}

pub fn history_start(today: Day, birth: Day) -> Day {
    let floor = today - Days::new(360);
    if birth > today {
        floor
    } else {
        birth.max(floor)
    }
}

#[derive(Default, Debug)]
pub struct Summary {
    pub feeds: u32,
    pub fed: i32,
    pub diapers: u32,
    pub wet: u32,
    pub soiled: u32,
    pub sleep: TimeDelta,
    pub pumps: u32,
    pub pumped: i32,
    pub entries: u32,
}

impl Summary {
    pub fn day(day: Day, events: &[Event], now: Instant) -> Self {
        let from = midnight(day);
        let until = midnight(day + Days::new(1));
        let mut result = Self::default();
        for e in events.iter().filter(|e| e.overlaps(from, until, now)) {
            result.entries += 1;
            let ml = e.details.amount().unwrap_or(0);
            if e.kind() == Kind::Sleep {
                result.sleep += e.duration_in(from, until, now);
            }
            if e.started_at < from {
                continue;
            }
            match e.kind() {
                Kind::Feed => {
                    result.feeds += 1;
                    result.fed += ml;
                }
                Kind::Diaper => {
                    result.diapers += 1;
                    if let crate::model::Details::Diaper { wet, soiled, .. } = e.details {
                        result.wet += u32::from(wet);
                        result.soiled += u32::from(soiled);
                    }
                }
                Kind::Pump => {
                    result.pumps += 1;
                    result.pumped += ml;
                }
                _ => {}
            }
        }
        result
    }

    pub fn value(&self, kind: Kind, prefs: &Preferences) -> String {
        match kind {
            Kind::Feed if self.fed > 0 => prefs.volume(self.fed),
            Kind::Feed if self.feeds > 0 => self.feeds.to_string(),
            Kind::Sleep => slept(self.sleep),
            Kind::Diaper if self.diapers > 0 => self.diapers.to_string(),
            Kind::Feed | Kind::Diaper => NONE.to_string(),
            Kind::Pump => prefs.volume(self.pumped),
            Kind::Note => String::new(),
        }
    }

    pub fn title(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Feed if self.fed > 0 || self.feeds == 0 => "Fed",
            Kind::Feed if self.feeds == 1 => "Feed",
            Kind::Feed => "Feeds",
            Kind::Diaper if self.diapers != 1 => "Diapers",
            _ => kind.label(),
        }
    }
}

pub const NONE: &str = "—";

pub fn slept(total: TimeDelta) -> String {
    match total.num_minutes() {
        ..=0 => NONE.to_string(),
        minutes => duration(TimeDelta::minutes(minutes)),
    }
}

pub fn spoken(title: &str, value: &str, age: Option<&str>, detail: Option<&str>) -> String {
    let mut text = format!(
        "{title}, {}",
        if value == NONE { "None yet" } else { value }
    );
    if let Some(age) = age {
        text.push_str(&format!(". {age}"));
    }
    if let Some(detail) = detail {
        text.push_str(&format!(", {detail}"));
    }
    text
}

pub const METRICS: [&str; 8] = [
    "Feeds",
    "Measured volume",
    "Feed length",
    "Total sleep",
    "Longest stretch",
    "Changes",
    "Sessions",
    "Milk pumped",
];

pub fn format_average(metric: usize, value: f64, prefs: &Preferences) -> String {
    match metric {
        1 | 7 => prefs.volume(value.round() as i32),
        2..=4 => {
            let mins = value.round() as i64;
            if mins < 60 {
                format!("{mins} min")
            } else {
                duration(TimeDelta::minutes((mins + 2) / 5 * 5))
            }
        }
        _ => decimal((value * 10.).round() / 10., 1),
    }
}

#[derive(Default, Clone)]
struct DayStats {
    values: [f64; 8],
    timed_feeds: u32,
    logged: bool,
}

#[derive(Debug)]
pub struct Window {
    pub start: Day,
    pub end: Day,
    pub logged: usize,
    pub averages: [Option<f64>; 8],
    pub counts: [usize; 8],
}

pub const MIN_LOGGED_DAYS: usize = 3;

#[derive(Debug)]
pub enum Averages {
    Empty,
    Gathering {
        logged: usize,
        period_days: usize,
    },
    Ready {
        windows: Vec<Window>,
        period_days: usize,
    },
}

// Use only complete days. A missing day is unknown, not a day with zero care.
pub fn averages(events: &[Event], today: Day, birth: Day) -> Averages {
    let floor = history_start(today, birth);
    let Some(first) = events
        .iter()
        .map(|e| local_day(e.started_at))
        .filter(|d| (floor..=today).contains(d))
        .min()
    else {
        return Averages::Empty;
    };
    let mut days = vec![DayStats::default(); (today - first).num_days() as usize];
    for e in events {
        let date = local_day(e.started_at);
        if date < first || date >= today {
            continue;
        }
        let index = (date - first).num_days() as usize;
        let end = e.effective_end().unwrap_or(e.started_at);
        let minutes = (end - e.started_at).num_milliseconds() as f64 / 60_000.;
        if e.kind() == Kind::Sleep {
            if minutes <= 0. || minutes > 16. * 60. {
                continue;
            }
            for (offset, day) in days[index..].iter_mut().enumerate() {
                let date = date + Days::new(offset as u64);
                let next = midnight(date + Days::new(1));
                let portion = e.duration_in(midnight(date), next, end);
                day.values[3] += portion.num_milliseconds() as f64 / 60_000.;
                day.logged = true;
                if end <= next {
                    day.values[4] = day.values[4].max(minutes);
                    break;
                }
            }
            continue;
        }
        let day = &mut days[index];
        day.logged = true;
        let amount = f64::from(e.details.amount().unwrap_or(0).max(0));
        match e.kind() {
            Kind::Feed => {
                day.values[0] += 1.;
                day.values[1] += amount;
                if minutes > 0. && minutes <= 180. {
                    day.values[2] += minutes;
                    day.timed_feeds += 1;
                }
            }
            Kind::Diaper => day.values[5] += 1.,
            Kind::Pump => {
                day.values[6] += 1.;
                day.values[7] += amount;
            }
            _ => {}
        }
    }
    let width = if days.len() >= 91 { 30 } else { 7 };
    let mut result = vec![];
    let mut end = today;
    for slice in days.rchunks(width).take(12) {
        let start = end - Days::new(slice.len() as u64);
        let counts = std::array::from_fn(|i| slice.iter().filter(|d| d.values[i] > 0.).count());
        let averages = std::array::from_fn(|i| {
            if counts[i] < MIN_LOGGED_DAYS {
                return None;
            }
            let divisor = if i == 2 {
                slice.iter().map(|d| d.timed_feeds as usize).sum()
            } else {
                counts[i]
            };
            Some(slice.iter().map(|d| d.values[i]).sum::<f64>() / divisor as f64)
        });
        result.push(Window {
            start,
            end,
            logged: slice.iter().filter(|d| d.logged).count(),
            averages,
            counts,
        });
        end = start;
    }
    let Some(oldest) = result
        .iter()
        .rposition(|w| w.averages.iter().any(Option::is_some))
    else {
        return Averages::Gathering {
            logged: result.first().map_or(0, |w| w.logged),
            period_days: width,
        };
    };
    result.truncate(oldest + 1);
    result.reverse();
    Averages::Ready {
        windows: result,
        period_days: width,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Metric {
    #[default]
    Weight,
    Length,
    Head,
}

impl Metric {
    pub const ALL: [Self; 3] = [Self::Weight, Self::Length, Self::Head];

    pub fn name(self) -> &'static str {
        match self {
            Self::Weight => "Weight",
            Self::Length => "Length",
            Self::Head => "Head",
        }
    }

    pub fn value(self, m: &Measurement) -> Option<i32> {
        match self {
            Self::Weight => m.weight_g,
            Self::Length => m.length_mm,
            Self::Head => m.head_mm,
        }
    }

    pub fn format(self, value: i32, prefs: &Preferences) -> String {
        match (self, prefs.imperial) {
            (Self::Weight, true) => prefs.weight(value),
            (Self::Weight, false) => format!("{:.2} kg", f64::from(value) / 1000.),
            (_, true) => format!("{:.1} in", f64::from(value) / crate::model::MM_PER_INCH),
            (_, false) => format!("{:.1} cm", f64::from(value) / 10.),
        }
    }

    pub fn points(self, baby: &Baby, measurements: &[Measurement]) -> Vec<(i64, i32)> {
        let mut points: Vec<_> = measurements
            .iter()
            .filter_map(|m| {
                // Measurements represent calendar dates. Both midnight and noon UTC
                // encodings must give the same age in every time zone.
                let age = (crate::model::measurement_day(m.measured_at) - baby.birth_date)
                    .num_days()
                    .max(0);
                self.value(m).filter(|v| *v > 0).map(|value| (age, value))
            })
            .collect();
        if self == Self::Weight
            && !points.iter().any(|p| p.0 == 0)
            && let Some(g) = baby.birth_weight_g.filter(|w| *w > 0)
        {
            points.push((0, g));
        }
        points.sort_by_key(|p| p.0);
        points
    }

    pub fn reference(self, baby: &Baby) -> Option<&'static [Reference]> {
        let sex = match baby.gender.as_deref()? {
            "male" => "boys",
            "female" => "girls",
            _ => return None,
        };
        Some(&TABLES[&self.name().to_lowercase()][sex])
    }
}

#[derive(Deserialize)]
pub struct Reference {
    pub days: i64,
    pub p3: f64,
    pub p15: f64,
    pub p50: f64,
    pub p85: f64,
    pub p97: f64,
}

type Tables = HashMap<String, HashMap<String, Vec<Reference>>>;
static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../web/src/lib/growth-tables.json"))
        .expect("WHO reference data")
});

pub fn band(table: &[Reference], age: i64) -> Option<[f64; 5]> {
    let pair = table
        .windows(2)
        .find(|pair| (pair[0].days..=pair[1].days).contains(&age))?;
    let [a, b] = [&pair[0], &pair[1]];
    let t = (age - a.days) as f64 / (b.days - a.days) as f64;
    let lerp = |lo: f64, hi: f64| lo + t * (hi - lo);
    Some([
        lerp(a.p3, b.p3),
        lerp(a.p15, b.p15),
        lerp(a.p50, b.p50),
        lerp(a.p85, b.p85),
        lerp(a.p97, b.p97),
    ])
}

enum Position {
    Below,
    Within(u32),
    Above,
}

fn position(table: &[Reference], (age, value): (i64, i32)) -> Option<Position> {
    let levels = band(table, age)?;
    let ranks = [3., 15., 50., 85., 97.];
    let v = f64::from(value);
    if v < levels[0] {
        return Some(Position::Below);
    }
    if v > levels[4] {
        return Some(Position::Above);
    }
    let i = (1..5).find(|i| v <= levels[*i])?;
    let t = (v - levels[i - 1]) / (levels[i] - levels[i - 1]);
    let rank = (ranks[i - 1] + t * (ranks[i] - ranks[i - 1])).round() as u32;
    Some(Position::Within(rank))
}

fn ordinal(rank: u32) -> String {
    let suffix = match (rank % 100, rank % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{rank}{suffix} percentile")
}

pub fn percentile(table: &[Reference], point: (i64, i32)) -> Option<String> {
    Some(match position(table, point)? {
        Position::Above => "Above the 97th percentile".into(),
        Position::Below => "Below the 3rd percentile".into(),
        Position::Within(rank) => ordinal(rank),
    })
}

pub fn growth_position(table: &[Reference], point: (i64, i32), sex: &str) -> Option<String> {
    Some(match position(table, point)? {
        Position::Within(rank) => {
            let place = match rank {
                ..=14 => "toward the lower end of",
                15..=39 => "a little below the middle of",
                40..=60 => "near the middle of",
                61..=85 => "a little above the middle of",
                _ => "toward the upper end of",
            };
            format!(
                "Around the {}, {place} the typical range for {sex} this age.",
                ordinal(rank)
            )
        }
        outside => {
            let direction = if matches!(outside, Position::Above) {
                "Above"
            } else {
                "Below"
            };
            format!(
                "{direction} the typical range for {sex} this age. Babies grow at their own pace, and your nurse or doctor can put this in context."
            )
        }
    })
}
