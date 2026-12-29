use super::kit::*;
use crate::{
    State,
    model::{GRAMS_PER_OZ, MM_PER_INCH, count_label},
    reports::{Metric, Reference, band},
};
use rune::{Align, El, Shape, Tx, canvas, el};

fn units(s: &State) -> (f64, &'static str) {
    match (s.metric, s.journal.prefs.imperial) {
        (Metric::Weight, false) => (1000., "kg"),
        (Metric::Weight, true) => (16. * GRAMS_PER_OZ, "lb"),
        (_, true) => (MM_PER_INCH, "in"),
        (_, false) => (10., "cm"),
    }
}

fn age_axis(latest: i64, width: f32) -> (f64, i64, i64, &'static str) {
    let span = latest.max(28) as f64;
    let (unit, name, steps): (_, _, &[i64]) = if latest <= 84 {
        (7., "wk", &[1, 2, 4])
    } else {
        (30.4375, "mo", &[1, 2, 3, 6, 12])
    };
    let intervals = ((width - 68.) / 62.).floor().max(1.) as f64;
    let step = steps
        .iter()
        .copied()
        .find(|step| (span / (unit * *step as f64)).ceil() <= intervals)
        .unwrap_or_else(|| ((span / (12. * unit * intervals)).ceil() as i64).max(1) * 12);
    let count = (span / (unit * step as f64)).ceil() as i64;
    (unit * step as f64 * count as f64, count, step, name)
}

fn nice_step(rough: f64) -> f64 {
    let base = 10_f64.powf(rough.log10().floor());
    [1., 2., 5., 10.]
        .into_iter()
        .find(|n| *n * base >= rough)
        .unwrap_or(10.)
        * base
}

fn value_axis(low: f64, high: f64, factor: f64, height: f32) -> (i64, i64, f64) {
    let low = low / factor;
    let high = (high / factor).max(low + 0.001);
    let intervals = ((height - 48.) / 44.).floor().max(2.) as i64;
    let mut step = nice_step((high - low) / intervals as f64);
    loop {
        let first = (low / step).floor() as i64;
        let last = (high / step).ceil() as i64;
        if last - first <= intervals {
            return (first, last, step);
        }
        step = nice_step(step * 1.01);
    }
}

fn circle(shape: Shape, x: f32, y: f32, radius: f32, color: rune::Color) -> Shape {
    shape.rounded_rect(
        [x - radius, y - radius, radius * 2., radius * 2.],
        radius,
        color,
    )
}

pub(super) fn chart(
    s: &State,
    p: Paint,
    points: &[(i64, i32)],
    reference: Option<&[Reference]>,
    selection: Option<(usize, String)>,
) -> El {
    let width = p.width;
    let height = (width * 0.66).clamp(240., 320.).round();
    let latest = points.last().map_or_else(
        || {
            s.baby()
                .map_or(0, |b| (s.today() - b.birth_date).num_days())
        },
        |&(age, _)| age,
    );
    let (last_day, count, age_step, age_unit) = age_axis(latest, width);
    let (factor, unit) = units(s);
    let mut low = f64::INFINITY;
    let mut high = 0_f64;
    let mut samples = Vec::new();
    if let Some(table) = reference {
        let limit = (last_day.round() as i64).min(table.last().map_or(0, |row| row.days));
        for day in 0..=limit {
            if day % 3 != 0 && day != limit {
                continue;
            }
            if let Some(levels) = band(table, day) {
                low = low.min(levels[0]);
                high = high.max(levels[4]);
                samples.push((day, levels));
            }
        }
    }
    for &(_, value) in points {
        low = low.min(f64::from(value));
        high = high.max(f64::from(value));
    }
    if !low.is_finite() {
        return pad(0.);
    }
    if samples.is_empty() {
        let air = if high == low {
            high * 0.1
        } else {
            (high - low) * 0.15
        };
        low -= air;
        high += air;
    }
    let (first, last, step) = value_axis(low, high, factor, height);
    let precision = usize::from(step < 1.);
    let tick = |i: i64| {
        let value = format!("{:.*}", precision, i as f64 * step);
        if i == last {
            format!("{value} {unit}")
        } else {
            value
        }
    };
    let left = tick(last).len() as f32 * 7. + 12.;
    let right = width - 22.;
    let top = 18.;
    let bottom = height - 30.;
    let x = |d: i64| left + (right - left) * d as f32 / last_day as f32;
    let y = |v: f64| {
        bottom
            - (bottom - top) * ((v / factor / step - first as f64) / (last - first) as f64) as f32
    };
    let mut layer = el().size(width, height);
    let mut shape = Shape::new();
    for i in first..=last {
        let at = y(i as f64 * step * factor).round();
        shape = shape.rect([left, at, right - left, 1.], p.line);
        layer = layer.child(
            label(tick(i), 12., 400., p.subtle)
                .w(left - 8.)
                .align(Align::End)
                .absolute(0., at - 7.),
        );
    }
    for i in 0..=count {
        let name = if i == 0 {
            "Birth".into()
        } else {
            format!("{} {age_unit}", i * age_step)
        };
        let at = (left + (right - left) * i as f32 / count as f32).round();
        shape = shape.rect([at, bottom, 1., 5.], p.line);
        layer = layer.child(
            label(name, 12., 400., p.subtle)
                .w(44.)
                .align(Align::Center)
                .absolute(at - 22., bottom + 9.),
        );
    }
    if samples.len() > 1 {
        let upper = samples.iter().map(|(day, v)| [x(*day), y(v[4])]);
        let lower = samples.iter().rev().map(|(day, v)| [x(*day), y(v[0])]);
        shape = shape
            .fill(
                upper.chain(lower).collect::<Vec<_>>(),
                p.colors.get("primary-200").alpha(0.6),
            )
            .stroke(
                samples
                    .iter()
                    .map(|(day, v)| [x(*day), y(v[2])])
                    .collect::<Vec<_>>(),
                1.25,
                p.colors.get("primary-400"),
            );
    }
    let dots = points
        .iter()
        .map(|&(day, v)| [x(day), y(f64::from(v))])
        .collect::<Vec<_>>();
    if dots.len() > 1 {
        shape = shape.stroke(dots.clone(), 2.25, p.fg);
    }
    for (index, &[x, y]) in dots.iter().enumerate() {
        shape = if selection.as_ref().is_some_and(|(i, _)| *i == index) {
            circle(circle(shape, x, y, 7., p.fg), x, y, 4., p.bg)
        } else {
            circle(circle(shape, x, y, 4.75, p.bg), x, y, 3.25, p.fg)
        };
    }
    layer = layer.child(
        canvas(shape.view_box(width, height))
            .size(width, height)
            .absolute(0., 0.)
            .a11y_hidden(),
    );
    if let Some((selected, _)) = &selection {
        let [x, y] = dots[*selected];
        let value = s.metric.format(points[*selected].1, &s.journal.prefs);
        let (at, align) = if right - x < 36. {
            (x - 92., Align::End)
        } else if x - left < 36. {
            (x - 8., Align::Start)
        } else {
            (x - 50., Align::Center)
        };
        let y = if y - top > 30. { y - 31. } else { y + 16. };
        layer = layer.child(
            label(value, 13., 600., p.fg)
                .w(100.)
                .align(align)
                .absolute(at, y),
        );
    }
    let name = format!(
        "{} chart, {}",
        s.metric.name(),
        count_label(points.len() as u64, "measurement", "measurements")
    );
    let content = layer.a11y_hidden();
    let Some((selected, spoken)) = selection else {
        return el()
            .size(width, height)
            .role("img")
            .label(name)
            .child(content);
    };
    if dots.len() == 1 {
        return el()
            .size(width, height)
            .role("img")
            .label(name)
            .description(spoken)
            .child(content);
    }
    let last = dots.len() - 1;
    p.button("chart", name)
        .role("slider")
        .range_value(selected as f64, 0., last as f64)
        .range_step(1.)
        .a11y_value(spoken)
        .size(width, height)
        .child(content)
        .description("Choose a point or use the arrow keys to compare measurements.")
        .on_step(move |s: &mut State, steps, _| {
            s.point = Some(selected.saturating_add_signed(steps as isize).min(last));
        })
        .on_step_limit(move |s: &mut State, end, _| s.point = Some(if end { last } else { 0 }))
        .on_set_value(move |s: &mut State, value, _| {
            s.point = Some((value.round() as usize).min(last))
        })
        .on_press(move |s: &mut State, tx: &mut Tx| {
            let idx = tx
                .press_point()
                .and_then(|point| {
                    // Each reading has a full-height hit area. For two measurements
                    // taken on the same day, use the nearest dot on the vertical axis.
                    let compare = |a: &[f32; 2], b: &[f32; 2]| {
                        (point.x - a[0])
                            .abs()
                            .total_cmp(&(point.x - b[0]).abs())
                            .then_with(|| (point.y - a[1]).abs().total_cmp(&(point.y - b[1]).abs()))
                    };
                    dots.iter()
                        .enumerate()
                        .min_by(|a, b| compare(a.1, b.1))
                        .map(|(i, _)| i)
                })
                .unwrap_or_else(|| (selected + 1) % dots.len());
            s.point = Some(idx);
        })
}
