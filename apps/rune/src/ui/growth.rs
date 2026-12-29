use chrono::Days;
use rune::{El, LiveRegion, TextStyle, col, el, row, text};

use super::{charts, editor::unit_switch, kit::*};
use crate::{
    State,
    model::{Baby, Measurement, growth_age, measurement_day},
    reports::{Metric, Reference, growth_position, percentile},
};

fn tabs(s: &State, p: Paint) -> El {
    let mut tabs = line()
        .gap(4.)
        .padding(4.)
        .radius(16.)
        .fill(p.colors.get("surface-sunken"))
        .role("group")
        .label("Measurement to chart");
    for metric in Metric::ALL {
        let name = metric.name();
        let selected = s.metric == metric;
        let mut button = p
            .button(name, name)
            .checked(selected)
            .w(0.)
            .grow(1.)
            .child(
                label(
                    name,
                    14. * p.scale.sqrt(),
                    if selected { 600. } else { 500. },
                    if selected { p.fg } else { p.muted },
                )
                .a11y_hidden(),
            )
            .on_press(move |s: &mut State| {
                s.metric = metric;
                s.point = None;
            });
        if selected {
            button = button
                .fill(p.panel)
                .shadow(1., 2., rune::Color::srgb(0).alpha(0.09));
        }
        tabs = tabs.child(button);
    }
    tabs
}

fn readout(
    s: &State,
    p: Paint,
    baby: &Baby,
    point: Option<(i64, i32)>,
    reference: Option<&[Reference]>,
    sex: &str,
) -> (El, String) {
    let mut data = col()
        .w_full()
        .items_start()
        .key("growth-readout")
        .mt(20.)
        .live_region(LiveRegion::Polite);
    if reference.is_some() {
        data = data.min_h(76.);
    }
    let Some((day, value)) = point else {
        let noun = match s.metric {
            Metric::Head => "head circumference",
            Metric::Length => "length",
            Metric::Weight => "weight",
        };
        let message = if reference.is_some() {
            format!(
                "Add one after a check-up to see where {} sits in the typical range for {sex}.",
                baby.name
            )
        } else {
            format!("Add one after a check-up to start {}'s chart.", baby.name)
        };
        return (
            data.child(illustration(p, true).mb(12.))
                .child(
                    p.label(format!("No {noun} recorded yet"), 16., 600., p.fg)
                        .min_h(24.)
                        .wrap(),
                )
                .child(p.help(message).mt(4.).min_h(20.)),
            String::new(),
        );
    };
    let date = baby.birth_date + Days::new(day as u64);
    let amount = s.metric.format(value, &s.journal.prefs);
    let when = if day == 0
        && s.metric == Metric::Weight
        && baby.birth_weight_g == Some(value)
        && !s
            .measurements()
            .iter()
            .any(|m| measurement_day(m.measured_at) <= baby.birth_date && m.weight_g.is_some())
    {
        format!("Birth weight, {}", date.format("%b %-d, %Y"))
    } else {
        format!("{}, {}", date.format("%b %-d, %Y"), growth_age(day))
    };
    let mut spoken = format!("{when} · {amount}");
    data = data.child(
        row()
            .items_end()
            .gap(10.)
            .flex_wrap()
            .w_full()
            .child(
                text(amount)
                    .font(
                        TextStyle::new(24. * p.scale, 600.)
                            .lh(32. * p.scale)
                            .features("'tnum' 1"),
                    )
                    .color(p.fg)
                    .wrap(),
            )
            .child(p.help(&when).max_w(p.width).mb(3.).wrap()),
    );
    if let Some(table) = reference
        && let Some(sentence) = growth_position(table, (day, value), sex)
    {
        if let Some(rank) = percentile(table, (day, value)) {
            spoken.push_str(&format!(" · {rank}"));
        }
        data = data.child(
            text(sentence)
                .font(TextStyle::new(14. * p.scale, 400.).lh(20. * p.scale))
                .color(p.muted)
                .wrap()
                .mt(4.),
        );
    }
    (data, spoken)
}

fn legend(p: Paint, name: &str, sex: Option<&str>, has_points: bool) -> El {
    let Some(sex) = sex else {
        return text(format!("The WHO typical range is published for boys and for girls. To see it here, choose one in {name}’s profile in Settings."))
            .font(TextStyle::new(12. * p.scale,400.).lh(16. * p.scale)).color(p.muted).wrap_anywhere();
    };
    let key = |title: &str, h, color| {
        row()
            .center_y()
            .gap(8.)
            .max_w(p.width)
            .child(el().size(20., h).radius(3.).fill(color).a11y_hidden())
            .child(
                p.label(title, 12., 400., p.muted)
                    .wrap_anywhere()
                    .min_h(16.)
                    .shrink(),
            )
    };
    let mut labels = row()
        .w_full()
        .flex_wrap()
        .gap(4.)
        .child(
            key(
                &format!("Typical range for {sex} (WHO)"),
                12.,
                p.colors.get("primary-200").alpha(0.6),
            )
            .mr(16.),
        )
        .child(key("Middle of the range", 1., p.colors.get("primary-400")).mr(16.));
    if has_points {
        labels = labels.child(key(name, 2., p.fg));
    }
    labels
}

pub(super) fn view(s: &State, p: Paint) -> El {
    let Some(baby) = s.baby() else {
        return p.help("Choose a baby to see growth.");
    };
    let mut page = col().w_full().pt(4.).pb(24.).child(tabs(s, p));
    let loaded = s.journal.growth.contains_key(&baby.id);
    if s.growth_failed.contains(&baby.id) {
        let id = baby.id;
        page = page
            .child(
                p.help("Couldn’t refresh measurements.")
                    .mt(16.)
                    .key("growth-error")
                    .role("status"),
            )
            .child(
                p.link("retry-growth", "Try again")
                    .on_press(move |s: &mut State| {
                        s.growth_failed.remove(&id);
                        s.enqueue(crate::api::Request::Growth(id));
                    }),
            );
        if !loaded {
            return page;
        }
    } else if !loaded {
        return page.child(
            p.help("Loading measurements…")
                .key("loading-growth")
                .role("status")
                .mt(16.),
        );
    }
    let measurements = s.measurements();
    let points = s.metric.points(baby, measurements);
    let reference = s.metric.reference(baby);
    let sex = if baby.gender.as_deref() == Some("male") {
        "boys"
    } else {
        "girls"
    };
    let index = points
        .len()
        .checked_sub(1)
        .map(|last| s.point.unwrap_or(last).min(last));
    let (display, spoken) = readout(s, p, baby, index.map(|i| points[i]), reference, sex);
    page = page.child(display);
    if reference.is_some() || !points.is_empty() {
        page = page.child(
            charts::chart(s, p, &points, reference, index.map(|i| (i, spoken)))
                .key("growth-chart")
                .mt(12.),
        );
    }
    page = page.child(
        legend(p, &baby.name, reference.map(|_| sex), !points.is_empty())
            .key("growth-caption")
            .mt(12.),
    );
    let birth = baby.birth_weight_g.filter(|w| *w > 0);
    let has_any = !measurements.is_empty() || birth.is_some();
    let color = if has_any { p.ink } else { p.on_accent };
    let mut add = p
        .button("add-measurement", "Add measurement")
        .w_full()
        .mt(24.)
        .min_h(48.)
        .child(glyph("plus", 16., color, Stroke::Bold))
        .child(
            p.label("Add measurement", 14., 600., color)
                .wrap()
                .shrink()
                .a11y_hidden(),
        )
        .on_press(|s: &mut State| s.measure(None));
    add = if has_any {
        add.border(1., p.border)
    } else {
        add.fill(p.colors.get("primary-600"))
    };
    page = page.child(add);
    if has_any {
        let mut history = col()
            .w_full()
            .key("growth-measurements")
            .role("list")
            .label("Growth measurements")
            .mt(4.)
            .children(measurements.iter().map(|m| measurement(s, p, baby, m)));
        if let Some(grams) = birth {
            let id = baby.id;
            let weight = Metric::Weight.format(grams, &s.journal.prefs);
            let value = col()
                .gap(2.)
                .child(p.label(&weight, 14., 600., p.fg))
                .child(
                    p.label(
                        format!("Birth weight, from {}’s profile", baby.name),
                        12.,
                        400.,
                        p.subtle,
                    )
                    .wrap_anywhere(),
                );
            history = history.child(
                col().key("birth").role("listitem").child(
                    p.button("edit-baby", "Edit profile")
                        .description(format!("Birth weight · {weight}"))
                        .w_full()
                        .min_h(52.)
                        .px(12.)
                        .py(10.)
                        .child(reading_row(p, baby.birth_date, value).a11y_hidden())
                        .on_press(move |s: &mut State| s.baby_form(Some(id))),
                ),
            );
        }
        page = page
            .child(
                p.label("Measurements", 14., 600., p.fg)
                    .role("heading")
                    .level(2)
                    .key("measurements-heading")
                    .min_h(20.)
                    .mt(36.)
                    .ml(12.),
            )
            .child(history);
    }
    page.child(unit_switch(s, p).key("growth-units").mt(36.).px(12.))
}

fn reading_row(p: Paint, date: crate::model::Day, data: El) -> El {
    let title = p.help(date.format("%b %-d, %Y").to_string());
    if p.width / p.scale < 275. {
        col().w_full().gap(4.).child(title).child(data)
    } else {
        line()
            .gap(12.)
            .child(title.w(96. * p.scale))
            .child(data.w(0.).grow(1.))
    }
}

fn measurement(s: &State, p: Paint, baby: &Baby, item: &Measurement) -> El {
    let id = item.id;
    let date = measurement_day(item.measured_at);
    let days = (date - baby.birth_date).num_days();
    let mut description = vec![growth_age(days)];
    let mut info = col();
    let mut details = row().flex_wrap().gap(12.);
    for metric in Metric::ALL {
        if let Some(v) = metric.value(item) {
            let formatted = metric.format(v, &s.journal.prefs);
            let mut detail = format!("{} {formatted}", metric.name());
            if metric == Metric::Weight {
                info = info.child(p.label(formatted, 14., 600., p.fg).min_h(20.).wrap());
            } else {
                details = details.child(p.help(&detail).min_h(20.));
            }
            if let Some(rank) = metric
                .reference(baby)
                .and_then(|table| percentile(table, (days.max(0), v)))
            {
                detail.push_str(&format!(", {rank}"));
            }
            description.push(detail);
        }
    }
    info = info.child(details);
    if let Some(notes) = &item.notes {
        info = info.child(p.label(notes, 12., 400., p.subtle).wrap_anywhere().mt(2.));
        description.push(notes.clone());
    }
    col().key(id.to_string()).w_full().role("listitem").child(
        p.button(
            format!("measure-{id}"),
            format!("Edit measurement, {}", date.format("%b %-d, %Y")),
        )
        .description(description.join(". "))
        .w_full()
        .min_h(52.)
        .px(12.)
        .py(10.)
        .gap(12.)
        .child(reading_row(p, date, info).a11y_hidden().w(0.).grow(1.))
        .child(glyph("next", 16., p.weak, Stroke::Bold))
        .on_press(move |s: &mut State| s.measure(Some(id))),
    )
}
