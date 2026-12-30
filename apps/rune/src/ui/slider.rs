use super::{editor::picker_button, kit::*};
use crate::{
    State,
    app::{AmountDraft, Picker as Field, Prompt},
    forms::{Edge, When},
    model::{clock, local_day},
};
use chrono::Local;
use rune::{Drag, El, Phase, col, el, row};

struct Range {
    key: &'static str,
    name: String,
    value: f64,
    max: f64,
    step: f64,
    spoken: String,
    reverse: bool,
}

fn slider(p: Paint, range: Range, set: impl Fn(&mut State, f64) + Copy + 'static) -> El {
    let Range {
        key,
        name,
        value,
        max,
        step,
        spoken,
        reverse,
    } = range;
    let value = ((value / step).round() * step).clamp(0., max);
    let travel = (p.width - 28.).max(1.);
    let at = travel * (value / max) as f32;
    let (from, fill) = if reverse {
        (at + 14., travel - at + 14.)
    } else {
        (0., at + 14.)
    };
    let update =
        move |s: &mut State, raw: f64| set(s, ((raw / step).round() * step).clamp(0., max));
    el().key(key)
        .role("slider")
        .label(name)
        .a11y_value(spoken)
        .range_value(value, 0., max)
        .range_step(step)
        .w_full()
        .h(44.)
        .focusable(true)
        .focus_ring(2., 1., p.accent)
        .radius(14.)
        .on_step(move |s: &mut State, steps, _| update(s, value + f64::from(steps) * step))
        .on_step_limit(move |s: &mut State, end, _| update(s, if end { max } else { 0. }))
        .on_set_value(move |s: &mut State, v, _| update(s, v))
        .on_drag(move |s: &mut State, d: &mut Drag, _| {
            if d.phase == Phase::Down {
                d.data = value as f32;
            }
            if d.cancelled() {
                set(s, f64::from(d.data));
            } else {
                update(s, f64::from((d.x - 14.) / (d.w - 28.).max(1.)) * max);
            }
        })
        .child(
            el().absolute(0., 19.)
                .size(p.width, 6.)
                .radius(3.)
                .fill(p.line)
                .a11y_hidden(),
        )
        .child(
            el().absolute(from, 19.)
                .size(fill, 6.)
                .radius(3.)
                .fill(p.colors.get("primary-300"))
                .a11y_hidden(),
        )
        .child(
            el().absolute(at, 8.)
                .size(28., 28.)
                .radius(14.)
                .border(3., p.panel)
                .fill(p.primary_fill)
                .shadow(1., 3., rune::Color::srgb(0).alpha(0.25))
                .a11y_hidden(),
        )
}

fn readout(p: Paint, name: &str, value: &str, optional: bool) -> El {
    let mut heading = row()
        .center_y()
        .gap(4.)
        .shrink()
        .flex_wrap()
        .child(p.legend(name).wrap().shrink());
    if optional {
        heading = heading.child(p.label("optional", 14., 400., p.weak));
    }
    spread()
        .flex_wrap()
        .child(heading)
        .child(p.label(value, 14., 500., p.fg).wrap().shrink())
}

struct Picker<'a> {
    label: &'a str,
    min: &'a str,
    max: &'a str,
    open: bool,
    range: Range,
}

fn controls(
    p: Paint,
    picker: Picker<'_>,
    change: impl Fn(&mut State, f64) + Copy + 'static,
    pick: impl Fn(&mut State) + 'static,
) -> El {
    let button_width = 34. + 28.6 * p.scale;
    let stacked = p.width - button_width < 96.;
    let width = if stacked {
        p.width
    } else {
        p.width - button_width - 12.
    };
    let button = p
        .chip(format!("{}-pick", picker.range.key), "Pick", picker.open)
        .label(format!("Pick {}", picker.label.to_lowercase()))
        .expanded(picker.open)
        .w(button_width)
        .px(0.)
        .on_press(pick);
    let labels = spread()
        .flex_wrap()
        .mt(-4.)
        .a11y_hidden()
        .child(
            p.label(picker.min, 12., 400., p.subtle)
                .min_h(16. * p.scale),
        )
        .child(
            p.label(picker.max, 12., 400., p.subtle)
                .min_h(16. * p.scale),
        );
    let controls = if stacked {
        col().w_full().gap(4.)
    } else {
        line().gap(12.)
    };
    controls
        .items_start()
        .child(
            col()
                .w(width)
                .child(slider(Paint { width, ..p }, picker.range, change))
                .child(labels),
        )
        .child(button)
}

pub(super) fn time(s: &State, p: Paint, edge: Edge, name: &str) -> El {
    let entry = &s.entry;
    let when = entry.when(edge);
    let (date, _) = edge.keys();
    let (key, open) = match edge {
        Edge::Start => ("start-slider", entry.start_picker),
        Edge::End => ("end-slider", entry.end_picker),
    };
    let at = entry.time(edge, &s.fields, s.now);
    let minutes = match when {
        When::Ago(minutes) => minutes,
        When::Exact => at.map_or(60, |at| ((s.now - at).num_seconds() + 30) / 60),
    }
    .clamp(0, 60);
    let spoken = match (when, at) {
        (When::Ago(0), _) => "Now".into(),
        (When::Ago(m), Ok(at)) => format!("{m} min ago · {}", clock(at)),
        (_, Ok(at)) if local_day(at) == s.today() => clock(at),
        (_, Ok(at)) => format!(
            "{}, {}",
            at.with_timezone(&Local).format("%b %-d"),
            clock(at)
        ),
        _ => "Pick a time".into(),
    };
    let mut group = col().w_full().key(date).gap(4.).role("group").label(name);
    if edge == Edge::End && entry.running {
        return group.child(readout(p, name, "Still going", false));
    }
    group = group
        .child(readout(p, name, &spoken, false))
        .child(controls(
            p,
            Picker {
                label: name,
                open,
                min: "60 min ago",
                max: "Now",
                range: Range {
                    key,
                    name: format!("{name}, minutes from one hour ago"),
                    value: (60 - minutes) as f64,
                    max: 60.,
                    step: 5.,
                    spoken,
                    reverse: true,
                },
            },
            move |s, v| {
                if edge == Edge::Start {
                    s.entry.start_picker = false
                } else {
                    s.entry.end_picker = false
                }
                s.set_when(edge, When::Ago(60 - v as i64));
            },
            move |s| {
                if edge == Edge::Start {
                    s.entry.start_picker = !open
                } else {
                    s.entry.end_picker = !open
                }
            },
        ));
    if open {
        let local = entry.picker_time(edge, &s.fields, s.now);
        let (date_label, time_label) = if entry.quick || entry.details.instant() {
            ("Date", "Time")
        } else {
            match edge {
                Edge::Start => ("Start date", "Start time"),
                Edge::End => ("End date", "End time"),
            }
        };
        let date = picker_button(
            p,
            Field::EntryDate(edge, local.time()),
            date_label,
            local.date().to_string(),
            local.format(p.short_date).to_string(),
            false,
        );
        let time = picker_button(
            p,
            Field::EntryTime(edge, local.date()),
            time_label,
            local.format("%H:%M").to_string(),
            local.format("%-I:%M %p").to_string(),
            false,
        );
        // The longest numeric date takes 7em and the 12-hour clock takes 5em.
        let icon_and_padding = 16. + 8. + 2. * 13.;
        let date_width = icon_and_padding + 7. * 16. * p.scale;
        let time_width = icon_and_padding + 5. * 16. * p.scale;
        let extra = p.width - date_width - time_width - 8.;
        let fields = if extra < 0. {
            stack().gap(8.).child(date).child(time)
        } else {
            line()
                .items_end()
                .child(date.w(date_width + extra / 2.))
                .child(time.w(time_width + extra / 2.))
        };
        group = group.child(fields);
    }
    group
}

pub(super) fn amount(
    s: &State,
    p: Paint,
    prompt: Option<(Prompt, &AmountDraft)>,
    label: &str,
) -> El {
    let (key, fields, prefs, open) = match prompt {
        None => (None, &s.fields, &s.journal.prefs, s.entry.amount_picker),
        Some((key, draft)) => (Some(key), &draft.fields, &draft.prefs, draft.picker),
    };
    let (max, step, max_label) = if prefs.ounces {
        (8., 0.5, "8 oz")
    } else {
        (240., 5., "240 ml")
    };
    let value = fields.number("amount").ok().flatten().unwrap_or(0.);
    let spoken = fields
        .amount(prefs)
        .ok()
        .flatten()
        .map_or_else(|| "None".into(), |ml| prefs.volume(ml));
    let mut group = col()
        .key("amount-field")
        .w_full()
        .gap(4.)
        .role("group")
        .label(label)
        .child(readout(p, label, &spoken, key.is_none()))
        .child(controls(
            p,
            Picker {
                label: "amount",
                open,
                min: "None",
                max: max_label,
                range: Range {
                    key: "amount-slider",
                    name: format!("Amount in {}", prefs.unit()),
                    value,
                    max,
                    step,
                    spoken,
                    reverse: false,
                },
            },
            move |s, v| s.slide_amount(key, v),
            move |s| match key {
                Some(key) => s.draft_mut(key).picker = !open,
                None => s.entry.amount_picker = !open,
            },
        ));
    if open {
        group = group.child(p.bound_field(
            "amount",
            &format!("Exact amount ({})", prefs.unit()),
            &format!("Amount in {}", prefs.unit()),
            fields.read("amount"),
            move |s| match key {
                Some(key) => s.draft_mut(key).fields.edit("amount"),
                None => s.field("amount"),
            },
        ));
    }
    group
}
