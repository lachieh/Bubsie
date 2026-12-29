use serde_json::Value;

use super::*;
use crate::{
    app::present,
    journal::Change,
    model::Feed,
    scenes,
    storage::{Owner, Server},
};

fn local(day: Day, hour: u32, minute: u32) -> Instant {
    Local
        .from_local_datetime(&day.and_hms_opt(hour, minute, 0).unwrap())
        .unwrap()
        .to_utc()
}

fn signed_in() -> State {
    let mut s = State::default();
    scenes::today(&mut s);
    s.owner = Some(Owner {
        server: Server {
            web: s.web.clone(),
            api: s.web.join("/graphql").unwrap(),
        },
        user: s.journal.profile.as_ref().unwrap().me.id,
    });
    s
}

fn empty_day() -> State {
    let mut s = signed_in();
    s.journal.recent.values_mut().for_each(Vec::clear);
    s
}

fn entry(s: &State, started: Instant, ended: Option<Instant>, details: Details) -> Event {
    Event {
        version: Some(1),
        logged_by_id: None,
        created_at: None,
        id: Id::new_v4(),
        baby_id: s.journal.selected.unwrap(),
        started_at: started,
        ended_at: ended,
        details,
    }
}

fn insert(s: &mut State, mut events: Vec<Event>) {
    events.sort_by_key(|e| std::cmp::Reverse(e.started_at));
    let baby = s.journal.selected.unwrap();
    s.journal.recent.insert(baby, events);
}

fn facts(s: &State) -> String {
    let widget = serde_json::to_value(s.widget().unwrap()).unwrap();
    widget["home"].to_string()
}

fn view_at(facts: &str, now: Instant) -> Value {
    let now = now.timestamp_millis();
    serde_json::from_str(&present(Some(facts), now, now, false)).unwrap()
}

fn view(s: &State) -> Value {
    view_at(&facts(s), s.now)
}

fn stat<'a>(view: &'a Value, kind: &str) -> &'a Value {
    let stats = view["stats"].as_array().unwrap();
    stats.iter().find(|s| s["kind"] == kind).unwrap()
}

fn action<'a>(view: &'a Value, kind: &str) -> &'a Value {
    let actions = view["actions"].as_array().unwrap();
    actions.iter().find(|a| a["kind"] == kind).unwrap()
}

/// The command Android sends for a tap on a button.
fn tapped(command: &Value, at: Instant, id: Id) -> String {
    let command = command.as_str().unwrap().replace("{id}", &id.to_string());
    format!("{command}?at={}&id={id}", at.timestamp_millis())
}

fn log(s: &mut State, kind: &str) -> (Id, String) {
    let id = Id::new_v4();
    let view = view(s);
    let button = action(&view, kind);
    let undo = tapped(&button["undo"], s.now, id);
    assert!(s.control(&tapped(&button["start"], s.now, id)));
    (id, undo)
}

fn diapers(s: &State) -> usize {
    let events = s.events();
    events.iter().filter(|e| e.kind() == Kind::Diaper).count()
}

#[test]
fn stats_use_the_homepage_wording_and_keep_it_current_without_the_app() {
    let s = signed_in();
    let saved = facts(&s);
    let now = view(&s);
    assert_eq!(stat(&now, "feed")["title"], "Fed");
    assert_eq!(stat(&now, "feed")["value"], "170 ml");
    assert_eq!(stat(&now, "feed")["since"], "18m ago");
    assert_eq!(stat(&now, "feed")["detail"], "Right breast");
    assert_eq!(stat(&now, "sleep")["value"], "3h 23m");
    assert_eq!(stat(&now, "sleep")["since"], "awake 55m");
    assert_eq!(stat(&now, "sleep")["detail"], "slept 1h 4m");
    assert_eq!(stat(&now, "diaper")["title"], "Diapers");
    assert_eq!(stat(&now, "diaper")["value"], "2");
    assert_eq!(stat(&now, "diaper")["spoken"], "Diapers, 2. 51m ago, Wet");
    assert_eq!(now["baby"], Value::Null);
    let later = view_at(&saved, s.now + TimeDelta::minutes(62));
    assert_eq!(stat(&later, "feed")["since"], "1h 20m ago");
    assert_eq!(stat(&later, "sleep")["since"], "awake 1h 57m");
    assert_eq!(stat(&later, "sleep")["value"], "3h 23m");
    // The homepage gives each stat its own shape and moves them on every day.
    let shapes = |view: &Value| -> Vec<u64> {
        let stats = view["stats"].as_array().unwrap();
        stats.iter().map(|s| s["shape"].as_u64().unwrap()).collect()
    };
    assert_eq!(shapes(&now), [6, 0, 1]);
    assert_eq!(
        shapes(&view_at(&saved, s.now + TimeDelta::days(1))),
        [0, 1, 2]
    );
}

#[test]
fn yesterdays_totals_are_never_shown_as_todays() {
    let s = signed_in();
    let saved = facts(&s);
    let midnight = midnight(s.today() + Days::new(1));
    let before = view_at(&saved, midnight - TimeDelta::seconds(1));
    assert_eq!(before["current"], true);
    assert_eq!(stat(&before, "diaper")["value"], "2");
    assert_eq!(before["next"], midnight.timestamp_millis());
    let after = view_at(&saved, midnight);
    assert_eq!(after["current"], false);
    for kind in ["feed", "sleep", "diaper"] {
        assert_eq!(stat(&after, kind)["value"], "—");
        assert!(stat(&after, kind)["since"].is_string());
    }
    assert_eq!(stat(&after, "feed")["title"], "Fed");
    assert_eq!(
        stat(&after, "diaper")["spoken"],
        "Diapers, None yet. 11h 32m ago, Wet"
    );
}

#[test]
fn a_running_sleep_grows_between_publishes_and_restarts_at_midnight() {
    let mut s = empty_day();
    let today = s.today();
    s.now = local(today, 22, 0);
    let sleep = Details::inferred(Kind::Sleep, &[]);
    let nap = entry(
        &s,
        local(today, 13, 0),
        Some(local(today, 14, 0)),
        sleep.clone(),
    );
    let night = entry(&s, local(today, 21, 30), None, sleep);
    insert(&mut s, vec![nap, night]);
    let saved = facts(&s);
    let now = view_at(&saved, s.now);
    assert_eq!(stat(&now, "sleep")["value"], "1h 30m");
    assert_eq!(stat(&now, "sleep")["since"], "asleep now");
    assert_eq!(stat(&now, "sleep")["detail"], Value::Null);
    assert_eq!(stat(&now, "sleep")["running"], true);
    let later = view_at(&saved, local(today, 23, 45));
    assert_eq!(stat(&later, "sleep")["value"], "3h 15m");
    let tomorrow = today + Days::new(1);
    let after = view_at(&saved, midnight(tomorrow));
    assert_eq!(stat(&after, "sleep")["value"], "—");
    let after = view_at(&saved, local(tomorrow, 0, 40));
    assert_eq!(stat(&after, "sleep")["value"], "40m");
    // The app agrees once it publishes again.
    s.now = local(tomorrow, 0, 40);
    assert_eq!(stat(&view(&s), "sleep")["value"], "40m");
}

#[test]
fn an_old_copy_stops_counting_a_timer_that_may_have_ended_elsewhere() {
    let mut s = empty_day();
    s.now = local(s.today(), 13, 0);
    let sleep = Details::inferred(Kind::Sleep, &[]);
    let nap = entry(&s, s.now - TimeDelta::minutes(20), None, sleep);
    insert(&mut s, vec![nap]);
    let seen = s.now.timestamp_millis();
    let now = (s.now + TimeDelta::hours(3)).timestamp_millis();
    let view = present(Some(&facts(&s)), now, seen, false);
    let view: Value = serde_json::from_str(&view).unwrap();
    assert_eq!(stat(&view, "sleep")["value"], "20m");
    assert_eq!(stat(&view, "sleep")["since"], Value::Null);
    assert_eq!(stat(&view, "sleep")["running"], false);
}

#[test]
fn hidden_and_signed_out_views_carry_no_family_data() {
    let mut s = signed_in();
    let mut other = s.baby().unwrap().clone();
    other.id = Id::new_v4();
    let profile = s.journal.profile.as_mut().unwrap();
    profile.my_babies.push(other);
    s.quick(Kind::Sleep);
    let saved = facts(&s);
    let now = s.now.timestamp_millis();
    assert_eq!(view_at(&saved, s.now)["baby"], "Olive");
    let hidden = present(Some(&saved), now, now, true);
    let signed_out = present(Some("{}"), now, now, false);
    for text in [&hidden, &signed_out, &present(None, now, now, false)] {
        let view: Value = serde_json::from_str(text).unwrap();
        assert_eq!(view["scope"], Value::Null);
        assert_eq!(view["baby"], Value::Null);
        for stat in view["stats"].as_array().unwrap() {
            assert_eq!(stat["value"], "—");
            assert_eq!(stat["since"], Value::Null);
            assert_eq!(stat["detail"], Value::Null);
        }
        for action in view["actions"].as_array().unwrap() {
            assert!(
                ["start", "finish", "undo", "timer", "last"]
                    .iter()
                    .all(|k| action[k].is_null())
            );
        }
    }
    let baby = s.journal.selected.unwrap().to_string();
    assert!(!hidden.contains("Olive") && !hidden.contains(&baby));
}

#[test]
fn the_palette_follows_the_app_theme_and_reports_when_it_changes() {
    let mut s = signed_in();
    let day = s.today();
    let dark =
        |s: &State, hour, minute| view_at(&facts(s), local(day, hour, minute))["dark"].clone();
    s.journal.prefs.theme = Theme::Auto;
    let system = serde_json::json!([false, true]);
    let night = serde_json::json!([true, true]);
    assert_eq!(dark(&s, 6, 59), night);
    assert_eq!(dark(&s, 7, 0), system);
    assert_eq!(dark(&s, 19, 59), system);
    assert_eq!(dark(&s, 20, 0), night);
    let next = |s: &State, at| view_at(&facts(s), at)["next"].as_i64().unwrap();
    let millis = |time: Instant| time.timestamp_millis();
    assert_eq!(next(&s, local(day, 3, 0)), millis(local(day, 7, 0)));
    assert_eq!(next(&s, local(day, 7, 0)), millis(local(day, 20, 0)));
    let midnight = midnight(day + Days::new(1));
    assert_eq!(next(&s, local(day, 20, 0)), millis(midnight));
    for (theme, always) in [(Theme::Light, false), (Theme::Dark, true)] {
        s.journal.prefs.theme = theme;
        assert_eq!(dark(&s, 3, 0), serde_json::json!([always, always]));
        assert_eq!(next(&s, local(day, 3, 0)), millis(midnight));
    }
}

#[test]
fn a_button_logs_exactly_what_it_shows() {
    let mut s = signed_in();
    let now = view(&s);
    assert_eq!(action(&now, "feed")["variant"], "Bottle");
    assert_eq!(action(&now, "sleep")["variant"], "Crib");
    assert_eq!(action(&now, "diaper")["variant"], "Wet");
    s.variants.insert(
        Kind::Feed,
        Details::Feed {
            feed: Feed::Breast {
                side: Some(crate::model::Side::Right),
            },
            notes: None,
        },
    );
    let button = action(&view(&s), "feed").clone();
    assert_eq!(button["variant"], "Breast · Right");
    // A cold start has forgotten the choice made in the app.
    s.variants.clear();
    let id = Id::new_v4();
    assert!(s.control(&tapped(&button["start"], s.now, id)));
    let started = s.event(id).unwrap();
    assert!(started.running());
    assert_eq!(concise(&started.details), "Breast · Right");
}

#[test]
fn a_timer_starts_and_ends_when_tapped_however_late_the_app_wakes() {
    let mut s = signed_in();
    let id = Id::new_v4();
    let tap = s.now;
    let button = action(&view(&s), "sleep").clone();
    let start = tapped(&button["start"], tap, id);
    let finish = tapped(&button["finish"], tap + TimeDelta::seconds(5), id);
    s.now = tap + TimeDelta::seconds(9);
    assert!(s.control(&start));
    assert_eq!(s.now, tap + TimeDelta::seconds(9));
    assert_eq!(s.event(id).unwrap().started_at, tap);
    let live = action(&view(&s), "sleep").clone();
    assert_eq!(live["timer"]["id"], id.to_string());
    assert_eq!(live["start"], Value::Null);
    assert!(s.control(&finish));
    let ended = s.event(id).unwrap().ended_at;
    assert_eq!(ended, Some(tap + TimeDelta::seconds(5)));
    assert_eq!(s.journal.outbox.len(), 2);
}

#[test]
fn repeated_and_expired_taps_never_make_a_second_entry() {
    for kind in ["feed", "sleep", "diaper"] {
        let mut s = signed_in();
        let button = action(&view(&s), kind).clone();
        let first = tapped(&button["start"], s.now, Id::new_v4());
        let second = tapped(&button["start"], s.now, Id::new_v4());
        assert!(s.control(&first));
        assert!(!s.control(&first));
        assert!(!s.control(&second));
        assert_eq!(s.journal.outbox.len(), 1);
        let mut s = signed_in();
        s.now += TimeDelta::seconds(61);
        assert!(!s.control(&first));
        assert!(s.journal.outbox.is_empty());
    }
    // Neither can a fresh button straight after the last entry.
    let mut s = signed_in();
    log(&mut s, "diaper");
    let button = action(&view(&s), "diaper").clone();
    assert!(!s.control(&tapped(&button["start"], s.now, Id::new_v4())));
    s.now += TimeDelta::seconds(3);
    assert!(s.control(&tapped(&button["start"], s.now, Id::new_v4())));
}

#[test]
fn taps_belong_to_one_server_caregiver_and_baby() {
    let original = signed_in();
    let button = action(&view(&original), "diaper").clone();
    let tap = tapped(&button["start"], original.now, Id::new_v4());
    let mut s = signed_in();
    s.owner.as_mut().unwrap().server.api = s.web.join("/other").unwrap();
    assert!(!s.control(&tap));
    let mut s = signed_in();
    let mut other = s.baby().unwrap().clone();
    other.id = Id::new_v4();
    let events = s.events();
    s.journal
        .profile
        .as_mut()
        .unwrap()
        .my_babies
        .push(other.clone());
    s.journal.recent.insert(other.id, events);
    s.journal.selected = Some(other.id);
    assert!(!s.control(&tap));
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn undo_removes_only_the_entry_this_device_just_logged() {
    let mut s = signed_in();
    let before = diapers(&s);
    let older = s.events().into_iter().find(|e| e.kind() == Kind::Diaper);
    let (id, undo) = log(&mut s, "diaper");
    assert_eq!(diapers(&s), before + 1);
    // The previous diaper is not this widget's to remove.
    let stale = undo.replace(&id.to_string(), &older.unwrap().id.to_string());
    assert!(!s.control(&stale));
    assert_eq!(diapers(&s), before + 1);
    assert!(s.control(&undo));
    assert_eq!(diapers(&s), before);
    assert!(!s.control(&undo));
    assert_eq!(diapers(&s), before);
}

#[test]
fn undo_expires_and_stays_with_its_baby() {
    let mut s = signed_in();
    let (id, _) = log(&mut s, "diaper");
    let button = action(&view(&s), "diaper").clone();
    let logged = s.now;
    s.now += TimeDelta::seconds(11);
    assert!(!s.control(&tapped(&button["undo"], s.now, id)));
    // The tap has to be in time, not its delivery.
    s.now = logged + TimeDelta::seconds(20);
    let mut other = s.baby().unwrap().clone();
    let first = other.id;
    other.id = Id::new_v4();
    s.journal
        .profile
        .as_mut()
        .unwrap()
        .my_babies
        .push(other.clone());
    s.journal.recent.insert(other.id, vec![]);
    s.journal.selected = Some(other.id);
    let undo = tapped(&button["undo"], logged + TimeDelta::seconds(8), id);
    assert!(!s.control(&undo));
    let foreign = action(&view(&s), "diaper")["undo"].clone();
    assert!(!s.control(&tapped(&foreign, logged + TimeDelta::seconds(8), id)));
    s.journal.selected = Some(first);
    assert!(s.event(id).is_some());
    assert!(s.control(&undo));
    assert!(s.event(id).is_none());
}

#[test]
fn undo_survives_a_restart_and_works_after_the_entry_has_synced() {
    let mut s = signed_in();
    let (id, undo) = log(&mut s, "diaper");
    let saved = serde_json::to_string(&s.journal.snapshot()).unwrap();
    s.journal = serde_json::from_str(&saved).unwrap();
    let pending = s.journal.outbox[0].clone();
    let mut row = pending.change.event().clone();
    row.version = Some(1);
    s.journal.acknowledge(pending.id, Some(row));
    assert!(s.journal.outbox.is_empty());
    assert!(s.control(&undo));
    assert!(s.event(id).is_none());
    assert_eq!(s.journal.outbox.len(), 1);
    assert_eq!(s.journal.outbox[0].base, Some(1));
    assert!(matches!(&s.journal.outbox[0].change, Change::Delete(e) if e.id == id));
}

#[test]
fn undo_is_only_offered_for_entries_logged_from_the_widget() {
    let mut s = signed_in();
    s.quick(Kind::Diaper);
    let id = s.events()[0].id;
    let button = action(&view(&s), "diaper").clone();
    assert!(!s.control(&tapped(&button["undo"], s.now, id)));
    let button = action(&view(&s), "sleep").clone();
    let timer = Id::new_v4();
    assert!(s.control(&tapped(&button["start"], s.now, timer)));
    assert!(!s.control(&tapped(&button["undo"], s.now, timer)));
    assert!(s.event(timer).is_some());
}

#[test]
fn a_paused_timer_keeps_its_time_and_can_still_be_finished() {
    let mut s = signed_in();
    let id = Id::new_v4();
    let button = action(&view(&s), "feed").clone();
    assert!(s.control(&tapped(&button["start"], s.now, id)));
    s.now += TimeDelta::seconds(491);
    let pause = s.controls()["feed"]["toggle"].as_str().unwrap().to_owned();
    assert!(s.control(&pause));
    s.now += TimeDelta::minutes(5);
    let timer = action(&view(&s), "feed")["timer"].clone();
    assert_eq!(timer["elapsed_seconds"], 491);
    let finish = format!(
        "{}?at={}",
        timer["finish"].as_str().unwrap(),
        s.now.timestamp_millis()
    );
    assert!(s.control(&finish));
    let button = action(&view(&s), "feed").clone();
    assert_eq!(button["timer"], Value::Null);
    assert!(button["start"].is_string());
}

#[test]
fn the_widget_counts_in_the_devices_own_clock() {
    let mut s = signed_in();
    // This device runs ninety seconds behind the server.
    s.journal.clock_offset_ms = 90_000;
    let device = s.now - TimeDelta::seconds(90);
    let id = Id::new_v4();
    let button = action(&view_at(&facts(&s), device), "sleep").clone();
    assert!(s.control(&tapped(&button["start"], device, id)));
    assert_eq!(s.event(id).unwrap().started_at, s.now);
    let shown = view_at(&facts(&s), device);
    let timer = &action(&shown, "sleep")["timer"];
    assert_eq!(timer["started"], device.timestamp_millis());
}

#[test]
fn design_values_come_from_the_stylesheet_and_shared_drawings() {
    let tokens: Value = serde_json::from_str(&crate::ui::tokens()).unwrap();
    let argb = |theme: &str, name: &str| tokens[theme][name].as_i64().unwrap() as u32;
    let channels = |argb: u32| argb.to_be_bytes().map(i16::from);
    for (theme, name, expected) in [
        ("light", "feed-100", 0xffcc_e6cc),
        ("light", "primary-500", 0xff65_5f35),
        ("dark", "surface", 0xff0e_0b05),
    ] {
        let pairs = channels(argb(theme, name))
            .into_iter()
            .zip(channels(expected));
        assert!(
            pairs.into_iter().all(|(a, b)| (a - b).abs() <= 1),
            "{theme} {name}"
        );
    }
    let shapes = tokens["shapes"].as_array().unwrap();
    assert_eq!(shapes.len(), 7);
    assert!((shapes[0][0].as_f64().unwrap() - 0.6).abs() < 1e-6);
    for name in ["feed", "sleep", "diaper", "check", "undo", "lock"] {
        assert!(tokens["icons"][name].as_str().unwrap().starts_with('M'));
    }
}
