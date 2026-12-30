use rune::El;

use super::{super::parts::*, timers};
use crate::{State, app::Setting, ui::kit::*};

pub(super) fn rows(s: &State, p: Paint) -> Vec<El> {
    let value = if timers::blocked(s) {
        "Blocked in Android settings".into()
    } else {
        timers::summary(s)
    };
    let mut rows = vec![setting_row(p, "bell", Setting::TimerNotifications, &value)];
    if crate::ui::android_voice(s) {
        let detail = if s.voice_off {
            "Voice, Gemini Nano and connected apps are off."
        } else {
            "Ask questions and log care by voice or text."
        };
        rows.push(
            switch_row(
                p,
                "voice",
                Some("microphone"),
                "Ask Bubsie",
                Some(detail),
                !s.voice_off,
            )
            .on_press(State::toggle_voice),
        );
        if !s.voice_off {
            rows.push(
                item(p, "device", "Gemini Nano", "On-device model and storage").on_press(
                    |s: &mut State| {
                        if crate::platform::open_nano_settings().is_none() {
                            s.warn("Couldn’t open Gemini Nano settings.");
                        }
                    },
                ),
            );
        }
    }
    rows
}

pub(in crate::ui::settings) fn timer_notifications(s: &State, p: Paint) -> El {
    let details = s.journal.prefs.lock_screen_details;
    let blocked = timers::blocked(s);
    let mut page = stack().gap(20.).child(p.help(
        "Pause, finish or switch sides from a running timer’s notification, without opening Bubsie.",
    ));
    if blocked {
        page = page.child(timers::blocked_card(
            p,
            "Android is blocking these notifications",
            "Allow notifications for Bubsie, including Care timers, to use them.",
            "Turn on notifications",
        ));
    }
    page = page
        .child(section(p, "Show running timers", timers::switches(s, p)))
        .child(section(
            p,
            "Lock screen",
            switch(
                p,
                "lock-screen-details",
                "Show details when locked",
                Some("Baby’s name, side and elapsed time. When off, it only says a timer is running."),
                details,
            )
            .disable_if(blocked)
            .on_press(move |s: &mut State| s.preferences(|p| p.lock_screen_details = !details)),
        ));
    if blocked {
        return page;
    }
    page.child(group(
        p,
        vec![
            item(
                p,
                "device",
                "Android notification settings",
                "Sound, vibration and priority",
            )
            .on_press(State::open_os_settings),
        ],
    ))
}
