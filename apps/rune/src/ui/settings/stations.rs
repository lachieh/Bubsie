use rune::{El, col};

use super::parts::*;
use crate::{
    State,
    app::{Page, Setting},
    model::Kind,
    ui::kit::*,
};

pub(super) fn nav(p: Paint) -> El {
    setting_row(
        p,
        "monitor",
        Setting::Stations,
        "A shared nursery screen with one-tap logging",
    )
}

pub(super) fn page(p: Paint) -> El {
    let pair = item(
        p,
        "phone",
        "Add a station device",
        "A station is a shared screen for the nursery with one-tap logging. \
         Sign in a spare phone or tablet as one.",
    )
    .on_press(|s: &mut State| {
        s.fields.set("code", "");
        s.open(Page::Approve);
    });
    let station = item(
        p,
        "monitor",
        "Use this device as a station",
        "Turn this screen into the nursery’s shared one-tap logger. It will reopen as a station.",
    )
    .on_press(|s: &mut State| s.station(true));
    group(p, vec![pair, station])
}

fn action(s: &State, p: Paint, kind: Kind) -> El {
    let detail = match kind {
        Kind::Feed => "Bottle, breast, formula, solid",
        Kind::Diaper => "Wet, soiled, or both",
        Kind::Sleep => "Naps and stretches",
        Kind::Pump => "Pumping sessions",
        Kind::Note => "Quick text notes",
    };
    let checked = s.journal.prefs.actions.contains(&kind);
    switch(p, kind.key(), kind.label(), Some(detail), checked)
        .on_press(move |s: &mut State| s.toggle_action(kind))
}

pub(super) fn settings(s: &State, p: Paint) -> El {
    let actions = col()
        .w_full()
        .gap(8.)
        .child(
            hint(
                p,
                "Pick which buttons appear on this device. Settings stay on this device only.",
            )
            .mb(4.),
        )
        .children(Kind::ALL.into_iter().map(|kind| action(s, p, kind)));
    stack()
        .gap(20.)
        .child(section(p, "Visible actions", actions))
        .child(section(
            p,
            "Preferences",
            super::preferences::volume(s, p, true),
        ))
        .child(group(
            p,
            vec![nav_row(
                p,
                "settings",
                Page::Settings,
                "All settings",
                "Account, family and preferences",
            )],
        ))
        .child(
            outline(p, "exit-station", "Exit station mode")
                .on_press(|s: &mut State| s.station(false)),
        )
}
