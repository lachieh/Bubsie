use rune::El;

use super::{super::parts::*, timers};
use crate::{State, app::Setting, ui::kit::*};

pub(super) fn rows(s: &State, p: Paint) -> Vec<El> {
    // iOS 16 has no Live Activities with buttons, so its host never reports.
    let value = match s.timers_allowed {
        None => return vec![],
        Some(false) => "Turned off in iOS Settings".into(),
        Some(true) => timers::summary(s),
    };
    vec![setting_row(p, "clock", Setting::LiveActivities, &value)]
}

pub(in crate::ui::settings) fn live_activities(s: &State, p: Paint) -> El {
    let mut page = stack().gap(20.).child(p.help(
        "Follow timers on the Lock Screen and Dynamic Island. iOS shows a silent alert when a partner starts a timer.",
    ));
    if !s.journal.prefs.station {
        page = page.child(timers::partner(s, p));
    }
    if timers::blocked(s) && !s.needs_push_choice() {
        page = page.child(timers::blocked_card(
            p,
            "Live Activities are off for Bubsie",
            "Turn on Live Activities for Bubsie in iOS Settings to use them.",
            "Open iOS Settings",
        ));
    }
    page.child(section(p, "Show running timers", timers::switches(s, p)))
}
