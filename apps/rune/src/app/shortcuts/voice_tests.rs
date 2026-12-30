use super::*;
use crate::app::shortcuts::bridge::{bubsie_cancel, poll, reply, submit_voice, test_bridge};

extern "C" fn unlocked(_: u64) -> bool {
    true
}

fn start(s: &State, id: u64, action: &str, value: &str) {
    let scope = s.control_scope(s.journal.selected.unwrap()).unwrap();
    submit_voice(id, &format!("{scope}/{action}"), value, unlocked);
}

fn refresh(s: &mut State) {
    assert!(!poll(s, false));
    let profile = s.journal.profile.clone().unwrap();
    while let Some(request) = s.requests.pop_front() {
        let response = match request {
            Request::Profile => Reply::Profile(profile.clone()),
            Request::Recent(id) => Reply::Events(s.journal.recent[&id].clone()),
            _ => panic!("unexpected read"),
        };
        super::reply(s, request, response);
    }
    assert!(poll(s, false));
}

fn spoken(id: u64) -> String {
    let text = reply(id).expect("missing reply");
    let result: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}"));
    result["spoken"].as_str().unwrap().to_owned()
}

fn rejected(id: u64) -> String {
    let text = reply(id).expect("missing rejection");
    assert!(
        serde_json::from_str::<serde_json::Value>(&text).is_err(),
        "{text}"
    );
    assert!(!text.contains("Olive"), "{text}");
    text
}

fn saved(s: &mut State) {
    let Some(Notice::Stored(revision, success)) = s.engine.as_ref().unwrap().take() else {
        panic!("missing save")
    };
    s.saved(revision, success);
    poll(s, false);
}

#[test]
fn spoken_answers_include_pending_changes_and_use_the_selected_child() {
    let _guard = test_bridge();
    let mut s = signed_in();
    let mut other = s.baby().unwrap().clone();
    other.id = Id::new_v4();
    other.name = "Other".into();
    s.journal.recent.insert(other.id, vec![]);
    s.journal
        .profile
        .as_mut()
        .unwrap()
        .my_babies
        .insert(0, other);
    s.shortcut("bottle", "90");
    s.shortcut("sleep", "");
    let zone = "America/New_York";
    for (id, question, expected) in [
        (1, "lastFeed", "90 ml"),
        (2, "lastSide", "Olive last nursed"),
        (3, "diapers", "Today Olive"),
        (4, "elapsed", "sleep timer"),
        (5, "missed", "Since your last entry"),
        (6, "overnight", "Overnight"),
    ] {
        start(&s, id, question, zone);
        refresh(&mut s);
        assert!(spoken(id).contains(expected), "{}", spoken(id));
    }
}

#[test]
fn no_voice_reply_or_write_after_identity_permission_or_lock_changes() {
    extern "C" fn locked(_: u64) -> bool {
        false
    }
    let _guard = test_bridge();
    for case in 0..12 {
        let mut s = signed_in();
        let baby = s.journal.selected.unwrap();
        let scope = s.control_scope(baby).unwrap();
        let scope = if case == 0 { "stale" } else { &scope };
        let allow = if case == 1 { locked } else { unlocked };
        let first = 2 * case + 1;
        submit_voice(first, &format!("{scope}/lastFeed"), "UTC", allow);
        submit_voice(first + 1, &format!("{scope}/diaper"), "wet", allow);
        assert!(!poll(&mut s, false));
        let profile = s.journal.profile.as_mut().unwrap();
        match case {
            2 => s.owner = None,
            3 => s.owner.as_mut().unwrap().server.api = s.web.join("/other").unwrap(),
            4 => profile.household_members.clear(),
            5 => profile.my_household.as_mut().unwrap().id = Id::new_v4(),
            6 => profile.archived_babies.push(profile.my_babies[0].clone()),
            7 => s.journal.prefs.station = true,
            8 => s.journal.selected = Some(Id::new_v4()),
            9 => s.failed(Request::Recent(baby), Error::Unauthorized),
            10 => s.failed(Request::Profile, Error::Expired),
            11 => s.owner.as_mut().unwrap().user = Id::new_v4(),
            _ => {}
        }
        s.requests.clear();
        crate::app::shortcuts::bridge::profile_received();
        assert!(poll(&mut s, false));
        rejected(first);
        rejected(first + 1);
        assert!(s.journal.outbox.is_empty(), "case {case}");
    }
}

#[test]
fn a_failed_recent_read_cannot_speak_cached_details_or_start_a_timer() {
    let _guard = test_bridge();
    let mut s = signed_in();
    let baby = s.journal.selected.unwrap();
    start(&s, 1, "lastSide", "UTC");
    start(&s, 2, "sleep", "");
    assert!(!poll(&mut s, false));
    s.requests.clear();
    s.failed(Request::Recent(baby), Error::Unavailable);
    let profile = s.journal.profile.clone().unwrap();
    super::reply(&mut s, Request::Profile, Reply::Profile(profile));
    assert!(poll(&mut s, false));
    assert!(rejected(1).contains("Reconnect"));
    assert!(rejected(2).contains("Reconnect"));
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn acceptance_waits_for_storage_and_an_immediate_retry_cannot_log_twice() {
    let _guard = test_bridge();
    let mut s = signed_in();
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::isolated(dir.path().to_owned());
    s.engine = Some(Engine::new(vault.clone(), std::sync::Arc::new(|| {})));
    start(&s, 1, "bottle", "85");
    start(&s, 2, "bottle", "85");
    start(&s, 3, "diaper", "wet");
    bubsie_cancel(3);
    refresh(&mut s);
    assert!(reply(1).is_none() && reply(3).is_none());
    assert!(rejected(2).contains("repeating"));
    saved(&mut s);
    assert!(spoken(1).contains("logged"));
    assert_eq!(vault.read().unwrap().journal.outbox.len(), 1);
    start(&s, 4, "milk", "0");
    refresh(&mut s);
    assert!(rejected(4).contains("milliliters"));
    start(&s, 5, "diaper", "wet");
    s.engine = Some(Engine::new(
        Vault::isolated(dir.path().to_owned()),
        std::sync::Arc::new(|| {}),
    ));
    refresh(&mut s);
    saved(&mut s);
    assert!(rejected(5).contains("save"));
    assert_eq!(vault.read().unwrap().journal.outbox.len(), 1);
}

#[test]
fn a_first_side_change_is_immediate_but_a_retry_cannot_switch_back() {
    let _guard = test_bridge();
    let mut s = signed_in();
    let dir = tempfile::tempdir().unwrap();
    s.engine = Some(Engine::new(
        Vault::isolated(dir.path().to_owned()),
        std::sync::Arc::new(|| {}),
    ));
    start(&s, 1, "breast", "left");
    refresh(&mut s);
    saved(&mut s);
    assert!(spoken(1).contains("started"));
    start(&s, 2, "switch", "");
    refresh(&mut s);
    saved(&mut s);
    assert!(spoken(2).contains("Right"));
    start(&s, 3, "switch", "");
    refresh(&mut s);
    assert!(rejected(3).contains("switching again"));
    assert_eq!(s.controls()["feed"]["side"], "Right");
}

#[test]
fn do_not_deliver_a_deferred_receipt_to_a_different_family() {
    let _guard = test_bridge();
    let mut s = signed_in();
    let dir = tempfile::tempdir().unwrap();
    s.engine = Some(Engine::new(
        Vault::isolated(dir.path().to_owned()),
        std::sync::Arc::new(|| {}),
    ));
    start(&s, 1, "milk", "60");
    refresh(&mut s);
    assert!(s.saving && reply(1).is_none());
    s.owner.as_mut().unwrap().user = Id::new_v4();
    saved(&mut s);
    assert!(rejected(1).contains("changed"));
}

#[test]
fn a_caregiver_pause_invalidates_a_pending_finish_but_a_new_finish_keeps_the_pause_time() {
    let _guard = test_bridge();
    let mut s = signed_in();
    s.quick(Kind::Sleep);
    let mut nap = s.timer(&s.events(), Kind::Sleep).unwrap();
    nap.version = Some(1);
    s.journal.outbox.clear();
    s.journal.recent.insert(nap.baby_id, vec![nap.clone()]);
    let dir = tempfile::tempdir().unwrap();
    s.engine = Some(Engine::new(
        Vault::isolated(dir.path().to_owned()),
        std::sync::Arc::new(|| {}),
    ));
    start(&s, 1, "finishSleep", "");
    assert!(!poll(&mut s, false));
    s.now += TimeDelta::minutes(2);
    nap.paused = true;
    nap.ended_at = Some(s.now);
    nap.version = Some(2);
    s.journal.recent.insert(nap.baby_id, vec![nap.clone()]);
    refresh(&mut s);
    assert!(rejected(1).contains("changed"));
    assert!(s.journal.outbox.is_empty());

    s.now += TimeDelta::minutes(5);
    start(&s, 2, "finishSleep", "");
    refresh(&mut s);
    saved(&mut s);
    assert!(spoken(2).contains("finished"));
    let finished = s.event(nap.id).unwrap();
    assert!(!finished.active_timer());
    assert_eq!(finished.ended_at, nap.ended_at);
}

#[test]
fn timers_only_acknowledge_accepted_transitions_and_never_follow_a_replacement() {
    let _guard = test_bridge();
    let mut s = signed_in();
    let dir = tempfile::tempdir().unwrap();
    s.engine = Some(Engine::new(
        Vault::isolated(dir.path().to_owned()),
        std::sync::Arc::new(|| {}),
    ));
    start(&s, 1, "sleep", "");
    refresh(&mut s);
    saved(&mut s);
    assert!(spoken(1).contains("started"));
    start(&s, 2, "sleep", "");
    refresh(&mut s);
    assert!(rejected(2).contains("Finish"));
    start(&s, 3, "finishSleep", "");
    assert!(!poll(&mut s, false));
    let mut timer = s.events().into_iter().find(|e| e.running()).unwrap();
    timer.id = Id::new_v4();
    s.journal.outbox.clear();
    s.journal.recent.insert(timer.baby_id, vec![timer]);
    refresh(&mut s);
    assert!(rejected(3).contains("changed"));
    assert!(s.journal.outbox.is_empty());
    start(&s, 4, "finishSleep", "");
    refresh(&mut s);
    saved(&mut s);
    assert!(spoken(4).contains("finished"));
}

fn android(s: &State, id: u64, action: &str, value: &str, group: &str) {
    let snapshot = crate::app::shortcuts::bridge::android_snapshot(s);
    crate::app::shortcuts::bridge::submit_android(
        id,
        format!("{}/{action}", snapshot["scope"].as_str().unwrap()),
        value.to_owned(),
        snapshot[group].as_str().unwrap().to_owned(),
        unlocked,
    );
}

#[test]
fn android_requires_a_fresh_profile_and_selected_child_read_even_for_instant_logs() {
    let _guard = test_bridge();
    for cause in 0..4 {
        let mut s = signed_in();
        let baby = s.journal.selected.unwrap();
        android(&s, 1, "diaper", "wet", "diaper");
        android(&s, 2, "lastSide", "UTC", "family");
        assert!(!poll(&mut s, false));
        s.requests.clear();
        if cause == 0 {
            s.failed(Request::Profile, Error::Unavailable);
        } else {
            crate::app::shortcuts::bridge::profile_received();
        }
        match cause {
            0 => crate::app::shortcuts::bridge::recent_received(baby),
            1 => s.failed(Request::Recent(baby), Error::Unavailable),
            2 => (), // A superseded read isn't a verified response.
            _ => {
                crate::app::shortcuts::bridge::recent_received(baby);
                s.journal
                    .profile
                    .as_mut()
                    .unwrap()
                    .my_household
                    .as_mut()
                    .unwrap()
                    .id = Id::new_v4();
            }
        }
        assert!(poll(&mut s, false));
        rejected(1);
        rejected(2);
        assert!(s.journal.outbox.is_empty());
    }
}

#[test]
fn android_checks_what_was_shown_before_confirmation_and_reports_the_saved_nap() {
    let _guard = test_bridge();
    let mut s = signed_in();
    s.now = chrono::Utc::now();
    s.quick(Kind::Sleep);
    let mut nap = s.timer(&s.events(), Kind::Sleep).unwrap();
    nap.version = Some(1);
    s.journal.outbox.clear();
    s.journal.recent.insert(nap.baby_id, vec![nap.clone()]);
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::isolated(dir.path().to_owned());
    s.engine = Some(Engine::new(vault.clone(), std::sync::Arc::new(|| {})));

    assert_eq!(
        crate::app::shortcuts::bridge::android_snapshot(&s)["sleepActive"],
        true
    );
    android(&s, 1, "finishSleep", "", "sleep");
    nap.id = Id::new_v4();
    s.journal.recent.insert(nap.baby_id, vec![nap.clone()]);
    refresh(&mut s);
    assert!(rejected(1).contains("changed"));
    assert!(s.journal.outbox.is_empty());

    s.now += TimeDelta::minutes(73);
    android(&s, 2, "finishSleep", "", "sleep");
    refresh(&mut s);
    assert!(reply(2).is_none());
    saved(&mut s);
    assert!(spoken(2).contains("1 hour and 13 minutes"));
    assert_eq!(
        crate::app::shortcuts::bridge::android_snapshot(&s)["sleepActive"],
        false
    );
    let stored = vault.read().unwrap().journal;
    let event = stored.pending(nap.id).unwrap().change.event();
    assert_eq!(
        event.ended_at,
        Some(nap.started_at + TimeDelta::minutes(73))
    );

    android(&s, 3, "finishSleep", "", "sleep");
    refresh(&mut s);
    assert!(rejected(3).contains("isn’t running"));
    assert_eq!(s.journal.outbox.len(), 1);
}

#[test]
fn android_feed_and_pump_finishes_only_touch_the_requested_timer() {
    let _guard = test_bridge();
    let mut s = signed_in();
    s.now = chrono::Utc::now();
    let dir = tempfile::tempdir().unwrap();
    s.engine = Some(Engine::new(
        Vault::isolated(dir.path().to_owned()),
        std::sync::Arc::new(|| {}),
    ));
    for (index, (action, value, group)) in [
        ("breast", "right", "feed"),
        ("pump", "", "pump"),
        ("finishFeed", "", "feed"),
        ("finishPump", "", "pump"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = index as u64 + 1;
        s.now += TimeDelta::minutes(1);
        android(&s, id, action, value, group);
        refresh(&mut s);
        assert!(reply(id).is_none());
        saved(&mut s);
        assert!(spoken(id).contains("Saved on this phone"));
        assert_eq!(s.timer(&s.events(), Kind::Feed).is_some(), index < 2);
        assert_eq!(
            s.timer(&s.events(), Kind::Pump).is_some(),
            (1..=2).contains(&index)
        );
    }
}
