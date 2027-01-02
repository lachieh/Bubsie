//! Deterministic, offline examples for Rune's headless runner and interaction tests.
use chrono::{Days, Local, TimeDelta, TimeZone};

use crate::{
    app::{Confirm, History, Page, Period, Setting, State},
    model::{
        Baby, Details, Event, Feed, Household, Id, Kind, Measurement, Profile, Side, Theme, User,
        midnight,
    },
    platform::Os,
    reports::sunday,
};

pub type Scene = (&'static str, fn(&mut State));
pub const SCENES: &[Scene] = &[
    ("login", |s| {
        s.page = Page::Login;
        s.journal.prefs.theme = Theme::Light;
    }),
    ("sign-in-code", |s| {
        s.page = Page::Login;
        s.email_sent(crate::storage::SignInEmail {
            web: s.web.clone(),
            email: "sam@example.test".into(),
            request_id: Some(Id::from_u128(7)),
            sent_at: s.now,
        });
    }),
    ("app-link", |s| {
        s.os = Os::Browser;
        s.page = Page::Login;
        let url = s
            .web
            .join(&format!("/auth/verify#token={}", Id::from_u128(8)))
            .unwrap();
        s.open_link(url.as_str());
    }),
    ("demo", |s| {
        s.page = Page::Login;
        s.journal.prefs.theme = Theme::Light;
        s.web = url::Url::parse("https://review.bubsie.app/").unwrap();
    }),
    ("certificate-changed", |s| {
        s.page = Page::Login;
        s.journal.prefs.theme = Theme::Light;
        s.open(Page::Confirm(Confirm::Certificate));
        let mut ask = crate::app::AskTrust::sample();
        ask.server.changed = true;
        s.untrusted = Some(ask);
    }),
    ("certificate", |s| {
        s.page = Page::Login;
        s.journal.prefs.theme = Theme::Light;
        s.open(Page::Confirm(Confirm::Certificate));
        s.untrusted = Some(crate::app::AskTrust::sample());
    }),
    ("advanced", |s| {
        s.page = Page::Login;
        s.journal.prefs.theme = Theme::Light;
        s.toggle_advanced();
    }),
    ("welcome", |s| {
        s.page = Page::Family;
        s.journal.prefs.theme = Theme::Light;
    }),
    ("join", |s| {
        s.page = Page::Family;
        s.journal.prefs.theme = Theme::Light;
        s.open(Page::Join);
    }),
    ("setup", setup),
    ("setup-more", |s| {
        setup(s);
        s.fields.setup.as_mut().unwrap().expanded = true;
    }),
    ("today", today),
    #[cfg(feature = "android-voice")]
    ("android-voice", |s| {
        today(s);
        s.os = Os::Android;
    }),
    // The same afternoon as `today`, for store images shown side by side.
    ("today-nap", |s| {
        today(s);
        s.journal.prefs.theme = Theme::Dark;
        let baby_id = s.journal.selected.unwrap();
        s.journal.recent.get_mut(&baby_id).unwrap().insert(
            0,
            Event {
                paused: false,
                version: None,
                logged_by_id: None,
                created_at: None,
                id: Id::from_u128(399),
                baby_id,
                started_at: s.now - TimeDelta::seconds(353),
                ended_at: None,
                details: Details::inferred(Kind::Sleep, &[]),
            },
        );
        s.range = None;
    }),
    ("night", |s| {
        today(s);
        s.journal.prefs.night_mode = true;
    }),
    ("timer", |s| {
        today(s);
        s.quick(Kind::Sleep);
        s.now += TimeDelta::minutes(12);
        s.toast = None;
    }),
    ("nap", nap),
    ("edit-sleep", |s| {
        nap(s);
        s.edit(s.events()[0].id);
    }),
    ("edit-feed", |s| {
        nap(s);
        s.edit(s.events()[1].id);
    }),
    ("edit-diaper", |s| {
        nap(s);
        s.edit(s.events()[2].id);
    }),
    ("quick", |s| {
        nap(s);
        s.new_entry(Kind::Feed, true);
    }),
    ("entry", |s| {
        today(s);
        s.new_entry(Kind::Feed, false);
    }),
    ("pump", |s| {
        today(s);
        s.tab(Page::Pump);
    }),
    ("pump-empty", |s| {
        nap(s);
        s.tab(Page::Pump);
    }),
    ("pump-amount", |s| {
        today(s);
        s.tab(Page::Pump);
        s.quick(Kind::Pump);
        let id = s.events()[0].id;
        s.now += TimeDelta::minutes(12);
        s.stop(id);
    }),
    ("quick-amount", |s| {
        nap(s);
        s.new_entry(Kind::Feed, true);
        s.entry.running = false;
    }),
    ("history", |s| {
        today(s);
        s.tab(Page::History);
    }),
    ("days", |s| {
        today(s);
        s.tab(Page::History);
        s.history_tab(History::Days);
    }),
    ("week", |s| {
        today(s);
        s.page = Page::History;
        s.history = History::Week;
    }),
    ("averages", |s| {
        today(s);
        s.page = Page::History;
        s.history = History::Averages;
    }),
    ("measured", |s| {
        measured(s);
        s.tab(Page::Growth);
    }),
    ("measure-new", |s| {
        measured(s);
        s.tab(Page::Growth);
        s.measure(None);
    }),
    ("measure-edit", |s| {
        measured(s);
        s.tab(Page::Growth);
        s.measure(Some(s.measurements()[0].id));
    }),
    ("growth-empty", |s| {
        nap(s);
        let baby = s.journal.selected.unwrap();
        s.journal.growth.insert(baby, vec![]);
        let baby = &mut s.journal.profile.as_mut().unwrap().my_babies[0];
        baby.birth_weight_g = None;
        baby.gender = None;
        s.journal.prefs.imperial = true;
        s.tab(Page::Growth);
    }),
    ("growth", |s| {
        today(s);
        s.tab(Page::Growth);
    }),
    ("station", |s| {
        today(s);
        s.station(true);
    }),
    ("station-timer", |s| {
        nap(s);
        s.station(true);
    }),
    ("station-prompt", |s| {
        nap(s);
        s.station(true);
        s.toggle_action(Kind::Pump);
        s.toggle_action(Kind::Note);
        s.quick(Kind::Pump);
        s.now += TimeDelta::minutes(2);
        s.stop(s.events()[0].id);
        s.station_note = true;
    }),
    ("station-settings", |s| {
        nap(s);
        s.station(true);
        s.open(Page::StationSettings);
    }),
    ("settings", |s| {
        nap(s);
        let profile = s.journal.profile.as_mut().unwrap();
        profile.me.email = "test-6ygygbku@bubsie.test".into();
        profile.me.name = None;
        let baby = &mut profile.my_babies[0];
        baby.birth_date = s.now.date_naive() - Days::new(302);
        baby.gender = None;
        baby.birth_weight_g = None;
        s.journal.growth.clear();
        s.open(Page::Settings);
    }),
    ("settings-android", |s| on(s, Os::Android, None)),
    ("settings-ios", |s| on(s, Os::Ios, None)),
    ("reminders", |s| {
        on(s, Os::Ios, Some(Setting::Reminders));
        let baby = s.baby().unwrap().id;
        for kind in [Kind::Feed, Kind::Sleep] {
            let mut rule = s.reminder(baby, kind);
            rule.enabled = true;
            s.set_reminder(baby, kind, rule);
        }
    }),
    ("account", |s| {
        on(s, Os::Desktop, Some(Setting::Account));
    }),
    ("family", |s| on(s, Os::Desktop, Some(Setting::Family))),
    ("preferences", |s| {
        on(s, Os::Desktop, Some(Setting::Preferences));
    }),
    ("stations", |s| on(s, Os::Desktop, Some(Setting::Stations))),
    ("about", |s| on(s, Os::Desktop, Some(Setting::About))),
    ("android-partner-ask", |s| {
        partner_timers(s, Os::Android, PartnerSetup::Ask)
    }),
    ("android-partner-relay", |s| {
        partner_timers(s, Os::Android, PartnerSetup::Ask);
        s.delivery.as_mut().unwrap().fcm.as_mut().unwrap().relay = true;
    }),
    ("ios-partner-direct", |s| {
        partner_timers(s, Os::Ios, PartnerSetup::Ask);
        s.delivery.as_mut().unwrap().apple = Some(crate::api::AppleDelivery::Direct);
    }),
    ("android-partner-hosted", |s| {
        partner_timers(s, Os::Android, PartnerSetup::Hosted)
    }),
    ("android-partner-on", |s| {
        partner_timers(s, Os::Android, PartnerSetup::On)
    }),
    ("android-partner-off", |s| {
        partner_timers(s, Os::Android, PartnerSetup::Off)
    }),
    ("android-partner-disabled", |s| {
        partner_timers(s, Os::Android, PartnerSetup::Disabled)
    }),
    ("ios-partner-ask", |s| {
        partner_timers(s, Os::Ios, PartnerSetup::Ask)
    }),
    ("ios-partner-hosted", |s| {
        partner_timers(s, Os::Ios, PartnerSetup::Hosted)
    }),
    ("ios-partner-on", |s| {
        partner_timers(s, Os::Ios, PartnerSetup::On)
    }),
    ("ios-partner-off", |s| {
        partner_timers(s, Os::Ios, PartnerSetup::Off)
    }),
    ("ios-partner-disabled", |s| {
        partner_timers(s, Os::Ios, PartnerSetup::Disabled)
    }),
    ("timer-notifications", |s| {
        on(s, Os::Android, Some(Setting::TimerNotifications));
    }),
    ("android-pin-ask", |s| {
        partner_feed(s);
        s.open(Page::Confirm(Confirm::PinPartnerTimers(
            s.journal.selected.unwrap(),
        )));
    }),
    ("android-pin-on", |s| {
        partner_feed(s);
        s.set_partner_pinning(s.journal.selected.unwrap(), true);
        s.open(Page::Settings);
        s.open(Page::Setting(Setting::TimerNotifications));
    }),
    ("timer-notifications-blocked", |s| {
        on(s, Os::Android, Some(Setting::TimerNotifications));
        s.timers_allowed = Some(false);
    }),
    ("live-activities", |s| {
        on(s, Os::Ios, Some(Setting::LiveActivities));
    }),
    ("live-activities-off", |s| {
        on(s, Os::Ios, Some(Setting::LiveActivities));
        s.timers_allowed = Some(false);
    }),
    ("sign-out", |s| {
        today(s);
        s.open(Page::Settings);
        s.open(Page::Setting(Setting::Account));
        s.open(Page::Confirm(Confirm::SignOut));
    }),
    ("passkeys", |s| {
        today(s);
        s.open(Page::Settings);
        s.open(Page::Setting(Setting::Account));
        s.open(Page::Passkeys);
        s.passkeys = Some(vec![]);
    }),
    ("empty-week", empty_week),
    ("calendar", |s| {
        empty_week(s);
        s.month = s.week;
        s.open(Page::Calendar);
    }),
    ("week-full", |s| history(s, History::Week, true)),
    ("week-nap", |s| history(s, History::Week, false)),
    ("averages-full", |s| history(s, History::Averages, true)),
    ("averages-nap", |s| history(s, History::Averages, false)),
    ("privacy", |s| {
        s.page = Page::Login;
        s.open(Page::Privacy);
    }),
    ("delete-account", |s| {
        today(s);
        s.open(Page::DeleteAccount);
    }),
    ("deletion-code", |s| {
        today(s);
        s.open(Page::DeletionCode);
    }),
    ("confirm-deletion", |s| {
        today(s);
        s.open(Page::Confirm(Confirm::Account));
    }),
    ("account-deleted", |s| s.page = Page::AccountDeleted),
    ("baby", |s| {
        measured(s);
        s.journal.prefs.imperial = true;
        s.open(Page::Settings);
        s.baby_form(s.journal.selected);
    }),
    ("measure", |s| {
        measured(s);
        s.tab(Page::Growth);
        s.measure(None);
    }),
    ("empty", |s| {
        today(s);
        s.journal.recent.values_mut().for_each(Vec::clear);
    }),
];

/// Settings as one OS shows it, whatever this build runs on.
pub fn on(s: &mut State, os: Os, page: Option<Setting>) {
    today(s);
    s.os = os;
    s.timers_allowed = Some(true);
    s.apple_push_supported = os == Os::Ios;
    s.open(Page::Settings);
    if let Some(page) = page {
        s.open(Page::Setting(page));
    }
}

#[derive(Clone, Copy)]
pub enum PartnerSetup {
    Ask,
    Hosted,
    Off,
    Disabled,
    On,
}

pub fn partner_timers(s: &mut State, os: Os, setup: PartnerSetup) {
    use crate::{
        api::{AndroidProject, AppleDelivery, TimerDelivery},
        model::PushChoice,
        storage::{Owner, Server},
    };
    let ios = os == Os::Ios;
    on(
        s,
        os,
        Some(if ios {
            Setting::LiveActivities
        } else {
            Setting::TimerNotifications
        }),
    );
    let hosted = matches!(setup, PartnerSetup::Hosted);
    let enabled = !matches!(setup, PartnerSetup::Disabled);
    let web = if hosted {
        "https://bubsie.app/"
    } else {
        "https://home.example.test/"
    };
    let api = if hosted {
        "https://api.bubsie.app/graphql"
    } else {
        "https://home.example.test/graphql"
    };
    s.web = web.parse().unwrap();
    s.owner = Some(Owner {
        user: s.journal.profile.as_ref().unwrap().me.id,
        server: Server {
            web: s.web.clone(),
            api: api.parse().unwrap(),
        },
    });
    let app_id = "1:123456789:android:0123456789abcdef";
    s.delivery = Some(TimerDelivery {
        apple: enabled.then_some(if hosted {
            AppleDelivery::Direct
        } else {
            AppleDelivery::Relay
        }),
        ntfy: false,
        fcm: enabled.then(|| AndroidProject {
            app_id: app_id.into(),
            api_key: "example".into(),
            project_id: "family-demo".into(),
            relay: false,
        }),
    });
    s.journal.prefs.push_choice = match setup {
        PartnerSetup::Off => PushChoice::Off,
        PartnerSetup::On if ios => PushChoice::Apple { relay: true },
        PartnerSetup::On => PushChoice::Firebase(app_id.into()),
        _ => PushChoice::ServerDefault,
    };
    if s.uses_server_push() {
        s.push_status = "ready";
    }
    s.live_updates_allowed = true;
    s.journal.prefs.timer_status_bar = !matches!(setup, PartnerSetup::On);
}

pub fn partner_feed(s: &mut State) {
    partner_timers(s, Os::Android, PartnerSetup::Hosted);
    s.root(Page::Home);
    let baby = s.journal.selected.unwrap();
    s.journal.profile.as_mut().unwrap().my_babies[0].name = "River".into();
    let feed = &mut s.journal.recent.get_mut(&baby).unwrap()[0];
    feed.ended_at = None;
    feed.version = Some(1);
    feed.logged_by_id = Some(Id::from_u128(45));
}

fn setup(s: &mut State) {
    s.page = Page::Family;
    s.journal.prefs.theme = Theme::Light;
    s.baby_form(None);
}

pub fn today(s: &mut State) {
    let now = Local
        .with_ymd_and_hms(2026, 11, 13, 13, 18, 9)
        .unwrap()
        .to_utc();
    s.now = now;
    s.week = sunday(s.today());
    s.page = Page::Home;
    s.journal.prefs.theme = Theme::Light;
    s.journal.prefs.imperial = false;
    s.journal.prefs.ounces = false;
    let baby_id = Id::from_u128(2);
    let birth = s.today() - Days::new(81);
    let me = User {
        id: Id::from_u128(3),
        email: "sam@example.test".into(),
        name: Some("Sam".into()),
    };
    s.journal.set_profile(Profile {
        me: me.clone(),
        my_household: Some(Household {
            id: Id::from_u128(1),
            invite_code: "sunnyday".into(),
        }),
        archived_babies: vec![],
        can_manage_babies: true,
        my_babies: vec![Baby {
            id: baby_id,
            name: "Olive".into(),
            birth_date: birth,
            birth_weight_g: Some(3280),
            gender: Some("female".into()),
        }],
        household_members: vec![me],
    });
    let mut events = Vec::new();
    for day in 0..15 {
        let offset = now - TimeDelta::days(day);
        for (minutes, duration, details) in [
            (
                18,
                12,
                Details::Feed {
                    feed: Feed::Breast {
                        side: Some(Side::Right),
                    },
                    notes: None,
                },
            ),
            (
                51,
                0,
                Details::Diaper {
                    wet: true,
                    soiled: false,
                    color: None,
                    notes: None,
                },
            ),
            (
                119 + day * 2,
                64 + day * 2,
                Details::inferred(Kind::Sleep, &[]),
            ),
            (
                141,
                7,
                Details::Feed {
                    feed: Feed::Bottle {
                        amount_ml: Some(90 + day as i32),
                    },
                    notes: None,
                },
            ),
            (
                190,
                16,
                Details::Pump {
                    side: Side::Both,
                    amount_ml: Some(110),
                    notes: None,
                },
            ),
            (
                232,
                0,
                Details::Diaper {
                    wet: true,
                    soiled: true,
                    color: None,
                    notes: None,
                },
            ),
            (345, 139, Details::inferred(Kind::Sleep, &[])),
            (
                360,
                9,
                Details::Feed {
                    feed: Feed::Bottle {
                        amount_ml: Some(80),
                    },
                    notes: None,
                },
            ),
            (
                378,
                0,
                Details::Note {
                    text: "A big smile for Dad".into(),
                },
            ),
        ] {
            let start = offset - TimeDelta::minutes(minutes);
            events.push(Event {
                paused: false,
                version: None,
                logged_by_id: None,
                created_at: None,
                id: Id::from_u128(100 + events.len() as u128),
                baby_id,
                started_at: start,
                ended_at: Some(start + TimeDelta::minutes(duration)),
                details,
            });
        }
    }
    s.journal.recent.insert(baby_id, events[..100].to_vec());
    s.range = Some(Period {
        baby: baby_id,
        from: midnight(birth),
        to: now,
        events,
    });
    let measurements = [
        (78, 5480, 582, 392),
        (60, 4900, 561, 382),
        (30, 4160, 534, 367),
        (14, 3590, 515, 355),
    ]
    .into_iter()
    .map(|(days, weight, length, head)| Measurement {
        id: Id::from_u128(days as u128),
        baby_id,
        measured_at: (birth + Days::new(days))
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc(),
        weight_g: Some(weight),
        length_mm: Some(length),
        head_mm: Some(head),
        notes: None,
    })
    .collect();
    s.journal.growth.insert(baby_id, measurements);
}

// A settled timer with both recent and older logs, including a sleep spanning midnight.
pub fn nap(s: &mut State) {
    today(s);
    s.now = Local
        .with_ymd_and_hms(2026, 12, 28, 15, 48, 5)
        .unwrap()
        .to_utc();
    s.week = sunday(s.today());
    s.journal.prefs.theme = Theme::Dark;
    s.journal.prefs.ounces = true;
    let baby_id = s.journal.selected.unwrap();
    let formula = |ml| Details::Feed {
        feed: Feed::Formula {
            amount_ml: Some(ml),
        },
        notes: None,
    };
    let mut events = vec![];
    for (minutes, length, details) in [
        (6, None, Details::inferred(Kind::Sleep, &[])),
        (46, Some(30), formula(207)),
        (131, Some(0), Details::inferred(Kind::Diaper, &[])),
        (205, Some(18), formula(210)),
        (290, Some(0), Details::inferred(Kind::Diaper, &[])),
        (350, Some(30), formula(213)),
        (391, Some(0), Details::inferred(Kind::Diaper, &[])),
        (988, Some(566), Details::inferred(Kind::Sleep, &[])),
    ] {
        let mut start = s.now - TimeDelta::minutes(minutes);
        if length.is_none() {
            start += TimeDelta::seconds(7);
        }
        events.push(Event {
            paused: false,
            version: None,
            logged_by_id: None,
            created_at: None,
            id: Id::from_u128(400 + events.len() as u128),
            baby_id,
            started_at: start,
            ended_at: length.map(|n| start + TimeDelta::minutes(n)),
            details,
        });
    }
    s.journal.recent.insert(baby_id, events);
    s.range = None;
}

fn measured(s: &mut State) {
    today(s);
    s.now += TimeDelta::days(45);
    s.journal.prefs.theme = Theme::Dark;
    let baby = &mut s.journal.profile.as_mut().unwrap().my_babies[0];
    baby.birth_date += TimeDelta::days(45);
    for measurement in s.journal.growth.get_mut(&baby.id).unwrap() {
        measurement.measured_at += TimeDelta::days(45);
    }
}

fn empty_week(s: &mut State) {
    history(s, History::Week, false);
    s.journal.prefs.theme = Theme::Light;
    s.range.as_mut().unwrap().events.clear();
}

fn history(s: &mut State, view: History, full: bool) {
    nap(s);
    s.page = Page::History;
    s.history = view;
    let baby_id = s.journal.selected.unwrap();
    let mut events = s.events();
    if full {
        for day in 1..15 {
            for (minutes, len, details) in [
                (143, 0, Details::inferred(Kind::Diaper, &[])),
                (
                    120,
                    20,
                    Details::Feed {
                        feed: Feed::Formula {
                            amount_ml: Some(110 + day),
                        },
                        notes: None,
                    },
                ),
                (320, 60 + day * 2, Details::inferred(Kind::Sleep, &[])),
            ] {
                let started_at = s.now - TimeDelta::minutes(i64::from(day * 1440 + minutes));
                events.push(Event {
                    paused: false,
                    version: None,
                    logged_by_id: None,
                    created_at: None,
                    id: Id::from_u128(400 + events.len() as u128),
                    baby_id,
                    started_at,
                    ended_at: Some(started_at + TimeDelta::minutes(i64::from(len))),
                    details,
                });
            }
        }
    }
    s.range = Some(Period {
        baby: baby_id,
        from: midnight(s.today() - Days::new(60)),
        to: s.now,
        events,
    });
}
