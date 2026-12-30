//! The Settings hub and the pages below it. Each page's file owns its body and
//! the `nav` row that opens it. `os` adds what only one OS has.
mod about;
mod account;
mod confirm;
mod family;
mod os;
mod parts;
mod preferences;
mod stations;

use rune::{El, col};

use super::kit::*;
use crate::{
    State,
    app::{Page, Setting},
};
use parts::{group, section};

pub fn page(s: &State, p: Paint, screen: Page) -> El {
    let body = match screen {
        Page::Settings => hub(s, p),
        Page::Setting(page) => match page {
            Setting::Account => account::page(s, p),
            Setting::Family => family::page(s, p),
            Setting::Preferences => preferences::page(s, p),
            Setting::Reminders => os::reminders::page(s, p),
            Setting::Stations => stations::page(p),
            Setting::About => about::page(s, p),
            Setting::TimerNotifications => os::android::timer_notifications(s, p),
            Setting::LiveActivities => os::ios::live_activities(s, p),
        },
        Page::Passkeys => account::passkeys(s, p),
        Page::Licenses => about::licenses(p),
        Page::StationSettings => stations::settings(s, p),
        Page::Confirm(action) => return confirm::page(s, p, action),
        _ => unreachable!(),
    };
    body.children(os::sections(s, p, screen))
}

fn hub(s: &State, p: Paint) -> El {
    let Some(profile) = &s.journal.profile else {
        return p.help("Loading profile…");
    };
    let mut device = Vec::new();
    if super::android_voice(s) {
        device.push(preferences::night_mode(s, p));
    }
    device.push(preferences::nav(s, p));
    device.extend(os::rows(s, p));
    device.push(stations::nav(p));
    stack()
        .gap(20.)
        .child(account::nav(profile, p))
        .child(
            col()
                .w_full()
                .gap(8.)
                .child(family::babies(s, p, profile))
                .child(group(p, vec![family::nav(profile, p)])),
        )
        .child(section(p, "This device", group(p, device)))
        .child(group(p, vec![about::nav(s, p)]))
}
