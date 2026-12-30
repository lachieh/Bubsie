use crate::{
    State,
    app::{AmountDraft, Page, Prompt},
    forms::{Edge, Entry, Fields, When},
    model::{Day, Details, Event, Feed, Id, Instant, Kind, Preferences},
    scenes,
};
use chrono::{Days, TimeDelta};
use serde_json::json;

fn date() -> Day {
    "2026-10-06".parse().unwrap()
}
fn now() -> Instant {
    "2026-10-06T12:50:59.683Z".parse().unwrap()
}

#[test]
fn changing_only_notes_preserves_recorded_milliseconds_and_millilitres() {
    let prefs = Preferences {
        ounces: true,
        ..Default::default()
    };
    let original = Event {
        paused: false,
        version: None,
        logged_by_id: None,
        created_at: None,
        id: Id::new_v4(),
        baby_id: Id::new_v4(),
        started_at: now() - TimeDelta::minutes(8),
        ended_at: Some(now() - TimeDelta::seconds(12)),
        details: Details::Feed {
            feed: Feed::Bottle {
                amount_ml: Some(91),
            },
            notes: None,
        },
    };
    let entry = Entry::existing(original.clone());
    let mut fields = Fields::default();
    entry.load(&mut fields, &prefs, now());
    fields.set("notes", " Settled afterwards ");
    let after = entry
        .build(original.baby_id, &fields, &prefs, now())
        .unwrap();
    assert_eq!(after.started_at, original.started_at);
    assert_eq!(after.ended_at, original.ended_at);
    assert_eq!(after.details.amount(), Some(91));
    assert_eq!(after.details.notes(), Some("Settled afterwards"));
}

#[test]
fn edits_keep_legacy_timing_until_a_time_control_changes() {
    let prefs = Preferences::default();
    for (kind, start, end) in [
        (Kind::Diaper, now(), None),
        (Kind::Note, now(), None),
        (Kind::Sleep, now() + TimeDelta::minutes(10), None),
        (Kind::Pump, now(), Some(now() + TimeDelta::minutes(10))),
        (Kind::Feed, now(), Some(now())),
    ] {
        let original = Event {
            paused: false,
            version: None,
            logged_by_id: None,
            created_at: None,
            id: Id::new_v4(),
            baby_id: Id::new_v4(),
            started_at: start,
            ended_at: end,
            details: Details::inferred(kind, &[]),
        };
        let mut entry = Entry::existing(original.clone());
        let mut fields = Fields::default();
        entry.load(&mut fields, &prefs, now());
        fields.set("notes", "Updated");
        let saved = entry
            .build(original.baby_id, &fields, &prefs, now())
            .unwrap();
        assert_eq!((saved.started_at, saved.ended_at), (start, end), "{kind:?}");
        assert_eq!(saved.details.notes(), Some("Updated"));
        entry.start = When::Ago(5);
        let changed = entry.build(original.baby_id, &fields, &prefs, now());
        if kind == Kind::Pump {
            assert!(
                changed.is_err(),
                "revalidate the future end on timing edits"
            );
        } else {
            let changed = changed.unwrap();
            assert_eq!(changed.started_at, now() - TimeDelta::minutes(5));
            if original.details.instant() {
                assert_eq!(changed.ended_at, Some(changed.started_at));
            }
        }
    }
}

#[test]
fn editing_the_feeding_method_alone_does_not_erase_a_saved_duration() {
    let mut s = State::default();
    scenes::today(&mut s);
    let feed = s
        .events()
        .into_iter()
        .find(|e| e.kind() == Kind::Feed)
        .unwrap();
    s.edit(feed.id);
    s.set_feed(Feed::Solid { food_desc: None });
    s.save_entry();
    let edited = s.event(feed.id).unwrap();
    assert!(edited.details.instant());
    assert_eq!(edited.ended_at, feed.ended_at);
    s.edit(feed.id);
    Edge::Start.fill(&mut s.fields, s.now - TimeDelta::minutes(10));
    s.save_entry();
    let changed = s.event(feed.id).unwrap();
    assert_ne!(changed.started_at, feed.started_at);
    assert_eq!(changed.ended_at, Some(changed.started_at));
}

#[test]
fn a_solid_changed_back_to_a_timed_feed_keeps_its_recorded_end_when_the_start_moves() {
    let mut s = State::default();
    scenes::today(&mut s);
    let feed = s
        .events()
        .into_iter()
        .find(|e| e.kind() == Kind::Feed && e.ended_at.is_some_and(|end| end > e.started_at))
        .unwrap();
    let Details::Feed { feed: method, .. } = feed.details.clone() else {
        unreachable!()
    };
    s.edit(feed.id);
    s.set_feed(Feed::Solid { food_desc: None });
    s.save_entry();
    s.edit(feed.id);
    s.set_feed(method);
    Edge::Start.fill(&mut s.fields, feed.started_at - TimeDelta::minutes(5));
    s.save_entry();
    let changed = s.event(feed.id).unwrap();
    assert!(changed.started_at < feed.started_at);
    assert_eq!(changed.ended_at, feed.ended_at);
}

#[test]
fn only_unfinished_timers_can_be_running_after_an_edit() {
    let mut s = State::default();
    scenes::today(&mut s);
    let done = s
        .events()
        .into_iter()
        .find(|e| e.kind() == Kind::Sleep)
        .unwrap();
    s.edit(done.id);
    s.entry.running = true;
    s.save_entry();
    assert_eq!(s.page, Page::Entry);
    assert!(s.error.is_some());
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn invalid_times_and_empty_notes_are_rejected() {
    let mut s = State::default();
    scenes::today(&mut s);
    s.new_entry(Kind::Sleep, false);
    s.entry.end = When::Ago(30);
    s.save_entry();
    assert_eq!(s.page, Page::Entry);
    assert!(s.error.is_some());
    s.entry.end = When::Exact;
    Edge::End.fill(&mut s.fields, s.now + TimeDelta::hours(2));
    s.save_entry();
    assert!(s.error.is_some());
    s.back();
    s.new_entry(Kind::Note, false);
    s.fields.set("notes", "  ");
    s.save_entry();
    assert!(s.error.is_some());
    assert!(s.journal.outbox.is_empty());
}

#[test]
fn a_solid_is_instant_and_bottles_are_timed() {
    let mut s = State::default();
    scenes::today(&mut s);
    s.new_entry(Kind::Feed, true);
    s.set_feed(Feed::Solid { food_desc: None });
    s.fields.set("food", "Pear");
    s.save_entry();
    let solid = s.events().remove(0);
    assert_eq!(solid.ended_at, Some(solid.started_at));
    assert_eq!(solid.details.metadata()["foodDesc"], "Pear");
    s.new_entry(Kind::Feed, true);
    s.set_feed(Feed::Bottle { amount_ml: None });
    s.entry.start = When::Ago(1);
    s.save_entry();
    let timer = s.events().into_iter().find(Event::running).unwrap();
    s.stop(timer.id);
    assert_eq!(s.page, Page::Home);
    assert_eq!(s.awaiting_amount(Kind::Feed, &s.events()), Some(timer.id));
    assert!(s.toast.is_none());
    let prompt = Prompt::Timer(Kind::Feed, timer.id);
    s.draft_mut(prompt).fields.set("amount", "91");
    s.complete_amount(prompt, false);
    assert_eq!(s.event(timer.id).unwrap().details.amount(), Some(91));
    assert_eq!(s.page, Page::Home);
    assert_eq!(s.toast.unwrap().text, "Feed finished · 1m · 91 ml");
}

#[test]
fn skipping_an_amount_acknowledges_the_stopped_timer_without_an_extra_edit() {
    let mut s = State::default();
    scenes::today(&mut s);
    s.tab(Page::Pump);
    s.quick(Kind::Pump);
    let id = s.events().into_iter().find(Event::running).unwrap().id;
    s.now += TimeDelta::minutes(8);
    s.stop(id);
    assert_eq!(s.page, Page::Pump);
    assert_eq!(s.awaiting_amount(Kind::Pump, &s.events()), Some(id));
    assert!(s.toast.is_none());
    s.complete_amount(Prompt::Timer(Kind::Pump, id), true);
    assert_eq!(s.page, Page::Pump);
    assert_eq!(s.awaiting_amount(Kind::Pump, &s.events()), None);
    assert_eq!(s.journal.outbox.len(), 2);
    assert!(s.event(id).unwrap().details.amount().is_none());
    assert_eq!(s.toast.unwrap().text, "Pump finished · 8m");
}

#[test]
fn finishing_a_long_paused_timer_still_asks_how_much() {
    let mut s = State::default();
    scenes::today(&mut s);
    s.tab(Page::Pump);
    s.quick(Kind::Pump);
    let id = s.events().into_iter().find(Event::running).unwrap().id;
    s.now += TimeDelta::minutes(8);
    assert!(s.timer_action(id, crate::app::TimerAction::Pause));
    s.now += TimeDelta::minutes(40);
    assert!(s.timer_action(id, crate::app::TimerAction::Finish));
    assert!(s.toast.is_none());
    assert_eq!(s.awaiting_amount(Kind::Pump, &s.events()), Some(id));
    let prompt = Prompt::Timer(Kind::Pump, id);
    s.draft_mut(prompt).fields.set("amount", "90");
    s.complete_amount(prompt, false);
    assert_eq!(s.event(id).unwrap().details.amount(), Some(90));
    assert_eq!(s.toast.as_ref().unwrap().text, "Pump finished · 8m · 90 ml");
}

#[test]
fn only_recent_stopped_timers_prompt_in_order_of_completion() {
    let mut s = State::default();
    scenes::today(&mut s);
    let pump = |started, ended| Event {
        paused: false,
        version: None,
        logged_by_id: None,
        created_at: None,
        id: Id::new_v4(),
        baby_id: s.journal.selected.unwrap(),
        started_at: s.now - TimeDelta::minutes(started),
        ended_at: Some(s.now - TimeDelta::minutes(ended)),
        details: Details::inferred(Kind::Pump, &[]),
    };
    let events = [pump(0, 0), pump(5, 3), pump(12, 1), pump(20, 16)];
    assert_eq!(s.awaiting_amount(Kind::Feed, &events), None);
    assert_eq!(s.awaiting_amount(Kind::Pump, &events), Some(events[2].id));
    s.dismiss_amount(events[2].id);
    assert_eq!(s.awaiting_amount(Kind::Pump, &events), Some(events[1].id));
    s.dismiss_amount(events[1].id);
    assert_eq!(s.awaiting_amount(Kind::Pump, &events), None);
}

#[test]
fn volume_unit_switch_round_trips_entered_and_last_amounts() {
    let mut s = State::default();
    scenes::today(&mut s);
    let mut draft = AmountDraft::new(&s.journal.prefs, Kind::Pump, &s.events());
    assert_eq!(draft.fields.get("amount"), "110");
    for ml in [1, 15, 30, 60, 89, 91, 150, 173, 241] {
        draft.fields.set("amount", ml.to_string());
        draft.volume_unit(true).unwrap();
        assert_eq!(draft.fields.amount(&draft.prefs), Ok(Some(ml)));
        draft.volume_unit(false).unwrap();
        assert_eq!(draft.fields.get("amount"), ml.to_string());
    }
}

#[test]
fn changing_units_does_not_erase_invalid_user_input() {
    let mut s = State::default();
    scenes::today(&mut s);
    let draft = s.draft_mut(Prompt::FinishedFeed);
    draft.fields.set("amount", "7..2");
    assert!(draft.volume_unit(true).is_err());
    assert!(!draft.prefs.ounces);
    assert_eq!(draft.fields.get("amount"), "7..2");
}

#[test]
fn feed_pump_and_editor_keep_independent_amounts_and_units() {
    let mut s = State::default();
    scenes::nap(&mut s);
    s.station(true);
    s.quick(Kind::Pump);
    s.quick(Kind::Feed);
    s.now += TimeDelta::minutes(3);
    let id = |kind| {
        s.events()
            .into_iter()
            .find(|event| event.running() && event.kind() == kind)
            .unwrap()
            .id
    };
    let feed = id(Kind::Feed);
    let pump = id(Kind::Pump);
    s.stop(feed);
    s.stop(pump);
    let feed_prompt = Prompt::Timer(Kind::Feed, feed);
    let pump_prompt = Prompt::Timer(Kind::Pump, pump);
    s.slide_amount(Some(feed_prompt), 1.5);
    let draft = s.draft_mut(pump_prompt);
    draft.volume_unit(false).unwrap();
    draft.fields.set("amount", "95");
    let older = s
        .events()
        .into_iter()
        .find(|event| event.details.amount() == Some(207))
        .unwrap();
    s.edit(older.id);
    s.fields.set("notes", "Finished at home");
    s.save_entry();
    s.complete_amount(feed_prompt, false);
    s.complete_amount(pump_prompt, false);
    assert_eq!(s.event(feed).unwrap().details.amount(), Some(44));
    assert_eq!(s.event(pump).unwrap().details.amount(), Some(95));
    assert_eq!(s.event(older.id).unwrap().details.amount(), Some(207));
    assert!(s.journal.prefs.ounces);
    assert_eq!(s.page, Page::Station);
    let count = s.journal.outbox.len();
    s.complete_amount(pump_prompt, false);
    assert_eq!(s.journal.outbox.len(), count);
}

#[test]
fn delete_needs_a_second_tap_in_the_same_editor_and_can_be_undone() {
    let mut s = State::default();
    scenes::nap(&mut s);
    let event = s.events()[0].clone();
    s.edit(event.id);
    s.delete_current();
    s.now += TimeDelta::seconds(5);
    s.delete_current();
    assert!(s.event(event.id).is_some());
    s.back();
    s.edit(event.id);
    s.delete_current();
    assert!(s.event(event.id).is_some());
    s.delete_current();
    assert_eq!(s.page, Page::Home);
    assert!(s.event(event.id).is_none());
    s.undo();
    assert_eq!(s.event(event.id), Some(event));
}

#[test]
fn measurement_conversion_preserves_whole_grams_and_millimetres() {
    let mut fields = Fields::default();
    fields.load_measurement(None, date(), false);
    fields.set("weight", "3,529");
    fields.set("head", "35.3");
    fields.set("length", "52.5");
    fields.set("notes", "Checkup");
    let baby = Id::new_v4();
    for imperial in [true, false, true] {
        fields.convert_units(imperial).unwrap();
        let measurement = fields.measurement(None, baby, date(), imperial).unwrap();
        assert_eq!(
            measurement,
            json!({"id":null,"babyId":baby,
            "measuredAt":"2026-10-06T12:00:00Z","weightG":3529,"lengthMm":525,"headMm":353,"notes":"Checkup"})
        );
    }
}

#[test]
fn first_baby_requires_a_birthday_and_preserves_birth_weight_across_units() {
    let mut fields = Fields::default();
    fields.start_setup(date());
    fields.set("name", "Ari");
    assert!(fields.baby(None, date(), false).is_err());
    fields.set("date", date().to_string());
    assert!(fields.baby(None, date(), false).unwrap()["birthWeightG"].is_null());
    fields.set("weight", "7");
    fields.set("weightOz", "4.5");
    fields.setup_unit(true).unwrap();
    assert_eq!(fields.get("weight"), "3303");
    fields.set("weight", "3529");
    for grams in [false, true, false] {
        fields.setup_unit(grams).unwrap();
        for imperial in [false, true] {
            let baby = fields.baby(None, date(), imperial).unwrap();
            assert_eq!(baby["birthWeightG"], 3529);
        }
    }
    fields.set("weightOz", "oops");
    assert!(fields.setup_unit(true).is_err());
    assert_eq!(fields.get("weightOz"), "oops");
    assert!(!fields.setup.as_ref().unwrap().grams);
    fields.load_baby(None, date(), false);
    fields.set("name", "Milo");
    fields.set("weight", "3.1");
    assert_eq!(
        fields.baby(None, date(), false).unwrap()["birthWeightG"],
        3100
    );
}

#[test]
fn birth_dates_measurements_and_numeric_fields_are_validated() {
    let mut fields = Fields::default();
    let baby = Id::new_v4();
    fields.load_baby(None, date(), false);
    assert!(fields.baby(None, date(), false).is_err());
    fields.set("name", "Ari");
    fields.set("date", (date() + Days::new(1)).to_string());
    assert!(fields.baby(None, date(), false).is_err());
    fields.load_measurement(None, date(), false);
    assert!(fields.measurement(None, baby, date(), false).is_err());
    for value in ["-1", "0", "NaN", "inf", "1e30", "oops"] {
        fields.set("weight", value);
        assert!(fields.measurement(None, baby, date(), false).is_err());
    }
    fields.set("weight", "3.2");
    for value in ["2026-02-30", "0000-01-01", "-0001-01-01", "2026-12-31"] {
        fields.set("date", value);
        assert!(
            fields.measurement(None, baby, date(), false).is_err(),
            "{value}"
        );
    }
}
