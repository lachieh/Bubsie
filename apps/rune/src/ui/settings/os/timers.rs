//! The part of the timer pages that iOS and Android share.
use rune::{El, col};

use super::super::parts::*;
use crate::{State, model::Kind, ui::kit::*};

pub(super) fn blocked(s: &State) -> bool {
    s.timers_allowed == Some(false)
}

pub(super) fn summary(s: &State) -> String {
    let shown: Vec<_> = s
        .journal
        .prefs
        .timers
        .iter()
        .map(|kind| kind.label())
        .collect();
    match shown[..] {
        [] => "Off".into(),
        [one] => one.into(),
        [a, b] => format!("{a} and {}", b.to_lowercase()),
        [a, b, c, ..] => format!("{a}, {} and {}", b.to_lowercase(), c.to_lowercase()),
    }
}

pub(super) fn switches(s: &State, p: Paint) -> El {
    col()
        .w_full()
        .gap(8.)
        .children(Kind::TIMED.into_iter().map(|kind| {
            let checked = s.journal.prefs.timers.contains(&kind);
            switch(p, kind.key(), kind.label(), None, checked)
                .disable_if(blocked(s))
                .on_press(move |s: &mut State| s.toggle_timer(kind))
        }))
}

pub(super) fn blocked_card(p: Paint, title: &str, detail: &str, action: &str) -> El {
    card(p)
        .key("blocked-timers")
        .py(16.)
        .gap(12.)
        .child(
            col()
                .w_full()
                .gap(4.)
                .child(
                    p.label(title, 14., 600., p.fg)
                        .role("heading")
                        .level(3)
                        .wrap(),
                )
                .child(p.help(detail)),
        )
        .child(
            form_button(p, "os-settings", action)
                .w_full()
                .on_press(State::open_os_settings),
        )
}

pub(super) const DELAY: &str =
    "You may need to open Bubsie to see when a partner starts or stops a timer.";

pub(super) fn partner(s: &State, p: Paint) -> El {
    if s.needs_push_choice() {
        delivery(s, p).key("partner-choice")
    } else {
        section(p, "Partner timers", delivery(s, p))
    }
}

fn delivery(s: &State, p: Paint) -> El {
    use crate::{api::AppleDelivery, platform::Os};
    if s.os == Os::Ios && !s.apple_push_supported {
        return p.help(
            "Starting a partner’s Live Activity in the background requires iOS 17.2 or later.",
        );
    }
    let Some(delivery) = &s.delivery else {
        if s.owner.is_none() && s.os == Os::Android {
            return super::android::ntfy(s, p);
        }
        return if s.push_status == "failed" {
            p.help(format!("Couldn’t check your server. {DELAY}"))
        } else {
            p.help("Checking your server…")
        };
    };
    let privacy = match s.os {
        Os::Ios => match delivery.apple {
            Some(AppleDelivery::Relay) => {
                "Apple and the Bubsie relay see a token and when timers start or stop. The relay sees your server’s IP. Names and care details stay private."
            }
            Some(AppleDelivery::Direct) => {
                "Your server sends updates through Apple. Apple sees a token and when timers start or stop. Names and care details stay private."
            }
            None => return unavailable(p),
        },
        _ if s.ntfy_selected() || (delivery.fcm.is_none() && delivery.ntfy) => {
            return super::android::ntfy(s, p);
        }
        _ if delivery.fcm.as_ref().is_some_and(|p| p.relay) => {
            "Google and the Bubsie relay see an installation ID and timing. The relay sees your server’s IP. Names and care records stay on your server."
        }
        _ if delivery.fcm.is_some() => {
            "Updates use your server’s Firebase project. Google sees an installation ID and timing. Names and care records stay on your server."
        }
        _ => return unavailable(p),
    };
    let disabled = s.journal.prefs.timers.is_empty();
    let apple = s.os == Os::Ios;
    if s.needs_push_choice() {
        let title = p
            .label("Keep partner timers in sync?", 16., 600., p.fg)
            .wrap()
            .role("heading")
            .level(3);
        let enable = form_button(p, "allow-partner", "Enable background updates")
            .min_h(46.)
            .w_full()
            .disable_if(disabled)
            .on_press(|s: &mut State| s.choose_push(true));
        let decline = outline(p, "decline-partner", "Keep off")
            .on_press(|s: &mut State| s.choose_push(false));
        return card(p)
            .gap(12.)
            .child(title)
            .child(p.help(privacy))
            .child(p.help("With updates off, partner timers may start or stop late on this phone."))
            .child(enable)
            .child(decline);
    }
    let active = s.uses_server_push();
    let message = match (active, s.push_status) {
        (false, _) => DELAY,
        _ if disabled => "Choose a timer type below to receive updates.",
        _ if blocked(s) && apple => "Allow Live Activities in iOS Settings to receive updates.",
        _ if blocked(s) => "Allow notifications in Android to receive updates.",
        (_, "failed") => {
            "Couldn’t connect. Partner timers may be delayed. Try turning updates off and on again."
        }
        (_, "ready") if apple => {
            "A partner’s timer appears as a Live Activity and closes when either of you stops it."
        }
        (_, "ready") => "See when a partner starts or stops a timer, even while Bubsie is closed.",
        _ => "Connecting to the notification service…",
    };
    let row = switch(
        p,
        "partner-updates",
        "Background updates",
        Some(message),
        active,
    )
    .disable_if(!active && disabled)
    .on_press(move |s: &mut State| s.choose_push(!active));
    if s.hosted_push() && active {
        return row;
    }
    col().w_full().gap(8.).child(row).child(hint(p, privacy))
}

fn unavailable(p: Paint) -> El {
    card(p)
        .gap(4.)
        .child(
            p.label("Background updates are off on this server", 14., 500., p.fg)
                .wrap(),
        )
        .child(hint(p, DELAY))
}
