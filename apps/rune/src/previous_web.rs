//! Rune replaced a web app that kept its sign-in, settings and unsent entries
//! in the same browser storage. The first open continues from them.
//!
//! That app's sign-ins last 30 days without use, so this module can go once
//! every installation has been on Rune for longer than that.
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    journal::{Change, Journal, Pending},
    model::{Details, Event, Id, Instant, Kind},
};

const CHOOSE_CHILD: &str = "Check that this entry is for the right child, then retry.";

/// Values as the web app stored them. A missing one was never changed.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub refresh_token: String,
    baby: Option<Id>,
    volume_unit: Option<String>,
    measurement_unit: Option<String>,
    sound: Option<String>,
    station: Option<String>,
    station_actions: Option<String>,
}

impl Saved {
    pub fn apply(&self, journal: &mut Journal) {
        let prefs = &mut journal.prefs;
        if let Some(unit) = &self.volume_unit {
            prefs.ounces = unit == "oz";
        }
        if let Some(unit) = &self.measurement_unit {
            prefs.imperial = unit == "imperial";
        }
        prefs.sound |= self.sound.as_deref() == Some("on");
        prefs.station |= self.station.as_deref() == Some("1");
        if let Some(saved) = &self.station_actions
            && let Ok(keys) = serde_json::from_str::<Vec<String>>(saved)
        {
            let shown = |kind: &Kind| keys.iter().any(|key| key == kind.key());
            let actions: Vec<_> = Kind::ALL.into_iter().filter(shown).collect();
            if !actions.is_empty() {
                prefs.actions = actions;
            }
        }
        journal.selected = journal.selected.or(self.baby);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Op {
    Create,
    Update,
    Delete,
}

/// The entry with every local change applied. A change to an entry the page
/// had not loaded leaves the fields it did not touch empty.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Row {
    baby_id: Option<Id>,
    #[serde(rename = "type")]
    kind: String,
    started_at: String,
    ended_at: Option<Instant>,
    metadata: String,
}

/// One entry's changes that the server had not confirmed.
#[derive(Deserialize)]
pub struct Unsent {
    id: Id,
    op: Op,
    #[serde(default)]
    event: Row,
    #[serde(default)]
    patch: Map<String, Value>,
    /// The server may hold an earlier copy of this new entry.
    #[serde(default)]
    exists: String,
}

impl Unsent {
    /// The same changes for Rune's queue, or `None` if they cannot be read.
    fn commands(&self, journal: &Journal, now: Instant) -> Option<Vec<Pending>> {
        let row = &self.event;
        let creating = self.op == Op::Create;
        // Older versions did not record the child. Only a family with a
        // single child leaves no doubt about a new entry.
        let profile = journal.profile.as_ref()?;
        let only = match &profile.my_babies[..] {
            [baby] if profile.archived_babies.is_empty() => Some(baby.id),
            _ => None,
        };
        let known = row.baby_id.or(only);
        let baby_id = known.or(journal.selected)?;

        let kind = Kind::ALL
            .into_iter()
            .find(|kind| kind.key() == row.kind)
            .or((self.op == Op::Delete).then_some(Kind::Note))?;
        let read = serde_json::from_str::<Value>(&row.metadata).and_then(|metadata| {
            serde_json::from_value(json!({"type": kind, "metadata": metadata}))
        });
        let details = match read {
            Ok(details) => details,
            Err(_) if creating || self.patch.contains_key("meta") => return None,
            Err(_) => Details::inferred(kind, &[]),
        };
        let started_at = row.started_at.parse::<Instant>().ok();
        if creating && started_at.is_none() {
            return None;
        }
        // Keep an entry whose time was not loaded out of today's log.
        let unloaded = started_at.is_none() && !self.patch.contains_key("endedAt");
        let after = Event {
            paused: false,
            version: None,
            logged_by_id: None,
            created_at: None,
            id: self.id,
            baby_id,
            started_at: started_at.unwrap_or(Instant::UNIX_EPOCH),
            ended_at: row.ended_at.or(unloaded.then_some(Instant::UNIX_EPOCH)),
            details,
        };

        let command = |id, change| Pending {
            id,
            change,
            due: now,
            error: None,
            attempts: 0,
            predecessor: None,
            base: None,
            unversioned: true,
        };
        Some(match self.op {
            Op::Delete => vec![command(self.id, Change::Delete(after))],
            Op::Update => vec![command(self.id, self.edit(after))],
            Op::Create => {
                let mut create = command(self.id, Change::Create(after.clone()));
                create.error = known.is_none().then(|| CHOOSE_CHILD.into());
                let mut commands = vec![create];
                // The server ignores a create it already has, so changes made
                // since then have to follow it.
                if self.exists == "maybe" && !self.patch.is_empty() {
                    let id = Id::from_u128(self.id.as_u128() ^ 1);
                    commands.push(command(id, self.edit(after)));
                }
                commands
            }
        })
    }

    // An edit sends the fields that differ. The original values are gone, so
    // make exactly the changed ones differ.
    fn edit(&self, after: Event) -> Change {
        let mut before = after.clone();
        if self.patch.contains_key("startedAt") {
            before.started_at -= chrono::TimeDelta::milliseconds(1);
        }
        if self.patch.contains_key("endedAt") {
            before.ended_at = match after.ended_at {
                Some(_) => None,
                None => Some(after.started_at),
            };
        }
        if self.patch.contains_key("meta") {
            let other = match after.kind() {
                Kind::Sleep => Kind::Pump,
                _ => Kind::Sleep,
            };
            before.details = Details::inferred(other, &[]);
        }
        Change::Edit { before, after }
    }
}

impl Journal {
    /// Queue what the web app had not sent. Returns whether the caregiver has
    /// to check which child an entry is for.
    pub fn import(&mut self, unsent: &[Unsent], now: Instant) -> bool {
        let mut check = false;
        for entry in unsent {
            // An interrupted import finds its own copy again.
            if self.outbox.iter().any(|p| p.id == entry.id) {
                continue;
            }
            let commands = entry.commands(self, now).unwrap_or_default();
            check |= commands.iter().any(|p| p.error.is_some());
            self.outbox.extend(commands);
        }
        check
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::State, scenes};

    fn today() -> State {
        let mut s = State::default();
        scenes::today(&mut s);
        s.journal.outbox.clear();
        s
    }

    fn unsent(value: Value) -> Vec<Unsent> {
        vec![serde_json::from_value(value).unwrap()]
    }

    const ID: &str = "6f0f2f5e-0d7e-4b8c-9a51-2f5a53f0c6aa";

    fn entry(op: &str, baby: Option<Id>, kind: &str, metadata: Value) -> Value {
        json!({
            "id": ID, "op": op, "exists": "no", "patch": {}, "status": "waiting",
            "event": {
                "id": ID, "babyId": baby, "type": kind, "metadata": metadata.to_string(),
                "startedAt": "2026-12-29T03:10:00.000Z", "endedAt": null,
            },
        })
    }

    #[test]
    fn an_offline_timer_is_visible_and_sent_without_a_revision() {
        let mut s = today();
        let baby = s.journal.selected;
        let saved = entry("create", baby, "sleep", json!({"location":"crib"}));
        assert!(!s.journal.import(&unsent(saved.clone()), s.now));
        // An interrupted transfer reads the same entry again.
        assert!(!s.journal.import(&unsent(saved), s.now));
        assert_eq!(s.journal.outbox.len(), 1);
        let op = s.journal.ready(s.now).unwrap();
        assert!(op.unversioned && matches!(op.change, Change::Create(_)));
        let variables = op.change.sync_variables(s.now);
        assert_eq!(variables["startedAt"], "2026-12-29T03:10:00Z");
        assert_eq!(variables["sleepMeta"]["location"], "crib");
        assert!(variables.get("queuedMs").is_none());
        assert!(s.event(ID.parse().unwrap()).unwrap().running());
        let restored: Journal =
            serde_json::from_str(&serde_json::to_string(&s.journal).unwrap()).unwrap();
        assert!(restored.outbox[0].unversioned);
    }

    #[test]
    fn edits_send_only_the_fields_the_caregiver_changed() {
        let mut s = today();
        for (patch, sent) in [
            (
                json!({"endedAt":"2026-12-29T04:00:00.000Z"}),
                vec!["endedAt"],
            ),
            (json!({"meta":{"location":"crib"}}), vec!["sleepMeta"]),
            (
                json!({"startedAt":"2026-12-29T03:10:00.000Z","endedAt":null}),
                vec!["endedAt", "startedAt"],
            ),
        ] {
            s.journal.outbox.clear();
            let mut saved = entry(
                "update",
                s.journal.selected,
                "sleep",
                json!({"location":"crib"}),
            );
            saved["event"]["endedAt"] = patch.get("endedAt").cloned().unwrap_or_default();
            saved["patch"] = patch;
            s.journal.import(&unsent(saved), s.now);
            let variables = s.journal.outbox[0].change.variables();
            let mut keys: Vec<_> = variables.as_object().unwrap().keys().cloned().collect();
            keys.retain(|key| key != "id");
            keys.sort();
            assert_eq!(keys, sent);
        }
    }

    #[test]
    fn changes_to_an_entry_the_page_never_loaded_are_kept() {
        let mut s = today();
        let row = json!({"id":ID,"type":"","metadata":"{}","startedAt":"","endedAt":null});
        let delete = json!({"id":ID,"op":"delete","event":row});
        assert!(!s.journal.import(&unsent(delete), s.now));
        assert!(matches!(s.journal.outbox[0].change, Change::Delete(_)));
        assert_eq!(s.journal.outbox[0].change.variables(), json!({"id":ID}));

        s.journal.outbox.clear();
        // A discard can be all that is left of an entry.
        s.journal
            .import(&unsent(json!({"id":ID,"op":"delete"})), s.now);
        assert_eq!(s.journal.outbox.len(), 1);

        s.journal.outbox.clear();
        let row = json!({"type":"feed","metadata":"{}","startedAt":"","endedAt":"2026-12-02T04:00:00.000Z"});
        let stop = json!({"id":ID,"op":"update","event":row,"patch":{"endedAt":"2026-12-02T04:00:00.000Z"}});
        s.journal.import(&unsent(stop), s.now);
        assert_eq!(
            s.journal.outbox[0].change.variables(),
            json!({"id":ID,"endedAt":"2026-12-02T04:00:00Z"})
        );
    }

    #[test]
    fn a_resent_entry_is_followed_by_the_changes_made_since() {
        let mut s = today();
        let baby = s.journal.selected.unwrap();
        let mut saved = entry("create", Some(baby), "sleep", json!({"location":"crib"}));
        saved["exists"] = json!("maybe");
        saved["event"]["endedAt"] = json!("2026-12-29T04:00:00.000Z");
        saved["patch"] = json!({"endedAt":"2026-12-29T04:00:00.000Z"});
        s.journal.import(&unsent(saved), s.now);
        let [create, stop] = &s.journal.outbox[..] else {
            panic!("expected the entry and its stop")
        };
        let (create, stop) = (create.clone(), stop.clone());
        assert!(create.unversioned && stop.unversioned);

        // A new edit queued behind them continues from the server's revision.
        let mut row = create.change.event().clone();
        let mut after = row.clone();
        after.details.set_notes("Travel cot");
        let note = s.journal.queue(
            Change::Edit {
                before: row.clone(),
                after,
            },
            s.now,
        );
        row.version = Some(4);
        s.journal.acknowledge(create.id, Some(row.clone())).unwrap();
        assert_eq!(s.journal.ready(s.now).unwrap().id, stop.id);
        row.version = Some(5);
        s.journal.acknowledge(stop.id, Some(row)).unwrap();
        let next = s.journal.ready(s.now).unwrap();
        assert_eq!(next.id, note);
        assert!(!next.unversioned);
        assert_eq!((next.base, next.predecessor), (Some(5), None));
    }

    #[test]
    fn a_missing_child_is_only_assumed_when_there_is_one_to_choose() {
        let mut s = today();
        let profile = s.journal.profile.as_mut().unwrap();
        let first = profile.my_babies[0].clone();
        profile.my_babies = vec![first.clone()];
        let saved = entry("create", None, "diaper", json!({"wet":true}));
        assert!(!s.journal.import(&unsent(saved.clone()), s.now));
        assert_eq!(s.journal.outbox[0].change.event().baby_id, first.id);
        assert!(s.journal.ready(s.now).is_some());

        s.journal.outbox.clear();
        let mut sibling = first;
        sibling.id = Id::new_v4();
        let profile = s.journal.profile.as_mut().unwrap();
        profile.archived_babies = vec![sibling];
        assert!(s.journal.import(&unsent(saved), s.now));
        assert!(s.journal.ready(s.now).is_none());
        let id = ID.parse().unwrap();
        assert!(s.event(id).is_some());
        s.retry(Some(id));
        assert!(s.journal.ready(s.now).is_some());
    }

    #[test]
    fn an_edit_without_a_child_accepts_the_one_the_server_knows() {
        let mut s = today();
        let mut saved = entry("update", None, "sleep", json!({"location":"crib"}));
        saved["patch"] = json!({"meta":{"location":"crib"}});
        assert!(!s.journal.import(&unsent(saved), s.now));
        let op = s.journal.outbox[0].clone();
        let mut row = op.change.event().clone();
        row.version = Some(2);
        row.baby_id = Id::new_v4();
        let known = row.baby_id;
        let saved = s.journal.acknowledge(op.id, Some(row));
        assert_eq!(saved, Some((op.id, known)));
        assert!(s.journal.outbox.is_empty());
    }

    #[test]
    fn an_unreadable_entry_stays_where_it_was() {
        let mut s = today();
        let saved = entry("create", s.journal.selected, "sing", json!({}));
        assert!(!s.journal.import(&unsent(saved), s.now));
        assert!(s.journal.outbox.is_empty());
    }

    #[test]
    fn settings_and_station_mode_continue() {
        let saved = |value: Value| serde_json::from_value::<Saved>(value).unwrap();
        let baby = Id::new_v4();
        let mut journal = Journal::default();
        saved(json!({
            "refreshToken":"token", "baby":baby, "volumeUnit":"oz", "measurementUnit":"metric",
            "sound":"on", "station":"1", "stationActions":"[\"note\",\"feed\",\"tambo\"]",
        }))
        .apply(&mut journal);
        assert_eq!(journal.selected, Some(baby));
        assert!(journal.prefs.ounces && !journal.prefs.imperial);
        assert!(journal.prefs.sound && journal.prefs.station);
        assert_eq!(journal.prefs.actions, [Kind::Feed, Kind::Note]);

        let mut journal = Journal::default();
        let signed_in = saved(json!({"refreshToken":"token"}));
        assert_eq!(signed_in.refresh_token, "token");
        signed_in.apply(&mut journal);
        let defaults = Journal::default().prefs;
        assert_eq!(journal.prefs.actions, defaults.actions);
        assert_eq!(journal.prefs.ounces, defaults.ounces);
        assert!(!journal.prefs.station);
    }
}
