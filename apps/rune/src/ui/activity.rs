use chrono::TimeDelta;
use rune::{Align, El, Tx, col, row};

use super::{
    amount,
    kit::*,
    summary,
    timeline::log_list,
    timers::{self, Layout},
};
use crate::{
    State,
    app::{History, Page},
    model::{Details, Event, Feed, Kind, Side},
    reports::Summary,
};

pub fn page(s: &State, p: Paint, screen: Page, height: f32) -> El {
    let events = s.events();
    if !s.has_recent() {
        return stack()
            .child(p.help("Loading recent logs…").role("status"))
            .child(
                p.secondary("retry-load", "Refresh")
                    .on_press(State::refresh),
            );
    }
    match screen {
        Page::Pump => super::pump::sessions(s, p, &events),
        Page::Station => station(s, p, &events, height),
        _ => today(s, p, &events, height),
    }
}

fn today(s: &State, p: Paint, events: &[Event], height: f32) -> El {
    let totals = Summary::day(s.today(), events, s.now);
    let mut page = col()
        .w_full()
        .min_h(height.max(0.))
        .items_center()
        .child(summary::daily(
            s,
            p,
            s.today(),
            &totals,
            Some(events),
            false,
        ))
        .child(spacer().min_h(24.).max_h(224.));
    page = timers::home(page, s, p, events);
    let mut buttons = line()
        .w(p.width)
        .items_start()
        .key("quick-log")
        .role("group")
        .label("Quick log");
    for kind in Kind::HOME {
        buttons = buttons.child(quick_action(s, p, kind, events, false));
    }
    page = page
        .child(p.kicker("Log Activity").mt(8.).mb(12.))
        .child(buttons)
        .child(p.kicker("Last 24 Hours").mt(32.).mb(12.));
    let recent: Vec<_> = events
        .iter()
        .filter(|e| {
            e.kind() != Kind::Pump
                && e.started_at <= s.now
                && s.now - e.started_at <= TimeDelta::hours(24)
        })
        .collect();
    if recent.is_empty() {
        page.child(
            col()
                .items_center()
                .py(16.)
                .px(24.)
                .w_full()
                .child(illustration(p, false).mb(12.))
                .child(
                    p.help("Nothing logged in the last day.")
                        .align(Align::Center),
                )
                .child(
                    p.label(
                        "Tap Feed, Sleep or Diaper above and it will show up here.",
                        14.,
                        400.,
                        p.subtle,
                    )
                    .max_w((p.width - 16.).min(320.))
                    .wrap()
                    .align(Align::Center)
                    .mt(4.),
                )
                .child(
                    p.link("log-earlier", "Add something from earlier")
                        .mt(8.)
                        .on_press(|s: &mut State| {
                            s.history = History::List;
                            s.tab(Page::History);
                        }),
                ),
        )
    } else {
        page.child(log_list(s, p, recent))
    }
}

pub(crate) fn running_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Sleep => "Asleep",
        Kind::Pump => "Pumping",
        _ => "Feeding",
    }
}

pub(crate) fn concise(details: &Details) -> String {
    match details {
        Details::Feed {
            feed: Feed::Breast { side },
            ..
        } => side.map_or_else(
            || "Breast".into(),
            |which| format!("Breast · {}", which.label()),
        ),
        Details::Feed {
            feed: Feed::Solid { .. },
            ..
        } => "Solid".into(),
        Details::Feed {
            feed: Feed::Bottle { .. },
            ..
        } => "Bottle".into(),
        Details::Feed {
            feed: Feed::Formula { .. },
            ..
        } => "Formula".into(),
        Details::Diaper {
            wet: true,
            soiled: true,
            ..
        } => "Wet + Soiled".into(),
        Details::Diaper { soiled: true, .. } => "Soiled".into(),
        Details::Diaper { .. } => "Wet".into(),
        Details::Sleep { location, .. } => location
            .as_deref()
            .map_or_else(|| "Sleep".into(), crate::model::capitalize),
        Details::Pump {
            side: Side::Both, ..
        } => "Both sides".into(),
        Details::Pump { side, .. } => side.label().into(),
        Details::Note { .. } => "Add text".into(),
    }
}

fn quick_action(s: &State, p: Paint, kind: Kind, events: &[Event], station: bool) -> El {
    let (bg, ink) = if station {
        (
            p.colors.event(kind, 50),
            if kind == Kind::Note {
                p.weak
            } else {
                p.colors.event(kind, 500)
            },
        )
    } else {
        p.tone(kind)
    };
    let timer = events.iter().find(|e| e.kind() == kind && e.active_timer());
    let suggested = s.suggested(kind, events);
    let variant = concise(&suggested);
    let name = if timer.is_some_and(Event::running) {
        running_name(kind)
    } else {
        kind.label()
    };
    let disabled = timer.is_some() || !s.ready();
    let mut action = p
        .button(format!("log-{}", kind.key()), name)
        .w_full()
        .radius(if station { 24. } else { 16. })
        .description(&variant)
        .min_h(if station { 96. } else { 112. })
        .child(
            col()
                .center()
                .gap(if station { 12. } else { 8. })
                .a11y_hidden()
                .child(glyph_icon(
                    kind.key(),
                    if station { 40. } else { 32. },
                    if disabled { ink.alpha(0.5) } else { ink },
                ))
                .child(label(
                    name,
                    if station { 18. } else { 16. } * p.scale.sqrt(),
                    600.,
                    if disabled { p.weak } else { p.fg },
                )),
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.quick(kind);
            if s.error.is_none() && kind != Kind::Note {
                s.feedback(tx);
            }
        })
        .disabled(disabled);
    action = if disabled {
        action.border(2., p.border).border_dash(4., 2.)
    } else if station {
        action.fill(bg).border(2., p.colors.event(kind, 200))
    } else {
        action
            .fill(bg)
            .border(2., ink.alpha(0.6))
            .shadow(1., 2., rune::Color::srgb(0).alpha(0.08))
    };
    if station {
        action = action.grow(1.);
    }
    let mut block = col()
        .key(kind.key())
        .gap(if station { 8. } else { 6. })
        .w(0.)
        .grow(1.)
        .child(action);
    if kind != Kind::Note {
        let color = if disabled { p.weak } else { p.ink };
        block = block.child(
            p.button(
                format!("options-{}", kind.key()),
                format!("{} options, {variant}", kind.label()),
            )
            .expanded(s.page == Page::Entry && s.entry.quick && s.entry.details.kind() == kind)
            .w_full()
            .gap(4.)
            .px(7.)
            .py(5.)
            .fill(if disabled { p.bg } else { p.panel })
            .border(1., if disabled { p.line } else { p.border })
            .child(
                label(&variant, 12. * p.scale.sqrt(), 500., color)
                    .shrink()
                    .wrap_anywhere()
                    .align(Align::Center)
                    .a11y_hidden(),
            )
            .child(glyph("down", 14., color, Stroke::Bold))
            .on_press(move |s: &mut State| s.new_entry(kind, true))
            .disabled(disabled),
        );
    }
    block
}

fn note(s: &State, p: Paint) -> El {
    let cancel = p
        .button("cancel-note", "Cancel")
        .min_h(48.)
        .border(1., p.border)
        .child(p.label("Cancel", 14., 500., p.ink).a11y_hidden())
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.cancel_station_note();
        });
    let save = p
        .button("save-note", "Save note")
        .min_h(48.)
        .fill(p.primary_fill)
        .child(
            p.label("Save note", 14., 600., p.on_accent)
                .shrink()
                .wrap()
                .a11y_hidden(),
        )
        .disable_if(s.fields.get("station-note").is_empty())
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.save_station_note();
            if !s.station_note {
                s.feedback(tx);
            }
        });
    let actions = if p.width / p.scale < 240. {
        col()
            .gap(8.)
            .w_full()
            .child(cancel.w_full())
            .child(save.w_full())
    } else {
        line()
            .child(cancel.w(0.).grow(1.))
            .child(save.w(0.).grow(2.))
    };
    p.card()
        .padding(if p.width < 200. { 10. } else { 18. })
        .border(2., p.line)
        .radius(24.)
        .child(
            p.field(s, "station-note", "Quick note", "Anything to remember")
                .grow(1.),
        )
        .child(actions)
}

fn tile(s: &State, p: Paint, events: &[Event], kind: Kind) -> El {
    let panel = if let Some(event) = events.iter().find(|e| e.kind() == kind && e.active_timer()) {
        timers::timer(s, p, event, Layout::Tile)
    } else if kind == Kind::Note && s.station_note {
        note(s, p)
    } else if matches!(kind, Kind::Feed | Kind::Pump)
        && let Some(input) = amount::pending(s, p, kind, events, Page::Station)
    {
        input
    } else {
        return quick_action(s, p, kind, events, true);
    };
    panel.w(0.).grow(1.)
}

fn station(s: &State, p: Paint, events: &[Event], height: f32) -> El {
    if s.journal.selected.is_none() {
        return p.help("Waiting for a caregiver to add or restore a child.");
    }
    let actions: Vec<_> = [
        Kind::Feed,
        Kind::Sleep,
        Kind::Diaper,
        Kind::Pump,
        Kind::Note,
    ]
    .into_iter()
    .filter(|k| s.journal.prefs.actions.contains(k))
    .collect();
    if actions.is_empty() {
        return col()
            .min_h(height.max(0.))
            .center()
            .px(24.)
            .child(p.kicker("No actions are showing"))
            .child(
                p.help("Pick the buttons you want on this station device.")
                    .mt(8.)
                    .align(Align::Center),
            )
            .child(
                p.primary("choose-actions", "Choose actions")
                    .mt(24.)
                    .on_press(|s: &mut State| s.open(Page::StationSettings)),
            );
    }
    const GAP: f32 = 12.;
    let columns = if p.width / p.scale < 222. { 1 } else { 2 };
    let rows = actions.len().div_ceil(columns) as f32;
    let row_height = ((height - (rows - 1.) * GAP) / rows).max(148.);
    let mut page = col().w_full().gap(GAP);
    let first = actions.len() % columns;
    let line = |items: &[Kind]| {
        let width = if items.len() == 1 {
            p.width
        } else {
            (p.width - GAP) / 2.
        };
        row()
            .key(format!("station-row-{}", items[0].key()))
            .gap(GAP)
            .w_full()
            .min_h(row_height)
            .items_stretch()
            .children(
                items
                    .iter()
                    .map(|&kind| tile(s, Paint { width, ..p }, events, kind)),
            )
    };
    if first > 0 {
        page = page.child(line(&actions[..first]));
    }
    for pair in actions[first..].chunks(columns) {
        page = page.child(line(pair));
    }
    page
}
