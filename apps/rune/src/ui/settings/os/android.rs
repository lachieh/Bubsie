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
        rows.push(
            switch_row(
                p,
                "voice",
                Some("microphone"),
                "Ask Bubsie",
                Some("Voice, Gemini Nano and connected apps."),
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
    let prefs = &s.journal.prefs;
    let bar = prefs.timer_status_bar;
    let details = prefs.lock_screen_details;
    let bar_help = if !bar {
        "Timers appear only in the notification area."
    } else if s.live_updates_allowed {
        "See elapsed time for timers you start. Expand a partner’s timer and tap Pin to follow it here."
    } else {
        "Android can show a timer icon. Elapsed time in the bar needs Live Updates, which are off or unavailable."
    };
    let push = prefs.partner_push;
    let origin = s
        .owner
        .as_ref()
        .map(|o| o.server.api.origin().ascii_serialization())
        .unwrap_or_default();
    let help = match (push, s.push_status) {
        (false, _) => format!(
            "To get updates while Bubsie sleeps, install ntfy and set its default server to {origin}."
        ),
        (true, "ready") => {
            "Registered. Open ntfy once to start delivery. You can hide its service notification in Android settings."
                .into()
        }
        (true, "server") => {
            format!("Set ntfy’s default server to {origin}, then turn this off and on again.")
        }
        (true, "missing") => {
            format!("Install ntfy, enable UnifiedPush and set its default server to {origin}.")
        }
        (true, "failed") => {
            "Couldn’t connect. Check ntfy and your server, then turn this off and on again.".into()
        }
        _ if prefs.timers.is_empty() => "Select a timer type to receive updates.".into(),
        _ => "Connecting to ntfy…".into(),
    };
    let blocked = timers::blocked(s);
    let mut page = stack().gap(20.).child(p.help(
        "Timers are silent and stay visible until they finish. Expand a timer to pause or finish it.",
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
            "Partner timers",
            switch(p, "partner-push", "Receive with ntfy", Some(&help), push)
                .disable_if(!push && (blocked || prefs.timers.is_empty() || prefs.station))
                .on_press(move |s: &mut State| {
                    s.push_status = "";
                    s.preferences(|p| p.partner_push = !push);
                }),
        ))
        .child(section(
            p,
            "Status bar",
            switch(
                p,
                "timer-status-bar",
                "Show in status bar",
                Some(bar_help),
                bar,
            )
            .on_press(move |s: &mut State| s.preferences(|p| p.timer_status_bar = !bar)),
        ))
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
                "Notification channels and Live Updates",
            )
            .on_press(State::open_os_settings),
        ],
    ))
}
