use super::State;
use crate::{
    forms::{Edge, When, parse_date},
    model::Day,
    platform,
};
use chrono::NaiveTime;

// Keep the other half of a relative timestamp as it was when the picker
// opened. Cancelling leaves the slider relative, even across midnight.
#[derive(Clone, Copy)]
pub enum Picker {
    Day,
    EntryDate(Edge, NaiveTime),
    EntryTime(Edge, Day),
}

impl Picker {
    pub fn key(self) -> &'static str {
        match self {
            Self::Day => "date",
            Self::EntryDate(edge, _) => edge.keys().0,
            Self::EntryTime(edge, _) => edge.keys().1,
        }
    }

    pub fn is_time(self) -> bool {
        matches!(self, Self::EntryTime(..))
    }
}

impl State {
    pub fn pick(&mut self, picker: Picker, label: &str, value: &str) {
        let id = platform::next_prompt();
        self.picker = Some((id, picker));
        let max = (!picker.is_time()).then(|| self.today().to_string());
        if let Some(engine) = &self.engine
            && platform::pick(id, label, value, max.as_deref(), engine.inbox.clone()).is_none()
        {
            self.picker = None;
            self.warn("Couldn’t open the picker. Try again.");
        }
    }

    pub(crate) fn picked(&mut self, id: i64, value: Option<String>) {
        let Some((_, picker)) = self.picker.take_if(|(request, _)| *request == id) else {
            return;
        };
        let Some(value) = value else { return };
        let (edge, date, time) = match picker {
            Picker::EntryTime(edge, date) => {
                let Ok(time) = NaiveTime::parse_from_str(&value, "%H:%M") else {
                    self.warn("Choose a valid time.");
                    return;
                };
                (edge, date, time)
            }
            Picker::Day | Picker::EntryDate(..) => {
                let Ok(date) = parse_date(&value) else {
                    self.warn("Choose a valid date.");
                    return;
                };
                if date > self.today() {
                    self.warn("Choose today or an earlier date.");
                    return;
                }
                let Picker::EntryDate(edge, time) = picker else {
                    self.fields.set("date", value);
                    self.error = None;
                    return;
                };
                (edge, date, time)
            }
        };
        self.set_when(edge, When::Exact);
        let (day, clock) = edge.keys();
        self.fields.set(day, date.to_string());
        self.fields.set(clock, time.format("%H:%M").to_string());
    }
}
