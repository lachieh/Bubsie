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
        "Expand a timer notification to pin or unpin just that timer."
    } else {
        "Android can show a timer icon. Elapsed time in the bar needs Live Updates, which are off or unavailable."
    };
    let blocked = timers::blocked(s);
    let mut page = stack()
        .gap(20.)
        .child(p.help("Timers appear silently and stay visible until they stop."));
    if !prefs.station {
        page = page.child(timers::partner(s, p));
    }
    if blocked && !s.needs_push_choice() {
        page = page.child(timers::blocked_card(
            p,
            "Android is blocking these notifications",
            "Allow notifications for Bubsie, including Care timers, to use them.",
            "Turn on notifications",
        ));
    }
    let mut status = rune::col().w_full().gap(8.).child(
        switch(
            p,
            "timer-status-bar",
            "Show in status bar",
            Some(bar_help),
            bar,
        )
        .on_press(move |s: &mut State| s.preferences(|p| p.timer_status_bar = !bar)),
    );
    if !prefs.station
        && let Some(profile) = &s.journal.profile
    {
        for baby in &profile.my_babies {
            let id = baby.id;
            let enabled = prefs.pin_partner_timers.get(&id) == Some(&true);
            let available = s.can_pin_partner_timers();
            if enabled || available {
                status = status.child(
                    switch(
                        p,
                        &format!("pin-partner-{id}"),
                        &format!("Pin partner timers for {}", baby.name),
                        Some(if available {
                            "Automatically show elapsed time when a partner starts a timer."
                        } else {
                            "Paused until the status bar and Android Live Updates are on."
                        }),
                        enabled,
                    )
                    .on_press(move |s: &mut State| s.set_partner_pinning(id, !enabled)),
                );
            }
        }
    }
    page = page
        .child(section(p, "Show running timers", timers::switches(s, p)))
        .child(section(p, "Status bar", status))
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

pub(super) fn ntfy(s: &State, p: Paint) -> El {
    let prefs = &s.journal.prefs;
    let disabled = prefs.timers.is_empty();
    let push = s.ntfy_selected();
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

    let help = if push {
        help
    } else {
        format!("{} {help}", timers::DELAY)
    };
    switch(p, "partner-push", "Receive with ntfy", Some(&help), push)
        .disable_if(!push && disabled)
        .on_press(move |s: &mut State| s.choose_push(!push))
}
