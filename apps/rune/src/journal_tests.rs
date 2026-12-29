use chrono::TimeDelta;
use serde_json::json;

use crate::{
    app::State,
    journal::{Change, Journal},
    model::{Details, Event, Id, Kind},
    scenes,
    storage::{Local, Owner, Server},
};

fn sample() -> (State, Event) {
    let mut state = State::default();
    scenes::today(&mut state);
    let event = Event {
        id: Id::new_v4(),
        baby_id: state.baby().unwrap().id,
        started_at: state.now,
        ended_at: None,
        details: Details::inferred(Kind::Sleep, &[]),
    };
    (state, event)
}

fn reload(journal: &Journal) -> Journal {
    serde_json::from_str(&serde_json::to_string(journal).unwrap()).unwrap()
}

#[test]
fn offline_timer_and_follow_up_survive_relaunch_in_order() {
    let (mut s, timer) = sample();
    let create = s.journal.queue(Change::Create(timer.clone()), s.now);
    s.now += TimeDelta::minutes(42);
    s.journal = reload(&s.journal);
    assert!(s.event(timer.id).unwrap().running());
    s.stop(timer.id);
    s.journal = reload(&s.journal);
    assert_eq!(s.journal.ready(s.now).unwrap().id, create);
    assert_eq!(s.event(timer.id).unwrap().ended_at, Some(s.now));
    s.journal.acknowledge(create, Some(timer.clone()));
    assert_eq!(s.events().iter().filter(|e| e.id == timer.id).count(), 1);
    let stop = s.journal.ready(s.now).unwrap();
    assert_eq!(
        stop.change.variables(),
        json!({"id":timer.id,"endedAt":s.now})
    );
    s.journal.acknowledge(stop.id, s.event(timer.id));
    assert_eq!(s.event(timer.id).unwrap().ended_at, Some(s.now));
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn remote_edit_keeps_its_timing_when_only_notes_change() {
    let (mut s, timer) = sample();
    let mut after = timer.clone();
    after.details.set_notes("Travel cot");
    let change = Change::Edit {
        before: timer.clone(),
        after,
    };
    let variables = change.variables();
    assert!(variables.get("endedAt").is_none() && variables.get("startedAt").is_none());
    assert_eq!(variables["sleepMeta"]["notes"], "Travel cot");
    s.journal.queue(change, s.now);
    let completed = Event {
        ended_at: Some(s.now + TimeDelta::minutes(12)),
        ..timer
    };
    let visible = s
        .journal
        .visible(completed.baby_id, std::slice::from_ref(&completed));
    assert_eq!(visible[0].ended_at, completed.ended_at);
    assert_eq!(visible[0].details.notes(), Some("Travel cot"));
}

#[test]
fn correction_replaces_rejected_create_and_does_not_block_other_logs() {
    let (mut s, timer) = sample();
    s.journal.queue(Change::Create(timer.clone()), s.now);
    s.journal.outbox[0].error = Some("Rejected".into());
    let other = Event {
        id: Id::new_v4(),
        ..timer.clone()
    };
    let id = s.journal.queue(Change::Create(other.clone()), s.now);
    assert_eq!(s.journal.ready(s.now).unwrap().id, id);
    s.journal.acknowledge(id, Some(other));
    let mut after = timer.clone();
    after.details.set_notes("Corrected");
    s.journal.queue(
        Change::Edit {
            before: timer.clone(),
            after: after.clone(),
        },
        s.now,
    );
    let restored = reload(&s.journal);
    let next = restored
        .ready(s.now)
        .expect("correction should be sendable");
    assert_eq!(next.change.event(), &after);
    assert!(matches!(next.change, Change::Create(..)));
    assert_eq!(restored.outbox.len(), 1);
}

#[test]
fn discard_does_not_get_stuck_behind_a_failed_edit_and_undo_restores_it() {
    let (mut s, timer) = sample();
    let after = Event {
        ended_at: Some(s.now),
        ..timer.clone()
    };
    s.journal.queue(
        Change::Edit {
            before: timer.clone(),
            after: after.clone(),
        },
        s.now,
    );
    s.journal.outbox[0].error = Some("Rejected".into());
    s.discard(timer.id);
    assert!(s.event(timer.id).is_none());
    assert!(s.journal.ready(s.now).is_none());
    s.undo();
    assert_eq!(s.event(timer.id).unwrap(), after);
    s.discard(timer.id);
    s.journal = reload(&s.journal);
    s.now += TimeDelta::seconds(6);
    let next = s
        .journal
        .ready(s.now)
        .expect("discard must supersede failed edit");
    assert!(matches!(next.change, Change::Delete(_)));
    s.journal.acknowledge(next.id, None);
    assert!(s.journal.outbox.is_empty());
    assert!(s.event(timer.id).is_none());
}

#[test]
fn failed_delete_restores_historical_event_until_retry() {
    let (mut s, _) = sample();
    let old = s.range.as_ref().unwrap().events.last().unwrap().clone();
    assert!(!s.events().contains(&old));
    s.discard(old.id);
    assert!(s.event(old.id).is_none());
    s.journal.outbox[0].error = Some("Not removed".into());
    s.journal = reload(&s.journal);
    s.range = None;
    assert_eq!(s.event(old.id), Some(old.clone()));
    s.retry(Some(old.id));
    assert!(s.event(old.id).is_none());
    assert!(s.journal.ready(s.now + TimeDelta::seconds(6)).is_some());
}

#[test]
fn selecting_another_account_or_server_clears_the_previous_family() {
    let (mut s, timer) = sample();
    let server = Server {
        web: s.web.clone(),
        api: s.web.join("/graphql").unwrap(),
    };
    let owner = Owner {
        user: s.journal.profile.as_ref().unwrap().me.id,
        server,
    };
    s.journal.queue(Change::Create(timer), s.now);
    let mut local = Local {
        web: Some(s.web.clone()),
        owner: Some(owner.clone()),
        journal: s.journal,
        ..Local::default()
    };
    local.select(owner.clone());
    assert_eq!(local.journal.outbox.len(), 1);
    for other in [
        Owner {
            user: Id::new_v4(),
            ..owner.clone()
        },
        Owner {
            server: Server {
                api: s.web.join("/other").unwrap(),
                ..owner.server.clone()
            },
            ..owner.clone()
        },
    ] {
        let mut switched = local.clone();
        switched.select(other);
        assert!(switched.journal.outbox.is_empty());
        assert!(switched.journal.profile.is_none());
        assert!(switched.journal.growth.is_empty());
        assert!(switched.journal.recent.is_empty());
        // A different caregiver can sign in after expiry. Only the original
        // account on the original server can resume that unsent timer.
        let bytes = serde_json::to_vec(&switched).unwrap();
        let mut restored: Local = serde_json::from_slice(&bytes).unwrap();
        restored.select(owner.clone());
        assert_eq!(restored.journal.outbox.len(), 1);
        assert_eq!(restored.journal.outbox[0].id, local.journal.outbox[0].id);
        assert!(restored.journal.profile.is_none());
    }
}

#[test]
fn correction_queued_while_create_in_flight_is_preserved_on_rejection() {
    let (mut s, timer) = sample();
    let id = s.journal.queue(Change::Create(timer.clone()), s.now);
    let after = Event {
        ended_at: Some(s.now),
        ..timer.clone()
    };
    s.journal.queue(
        Change::Edit {
            before: timer,
            after: after.clone(),
        },
        s.now,
    );
    s.journal.reject(id, "Rejected");
    let next = s.journal.ready(s.now).unwrap();
    assert!(matches!(next.change, Change::Create(_)));
    assert_eq!(next.change.event(), &after);
}

#[test]
fn cache_keeps_local_work_without_reactivating_old_remote_timers() {
    let (mut s, remote) = sample();
    let local = Event {
        id: Id::new_v4(),
        ..remote.clone()
    };
    s.journal
        .recent
        .get_mut(&remote.baby_id)
        .unwrap()
        .push(remote.clone());
    s.journal.queue(Change::Create(local.clone()), s.now);
    s.journal = reload(&s.journal.snapshot());
    assert!(s.event(remote.id).is_none());
    assert_eq!(s.event(local.id), Some(local));
    assert!(!s.journal.recent[&remote.baby_id].is_empty());
}

#[test]
fn acknowledging_a_create_with_a_lost_reply_keeps_follow_up_delete() {
    let (mut s, timer) = sample();
    let create = s.journal.queue(Change::Create(timer.clone()), s.now);
    s.discard(timer.id);
    s.journal.acknowledge(create, Some(timer.clone()));
    assert!(s.event(timer.id).is_none());
    assert!(s.journal.ready(s.now).is_none());
    s.now += TimeDelta::seconds(7);
    let delete = s.journal.ready(s.now).unwrap().id;
    s.journal.reject(delete, "Refused");
    assert_eq!(s.event(timer.id), Some(timer.clone()));
    s.journal.retry(Some(timer.id));
    assert!(s.event(timer.id).is_none());
    assert_eq!(s.journal.ready(s.now).unwrap().id, delete);
}

#[test]
fn a_native_save_replaces_the_snapshot_atomically_and_corruption_is_reported() {
    use crate::storage::{Local, Vault};
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::isolated(dir.path().to_owned());
    let (s, timer) = sample();
    let mut local = Local {
        journal: s.journal,
        ..Local::default()
    };
    vault.save(&local).unwrap();
    local.journal.queue(Change::Create(timer.clone()), s.now);
    vault.save(&local).unwrap();
    assert_eq!(
        vault.read().unwrap().journal.outbox[0].change.event(),
        &timer
    );
    assert!(!dir.path().join("journal.json.tmp").exists());
    std::fs::write(dir.path().join("journal.json"), b"partial").unwrap();
    assert!(vault.read().is_err());
}

#[test]
fn a_clock_rollback_does_not_strand_a_restored_timer() {
    let (mut s, timer) = sample();
    let create = s.journal.queue(Change::Create(timer), s.now);
    let restored = reload(&s.journal.snapshot());
    assert_eq!(
        restored.ready(s.now - TimeDelta::hours(1)).unwrap().id,
        create
    );
}
