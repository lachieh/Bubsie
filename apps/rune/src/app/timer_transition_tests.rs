use super::*;
use crate::{
    app::{Confirm, Period},
    journal::Pending,
    model::{Event, Kind},
    scenes,
    storage::{Owner, Server},
};

fn reload(s: &mut State, native: bool) {
    let mut snapshot = s.journal.snapshot();
    // The browser tab queue is stored separately from the family cache.
    let tab = (!native).then(|| serde_json::to_vec(&std::mem::take(&mut snapshot.outbox)).unwrap());
    s.journal = serde_json::from_slice(&serde_json::to_vec(&snapshot).unwrap()).unwrap();
    if let Some(outbox) = tab {
        s.journal.outbox = serde_json::from_slice(&outbox).unwrap();
    }
}

fn control(s: &mut State, kind: Kind, action: &str) {
    let controls = s.controls();
    assert!(s.control(controls[kind.key()][action].as_str().unwrap()));
}

fn next(s: &State) -> Pending {
    s.journal.ready(s.now).unwrap().clone()
}

fn written(s: &mut State, op: Pending, saved: Option<Event>) {
    s.respond(
        Request::Write(Box::new(op), s.now),
        Reply::Written(saved),
        &mut Tx::default(),
    );
}

fn feeding() -> (State, Event) {
    let mut s = State::default();
    scenes::today(&mut s);
    s.owner = Some(Owner {
        server: Server {
            web: s.web.clone(),
            api: s.web.join("/graphql").unwrap(),
        },
        user: s.journal.profile.as_ref().unwrap().me.id,
    });
    s.range = None;
    s.journal.recent.values_mut().for_each(Vec::clear);
    control(&mut s, Kind::Feed, "create");
    let start = next(&s);
    let mut feed = start.change.event().clone();
    feed.version = Some(1);
    written(&mut s, start, Some(feed.clone()));
    s.now += TimeDelta::minutes(5);
    s.offline = true;
    (s, feed)
}

fn conflict(s: &mut State, stop: Pending, mut feed: Event) -> Event {
    feed.version = Some(2);
    feed.details.set_notes("Other caregiver");
    s.failed(
        Request::Write(Box::new(stop), s.now),
        Error::Refused("SYNC_CONFLICT Event or dependency has changed".into()),
    );
    assert!(s.requests.iter().any(|request| matches!(
        request, Request::Recent(id) if *id == feed.baby_id
    )));
    s.respond(
        Request::Recent(feed.baby_id),
        Reply::Events(vec![feed.clone()]),
        &mut Tx::default(),
    );
    feed
}

#[test]
fn switch_waits_for_the_stop_even_after_conflict_and_retry() {
    let (mut s, feed) = feeding();
    control(&mut s, Kind::Feed, "switch");
    assert_eq!(s.controls()["feed"]["side"], "Right");
    let stop = next(&s);
    assert_eq!(stop.base, Some(1));
    assert!(matches!(stop.change, Change::Edit { .. }));
    assert!(matches!(s.journal.outbox[1].change, Change::Create(_)));
    reload(&mut s, true);
    conflict(&mut s, stop, feed);
    reload(&mut s, true);
    s.retry(None);
    assert!(s.journal.ready(s.now).is_none());
    assert!(!s.replay_pending());
}

#[test]
fn server_timer_wins_after_reconciliation_and_using_the_server_copy() {
    let (mut s, feed) = feeding();
    control(&mut s, Kind::Feed, "switch");
    let stop = next(&s);
    let id = stop.id;
    s.range = Some(Period {
        baby: feed.baby_id,
        from: feed.started_at - TimeDelta::hours(1),
        to: s.now + TimeDelta::hours(1),
        events: vec![feed.clone()],
    });
    let server = conflict(&mut s, stop, feed);
    assert_eq!(s.events(), std::slice::from_ref(&server));
    assert_eq!(s.period_events(), std::slice::from_ref(&server));
    assert_eq!(s.controls()["feed"]["side"], "Left");
    assert!(
        s.journal
            .acknowledge(id, Some(stop_copy(&server, s.now)))
            .is_none()
    );
    s.confirm(Confirm::Resolve(id));
    assert!(s.journal.outbox.is_empty());
    assert_eq!(s.events(), std::slice::from_ref(&server));
    s.now += TimeDelta::minutes(1);
    s.stop(server.id);
    let fresh = next(&s);
    assert_eq!(fresh.base, Some(2));
    assert_ne!(fresh.id, id);
    assert_eq!(fresh.change.event().details, server.details);
}

fn stop_copy(server: &Event, now: crate::model::Instant) -> Event {
    Event {
        ended_at: Some(now),
        ..server.clone()
    }
}

fn legacy_pause(s: &mut State, pause: Pending, row: Event) {
    s.respond(
        Request::Write(Box::new(pause), s.now),
        Reply::LocalPause(row),
        &mut Tx::default(),
    );
}

#[test]
fn an_older_server_can_close_a_queued_pause_and_keep_resume_local_across_restart() {
    for resume in [false, true] {
        let (mut s, mut feed) = feeding();
        control(&mut s, Kind::Feed, "toggle");
        let pause = next(&s);
        feed.ended_at = Some(s.now);
        feed.version = Some(2);
        s.failed(
            Request::Write(Box::new(pause.clone()), s.now),
            Error::ServerOutdated,
        );
        reload(&mut s, true);
        s.now += TimeDelta::hours(1);
        assert_eq!(next(&s).id, pause.id);
        legacy_pause(&mut s, pause, feed.clone());
        reload(&mut s, true);
        assert!(s.journal.outbox.is_empty());
        assert!(s.events()[0].paused);
        assert_eq!(s.events()[0].ended_at, feed.ended_at);
        if resume {
            control(&mut s, Kind::Feed, "toggle");
            assert_eq!(s.journal.outbox.len(), 1);
            let start = next(&s);
            assert!(matches!(start.change, Change::Create(_)));
            assert!(start.change.event().running());
            assert_ne!(start.change.event().id, feed.id);
        } else {
            s.stop(feed.id);
            assert!(s.journal.outbox.is_empty());
            assert!(!s.events()[0].active_timer());
        }
        assert!(s.journal.paused.is_empty());
    }
}

#[test]
fn a_resume_already_queued_behind_a_legacy_pause_keeps_its_revision_chain() {
    let (mut s, mut feed) = feeding();
    control(&mut s, Kind::Feed, "toggle");
    let pause = next(&s);
    feed.ended_at = Some(s.now);
    feed.version = Some(2);
    s.now += TimeDelta::minutes(3);
    control(&mut s, Kind::Feed, "toggle");
    reload(&mut s, true);
    legacy_pause(&mut s, pause.clone(), feed.clone());
    assert!(s.journal.paused.is_empty());
    let clear = next(&s);
    assert_eq!(clear.predecessor, Some(pause.id));
    assert_eq!(clear.base, Some(2));
    assert_eq!(clear.change.variables()["paused"], false);
    feed.version = Some(3);
    written(&mut s, clear, Some(feed));
    reload(&mut s, true);
    assert!(matches!(next(&s).change, Change::Create(_)));
    assert_eq!(s.events().iter().filter(|e| e.active_timer()).count(), 1);
}

#[test]
fn a_stale_or_mismatched_pause_receipt_cannot_reopen_a_timer() {
    for newer in [false, true] {
        let (mut s, mut feed) = feeding();
        control(&mut s, Kind::Feed, "toggle");
        let pause = next(&s);
        feed.version = Some(2);
        feed.ended_at = Some(s.now);
        if newer {
            let mut finished = feed.clone();
            finished.version = Some(3);
            s.journal.recent.insert(feed.baby_id, vec![finished]);
        } else {
            feed.ended_at = Some(s.now - TimeDelta::seconds(1));
        }
        legacy_pause(&mut s, pause, feed);
        assert!(s.journal.paused.is_empty());
        assert!(!s.events()[0].active_timer());
    }
}

#[test]
fn restored_child_shows_only_the_server_sleep_and_keeps_the_rejected_start_for_review() {
    for native in [true, false] {
        let (mut s, _) = feeding();
        s.quick(Kind::Sleep);
        let start = next(&s);
        let id = start.id;
        let local = start.change.event().clone();
        s.edit(local.id);
        s.fields.set("notes", "In the crib");
        s.save_entry();
        s.failed(
            Request::Write(Box::new(start), s.now),
            Error::Refused("SYNC_REMOVED Child has been removed".into()),
        );
        let profile = s.journal.profile.clone().unwrap();
        let mut archived = profile.clone();
        archived.my_babies.clear();
        s.journal.set_profile(archived);
        reload(&mut s, native);
        s.journal.set_profile(profile);
        let server = Event {
            id: Id::new_v4(),
            version: Some(1),
            started_at: s.now + TimeDelta::minutes(2),
            ..local.clone()
        };
        s.now += TimeDelta::minutes(5);
        s.respond(
            Request::Recent(server.baby_id),
            Reply::Events(vec![server.clone()]),
            &mut Tx::default(),
        );
        reload(&mut s, native);
        s.retry(None);
        assert_eq!(s.events(), std::slice::from_ref(&server));
        assert!(s.requests.iter().any(|r| matches!(r, Request::Profile)));
        assert!(s.journal.ready(s.now).is_none());
        let entries = s.journal.conflict_entries(id);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, local.id);
        assert_eq!(entries[0].details.notes(), Some("In the crib"));
        let snapshot: serde_json::Value =
            serde_json::from_str(&crate::app::shortcuts::bridge::activity_snapshot(&s)).unwrap();
        assert_eq!(snapshot["timers"].as_array().unwrap().len(), 1);
        assert_eq!(snapshot["timers"][0]["id"], server.id.to_string());
        control(&mut s, Kind::Sleep, "finish");
        let stop = next(&s);
        assert_eq!(stop.change.event().id, server.id);
        s.quick(Kind::Diaper);
        s.confirm(Confirm::Resolve(id));
        assert_eq!(next(&s).id, stop.id);
        let saved = stop_copy(&server, s.now);
        written(&mut s, stop, Some(saved));
        assert_eq!(next(&s).change.event().kind(), Kind::Diaper);
        assert!(!s.events().iter().any(Event::running));
    }
}

#[test]
fn a_rejected_running_edit_cannot_resurrect_a_deleted_server_timer() {
    let (mut s, feed) = feeding();
    s.edit(feed.id);
    s.fields.set("notes", "In the nursery");
    s.save_entry();
    let edit = next(&s);
    let id = edit.id;
    s.failed(
        Request::Write(Box::new(edit), s.now),
        Error::Refused("SYNC_CONFLICT Event was deleted".into()),
    );
    s.respond(
        Request::Recent(feed.baby_id),
        Reply::Events(vec![]),
        &mut Tx::default(),
    );
    reload(&mut s, true);
    assert!(s.events().is_empty());
    assert_eq!(
        s.journal.conflict_entries(id)[0].details.notes(),
        Some("In the nursery")
    );
}

#[test]
fn older_timer_survives_an_unrelated_write_and_relaunch_until_stopped() {
    let (mut s, mut feed) = feeding();
    feed.started_at = s.now - TimeDelta::days(4);
    let mut page = recent_page(&feed, s.now);
    page.push(feed.clone());
    s.respond(
        Request::Recent(feed.baby_id),
        Reply::Events(page),
        &mut Tx::default(),
    );
    s.quick(Kind::Diaper);
    let diaper = next(&s);
    let saved = diaper.change.event().clone();
    written(&mut s, diaper, Some(saved));
    reload(&mut s, true);
    assert_eq!(s.event(feed.id), Some(feed.clone()));
    assert_eq!(s.events().len(), 101);
    assert_eq!(s.controls()["feed"]["side"], "Left");
    s.stop(feed.id);
    let stop = next(&s);
    let stopped = stop_copy(&feed, s.now);
    written(&mut s, stop, Some(stopped));
    reload(&mut s, true);
    assert_eq!(s.events().len(), 100);
    assert!(s.event(feed.id).is_none());
}

fn recent_page(feed: &Event, now: Instant) -> Vec<Event> {
    (1..=100)
        .map(|minutes| Event {
            id: Id::new_v4(),
            started_at: now - TimeDelta::minutes(minutes),
            ended_at: Some(now - TimeDelta::minutes(minutes - 1)),
            ..feed.clone()
        })
        .collect()
}

#[test]
fn older_timer_does_not_erase_cached_history_or_keep_a_stale_timer_running() {
    let (mut s, mut feed) = feeding();
    feed.started_at = s.now - TimeDelta::days(4);
    let stale = Event {
        id: Id::new_v4(),
        started_at: s.now - TimeDelta::days(5),
        ..feed.clone()
    };
    let old = Event {
        id: Id::new_v4(),
        started_at: s.now - TimeDelta::days(2),
        ended_at: Some(s.now - TimeDelta::hours(47)),
        ..feed.clone()
    };
    s.range = Some(Period {
        baby: feed.baby_id,
        from: s.now - TimeDelta::days(6),
        to: s.now - TimeDelta::days(1),
        events: vec![old.clone(), stale],
    });
    let mut page = recent_page(&feed, s.now);
    page.push(feed.clone());
    s.respond(
        Request::Recent(feed.baby_id),
        Reply::Events(page),
        &mut Tx::default(),
    );
    assert_eq!(s.period_events(), [old, feed]);
}

#[test]
fn backoff_holds_only_the_replacement_and_a_successful_stop_releases_it_once() {
    let (mut s, feed) = feeding();
    control(&mut s, Kind::Feed, "switch");
    let stop = next(&s);
    let start = s.journal.outbox[1].clone();
    let right = start.change.event().id;
    s.edit(right);
    s.fields.set("notes", "Still hungry");
    s.save_entry();
    s.failed(
        Request::Write(Box::new(stop.clone()), s.now),
        Error::Unavailable,
    );
    assert!(s.journal.ready(s.now).is_none());
    assert!(s.replay_pending());
    assert!(
        s.journal
            .acknowledge(start.id, Some(start.change.event().clone()))
            .is_none()
    );

    s.quick(Kind::Sleep);
    let sleep = next(&s);
    assert_eq!(sleep.change.event().kind(), Kind::Sleep);
    written(&mut s, sleep.clone(), Some(sleep.change.event().clone()));
    assert!(s.journal.ready(s.now).is_none());

    let mut saved = stop_copy(&feed, s.now);
    saved.version = Some(2);
    s.respond(
        Request::Recent(feed.baby_id),
        Reply::Events(vec![saved.clone()]),
        &mut Tx::default(),
    );
    assert!(s.journal.ready(s.now).is_none());
    reload(&mut s, true);
    s.wake_replay();
    assert_eq!(next(&s).id, stop.id);
    written(&mut s, stop.clone(), Some(saved.clone()));
    written(&mut s, stop, Some(saved));
    let released = next(&s);
    assert_eq!(released.id, start.id);
    assert_eq!(released.base, Some(0));
    assert_eq!(released.predecessor, None);
    let mut new_feed = released.change.event().clone();
    new_feed.version = Some(1);
    written(&mut s, released, Some(new_feed));
    let edit = next(&s);
    assert_eq!(edit.predecessor, Some(start.id));
    assert_eq!(edit.base, Some(1));
    assert_eq!(edit.change.event().details.notes(), Some("Still hungry"));
}

#[test]
fn browser_stop_restart_and_resumed_pause_wait_across_reload() {
    for pause in [false, true] {
        let (mut s, feed) = feeding();
        if pause {
            control(&mut s, Kind::Feed, "toggle");
        } else {
            s.stop(feed.id);
        }
        let stop = next(&s);
        reload(&mut s, pause);
        s.now += TimeDelta::minutes(3);
        if pause {
            control(&mut s, Kind::Feed, "toggle");
        } else {
            s.quick(Kind::Feed);
        }
        // A shared pause must be cleared at its own revision before the
        // continuation can start. A competing finish blocks the whole chain.
        assert_eq!(s.journal.outbox.len(), if pause { 3 } else { 2 });
        if pause {
            assert_eq!(s.journal.outbox[1].predecessor, Some(stop.id));
            assert_eq!(s.journal.outbox[1].change.variables()["paused"], false);
        }
        let id = stop.id;
        let server = conflict(&mut s, stop, feed);
        reload(&mut s, pause);
        assert_eq!(s.events(), std::slice::from_ref(&server));
        assert!(!s.replay_pending());
        s.confirm(Confirm::Resolve(id));
        reload(&mut s, pause);
        assert_eq!(s.events(), [server]);
        assert!(s.journal.outbox.is_empty());
    }
}

#[test]
fn a_conflict_on_an_earlier_edit_keeps_the_whole_transition_for_review() {
    let (mut s, feed) = feeding();
    s.edit(feed.id);
    s.fields.set("notes", "At home");
    s.save_entry();
    let edit = next(&s);
    let id = edit.id;
    assert!(s.shortcut("switch", "").contains("Right"));
    let right = s.events()[0].id;
    s.edit(right);
    s.fields.set("notes", "Still hungry");
    s.save_entry();
    s.now += TimeDelta::minutes(1);
    control(&mut s, Kind::Feed, "switch");
    let left = s.events()[0].id;
    control(&mut s, Kind::Feed, "toggle");
    s.edit(right);
    s.fields.set("notes", "Stale draft");
    let server = conflict(&mut s, edit, feed);
    reload(&mut s, true);
    assert!(s.journal.blocked(right));
    assert!(s.journal.blocked(left));
    assert_eq!(s.events(), std::slice::from_ref(&server));
    let count = s.journal.outbox.len();
    s.save_entry();
    s.stop(server.id);
    s.discard(right);
    s.quick(Kind::Feed);
    assert_eq!(s.journal.outbox.len(), count);
    assert!(s.journal.ready(s.now).is_none());
    let entries = s.journal.conflict_entries(id);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1].details.notes(), Some("Still hungry"));
    s.confirm(Confirm::Resolve(id));
    assert!(s.journal.outbox.is_empty());
    assert!(s.journal.paused.is_empty());
    assert_eq!(s.events(), [server]);
}

#[test]
fn conflict_resolution_spares_finished_feeds_other_kinds_and_other_babies() {
    let (mut s, feed) = feeding();
    control(&mut s, Kind::Feed, "switch");
    let stop = next(&s);
    let id = stop.id;
    let baby = feed.baby_id;
    let mut finished = stop_copy(&feed, s.now);
    finished.id = Id::new_v4();
    finished.version = None;
    let past = s.journal.queue(Change::Create(finished), s.now);
    s.quick(Kind::Diaper);
    let mut other = s.baby().unwrap().clone();
    other.id = Id::new_v4();
    s.journal.selected = Some(other.id);
    s.journal.recent.insert(other.id, Vec::new());
    s.journal
        .profile
        .as_mut()
        .unwrap()
        .my_babies
        .push(other.clone());
    s.quick(Kind::Feed);
    let other_feed = s.events()[0].clone();
    let server = conflict(&mut s, stop, feed);
    assert_eq!(next(&s).id, past);
    assert_eq!(s.events(), std::slice::from_ref(&other_feed));
    s.confirm(Confirm::Resolve(id));
    assert_eq!(s.journal.selected, Some(other.id));
    let ready: Vec<_> = s.journal.replayable().map(|p| p.change.event()).collect();
    assert_eq!(ready.len(), 3);
    assert_eq!(ready[0].baby_id, baby);
    assert_eq!(ready[1].kind(), Kind::Diaper);
    assert_eq!(ready[2], &other_feed);
    assert_eq!(s.journal.recent[&baby], [server]);
}

#[test]
fn replacing_a_refused_stop_with_a_discard_does_not_free_the_next_start() {
    let (mut s, feed) = feeding();
    control(&mut s, Kind::Feed, "switch");
    let stop = next(&s);
    s.journal.reject(stop.id, "Check the time");
    s.discard(feed.id);
    assert!(s.journal.ready(s.now).is_none());
    s.now += TimeDelta::seconds(6);
    let discard = next(&s);
    assert!(matches!(discard.change, Change::Delete(_)));
    let id = discard.id;
    let server = conflict(&mut s, discard, feed);
    assert!(s.journal.ready(s.now).is_none());
    assert_eq!(s.events(), [server]);
    s.confirm(Confirm::Resolve(id));
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn correcting_a_refused_stop_preserves_queue_order_and_its_revision() {
    let (mut s, feed) = feeding();
    control(&mut s, Kind::Feed, "switch");
    let stop = next(&s);
    let start = s.journal.outbox[1].id;
    s.journal.reject(stop.id, "Check notes");
    s.edit(feed.id);
    s.fields.set("notes", "Corrected");
    s.save_entry();
    reload(&mut s, false);
    let correction = next(&s);
    assert_eq!(correction.change.event().id, feed.id);
    assert_ne!(correction.id, stop.id);
    assert_eq!(correction.base, stop.base);
    let mut saved = correction.change.event().clone();
    assert_eq!(saved.ended_at, Some(s.now));
    assert_eq!(saved.details.notes(), Some("Corrected"));
    saved.version = Some(2);
    written(&mut s, correction, Some(saved));
    assert_eq!(next(&s).id, start);
}

#[test]
fn a_late_stop_receipt_cannot_override_a_newer_active_snapshot() {
    let (mut s, mut feed) = feeding();
    control(&mut s, Kind::Feed, "switch");
    let stop = next(&s);
    let mut receipt = stop_copy(&feed, s.now);
    receipt.version = Some(2);
    feed.version = Some(3);
    feed.details.set_notes("Newer");
    s.range = Some(Period {
        baby: feed.baby_id,
        from: feed.started_at - TimeDelta::minutes(10),
        to: s.now + TimeDelta::hours(1),
        events: vec![feed.clone()],
    });
    written(&mut s, stop, Some(receipt));
    assert_eq!(s.events(), [feed]);
    assert!(!s.replay_pending());
}

#[test]
fn a_draft_opened_before_the_switch_cannot_erase_the_stop_when_corrected() {
    let (mut s, feed) = feeding();
    s.edit(feed.id);
    control(&mut s, Kind::Feed, "switch");
    let stop = next(&s);
    s.journal.reject(stop.id, "Check notes");
    s.fields.set("notes", "Still on the first side at noon");
    s.save_entry();
    let corrected = next(&s);
    assert_eq!(corrected.change.event().ended_at, Some(s.now));
    assert_eq!(s.events().iter().filter(|e| e.running()).count(), 1);
    s.failed(
        Request::Write(Box::new(corrected), s.now),
        Error::Unavailable,
    );
    assert!(s.journal.ready(s.now).is_none());
}

#[test]
fn a_delayed_discard_keeps_its_undo_window_without_allowing_an_early_restart() {
    let (mut s, feed) = feeding();
    s.discard(feed.id);
    let discard = s.journal.outbox[0].id;
    s.quick(Kind::Feed);
    assert!(s.journal.ready(s.now).is_none());
    assert!(!s.journal.undo_delete(discard, s.now));
    s.now += TimeDelta::seconds(6);
    let pending = next(&s);
    assert_eq!(pending.id, discard);
    written(&mut s, pending, None);
    assert!(matches!(next(&s).change, Change::Create(_)));
}

#[test]
fn a_retryable_delete_restores_only_the_original_timer_until_retry() {
    let (mut s, feed) = feeding();
    s.discard(feed.id);
    s.quick(Kind::Feed);
    let restart = s.journal.outbox[1].id;
    s.now += TimeDelta::seconds(6);
    let discard = next(&s);
    s.journal.reject(discard.id, "Try again");
    assert_eq!(s.events(), std::slice::from_ref(&feed));
    s.edit(feed.id);
    assert_eq!(s.page, Page::Home);
    assert!(s.journal.ready(s.now).is_none());
    s.retry(Some(feed.id));
    assert_eq!(next(&s).id, discard.id);
    written(&mut s, discard, None);
    assert_eq!(next(&s).id, restart);
}

#[test]
fn a_conflicting_pause_does_not_turn_a_finished_server_entry_into_a_paused_timer() {
    let (mut s, feed) = feeding();
    control(&mut s, Kind::Feed, "toggle");
    let stop = next(&s);
    let id = stop.id;
    let finished = stop_copy(&feed, s.now - TimeDelta::minutes(1));
    let server = conflict(&mut s, stop, finished);
    assert_eq!(s.events(), [server]);
    assert!(s.controls()["feed"]["toggle"].is_null());
    s.quick(Kind::Feed);
    assert_eq!(s.journal.outbox.len(), 1);
    s.confirm(Confirm::Resolve(id));
    assert!(s.journal.paused.is_empty());
    s.quick(Kind::Feed);
    assert!(next(&s).change.event().running());
}

#[test]
fn a_later_notes_conflict_on_an_acknowledged_stop_does_not_claim_the_restart() {
    let (mut s, feed) = feeding();
    s.stop(feed.id);
    let stop = next(&s);
    s.edit(feed.id);
    s.fields.set("notes", "At home");
    s.save_entry();
    s.quick(Kind::Feed);
    let start = s.journal.outbox.last().unwrap().id;
    let mut finished = stop_copy(&feed, s.now);
    finished.version = Some(2);
    written(&mut s, stop, Some(finished));
    let notes = next(&s);
    assert_eq!(notes.change.event().id, feed.id);
    s.journal.reject(notes.id, "SYNC_CONFLICT");
    assert_eq!(next(&s).id, start);
    s.confirm(Confirm::Resolve(notes.id));
    assert_eq!(next(&s).id, start);
}
