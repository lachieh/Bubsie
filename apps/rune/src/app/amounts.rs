use chrono::TimeDelta;

use super::{Page, State};
use crate::{
    forms::Fields,
    journal::Change,
    model::{Event, Id, Kind, Preferences, decimal},
};

// The feed and pump prompts can be visible together on a station. Neither
// shares the draft of an entry being edited in a sheet above them.
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub enum Prompt {
    FinishedFeed,
    Timer(Kind, Id),
}

impl Prompt {
    fn kind(self) -> Kind {
        match self {
            Self::FinishedFeed => Kind::Feed,
            Self::Timer(kind, _) => kind,
        }
    }
}

pub struct AmountDraft {
    pub fields: Fields,
    pub picker: bool,
    pub prefs: Preferences,
}

impl AmountDraft {
    pub fn new(prefs: &Preferences, kind: Kind, events: &[Event]) -> Self {
        let last = events
            .iter()
            .filter(|e| e.kind() == kind)
            .find_map(|e| e.details.amount().filter(|v| *v > 0));
        let mut fields = Fields::default();
        fields.set_amount(prefs, last);
        Self {
            fields,
            prefs: prefs.clone(),
            picker: false,
        }
    }

    pub fn volume_unit(&mut self, ounces: bool) -> Result<(), &'static str> {
        if self.prefs.ounces != ounces {
            let ml = self.fields.amount(&self.prefs)?;
            self.prefs.ounces = ounces;
            self.fields.set_amount(&self.prefs, ml);
        }
        Ok(())
    }
}

impl State {
    pub fn editing_amount(&self) -> bool {
        self.amounts
            .values()
            .any(|draft| draft.picker && draft.fields.read("amount").focused)
    }

    pub fn draft(&self, key: Prompt) -> Option<&AmountDraft> {
        self.amounts.get(&key)
    }

    pub fn draft_mut(&mut self, key: Prompt) -> &mut AmountDraft {
        if !self.amounts.contains_key(&key) {
            if let Prompt::Timer(kind, _) = key {
                self.amounts
                    .retain(|k, _| !matches!(k, Prompt::Timer(other, _) if *other == kind));
            }
            let draft = AmountDraft::new(&self.journal.prefs, key.kind(), &self.events());
            self.amounts.insert(key, draft);
        }
        self.amounts.get_mut(&key).unwrap()
    }

    pub fn awaiting_amount(&self, kind: Kind, events: &[Event]) -> Option<Id> {
        let recent = self.now - TimeDelta::minutes(15)..=self.now;
        let finished = self
            .finished
            .filter(|(_, at)| recent.contains(at))
            .map(|(id, _)| id);
        events
            .iter()
            .filter(|e| {
                e.kind() == kind
                    && e.details.takes_amount()
                    && !e.paused
                    && e.details.amount().is_none()
                    && e.ended_at.is_some_and(|end| {
                        end > e.started_at && (recent.contains(&end) || finished == Some(e.id))
                    })
                    && !self.journal.skipped_amounts.contains(&e.id)
            })
            .max_by_key(|e| (finished == Some(e.id), e.ended_at))
            .map(|e| e.id)
    }

    pub fn dismiss_amount(&mut self, id: Id) {
        self.amounts
            .retain(|key, _| !matches!(key, Prompt::Timer(_, other) if *other == id));
        self.journal.skipped_amounts.insert(0, id);
        self.journal.skipped_amounts.truncate(30);
        self.persist();
        self.confirm_timer(id);
    }

    pub fn complete_amount(&mut self, key: Prompt, skip: bool) {
        let amount = if skip {
            None
        } else {
            let draft = self.draft_mut(key);
            match draft.fields.amount(&draft.prefs) {
                Ok(Some(ml)) => Some(ml),
                _ => {
                    self.warn("Enter an amount or choose Skip.");
                    return;
                }
            }
        };
        self.error = None;
        match key {
            Prompt::FinishedFeed if self.page == Page::Entry && self.entry.asking_amount() => {
                self.fields.set_amount(&self.journal.prefs, amount);
                self.save_entry();
            }
            Prompt::FinishedFeed => {}
            Prompt::Timer(kind, id) => {
                let events = self.events();
                if self.awaiting_amount(kind, &events) != Some(id) {
                    self.warn("This amount is no longer needed. Check the entry in History.");
                    return;
                }
                if amount.is_some() {
                    if self.blocked(id) {
                        return;
                    }
                    let Some(before) = events.into_iter().find(|event| event.id == id) else {
                        return;
                    };
                    let mut after = before.clone();
                    after.details.set_amount(amount);
                    self.journal.queue(Change::Edit { before, after }, self.now);
                }
                self.dismiss_amount(id);
            }
        }
    }

    pub fn slide_amount(&mut self, prompt: Option<Prompt>, value: f64) {
        let fields = match prompt {
            None => {
                self.entry.amount_picker = false;
                &mut self.fields
            }
            Some(key) => {
                let draft = self.draft_mut(key);
                draft.picker = false;
                &mut draft.fields
            }
        };
        fields.set(
            "amount",
            if value > 0. {
                decimal(value, 1)
            } else {
                String::new()
            },
        );
        self.error = None;
    }
}
