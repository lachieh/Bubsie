use std::sync::LazyLock;

use chrono::{Datelike, TimeDelta};
use rune::{Align, Color, El, Family, Shape, TextStyle, canvas, col, el, row, text};

use super::kit::*;
use crate::{
    State,
    model::{Day, Details, Event, Feed, Kind, duration},
    reports::Summary,
};

static SHAPES: LazyLock<Vec<String>> = LazyLock::new(|| {
    let shapes: Vec<&str> =
        serde_json::from_str(include_str!("../../../web/src/components/blob-shapes.json"))
            .expect("Bubsie summary shapes");
    shapes.into_iter().map(blob_path).collect()
});

// CSS border-radius lists the horizontal radii first, clockwise from top left.
// If two radii overlap, CSS scales every radius by the same factor.
fn blob_path(shape: &str) -> String {
    let mut radii: [f32; 8] = shape
        .split_whitespace()
        .filter_map(|s| s.strip_suffix('%'))
        .map(|s| s.parse().expect("percentage radius"))
        .collect::<Vec<_>>()
        .try_into()
        .expect("four pairs of radii");
    let [a, b, c, d, e, f, g, h] = radii;
    let extent = 100.0_f32.max(a + b).max(c + d).max(e + h).max(f + g);
    radii.iter_mut().for_each(|r| *r *= 100. / extent);
    let [a, b, c, d, e, f, g, h] = radii;
    format!(
        "M{a} 0H{}A{b} {f} 0 0 1 100 {f}V{}A{c} {g} 0 0 1 {} 100H{d}A{d} {h} 0 0 1 0 {}V{e}A{a} {e} 0 0 1 {a} 0Z",
        100. - b,
        100. - g,
        100. - c,
        100. - h
    )
}

pub fn blob(index: usize, color: Color) -> El {
    canvas(
        Shape::new()
            .fill_svg(&SHAPES[index % SHAPES.len()], color)
            .view_box(100., 100.),
    )
    .absolute(0., 0.)
    .w_full()
    .h_full()
    .a11y_hidden()
}

fn detail(s: &State, e: &Event) -> String {
    let prefs = &s.journal.prefs;
    match &e.details {
        Details::Sleep { .. } => {
            let minutes = (e.end(s.now) - e.started_at).num_minutes();
            if e.running() || minutes < 1 {
                String::new()
            } else {
                format!("slept {}", duration(TimeDelta::minutes(minutes)))
            }
        }
        Details::Feed {
            feed: Feed::Breast { side: Some(side) },
            ..
        } => format!("{} breast", side.label()),
        Details::Diaper {
            wet: true,
            soiled: true,
            ..
        } => "Wet + Soiled".into(),
        _ => {
            let label = super::activity::concise(&e.details);
            match e.details.amount().filter(|ml| *ml > 0) {
                Some(ml) => format!("{} · {label}", prefs.volume(ml)),
                None => label,
            }
        }
    }
}

pub fn daily(
    s: &State,
    p: Paint,
    day: Day,
    totals: &Summary,
    events: Option<&[Event]>,
    compact: bool,
) -> El {
    let bar_width = p.width.min(448.);
    let width = (bar_width - 16.) / 3.;
    let height = width * if compact { 0.75 } else { 8. / 7. };
    let mut bar = line()
        .w(bar_width)
        .self_center()
        .items_start()
        .key("summary")
        .role("group")
        .label(if events.is_some() {
            "Today’s totals"
        } else {
            "Daily totals"
        });
    for (i, kind) in Kind::HOME.into_iter().enumerate() {
        let (bg, ink) = p.tone(kind);
        let value = totals.value(kind, &s.journal.prefs);
        let title = match kind {
            Kind::Feed if totals.fed > 0 || totals.feeds == 0 => "Fed",
            Kind::Feed if totals.feeds == 1 => "Feed",
            Kind::Feed => "Feeds",
            Kind::Diaper if totals.diapers != 1 => "Diapers",
            _ => kind.label(),
        };
        let scale = p.scale.sqrt().min((width / 76.).max(1.));
        let size = (if compact { 20. } else { 24. }) * scale;
        let mut spoken = format!(
            "{title}, {}",
            if value == "—" { "None yet" } else { &value }
        );
        let mut content = col()
            .w_full()
            .items_center()
            .a11y_hidden()
            .child(
                text(value)
                    .font(
                        TextStyle::new(size, 400.)
                            .family(Family::Named("Instrument Serif"))
                            .lh(size * 1.25),
                    )
                    .color(p.fg)
                    .max_w(width - 8.)
                    .align(Align::Center)
                    .wrap(),
            )
            .child(p.caps(title, p.muted, 500., 0.6));
        if let Some(e) = events.and_then(|rows| {
            rows.iter()
                .find(|e| e.kind() == kind && e.started_at <= s.now)
        }) {
            let age = e.recency(s.now).to_lowercase();
            let detail = detail(s, e);
            spoken.push_str(&format!(". {age}"));
            let mut age_line = row().center().mt(6.).gap(4.).max_w(width - 8.);
            if e.running() {
                age_line = age_line.child(el().size(6., 6.).radius(3.).fill(ink));
            }
            content = content.child(
                age_line.child(
                    text(age)
                        .font(TextStyle::new(13. * scale, 500.).lh(16.25 * scale))
                        .color(p.ink)
                        .align(Align::Center)
                        .shrink()
                        .wrap(),
                ),
            );
            if !detail.is_empty() {
                spoken.push_str(&format!(", {detail}"));
                content = content.child(
                    text(detail)
                        .font(TextStyle::new(12. * scale, 400.).lh(15. * scale))
                        .color(p.muted)
                        .align(Align::Center)
                        .max_w(width - 12.)
                        .wrap()
                        .mt(2.),
                );
            }
        }
        bar = bar.child(
            col()
                .key(kind.key())
                .w(width)
                .min_h(height)
                .center()
                .py(8.)
                .role("group")
                .label(spoken)
                .child(blob(day.day() as usize + i, bg))
                .child(content),
        );
    }
    bar
}
