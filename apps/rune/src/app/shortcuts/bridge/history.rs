//! A history read belongs to one pending voice command. It never replaces the
//! recent journal or the date range currently being viewed in the app.
use super::{Command, DENIED, Event, Id, State, update_reads};
use crate::{api::Request, assistant::history::Lookup};

const FAILED: &str = "I couldn’t verify the full history. Reconnect and ask again.";

#[derive(Default)]
pub(super) struct Read {
    lookup: Option<Lookup>,
    page: Option<Vec<Event>>,
    answer: Option<String>,
}

impl Read {
    pub(super) fn result(&self) -> String {
        self.answer.clone().unwrap_or_else(|| FAILED.into())
    }

    fn advance(&mut self, value: &str, s: &mut State, ticket: u64) -> Result<bool, &'static str> {
        let baby = s.baby().ok_or(DENIED)?;
        let profile = s.journal.profile.as_ref().ok_or(DENIED)?;
        if let Some(lookup) = &mut self.lookup {
            let page = self.page.take().ok_or(FAILED)?;
            if page.iter().any(|event| event.baby_id != baby.id) {
                return Err(DENIED);
            }
            let visible = s.journal.visible(baby.id, &page);
            if !lookup.expand(&page, &visible)? {
                self.answer = Some(
                    lookup
                        .answer(baby, &visible, profile.me.id, s.journal.prefs.ounces)?
                        .to_string(),
                );
                return Ok(false);
            }
        } else {
            self.lookup = Some(Lookup::parse(value, s.now)?);
        }
        s.enqueue(Request::VoiceHistory {
            ticket,
            baby: baby.id,
            user: profile.me.id,
            household: profile.my_household.as_ref().ok_or(DENIED)?.id,
            source: self.lookup.as_ref().ok_or(FAILED)?.source,
        });
        Ok(true)
    }
}

pub(super) fn waiting(command: &mut Command, s: &mut State) -> bool {
    if s.current
        .iter()
        .chain(&s.requests)
        .any(|r| matches!(r, Request::VoiceHistory { ticket, .. } if *ticket == command.id))
    {
        return true;
    }
    let Some(voice) = &command.voice else {
        return false;
    };
    if voice.android_guard.is_none() || voice.authorize(command, s).is_err() {
        return false;
    }
    let history = &mut command.voice.as_mut().unwrap().history;
    match history.advance(&command.value, s, command.id) {
        Ok(wait) => wait,
        Err(error) => {
            history.answer = Some(error.to_owned());
            false
        }
    }
}

// A write or poll may have delayed dispatch until after dismissal or a lock.
pub(in crate::app) fn active(ticket: u64, s: &State) -> bool {
    super::REQUESTS.lock().unwrap().iter().any(|command| {
        command.id == ticket
            && command.action == "lookup"
            && command
                .voice
                .as_ref()
                .is_some_and(|v| v.android_guard.is_some() && v.authorize(command, s).is_ok())
    })
}

pub(in crate::app) fn received(ticket: u64, baby: Id, events: Vec<Event>) {
    let mut page = Some(events);
    update_reads(|command| {
        if command.id == ticket
            && command.selected == Some(baby)
            && let Some(voice) = &mut command.voice
        {
            voice.history.page = page.take();
        }
    });
}
