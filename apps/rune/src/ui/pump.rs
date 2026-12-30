use chrono::TimeDelta;
use rune::{Align, El, TextStyle, Tx, col, text};

use super::{
    amount,
    kit::*,
    timers::{self, Layout},
};
use crate::{
    State,
    app::Page,
    model::{Details, Event, Feed, Kind, Side, clock, duration, local_day},
};

fn heading(p: Paint, name: &str) -> El {
    p.caps(name, p.subtle, 500., 0.6)
        .role("heading")
        .level(2)
        .label(name)
}

fn session(s: &State, p: Paint, event: &Event) -> El {
    let id = event.id;
    let time = clock(event.started_at);
    let kind = event.kind();
    let title = match event.details {
        Details::Pump {
            side: Side::Both, ..
        } => "Both sides",
        Details::Pump { side, .. } => side.label(),
        Details::Feed {
            feed: Feed::Breast { side: Some(side) },
            ..
        } => match side {
            Side::Both => "Both breasts",
            Side::Right => "Right breast",
            Side::Left => "Left breast",
        },
        _ => "Breast",
    };
    let mut detail = vec![];
    if let Some(ml) = event.details.amount().filter(|ml| *ml > 0) {
        detail.push(s.journal.prefs.volume(ml));
    }
    let span = event.end(s.now) - event.started_at;
    if span >= TimeDelta::seconds(30) {
        detail.push(duration(span));
    }
    let pending = s.journal.pending(id);
    if let Some(change) = pending {
        detail.push(
            if s.journal.blocked(id) {
                "Sync conflict"
            } else if change.error.is_some() {
                "Not saved"
            } else {
                "Saving…"
            }
            .to_string(),
        );
    }
    let mut spoken = format!("Edit {} at {time}, {title}", kind.label());
    let mut label = col()
        .gap(2.)
        .w(0.)
        .grow(1.)
        .child(p.label(title, 14., 500., p.ink).wrap());
    if !detail.is_empty() {
        let description = detail.join(" · ");
        spoken.push_str(&format!(", {description}"));
        label = label.child(p.label(description, 12., 400., p.subtle).wrap());
    }
    let scale = p.scale.min(p.width / 215.);
    let mut item = col().w_full().key(id.to_string()).role("listitem").child(
        p.button(format!("edit-{id}"), spoken)
            .w_full()
            .min_h(55.)
            .py(8.)
            .px(16.)
            .child(
                line()
                    .gap(12.)
                    .a11y_hidden()
                    .child(
                        text(time)
                            .font(TextStyle::new(12. * scale, 400.).features("'tnum' 1"))
                            .w(64. * scale)
                            .color(p.subtle),
                    )
                    .child(glyph_icon(kind.key(), 20., p.colors.event(kind, 500)))
                    .child(label)
                    .child(glyph("next", 14., p.weak, Stroke::Bold)),
            )
            .on_press(move |s: &mut State| s.edit(id)),
    );
    if let Some(op) = pending.filter(|_| s.journal.blocked(id)) {
        let operation = op.id;
        item = item.child(
            p.link(&format!("resolve-{id}"), "Use server copy…")
                .on_press(move |s: &mut State| {
                    s.open(Page::Confirm(crate::app::Confirm::Resolve(operation)))
                }),
        );
    } else if pending.is_some_and(|op| op.error.is_some()) {
        item = item.child(
            p.link("retry", "Retry")
                .on_press(move |s: &mut State| s.retry(Some(id))),
        );
    }
    item.child(p.rule().fill(p.soft))
}

pub(super) fn sessions(s: &State, p: Paint, events: &[Event]) -> El {
    let today = s.today();
    let completed = events
        .iter()
        .filter(|e| local_day(e.started_at) == today && !e.active_timer());
    let pumps: Vec<_> = completed
        .clone()
        .filter(|e| e.kind() == Kind::Pump)
        .collect();
    let breast: Vec<_> = completed
        .filter(|e| {
            matches!(
                e.details,
                Details::Feed {
                    feed: Feed::Breast { .. },
                    ..
                }
            )
        })
        .collect();
    let total = pumps
        .iter()
        .filter_map(|e| e.details.amount())
        .fold(0, i32::saturating_add);
    let mut title = spread()
        .px(16.)
        .pb(8.)
        .flex_wrap()
        .child(heading(p, "Pumped today"));
    if total > 0 {
        title = title.child(p.label(
            format!("{} total", s.journal.prefs.volume(total)),
            14.,
            500.,
            p.colors.event(Kind::Pump, 600),
        ));
    }
    let mut page = col().w_full().child(title);
    if pumps.is_empty() {
        let active = events
            .iter()
            .any(|e| e.kind() == Kind::Pump && e.active_timer());
        let message = if active {
            "Pumping now. The session is listed here once you tap Done."
        } else {
            "No pumping logged today."
        };
        let mut empty = col()
            .w_full()
            .px(24.)
            .py(24.)
            .items_center()
            .child(p.help(message).align(Align::Center));
        if !active {
            let detail = "Choose a side below to start a timer. \
                          Finished sessions are listed here with their amounts.";
            empty = empty.child(
                p.label(detail, 14., 400., p.subtle)
                    .max_w((p.width - 16.).min(320.))
                    .wrap()
                    .align(Align::Center)
                    .mt(4.),
            );
        }
        page = page.child(empty);
    } else {
        page = page.child(
            col()
                .key("pumped")
                .w_full()
                .role("list")
                .children(pumps.into_iter().map(|e| session(s, p, e))),
        );
    }
    if !breast.is_empty() {
        page = page
            .child(heading(p, "Breastfed today").mt(24.).mb(8.).ml(16.))
            .child(
                col()
                    .key("breastfed")
                    .w_full()
                    .role("list")
                    .children(breast.into_iter().map(|e| session(s, p, e))),
            );
    }
    page
}

fn start(s: &State, p: Paint) -> El {
    let (bg, ink) = p.tone(Kind::Pump);
    let mut sides = line().role("group").label("Start pumping");
    for (side, name) in [
        (Side::Left, "left side"),
        (Side::Right, "right side"),
        (Side::Both, "both sides"),
    ] {
        let mut button = p
            .button(
                format!("pump-{}", side.label()),
                format!("Start pumping, {name}"),
            )
            .min_h(72.)
            .w(0.)
            .grow(1.)
            .radius(16.)
            .child(
                label(
                    side.label(),
                    16. * p.scale.sqrt(),
                    600.,
                    if s.ready() { p.fg } else { p.weak },
                )
                .a11y_hidden(),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.side = side;
                s.quick(Kind::Pump);
                if s.error.is_none() {
                    s.feedback(tx);
                }
            });
        button = if s.ready() {
            button.fill(bg).border(2., ink.alpha(0.6)).shadow(
                1.,
                2.,
                rune::Color::srgb(0).alpha(0.08),
            )
        } else {
            button
                .border(2., p.border)
                .border_dash(4., 2.)
                .disabled(true)
        };
        sides = sides.child(button);
    }
    col()
        .w(p.width)
        .items_center()
        .gap(12.)
        .child(p.kicker("Start pumping"))
        .child(sides)
}

pub(super) fn controls(s: &State, p: Paint, clearance: f32) -> El {
    let events = s.events();
    let content = if let Some(event) = events
        .iter()
        .find(|e| e.kind() == Kind::Pump && e.active_timer())
    {
        timers::timer(s, p, event, Layout::Card)
    } else if let Some(input) = amount::pending(s, p, Kind::Pump, &events, Page::Pump) {
        input
    } else {
        start(s, p)
    };
    col()
        .key("pump-controls")
        .w(p.width + 32.)
        .items_center()
        .pb(clearance)
        .gap(16.)
        .fill(p.bg)
        .child(p.rule())
        .child(content.w(p.width))
}
