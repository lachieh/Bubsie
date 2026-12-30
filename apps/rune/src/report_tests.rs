use crate::{
    model::{
        Baby, Day, Details, Event, Feed, Id, Instant, Kind, Measurement, Preferences, age, midnight,
    },
    reports::{
        Averages, Metric, Summary, Window, averages, band, history_start, percentile, sunday,
    },
};
use chrono::{Days, TimeDelta};

fn date(raw: &str) -> Day {
    raw.parse().unwrap()
}

fn event(start: Instant, minutes: i64, kind: Kind) -> Event {
    Event {
        paused: false,
        version: None,
        logged_by_id: None,
        created_at: None,
        baby_id: Id::from_u128(1),
        id: Id::new_v4(),
        started_at: start,
        ended_at: Some(start + TimeDelta::minutes(minutes)),
        details: Details::inferred(kind, &[]),
    }
}

fn feed(day: Day, duration: i64, ml: Option<i32>) -> Event {
    let mut item = event(midnight(day) + TimeDelta::hours(9), duration, Kind::Feed);
    item.details = Details::Feed {
        feed: Feed::Bottle { amount_ml: ml },
        notes: None,
    };
    item
}

#[test]
fn today_counts_from_feed_start_and_sleep_end_in_whole_minutes() {
    let day = date("2026-01-07");
    let mut bottle = feed(day, 20, Some(90));
    let now = bottle.started_at + TimeDelta::seconds(30 * 60 + 59);
    let mut sleep = event(bottle.started_at, 20, Kind::Sleep);
    assert_eq!(bottle.recency(now), "30m ago");
    assert_eq!(sleep.recency(now), "Awake 10m");
    assert_eq!(sleep.recency(sleep.ended_at.unwrap()), "Just woke");
    bottle.ended_at = None;
    sleep.ended_at = None;
    assert_eq!(bottle.recency(now), "Feeding now");
    assert_eq!(sleep.recency(now), "Asleep now");
    let prefs = Preferences {
        ounces: false,
        ..Default::default()
    };
    let summary = Summary::day(day, &[bottle, sleep], now);
    assert_eq!(summary.value(Kind::Feed, &prefs), "90 ml");
    assert_eq!(summary.value(Kind::Sleep, &prefs), "30m");
    assert_eq!(summary.value(Kind::Diaper, &prefs), "—");
}

#[test]
fn daily_totals_split_sleep_at_local_midnight_and_count_feed_starts_once() {
    let today = date("2026-01-07");
    let start = midnight(today);
    let now = start + TimeDelta::minutes(25);
    let mut sleep = event(start - TimeDelta::minutes(35), 60, Kind::Sleep);
    sleep.ended_at = None;
    let mut bottle = feed(today, 20, Some(78));
    bottle.started_at = start - TimeDelta::minutes(10);
    bottle.ended_at = Some(start + TimeDelta::minutes(10));
    let entries = [
        sleep,
        bottle,
        event(start - TimeDelta::hours(1), 60, Kind::Sleep),
        event(start, 0, Kind::Diaper),
    ];
    let past = Summary::day(today - Days::new(1), &entries, now);
    let current = Summary::day(today, &entries, now);
    assert_eq!(
        (past.feeds, past.fed, past.sleep.num_minutes()),
        (1, 78, 95)
    );
    assert_eq!(
        (current.feeds, current.fed, current.sleep.num_minutes()),
        (0, 0, 25)
    );
    assert_eq!((current.entries, current.diapers), (3, 1));
}

#[test]
fn sleep_uses_actual_elapsed_time_on_clock_change_days() {
    for (day, expected) in [("2026-03-08", 23), ("2026-11-01", 25)] {
        let day = date(day);
        let start = midnight(day);
        let end = midnight(day + Days::new(1));
        let entry = event(start, (end - start).num_minutes(), Kind::Sleep);
        let total = Summary::day(day, &[entry], end);
        assert_eq!(total.sleep, end - start);
        if std::env::var("TZ").as_deref() == Ok("America/New_York") {
            assert_eq!(total.sleep.num_hours(), expected);
        }
    }
}

#[test]
fn fractional_counts_round_half_up_as_on_the_dashboard() {
    let prefs = Preferences::default();
    assert_eq!(crate::reports::format_average(0, 1.25, &prefs), "1.3");
    assert_eq!(crate::reports::format_average(5, 3.05, &prefs), "3.1");
}

fn ready(events: &[Event], today: Day, birth: Day) -> Vec<Window> {
    let Averages::Ready { windows, .. } = averages(events, today, birth) else {
        panic!("Expected at least one period with an average");
    };
    windows
}

#[test]
fn solid_food_with_a_preserved_overnight_end_counts_once_and_has_no_duration() {
    let today = date("2026-01-10");
    let midnight_today = midnight(today);
    let started = midnight_today - TimeDelta::minutes(10);
    let mut solid = event(started, 20, Kind::Feed);
    solid.details = Details::Feed {
        feed: Feed::Solid {
            food_desc: Some("Pear".into()),
        },
        notes: None,
    };
    let now = midnight_today + TimeDelta::hours(1);
    assert_eq!(
        solid.ended_at,
        Some(midnight_today + TimeDelta::minutes(10))
    );
    assert!(!solid.running());
    assert_eq!(solid.end(now), started);
    assert_eq!(solid.duration_in(started, now, now), TimeDelta::zero());
    assert_eq!(solid.description(&Preferences::default()), "Pear");
    let meal = std::slice::from_ref(&solid);
    assert_eq!(Summary::day(today - Days::new(1), meal, now).feeds, 1);
    assert_eq!(Summary::day(today, meal, now).entries, 0);
    let entries = [
        solid,
        feed(today - Days::new(1), 10, None),
        feed(today - Days::new(2), 10, None),
        feed(today - Days::new(3), 10, None),
    ];
    let windows = ready(&entries, today, today - Days::new(7));
    assert_eq!(windows[0].averages[0], Some(4. / 3.));
    assert_eq!(windows[0].averages[2], Some(10.));
}

#[test]
fn averages_exclude_today_unlogged_days_and_unmeasured_amounts() {
    let today = date("2026-03-10");
    let prior = |d| today - Days::new(d);
    let events = [
        feed(prior(5), 20, Some(120)),
        feed(prior(5), 10, None),
        feed(prior(3), 15, Some(100)),
        feed(prior(1), 15, Some(80)),
        feed(prior(2), 190, None),
        feed(today, 2, Some(900)),
        event(midnight(prior(2)), 0, Kind::Diaper),
    ];
    let windows = ready(&events, today, prior(50));
    assert_eq!(windows.len(), 1);
    let w = &windows[0];
    assert_eq!(
        (w.logged, w.counts[0], w.counts[1], w.counts[2]),
        (4, 4, 3, 3)
    );
    assert_eq!(w.averages[0], Some(1.25));
    assert_eq!(w.averages[1], Some(100.));
    assert_eq!(w.averages[2], Some(15.));
    assert_eq!(w.averages[5], None);
    assert!(matches!(
        averages(&events, today, prior(2)),
        Averages::Gathering {
            logged: 2,
            period_days: 7
        }
    ));
    assert!(matches!(
        averages(&events, today, today),
        Averages::Gathering {
            logged: 0,
            period_days: 7
        }
    ));
    assert!(matches!(averages(&[], today, prior(2)), Averages::Empty));
}

#[test]
fn longest_sleep_is_assigned_to_wake_day_without_inflating_split_days() {
    let today = date("2026-04-16");
    let entries: Vec<_> = (1..=3)
        .map(|n| {
            event(
                midnight(today - Days::new(n)) - TimeDelta::hours(2),
                480,
                Kind::Sleep,
            )
        })
        .collect();
    let windows = ready(&entries, today, today - Days::new(9));
    assert_eq!((windows[0].counts[3], windows[0].counts[4]), (4, 3));
    assert_eq!(
        (windows[0].averages[3], windows[0].averages[4]),
        (Some(360.), Some(480.))
    );
}

#[test]
fn weekly_and_monthly_windows_have_a_calendar_day_horizon() {
    let today = date("2026-11-13");
    assert_eq!(sunday(today), date("2026-11-08"));
    let birth = today - Days::new(590);
    assert_eq!(history_start(today, birth), today - Days::new(360));
    let logs: Vec<_> = (1..=400)
        .map(|n| feed(today - Days::new(n), 10, Some(100)))
        .collect();
    let months = ready(&logs, today, birth);
    assert_eq!(months.len(), 12);
    assert_eq!(months[0].start, today - Days::new(360));
    assert_eq!(months.last().unwrap().end, today);
    assert_eq!(months[11].logged, 30);
    let weeks = ready(&logs[..90], today, birth);
    assert_eq!(weeks.len(), 12);
    assert_eq!(weeks[11].logged, 7);
}

fn baby() -> Baby {
    Baby {
        id: Id::from_u128(1),
        name: "Sky".into(),
        birth_date: date("2026-02-02"),
        birth_weight_g: Some(3150),
        gender: Some("male".into()),
    }
}

#[test]
fn who_references_interpolate_and_stop_at_age_two() {
    let mut child = baby();
    let table = Metric::Weight.reference(&child).unwrap();
    assert_eq!(band(table, 7).unwrap()[2], 3550.);
    assert_eq!(
        percentile(table, (7, 3550)).as_deref(),
        Some("50th percentile")
    );
    assert_eq!(
        percentile(table, (0, 2000)).as_deref(),
        Some("Below the 3rd percentile")
    );
    assert_eq!(
        percentile(table, (0, 4400)).as_deref(),
        Some("Above the 97th percentile")
    );
    for metric in Metric::ALL {
        let reference = metric.reference(&child).unwrap();
        assert!(band(reference, 730).is_some());
        assert!(band(reference, 731).is_none());
        assert!(band(reference, -1).is_none());
    }
    child.gender = None;
    assert!(Metric::Weight.reference(&child).is_none());
    child.gender = Some("other".into());
    assert!(Metric::Length.reference(&child).is_none());
}

#[test]
fn birth_and_legacy_dates_stay_on_the_selected_calendar_day_in_all_zones() {
    let child = baby();
    let mut item = Measurement {
        id: Id::new_v4(),
        baby_id: child.id,
        measured_at: "2026-02-03T00:00:00Z".parse().unwrap(),
        weight_g: Some(3110),
        length_mm: Some(490),
        head_mm: None,
        notes: None,
    };
    for hour in [0, 12] {
        item.measured_at = date("2026-02-03")
            .and_hms_opt(hour, 0, 0)
            .unwrap()
            .and_utc();
        let measurements = std::slice::from_ref(&item);
        assert_eq!(
            Metric::Weight.points(&child, measurements),
            vec![(0, 3150), (1, 3110)]
        );
        assert_eq!(Metric::Length.points(&child, measurements), vec![(1, 490)]);
        assert!(Metric::Head.points(&child, measurements).is_empty());
    }
    item.measured_at = "2026-02-02T00:00:00Z".parse().unwrap();
    assert_eq!(Metric::Weight.points(&child, &[item]), vec![(0, 3110)]);
}

#[test]
fn ages_include_remaining_months_after_the_first_birthday() {
    let birth = date("2024-02-10");
    assert_eq!(age(birth, date("2024-02-11")), "1 day old");
    assert_eq!(age(birth, date("2024-02-24")), "2 weeks old");
    assert_eq!(age(birth, date("2025-02-10")), "1 year old");
    assert_eq!(age(birth, date("2025-05-10")), "1y 3m old");
}
