use chrono::{DateTime, Datelike, Local, Months, NaiveDate, TimeDelta, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use uuid::Uuid;

pub type Instant = DateTime<Utc>;
pub type Day = NaiveDate;
pub type Id = Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct User {
    pub id: Id,
    pub email: String,
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Household {
    pub id: Id,
    pub invite_code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub me: User,
    pub my_household: Option<Household>,
    #[serde(default)]
    pub archived_babies: Vec<Baby>,
    #[serde(default)]
    pub can_manage_babies: bool,
    pub my_babies: Vec<Baby>,
    pub household_members: Vec<User>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Baby {
    pub id: Id,
    pub name: String,
    pub birth_date: Day,
    pub birth_weight_g: Option<i32>,
    pub gender: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measurement {
    pub id: Id,
    pub baby_id: Id,
    pub measured_at: Instant,
    pub weight_g: Option<i32>,
    pub length_mm: Option<i32>,
    pub head_mm: Option<i32>,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Passkey {
    pub id: Id,
    pub nickname: Option<String>,
    pub created_at: Instant,
    pub last_used_at: Option<Instant>,
    pub backed_up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Feed,
    Sleep,
    Diaper,
    Pump,
    Note,
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Feed,
        Self::Diaper,
        Self::Sleep,
        Self::Pump,
        Self::Note,
    ];
    pub const HOME: [Self; 3] = [Self::Feed, Self::Sleep, Self::Diaper];
    pub const TIMED: [Self; 3] = [Self::Sleep, Self::Feed, Self::Pump];

    pub fn label(self) -> &'static str {
        match self {
            Self::Feed => "Feed",
            Self::Sleep => "Sleep",
            Self::Diaper => "Diaper",
            Self::Pump => "Pump",
            Self::Note => "Note",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Feed => "feed",
            Self::Sleep => "sleep",
            Self::Diaper => "diaper",
            Self::Pump => "pump",
            Self::Note => "note",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    #[default]
    Both,
}

impl Side {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Both => "Both",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "method",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Feed {
    Breast { side: Option<Side> },
    Bottle { amount_ml: Option<i32> },
    Formula { amount_ml: Option<i32> },
    Solid { food_desc: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "metadata",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Details {
    Feed {
        #[serde(flatten)]
        feed: Feed,
        notes: Option<String>,
    },
    Sleep {
        location: Option<String>,
        quality: Option<String>,
        notes: Option<String>,
    },
    Diaper {
        #[serde(default)]
        wet: bool,
        #[serde(default)]
        soiled: bool,
        color: Option<String>,
        notes: Option<String>,
    },
    Pump {
        #[serde(default)]
        side: Side,
        amount_ml: Option<i32>,
        notes: Option<String>,
    },
    Note {
        text: String,
    },
}

impl Details {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Feed { .. } => Kind::Feed,
            Self::Sleep { .. } => Kind::Sleep,
            Self::Diaper { .. } => Kind::Diaper,
            Self::Pump { .. } => Kind::Pump,
            Self::Note { .. } => Kind::Note,
        }
    }

    pub fn instant(&self) -> bool {
        matches!(
            self,
            Self::Diaper { .. }
                | Self::Note { .. }
                | Self::Feed {
                    feed: Feed::Solid { .. },
                    ..
                }
        )
    }

    pub fn takes_amount(&self) -> bool {
        matches!(
            self,
            Self::Pump { .. }
                | Self::Feed {
                    feed: Feed::Bottle { .. } | Feed::Formula { .. },
                    ..
                }
        )
    }

    pub fn amount(&self) -> Option<i32> {
        match self {
            Self::Pump { amount_ml, .. }
            | Self::Feed {
                feed: Feed::Bottle { amount_ml } | Feed::Formula { amount_ml },
                ..
            } => *amount_ml,
            _ => None,
        }
    }

    pub fn set_amount(&mut self, amount: Option<i32>) {
        match self {
            Self::Pump { amount_ml, .. }
            | Self::Feed {
                feed: Feed::Bottle { amount_ml } | Feed::Formula { amount_ml },
                ..
            } => *amount_ml = amount,
            _ => {}
        }
    }

    pub fn notes(&self) -> Option<&str> {
        match self {
            Self::Note { text } => Some(text.as_str()),
            Self::Diaper { notes, .. }
            | Self::Sleep { notes, .. }
            | Self::Feed { notes, .. }
            | Self::Pump { notes, .. } => notes.as_deref(),
        }
    }

    pub fn set_notes(&mut self, value: &str) {
        let value = value.trim();
        match self {
            Self::Note { text } => *text = value.to_owned(),
            Self::Diaper { notes, .. }
            | Self::Sleep { notes, .. }
            | Self::Feed { notes, .. }
            | Self::Pump { notes, .. } => *notes = (!value.is_empty()).then(|| value.to_owned()),
        }
    }

    pub fn summary(&self, prefs: &Preferences) -> String {
        let mut parts = vec![];
        match self {
            Self::Feed { feed, .. } => match feed {
                Feed::Breast { side } => {
                    parts.push("Breast".into());
                    if let Some(side) = side {
                        parts.push(side.label().into());
                    }
                }
                Feed::Bottle { .. } => parts.push("Bottle".into()),
                Feed::Formula { .. } => parts.push("Formula".into()),
                Feed::Solid { food_desc } => {
                    parts.push(food_desc.clone().unwrap_or_else(|| "Solid".into()))
                }
            },
            Self::Sleep {
                location, quality, ..
            } => {
                for item in [location, quality].into_iter().flatten() {
                    parts.push(capitalize(item));
                }
            }
            Self::Diaper {
                wet, soiled, color, ..
            } => {
                parts.push(
                    match (*wet, *soiled) {
                        (true, true) => "Wet + soiled",
                        (_, true) => "Soiled",
                        _ => "Wet",
                    }
                    .into(),
                );
                if let Some(color) = color {
                    parts.push(capitalize(color));
                }
            }
            Self::Pump { side, .. } => parts.push(side.label().into()),
            Self::Note { text } => parts.push(text.clone()),
        }
        if let Some(ml) = self.amount().filter(|ml| *ml > 0) {
            parts.push(prefs.volume(ml));
        }
        parts.join(" · ")
    }

    pub fn metadata(&self) -> Value {
        json!(self)["metadata"].take()
    }

    pub fn inferred(kind: Kind, events: &[Event]) -> Self {
        let recent = events
            .iter()
            .filter(|e| e.kind() == kind && !e.running())
            .take(5);
        match kind {
            Kind::Feed => {
                let mut feeds = 0;
                let mut bottles = 0;
                let mut breasts = 0;
                let mut last = None;
                let mut side = None;
                for event in recent {
                    feeds += 1;
                    if let Self::Feed { feed, .. } = &event.details {
                        match feed {
                            Feed::Breast { side: s } => {
                                breasts += 1;
                                side = side.or(*s);
                            }
                            Feed::Formula { .. } | Feed::Bottle { .. } => {
                                bottles += 1;
                                last.get_or_insert(matches!(feed, Feed::Formula { .. }));
                            }
                            Feed::Solid { .. } => {}
                        }
                    }
                }
                let feed = if bottles > breasts {
                    if last == Some(true) {
                        Feed::Formula { amount_ml: None }
                    } else {
                        Feed::Bottle { amount_ml: None }
                    }
                } else {
                    let next = if feeds == 0 || side.unwrap_or(Side::Left) != Side::Left {
                        Side::Left
                    } else {
                        Side::Right
                    };
                    Feed::Breast { side: Some(next) }
                };
                Self::Feed { feed, notes: None }
            }
            Kind::Diaper => {
                let count = recent.clone().count();
                let soiled = recent
                    .filter(|e| matches!(e.details, Self::Diaper { soiled: true, .. }))
                    .count()
                    > count / 2;
                Self::Diaper {
                    wet: true,
                    soiled,
                    color: None,
                    notes: None,
                }
            }
            Kind::Sleep => {
                let location = events
                    .iter()
                    .find_map(|event| match &event.details {
                        Self::Sleep { location, .. } => location.clone(),
                        _ => None,
                    })
                    .unwrap_or_else(|| "crib".into());
                Self::Sleep {
                    location: Some(location),
                    quality: None,
                    notes: None,
                }
            }
            Kind::Pump => Self::Pump {
                side: Side::Both,
                amount_ml: None,
                notes: None,
            },
            Kind::Note => Self::Note {
                text: String::new(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    #[serde(default)]
    pub paused: bool,
    pub version: Option<u32>,
    pub logged_by_id: Option<Id>,
    pub created_at: Option<Instant>,
    pub id: Id,
    pub baby_id: Id,
    pub started_at: Instant,
    pub ended_at: Option<Instant>,
    #[serde(flatten)]
    pub details: Details,
}

impl Event {
    pub fn kind(&self) -> Kind {
        self.details.kind()
    }
    pub fn running(&self) -> bool {
        self.effective_end().is_none()
    }

    pub fn active_timer(&self) -> bool {
        self.running() || (self.paused && !self.details.instant())
    }

    pub fn effective_end(&self) -> Option<Instant> {
        if self.details.instant() {
            Some(self.started_at)
        } else {
            self.ended_at
        }
    }

    pub fn end(&self, now: Instant) -> Instant {
        self.effective_end().unwrap_or(now)
    }

    pub fn duration_in(&self, from: Instant, until: Instant, now: Instant) -> TimeDelta {
        (self.end(now).min(until) - self.started_at.max(from)).max(TimeDelta::zero())
    }

    pub fn overlaps(&self, from: Instant, until: Instant, now: Instant) -> bool {
        self.started_at < until && (self.started_at >= from || self.end(now) > from)
    }

    pub fn recency(&self, now: Instant) -> String {
        recency(self.kind(), self.started_at, self.effective_end(), now)
    }

    pub fn description(&self, prefs: &Preferences) -> String {
        let mut parts = vec![self.details.summary(prefs)];
        if let Some(end) = self.effective_end().filter(|t| *t > self.started_at) {
            parts.push(duration(end - self.started_at));
        }
        if self.kind() != Kind::Note
            && let Some(notes) = self.details.notes()
        {
            parts.push(notes.into());
        }
        parts.retain(|p| !p.is_empty());
        parts.join(" · ")
    }
}

pub fn recency(kind: Kind, started: Instant, ended: Option<Instant>, now: Instant) -> String {
    let ago = |time: Instant| (now - time).num_minutes();
    match (kind, ended) {
        (Kind::Sleep, None) => "Asleep now".into(),
        (Kind::Sleep, Some(woke_at)) => match ago(woke_at) {
            ..=0 => "Just woke".into(),
            minutes => format!("Awake {}", duration(TimeDelta::minutes(minutes))),
        },
        (Kind::Pump, None) => "Pumping now".into(),
        (_, None) => "Feeding now".into(),
        _ => match ago(started) {
            ..=0 => "Just now".into(),
            minutes => format!("{} ago", duration(TimeDelta::minutes(minutes))),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Reminder {
    pub enabled: bool,
    pub minutes: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PushChoice {
    #[default]
    ServerDefault,
    Off,
    Firebase(String),
    Apple {
        relay: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub ounces: bool,
    pub imperial: bool,
    pub sound: bool,
    pub theme: Theme,
    pub night_mode: bool,
    pub reminders: HashMap<Id, HashMap<Kind, Reminder>>,
    pub station: bool,
    pub actions: Vec<Kind>,
    /// The running timers this device shows outside the app.
    pub timers: Vec<Kind>,
    /// Android only. iOS decides what its Lock Screen shows.
    pub lock_screen_details: bool,
    pub timer_status_bar: bool,
    /// This phone's choice for each baby. Missing means off and not yet asked.
    pub pin_partner_timers: HashMap<Id, bool>,
    /// Existing ntfy opt-ins keep their own distributor.
    pub partner_push: bool,
    pub push_choice: PushChoice,
}

pub const ML_PER_OZ: f64 = 29.5735;
pub const GRAMS_PER_OZ: f64 = 28.349523125;
pub const MM_PER_INCH: f64 = 25.4;

impl Default for Preferences {
    fn default() -> Self {
        let us = rune::system_languages()
            .first()
            .is_some_and(|l| l.starts_with("en-US"));
        Self {
            ounces: us,
            imperial: us,
            sound: false,
            theme: Theme::Auto,
            night_mode: false,
            reminders: HashMap::new(),
            station: false,
            actions: vec![Kind::Feed, Kind::Diaper, Kind::Sleep],
            timers: Kind::TIMED.to_vec(),
            lock_screen_details: false,
            timer_status_bar: true,
            pin_partner_timers: HashMap::new(),
            partner_push: false,
            push_choice: PushChoice::default(),
        }
    }
}

impl Preferences {
    pub fn appearance(&self) -> Theme {
        if self.night_mode {
            Theme::Dark
        } else {
            self.theme
        }
    }

    pub fn chime_enabled(&self) -> bool {
        self.sound && !self.night_mode
    }

    pub fn unit(&self) -> &'static str {
        if self.ounces { "oz" } else { "ml" }
    }
    pub fn display_ml(&self, ml: i32) -> String {
        if self.ounces {
            decimal(f64::from(ml) / ML_PER_OZ, 1)
        } else {
            ml.to_string()
        }
    }
    pub fn volume(&self, ml: i32) -> String {
        format!("{} {}", self.display_ml(ml), self.unit())
    }
    pub fn weight(&self, grams: i32) -> String {
        if self.imperial {
            let oz = (f64::from(grams) / GRAMS_PER_OZ).round() as i32;
            format!("{} lb {} oz", oz / 16, oz % 16)
        } else {
            format!("{} kg", decimal(f64::from(grams) / 1000., 3))
        }
    }
}

pub fn decimal(value: f64, precision: usize) -> String {
    format!("{value:.precision$}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

pub fn capitalize(label: &str) -> String {
    let mut chars = label.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().collect::<String>() + chars.as_str()
    })
}

pub fn local_day(time: Instant) -> Day {
    time.with_timezone(&Local).date_naive()
}

pub fn midnight(day: Day) -> Instant {
    // Some time zones advance their clocks at midnight. Use the first valid local minute.
    let start = day.and_hms_opt(0, 0, 0).unwrap();
    (0..=1440)
        .find_map(|m| {
            Local
                .from_local_datetime(&(start + TimeDelta::minutes(m)))
                .earliest()
        })
        .map_or_else(|| start.and_utc(), |t| t.to_utc())
}

pub fn clock(time: Instant) -> String {
    time.with_timezone(&Local).format("%-I:%M %p").to_string()
}

pub fn elapsed(span: TimeDelta) -> String {
    let s = span.num_seconds().max(0);
    if s < 3600 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

pub fn duration(span: TimeDelta) -> String {
    let m = (span.num_seconds().max(0) + 30) / 60;
    match (m / 60, m % 60) {
        (0, 0) => "<1m".to_string(),
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

pub fn day_label(day: Day, today: Day) -> String {
    match (today - day).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => day.format("%a, %b %-d").to_string(),
    }
}

pub fn count_label(count: impl Into<u64>, singular: &str, plural: &str) -> String {
    let n = count.into();
    format!("{n} {}", if n == 1 { singular } else { plural })
}

pub fn age(birth: Day, today: Day) -> String {
    let days = (today - birth).num_days().max(0) as u32;
    let elapsed = ((today.year() - birth.year()) * 12 + today.month0() as i32
        - birth.month0() as i32)
        .max(0) as u32;
    let birthday_pending = birth
        .checked_add_months(Months::new(elapsed))
        .is_some_and(|day| day > today);
    let months = elapsed.saturating_sub(u32::from(birthday_pending)).max(1);
    let span = match days {
        0..=6 => count_label(days, "day", "days"),
        7..=29 => count_label(days / 7, "week", "weeks"),
        _ if months < 12 => count_label(months, "month", "months"),
        _ if months.is_multiple_of(12) => count_label(months / 12, "year", "years"),
        _ => format!("{}y {}m", months / 12, months % 12),
    };
    format!("{span} old")
}

pub fn growth_age(days: i64) -> String {
    match days {
        ..=0 => "at birth".into(),
        1 => "1 day old".into(),
        2..=13 => format!("{days} days old"),
        14..=83 => format!("{} weeks old", days / 7),
        _ => format!("{} months old", (days as f64 / 30.4375).floor()),
    }
}

pub const DAYTIME: std::ops::Range<u32> = 7..20;

pub fn dark_mode(theme: Theme, now: Instant, system_dark: bool) -> bool {
    match theme {
        Theme::Auto => system_dark || !DAYTIME.contains(&now.with_timezone(&Local).hour()),
        Theme::Dark => true,
        Theme::Light => false,
    }
}

pub fn measurement_day(time: Instant) -> Day {
    if matches!(time.hour(), 0 | 12)
        && time.minute() == 0
        && time.second() == 0
        && time.nanosecond() == 0
    {
        time.date_naive()
    } else {
        local_day(time)
    }
}
