use std::fmt::Write;

use chrono::Days;
use rune::{
    Align, El, Family, LineCap, Shape, ShapeGradient, TextStyle, canvas, col, el, row, text,
};

use super::kit::*;
use crate::{
    State,
    model::{Event, Kind, Preferences, count_label},
    reports::{Averages, METRICS, MIN_LOGGED_DAYS, Window, averages, format_average},
};

fn heading(p: Paint, title: impl Into<String>) -> El {
    let scale = p.scale.sqrt();
    text(title.into())
        .font(
            TextStyle::new(20. * scale, 400.)
                .family(Family::Named("Instrument Serif"))
                .lh(28. * scale),
        )
        .color(p.fg)
        .wrap_anywhere()
        .role("heading")
        .level(2)
}

fn intro(p: Paint, copy: String) -> El {
    text(copy)
        .font(TextStyle::new(14. * p.scale, 400.).lh(24. * p.scale))
        .color(p.muted)
        .wrap_anywhere()
}

fn days(count: usize) -> String {
    count_label(count as u64, "day", "days")
}

fn gathering(p: Paint, name: &str, logged: usize, period: usize) -> El {
    let count = logged.min(MIN_LOGGED_DAYS);
    let period_name = if period == 7 { "week" } else { "month" };
    let mut dots = row().gap(8.).mt(20.).mb(12.).a11y_hidden();
    for n in 0..MIN_LOGGED_DAYS {
        let color = if n < count {
            p.colors.get("primary-400")
        } else {
            p.line
        };
        dots = dots.child(el().size(12., 12.).radius(6.).fill(color));
    }
    let title = format!("Not enough days yet to show a typical {period_name}");
    let detail = format!(
        "{count} of {MIN_LOGGED_DAYS} full days logged in the last {period}. \
         Today counts once it is over, so the first averages for {name} \
         appear the morning after the third day."
    );
    col()
        .w_full()
        .child(heading(p, title))
        .child(dots)
        .child(intro(p, detail))
}

fn basis(windows: &[Window], period: usize, current: usize) -> String {
    let window = &windows[current];
    let logged = days(window.logged);
    let since = windows[0].start.format("%b %-d");
    let (each, unit) = if period == 7 {
        ("week by week", "week")
    } else {
        ("30 days at a time", "30-day period")
    };
    if current + 1 < windows.len() {
        return format!(
            "{} – {}. This period includes {logged} with entries. The lines show changes {each} since {since}.",
            window.start.format("%b %-d"),
            (window.end - Days::new(1)).format("%b %-d, %Y")
        );
    }
    if window.averages.iter().all(Option::is_none) {
        return format!(
            "Only {logged} logged in the last {period} days, and a typical day needs {MIN_LOGGED_DAYS}. The lines show how things looked before, {each} since {since}."
        );
    }
    let base = if window.logged < period {
        format!(
            "Averaged over the {logged} logged in the last {period} days. Days with nothing logged are left out."
        )
    } else {
        format!("Averaged over the last {period} days.")
    };
    if windows.len() > 1 {
        format!("{base} Each line shows the change {each} since {since}.")
    } else {
        format!("{base} Trend lines appear once there is a second {unit} to compare.")
    }
}

fn direction(value: f64, before: f64) -> &'static str {
    if (value - before).abs() <= before.abs() * 0.1 {
        "Steady"
    } else if value > before {
        "Up"
    } else {
        "Down"
    }
}

struct Report<'a> {
    windows: &'a [Window],
    current: usize,
    period: usize,
    prefs: &'a Preferences,
}

impl Report<'_> {
    fn comparison(&self, metric: usize) -> String {
        let window = &self.windows[self.current];
        let count = window.counts[metric];
        let own = count != window.logged;
        let Some(now) = window.averages[metric] else {
            return if own {
                format!("{} logged, {MIN_LOGGED_DAYS} needed", days(count))
            } else {
                String::new()
            };
        };
        let basis = if own {
            format!("From {} logged", days(count))
        } else {
            String::new()
        };
        let Some(then) = self
            .current
            .checked_sub(1)
            .and_then(|idx| self.windows[idx].averages[metric])
        else {
            return basis;
        };
        let before = format_average(metric, then, self.prefs);
        let same = before == format_average(metric, now, self.prefs);
        let trend = direction(now, then);
        let unit = if self.period == 7 { "week" } else { "month" };
        let change = if same || trend == "Steady" {
            format!("About the same as the {unit} before")
        } else {
            format!("{trend} from {before} the {unit} before")
        };
        if own {
            format!("{change}. {basis}.")
        } else {
            change
        }
    }

    fn row(&self, p: Paint, metric: usize, kind: Kind) -> El {
        let value = self.windows[self.current].averages[metric];
        let state = |v| {
            let amount = format_average(metric, v, self.prefs);
            match metric {
                2 => format!("{amount} each"),
                4 => amount,
                _ => format!("{amount} a day"),
            }
        };
        let (amount, size, weight, ink) = if let Some(value) = value {
            (state(value), 20., 500., p.fg)
        } else {
            let known = self.windows[..self.current]
                .iter()
                .rev()
                .find_map(|w| w.averages[metric]);
            let message = known.map_or_else(
                || "Not enough days yet".into(),
                |v| format!("{} when last logged", state(v)),
            );
            (message, 16., 400., p.ink)
        };
        let mut reading = col()
            .gap(2.)
            .child(p.help(METRICS[metric]).min_h(20. * p.scale))
            .child(
                text(amount)
                    .font(
                        TextStyle::new(size * p.scale, weight)
                            .lh(28. * p.scale)
                            .features("'tnum' 1"),
                    )
                    .color(ink)
                    .wrap_anywhere(),
            );
        let note = self.comparison(metric);
        if !note.is_empty() {
            reading = reading.child(
                text(note)
                    .font(TextStyle::new(12. * p.scale, 400.).lh(20. * p.scale))
                    .color(p.subtle)
                    .wrap(),
            );
        }
        let mut row = line()
            .key(METRICS[metric])
            .role("listitem")
            .py(14.)
            .gap(16.)
            .child(reading.w(0.).grow(1.));
        if let Some(chart) = self.sparkline(p, metric, kind) {
            row = row.child(chart);
        }
        row
    }

    fn group(
        &self,
        p: Paint,
        title: &str,
        kind: Kind,
        metrics: std::ops::Range<usize>,
    ) -> Option<El> {
        let mut rows = col().w_full().mt(4.).role("list");
        let mut visible = false;
        for metric in metrics {
            if self.windows[self.current].counts[metric] == 0
                && !self.windows.iter().any(|w| w.averages[metric].is_some())
            {
                continue;
            }
            if visible {
                rows = rows.child(p.rule());
            }
            visible = true;
            rows = rows.child(self.row(p, metric, kind));
        }
        visible.then(|| {
            col()
                .key(title)
                .w_full()
                .child(
                    line()
                        .min_h(24.)
                        .child(glyph_icon(kind.key(), 16., p.tone(kind).1))
                        .child(
                            p.label(title, 16., 500., p.ink)
                                .shrink()
                                .wrap()
                                .role("heading")
                                .level(3),
                        ),
                )
                .child(rows)
        })
    }

    fn sparkline(&self, p: Paint, metric: usize, kind: Kind) -> Option<El> {
        let mut values = self.windows.iter().filter_map(|w| w.averages[metric]);
        let first = values.next()?;
        let last = values.next_back()?;
        let (low, high) = values.fold((first.min(last), first.max(last)), |(low, high), v| {
            (low.min(v), high.max(v))
        });
        let low = low.min(high / 2.);
        let span = (high - low).max(f64::EPSILON);
        let line = p.tone(kind).1;
        let area = p.colors.event(kind, 200);
        let width = if p.width < 328. { 96. } else { 120. };
        let step = (width - 14.) / (self.windows.len() - 1) as f32;
        let mut shape = Shape::new();
        let mut selected = None;
        let mut labels = Vec::new();
        let mut run = Vec::new();
        for (i, window) in self.windows.iter().enumerate() {
            if let Some(value) = window.averages[metric] {
                let point = [
                    7. + i as f32 * step,
                    8. + 28. * ((high - value) / span) as f32,
                ];
                if i == self.current {
                    selected = Some(point);
                }
                run.push(point);
                labels.push(format!(
                    "{} · {}",
                    window.start.format("%b %-d"),
                    format_average(metric, value, self.prefs)
                ));
            }
            if !run.is_empty() && (window.averages[metric].is_none() || i + 1 == self.windows.len())
            {
                let [x, y] = run[0];
                if run.len() == 1 {
                    shape = shape.rounded_rect([x - 2., y - 2., 4., 4.], 2., line);
                } else {
                    let path = curve(&run);
                    let end = run.last().unwrap()[0];
                    shape = shape
                        .fill_svg_gradient(
                            &format!("{path}L{end} 42L{x} 42Z"),
                            ShapeGradient::vertical(area, area.alpha(0.)),
                        )
                        .stroke_svg(&path, 2., LineCap::Round, line);
                }
                run.clear();
            }
        }
        if let Some([x, y]) = selected {
            shape = shape
                .rounded_rect([x - 5.5, y - 5.5, 11., 11.], 5.5, p.bg)
                .rounded_rect([x - 3.5, y - 3.5, 7., 7.], 3.5, line);
        }
        let period = if self.period == 7 {
            "weeks"
        } else {
            "30-day periods"
        };
        let summary = format!(
            "{}, {} over {} {period}, from {} to {}.",
            METRICS[metric],
            direction(last, first).to_lowercase(),
            labels.len(),
            format_average(metric, first, self.prefs),
            format_average(metric, last, self.prefs)
        );
        Some(
            canvas(shape.view_box(width, 44.))
                .size(width, 44.)
                .role("img")
                .label(summary)
                .description(labels.join(", ")),
        )
    }
}

// Monotone cubic interpolation keeps peaks at the actual observations. Each
// run ends at a missing period so the line never bridges a gap in the log.
fn curve(points: &[[f32; 2]]) -> String {
    let [x, y] = points[0];
    let mut path = format!("M{x} {y}");
    let slopes: Vec<_> = points
        .windows(2)
        .map(|p| (p[1][1] - p[0][1]) / (p[1][0] - p[0][0]))
        .collect();
    let tangent = |index: usize| match (
        index.checked_sub(1).and_then(|i| slopes.get(i)),
        slopes.get(index),
    ) {
        (Some(&a), Some(&b)) if a * b > 0. => 2. * a * b / (a + b),
        (None, Some(&v)) | (Some(&v), None) => v,
        _ => 0.,
    };
    for (i, pair) in points.windows(2).enumerate() {
        let [x, y] = pair[0];
        let [u, v] = pair[1];
        let third = (u - x) / 3.;
        write!(
            &mut path,
            "C{} {} {} {} {u} {v}",
            x + third,
            y + tangent(i) * third,
            u - third,
            v - tangent(i + 1) * third
        )
        .unwrap();
    }
    path
}

pub(super) fn view(s: &State, p: Paint, page: El, events: &[Event]) -> El {
    let Some(baby) = s.baby() else {
        return page;
    };
    let mut page = page.pt(8.).pb(32.).gap(0.);
    let (windows, period) = match averages(events, s.today(), baby.birth_date) {
        Averages::Empty => {
            let detail = format!(
                "After a few days of feeds, sleep and diapers, this is where \
                 you will see what a typical day looks like for {}.",
                baby.name
            );
            return page
                .child(heading(p, "Nothing logged yet"))
                .child(intro(p, detail).mt(8.));
        }
        Averages::Gathering {
            logged,
            period_days,
        } => {
            return page.child(gathering(p, &baby.name, logged, period_days));
        }
        Averages::Ready {
            windows,
            period_days,
        } => (windows, period_days),
    };
    let current = s
        .average
        .unwrap_or(windows.len() - 1)
        .min(windows.len() - 1);
    let report = Report {
        windows: &windows,
        current,
        period,
        prefs: &s.journal.prefs,
    };
    page = page
        .child(heading(p, format!("{}’s typical day", baby.name)))
        .child(intro(p, basis(&windows, period, current)).mt(8.));
    let mut groups = col().w_full().gap(32.).mt(28.);
    for (title, kind, metrics) in [
        ("Feeding", Kind::Feed, 0..3),
        ("Sleep", Kind::Sleep, 3..5),
        ("Diapers", Kind::Diaper, 5..6),
        ("Pumping", Kind::Pump, 6..8),
    ] {
        if let Some(group) = report.group(p, title, kind, metrics) {
            groups = groups.child(group);
        }
    }
    page = page.child(groups);
    if windows.len() > 1 {
        let window = &windows[current];
        let range = format!(
            "{} – {}",
            window.start.format("%b %-d"),
            (window.end - Days::new(1)).format("%b %-d, %Y")
        );
        page = page.child(
            spread()
                .mt(24.)
                .child(
                    p.circle("earlier", "Previous period", "back")
                        .disable_if(current == 0)
                        .on_press(move |s: &mut State| s.average = current.checked_sub(1)),
                )
                .child(p.body(range).shrink().align(Align::Center))
                .child(
                    p.circle("later", "Next period", "next")
                        .disable_if(current + 1 >= windows.len())
                        .on_press(move |s: &mut State| s.average = Some(current + 1)),
                ),
        );
    }
    page
}
