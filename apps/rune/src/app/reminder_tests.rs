use super::*;
use crate::{
    app::{TimerAction, shortcuts::bridge::activity_snapshot},
    model::{Event, Reminder},
};
use serde_json::Value;

fn enable(s: &mut State, kind: Kind, minutes: u16) {
    s.set_reminder(
        s.baby().unwrap().id,
        kind,
        Reminder {
            enabled: true,
            minutes,
        },
    );
}

fn snapshot(s: &State) -> Value {
    let ios: Value = serde_json::from_str(&activity_snapshot(s)).unwrap();
    let android = s.control_update(&[]);
    assert_eq!(ios["reminders"], android["reminders"]);
    ios["reminders"].clone()
}

fn deadline(s: &State, kind: Kind) -> Option<i64> {
    let scope = s.control_scope(s.journal.selected.unwrap()).unwrap();
    snapshot(s)["items"][format!("{scope}/{}", kind.key())].as_i64()
}

#[test]
fn shared_reminders_use_each_events_anchor_and_the_phones_clock() {
    let mut s = signed_in();
    s.journal.clock_offset_ms = 200_000;
    assert_eq!(snapshot(&s)["enabled"], false);
    for (kind, since) in [
        (Kind::Feed, 18),
        (Kind::Pump, 190),
        (Kind::Sleep, 55),
        (Kind::Diaper, 51),
    ] {
        enable(&mut s, kind, 240);
        let expected = s.now + TimeDelta::minutes(240 - since);
        assert_eq!(
            deadline(&s, kind),
            Some(expected.timestamp_millis() - 200_000)
        );
    }
    enable(&mut s, Kind::Note, 60);
    let day = snapshot(&s);
    assert_eq!(day["items"].as_object().unwrap().len(), 4);
    assert_eq!(day["silent"], false);
    assert!(!day.to_string().contains("Olive"));
    s.journal.prefs.night_mode = true;
    s.journal = serde_json::from_slice(&serde_json::to_vec(&s.journal).unwrap()).unwrap();
    let night = snapshot(&s);
    assert_eq!(night["items"], day["items"]);
    assert_eq!(night["silent"], true);
    s.now += TimeDelta::days(1);
    assert_eq!(
        snapshot(&s),
        night,
        "passing a deadline never generates a repeat"
    );
}

#[test]
fn reminders_follow_unsent_changes_undo_and_another_caregivers_log() {
    let mut s = signed_in();
    let baby = s.baby().unwrap().id;
    enable(&mut s, Kind::Diaper, 60);
    let first = deadline(&s, Kind::Diaper).unwrap();
    s.quick(Kind::Diaper);
    let at = |s: &State, minutes| Some((s.now + TimeDelta::minutes(minutes)).timestamp_millis());
    assert_eq!(deadline(&s, Kind::Diaper), at(&s, 60));
    s.undo();
    assert_eq!(deadline(&s, Kind::Diaper), Some(first));
    s.journal.outbox.clear();
    let mut remote = s
        .events()
        .into_iter()
        .find(|e| e.kind() == Kind::Diaper)
        .unwrap();
    remote.id = Id::new_v4();
    remote.logged_by_id = Some(Id::new_v4());
    remote.started_at = s.now - TimeDelta::minutes(10);
    let future = Event {
        started_at: s.now + TimeDelta::hours(4),
        id: Id::new_v4(),
        ..remote.clone()
    };
    reply(
        &mut s,
        Request::Recent(baby),
        Reply::Events(vec![future, remote.clone()]),
    );
    assert_eq!(deadline(&s, Kind::Diaper), at(&s, 50));
    let edited = Event {
        started_at: s.now - TimeDelta::minutes(20),
        ..remote.clone()
    };
    s.journal.queue(
        Change::Edit {
            before: remote,
            after: edited.clone(),
        },
        s.now,
    );
    assert_eq!(deadline(&s, Kind::Diaper), at(&s, 40));
    let pending = s
        .journal
        .queue(Change::Delete(edited), s.now + TimeDelta::seconds(5));
    assert_eq!(deadline(&s, Kind::Diaper), None);
    assert!(s.journal.undo_delete(pending, s.now));
    assert_eq!(deadline(&s, Kind::Diaper), at(&s, 40));
}

#[test]
fn running_and_paused_timers_suppress_reminders_until_finished() {
    let mut s = signed_in();
    enable(&mut s, Kind::Sleep, 90);
    assert!(deadline(&s, Kind::Sleep).is_some());
    s.quick(Kind::Sleep);
    assert_eq!(deadline(&s, Kind::Sleep), None);
    let sleep = s.events()[0].id;
    s.now += TimeDelta::minutes(50);
    assert!(s.timer_action(sleep, TimerAction::Pause));
    assert_eq!(deadline(&s, Kind::Sleep), None);
    let wake = s.now;
    s.now += TimeDelta::minutes(1);
    assert!(s.timer_action(sleep, TimerAction::Finish));
    assert_eq!(
        deadline(&s, Kind::Sleep),
        Some((wake + TimeDelta::minutes(90)).timestamp_millis())
    );
}

#[test]
fn offline_reminders_keep_their_deadline_but_access_denial_withdraws_them() {
    let mut s = signed_in();
    let baby = s.baby().unwrap().id;
    enable(&mut s, Kind::Feed, 120);
    let at = deadline(&s, Kind::Feed).unwrap();
    s.failed(Request::Recent(baby), Error::Unavailable);
    assert_eq!(deadline(&s, Kind::Feed), Some(at));
    s.failed(Request::Recent(baby), Error::Unauthorized);
    assert_eq!(deadline(&s, Kind::Feed), None);
    let recent = s.events();
    reply(&mut s, Request::Recent(baby), Reply::Events(recent));
    assert_eq!(deadline(&s, Kind::Feed), Some(at));
    s.owner.as_mut().unwrap().user = Id::new_v4();
    assert_eq!(snapshot(&s)["enabled"], false);
    assert_eq!(deadline(&s, Kind::Feed), None);
}

#[test]
fn per_child_reminders_survive_switches_and_clear_on_removal_or_sign_out() {
    let mut s = signed_in();
    let first = s.baby().unwrap().id;
    let mut second = s.baby().unwrap().clone();
    second.id = Id::new_v4();
    let next = second.id;
    let mut profile = s.journal.profile.clone().unwrap();
    profile.my_babies.push(second);
    s.journal.set_profile(profile.clone());
    s.journal.recent.insert(next, vec![]);
    enable(&mut s, Kind::Feed, 0);
    assert_eq!(s.reminder(first, Kind::Feed).minutes, Reminder::STEP);
    s.journal.selected = Some(next);
    assert!(!s.reminder(next, Kind::Feed).enabled);
    enable(&mut s, Kind::Diaper, u16::MAX);
    assert_eq!(s.reminder(next, Kind::Diaper).minutes, Reminder::MAX);
    s.quick(Kind::Diaper);
    assert_eq!(snapshot(&s)["items"].as_object().unwrap().len(), 2);
    profile.my_babies.remove(0);
    s.show_profile(profile);
    assert!(!s.journal.prefs.reminders.contains_key(&first));
    assert_eq!(snapshot(&s)["items"].as_object().unwrap().len(), 1);
    s.signed_out();
    assert_eq!(snapshot(&s)["items"], serde_json::json!({}));
    assert_eq!(snapshot(&s)["enabled"], false);
}
