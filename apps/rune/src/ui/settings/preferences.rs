use rune::{El, Tx, col, row};

use super::parts::*;
use crate::{
    State,
    app::Setting,
    model::Theme,
    ui::{android_voice, kit::*},
};

pub(super) fn nav(s: &State, p: Paint) -> El {
    let prefs = &s.journal.prefs;
    let value = format!(
        "{} · {} · {}",
        prefs.unit(),
        if prefs.imperial { "lb / in" } else { "kg / cm" },
        match prefs.theme {
            _ if prefs.night_mode && !android_voice(s) => "Night mode",
            Theme::Auto => "Auto appearance",
            Theme::Light => "Light",
            Theme::Dark => "Dark",
        }
    );
    setting_row(p, "settings", Setting::Preferences, &value)
}

pub(super) fn night_mode(s: &State, p: Paint) -> El {
    let voice = android_voice(s);
    let detail = if voice {
        "Dim the app and mute chimes, alerts and spoken replies."
    } else {
        "Dim the app and silence alerts. Feel a tap when you log on supported devices."
    };
    switch_row(
        p,
        "night-mode-preference",
        voice.then_some("sleep"),
        "Night mode",
        Some(detail),
        s.journal.prefs.night_mode,
    )
    .on_press(State::toggle_night_mode)
}

pub(super) fn volume(s: &State, p: Paint, station: bool) -> El {
    let ounces = s.journal.prefs.ounces;
    let oz = choice(
        p,
        if station { "fl oz" } else { "oz" },
        "Fluid ounces",
        ounces,
    )
    .on_press(|s: &mut State| s.preferences(|p| p.ounces = true));
    let ml = choice(p, "ml", "Millilitres", !ounces)
        .on_press(|s: &mut State| s.preferences(|p| p.ounces = false));
    if station {
        return card(p).child(
            spread().flex_wrap().child(p.body("Volume unit")).child(
                row()
                    .role("group")
                    .label("Volume unit")
                    .radius(8.)
                    .padding(1.)
                    .border(1., p.line)
                    .child(oz.corners([8., 0., 0., 8.]))
                    .child(ml.corners([0., 8., 8., 0.])),
            ),
        );
    }
    preference(p, "Volume unit", None, row().child(oz).child(ml))
}

pub(super) fn page(s: &State, p: Paint) -> El {
    let prefs = &s.journal.prefs;
    let mut theme = row();
    for (value, label) in [
        (Theme::Auto, "Auto"),
        (Theme::Light, "Light"),
        (Theme::Dark, "Dark"),
    ] {
        theme = theme.child(
            choice(p, label, label, prefs.theme == value)
                .on_press(move |s: &mut State| s.preferences(|p| p.theme = value)),
        );
    }
    let mut sounds = row();
    for (value, label) in [(false, "Off"), (true, "On")] {
        sounds = sounds.child(choice(p, label, label, prefs.sound == value).on_press(
            move |s: &mut State, tx: &mut Tx| {
                s.preferences(|p| p.sound = value);
                if value {
                    s.feedback(tx);
                }
            },
        ));
    }
    let mut units = row();
    for (imperial, label, name) in [
        (true, "lb / in", "lb and in"),
        (false, "kg / cm", "kg and cm"),
    ] {
        units = units.child(
            choice(p, label, name, prefs.imperial == imperial)
                .on_press(move |s: &mut State| s.measurement_unit(imperial)),
        );
    }
    let (sound_detail, theme_detail) = if prefs.night_mode {
        (
            "Chimes are muted in night mode.",
            "Used when night mode is off.",
        )
    } else {
        (
            "Play a soft chime when you log.",
            "Auto follows your device and dims the screen from 8 pm to 7 am.",
        )
    };
    col()
        .w_full()
        .gap(8.)
        .children((!android_voice(s)).then(|| night_mode(s, p)))
        .child(volume(s, p, false))
        .child(preference(p, "Height & weight unit", None, units))
        .child(preference(p, "Sounds", Some(sound_detail), sounds))
        .child(preference(p, "Appearance", Some(theme_detail), theme))
}
