use chrono::{Datelike, Days, Local, TimeDelta, Timelike};
use rune::{
    Align, Color, El, LineCap, LiveRegion, Shape, ShapeGradient, TextStyle, Tx, canvas, col, el,
    row, text,
};

use super::{kit::*, timeline::log_list};
use crate::{
    State,
    app::Page,
    model::{
        Day, Event, Id, Instant, Kind, clock, count_label, day_label, duration, local_day, midnight,
    },
    reports::{Summary, sunday},
};

const DAY_HEADER: f32 = 48.;
const GUTTER: f32 = 40.;
const INSET: f32 = 8.;
const PAD: f32 = 10.;
const HIT_RADIUS: f32 = 22.;

fn chevron(p: Paint, key: &str, name: &str, icon: &str, ink: Color) -> El {
    p.button(key, name)
        .size(44., 44.)
        .radius(22.)
        .child(glyph(icon, 16., ink, Stroke::Bold))
}

pub(super) fn navigation(s: &State, p: Paint) -> El {
    let week = s.week;
    let end = week + Days::new(6);
    let current = week == sunday(s.today());
    let range = if current {
        "This week".to_owned()
    } else {
        let pattern = if week.month() == end.month() {
            "%-d, %Y"
        } else {
            "%b %-d, %Y"
        };
        format!("{} – {}", week.format("%b %-d"), end.format(pattern))
    };
    spread()
        .mb(8.)
        .child(
            chevron(p, "previous", "Previous week", "back", p.subtle)
                .on_press(move |s: &mut State| s.choose_week(week - Days::new(7))),
        )
        .child(
            p.button("pick-week", format!("Choose week, {range}"))
                .w(0.)
                .grow(1.)
                .px(12.)
                .expanded(s.page == Page::Calendar)
                .child(
                    p.label(range, 14., 500., p.ink)
                        .wrap()
                        .shrink()
                        .align(Align::Center)
                        .a11y_hidden(),
                )
                .on_press(|s: &mut State| {
                    s.month = s.week;
                    s.open(Page::Calendar);
                }),
        )
        .child(
            chevron(p, "next", "Next week", "next", p.subtle)
                .disable_if(current)
                .on_press(move |s: &mut State| s.choose_week(week + Days::new(7))),
        )
}

fn hour(time: Instant) -> f32 {
    time.with_timezone(&Local).num_seconds_from_midnight() as f32 / 3600.
}

fn mix(first: Color, second: Color, fraction: f32) -> Color {
    let a = first.to_oklab();
    let b = second.to_oklab();
    Color::from_oklab(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * fraction))
}

fn ink(p: Paint, kind: Kind) -> Color {
    match kind {
        Kind::Sleep => mix(p.tone(kind).1, p.bg, 0.2),
        Kind::Note => p.subtle,
        _ => p.tone(kind).1,
    }
}

fn now_ink(p: Paint) -> Color {
    mix(p.primary_fill, p.colors.get("neutral-950"), 0.25)
}

#[derive(Default)]
struct Ends {
    before: bool,
    after: bool,
    running: bool,
}

struct Mark {
    id: Id,
    kind: Kind,
    bounds: [f32; 4],
    ends: Ends,
}

impl Mark {
    fn new(event: &Event, date: Day, now: Instant, left: f32, width: f32, height: f32) -> Self {
        let start = midnight(date);
        let end = midnight(date + Days::new(1));
        let until = event.end(now);
        let ends = Ends {
            before: event.started_at < start,
            after: until >= end,
            running: event.running(),
        };
        let top = if ends.before {
            0.
        } else {
            hour(event.started_at) * height / 24.
        };
        let bottom = if ends.after {
            height
        } else {
            (hour(until) * height / 24.).max(top)
        };
        let block = (width - 4.) * 0.8;
        let size = (width * 0.16).clamp(6.5, 8.5);
        let (x, w, min) = match event.kind() {
            Kind::Sleep => (2., block, 3.),
            Kind::Feed | Kind::Pump => (width - 2. - block, block, 3.),
            Kind::Diaper | Kind::Note => ((width - size) / 2., size, size),
        };
        let h = (bottom - top).max(min);
        let y = if ends.after {
            bottom - h
        } else if ends.before || ends.running {
            top
        } else {
            (top + bottom - h) * 0.5
        };
        Self {
            id: event.id,
            kind: event.kind(),
            bounds: [left + x, y.clamp(0., (height - h).max(0.)), w, h],
            ends,
        }
    }

    fn order(&self) -> u8 {
        match self.kind {
            Kind::Sleep => 0,
            Kind::Feed | Kind::Pump => 1,
            Kind::Diaper | Kind::Note => 2,
        }
    }

    fn draw(&self, shape: Shape, p: Paint) -> Shape {
        let ink = ink(p, self.kind);
        let ink = if self.ends.running {
            ink.alpha(0.6)
        } else {
            ink
        };
        let [x, y, w, h] = self.bounds;
        let top = if self.ends.before { 0. } else { 2. };
        let bottom = if self.ends.after || self.ends.running {
            0.
        } else {
            2.
        };
        let radii = [top, top, bottom, bottom];
        match self.kind {
            Kind::Diaper => {
                let cy = y + h / 2.;
                let cx = x + w / 2.;
                let r = w / 2. - 0.5;
                let diamond = [[cx, cy - r], [cx + r, cy], [cx, cy + r], [cx - r, cy]];
                shape
                    .fill(diamond, ink)
                    .stroke_with(diamond, true, 1.5, LineCap::Round, ink)
            }
            Kind::Note => {
                shape.rounded_rect([x + 0.25, y + h / 2. - 1.25, w - 0.5, 2.5], 1.25, ink)
            }
            Kind::Pump => outline(
                shape,
                [x + 0.9, y + 0.9, w - 1.8, h - 1.8],
                top,
                bottom,
                1.8,
                ink,
            ),
            _ if self.ends.running && !self.ends.after => shape.rounded_rect_corners_gradient(
                self.bounds,
                radii,
                ShapeGradient::linear(
                    [0., y],
                    [0., y + h],
                    [
                        (0., ink),
                        ((1. - 16. / h).clamp(0., 0.7), ink),
                        (1., ink.alpha(0.072)),
                    ],
                ),
            ),
            _ => shape.rounded_rect_corners(self.bounds, radii, ink),
        }
    }

    fn ring(&self, shape: Shape, p: Paint) -> Shape {
        let [x, y, w, h] = self.bounds;
        let radius = if self.order() == 2 { (w + 6.) / 2. } else { 5. };
        outline(
            shape,
            [x - 3., y - 3., w + 6., h + 6.],
            radius,
            radius,
            1.5,
            p.fg,
        )
    }

    fn nearest(positions: &[Self], x: f32, y: f32) -> Option<Id> {
        if y < 0. {
            return None;
        }
        // Compare against painted bounds, letting the foreground win ties.
        positions
            .iter()
            .rev()
            .filter_map(|mark| {
                let [left, top, width, height] = mark.bounds;
                let dx = (left - x).max(x - left - width).max(0.);
                let dy = (top - y).max(y - top - height).max(0.);
                let distance = dx.hypot(dy);
                (distance < HIT_RADIUS).then_some((distance, mark.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }
}

fn outline(
    shape: Shape,
    [x, y, w, h]: [f32; 4],
    top: f32,
    bottom: f32,
    stroke: f32,
    color: Color,
) -> Shape {
    let top = top.min(w.min(h) * 0.5);
    let bottom = bottom.min(w.min(h) * 0.5);
    // Stroke with absolute coordinates so adjacent day columns share one canvas.
    let d = format!(
        "M{x} {}q0 -{top} {top} -{top}h{}q{top} 0 {top} {top}v{}q0 {bottom} -{bottom} {bottom}h-{}q-{bottom} 0 -{bottom} -{bottom}Z",
        y + top,
        w - 2. * top,
        h - top - bottom,
        w - 2. * bottom
    );
    shape.stroke_svg(&d, stroke, LineCap::Round, color)
}

fn day_description(s: &State, day: Day, events: &[Event]) -> String {
    let summary = Summary::day(day, events, s.now);
    let mut parts = Vec::new();
    let mut notes = 0u32;
    let mut sleeps = 0u32;
    for event in events {
        if local_day(event.started_at) == day {
            sleeps += u32::from(event.kind() == Kind::Sleep);
            notes += u32::from(event.kind() == Kind::Note);
        }
    }
    if summary.sleep > TimeDelta::zero() {
        parts.push(format!(
            "{} sleep",
            duration(summary.sleep.max(TimeDelta::minutes(1)))
        ));
    } else if sleeps > 0 {
        parts.push("Sleep logged".to_string());
    }
    for (count, one, many) in [
        (summary.feeds, "feed", "feeds"),
        (summary.diapers, "diaper", "diapers"),
        (summary.pumps, "pump", "pumps"),
        (notes, "note", "notes"),
    ] {
        if count != 0 {
            parts.push(count_label(count, one, many));
        }
    }
    if parts.is_empty() {
        "Nothing logged".into()
    } else {
        parts.join(", ")
    }
}

fn legend_symbol(p: Paint, kind: Kind) -> El {
    let bounds = if matches!(kind, Kind::Diaper | Kind::Note) {
        [4., 4., 8., 8.]
    } else {
        [3., 1., 10., 14.]
    };
    let mark = Mark {
        id: Id::nil(),
        kind,
        bounds,
        ends: Ends::default(),
    };
    canvas(mark.draw(Shape::new(), p).view_box(16., 16.))
        .size(16., 16.)
        .a11y_hidden()
}

fn legend(p: Paint, notes: bool) -> El {
    let mut keys = row()
        .w_full()
        .flex_wrap()
        .center()
        .gap(12.)
        .pt(8.)
        .pb(4.)
        .role("group")
        .label("Chart key");
    for kind in [
        Kind::Sleep,
        Kind::Feed,
        Kind::Diaper,
        Kind::Pump,
        Kind::Note,
    ] {
        if kind == Kind::Note && !notes {
            continue;
        }
        keys = keys.child(
            row()
                .center_y()
                .gap(4.)
                .child(legend_symbol(p, kind))
                .child(p.label(kind.label(), 12., 400., p.muted).min_h(16.)),
        );
    }
    keys.child(
        row()
            .center_y()
            .gap(6.)
            .child(
                el().size(12., 12.)
                    .radius(4.)
                    .border(1., p.border)
                    .fill(p.colors.get("surface-sunken"))
                    .a11y_hidden(),
            )
            .child(p.label("Night", 12., 400., p.muted).min_h(16.)),
    )
}

fn step(p: Paint, previous: bool, target: Option<&Event>) -> El {
    let (key, label, icon) = if previous {
        ("previous-event", "Previous event", "back")
    } else {
        ("next-event", "Next event", "next")
    };
    let button = chevron(
        p,
        key,
        label,
        icon,
        if target.is_some() { p.muted } else { p.border },
    );
    let Some(event) = target else {
        return button.disabled(true);
    };
    let id = event.id;
    let day = local_day(event.started_at);
    button.on_press(move |s: &mut State| {
        s.mark = Some(id);
        s.selected_day = Some(day.max(s.week));
    })
}

fn description(p: Paint, title: String, detail: String) -> El {
    col()
        .w_full()
        .child(
            text(title)
                .font(TextStyle::new(14. * p.scale, 500.).lh(19.25 * p.scale))
                .color(p.fg)
                .wrap_anywhere()
                .max_lines(2),
        )
        .child(
            text(detail)
                .font(TextStyle::new(12. * p.scale, 400.).lh(16.5 * p.scale))
                .color(p.muted)
                .wrap_anywhere()
                .max_lines(2),
        )
}

fn event_readout(s: &State, p: Paint, event: &Event) -> El {
    let id = event.id;
    let day = local_day(event.started_at);
    let start = format!("{} {}", day.format("%a"), clock(event.started_at));
    let time = match event.ended_at {
        Some(end) if end > event.started_at && event.kind() != Kind::Diaper => {
            let end_text = if day == local_day(end) {
                clock(end)
            } else {
                format!("{} {}", local_day(end).format("%a"), clock(end))
            };
            format!("{start} – {end_text}")
        }
        _ if event.running() => format!(
            "Since {start}, {} so far",
            duration(s.now - event.started_at)
        ),
        _ => start,
    };
    let name = event.kind().label();
    let detail = event.description(&s.journal.prefs);
    let title = if event.running() {
        format!("{name} · in progress")
    } else if detail.is_empty() || detail == name {
        name.to_owned()
    } else {
        format!("{name} · {detail}")
    };
    let spoken = format!(
        "Edit {} · {name}, {time}, {detail}",
        day_label(day, s.today())
    );
    p.button("edit-selected", spoken)
        .w_full()
        .px(8.)
        .py(6.)
        .gap(10.)
        .radius(16.)
        .child(legend_symbol(p, event.kind()))
        .child(description(p, title, time).w(0.).grow(1.).a11y_hidden())
        .child(
            col()
                .px(10.)
                .py(4.)
                .radius(22.)
                .fill(p.soft)
                .a11y_hidden()
                .child(p.label("Edit", 12., 500., p.fg)),
        )
        .on_press(move |s: &mut State| s.edit(id))
}

fn readout(s: &State, p: Paint, events: &[Event]) -> El {
    let day = s
        .selected_day
        .or_else(|| (s.week == sunday(s.today())).then(|| s.today()));
    // Step in chronological order, visiting a sleep crossing midnight only once.
    let selected = events.iter().position(|e| Some(e.id) == s.mark);
    let pivot = selected.unwrap_or_else(|| {
        let start = midnight(day.unwrap_or(s.week));
        events.partition_point(|e| e.started_at >= start)
    });
    let previous = events.get(pivot + usize::from(selected.is_some()));
    let next = pivot.checked_sub(1).and_then(|idx| events.get(idx));
    let detail = if let Some(index) = selected {
        event_readout(s, p, &events[index])
    } else if let Some(day) = day {
        let prefix = if day == s.today() { "Today · " } else { "" };
        description(
            p,
            format!("{prefix}{}", day.format("%a, %b %-d")),
            day_description(s, day, events),
        )
        .px(8.)
    } else {
        description(
            p,
            "Tap a day or a mark for its detail".into(),
            "Step through with the arrows, or tap the picture.".into(),
        )
        .px(8.)
    };
    line()
        .key("week-readout")
        .min_h(72.)
        .gap(4.)
        .child(step(p, true, previous))
        .child(
            col()
                .w(0.)
                .grow(1.)
                .live_region(LiveRegion::Polite)
                .child(detail),
        )
        .child(step(p, false, next))
}

fn day_button(s: &State, p: Paint, date: Day, width: f32, events: &[Event]) -> El {
    let today = date == s.today();
    let selected = s.mark.is_none() && s.selected_day == Some(date);
    let name = format!(
        "{}{}. {}.",
        date.format("%A, %B %-d"),
        if today { ", today" } else { "" },
        day_description(s, date, events)
    );
    let mut header = col()
        .items_center()
        .justify_center()
        .w_full()
        .h(DAY_HEADER)
        .radius(16.)
        .gap(2.)
        .a11y_hidden()
        .child(
            text(date.format("%a").to_string())
                .font(TextStyle::new(12., if today { 600. } else { 400. }).lh(12.))
                .color(if today { p.fg } else { p.subtle }),
        )
        .child(
            col()
                .min_w(24.)
                .px(4.)
                .h(24.)
                .center()
                .radius(12.)
                .fill(if today {
                    now_ink(p)
                } else {
                    Color::TRANSPARENT
                })
                .child(label(
                    date.day().to_string(),
                    14.,
                    if today { 600. } else { 500. },
                    if today { p.bg } else { p.ink },
                )),
        );
    if selected {
        header = header.fill(p.line);
    }
    p.button(format!("day-{date}"), name)
        .checked(selected)
        .size(width, DAY_HEADER)
        .radius(16.)
        .child(header)
        .on_press(move |s: &mut State| select_day(s, date))
}

fn select_day(s: &mut State, day: Day) {
    s.selected_day = if s.mark.is_none() && s.selected_day == Some(day) {
        None
    } else {
        Some(day)
    };
    s.mark = None;
}

fn plot(s: &State, p: Paint, events: &[Event], height: f32) -> El {
    let width = p.width;
    let col_width = (width - GUTTER - 2. * INSET) / 7.;
    let left = |index: usize| GUTTER + INSET + index as f32 * col_width;
    let mut days = row().w_full().pl(GUTTER + INSET);
    let mut positions = Vec::new();
    let mut shape = Shape::new()
        .rounded_rect_corners(
            [GUTTER, 0., width - GUTTER, height * 7. / 24.],
            [14., 14., 0., 0.],
            p.colors.get("surface-sunken"),
        )
        .rounded_rect_corners(
            [
                GUTTER,
                height * 20. / 24.,
                width - GUTTER,
                height * 4. / 24.,
            ],
            [0., 0., 14., 14.],
            p.colors.get("surface-sunken"),
        );
    let mut layer = el().size(width, height + PAD * 2.);
    let mut now = None;
    for index in 0..7 {
        let date = s.week + Days::new(index as u64);
        days = days.child(day_button(s, p, date, col_width, events));
        if s.mark.is_none() && s.selected_day == Some(date) {
            shape = shape.rounded_rect(
                [left(index) + 1., 0., col_width - 2., height],
                12.,
                p.subtle.alpha(0.12),
            );
        }
        let start = midnight(date);
        let end = midnight(date + Days::new(1));
        for event in events.iter().filter(|e| e.overlaps(start, end, s.now)) {
            positions.push(Mark::new(
                event,
                date,
                s.now,
                left(index),
                col_width,
                height,
            ));
        }
        if date == s.today() && !events.is_empty() {
            now = Some((index, hour(s.now) * height / 24.));
        }
    }
    for (n, title) in ["12am", "6am", "12pm", "6pm"].into_iter().enumerate() {
        let y = n as f32 * height / 4.;
        if !events.is_empty() && n > 0 {
            shape = shape.rect([GUTTER, y.round(), width - GUTTER, 1.], p.line);
        }
        if !now.is_some_and(|(i, at)| i == 6 && (at - y).abs() < 15.) {
            layer = layer.child(
                label(title, 12., 400., p.subtle)
                    .absolute(0., PAD + y - 7.5)
                    .w(GUTTER - 8.)
                    .align(Align::End),
            );
        }
    }
    positions.sort_by_key(Mark::order);
    for mark in &positions {
        shape = mark.draw(shape, p);
    }
    if let Some((n, y)) = now {
        let end = left(n + 1) - 3.;
        shape = shape.stroke([[left(n) + 3., y], [end, y]], 2., now_ink(p));
        let x = if n == 6 { 6. } else { end + 7. };
        layer = layer.child(label("now", 12., 600., now_ink(p)).absolute(x, PAD + y - 7.5));
    }
    for mark in positions.iter().filter(|m| s.mark == Some(m.id)) {
        shape = mark.ring(shape, p);
    }
    let mut picture = layer
        .child(
            canvas(shape.view_box(width, height))
                .absolute(0., PAD)
                .size(width, height),
        )
        .a11y_hidden();
    if events.is_empty() {
        let detail = if s.week == sunday(s.today()) {
            "Sleep, feeds and diapers settle into this picture as you log them."
        } else {
            "Choose another week to see how its days went."
        };
        let message = col()
            .w((width - GUTTER - 24.).min(272.))
            .gap(4.)
            .px(20.)
            .py(16.)
            .radius(24.)
            .fill(p.bg)
            .child(
                p.label("Nothing logged this week", 14., 500., p.fg)
                    .wrap()
                    .align(Align::Center),
            )
            .child(
                p.label(detail, 12., 400., p.muted)
                    .wrap()
                    .align(Align::Center),
            );
        picture = el()
            .size(width, height + 2. * PAD)
            .center()
            .child(picture.absolute(0., 0.))
            .child(message.ml(GUTTER));
    } else {
        let week = s.week;

        picture = picture.on_press(move |s: &mut State, tx: &mut Tx| {
            let Some(point) = tx.press_point() else {
                return;
            };
            if point.x < GUTTER {
                return;
            }
            let index = ((point.x - GUTTER - INSET) / col_width)
                .floor()
                .clamp(0., 6.) as u64;
            let day = week + Days::new(index);
            if let Some(id) = Mark::nearest(&positions, point.x, point.y - PAD) {
                s.selected_day = Some(day);
                s.mark = Some(id);
            } else {
                select_day(s, day);
            }
        });
    }
    col()
        .w_full()
        .role("group")
        .label("Week by time of day")
        .child(days)
        .child(picture)
}

pub(super) fn view(s: &State, p: Paint, mut page: El, events: &[Event], height: f32) -> El {
    let extra = if events.is_empty() { 0. } else { 28. + 72. };
    let plot_height = (height - 52. - DAY_HEADER - extra - 2. * PAD).clamp(172., 556.);
    page = page.child(plot(s, p, events, plot_height).key("week-plot"));
    if !events.is_empty() {
        page = page
            .child(legend(p, events.iter().any(|e| e.kind() == Kind::Note)).key("week-legend"))
            .child(readout(s, p, events));
    }
    if let Some(day) = s.selected_day
        && s.mark.is_none()
    {
        let start = midnight(day);
        let end = midnight(day + Days::new(1));
        let daily: Vec<_> = events
            .iter()
            .filter(|e| e.overlaps(start, end, s.now))
            .collect();
        if !daily.is_empty() {
            page = page
                .child(
                    p.kicker(day.format("%A, %B %-d").to_string())
                        .key("selected-day")
                        .mt(16.)
                        .mb(8.),
                )
                .child(log_list(s, p, daily).key("selected-day-entries"));
        }
    }
    let mut actions = line().key("week-actions").center().flex_wrap().mt(16.);
    if s.week != sunday(s.today()) {
        actions = actions.child(
            p.link("current-week", "This week")
                .on_press(|s: &mut State| s.choose_week(s.today())),
        );
    }
    page.child(actions.child(super::copy(p, "copy-week", "Copy week link", s.week_url())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_testing_observes_the_painted_edges_of_overlapping_marks() {
        let sleep = Id::from_u128(1);
        let feed = Id::from_u128(2);
        let marks = [
            Mark {
                id: sleep,
                kind: Kind::Sleep,
                ends: Ends::default(),
                bounds: [2., 0., 32., 90.],
            },
            Mark {
                id: feed,
                kind: Kind::Feed,
                ends: Ends::default(),
                bounds: [10., 12., 32., 9.],
            },
        ];
        assert_eq!(Mark::nearest(&marks, 4., 18.), Some(sleep));
        assert_eq!(Mark::nearest(&marks, 21., 18.), Some(feed));
        assert_eq!(Mark::nearest(&marks, 41., 18.), Some(feed));
        assert_eq!(Mark::nearest(&marks, 24., 120.), None);
        assert_eq!(Mark::nearest(&marks, 4., -1.), None);
    }
}
