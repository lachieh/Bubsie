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
