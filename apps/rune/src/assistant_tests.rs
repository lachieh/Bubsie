use crate::{assistant::*, model::Details};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::json;
use uuid::Uuid;

const OLIVE: Uuid = Uuid::from_u128(1);
const OTHER: Uuid = Uuid::from_u128(2);
const ME: Uuid = Uuid::from_u128(3);

fn at(t: &str) -> DateTime<Utc> {
    t.parse().unwrap()
}
fn log<'a>(babies: &'a [Baby], entries: &'a [Event]) -> Log<'a> {
    Log {
        babies,
        entries,
        caller: ME,
        zone: chrono_tz::America::New_York,
        now: at("2026-03-08T12:00:00Z"),
        ounces: false,
    }
}
fn family() -> [Baby; 1] {
    [Baby {
        id: OLIVE,
        name: "Olive".into(),
        birth_date: at("2025-01-01T00:00:00Z").date_naive(),
        birth_weight_g: None,
        gender: None,
    }]
}
fn event(id: u128, t: &str, activity: Details) -> Event {
    Event {
        id: Uuid::from_u128(id),
        baby_id: OLIVE,
        paused: false,
        version: None,
        logged_by_id: Some(OTHER),
        created_at: Some(at(t)),
        started_at: at(t),
        ended_at: None,
        details: activity,
    }
}
const MIXED: Details = Details::Diaper {
    notes: None,
    color: None,
    wet: true,
    soiled: true,
};
const BOTTLE: Details = Details::Feed {
    feed: Feed::Bottle {
        amount_ml: Some(120),
    },
    notes: None,
};
fn summary(log: &Log, q: Query) -> Summary {
    let Data::Summary(s) = log.ask(None, q).unwrap().data else {
        panic!()
    };
    s
}
#[test]
fn empty_history_distinguishes_missing_facts_from_zero_counts() {
    let babies = family();
    let l = log(&babies, &[]);
    for q in [
        Query::LastFeed,
        Query::LastSide,
        Query::SinceLastEntry,
        Query::UndoTarget,
        Query::Timer { kind: Timer::Sleep },
    ] {
        let a = l.ask(None, q).unwrap();
        assert!(matches!(a.data, Data::Empty));
        assert!(a.spoken.contains("Olive"));
    }
    assert_eq!(summary(&l, Query::Overnight).sleep_seconds, 0);
    assert!(matches!(
        l.ask(
            None,
            Query::Since {
                start: l.now + TimeDelta::seconds(1)
            }
        ),
        Err(Error::FutureStart)
    ));
}

#[test]
fn selection_requires_id_even_for_identical_names() {
    let babies = [
        family().into_iter().next().unwrap(),
        Baby {
            id: OTHER,
            name: "Olive".into(),
            birth_date: at("2025-01-01T00:00:00Z").date_naive(),
            birth_weight_g: None,
            gender: None,
        },
    ];
    let entries = [event(5, "2026-03-08T10:00:00Z", BOTTLE)];
    let l = log(&babies, &entries);
    assert_eq!(l.ask(None, Query::LastFeed).unwrap_err(), Error::ChooseBaby);
    assert_eq!(
        l.ask(Some(ME), Query::LastFeed).unwrap_err(),
        Error::UnknownBaby
    );
    assert!(matches!(
        l.ask(Some(OTHER), Query::LastFeed).unwrap().data,
        Data::Empty
    ));
    assert_eq!(l.ask(Some(OLIVE), Query::LastFeed).unwrap().baby_id, OLIVE);
}

#[test]
fn graphql_metadata_units_order_and_last_known_side() {
    let row = json!({"id":Uuid::from_u128(6),"babyId":OLIVE,"loggedById":ME,"createdAt":"2026-03-08T11:00:00Z","startedAt":"2026-03-08T11:00:00Z","endedAt":null,"type":"feed","metadata":r#"{"method":"formula","amountMl":120,"notes":"private"}"#});
    let entries = [
        crate::api::event(row).unwrap(),
        event(9, "2026-03-08T13:00:00Z", BOTTLE),
        event(
            7,
            "2026-03-08T09:00:00Z",
            Details::Feed {
                feed: Feed::Breast {
                    side: Some(Side::Left),
                },
                notes: None,
            },
        ),
        event(
            8,
            "2026-03-08T10:00:00Z",
            Details::Feed {
                feed: Feed::Breast { side: None },
                notes: None,
            },
        ),
    ];
    let babies = family();
    let mut l = log(&babies, &entries);
    let a = l.ask(None, Query::LastFeed).unwrap();
    assert_eq!(a.spoken, "Olive’s last feed started at 7:00 AM, 120 ml.");
    let data = serde_json::to_value(a).unwrap();
    assert_eq!(data["data"]["feed"]["amountMl"], 120);
    assert!(!data.to_string().contains("private"));
    l.ounces = true;
    assert!(
        l.ask(None, Query::LastFeed)
            .unwrap()
            .spoken
            .contains("4.1 oz")
    );
    assert!(matches!(
        l.ask(None, Query::LastSide).unwrap().data,
        Data::Side {
            side: Side::Left,
            ..
        }
    ));
}

#[test]
fn local_day_includes_midnight_and_counts_mixed_once() {
    let entries = [
        event(5, "2026-03-08T04:59:59Z", MIXED),
        event(6, "2026-03-08T05:00:00Z", MIXED),
        event(
            7,
            "2026-03-08T12:00:00Z",
            Details::Diaper {
                notes: None,
                color: None,
                wet: true,
                soiled: false,
            },
        ),
    ];
    let babies = family();
    let mut l = log(&babies, &entries);
    for (zone, expected) in [
        (chrono_tz::America::New_York, (2, 2, 1)),
        (chrono_tz::Asia::Kathmandu, (3, 3, 2)),
    ] {
        l.zone = zone;
        let Data::Diapers { counts, .. } = l.ask(None, Query::DiapersToday).unwrap().data else {
            panic!()
        };
        assert_eq!((counts.total, counts.wet, counts.dirty), expected);
    }
}

#[test]
fn nights_use_wall_time_and_real_elapsed_sleep() {
    let babies = family();
    for (now, hours) in [("2026-03-08T11:00:00Z", 8), ("2026-11-01T12:00:00Z", 10)] {
        let mut l = log(&babies, &[]);
        l.now = at(now);
        let start = l.now - TimeDelta::hours(hours);
        let entries = [
            event(
                5,
                "2026-03-01T00:00:00Z",
                Details::Sleep {
                    location: None,
                    quality: None,
                    notes: None,
                },
            ),
            event(6, &start.to_rfc3339(), MIXED),
            event(7, now, MIXED),
            event(8, &(start - TimeDelta::seconds(1)).to_rfc3339(), MIXED),
        ];
        l.entries = &entries;
        let s = summary(&l, Query::Overnight);
        assert_eq!(s.start, start);
        assert_eq!(s.end, l.now);
        assert_eq!(s.diapers.total, 1);
        assert_eq!(s.sleep_seconds, hours * 3600);
        assert_eq!(s.asleep_seconds, None);
    }
}
#[test]
fn overnight_rolls_at_ten_and_stops_at_now() {
    let babies = family();
    let mut l = log(&babies, &[]);
    l.now = at("2026-03-09T01:59:59Z");
    assert_eq!(
        summary(&l, Query::Overnight).end,
        at("2026-03-08T11:00:00Z")
    );
    l.now += TimeDelta::seconds(1);
    assert_eq!(summary(&l, Query::Overnight).start, l.now);
    l.now += TimeDelta::hours(1);
    assert_eq!(summary(&l, Query::Overnight).end, l.now);
}
#[test]
fn handover_clips_overlapping_sleep_and_reports_current_timer() {
    let mut nap = event(
        5,
        "2026-03-08T07:00:00Z",
        Details::Sleep {
            location: None,
            quality: None,
            notes: None,
        },
    );
    nap.ended_at = Some(at("2026-03-08T11:20:00Z"));
    let entries = [
        event(
            6,
            "2026-03-08T11:17:00Z",
            Details::Sleep {
                location: None,
                quality: None,
                notes: None,
            },
        ),
        nap,
        event(7, "2026-03-08T08:00:00Z", BOTTLE),
        event(
            8,
            "2026-03-08T09:00:00Z",
            Details::Feed {
                feed: Feed::Formula {
                    amount_ml: Some(120),
                },
                notes: None,
            },
        ),
        event(9, "2026-03-08T10:00:00Z", MIXED),
    ];
    let a = log(&family(), &entries)
        .ask(
            None,
            Query::Since {
                start: at("2026-03-08T08:00:00Z"),
            },
        )
        .unwrap();
    assert_eq!(
        a.spoken,
        "Since 4:00 AM, Olive had 2 bottles totaling 240 ml, 1 diaper change and 4 hours of sleep. Olive has been asleep for 43 minutes."
    );
    let Data::Summary(s) = a.data else { panic!() };
    assert_eq!(s.asleep_seconds, Some(2580));
}
#[test]
fn timer_kind_and_closed_or_instant_records() {
    let mut closed = event(5, "2026-03-08T10:00:00Z", BOTTLE);
    closed.ended_at = Some(at("2026-03-08T10:10:00Z"));
    let entries = [
        closed,
        event(
            6,
            "2026-03-08T11:59:48Z",
            Details::Pump {
                side: Side::Both,
                notes: None,
                amount_ml: None,
            },
        ),
        event(
            7,
            "2026-03-08T11:00:00Z",
            Details::Feed {
                feed: Feed::Solid { food_desc: None },
                notes: None,
            },
        ),
    ];
    let babies = family();
    let l = log(&babies, &entries);
    assert!(matches!(
        l.ask(None, Query::Timer { kind: Timer::Feed })
            .unwrap()
            .data,
        Data::Empty
    ));
    assert!(matches!(
        l.ask(None, Query::Timer { kind: Timer::Pump })
            .unwrap()
            .data,
        Data::Timer {
            elapsed_seconds: 12,
            ..
        }
    ));
}

#[test]
fn backdated_entry_anchors_handover_and_undo_by_author_and_creation() {
    let mut mine = event(5, "2026-03-07T08:00:00Z", MIXED);
    mine.logged_by_id = Some(ME);
    mine.created_at = Some(at("2026-03-08T10:00:00Z"));
    let mut earlier = event(6, "2026-03-08T09:00:00Z", BOTTLE);
    earlier.logged_by_id = Some(ME);
    let mut other = event(7, "2026-03-08T11:30:00Z", BOTTLE);
    other.logged_by_id = Some(ME);
    other.baby_id = OTHER;
    let entries = [
        mine,
        earlier,
        other,
        event(8, "2026-03-08T11:00:00Z", MIXED),
    ];
    let babies = family();
    let l = log(&babies, &entries);
    let s = summary(&l, Query::SinceLastEntry);
    assert_eq!(s.diapers.total, 1);
    assert_eq!(s.feeds, 0);
    let Data::UndoTarget { id, .. } = l.ask(None, Query::UndoTarget).unwrap().data else {
        panic!()
    };
    assert_eq!(id, entries[0].id);
    for e in &entries[1..] {
        assert_eq!(
            l.undo(OLIVE, e.id, |_| panic!()).unwrap_err(),
            Error::StaleUndo
        );
    }
    assert_eq!(
        l.undo(OLIVE, id, |_| false).unwrap_err(),
        Error::DeleteFailed
    );
    assert!(matches!(
        l.undo(OLIVE, id, |e| e.id == id).unwrap().data,
        Data::Undone { .. }
    ));
}

#[test]
fn offline_log_survives_restart_and_undo_queues_one_delete() {
    use crate::{
        app::State,
        journal::{Change, Journal},
        model::Kind,
        scenes,
    };
    let mut state = State::default();
    scenes::today(&mut state);
    state.quick(Kind::Diaper);
    let mut journal: Journal =
        serde_json::from_value(serde_json::to_value(state.journal.snapshot()).unwrap()).unwrap();
    let profile = journal.profile.clone().unwrap();
    let baby = journal.selected.unwrap();
    let entries = journal.visible(baby, &[]);
    let log = Log {
        babies: &profile.my_babies,
        caller: profile.me.id,
        entries: &entries,
        now: state.now,
        zone: chrono_tz::UTC,
        ounces: journal.prefs.ounces,
    };
    let Data::UndoTarget { id, .. } = log.ask(Some(baby), Query::UndoTarget).unwrap().data else {
        panic!()
    };
    log.undo(baby, id, |e| {
        journal.queue(Change::Delete(e.clone()), state.now);
        true
    })
    .unwrap();
    assert!(journal.visible(baby, &[]).iter().all(|e| e.id != id));
    assert!(matches!(&journal.outbox.last().unwrap().change,Change::Delete(e) if e.id==id));
}

#[test]
fn missing_amount_is_not_a_zero_volume_bottle() {
    let entries = [
        event(6, "2026-03-08T09:00:00Z", BOTTLE),
        event(
            7,
            "2026-03-08T10:00:00Z",
            Details::Feed {
                feed: Feed::Bottle { amount_ml: None },
                notes: None,
            },
        ),
    ];
    let babies = family();
    let l = log(&babies, &entries);
    let a = l.ask(None, Query::Overnight).unwrap();
    assert!(a.spoken.contains("2 bottles with 120 ml recorded"));
    assert!(!l.ask(None, Query::LastFeed).unwrap().spoken.contains("ml"));
    assert_eq!(
        serde_json::to_value(a).unwrap()["data"]["measuredBottles"],
        1
    );
}

#[test]
fn server_clock_skew_never_redirects_undo_to_an_older_entry() {
    let mut old = event(6, "2026-03-08T09:00:00Z", BOTTLE);
    old.logged_by_id = Some(ME);
    let mut synced = event(7, "2026-03-08T11:58:00Z", MIXED);
    synced.logged_by_id = Some(ME);
    synced.created_at = Some(at("2026-03-08T12:01:00Z"));
    let entries = [old, synced];
    let babies = family();
    let l = log(&babies, &entries);
    let target = l.ask(None, Query::UndoTarget).unwrap();
    assert!(matches!(target.data, Data::UndoTarget{id,..} if id == entries[1].id));
    assert!(target.spoken.contains("diaper"));
    assert_eq!(
        l.undo(OLIVE, entries[0].id, |_| panic!()).unwrap_err(),
        Error::StaleUndo
    );
    assert_eq!(summary(&l, Query::SinceLastEntry).start, l.now);
    assert_eq!(
        summary(
            &l,
            Query::Since {
                start: entries[0].started_at
            }
        )
        .diapers
        .total,
        1
    );
}

#[test]
fn quick_logs_send_elapsed_queue_time_and_preserve_explicit_start_times() {
    use crate::journal::Change;
    for time in ["2026-03-08T11:55:00Z", "2026-03-08T12:02:00Z"] {
        let mut quick = event(7, time, MIXED);
        quick.ended_at = Some(at(time));
        let send = at(time) + TimeDelta::hours(4);
        let change = Change::Create(quick.clone());
        let vars = change.sync_variables(send);
        assert_eq!(vars["queuedMs"], 14_400_000);
        assert!(vars["startedAt"].is_null());
        assert_eq!(change.variables()["startedAt"], json!(at(time)));
        quick.started_at -= TimeDelta::hours(1);
        let explicit = Change::Create(quick.clone()).sync_variables(send);
        assert_eq!(explicit["startedAt"], json!(quick.started_at));
    }
}

#[test]
fn offline_timer_start_and_stop_use_the_same_clock_after_sync() {
    use crate::journal::Change;
    for time in ["2026-03-08T11:50:00Z", "2026-03-08T12:10:00Z"] {
        let start = at(time);
        let send = start + TimeDelta::hours(4);
        let timer = event(8, time, BOTTLE);
        let mut stopped = timer.clone();
        stopped.ended_at = Some(start + TimeDelta::minutes(5));
        let create = Change::Create(timer.clone()).sync_variables(send);
        let edit = Change::Edit {
            before: timer,
            after: stopped,
        }
        .sync_variables(send);
        assert_eq!(create["queuedMs"], 14_400_000);
        assert_eq!(create["startedAt"], json!(start));
        assert!(edit.get("startedAt").is_none());
        assert_eq!(edit["endedAt"], json!(start + TimeDelta::minutes(5)));
    }
}

#[test]
fn removal_invalidates_questions_and_undo_even_with_a_stale_snapshot() {
    let mut feed = event(44, "2026-03-08T11:00:00Z", BOTTLE);
    feed.logged_by_id = Some(ME);
    let entries = [feed];
    let mut remaining = family();
    remaining[0].id = OTHER;
    let current = log(&remaining, &entries);
    for question in [
        Query::LastFeed,
        Query::Overnight,
        Query::SinceLastEntry,
        Query::UndoTarget,
    ] {
        assert!(matches!(
            current.ask(Some(OLIVE), question),
            Err(Error::UnknownBaby)
        ));
    }
    assert!(matches!(
        current.undo(OLIVE, entries[0].id, |_| panic!("removed child")),
        Err(Error::UnknownBaby)
    ));
}
