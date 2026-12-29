use super::State;
#[cfg(any(target_os = "android", test))]
use crate::journal::Change;
use crate::model::{Baby, Details, Event, Feed, Id, Kind, Side, elapsed};
#[cfg(any(target_os = "android", test))]
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

fn side(details: &Details) -> Option<Side> {
    match details {
        Details::Feed {
            feed: Feed::Breast { side },
            ..
        } => Some(side.unwrap_or(Side::Both)),
        Details::Pump { side, .. } => Some(*side),
        _ => None,
    }
}

impl State {
    // A notification or tile may survive a change of server, user or baby.
    pub(super) fn control_scope(&self, id: Id) -> Option<String> {
        let owner = self.owner.as_ref()?;
        let mut hash = DefaultHasher::new();
        (owner.user, &owner.server.web, &owner.server.api, id).hash(&mut hash);
        Some(format!("{:x}", hash.finish()))
    }

    fn scope(&self, baby: &Baby) -> Option<String> {
        let owner = self.owner.as_ref()?;
        if !self.journal.recent.contains_key(&baby.id)
            || self.unsaved
            || owner.server.web != self.web
            || self.journal.profile.as_ref()?.me.id != owner.user
        {
            return None;
        }
        self.control_scope(baby.id)
    }

    fn timer(&self, events: &[Event], kind: Kind) -> Option<Event> {
        events
            .iter()
            .find(|e| e.kind() == kind && e.running())
            .or_else(|| {
                events.iter().find(|e| e.kind() == kind).filter(|e| {
                    !e.details.instant()
                        && self.journal.paused.contains(&e.id)
                        && !self.journal.blocked(e.id)
                })
            })
            .cloned()
    }

    pub(crate) fn controls(&self) -> Value {
        let Some(profile) = &self.journal.profile else {
            return json!({"replayPending": self.replay_pending()});
        };
        let mut data = json!({"multiple":profile.my_babies.len()>1,"timers":{}});
        for baby in &profile.my_babies {
            let Some(scope) = self.scope(baby) else {
                continue;
            };
            let selected = self.journal.selected == Some(baby.id) && self.ready();
            if selected {
                data["baby"] = json!(baby.name);
                data["scope"] = json!(scope);
            }
            let events = self
                .journal
                .visible(baby.id, &self.journal.recent[&baby.id]);
            for kind in [Kind::Sleep, Kind::Feed, Kind::Pump, Kind::Diaper] {
                let key = kind.key();
                let prefix = format!("{scope}/{key}");
                if kind != Kind::Diaper
                    && let Some(e) = self.timer(&events, kind)
                {
                    let paused = !e.running();
                    let action = format!(
                        "{prefix}/{}/{}",
                        e.id,
                        if paused { "paused" } else { "live" }
                    );
                    let timer = json!({"baby":baby.name,"title":kind.label(),"start":e.started_at.timestamp_millis(),
                    "side":side(&e.details).map(Side::label),
                    "elapsed":e.ended_at.map(|end|elapsed(end-e.started_at)),
                    "finish":format!("{action}/finish"),
                    "toggle":format!("{action}/{}", if paused {"resume"} else {"pause"}),
                    "switch": (side(&e.details).is_some() && !paused).then(||format!("{action}/switch"))});
                    data["timers"][&prefix] = timer.clone();
                    if selected {
                        data[key] = timer;
                    }
                } else if selected && kind != Kind::Pump {
                    let last = events
                        .iter()
                        .find(|e| e.kind() == kind)
                        .map(|e| e.id)
                        .unwrap_or_default();
                    data[key] = json!({"create":format!("{prefix}/{last}/create")});
                }
            }
        }
        data["replayPending"] = json!(self.replay_pending());
        data
    }

    /// The controls Android draws. `control` still accepts commands for a hidden
    /// timer, so a tap that raced with the setting is not lost.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn shown_controls(&self) -> Value {
        let prefs = &self.journal.prefs;
        let mut data = self.controls();
        if let Some(timers) = data.get_mut("timers").and_then(Value::as_object_mut) {
            timers.retain(|key, _| {
                prefs
                    .timers
                    .iter()
                    .any(|kind| key.rsplit('/').next() == Some(kind.key()))
            });
        }
        data["lockScreenDetails"] = json!(prefs.lock_screen_details);
        data
    }

    #[cfg(any(target_os = "android", test))]
    pub(crate) fn control(&mut self, command: &str) -> bool {
        if command == "replay" {
            self.wake_replay();
            return true;
        }
        let data = self.controls();
        let command = if let Some(stop) = command.strip_prefix("selected/") {
            if data["sleep"]["finish"].as_str() != Some(stop) {
                return false;
            }
            stop
        } else {
            command
        };
        for kind in [Kind::Sleep, Kind::Feed, Kind::Pump, Kind::Diaper] {
            if data[kind.key()]["create"].as_str() == Some(command) {
                let events = self.events();
                if events
                    .iter()
                    .any(|e| e.kind() == kind && self.now - e.end(self.now) < TimeDelta::seconds(3))
                {
                    return false;
                }
                let details = match kind {
                    Kind::Diaper => Details::inferred(kind, &[]),
                    Kind::Feed => Details::inferred(
                        kind,
                        &events
                            .into_iter()
                            .filter(|e| {
                                matches!(
                                    e.details,
                                    Details::Feed {
                                        feed: Feed::Breast { .. },
                                        ..
                                    }
                                )
                            })
                            .collect::<Vec<_>>(),
                    ),
                    _ => Details::inferred(kind, &events),
                };
                return self.start_segment(details);
            }
        }
        let Some(timers) = data["timers"].as_object() else {
            return false;
        };
        for timer in timers.values() {
            let Some(op) = ["finish", "toggle", "switch"]
                .into_iter()
                .find(|key| timer[*key].as_str() == Some(command))
            else {
                continue;
            };
            let Some(id) = command
                .split('/')
                .nth(2)
                .and_then(|id| Id::parse_str(id).ok())
            else {
                return false;
            };
            let Some(event) = self.journal.recent.iter().find_map(|(baby, recent)| {
                self.journal
                    .visible(*baby, recent)
                    .into_iter()
                    .find(|e| e.id == id)
            }) else {
                return false;
            };
            if self.journal.blocked(id) {
                return false;
            }
            let mut details = event.details.clone();
            let resume = op == "toggle" && !event.running();
            if (op == "switch" || resume)
                && self.journal.timer_conflict(event.baby_id, event.kind())
            {
                return false;
            }
            if op == "switch" {
                let next = if side(&details) == Some(Side::Left) {
                    Side::Right
                } else {
                    Side::Left
                };
                match &mut details {
                    Details::Feed {
                        feed: Feed::Breast { side },
                        ..
                    } => *side = Some(next),
                    Details::Pump { side, .. } => *side = next,
                    _ => return false,
                }
            }
            if event.running() {
                self.now = self.now.max(event.started_at + TimeDelta::milliseconds(1));
                let mut after = event.clone();
                after.ended_at = Some(self.now);
                self.journal.queue(
                    Change::Edit {
                        before: event.clone(),
                        after,
                    },
                    self.now,
                );
            }
            if op == "toggle" && !resume {
                self.journal.paused.insert(event.id);
            } else {
                self.journal.paused.remove(&event.id);
            }
            if op == "switch" || resume {
                details.set_notes("");
                details.set_amount(None);
                self.journal.queue(
                    Change::Create(Event {
                        version: None,
                        logged_by_id: self.journal.profile.as_ref().map(|profile| profile.me.id),
                        created_at: Some(self.now),
                        id: Id::new_v4(),
                        baby_id: event.baby_id,
                        started_at: self.now,
                        ended_at: None,
                        details,
                    }),
                    self.now,
                );
            }
            self.persist();
            return true;
        }
        false
    }

    #[cfg(any(target_os = "android", test))]
    fn start_segment(&mut self, details: Details) -> bool {
        self.log(Event {
            version: None,
            logged_by_id: None,
            created_at: None,
            id: Id::new_v4(),
            baby_id: self.journal.selected.unwrap(),
            started_at: self.now,
            ended_at: details.instant().then_some(self.now),
            details,
        })
    }
}
