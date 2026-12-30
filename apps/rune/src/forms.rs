use std::collections::HashMap;

use chrono::{Datelike, Local, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use rune::TextEdit;
use serde_json::{Value, json};

use crate::model::{
    Baby, Day, Details, Event, Feed, GRAMS_PER_OZ, Id, Instant, Kind, ML_PER_OZ, MM_PER_INCH,
    Measurement, Preferences, decimal, measurement_day,
};

type Checked<T> = Result<T, &'static str>;

fn compact_code(value: &str) -> String {
    value.replace(|c: char| c == '-' || c.is_whitespace(), "")
}

pub fn invite_code(value: &str) -> Option<String> {
    let code = compact_code(value);
    (code.len() == 8 && code.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| code.to_ascii_lowercase())
}

pub fn device_code(value: &str) -> Option<String> {
    let code = compact_code(value).to_ascii_uppercase();
    (code.len() == 8
        && code
            .chars()
            .all(|c| "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(c)))
    .then_some(code)
}

pub fn parse_date(value: &str) -> Checked<Day> {
    value
        .parse::<Day>()
        .ok()
        .filter(|day| day.year() > 0 && day.to_string() == value && value.len() == 10)
        .ok_or("Choose a valid date.")
}

#[derive(Default)]
pub struct BabySetup {
    pub expanded: bool,
    pub gender_menu: bool,
    pub grams: bool,
}

#[derive(Default)]
pub struct Fields {
    edits: HashMap<&'static str, TextEdit>,
    empty: TextEdit,
    pub setup: Option<BabySetup>,
}

impl Fields {
    pub fn edit(&mut self, key: &'static str) -> &mut TextEdit {
        self.edits.entry(key).or_default()
    }

    pub fn read(&self, key: &str) -> &TextEdit {
        self.edits.get(key).unwrap_or(&self.empty)
    }

    pub fn get(&self, key: &str) -> &str {
        self.read(key).text.trim()
    }

    pub fn optional(&self, key: &str) -> Option<String> {
        let value = self.get(key);
        (!value.is_empty()).then(|| value.to_owned())
    }

    pub fn set(&mut self, key: &'static str, value: impl Into<String>) {
        self.edits.insert(key, TextEdit::new(value));
    }

    pub fn date(&self, key: &str, today: Day) -> Checked<Day> {
        let day = parse_date(self.get(key))?;
        if day > today {
            return Err("Choose today or an earlier date.");
        }
        Ok(day)
    }

    pub fn number(&self, key: &str) -> Checked<Option<f64>> {
        let value = self.get(key);
        if value.is_empty() {
            return Ok(None);
        }
        let n = value
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| "Enter a number using digits.")?;
        if !n.is_finite() || n < 0. {
            return Err("Enter a positive number.");
        }
        Ok(Some(n))
    }

    fn scaled(&self, key: &str, factor: f64) -> Checked<Option<i32>> {
        self.number(key)?.map(|n| positive(n * factor)).transpose()
    }

    pub fn amount(&self, prefs: &Preferences) -> Checked<Option<i32>> {
        self.scaled("amount", if prefs.ounces { ML_PER_OZ } else { 1. })
    }

    pub fn set_amount(&mut self, prefs: &Preferences, amount: Option<i32>) {
        self.set(
            "amount",
            amount
                .map(|ml| {
                    let display = prefs.display_ml(ml);
                    // Keep an extra decimal only when a one-decimal display would
                    // change the underlying measurement on the next unit switch.
                    if prefs.ounces
                        && display
                            .parse::<f64>()
                            .is_ok_and(|n| (n * ML_PER_OZ).round() as i32 != ml)
                    {
                        decimal(f64::from(ml) / ML_PER_OZ, 2)
                    } else {
                        display
                    }
                })
                .unwrap_or_default(),
        );
    }

    fn set_weight(&mut self, grams: Option<i32>, imperial: bool) {
        if imperial {
            let total = grams.map(|g| (f64::from(g) / GRAMS_PER_OZ * 100.).round() / 100.);
            self.set(
                "weight",
                total
                    .map(|v| ((v / 16.).floor() as i32).to_string())
                    .unwrap_or_default(),
            );
            self.set(
                "weightOz",
                total.map(|v| decimal(v % 16., 2)).unwrap_or_default(),
            );
        } else {
            self.set(
                "weight",
                grams
                    .map(|g| decimal(f64::from(g) / 1000., 3))
                    .unwrap_or_default(),
            );
        }
    }

    fn weight(&self, imperial: bool) -> Checked<Option<i32>> {
        if !imperial {
            return self.scaled("weight", 1000.);
        }
        let lb = self.number("weight")?;
        let oz = self.number("weightOz")?;
        if lb.is_none() && oz.is_none() {
            return Ok(None);
        }
        positive((lb.unwrap_or(0.) * 16. + oz.unwrap_or(0.)) * GRAMS_PER_OZ).map(Some)
    }

    pub fn convert_units(&mut self, imperial: bool) -> Checked<()> {
        let weight = self.weight(!imperial)?;
        let (old, new) = if imperial {
            (10., MM_PER_INCH)
        } else {
            (MM_PER_INCH, 10.)
        };
        let length = self.scaled("length", old)?;
        let head = self.scaled("head", old)?;
        self.set_weight(weight, imperial);
        for (key, mm) in [("length", length), ("head", head)] {
            self.set(
                key,
                mm.map(|v| decimal(f64::from(v) / new, 2))
                    .unwrap_or_default(),
            );
        }
        Ok(())
    }

    pub fn load_baby(&mut self, baby: Option<&Baby>, today: Day, imperial: bool) {
        self.setup = None;
        self.set("length", "");
        self.set("head", "");
        self.set("partner", "");
        self.set("name", baby.map_or("", |b| b.name.as_str()));
        self.set("date", baby.map_or(today, |b| b.birth_date).to_string());
        self.set(
            "gender",
            baby.and_then(|b| b.gender.as_deref()).unwrap_or_default(),
        );
        self.set_weight(baby.and_then(|b| b.birth_weight_g), imperial);
    }

    pub fn start_setup(&mut self, today: Day) {
        self.load_baby(None, today, true);
        self.set("date", "");
        self.setup = Some(BabySetup::default());
    }

    fn birth_weight(&self, imperial: bool) -> Checked<Option<i32>> {
        match &self.setup {
            Some(setup) if setup.grams => self.scaled("weight", 1.),
            Some(_) => self.weight(true),
            None => self.weight(imperial),
        }
    }

    pub fn setup_unit(&mut self, grams: bool) -> Checked<()> {
        if self.setup.as_ref().is_none_or(|mode| mode.grams == grams) {
            return Ok(());
        }
        let value = self.birth_weight(true)?;
        if grams {
            self.set("weight", value.map(|n| n.to_string()).unwrap_or_default());
        } else {
            self.set_weight(value, true);
        }
        if let Some(setup) = &mut self.setup {
            setup.grams = grams;
        }
        Ok(())
    }

    pub fn baby(&self, id: Option<Id>, today: Day, imperial: bool) -> Checked<Value> {
        let name = self.get("name");
        if name.is_empty() {
            return Err("Add your baby’s name.");
        }
        Ok(json!({
            "id": id, "name": name, "birthDate": self.date("date",today)?,
            "birthWeightG": self.birth_weight(imperial)?, "gender": self.optional("gender")
        }))
    }

    pub fn load_measurement(&mut self, item: Option<&Measurement>, today: Day, imperial: bool) {
        self.setup = None;
        self.set(
            "date",
            item.map_or(today, |m| measurement_day(m.measured_at))
                .to_string(),
        );
        self.set_weight(item.and_then(|m| m.weight_g), imperial);
        let convert =
            |mm: i32| decimal(f64::from(mm) / if imperial { MM_PER_INCH } else { 10. }, 2);
        self.set(
            "length",
            item.and_then(|m| m.length_mm)
                .map(convert)
                .unwrap_or_default(),
        );
        self.set(
            "head",
            item.and_then(|m| m.head_mm)
                .map(convert)
                .unwrap_or_default(),
        );
        self.set(
            "notes",
            item.and_then(|m| m.notes.as_deref()).unwrap_or_default(),
        );
    }

    pub fn measurement(
        &self,
        id: Option<Id>,
        baby: Id,
        today: Day,
        imperial: bool,
    ) -> Checked<Value> {
        let date = self
            .date("date", today)?
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc();
        let factor = if imperial { MM_PER_INCH } else { 10. };
        let weight = self.weight(imperial)?;
        let length = self.scaled("length", factor)?;
        let head = self.scaled("head", factor)?;
        if weight.is_none() && length.is_none() && head.is_none() {
            return Err("Add a weight, length or head circumference.");
        }
        Ok(json!({
            "id": id, "babyId": baby, "measuredAt": date, "weightG": weight,
            "lengthMm": length, "headMm": head, "notes": self.optional("notes")
        }))
    }
}

fn positive(value: f64) -> Checked<i32> {
    if !(1.0..=f64::from(i32::MAX)).contains(&value.round()) {
        return Err("Check the amount and unit, then try again.");
    }
    Ok(value.round() as i32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Ago(i64),
    Exact,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

impl Edge {
    pub fn keys(self) -> (&'static str, &'static str) {
        match self {
            Self::Start => ("startDate", "startTime"),
            Self::End => ("endDate", "endTime"),
        }
    }

    pub fn fill(self, fields: &mut Fields, time: Instant) {
        let (date, clock) = self.keys();
        let local = time.with_timezone(&Local);
        fields.set(date, local.format("%Y-%m-%d").to_string());
        fields.set(clock, local.format("%H:%M").to_string());
    }

    fn local(self, fields: &Fields) -> Checked<NaiveDateTime> {
        let (date, clock) = self.keys();
        let day = parse_date(fields.get(date))?;
        let time = NaiveTime::parse_from_str(fields.get(clock), "%H:%M")
            .map_err(|_| "Choose a valid time.")?;
        Ok(day.and_time(time))
    }

    fn parse(self, fields: &Fields, original: Option<Instant>) -> Checked<Instant> {
        let local = self.local(fields)?;
        // A minute-resolution editor must not round untouched seconds or move
        // an event from the second occurrence of a repeated hour to the first.
        if let Some(at) = original {
            let diff = at.with_timezone(&Local).naive_local() - local;
            if diff >= TimeDelta::zero() && diff < TimeDelta::minutes(1) {
                return Ok(at);
            }
        }
        Local
            .from_local_datetime(&local)
            .earliest()
            .map(|t| t.to_utc())
            .ok_or("That local time doesn’t exist. Pick another time.")
    }
}

pub struct Entry {
    pub original: Option<Event>,
    pub details: Details,
    pub start: When,
    pub end: When,
    pub running: bool,
    pub quick: bool,
    pub start_picker: bool,
    pub end_picker: bool,
    pub amount_picker: bool,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            original: None,
            details: Details::inferred(Kind::Feed, &[]),
            start: When::Ago(15),
            end: When::Ago(0),
            running: false,
            quick: false,
            start_picker: false,
            end_picker: false,
            amount_picker: false,
        }
    }
}

fn recorded_end(event: &Event, now: Instant) -> Instant {
    event.ended_at.unwrap_or_else(|| event.end(now))
}

impl Entry {
    pub fn asking_amount(&self) -> bool {
        self.quick && !self.running && self.details.takes_amount()
    }

    pub fn new(details: Details, quick: bool) -> Self {
        let running = quick && !details.instant();
        Self {
            details,
            quick,
            running,
            start: When::Ago(if quick { 0 } else { 15 }),
            ..Default::default()
        }
    }

    pub fn existing(event: Event) -> Self {
        Self {
            details: event.details.clone(),
            start: When::Exact,
            end: if event.running() {
                When::Ago(0)
            } else {
                When::Exact
            },
            running: event.running(),
            original: Some(event),
            ..Self::default()
        }
    }

    pub fn load(&self, fields: &mut Fields, prefs: &Preferences, now: Instant) {
        fields.set("notes", self.details.notes().unwrap_or_default());
        let food = match &self.details {
            Details::Feed {
                feed: Feed::Solid { food_desc },
                ..
            } => food_desc.as_deref(),
            _ => None,
        };
        fields.set("food", food.unwrap_or_default());
        fields.set_amount(prefs, self.details.amount());
        let start = self.original.as_ref().map_or(now, |e| e.started_at);
        Edge::Start.fill(fields, start);
        let end = self.original.as_ref().map_or(now, |e| recorded_end(e, now));
        Edge::End.fill(fields, end);
    }

    // The manual form shares its “Time” choice with “Ended”. A quick log
    // and an existing instant record each have just their start timestamp.
    pub fn instant_edge(&self) -> Edge {
        if self.quick || self.original.is_some() {
            Edge::Start
        } else {
            Edge::End
        }
    }

    pub fn when(&self, edge: Edge) -> When {
        match edge {
            Edge::Start => self.start,
            Edge::End => self.end,
        }
    }

    // Show both components even when the combination is invalid, e.g. during
    // the spring clock change. The caregiver can then correct either one.
    pub fn picker_time(&self, edge: Edge, fields: &Fields, now: Instant) -> NaiveDateTime {
        match self.when(edge) {
            When::Ago(minutes) => (now - TimeDelta::minutes(minutes))
                .with_timezone(&Local)
                .naive_local(),
            When::Exact => edge
                .local(fields)
                .unwrap_or_else(|_| now.with_timezone(&Local).naive_local()),
        }
    }

    pub fn time(&self, edge: Edge, fields: &Fields, now: Instant) -> Checked<Instant> {
        let time = match self.when(edge) {
            When::Ago(minutes) => now - TimeDelta::minutes(minutes),
            When::Exact => edge.parse(
                fields,
                self.original.as_ref().and_then(|e| match edge {
                    Edge::Start => Some(e.started_at),
                    Edge::End => e.ended_at,
                }),
            )?,
        };
        if time > now + TimeDelta::minutes(1) {
            return Err("That time hasn’t happened yet.");
        }
        Ok(time)
    }

    fn timing(&self, fields: &Fields, now: Instant) -> Checked<(Instant, Option<Instant>)> {
        // Metadata edits must not normalize legacy timestamps or end a timer.
        // Only revalidate the interval when the caregiver changes a time.
        if let Some(old) = &self.original
            && self.running == old.running()
            && self.start == When::Exact
            && Edge::Start.parse(fields, Some(old.started_at)) == Ok(old.started_at)
            && (self.running
                || (self.end == When::Exact
                    && Edge::End.parse(fields, Some(recorded_end(old, now)))
                        == Ok(recorded_end(old, now))))
        {
            return Ok((old.started_at, old.ended_at));
        }
        if self.details.instant() || (self.quick && !self.running) {
            let at = self.time(self.instant_edge(), fields, now)?;
            return Ok((at, Some(at)));
        }
        let start = self.time(Edge::Start, fields, now)?;
        if self.running {
            if self.original.as_ref().is_some_and(|event| !event.running()) {
                return Err("A finished entry can’t be turned back into a timer.");
            }
            return Ok((start, None));
        }
        let end = self.time(Edge::End, fields, now)?;
        if start >= end {
            return Err("Choose a start before the end.");
        }
        Ok((start, Some(end)))
    }

    pub fn build(
        &self,
        baby_id: Id,
        fields: &Fields,
        prefs: &Preferences,
        now: Instant,
    ) -> Checked<Event> {
        let mut details = self.details.clone();
        details.set_notes(fields.get("notes"));
        match &mut details {
            Details::Note { text } if text.is_empty() => return Err("Write a note to save."),
            Details::Diaper {
                wet: false,
                soiled: false,
                ..
            } => return Err("Choose wet, soiled or both."),
            Details::Feed {
                feed: Feed::Solid { food_desc },
                ..
            } => *food_desc = fields.optional("food"),
            _ => {}
        }
        if details.takes_amount() {
            let existing = self.original.as_ref().and_then(|e| e.details.amount());
            let amount = match existing {
                Some(ml) if prefs.display_ml(ml) == fields.get("amount") => Some(ml),
                _ => fields.amount(prefs)?,
            };
            details.set_amount(amount);
        }
        let (start, end) = self.timing(fields, now)?;
        Ok(Event {
            paused: self.original.as_ref().is_some_and(|e| e.paused) && !details.instant(),
            version: self.original.as_ref().and_then(|e| e.version),
            logged_by_id: self.original.as_ref().and_then(|e| e.logged_by_id),
            created_at: self.original.as_ref().and_then(|e| e.created_at),
            id: self.original.as_ref().map_or_else(Id::new_v4, |e| e.id),
            baby_id,
            started_at: start,
            ended_at: end,
            details,
        })
    }
}
