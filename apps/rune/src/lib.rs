#![deny(unsafe_code)]

mod api;
mod app;
pub mod assistant;
#[cfg(test)]
mod assistant_tests;
mod engine;
mod forms;
mod journal;
mod model;
mod platform;
#[cfg(any(target_arch = "wasm32", test))]
mod previous_web;
mod reports;
mod storage;
mod ui;
use app::State;

use rune::{App, AppSpec};

const FONTS: &[&[u8]] = &[
    include_bytes!("../../web/public/fonts/PlusJakartaSans.ttf"),
    include_bytes!("../../web/public/fonts/InstrumentSerif-Regular.ttf"),
    include_bytes!("../../web/public/fonts/InstrumentSerif-Italic.ttf"),
];
const FAMILIES: (&str, &str) = ("Plus Jakarta Sans", "ui-monospace");

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    let spec = AppSpec {
        setup: Some(State::setup),
        #[cfg(any(test, feature = "scenes"))]
        scenes: scenes::SCENES,
        poll: Some(State::poll),
        on_key: Some(|s, key, _| key.key == rune::Key::Escape && s.back()),
        min_size: Some((320., 400.)),
        fonts: FONTS,
        families: FAMILIES,
        ..AppSpec::new("Bubsie", (390., 844.), State::default, ui::view)
    };
    App::new(spec)
        // Match the web app’s grayscale antialiasing without outline dilation.
        .font_smoothing(rune::FontSmoothing::Off)
        .on_open_url(|s, url, _| s.open_link(url))
        .on_network_change(|s, status, _| {
            if status.online {
                s.wake_replay();
            }
        })
        .on_focus(|s, focus, _| s.focused(focus))
        .run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);

#[cfg(target_arch = "wasm32")]
mod browser;

#[cfg(all(test, feature = "live-tests", not(target_arch = "wasm32")))]
mod live_tests;

#[cfg(any(test, feature = "scenes"))]
mod scenes;

#[cfg(test)]
mod form_tests;
#[cfg(test)]
mod journal_tests;

#[cfg(test)]
mod report_tests;

#[cfg(test)]
mod runtime_tests;
