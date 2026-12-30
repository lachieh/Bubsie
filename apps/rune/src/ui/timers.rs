use chrono::TimeDelta;
use rune::{El, Span, TextStyle, Tx, col, text};

use super::{activity::concise, amount, kit::*};
use crate::{
    State,
    app::{Page, TimerAction},
    model::{Details, Event, Feed, Kind, clock, elapsed},
};

fn title(event: &Event) -> String {
    let detail = match &event.details {
        Details::Feed {
            feed: Feed::Breast { side: Some(side) },
            ..
        } => format!("{} breast", side.label()),
        Details::Sleep { location: None, .. } => return "Sleep".into(),
        other => concise(other),
    };
    format!("{} · {detail}", event.kind().label())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Card,
    Compact,
    Tile,
}

pub(super) fn timer(s: &State, p: Paint, event: &Event, layout: Layout) -> El {
    let id = event.id;
    let kind = event.kind();
    let start = clock(event.started_at);
    let title = if event.paused {
        format!("{} · Paused", title(event))
    } else {
        title(event)
    };
    let span = event.end(s.now) - event.started_at;
    let time = elapsed(span);
    let compact = layout == Layout::Compact && p.width / p.scale >= 312.;
    let circle = if compact { 36. } else { 44. };
    let icon = col()
        .size(circle, circle)
        .center()
        .radius(circle / 2.)
        .fill(p.colors.event(kind, 50))
        .border(1., p.colors.event(kind, 200))
        .child(glyph_icon(
            kind.key(),
            if compact { 16. } else { 20. },
            p.colors.event(kind, 500),
        ));
    let paused = event.paused;
    let current = move |s: &State| {
        s.event(id)
            .is_some_and(|row| row.active_timer() && row.paused == paused)
    };
    let action = move |operation| {
        move |s: &mut State, tx: &mut Tx| {
            if current(s) && s.timer_action(id, operation) {
                s.feedback(tx);
            }
        }
    };
    let pause = if event.paused {
        p.secondary("resume", "Resume")
            .disable_if(!s.ready())
            .on_press(action(TimerAction::Resume))
    } else {
        p.secondary("pause", "Pause")
            .disable_if(!s.ready())
            .on_press(action(TimerAction::Pause))
    };
    let tile = layout == Layout::Tile;
    let secondary = if !event.paused
        && matches!(
            event.details,
            Details::Feed {
                feed: Feed::Breast { .. },
                ..
            } | Details::Pump { .. }
        ) {
        let switch = p
            .secondary("switch", "Switch sides")
            .disable_if(!s.ready())
            .on_press(action(TimerAction::Switch));
        if tile || p.compact() {
            col().gap(8.).w_full().child(pause).child(switch)
        } else {
            line()
                .child(pause.w(0.).grow(1.))
                .child(switch.w(0.).grow(1.))
        }
    } else {
        pause
    };
    let done = p
        .primary("done", "Done")
        .description(format!(
            "Finish the {} timer started at {start}",
            kind.key()
        ))
        .on_press(action(TimerAction::Finish));
    let discard = p
        .button("discard", "Discard")
        .description(format!("{} timer started at {start}", kind.label()))
        .on_press(move |s: &mut State| {
            if current(s) {
                s.discard(id);
            }
        });
    let card = p
        .card()
        .key(format!("timer-{id}"))
        .role("group")
        .label(format!("{title} timer"))
        .padding(17.)
        .gap(16.);
    if compact {
        let elapsed = format!("{time} · started {start}");
        let end = elapsed.len();
        return card
            .py(7.)
            .pl(13.)
            .pr(7.)
            .child(
                line()
                    .child(icon)
                    .child(
                        col()
                            .w(0.)
                            .grow(1.)
                            .child(p.label(title, 14., 600., p.fg).truncate())
                            .child(
                                text(elapsed)
                                    .font(TextStyle::new(14. * p.scale, 400.).features("'tnum' 1"))
                                    .color(p.ink)
                                    .spans(vec![Span::new(time.len(), end).color(p.muted)])
                                    .role("timer")
                                    .wrap(),
                            ),
                    )
                    .child(done.min_h(44.).w(74. * p.scale))
                    .child(discard.size(44., 44.).child(glyph(
                        "close",
                        20.,
                        p.muted,
                        Stroke::Bold,
                    ))),
            )
            .child(secondary);
    }
    let font_size = if span >= TimeDelta::hours(1) && !tile {
        30.
    } else {
        36.
    } * p.scale.sqrt();
    let font_size = if tile {
        font_size.min((p.width - 32.) / (time.len() as f32 * 0.58))
    } else {
        font_size
    };
    let digits = text(time)
        .key("digits")
        .font(
            TextStyle::new(font_size, 400.)
                .features("'tnum' 1")
                .lh(font_size),
        )
        .role("timer")
        .color(p.fg);
    let labels = col()
        .gap(2.)
        .child(
            text(title)
                .font(TextStyle::new(16. * p.scale, 600.).lh(20. * p.scale))
                .color(p.fg)
                .wrap(),
        )
        .child(
            text(format!("Started {start}"))
                .font(TextStyle::new(13. * p.scale, 400.).lh(19.5 * p.scale))
                .color(p.muted)
                .wrap(),
        );
    if tile {
        return card
            .radius(24.)
            .border(2., p.line)
            .padding(18.)
            .items_center()
            .gap(12.)
            .child(icon)
            .child(labels.items_center().w_full())
            .child(col().center().grow(1.).child(digits))
            .child(secondary)
            .child(
                col().gap(8.).w_full().child(done.min_h(64.).px(4.)).child(
                    discard.min_h(52.).w_full().border(1., p.border).child(
                        p.label("Discard", 14., 500., p.muted)
                            .wrap()
                            .shrink()
                            .a11y_hidden(),
                    ),
                ),
            );
    }
    let heading = line()
        .key("heading")
        .gap(12.)
        .child(icon)
        .child(labels.w(0.).grow(1.));
    let card = if p.width / p.scale < 300. {
        card.child(heading).child(digits.self_center())
    } else {
        card.child(heading.child(digits))
    };
    card.child(secondary).child(
        line()
            .key("actions")
            .child(
                discard
                    .px(17.)
                    .min_h(52.)
                    .border(1., p.border)
                    .child(p.label("Discard", 14., 500., p.muted).a11y_hidden()),
            )
            .child(done.px(if p.compact() { 6. } else { 14. }).w(0.).grow(1.)),
    )
}

pub(super) fn home(mut page: El, s: &State, p: Paint, events: &[Event]) -> El {
    let mut running: Vec<_> = events
        .iter()
        .filter(|e| matches!(e.kind(), Kind::Feed | Kind::Sleep) && e.active_timer())
        .collect();
    running.sort_by_key(|e| e.started_at);
    for (index, event) in running.into_iter().enumerate() {
        page = page.child(
            timer(
                s,
                p,
                event,
                if index > 0 {
                    Layout::Compact
                } else {
                    Layout::Card
                },
            )
            .w(p.width)
            .mb(8.),
        );
    }
    if let Some(input) = amount::pending(s, p, Kind::Feed, events, Page::Home) {
        page = page.child(input.mb(8.));
    }
    page
}
