//! What each OS adds to Settings.
//!
//! - `rows` go in the hub, under This device. Open an OS page from here.
//! - `sections` go at the end of whichever shared page asks for them.
//! - A page of its own is a `Setting` variant, drawn by the OS's file.
//!
//! The files build everywhere. Reach the OS through `crate::platform` so tests
//! and scenes can set `State::os` and render any of them.
pub(super) mod android;
mod browser;
pub(super) mod ios;
pub(super) mod reminders;
mod timers;

use rune::El;

use crate::{State, app::Page, platform::Os, ui::kit::Paint};

pub(super) fn rows(s: &State, p: Paint) -> Vec<El> {
    let mut rows = match s.os {
        Os::Android => android::rows(s, p),
        Os::Ios => ios::rows(s, p),
        Os::Browser | Os::Desktop => return vec![],
    };
    if let Some(baby) = s.baby() {
        rows.insert(0, reminders::nav(s, p, baby));
    }
    rows
}

pub(super) fn sections(s: &State, p: Paint, page: Page) -> Vec<El> {
    match s.os {
        Os::Browser => browser::sections(p, page),
        Os::Android | Os::Ios | Os::Desktop => vec![],
    }
}
