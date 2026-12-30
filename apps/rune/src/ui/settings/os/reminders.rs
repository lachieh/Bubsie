use rune::{El, col, row};

use super::{super::parts::*, timers::blocked_card};
use crate::{
    State,
    app::Setting,
    model::{Baby, Event, Id, Kind, Reminder, clock, duration, local_day},
    ui::kit::*,
};

pub(super) fn nav(s: &State, p: Paint, baby: &Baby) -> El {
    let count = Reminder::KINDS
        .into_iter()
        .filter(|&k| s.reminder(baby.id, k).enabled)
        .count();
    let value = match count {
        0 => format!("Off for {}", baby.name),
        _ if s.reminders_allowed == Some(false) => "Notifications are off".to_owned(),
        _ => format!("{count} on for {}", baby.name),
    };
    setting_row(p, "bell", Setting::Reminders, &value)
}

pub(in crate::ui::settings) fn page(s: &State, p: Paint) -> El {
    let Some(baby) = s.baby() else {
        return p.help("Select a child to set reminders.");
    };
    let events = s.events();
    let intro = format!(
        "Get one reminder on this phone after each log for {}. Other caregivers’ changes apply when this phone syncs.",
        baby.name
    );
    let mut page = stack().child(p.help(intro).key("about"));
    if s.reminders_allowed == Some(false) {
        page = page.child(
            blocked_card(
                p,
                "Notifications are off",
                "Allow notifications for Bubsie to receive reminders on this phone.",
                "Open notification settings",
            )
            .key("permission"),
        );
    }
    if s.journal.prefs.night_mode {
        page = page.child(p.help("Reminders are silent in night mode.").key("silent"));
    }
    page.child(
        col().key("rules").w_full().gap(8.).children(
            Reminder::KINDS
                .into_iter()
                .map(|kind| reminder_row(s, p, baby.id, kind, &events)),
        ),
    )
}

fn reminder_row(s: &State, p: Paint, baby: Id, kind: Kind, events: &[Event]) -> El {
    let (title, origin) = match kind {
        Kind::Feed => ("Feeding", "From the start of a feed"),
        Kind::Pump => ("Pumping", "From the start of a session"),
        Kind::Diaper => ("Diaper", "From the last change"),
        Kind::Sleep => ("Sleep", "From wake-up"),
        Kind::Note => unreachable!(),
    };
    let rule = s.reminder(baby, kind);
    let toggle =
        switch(p, kind.key(), title, Some(origin), rule.enabled).on_press(move |s: &mut State| {
            s.set_reminder(
                baby,
                kind,
                Reminder {
                    enabled: !rule.enabled,
                    ..rule
                },
            );
        });
    let card = col()
        .key(format!("rule-{}", kind.key()))
        .w_full()
        .radius(12.)
        .fill(p.colors.get("neutral-50"))
        .child(toggle);
    if !rule.enabled {
        return card;
    }
    let status = match rule.due(kind, events, s.now) {
        Some(at) if at <= s.now => "Waiting for a new log".to_owned(),
        Some(_) if s.reminders_allowed == Some(false) => "Notifications off".to_owned(),
        Some(at) if local_day(at) == s.today() => format!("Next at {}", clock(at)),
        Some(at) => format!("Tomorrow at {}", clock(at)),
        None if events.iter().any(|e| e.kind() == kind && e.active_timer()) => {
            "Timer in progress".to_owned()
        }
        None => "Waiting for a log".to_owned(),
    };
    let step = |increase: bool| {
        let (action, icon, minutes) = if increase {
            (
                "Increase",
                "plus",
                (rule.minutes + Reminder::STEP).min(Reminder::MAX),
            )
        } else {
            (
                "Decrease",
                "minus",
                rule.minutes
                    .saturating_sub(Reminder::STEP)
                    .max(Reminder::STEP),
            )
        };
        let name = format!("{action} {} interval", title.to_lowercase());
        p.button(format!("{}-{icon}", kind.key()), name)
            .description("15 minutes")
            .size(44., 44.)
            .child(glyph_icon(icon, 18., p.accent))
            .disable_if(rule.minutes == minutes)
            .on_press(move |s: &mut State| s.set_reminder(baby, kind, Reminder { minutes, ..rule }))
    };
    let buttons = row()
        .center_y()
        .border(1., p.line)
        .radius(12.)
        .child(step(false))
        .child(col().items_center().min_w(44.).child(p.label(
            duration(rule.interval()),
            14.,
            600.,
            p.fg,
        )))
        .child(step(true));
    card.child(
        spread()
            .px(16.)
            .pb(12.)
            .flex_wrap()
            .child(p.help(status))
            .child(buttons),
    )
}
