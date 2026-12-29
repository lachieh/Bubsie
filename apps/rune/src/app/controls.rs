use super::State;
use crate::model::{Details, Event, Feed, Id, Kind, Side, elapsed};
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
    fn scope(&self) -> Option<String> {
        let owner = self.owner.as_ref()?;
        let baby = self.baby()?;
        if !self.ready()
            || self.unsaved
            || owner.server.web != self.web
            || self.journal.profile.as_ref()?.me.id != owner.user
        {
            return None;
        }
        let mut hash = DefaultHasher::new();
        (owner.user, &owner.server.web, &owner.server.api, baby.id).hash(&mut hash);
        Some(format!("{:x}", hash.finish()))
    }

    fn timer(&self, kind: Kind) -> Option<Event> {
        let events = self.events();
        events
            .iter()
            .find(|e| e.kind() == kind && e.running())
            .or_else(|| {
                events
                    .iter()
                    .find(|e| e.kind() == kind)
                    .filter(|e| self.journal.paused.contains(&e.id))
            })
            .cloned()
    }

    pub(super) fn controls(&self) -> Value {
        let Some(scope) = self.scope() else {
            return Value::Null;
        };
        let baby = self.baby().unwrap();
        let mut data = json!({"baby":baby.name,"multiple":self.journal.profile.as_ref().unwrap().my_babies.len()>1});
        for kind in [Kind::Sleep, Kind::Feed, Kind::Pump, Kind::Diaper] {
            let key = kind.key();
            let prefix = format!("{scope}/{key}");
            if kind != Kind::Diaper
                && let Some(e) = self.timer(kind)
            {
                let paused = !e.running();
                let action = format!(
                    "{prefix}/{}/{}",
                    e.id,
                    if paused { "paused" } else { "live" }
                );
                data[key] = json!({"title":kind.label(),"start":e.started_at.timestamp_millis(),
                    "side":side(&e.details).map(Side::label),
                    "elapsed":e.ended_at.map(|end|elapsed(end-e.started_at)),
                    "finish":format!("{action}/finish"),
                    "toggle":format!("{action}/{}", if paused {"resume"} else {"pause"}),
                    "switch": (side(&e.details).is_some() && !paused).then(||format!("{action}/switch"))});
            } else if kind != Kind::Pump {
                let last = self
                    .events()
                    .into_iter()
                    .find(|e| e.kind() == kind)
                    .map(|e| e.id)
                    .unwrap_or_default();
                data[key] = json!({"create":format!("{prefix}/{last}/create")});
            }
        }
        data
    }

    pub(super) fn control(&mut self, command: &str) -> bool {
        let data = self.controls();
        for kind in [Kind::Sleep, Kind::Feed, Kind::Pump, Kind::Diaper] {
            let Some(actions) = data[kind.key()].as_object() else {
                continue;
            };
            let Some((op, _)) = actions.iter().find(|(_, v)| v.as_str() == Some(command)) else {
                continue;
            };
            if op == "create" {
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
            let Some(event) = self.timer(kind) else {
                return false;
            };
            let mut details = event.details;
            if op == "toggle" && event.ended_at.is_none() {
                self.journal.paused.insert(event.id);
            } else {
                self.journal.paused.remove(&event.id);
            }
            if event.ended_at.is_none() {
                self.stop(event.id);
            } else {
                self.persist();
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
            if op == "switch" || (op == "toggle" && event.ended_at.is_some()) {
                details.set_notes("");
                details.set_amount(None);
                return self.start_segment(details);
            }
            return true;
        }
        false
    }

    fn start_segment(&mut self, details: Details) -> bool {
        self.log(Event {
            id: Id::new_v4(),
            baby_id: self.journal.selected.unwrap(),
            started_at: self.now,
            ended_at: details.instant().then_some(self.now),
            details,
        })
    }
}
