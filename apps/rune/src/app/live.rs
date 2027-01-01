use chrono::TimeDelta;
use rune::Tx;

use super::State;
use crate::{
    api::{Error, Observation, Observe, Reply, Request},
    journal::{RECENT_LIMIT, update_snapshot},
    model::{Event, Id, Instant},
};

#[derive(Default)]
pub(super) struct Live {
    ticket: Option<Id>,
    cursor: Option<Id>,
    reading: bool,
    retry_at: Option<Instant>,
    failures: u32,
    written: Vec<(Id, Id, Option<Event>)>,
}

impl Live {
    pub fn written(&mut self, baby: Id, id: Id, saved: Option<Event>) {
        if self.reading {
            self.written.push((baby, id, saved));
        }
    }

    pub fn profile_changed(&mut self) {
        if self.reading {
            *self = Self::default();
        }
    }

    fn failed(&mut self, now: Instant, error: &Error) {
        let seconds = if *error == Error::ServerOutdated {
            300
        } else {
            (1 << self.failures.min(5)).min(30)
        };
        *self = Self {
            failures: self.failures.saturating_add(1),
            retry_at: Some(now + TimeDelta::seconds(seconds)),
            ..Self::default()
        };
    }
}

impl State {
    pub fn network_changed(&mut self, online: bool) {
        self.disconnected = !online;
        self.live = Live::default();
        if online {
            self.wake_replay();
        } else {
            self.offline = true;
        }
    }

    fn can_observe(&self) -> bool {
        !self.disconnected
            && !self
                .current
                .iter()
                .chain(&self.requests)
                .any(Request::changes_session)
            && self.owner.as_ref().is_some_and(|owner| {
                owner.server.web == self.web
                    && self
                        .journal
                        .profile
                        .as_ref()
                        .is_some_and(|p| p.me.id == owner.user && p.my_household.is_some())
            })
    }

    // ntfy owns the background connection when registered. Otherwise keep
    // the same server wait while Android lets the app run off screen.
    pub(super) fn observation_enabled(&self, tx: &Tx) -> bool {
        let prefs = &self.journal.prefs;
        self.can_observe()
            && (tx.window_visible()
                || (self.os == crate::platform::Os::Android
                    && self.timers_allowed == Some(true)
                    && (!prefs.partner_push || self.push_status != "ready")
                    && !prefs.station
                    && !prefs.timers.is_empty()))
    }

    pub(super) fn observe_household(&mut self, tx: &mut Tx) {
        if !self.observation_enabled(tx) {
            self.live = Live::default();
            return;
        }
        let (Some(engine), Some(owner)) = (&self.engine, &self.owner) else {
            return;
        };
        if self.live.ticket.is_some() {
            return;
        }
        if let Some(at) = self.live.retry_at
            && self.now < at
        {
            if let Ok(wait) = (at - self.now).to_std() {
                tx.wake_after(wait);
            }
            return;
        }
        let ticket = Id::new_v4();
        self.live.ticket = Some(ticket);
        let job = if self.live.reading {
            Observe::Read(self.journal.selected)
        } else {
            Observe::Wait(self.live.cursor)
        };
        engine.observe(ticket, owner.clone(), job);
    }

    pub(super) fn observed(
        &mut self,
        ticket: Id,
        result: Result<Observation, Error>,
        tx: &mut Tx,
    ) -> bool {
        if self.live.ticket != Some(ticket) || !self.can_observe() {
            return false;
        }
        self.live.ticket = None;
        match result {
            Err(error) => {
                self.live.failed(self.now, &error);
                if matches!(error, Error::Expired | Error::Unauthorized) {
                    self.enqueue(Request::Profile);
                }
                false
            }
            Ok(Observation::Revision(cursor)) => {
                self.live.reading = cursor.is_none() || cursor != self.live.cursor;
                self.live.cursor = cursor;
                false
            }
            Ok(Observation::Snapshot(profile, recent)) => {
                if self.owner.as_ref().is_none_or(|o| o.user != profile.me.id) {
                    self.live.failed(self.now, &Error::Expired);
                    return false;
                }
                self.live.reading = false;
                self.live.failures = 0;
                self.live.retry_at = None;
                self.read_superseded |= matches!(
                    self.current,
                    Some(Request::Profile | Request::Recent(_) | Request::Range { .. })
                );
                let mut changed = self.respond(Request::Profile, Reply::Profile(profile), tx);
                for (baby, mut rows) in recent {
                    for (target, id, saved) in &self.live.written {
                        if *target == baby {
                            update_snapshot(&mut rows, *id, saved.clone());
                        }
                    }
                    let mut index = 0;
                    rows.retain(|row| {
                        index += 1;
                        index <= RECENT_LIMIT || row.active_timer()
                    });
                    changed |= self.respond(Request::Recent(baby), Reply::Events(rows), tx);
                }
                self.live.written.clear();
                changed
            }
        }
    }
}

#[cfg(all(test, feature = "live-tests", not(target_arch = "wasm32")))]
#[path = "caregiver_live_tests.rs"]
mod caregiver_live_tests;

#[cfg(test)]
#[path = "observation_tests.rs"]
mod observation_tests;
