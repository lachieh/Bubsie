use chrono::TimeDelta;
use rune::{BackGestureEvent, Env, Key, Runtime, TouchPhase, a11y::Action};

use crate::{
    State,
    app::{Page, Setting},
    model::Kind,
    platform::Os,
    scenes,
    storage::{Owner, Server},
    ui,
};

fn screen(width: f32, height: f32, scene: fn(&mut State)) -> Runtime<State> {
    let mut state = State::default();
    scene(&mut state);
    state.journal.prefs.sound = false;
    let mut rt =
        Runtime::new(state, ui::view, (width, height), Env::new(true, 1.)).strict_keys(true);
    for font in crate::FONTS {
        assert!(!rt.add_static_font(font).is_empty());
    }
    rt.set_font_families(crate::FAMILIES.0, crate::FAMILIES.1);
    rt.frame(0.);
    rt
}

#[test]
fn arrow_keys_and_range_endpoints_adjust_the_focused_slider() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.new_entry(Kind::Diaper, false);
    });
    rt.focus_by_role("slider", "Time, minutes from one hour ago");
    for (key, ago) in [
        (Key::Left, 5),
        (Key::Right, 0),
        (Key::Down, 5),
        (Key::Up, 0),
        (Key::End, 0),
        (Key::Home, 60),
    ] {
        rt.key(key.into());
        rt.frame(0.02);
        assert_eq!(rt.state.entry.end, crate::forms::When::Ago(ago));
    }
}

#[test]
fn growth_chart_steps_between_readings_with_keys_and_accessibility_actions() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.tab(Page::Growth);
    });
    let label = "Weight chart, 5 measurements";
    rt.focus_by_role("slider", label);
    for (key, index) in [
        (Key::Left, 3),
        (Key::Home, 0),
        (Key::Right, 1),
        (Key::End, 4),
    ] {
        rt.key(key.into());
        rt.frame(0.02);
        assert_eq!(rt.state.point, Some(index));
    }
    assert!(
        rt.accessibility_action_by_role("slider", label, Action::Decrement, None)
            .unwrap()
    );
    rt.frame(0.02);
    assert_eq!(rt.state.point, Some(3));
    let [x, y, w, h] = rt.find_by_role("slider", label).unwrap().rect;
    rt.pointer_down(x + w * 0.42, y + h * 0.5);
    rt.pointer_up(x + w * 0.42, y + h * 0.5);
    rt.frame(0.1);
    assert_eq!(rt.state.point, Some(2));
    rt.click_by_role("button", "Length");
    rt.frame(0.02);
    rt.find_by_role("slider", "Length chart, 4 measurements")
        .unwrap();
    assert!(rt.state.point.is_none());
}

#[test]
fn android_back_dismisses_one_surface_and_releases_the_home_screen() {
    let mut rt = screen(390., 844., scenes::today);
    rt.click_by_role("button", "History");
    rt.click_by_role("button", "Settings");
    rt.frame(0.);
    assert!(rt.back_gesture(BackGestureEvent::Cancelled));
    assert_eq!(rt.state.page, Page::Settings);
    assert!(rt.back_gesture(BackGestureEvent::Committed));
    rt.frame(0.);
    assert_eq!(rt.state.page, Page::History);
    assert!(rt.back_gesture(BackGestureEvent::Committed));
    rt.frame(0.);
    assert_eq!(rt.state.page, Page::Home);
    assert!(!rt.back_gesture(BackGestureEvent::Committed));
}

#[test]
fn settings_pages_share_one_sheet_and_back_climbs_a_page_at_a_time() {
    let mut rt = screen(390., 844., scenes::today);
    rt.click_by_role("button", "Settings");
    rt.frame(0.5);
    let sheet = rt.find_by_role("dialog", "Settings").unwrap().rect;
    assert!(rt.find_by_role("button", "Back").is_err());
    rt.click_by_role("button", "Account");
    rt.frame(0.5);
    assert_eq!(rt.find_by_role("dialog", "Account").unwrap().rect, sheet);
    assert!(rt.find_by_role("dialog", "Settings").is_err());
    rt.click_by_role("button", "Passkeys");
    rt.frame(0.5);
    rt.find_by_role("dialog", "Passkeys").unwrap();
    assert!(rt.back_gesture(BackGestureEvent::Committed));
    rt.frame(0.5);
    rt.find_by_role("dialog", "Account").unwrap();
    rt.click_by_role("button", "Back");
    rt.frame(0.5);
    rt.find_by_role("dialog", "Settings").unwrap();
    rt.click_by_role("button", "Account");
    rt.frame(0.5);
    rt.click_by_role("button", "Close");
    rt.frame(0.5);
    assert_eq!(rt.state.page, Page::Home);
    assert!(!rt.state.can_go_back());
}

#[test]
fn closing_settings_opened_from_a_station_returns_to_the_station() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.station(true);
        s.open(Page::StationSettings);
    });
    rt.update(|_, tx| tx.scroll_to_bottom_instant("scroll-StationSettings"));
    rt.frame(0.5);
    rt.click_by_role("button", "All settings");
    rt.frame(0.5);
    rt.click_by_role("button", "Preferences");
    rt.frame(0.5);
    rt.click_by_role("button", "Close");
    rt.frame(0.5);
    assert_eq!(rt.state.page, Page::Station);
}

#[test]
fn the_microphone_and_settings_frame_the_centered_baby_name() {
    for width in [320., 390., 448., 768.] {
        let mut rt = screen(width, 844., scenes::today);
        rt.set_system_reduced_motion(true);
        for name in ["Olive", "Alexandria Clementine Rose"] {
            for scale in [1., 1.5, 2.] {
                rt.set_system_text_scale(scale);
                rt.update(|s, _| {
                    s.journal.profile.as_mut().unwrap().my_babies[0].name = name.into();
                    s.os = Os::Ios;
                });
                rt.frame(0.02);
                assert!(rt.find_by_role("button", "Ask Bubsie").is_err());
                rt.find_by_role("switch", "Night mode").unwrap();
                let before = rt.find("scroll-Home").unwrap();
                rt.update(|s, _| s.os = Os::Android);
                rt.frame(0.02);
                let ask = rt.find_by_role("button", "Ask Bubsie");
                assert_eq!(ask.is_ok(), cfg!(feature = "android-voice"));
                assert_eq!(
                    rt.find_by_role("switch", "Night mode").is_ok(),
                    ask.is_err()
                );
                let heading = rt.find_by_role("heading", name).unwrap();
                let [x, _, w, _] = heading.rect;
                assert!((x + w / 2. - width / 2.).abs() < 1., "{width} at {scale}×");
                let [left, _, ink, _] = rt.core().presented_ink_bounds_by_path()[&heading.path];
                let offset = x + left + ink / 2. - width / 2.;
                assert!(
                    offset.abs() < 2.,
                    "{name} off by {offset} at {width} × {scale}"
                );
                assert_eq!(rt.find("scroll-Home").unwrap(), before);
                if let Ok(ask) = ask {
                    let [right, top, size, height] =
                        rt.find_by_role("button", "Settings").unwrap().rect;
                    assert_eq!(ask.rect, [width - right - size, top, size, height]);
                    assert!(size >= 44. && height >= 44.);
                    assert!(
                        ask.rect[0] + size <= x && x + w <= right,
                        "{name} overlaps a header control at {width} × {scale}"
                    );
                }
            }
        }
    }
}

#[cfg(feature = "android-voice")]
#[test]
fn voice_keeps_night_mode_in_settings_and_the_mic_on_caregiver_tabs() {
    use crate::model::Theme;
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.os = Os::Android;
    });
    rt.update(|s, _| s.journal.prefs.sound = true);
    rt.click_by_role("button", "Settings");
    rt.frame(0.5);
    let night = rt.find_by_role("switch", "Night mode").unwrap().rect;
    let preferences = rt.find_by_role("button", "Preferences").unwrap().rect;
    assert!(night[1] + night[3] <= preferences[1]);
    rt.click_by_role("switch", "Night mode");
    rt.frame(0.1);
    assert!(rt.state.journal.prefs.night_mode);
    assert_eq!(rt.state.journal.prefs.appearance(), Theme::Dark);
    assert!(!rt.state.journal.prefs.chime_enabled());
    rt.click_by_role("button", "Preferences");
    rt.frame(0.5);
    assert!(rt.find_by_role("switch", "Night mode").is_err());
    rt.click_by_role("button", "Close");
    rt.frame(0.5);
    let mic = rt.find_by_role("button", "Ask Bubsie").unwrap().rect;
    for tab in [Page::History, Page::Growth, Page::Pump, Page::Home] {
        rt.update(|s, _| s.tab(tab));
        rt.frame(0.5);
        assert_eq!(rt.find_by_role("button", "Ask Bubsie").unwrap().rect, mic);
        assert!(rt.find_by_role("switch", "Night mode").is_err());
    }
    rt.click_by_role("button", "Settings");
    rt.frame(0.5);
    assert!(rt.state.journal.prefs.night_mode);
    rt.click_by_role("switch", "Night mode");
    rt.frame(0.1);
    assert_eq!(rt.state.journal.prefs.appearance(), Theme::Light);
    assert!(rt.state.journal.prefs.chime_enabled());
}

#[cfg(feature = "android-voice")]
#[test]
fn turning_ask_bubsie_off_removes_every_way_to_open_it() {
    let mut rt = screen(411., 844., |s| {
        scenes::today(s);
        s.os = Os::Android;
        s.open(Page::Settings);
    });
    let ask = rt.find_by_role("switch", "Ask Bubsie").unwrap().rect;
    let night = rt.find_by_role("switch", "Night mode").unwrap().rect;
    rt.find_by_role("button", "Gemini Nano").unwrap();
    rt.click_by_role("switch", "Ask Bubsie");
    rt.frame(0.5);
    assert!(rt.state.voice_off);
    assert!(rt.find_by_role("button", "Gemini Nano").is_err());
    assert_eq!(rt.find_by_role("switch", "Ask Bubsie").unwrap().rect, ask);
    assert_eq!(rt.find_by_role("switch", "Night mode").unwrap().rect, night);
    rt.click_by_role("button", "Close");
    for tab in [Page::Home, Page::History, Page::Growth, Page::Pump] {
        rt.update(|s, _| s.tab(tab));
        rt.frame(0.5);
        assert!(rt.find_by_role("button", "Ask Bubsie").is_err());
        rt.find_by_role("button", "Settings").unwrap();
    }
    rt.click_by_role("button", "Settings");
    rt.frame(0.5);
    rt.click_by_role("switch", "Ask Bubsie");
    rt.frame(0.5);
    rt.find_by_role("button", "Gemini Nano").unwrap();
    rt.click_by_role("button", "Close");
    rt.frame(0.5);
    rt.find_by_role("button", "Ask Bubsie").unwrap();
}

#[cfg(feature = "android-voice")]
#[test]
fn voice_is_absent_while_loading_and_stations_keep_the_night_switch() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.os = Os::Android;
        s.journal.recent.clear();
    });
    assert!(rt.find_by_role("button", "Ask Bubsie").is_err());
    assert!(rt.find_by_role("switch", "Night mode").is_err());
    rt.update(|s, _| {
        scenes::today(s);
        s.os = Os::Android;
        s.station(true);
    });
    rt.frame(0.5);
    assert!(rt.state.ready());
    assert!(rt.find_by_role("button", "Ask Bubsie").is_err());
    rt.find_by_role("switch", "Night mode").unwrap();
}

#[test]
fn a_cached_timer_can_be_finished_while_its_log_is_still_loading() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        for event in s.events().into_iter().filter(|e| e.running()) {
            s.stop(event.id);
        }
        s.quick(Kind::Sleep);
        s.now += TimeDelta::minutes(20);
        s.choose_baby(s.journal.selected.unwrap());
    });
    assert!(!rt.state.ready());
    let running = |s: &State| s.events().iter().filter(|e| e.running()).count();
    assert_eq!(running(&rt.state), 1);
    rt.click_by_role("button", "Pause");
    rt.frame(0.1);
    assert_eq!(running(&rt.state), 1);
    rt.click_by_role("button", "Done");
    rt.frame(0.1);
    assert_eq!(running(&rt.state), 0);
}

#[test]
fn each_os_adds_only_its_own_settings() {
    for (os, allowed, shown) in [
        (Os::Android, Some(true), Some("Timer notifications")),
        (Os::Ios, Some(true), Some("Live Activities")),
        (Os::Ios, None, None),
        (Os::Browser, None, None),
        (Os::Desktop, None, None),
    ] {
        let mut rt = screen(390., 844., scenes::today);
        rt.update(|s, _| {
            s.os = os;
            s.timers_allowed = allowed;
            s.open(Page::Settings);
        });
        rt.frame(0.5);
        for name in ["Timer notifications", "Live Activities"] {
            assert_eq!(
                rt.find_by_role("button", name).is_ok(),
                shown == Some(name),
                "{name} on {os:?}"
            );
        }
        for name in ["Account", "Family", "Preferences", "Stations"] {
            rt.find_by_role("button", name).unwrap();
        }
        assert_eq!(
            rt.find_by_role("button", "Gemini Nano").is_ok(),
            os == Os::Android && cfg!(feature = "android-voice")
        );
        assert_eq!(
            rt.find_by_role("button", "Reminders").is_ok(),
            matches!(os, Os::Ios | Os::Android)
        );
    }
}

#[test]
fn reminders_are_adjustable_and_permission_is_separate_from_timer_access() {
    for os in [Os::Android, Os::Ios] {
        let mut rt = screen(390., 844., scenes::today);
        rt.update(|s, _| {
            s.os = os;
            s.timers_allowed = Some(false);
            s.open(Page::Settings);
        });
        rt.frame(0.5);
        rt.click_by_role("button", "Reminders");
        rt.frame(0.5);
        for name in ["Feeding", "Pumping", "Diaper", "Sleep"] {
            rt.find_by_role("switch", name).unwrap();
        }
        let baby = rt.state.baby().unwrap().id;
        rt.click_by_role("switch", "Feeding");
        rt.frame(0.1);
        rt.click_by_role("button", "Increase feeding interval");
        rt.frame(0.1);
        assert_eq!(rt.state.reminder(baby, Kind::Feed).minutes, 135);
        rt.click_by_role("switch", "Feeding");
        rt.frame(0.1);
        assert!(!rt.state.reminder(baby, Kind::Feed).enabled);
        rt.click_by_role("switch", "Feeding");
        rt.frame(0.1);
        assert_eq!(rt.state.reminder(baby, Kind::Feed).minutes, 135);
        assert!(
            rt.find_by_role("button", "Open notification settings")
                .is_err()
        );
        rt.update(|s, _| s.reminders_allowed = Some(false));
        rt.frame(0.5);
        rt.find_by_role("button", "Open notification settings")
            .unwrap();
    }
}

#[test]
fn night_logging_is_tactile_and_restores_the_chime_and_appearance() {
    use crate::model::Theme;
    let mut rt = screen(390., 844., scenes::today);
    rt.update(|s, _| s.journal.prefs.sound = true);
    rt.click_by_role("switch", "Night mode");
    rt.frame(0.1);
    assert_eq!(rt.take_haptics(), [rune::Haptic::Selection]);
    assert_eq!(rt.state.journal.prefs.appearance(), Theme::Dark);
    assert!(!rt.state.journal.prefs.chime_enabled());
    rt.click_by_role("button", "Diaper");
    rt.frame(0.1);
    assert_eq!(rt.take_haptics(), [rune::Haptic::Selection]);
    assert_eq!(rt.state.events()[0].kind(), Kind::Diaper);
    rt.click_by_role("button", "Settings");
    rt.frame(0.5);
    rt.click_by_role("button", "Preferences");
    rt.frame(0.5);
    rt.click_by_role("switch", "Night mode");
    rt.frame(0.1);
    assert!(rt.state.journal.prefs.chime_enabled());
    assert_eq!(rt.state.journal.prefs.appearance(), Theme::Light);
}

#[test]
fn choosing_which_timers_show_updates_the_summary_and_a_block_disables_the_choice() {
    let mut rt = screen(390., 844., |s| {
        scenes::on(s, Os::Android, Some(Setting::TimerNotifications));
    });
    rt.click_by_role("switch", "Feed");
    rt.click_by_role("switch", "Receive with ntfy");
    rt.click_by_role("switch", "Show in status bar");
    rt.click_by_role("switch", "Show details when locked");
    rt.frame(0.1);
    let prefs = &rt.state.journal.prefs;
    assert_eq!(prefs.timers, vec![Kind::Sleep, Kind::Pump]);
    assert!(prefs.lock_screen_details);
    assert!(!prefs.timer_status_bar);
    assert!(prefs.partner_push);
    assert_eq!(rt.state.shown_controls()["statusBar"], false);
    rt.update(|s, _| s.timers_allowed = Some(false));
    rt.frame(0.1);
    rt.find_by_role("button", "Turn on notifications").unwrap();
    rt.click_by_role("switch", "Feed");
    rt.frame(0.1);
    assert_eq!(rt.state.journal.prefs.timers, vec![Kind::Sleep, Kind::Pump]);
}

#[test]
fn first_partner_tap_asks_once_and_pinning_can_be_changed_in_settings() {
    for answer in ["Pin automatically", "Keep off", "Close"] {
        let mut rt = screen(412., 922., scenes::partner_feed);
        let baby = rt.state.journal.selected.unwrap();
        let tag = format!(
            "{}/feed",
            rt.state.shown_controls()["scope"].as_str().unwrap()
        );
        let timer = rt.state.shown_controls()["timers"][&tag].clone();
        assert_eq!(timer["pinOffer"], baby.to_string());
        assert!(timer["autoPin"].is_null());
        let tap = format!("timer-open:{}", timer["finish"].as_str().unwrap());
        rt.update(|s, _| assert!(s.control(&tap)));
        rt.frame(0.5);
        rt.find_by_role("alertdialog", "Pin partner timers?")
            .unwrap();
        assert_eq!(rt.state.shown_controls()["timers"][&tag]["autoPin"], false);
        rt.click_by_role("button", answer);
        rt.frame(0.5);
        assert_eq!(rt.state.page, Page::Home);
        let enabled = answer == "Pin automatically";
        rt.update(|s, _| {
            let saved = serde_json::to_vec(&s.journal.snapshot()).unwrap();
            s.journal = serde_json::from_slice(&saved).unwrap();
            assert!(!s.control(&tap));
            assert_eq!(s.shown_controls()["timers"][&tag]["autoPin"], enabled);
            s.open(Page::Setting(Setting::TimerNotifications));
        });
        rt.frame(0.5);
        rt.click_by_role("switch", "Pin partner timers for River");
        rt.frame(0.1);
        assert_eq!(
            rt.state.shown_controls()["timers"][&tag]["autoPin"],
            !enabled
        );
    }
}

#[test]
fn station_note_uses_its_tile_and_preserves_the_other_controls() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.station(true);
        s.toggle_action(Kind::Pump);
        s.toggle_action(Kind::Note);
    });
    let pump = rt.find_by_role("button", "Pump").unwrap().rect;
    let note = rt.find_by_role("button", "Note").unwrap().rect;
    assert_eq!(pump[1], note[1]);
    assert_eq!(pump[2], note[2]);
    rt.click_by_role("button", "Note");
    rt.frame(0.1);
    assert_eq!(rt.state.page, Page::Station);
    rt.find_by_role("textbox", "Quick note").unwrap();
    rt.update(|s, _| s.fields.set("station-note", "  First giggle  "));
    rt.frame(0.1);
    rt.click_by_role("button", "Save note");
    rt.frame(0.1);
    assert!(!rt.state.station_note);
    assert_eq!(rt.state.events()[0].details.notes(), Some("First giggle"));
    rt.find_by_role("button", "Pump").unwrap();
}

#[test]
fn a_station_with_all_actions_hidden_has_a_way_to_restore_them() {
    let mut rt = screen(320., 568., |s| {
        scenes::today(s);
        s.station(true);
        for kind in Kind::HOME {
            s.toggle_action(kind);
        }
    });
    assert!(rt.state.journal.prefs.actions.is_empty());
    rt.click_by_role("button", "Choose actions");
    assert_eq!(rt.state.page, Page::StationSettings);
    rt.frame(0.);
    rt.click_by_role("switch", "Sleep");
    rt.frame(0.);
    rt.click_by_role("button", "Close");
    rt.frame(0.);
    assert_eq!(rt.state.page, Page::Station);
    assert_eq!(rt.state.journal.prefs.actions, vec![Kind::Sleep]);
}

#[test]
fn every_scene_exposes_a_named_accessible_tree_at_phone_and_tablet_sizes() {
    let mut failures = Vec::new();
    for &(name, init) in scenes::SCENES {
        for (width, height) in [(320., 568.), (390., 844.), (1024., 768.)] {
            let rt = screen(width, height, init);
            assert!(!rt.accessibility_tree().nodes.is_empty(), "{name}");
            let issues = rt.a11y_audit();
            if !issues.is_empty() {
                failures.push(format!("{name} at {width}: {issues:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn advanced_reveals_the_server_url_in_place_without_losing_the_email() {
    let mut rt = screen(390., 844., |s| {
        s.page = Page::Login;
        s.fields.set("email", "caregiver@example.test");
    });
    assert!(rt.find_by_role("textbox", "Server URL").is_err());
    rt.click_by_role("button", "Advanced");
    rt.frame(0.02);
    assert_eq!(rt.state.page, Page::Login);
    rt.find_by_role("textbox", "Server URL").unwrap();
    rt.find_by_role("textbox", "Email address").unwrap();
    assert_eq!(
        rt.state.fields.get("server"),
        rt.state.web.origin().ascii_serialization()
    );
    rt.click_by_role("button", "Advanced");
    rt.frame(0.02);
    assert!(rt.find_by_role("textbox", "Server URL").is_err());
    assert_eq!(rt.state.fields.get("email"), "caregiver@example.test");
    assert!(!rt.state.can_go_back());
}

#[test]
fn the_server_address_stays_readable_above_the_phone_keyboard() {
    for (width, height, keyboard, scale) in [
        (320., 568., 260., 1.),
        (390., 844., 336., 1.),
        (320., 568., 260., 2.),
    ] {
        let mut rt = screen(width, height, |s| s.page = Page::Login);
        rt.set_system_reduced_motion(true);
        rt.set_system_text_scale(scale);
        rt.set_safe_area([32., 0., 24., 0.]);
        rt.update(|_, tx| tx.scroll_to_bottom_instant("scroll-Login"));
        rt.frame(0.02);
        rt.click_by_role("button", "Advanced");
        rt.frame(0.5);
        let (x, y) = rt.find("server").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        assert!(rt.state.fields.read("server").focused);
        rt.set_keyboard_inset(keyboard);
        rt.frame(0.02);
        rt.frame(0.5);
        let [_, top, _, h] = rt.find_by_role("textbox", "Server URL").unwrap().rect;
        assert!(
            top >= 32. && top + h <= height - keyboard,
            "URL at {top}..{} on {width}",
            top + h
        );
        rt.update(|_, tx| tx.scroll_to_bottom_instant("scroll-Login"));
        rt.frame(0.5);
        let [_, top, _, h] = rt.find_by_role("button", "Save server").unwrap().rect;
        assert!(
            top >= 32. && top + h <= height - keyboard,
            "Save at {top}..{} on {width}",
            top + h
        );
    }
}

#[test]
fn system_text_size_reflows_the_sign_in_form() {
    let mut rt = screen(320., 568., |s| s.page = Page::Login);
    let (_, before) = rt.find("send-link").unwrap();
    rt.set_system_text_scale(2.);
    rt.frame(0.02);
    let (_, after) = rt.find("send-link").unwrap();
    assert!(after > before, "The form needs room for the larger text");
    rt.key(Key::PageDown.into());
    rt.frame(0.5);
    rt.click_by_role("button", "Use a link");
    assert_eq!(rt.state.page, Page::PasteLink);
}

#[test]
fn dates_stay_readable_without_horizontal_scrolling() {
    let forms: &[scenes::Scene] = &[
        ("Date", |s| {
            scenes::today(s);
            let diaper = s
                .events()
                .into_iter()
                .find(|e| e.kind() == Kind::Diaper)
                .unwrap();
            s.edit(diaper.id);
        }),
        ("Birthday", |s| {
            scenes::today(s);
            s.baby_form(s.journal.selected);
        }),
        ("Date measured", |s| {
            scenes::today(s);
            s.measure(None);
        }),
    ];
    for &(name, init) in forms {
        for width in [320., 390., 540.] {
            let mut rt = screen(width, 844., init);
            rt.set_system_reduced_motion(true);
            if name == "Date" {
                rt.click_by_role("button", "Pick time");
            }
            for scale in [1., 1.25, 1.5, 2.] {
                rt.set_system_text_scale(scale);
                rt.frame(0.02);
                let field = rt.find_by_role("button", name).unwrap();
                assert!(rt.find_by_role("textbox", name).is_err());
                let available = field.rect[2] - 2. * 13. - 16. - 8.;
                assert!(
                    available >= 6.86 * 16. * scale,
                    "{name} at {width} × {scale} has {available} points for a full date"
                );
            }
        }
    }
}

#[test]
fn pounds_and_ounces_are_centered_beside_their_values() {
    for (width, scale) in [(449., 1.), (320., 2.)] {
        let mut rt = screen(width, 960., |s| {
            scenes::today(s);
            s.journal.prefs.imperial = true;
            s.baby_form(s.journal.selected);
        });
        rt.set_system_reduced_motion(true);
        rt.set_system_text_scale(scale);
        rt.frame(0.02);
        let ink = rt.core().presented_ink_bounds_by_path();
        let elements = rt.elements();
        for (name, unit) in [("Pounds (lb)", "lb"), ("Ounces (oz)", "oz")] {
            let field = rt.find_by_role("textbox", name).unwrap();
            let suffix = elements
                .iter()
                .find(|e| !e.inert && e.text.as_deref() == Some(unit))
                .unwrap();
            let center = field.rect[1] + field.rect[3] / 2.;
            for element in [&field, suffix] {
                let [_, top, _, height] = ink[&element.path];
                let text_center = element.rect[1] + top + height / 2.;
                assert!((text_center - center).abs() < 1., "{name} at {scale}×");
            }
        }
    }
}

#[test]
fn phone_layouts_fit_across_system_text_sizes() {
    let forms: &[scenes::Scene] = &[
        ("email", |s| {
            s.page = Page::Mail;
            s.fields.set("email", "a.long.email.address@example.test");
        }),
        ("family", |s| s.page = Page::Family),
        ("invitation", |s| s.page = Page::Join),
        ("pair", |s| s.page = Page::Approve),
        ("server", |s| {
            s.page = Page::Login;
            s.toggle_advanced();
        }),
        ("passkeys", |s| s.page = Page::Passkeys),
        ("station-code", |s| s.page = Page::Device),
        ("sleep", |s| {
            scenes::today(s);
            s.new_entry(Kind::Sleep, true);
        }),
        ("edit", |s| {
            scenes::today(s);
            s.edit(s.events()[0].id);
        }),
        ("weight", |s| {
            scenes::today(s);
            s.journal.prefs.imperial = true;
            s.baby_form(None);
        }),
        ("calendar", |s| {
            scenes::today(s);
            s.open(Page::Calendar);
        }),
    ];
    let mut failures = Vec::new();
    for &(name, init) in scenes::SCENES.iter().chain(forms) {
        for (width, height) in [(320., 568.), (390., 844.)] {
            let mut rt = screen(width, height, init);
            rt.set_system_reduced_motion(true);
            for scale in [1., 1.25, 1.5, 2.] {
                rt.set_system_text_scale(scale);
                rt.frame(0.02);
                for warning in rt.overflow_warnings() {
                    failures.push(format!("{name} at {width} × {scale}: {}", warning.message));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn log_rows_expose_both_times_and_the_save_state_to_assistive_controls() {
    let mut rt = screen(320., 568., |s| {
        scenes::today(s);
        for entries in s.journal.recent.values_mut() {
            entries.truncate(2);
        }
        s.tab(Page::History);
    });
    rt.find_by_role(
        "button",
        "Edit Feed at 1:00 PM to 1:12 PM, Breast, right · 12 min",
    )
    .unwrap();
    rt.find_by_role("button", "Edit Diaper at 12:27 PM, Wet")
        .unwrap();
    rt.update(|s, _| s.quick(Kind::Sleep));
    rt.frame(0.02);
    rt.find_by_role(
        "button",
        "Edit Sleep at 1:18 PM, in progress, Crib, Pending",
    )
    .unwrap();
    rt.update(|s, _| {
        let id = s.journal.outbox[0].id;
        s.journal.reject(id, "Check the time");
    });
    rt.frame(0.02);
    rt.find_by_role(
        "button",
        "Edit Sleep at 1:18 PM, in progress, Crib, Not saved",
    )
    .unwrap();
    rt.click_by_role("button", "Retry saving Sleep at 1:18 PM");
    assert!(rt.state.journal.outbox[0].error.is_none());
}

#[test]
fn a_message_expiring_keeps_the_scrolled_action_under_the_same_finger() {
    for (width, height, scale, message) in [
        (1280., 720., 1., "Baby added"),
        (390., 844., 1., "Profile updated"),
        (320., 568., 2., "Measurement saved"),
        (320., 568., 2., "Pump finished · 1h 20m · 3.5 oz"),
    ] {
        let mut rt = screen(width, height, scenes::today);
        rt.set_system_reduced_motion(true);
        rt.set_system_text_scale(scale);
        rt.update(|s, _| {
            s.toast(message, None);
            s.open(Page::Settings);
            s.open(Page::Setting(Setting::Account));
        });
        rt.frame(0.02);
        rt.update(|_, tx| tx.scroll_to_bottom_instant("scroll-Setting(Account)"));
        rt.frame(0.5);
        let [left, top, w, h] = rt.find_by_role("button", "Sign out").unwrap().rect;
        assert!(top > 0. && top + h <= height, "{top} at {width}");
        rt.update(|s, _| s.toast = None);
        rt.frame(0.5);
        let after = rt.find_by_role("button", "Sign out").unwrap().rect;
        assert_eq!(after, [left, top, w, h], "Sign out moved at {width}");
        let (x, y) = (left + w / 2., top + h / 2.);
        rt.touch(1, TouchPhase::Started, x, y, 1.);
        rt.touch(1, TouchPhase::Ended, x, y, 1.1);
        rt.frame(0.1);
        assert_eq!(rt.state.page, Page::Confirm(crate::app::Confirm::SignOut));
    }
}

#[test]
fn pump_taps_survive_clock_updates_between_touch_down_and_release() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.journal.recent.values_mut().for_each(Vec::clear);
    });
    let tap = |rt: &mut Runtime<State>, name: &str, time: f64| {
        let [left, top, width, height] = rt.find_by_role("button", name).unwrap().rect;
        let (x, y) = (left + width / 2., top + height / 2.);
        rt.touch(1, TouchPhase::Started, x, y, time);
        rt.update(|s, _| s.now += TimeDelta::seconds(1));
        rt.frame(0.05);
        rt.touch(1, TouchPhase::Ended, x, y, time + 0.1);
        rt.frame(0.05);
    };
    tap(&mut rt, "Pump", 0.);
    assert_eq!(rt.state.page, Page::Pump);
    tap(&mut rt, "Start pumping, both sides", 1.);
    let events = rt.state.events();
    assert_eq!(events.len(), 1);
    assert!(events[0].running());
    rt.update(|s, _| s.now += TimeDelta::minutes(5));
    rt.frame(0.05);
    tap(&mut rt, "Done", 2.);
    assert_eq!(rt.state.page, Page::Pump);
    rt.find_by_role("group", "How much did you pump?").unwrap();
    assert!(rt.find_by_role("dialog", "Amount pumped").is_err());
    tap(&mut rt, "Skip", 3.);
    assert_eq!(rt.state.page, Page::Pump);
    assert_eq!(rt.state.toast.as_ref().unwrap().text, "Pump finished · 5m");
    assert!(!rt.state.events()[0].running());
}

#[test]
fn entering_an_exact_pump_amount_keeps_the_field_and_both_actions_above_the_keyboard() {
    for (width, height, keyboard) in [(402., 874., 308.), (390., 844., 336.), (360., 720., 280.)] {
        let mut rt = screen(width, height, |s| {
            scenes::today(s);
            s.journal.recent.values_mut().for_each(Vec::clear);
            s.tab(Page::Pump);
            s.quick(Kind::Pump);
            let id = s.events()[0].id;
            s.now += TimeDelta::minutes(10);
            s.stop(id);
        });
        rt.set_safe_area([62., 0., 34., 0.]);
        rt.frame(0.02);
        rt.click_by_role("button", "Pick amount");
        rt.frame(0.1);
        let (x, y) = rt.find("amount").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        rt.set_keyboard_inset(keyboard);
        for _ in 0..30 {
            rt.frame(1. / 60.);
        }
        for (role, name) in [
            ("textbox", "Exact amount (ml)"),
            ("button", "Skip"),
            ("button", "Save"),
        ] {
            let [_, top, _, h] = rt.find_by_role(role, name).unwrap().rect;
            assert!(
                top >= 62. && top + h <= height - keyboard - 8.,
                "{name} at {top}..{} on {width} above {}",
                top + h,
                height - keyboard
            );
        }
    }
}

#[test]
fn a_touch_timer_can_be_finished_with_an_assistive_action() {
    let mut rt = screen(390., 844., scenes::today);
    let (x, y) = rt.find("log-sleep").unwrap();
    rt.touch(1, TouchPhase::Started, x, y, 0.);
    rt.touch(1, TouchPhase::Ended, x, y, 0.1);
    rt.frame(0.1);
    let timer = rt.state.events().into_iter().find(|e| e.running()).unwrap();
    assert_eq!(timer.kind(), Kind::Sleep);
    rt.update(|s, _| s.now += TimeDelta::minutes(9));
    rt.frame(0.02);
    assert!(
        rt.accessibility_action_by_role("button", "Done", Action::Click, None)
            .unwrap()
    );
    rt.frame(0.02);
    assert_eq!(
        rt.state.event(timer.id).unwrap().ended_at,
        Some(rt.state.now)
    );
}

#[test]
fn week_arrows_step_across_midnight_once_and_open_the_selected_event() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.page = Page::History;
        s.history = crate::app::History::Week;
        let today = crate::model::midnight(s.today());
        let range = s.range.as_mut().unwrap();
        range.events.truncate(2);
        range.events[0].started_at = today - TimeDelta::hours(1);
        range.events[0].ended_at = Some(today + TimeDelta::hours(1));
        range.events[0].details = crate::model::Details::inferred(Kind::Sleep, &[]);
        range.events[1].started_at = today + TimeDelta::hours(3);
        range.events[1].ended_at = Some(today + TimeDelta::hours(3));
        s.journal.recent.clear();
    });
    let events = rt.state.period_events();
    assert_eq!(events.len(), 2);
    rt.focus_by_role("button", "Previous event");
    rt.key(Key::Enter.into());
    rt.frame(0.02);
    assert_eq!(rt.state.mark, Some(events[1].id));
    assert!(
        rt.accessibility_action_by_role("button", "Next event", Action::Click, None)
            .unwrap()
    );
    rt.frame(0.02);
    assert_eq!(rt.state.mark, Some(events[0].id));
    assert_eq!(rt.state.selected_day, Some(rt.state.today()));
    rt.click("edit-selected");
    assert_eq!(rt.state.page, Page::Entry);
    assert_eq!(rt.state.entry.original.as_ref(), Some(&events[0]));
}

#[test]
fn the_week_picture_selects_a_mark_and_opens_the_same_entry_as_the_list() {
    let mut rt = screen(449., 910., |s| {
        scenes::today(s);
        s.page = Page::History;
        s.history = crate::app::History::Week;
        s.journal.recent.clear();
        let noon = crate::model::midnight(s.today()) + TimeDelta::hours(12);
        let events = &mut s.range.as_mut().unwrap().events;
        events.truncate(1);
        events[0].started_at = noon;
        events[0].ended_at = Some(noon);
        events[0].details = crate::model::Details::inferred(Kind::Diaper, &[]);
    });
    let expected = rt.state.period_events().remove(0);
    let (x, _) = rt.find(&format!("day-{}", rt.state.today())).unwrap();
    let [_, top, _, height] = rt
        .find_by_role("group", "Week by time of day")
        .unwrap()
        .rect;
    let [_, _, _, header] = rt
        .find_by_role("button", "Friday, November 13, today. 1 diaper.")
        .unwrap()
        .rect;
    let noon = top + header + (height - header) * 0.5;
    rt.touch(1, TouchPhase::Started, x, noon, 0.);
    rt.touch(1, TouchPhase::Ended, x, noon, 0.1);
    rt.frame(0.1);
    assert_eq!(rt.state.mark, Some(expected.id));
    rt.click("edit-selected");
    rt.frame(0.3);
    rt.find_by_role("dialog", "Edit entry").unwrap();
    assert_eq!(rt.state.entry.original.as_ref(), Some(&expected));
}

#[test]
fn first_baby_setup_only_reveals_optional_fields_on_request() {
    let mut rt = screen(390., 844., |s| {
        s.page = Page::Family;
        s.baby_form(None);
        s.fields.set("name", "Ari");
    });
    rt.set_system_reduced_motion(true);
    assert!(rt.find_by_role("textbox", "Pounds").is_err());
    assert!(rt.find_by_role("button", "Gender (optional)").is_err());
    rt.click_by_role("button", "Birthday");
    respond_to_picker(&mut rt, None);
    assert!(rt.state.fields.get("date").is_empty());
    rt.click_by_role("button", "Birthday");
    let yesterday = rt.state.today().pred_opt().unwrap().to_string();
    respond_to_picker(&mut rt, Some(&yesterday));
    assert_eq!(
        rt.state.fields.get("date"),
        rt.state.today().pred_opt().unwrap().to_string()
    );
    assert_eq!(rt.state.fields.get("name"), "Ari");
    rt.click_by_role("button", "Add more");
    rt.frame(0.02);
    rt.find_by_role("textbox", "Pounds").unwrap();
    rt.find_by_role("textbox", "Invite your partner (optional)")
        .unwrap();
    rt.click_by_role("button", "Gender (optional)");
    rt.frame(0.02);
    rt.find_by_role("button", "Girl").unwrap();
    assert!(rt.back_gesture(BackGestureEvent::Committed));
    rt.frame(0.02);
    assert_eq!(rt.state.page, Page::Setup);
    assert!(rt.find_by_role("button", "Girl").is_err());
    rt.click_by_role("button", "Gender (optional)");
    rt.click_by_role("button", "Girl");
    rt.click_by_role("button", "Add more");
    rt.frame(0.02);
    assert!(rt.find_by_role("textbox", "Pounds").is_err());
    assert_eq!(rt.state.fields.get("gender"), "female");
}

#[test]
fn the_week_calendar_dismisses_without_changes_or_switches_to_a_tapped_week() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.page = Page::History;
        s.history = crate::app::History::Week;
    });
    let original = rt.state.week;
    rt.click("pick-week");
    rt.frame(0.1);
    rt.find_by_role("dialog", "Choose a week").unwrap();
    rt.click_by_role("button", "Previous month");
    rt.frame(0.1);
    rt.pointer_down(12., 10.);
    rt.pointer_up(12., 10.);
    rt.frame(0.1);
    assert_eq!(rt.state.page, Page::History);
    assert_eq!(rt.state.week, original);
    rt.click("pick-week");
    rt.frame(0.1);
    let [x, y, w, h] = rt
        .find_by_role("button", "Tuesday, November 3, 2026")
        .unwrap()
        .rect;
    rt.touch(1, TouchPhase::Started, x + w / 2., y + h / 2., 1.);
    rt.touch(1, TouchPhase::Ended, x + w / 2., y + h / 2., 1.1);
    rt.frame(0.1);
    assert_eq!(rt.state.page, Page::History);
    assert_eq!(rt.state.week, original - TimeDelta::days(7));
}

fn respond_to_picker(rt: &mut Runtime<State>, value: Option<&str>) {
    let (id, _) = rt.state.picker.expect("A native picker was requested");
    rt.update(|s, _| s.picked(id, value.map(str::to_owned)));
    rt.frame(0.02);
}

#[test]
fn picking_a_measurement_day_preserves_the_draft_and_ignores_late_results() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        s.page = Page::Growth;
        s.measure(None);
        s.fields.set("weight", "4.82");
    });
    let initial = rt.state.today();
    let tomorrow = initial.succ_opt().unwrap().to_string();
    for value in [None, Some(tomorrow.as_str()), Some("2026-02-29")] {
        rt.click_by_role("button", "Date measured");
        respond_to_picker(&mut rt, value);
        assert_eq!(rt.state.fields.get("date"), initial.to_string());
    }
    rt.click_by_role("button", "Date measured");
    respond_to_picker(&mut rt, Some("2024-02-29"));
    rt.find_by_role("dialog", "Add measurement").unwrap();
    assert_eq!(rt.state.fields.get("weight"), "4.82");
    assert_eq!(rt.state.fields.get("date"), "2024-02-29");
    rt.click_by_role("button", "Date measured");
    let (id, _) = rt.state.picker.unwrap();
    rt.update(|s, _| {
        s.back();
        s.measure(None);
        s.picked(id, Some("2024-02-29".into()));
    });
    assert_eq!(rt.state.fields.get("date"), initial.to_string());
}

#[test]
fn native_entry_pickers_preserve_relative_time_on_cancel_and_edit_each_endpoint() {
    use crate::forms::When;
    let mut rt = screen(390., 1024., |s| {
        scenes::today(s);
        s.new_entry(Kind::Sleep, false);
        s.fields.set("notes", "Morning nap");
    });
    rt.set_system_reduced_motion(true);
    rt.click_by_role("button", "Pick started");
    rt.click_by_role("button", "Start time");
    respond_to_picker(&mut rt, None);
    assert_eq!(rt.state.entry.start, When::Ago(15));
    let day = rt.state.today().pred_opt().unwrap().to_string();
    rt.click_by_role("button", "Start date");
    respond_to_picker(&mut rt, Some(&day));
    rt.click_by_role("button", "Start time");
    respond_to_picker(&mut rt, Some("09:04"));
    assert_eq!(rt.state.entry.start, When::Exact);
    assert_eq!(rt.state.entry.end, When::Ago(0));
    rt.click_by_role("button", "Pick ended");
    rt.click_by_role("button", "End time");
    respond_to_picker(&mut rt, Some("10:15"));
    rt.click_by_role("button", "End date");
    respond_to_picker(&mut rt, Some(&day));
    assert_eq!(rt.state.fields.get("startDate"), day);
    assert_eq!(rt.state.fields.get("startTime"), "09:04");
    assert_eq!(rt.state.fields.get("endDate"), day);
    assert_eq!(rt.state.fields.get("endTime"), "10:15");
    assert_eq!(rt.state.fields.get("notes"), "Morning nap");
    rt.click_by_role("button", "Add");
    assert_eq!(rt.state.page, Page::Home);
    let nap = rt
        .state
        .events()
        .into_iter()
        .find(|e| e.details.notes() == Some("Morning nap"))
        .unwrap();
    assert_eq!(
        nap.ended_at.unwrap() - nap.started_at,
        TimeDelta::minutes(71)
    );
}

#[test]
fn averages_explain_sparse_history_and_keep_prior_values_distinct() {
    fn report(state: &mut State) {
        scenes::today(state);
        state.page = Page::History;
        state.history = crate::app::History::Averages;
    }
    let mut rt = screen(390., 844., |s| {
        report(s);
        let cutoff = crate::model::midnight(s.today()) - TimeDelta::days(7);
        s.range
            .as_mut()
            .unwrap()
            .events
            .retain(|e| e.started_at < cutoff);
    });
    let visible = |rt: &Runtime<State>, text: &str| {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref().is_some_and(|value| value.contains(text)))
    };
    assert!(visible(&rt, "3 a day when last logged"));
    rt.update(|_, tx| tx.scroll_to_bottom_instant("scroll-History-Averages-None"));
    rt.frame(0.5);
    rt.click_by_role("button", "Previous period");
    rt.frame(0.);
    assert!(!visible(&rt, "3 a day when last logged"));
    let rt = screen(320., 568., |s| {
        report(s);
        let cutoff = crate::model::midnight(s.today() - chrono::Days::new(2));
        s.range
            .as_mut()
            .unwrap()
            .events
            .retain(|e| e.started_at >= cutoff);
    });
    assert!(visible(&rt, "2 of 3 full days"));
    let rt = screen(320., 568., |s| {
        report(s);
        s.range.as_mut().unwrap().events.clear();
    });
    rt.find_by_role("heading", "Nothing logged yet").unwrap();
}

#[test]
fn keyboard_and_semantic_navigation_use_the_same_editor_and_journal() {
    let mut rt = screen(390., 844., scenes::today);
    rt.focus_by_role("button", "Diaper");
    rt.key(Key::Enter.into());
    rt.frame(0.02);
    assert_eq!(rt.state.journal.outbox.len(), 1);
    let event = rt.state.events().remove(0);
    assert_eq!(event.kind(), Kind::Diaper);
    rt.click_by_role("button", "History");
    assert_eq!(rt.state.page, Page::History);
    rt.click(&format!("edit-{}", event.id));
    assert_eq!(rt.state.page, Page::Entry);
    assert_eq!(rt.state.entry.original.as_ref(), Some(&event));
    rt.click_by_role("button", "Close");
    rt.click_by_role("button", "Growth");
    assert_eq!(rt.state.page, Page::Growth);
    rt.click_by_role("button", "Length");
    assert_eq!(rt.state.metric, crate::reports::Metric::Length);
}

#[test]
fn edit_entry_rises_from_the_bottom_unless_motion_is_reduced() {
    for reduced in [false, true] {
        let mut rt = screen(390., 844., scenes::today);
        rt.set_system_reduced_motion(reduced);
        rt.frame(0.02);
        let [left, top, w, h] = rt
            .find_by_role("button", "Edit Diaper at 12:27 PM, Wet")
            .unwrap()
            .rect;
        rt.pointer_down(left + w / 2., top + h / 2.);
        rt.pointer_up(left + w / 2., top + h / 2.);
        let mut positions = [0.; 20];
        for top in &mut positions {
            rt.frame(1. / 60.);
            let sheet = rt
                .elements()
                .into_iter()
                .find(|e| e.role == "dialog" && e.label.as_deref() == Some("Edit entry"))
                .unwrap();
            *top = sheet.rect[1];
            assert!((sheet.target[1] + sheet.target[3] - 844.).abs() < 1.);
            if reduced {
                assert_eq!(sheet.rect, sheet.target);
            }
        }
        if !reduced {
            assert!(positions.windows(2).all(|p| p[0] >= p[1]), "{positions:?}");
            assert!(
                positions.windows(2).filter(|p| p[0] > p[1]).count() > 1,
                "Expected intermediate frames as the sheet opened: {positions:?}"
            );
        }
        let [_, y, _, height] = rt.find_by_role("dialog", "Edit entry").unwrap().rect;
        assert!((y + height - 844.).abs() < 1.);
    }
}

#[test]
fn child_removal_keeps_the_confirmation_sheet_in_place_while_typing() {
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        let baby = s.journal.selected.unwrap();
        s.open(Page::Settings);
        s.open(Page::Confirm(crate::app::Confirm::Archive(baby)));
    });
    rt.frame(0.5);
    let [x, y, w, h] = rt.find_by_role("button", "Continue").unwrap().rect;
    rt.pointer_down(x + w / 2., y + h / 2.);
    rt.pointer_up(x + w / 2., y + h / 2.);
    for _ in 0..4 {
        rt.frame(1. / 60.);
        let sheet = rt.find_by_role("alertdialog", "Remove child?").unwrap();
        assert_eq!(sheet.rect, sheet.target);
        rt.find_by_role("textbox", "Enter Olive to remove").unwrap();
    }
    rt.click_by_role("button", "Cancel");
    assert_eq!(rt.state.page, Page::Settings);
}

#[test]
fn a_long_timeline_note_is_shortened_visually_but_remains_readable_and_editable() {
    const NOTE: &str =
        "Snuggled up after a walk in the park and fell asleep listening to the birds outside.";
    let mut rt = screen(390., 844., |s| {
        scenes::today(s);
        let event = s
            .journal
            .recent
            .values_mut()
            .flatten()
            .find(|e| e.kind() == Kind::Diaper)
            .unwrap();
        event.details.set_notes(NOTE);
    });
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(NOTE) && e.text_cut && e.visible[3] > 0.)
    );
    let name = format!("Edit Diaper at 12:27 PM, Wet, {NOTE}");
    rt.click_by_role("button", &name);
    assert_eq!(rt.state.fields.read("notes").text, NOTE);
}

#[test]
fn edit_entry_is_a_bottom_sheet_with_an_inert_log_and_a_pinned_footer() {
    let mut rt = screen(390., 844., scenes::today);
    rt.set_system_reduced_motion(true);
    let (_, original) = rt.find("log-feed").unwrap();
    rt.click_by_role("button", "Edit Diaper at 12:27 PM, Wet");
    rt.frame(0.3);
    let [x, y, w, h] = rt.find_by_role("dialog", "Edit entry").unwrap().rect;
    assert!(y > 100. && x == 0. && w == 390. && (y + h - 844.).abs() < 1.);
    assert_eq!(rt.find("log-feed").unwrap().1, original);
    assert!(rt.find_by_role("button", "Feed").is_err());
    let [right, top, width, height] = rt.find_by_role("button", "Save").unwrap().rect;
    let [left, delete_top, delete_width, _] = rt.find_by_role("button", "Delete").unwrap().rect;
    assert_eq!(top, delete_top);
    assert_eq!(width, delete_width);
    assert_eq!(right - left - width, 12.);
    assert!(top >= y && top + height <= 844.);
    rt.set_keyboard_inset(336.);
    rt.frame(0.3);
    let [_, top, _, height] = rt.find_by_role("button", "Save").unwrap().rect;
    assert!(top + height <= 844. - 336.);
    assert_eq!(rt.find("log-feed").unwrap().1, original);
    rt.set_keyboard_inset(0.);
    rt.frame(0.3);
    rt.pointer_down(150., 12.);
    rt.pointer_up(150., 12.);
    rt.frame(0.3);
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(rt.find("log-feed").unwrap().1, original);
    assert!(rt.state.journal.outbox.is_empty());
}

#[test]
fn resolving_a_timer_conflict_previews_the_linked_entry_and_allows_cancel() {
    let mut rt = screen(320., 568., |s| {
        scenes::today(s);
        s.quick(Kind::Sleep);
        let create = s.journal.outbox[0].clone();
        let mut sleep = create.change.event().clone();
        sleep.version = Some(1);
        s.journal.acknowledge(create.id, Some(sleep.clone()));
        s.now += TimeDelta::minutes(5);
        s.stop(sleep.id);
        let stop = s.journal.outbox[0].id;
        s.quick(Kind::Sleep);
        s.edit(s.journal.outbox[1].change.event().id);
        s.fields.set("notes", "In the car");
        s.save_entry();
        s.toast = None;
        s.journal.reject(stop, "SYNC_CONFLICT");
    });
    rt.set_system_reduced_motion(true);
    rt.click_by_role("button", "Discard…");
    rt.frame(0.1);
    assert!(rt.elements().iter().any(|e| {
        e.text.as_deref().is_some_and(|t| {
            t.contains("2 linked sleep entries for Olive")
                && t.contains("In the car · May be the only copy")
                && t.matches("only copy").count() == 1
        }) && !e.text_cut
    }));
    rt.click_by_role("button", "Cancel");
    rt.frame(0.1);
    assert_eq!(rt.state.journal.outbox.len(), 3);
    rt.click_by_role("button", "Discard…");
    rt.frame(0.1);
    rt.click_by_role("button", "Discard local changes");
    rt.frame(0.1);
    assert!(rt.state.journal.outbox.is_empty());
    assert_eq!(rt.state.events().iter().filter(|e| e.running()).count(), 1);
}

#[test]
fn discarding_a_rejected_start_shows_the_only_copy_first() {
    let mut rt = screen(320., 568., |s| {
        scenes::today(s);
        s.quick(Kind::Sleep);
        s.edit(s.journal.outbox[0].change.event().id);
        s.fields.set("notes", "In the crib");
        s.save_entry();
        s.toast = None;
        s.journal.reject(
            s.journal.outbox[0].id,
            "SYNC_REMOVED Child has been removed",
        );
    });
    rt.set_system_reduced_motion(true);
    rt.click_by_role("button", "Discard…");
    rt.frame(0.1);
    let detail = rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref().is_some_and(|t| t.contains("In the crib")))
        .unwrap();
    let text = detail.text.as_deref().unwrap();
    assert!(!detail.text_cut && text.contains("only copy"));
    assert!(!text.contains("server copy will be kept"));
}

#[test]
fn discarding_linked_starts_marks_every_entry_the_server_may_not_have() {
    let mut rt = screen(320., 568., |s| {
        scenes::today(s);
        s.quick(Kind::Sleep);
        let first = s.journal.outbox[0].clone();
        s.now += TimeDelta::minutes(5);
        s.stop(first.change.event().id);
        s.quick(Kind::Sleep);
        s.toast = None;
        s.journal
            .reject(first.id, "SYNC_REMOVED Child has been removed");
    });
    rt.set_system_reduced_motion(true);
    rt.click_by_role("button", "Discard…");
    rt.frame(0.1);
    let elements = rt.elements();
    let text = elements
        .iter()
        .filter_map(|e| e.text.as_deref())
        .find(|t| t.contains("2 linked sleep entries"))
        .unwrap();
    assert_eq!(text.matches("May be the only copy").count(), 2);
    assert!(!text.contains("server copy will be kept"));
}

#[test]
fn sync_status_fits_between_the_edit_title_and_close_button() {
    fn check(rt: &mut Runtime<State>, status: &str) {
        rt.frame(0.1);
        let title = rt.find_by_role("heading", "Edit entry").unwrap().rect;
        let close = rt.find_by_role("button", "Close").unwrap().rect;
        let label = rt
            .elements()
            .into_iter()
            .find(|e| e.role == "status" && e.text.as_deref() == Some(status))
            .unwrap();
        let [x, y, w, h] = label.rect;
        assert!(!label.text_cut && x >= title[0] + title[2] && x + w <= close[0]);
        assert!(y >= close[1] && y + h <= close[1] + close[3]);
    }

    let mut rt = screen(320., 568., scenes::today);
    rt.set_system_reduced_motion(true);
    rt.update(|s, _| s.edit(s.events()[0].id));
    check(&mut rt, "Synced");
    rt.update(|s, _| {
        s.back();
        s.quick(Kind::Sleep);
        s.edit(s.journal.outbox[0].change.event().id);
    });
    check(&mut rt, "Pending sync");
    let id = rt.state.journal.outbox[0].id;
    rt.update(|s, _| s.journal.reject(id, "Try again"));
    check(&mut rt, "Not saved");
    rt.update(|s, _| s.journal.reject(id, "SYNC_CONFLICT"));
    check(&mut rt, "Sync conflict");
}

#[test]
fn an_outdated_server_is_explained_beside_retry_on_a_small_phone() {
    let mut rt = screen(320., 568., |s| {
        scenes::today(s);
        s.owner = Some(Owner {
            server: Server {
                web: s.web.clone(),
                api: s.web.clone(),
            },
            user: s.journal.profile.as_ref().unwrap().me.id,
        });
        s.server_outdated = true;
    });
    let retry = rt.find_by_role("button", "Retry").unwrap().rect;
    let status = rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some("Server needs an update · Logs will sync after."))
        .unwrap();
    assert!(!status.text_cut && status.rect[0] + status.rect[2] <= retry[0]);
    rt.update(|s, _| s.server_outdated = false);
    rt.frame(0.1);
    assert!(rt.find_by_role("button", "Retry").is_err());
}

#[test]
fn the_keyboard_keeps_the_whole_notes_box_and_save_action_visible() {
    for kind in [Kind::Feed, Kind::Sleep, Kind::Diaper] {
        let mut rt = screen(402., 874., scenes::nap);
        rt.set_safe_area([62., 0., 34., 0.]);
        let id = rt
            .state
            .events()
            .iter()
            .find(|e| e.kind() == kind)
            .unwrap()
            .id;
        rt.update(|s, _| s.edit(id));
        rt.frame(0.02);
        rt.frame(0.4);
        let (x, y) = rt.find("notes").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        assert!(rt.state.fields.read("notes").focused);
        rt.set_keyboard_inset(336.);
        for _ in 0..30 {
            rt.frame(1. / 60.);
        }
        let [_, top, _, height] = rt.find_by_role("textbox", "Notes (optional)").unwrap().rect;
        let [_, save, _, button] = rt.find_by_role("button", "Save").unwrap().rect;
        assert!(
            top >= 62. && top + height <= save - 12.,
            "{kind:?} notes {top}..{} save at {save}",
            top + height
        );
        assert!(save + button <= 874. - 336.);
    }
}

#[test]
fn editing_from_history_preserves_the_scroll_position_and_handles_escape_and_back() {
    let mut rt = screen(390., 720., |s| {
        scenes::today(s);
        s.tab(Page::History);
    });
    rt.set_system_reduced_motion(true);
    rt.update(|_, tx| tx.scroll_to_bottom_instant("scroll-History-List-None"));
    rt.frame(0.2);
    let event = rt.state.events().last().unwrap().clone();
    let key = format!("edit-{}", event.id);
    let pos = rt.find(&key).unwrap();
    assert!(pos.1 > 50. && pos.1 < 720.);
    for escape in [true, false] {
        rt.pointer_down(pos.0, pos.1);
        rt.pointer_up(pos.0, pos.1);
        rt.frame(0.3);
        rt.find_by_role("dialog", "Edit entry").unwrap();
        if escape {
            rt.key(Key::Escape.into());
        } else {
            assert!(rt.back_gesture(BackGestureEvent::Committed));
        }
        rt.frame(0.3);
        assert_eq!(rt.state.page, Page::History);
        assert_eq!(rt.find(&key).unwrap(), pos);
    }
}

#[test]
fn partner_delivery_is_optional_and_separate_from_visible_timers_on_both_phones() {
    use scenes::{PartnerSetup, partner_timers};
    for os in [Os::Android, Os::Ios] {
        let mut rt = screen(390., 844., scenes::today);
        rt.update(|s, _| partner_timers(s, os, PartnerSetup::Ask));
        rt.frame(0.5);
        assert!(!rt.state.uses_server_push());
        rt.click_by_role("button", "Keep off");
        rt.frame(0.5);
        assert_eq!(
            rt.state.journal.prefs.push_choice,
            crate::model::PushChoice::Off
        );
        assert_eq!(rt.state.journal.prefs.timers, Kind::TIMED);
        assert!(rt.state.journal.prefs.timer_status_bar);
        rt.click_by_role("switch", "Background updates");
        rt.frame(0.5);
        assert!(rt.state.uses_server_push());
        rt.click_by_role("switch", "Background updates");
        rt.frame(0.5);
        assert!(!rt.state.uses_server_push());
        rt.update(|s, _| partner_timers(s, os, PartnerSetup::Disabled));
        rt.frame(0.5);
        assert!(rt.find_by_role("switch", "Background updates").is_err());
        rt.find_by_role("switch", "Sleep").unwrap();
    }
}
