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

/// A timer start gives up when the widget rolls it back.
fn until(command: &str, time: Instant) -> String {
    format!("{command}&until={}", time.timestamp_millis())
}

/// Done, before Bubsie has answered the start.
fn ended(command: &str, time: Instant) -> String {
    format!("{command}&end={}", time.timestamp_millis())
}

fn sync(s: &mut State) {
    while let Some(pending) = s.journal.outbox.first().cloned() {
        let mut row = pending.change.event().clone();
        row.version = Some(row.version.unwrap_or_default() + 1);
        let saved = (!matches!(pending.change, Change::Delete(_))).then_some(row);
        assert!(s.journal.acknowledge(pending.id, saved).is_some());
    }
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
                ["start", "undo", "timer"]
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
fn a_timer_finished_before_bubsie_woke_is_saved_whichever_command_arrives_first() {
    for start_first in [true, false] {
        for late in [TimeDelta::seconds(9), TimeDelta::hours(2)] {
            let mut s = signed_in();
            let id = Id::new_v4();
            let tap = s.now;
            let start = tapped(&action(&view(&s), "sleep")["start"], tap, id);
            let done = ended(&start, tap + TimeDelta::seconds(5));
            let start = until(&start, tap + TimeDelta::seconds(18));
            s.now = tap + late;
            let clock = s.now;
            if start_first {
                assert_eq!(s.control(&start), late < TimeDelta::seconds(18));
            }
            assert!(s.control(&done));
            assert_eq!(s.now, clock);
            // Its own start, run again or late, must not leave a timer running.
            s.control(&start);
            assert!(s.control(&done));
            let saved = s.event(id).unwrap();
            assert_eq!(saved.started_at, tap);
            assert_eq!(saved.ended_at, Some(tap + TimeDelta::seconds(5)));
            assert!(s.events().iter().all(|e| !e.running()));
        }
    }
}

#[test]
fn a_timer_never_starts_after_the_widget_has_rolled_it_back() {
    let mut s = signed_in();
    let id = Id::new_v4();
    let tap = s.now;
    let start = tapped(&action(&view(&s), "sleep")["start"], tap, id);
    let start = until(&start, tap + TimeDelta::seconds(18));
    s.now = tap + TimeDelta::seconds(19);
    assert!(!s.control(&start));
    assert!(s.journal.outbox.is_empty());
    s.now = tap + TimeDelta::seconds(18);
    assert!(s.control(&start));
    assert_eq!(s.event(id).unwrap().started_at, tap);
    // Done on a running timer is rolled back too, so it cannot stop it later.
    let finish = action(&view(&s), "sleep")["timer"]["finish"].clone();
    let finish = format!(
        "{}?at={}",
        finish.as_str().unwrap(),
        s.now.timestamp_millis()
    );
    let finish = until(&finish, s.now + TimeDelta::seconds(18));
    s.now += TimeDelta::seconds(19);
    assert!(!s.control(&finish));
    assert!(s.event(id).unwrap().running());
    s.now -= TimeDelta::seconds(5);
    assert!(s.control(&finish));
    s.now += TimeDelta::minutes(5);
    // Run again, it still reports that the timer is over.
    assert!(s.control(&finish));
    assert_eq!(s.journal.outbox.len(), 2);
}

#[test]
fn repeated_taps_never_make_a_second_entry() {
    for kind in ["feed", "sleep", "diaper"] {
        let mut s = signed_in();
        let count = s.events().len();
        let button = action(&view(&s), kind).clone();
        let first = tapped(&button["start"], s.now, Id::new_v4());
        let second = tapped(&button["start"], s.now, Id::new_v4());
        assert!(s.control(&first));
        // The same tap again holds without doing anything. Another at that moment is refused.
        assert!(s.control(&first));
        assert!(!s.control(&second));
        assert_eq!(s.events().len(), count + 1);
        sync(&mut s);
        s.now += TimeDelta::hours(1);
        assert!(s.control(&first));
        assert!(s.journal.outbox.is_empty());
        // Not even after someone has deleted it.
        let entry = s.events()[0].clone();
        s.journal.queue(Change::Delete(entry), s.now);
        sync(&mut s);
        let left = s.events().len();
        assert!(s.control(&first));
        assert_eq!(s.events().len(), left);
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
    let changes = s.journal.outbox.len();
    assert!(s.control(&undo));
    assert_eq!(s.journal.outbox.len(), changes);
    assert_eq!(diapers(&s), before);
}

#[test]
fn undo_expires_and_follows_its_own_entry_to_another_baby() {
    let mut s = signed_in();
    let (id, _) = log(&mut s, "diaper");
    let button = action(&view(&s), "diaper").clone();
    let logged = s.now;
    s.now += TimeDelta::seconds(11);
    assert!(!s.control(&tapped(&button["undo"], s.now, id)));
    // The tap has to be in time, not its delivery.
    s.now = logged + TimeDelta::hours(1);
    let first = s.journal.selected.unwrap();
    let mut other = s.baby().unwrap().clone();
    other.id = Id::new_v4();
    let profile = s.journal.profile.as_mut().unwrap();
    profile.my_babies.push(other.clone());
    s.journal.recent.insert(other.id, vec![]);
    s.journal.selected = Some(other.id);
    let tap = logged + TimeDelta::seconds(8);
    let foreign = action(&view(&s), "diaper")["undo"].clone();
    assert!(!s.control(&tapped(&foreign, tap, id)));
    // The parent has seen it undone, so a new selection must not keep it.
    assert!(s.control(&tapped(&button["undo"], tap, id)));
    assert_eq!(s.journal.selected, Some(other.id));
    s.journal.selected = Some(first);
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

#[test]
fn a_diaper_the_widget_showed_as_logged_is_saved_at_its_tap_however_late() {
    let mut s = signed_in();
    let before = diapers(&s);
    let id = Id::new_v4();
    let tap = s.now;
    let start = tapped(&action(&view(&s), "diaper")["start"], tap, id);
    // Someone logs another while Android holds this one back.
    s.now += TimeDelta::minutes(20);
    s.quick(Kind::Diaper);
    s.now += TimeDelta::hours(3);
    // It still belongs to one server, caregiver and baby.
    let owner = s.owner.clone();
    s.owner.as_mut().unwrap().server.api = s.web.join("/other").unwrap();
    assert!(!s.control(&start));
    s.owner = owner;
    let selected = s.journal.selected.replace(Id::new_v4());
    assert!(!s.control(&start));
    s.journal.selected = selected;
    assert_eq!(diapers(&s), before + 1);
    assert!(s.control(&start));
    let saved = s.event(id).unwrap();
    assert_eq!((saved.started_at, saved.created_at), (tap, Some(tap)));
    assert_eq!(diapers(&s), before + 2);
}

#[test]
fn handled_taps_do_not_pile_up() {
    let mut s = signed_in();
    let (first, _) = log(&mut s, "diaper");
    for _ in 0..40 {
        s.now += TimeDelta::minutes(1);
        log(&mut s, "diaper");
    }
    assert_eq!(s.journal.handled_taps.len(), HANDLED_TAPS);
    assert!(s.handled_tap(first).is_none());
}

#[test]
fn undo_wins_when_it_arrives_before_the_diaper() {
    let mut s = signed_in();
    let before = diapers(&s);
    let id = Id::new_v4();
    let button = action(&view(&s), "diaper").clone();
    let start = tapped(&button["start"], s.now, id);
    let undo = tapped(&button["undo"], s.now + TimeDelta::seconds(2), id);
    s.now += TimeDelta::seconds(3);
    assert!(s.control(&undo));
    assert!(s.journal.outbox.is_empty());
    // Android retries an interrupted job half a minute later, perhaps in a new process.
    let saved = serde_json::to_string(&s.journal.snapshot()).unwrap();
    s.journal = serde_json::from_str(&saved).unwrap();
    s.now += TimeDelta::seconds(30);
    assert!(!s.control(&start));
    assert_eq!(diapers(&s), before);
    // The next diaper is its own entry.
    log(&mut s, "diaper");
    assert_eq!(diapers(&s), before + 1);
}

#[test]
fn a_repeated_job_cannot_bring_back_an_undone_diaper() {
    let mut s = signed_in();
    let before = diapers(&s);
    let id = Id::new_v4();
    let button = action(&view(&s), "diaper").clone();
    let start = tapped(&button["start"], s.now, id);
    let undo = tapped(&button["undo"], s.now + TimeDelta::seconds(2), id);
    assert!(s.control(&start));
    s.now += TimeDelta::seconds(3);
    assert!(s.control(&undo));
    // Once both have synced, nothing in the log shows that it ever existed.
    sync(&mut s);
    s.now += TimeDelta::seconds(30);
    let saved = serde_json::to_string(&s.journal.snapshot()).unwrap();
    s.journal = serde_json::from_str(&saved).unwrap();
    assert!(!s.control(&start));
    assert!(s.journal.outbox.is_empty());
    assert_eq!(diapers(&s), before);
}

#[test]
fn another_caregivers_earlier_diaper_does_not_refuse_yours() {
    let mut s = signed_in();
    let id = Id::new_v4();
    let start = tapped(&action(&view(&s), "diaper")["start"], s.now, id);
    // Logged before the tap, but this phone had not synced it.
    let time = s.now - TimeDelta::minutes(10);
    let theirs = entry(&s, time, Some(time), Details::inferred(Kind::Diaper, &[]));
    let mut events = s.events();
    events.push(theirs);
    insert(&mut s, events);
    let before = diapers(&s);
    s.now += TimeDelta::seconds(9);
    assert!(s.control(&start));
    assert_eq!(diapers(&s), before + 1);
    // Their timer still refuses a second one.
    let mut s = signed_in();
    let start = tapped(&action(&view(&s), "sleep")["start"], s.now, Id::new_v4());
    let theirs = entry(&s, time, None, Details::inferred(Kind::Sleep, &[]));
    let mut events = s.events();
    events.push(theirs);
    insert(&mut s, events);
    assert!(!s.control(&start));
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn another_caregivers_finished_timer_does_not_refuse_yours() {
    for (kind, k) in [("feed", Kind::Feed), ("sleep", Kind::Sleep)] {
        // How long before the tap theirs ended, on a phone that had not synced it.
        for (ago, kept) in [(600, true), (3, true), (2, false)] {
            let mut s = signed_in();
            let (id, tap) = (Id::new_v4(), s.now);
            let start = tapped(&action(&view(&s), kind)["start"], tap, id);
            let start = until(&start, tap + TimeDelta::seconds(18));
            let end = tap - TimeDelta::seconds(ago);
            let began = end - TimeDelta::minutes(5);
            let theirs = entry(&s, began, Some(end), Details::inferred(k, &[]));
            let mut events = s.events();
            events.push(theirs);
            insert(&mut s, events);
            s.now += TimeDelta::seconds(9);
            assert_eq!(s.control(&start), kept, "{kind} {ago}");
            assert_eq!(s.event(id).is_some_and(|e| e.running()), kept);
        }
    }
}

#[test]
fn a_second_sleep_started_before_the_first_answer_is_kept() {
    for start_arrives in [true, false] {
        let mut s = signed_in();
        let button = action(&view(&s), "sleep").clone();
        let (first, second) = (Id::new_v4(), Id::new_v4());
        let tap = s.now;
        let at = |seconds| tap + TimeDelta::seconds(seconds);
        let start = tapped(&button["start"], tap, first);
        let done = until(&ended(&start, at(3)), at(86_403));
        let again = until(&tapped(&button["start"], at(7), second), at(25));
        s.now = at(10);
        if start_arrives {
            assert!(s.control(&until(&start, at(18))));
        }
        assert!(s.control(&done));
        assert!(s.control(&again));
        assert_eq!(s.event(first).unwrap().ended_at, Some(at(3)));
        let running: Vec<_> = s.events().into_iter().filter(Event::running).collect();
        assert_eq!(running.len(), 1);
        assert_eq!((running[0].id, running[0].started_at), (second, at(7)));
    }
}

#[test]
fn a_tap_waiting_through_an_update_is_still_saved() {
    // Build 7 also put the newest entry of that kind into the command.
    for kind in ["diaper", "sleep"] {
        let mut s = signed_in();
        let scope = view(&s)["scope"].as_str().unwrap().to_owned();
        let details = Details::inferred(
            if kind == "sleep" {
                Kind::Sleep
            } else {
                Kind::Diaper
            },
            &[],
        );
        let details = serde_json::to_string(&details).unwrap();
        let details: String = form_urlencoded::byte_serialize(details.as_bytes()).collect();
        let (id, newest, tap) = (Id::new_v4(), Id::new_v4(), s.now);
        let start = format!(
            "{scope}/{kind}/{newest}/log/{details}?at={}&id={id}",
            tap.timestamp_millis()
        );
        s.now += TimeDelta::seconds(9);
        assert!(s.control(&until(&start, tap + TimeDelta::seconds(18))));
        assert_eq!(s.event(id).unwrap().started_at, tap);
    }
}

#[test]
fn each_entry_keeps_its_own_undo() {
    let mut s = signed_in();
    let (diaper, undo) = log(&mut s, "diaper");
    let solid = Details::Feed {
        feed: Feed::Solid { food_desc: None },
        notes: None,
    };
    s.variants.insert(Kind::Feed, solid);
    s.now += TimeDelta::seconds(2);
    let (feed, undo_feed) = log(&mut s, "feed");
    s.now += TimeDelta::seconds(2);
    assert!(s.control(&undo));
    assert!(s.event(diaper).is_none());
    assert!(s.event(feed).is_some());
    assert!(s.control(&undo_feed));
    assert!(s.event(feed).is_none());
}

#[test]
fn nothing_is_saved_after_the_widget_has_said_it_was_not() {
    let mut s = signed_in();
    let day = TimeDelta::hours(24);
    let button = action(&view(&s), "diaper").clone();
    let tap = s.now;
    let (id, other) = (Id::new_v4(), Id::new_v4());
    let start = until(&tapped(&button["start"], tap, id), tap + day);
    s.now = tap + day + TimeDelta::seconds(1);
    assert!(!s.control(&start));
    let nap = tapped(&action(&view(&s), "sleep")["start"], tap, other);
    let nap = until(&ended(&nap, tap + TimeDelta::minutes(1)), tap + day);
    assert!(!s.control(&nap));
    assert!(s.journal.outbox.is_empty());
    s.now = tap + day;
    assert!(s.control(&start));
    assert!(s.control(&nap));
    assert_eq!(s.event(id).unwrap().started_at, tap);
}
