use super::*;
use crate::{
    app::shortcuts::{TimerGap, bridge::activity_snapshot},
    model::{Details, Feed, Side},
    scenes,
    storage::{Owner, Server},
};

fn family() -> State {
    let mut s = State::default();
    scenes::today(&mut s);
    s.owner = Some(Owner {
        server: Server {
            web: s.web.clone(),
            api: s.web.join("/graphql").unwrap(),
        },
        user: s.journal.profile.as_ref().unwrap().me.id,
    });
    s.home_profile_verified = true;
    s.observe_home(s.journal.selected.unwrap());
    s
}

fn snapshot(s: &State) -> Value {
    serde_json::from_str::<Value>(&activity_snapshot(s)).unwrap()["home"].take()
}

fn command(s: &State, kind: Kind) -> String {
    let command = snapshot(s)["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["kind"] == kind.key())
        .unwrap()["command"]
        .as_str()
        .unwrap()
        .to_owned();
    format!("{command}/{}", Id::new_v4())
}

#[test]
fn the_timeline_carries_only_widget_facts_and_runs_in_device_time() {
    let mut s = family();
    s.journal.clock_offset_ms = 90000;
    s.quick(Kind::Sleep);
    let day = snapshot(&s);
    let device = s.now.timestamp_millis() - 90000;
    assert_eq!(day["baby"], "Olive");
    assert_eq!(day["actions"][1]["start"], device);
    assert_eq!(day["frames"].as_array().unwrap().len(), 6);
    assert_eq!(day["frames"][0]["at"], device);
    assert_eq!(day["frames"][0]["stats"][0]["value"], "170 ml");
    assert_eq!(day["frames"][0]["stats"][0]["since"], "18m ago");
    assert_eq!(day["frames"][1]["stats"][0]["since"], "23m ago");
    assert_eq!(day["frames"][1]["stats"][1]["value"], "3h 28m");
    assert_eq!(day["expires"], device + LIFETIME.num_milliseconds());
    let json = day.to_string();
    for forbidden in [
        "sam@example.test",
        "sunnyday",
        "metadata",
        "https:",
        "notes",
        "refreshToken",
    ] {
        assert!(!json.contains(forbidden));
    }
    if let Some(path) = std::env::var_os("BUBSIE_HOME_TEST_SNAPSHOT") {
        std::fs::write(path, json).unwrap();
    }
}

#[test]
fn stale_snapshots_expire_even_when_unrelated_app_state_changes() {
    let mut s = family();
    let action = command(&s, Kind::Diaper);
    s.now += LIFETIME;
    assert!(snapshot(&s).is_null());
    assert_ne!(s.shortcut("widget", &action), "Accepted");
    let tomorrow = midnight(s.today() + Days::new(1));
    s.now = tomorrow - TimeDelta::minutes(3);
    s.observe_home(s.journal.selected.unwrap());
    let action = command(&s, Kind::Diaper);
    let home = snapshot(&s);
    assert_eq!(home["expires"], tomorrow.timestamp_millis());
    assert_eq!(home["frames"].as_array().unwrap().len(), 1);
    s.now = tomorrow;
    assert!(snapshot(&s).is_null());
    s.observe_home(s.journal.selected.unwrap());
    assert_eq!(snapshot(&s)["frames"][0]["stats"][2]["value"], "—");
    assert_ne!(s.shortcut("widget", &action), "Accepted");
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn a_saved_button_never_follows_a_family_or_profile_change() {
    for case in 0..13 {
        let mut s = family();
        let tap = command(&s, Kind::Diaper);
        let baby = s.baby().unwrap().clone();
        let profile = s.journal.profile.as_mut().unwrap();
        match case {
            0 => s.owner = None,
            1 => s.owner.as_mut().unwrap().server.api = s.web.join("/new").unwrap(),
            2 => s.owner.as_mut().unwrap().user = Id::new_v4(),
            3 => profile.archived_babies.push(baby.clone()),
            4 => profile.household_members.clear(),
            5 => s.journal.prefs.station = true,
            6 => s.unsaved = true,
            7 => s.waiting_for_recent = Some((baby.id, s.now)),
            8 => {
                s.timer_gaps.insert(baby.id, TimerGap::Denied);
            }
            9 => s.web = "https://another.test".parse().unwrap(),
            10 => {
                let mut other = baby.clone();
                other.id = Id::new_v4();
                s.journal.selected = Some(other.id);
                s.journal.recent.insert(other.id, vec![]);
                profile.my_babies.push(other);
            }
            11 => profile.my_household.as_mut().unwrap().id = Id::new_v4(),
            12 => profile.my_babies[0].name = "Juniper".into(),
            _ => unreachable!(),
        }
        if !matches!(case, 11 | 12) {
            assert!(snapshot(&s).is_null(), "case {case}");
        }
        assert_ne!(s.shortcut("widget", &tap), "Accepted", "case {case}");
        assert!(s.journal.outbox.is_empty(), "case {case}");
    }
}

#[test]
fn the_widget_logs_what_it_shows_and_only_finishes_the_displayed_segment() {
    let mut s = family();
    let diaper = command(&s, Kind::Diaper);
    assert_eq!(s.shortcut("widget", &diaper), "Accepted");
    s.now += TimeDelta::seconds(4);
    assert_ne!(s.shortcut("widget", &diaper), "Accepted");
    assert_eq!(s.journal.outbox.len(), 1);
    for kind in [Kind::Feed, Kind::Sleep] {
        let start = command(&s, kind);
        let details = s.suggested(kind, &s.events());
        assert_eq!(s.shortcut("widget", &start), "Accepted");
        let timer = s.timer(&s.events(), kind).unwrap();
        assert_eq!(timer.details, details);
        let finish = command(&s, kind);
        assert_ne!(s.shortcut("widget", &finish), "Accepted");
        s.now += TimeDelta::seconds(5);
        assert_eq!(s.shortcut("widget", &finish), "Accepted");
        assert!(s.timer(&s.events(), kind).is_none());
        s.now += TimeDelta::seconds(5);
        assert_ne!(s.shortcut("widget", &start), "Accepted");
        s.quick(kind);
        assert_ne!(s.shortcut("widget", &finish), "Accepted");
        assert!(s.timer(&s.events(), kind).unwrap().running());
    }
}

#[test]
fn a_delayed_duplicate_cannot_recreate_an_undone_diaper() {
    let mut s = family();
    let diaper = command(&s, Kind::Diaper);
    assert_eq!(s.shortcut("widget", &diaper), "Accepted");
    let id = s.journal.outbox[0].change.event().id;
    assert_eq!(id.to_string(), diaper.rsplit('/').next().unwrap());
    s.journal.outbox.clear();
    s.now += TimeDelta::minutes(2);
    assert_ne!(s.shortcut("widget", &diaper), "Accepted");
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn a_changed_suggestion_and_a_pause_invalidate_old_buttons() {
    let mut s = family();
    let start = command(&s, Kind::Feed);
    s.variants.insert(
        Kind::Feed,
        Details::Feed {
            feed: Feed::Breast {
                side: Some(Side::Right),
            },
            notes: None,
        },
    );
    assert_ne!(s.shortcut("widget", &start), "Accepted");
    s.quick(Kind::Feed);
    s.now += TimeDelta::seconds(12);
    let old = command(&s, Kind::Feed);
    let pause = s.controls()["feed"]["toggle"].as_str().unwrap().to_owned();
    assert!(s.control(&pause));
    assert_ne!(s.shortcut("widget", &old), "Accepted");
    assert_eq!(snapshot(&s)["actions"][0]["paused"], 12);
    let done = command(&s, Kind::Feed);
    assert_eq!(s.shortcut("widget", &done), "Accepted");
    assert!(s.timer(&s.events(), Kind::Feed).is_none());
}
