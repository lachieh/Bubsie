use chrono::Days;
use rune::{Align, El, col, row};

use super::{kit::*, summary, timeline::log_list};
use crate::{
    State,
    app::{History, Page},
    model::{Day, Event, count_label, day_label, duration, local_day},
    reports::Summary,
};

pub fn tabs(s: &State, p: Paint) -> El {
    let mut tabs = line()
        .key("history-tabs")
        .w(p.width)
        .role("navigation")
        .label("History views")
        .padding(4.)
        .gap(4.)
        .radius(12.)
        .fill(p.soft)
        .flex_wrap();
    for (tab, name) in [
        (History::List, "List"),
        (History::Days, "Days"),
        (History::Week, "Week"),
        (History::Averages, "Averages"),
    ] {
        let active = s.history == tab;
        let mut control = p
            .button(name, name)
            .checked(active)
            .w(0.)
            .grow(1.)
            .min_w(if name == "Averages" { 79. } else { 52. } * p.scale.sqrt())
            .radius(8.)
            .child(
                label(
                    name,
                    14. * p.scale.sqrt(),
                    if active { 600. } else { 500. },
                    if active { p.on_accent } else { p.weak },
                )
                .a11y_hidden(),
            )
            .on_press(move |s: &mut State| s.history_tab(tab));
        if active {
            control = control.fill(p.primary_fill);
        }
        tabs = tabs.child(control);
    }
    tabs
}

pub fn history(s: &State, p: Paint, height: f32) -> El {
    let mut page = stack();
    if matches!(s.history, History::List | History::Days) {
        page = page.gap(0.).child(
            p.button("add-past", "Add past entry")
                .self_center()
                .w(p.width)
                .mb(12.)
                .min_h(46.)
                .px(16.)
                .py(12.)
                .border(1., p.line)
                .border_dash(3., 3.)
                .child(glyph("plus", 16., p.subtle, Stroke::Bold))
                .child(
                    p.label("Add past entry", 14., 500., p.subtle)
                        .shrink()
                        .wrap()
                        .a11y_hidden(),
                )
                .disable_if(!s.ready())
                .on_press(State::add_entry),
        );
    }
    if s.history == History::Week {
        page = page.gap(0.).child(super::week::navigation(s, p));
    }
    let range = matches!(s.history, History::Week | History::Averages) || s.day.is_some();
    if range && s.read_failed {
        page = page
            .child(p.help("Couldn’t refresh this period.").key("read-error"))
            .child(p.link("reload", "Try again").on_press(State::fetch_range));
    }
    if range && s.range.is_none() && (s.reading || s.read_failed) {
        if s.reading {
            page = page.child(p.help("Loading history…").key("loading").role("status"));
        }
        return page;
    }
    if !range && !s.has_recent() {
        return page.child(p.help("Loading history…").key("loading").role("status"));
    }
    let events = if range { s.period_events() } else { s.events() };
    match s.history {
        History::List => list(s, p, page, &events),
        History::Days => days(s, p, page, &events),
        History::Week => super::week::view(s, p, page, &events, height),
        History::Averages => super::averages::view(s, p, page, &events),
    }
}

fn empty(p: Paint) -> El {
    col()
        .w(p.width)
        .self_center()
        .items_center()
        .py(40.)
        .px(8.)
        .child(illustration(p, false).mb(16.))
        .child(
            p.label(
                "Nothing logged yet. Tap Feed, Sleep or Diaper on Home when it happens.",
                14.,
                400.,
                p.subtle,
            )
            .wrap()
            .align(Align::Center),
        )
        .child(
            p.link("go-home", "Go to Home")
                .mt(12.)
                .on_press(|s: &mut State| s.tab(Page::Home)),
        )
}

fn day_heading(s: &State, p: Paint, day: Day) -> El {
    let name = day_label(day, s.today());
    p.caps(&name, p.weak, 500., 0.6)
        .label(name)
        .ml(16.)
        .mb(4.)
        .role("heading")
        .level(2)
}

fn day_details(s: &State, summary: &Summary) -> String {
    if summary.entries == 0 {
        return "Nothing logged".to_owned();
    }
    let mut details = Vec::new();
    if summary.feeds > 0 {
        details.push(count_label(summary.feeds, "feed", "feeds"));
        if summary.fed > 0 {
            details.push(s.journal.prefs.volume(summary.fed));
        }
    }
    if !summary.sleep.is_zero() {
        details.push(format!("{} sleep", duration(summary.sleep)));
    }
    if summary.diapers > 0 {
        details.push(count_label(summary.diapers, "diaper", "diapers"));
    }
    if summary.pumps > 0 {
        details.push(count_label(summary.pumps, "pump", "pumps"));
        if summary.pumped > 0 {
            details.push(format!("{} pumped", s.journal.prefs.volume(summary.pumped)));
        }
    }
    if details.is_empty() {
        return count_label(summary.entries, "entry", "entries");
    }
    details.join(" · ")
}

fn list(s: &State, p: Paint, mut page: El, events: &[Event]) -> El {
    if let Some(day) = s.day {
        page = page
            .child(
                p.button("all-days", "All days")
                    .self_start()
                    .ml(8.)
                    .mb(4.)
                    .px(8.)
                    .gap(4.)
                    .child(glyph("back", 16., p.subtle, Stroke::Bold))
                    .child(p.label("All days", 14., 500., p.subtle).a11y_hidden())
                    .on_press(|s: &mut State| s.history_tab(History::List)),
            )
            .child(day_heading(s, p, day));
        if events.is_empty() {
            return page.child(p.help("Nothing logged on this day."));
        }
        return page.child(log_list(s, p, events));
    }
    if events.is_empty() {
        return page.child(empty(p));
    }
    for group in events.chunk_by(|a, b| local_day(a.started_at) == local_day(b.started_at)) {
        let date = local_day(group[0].started_at);
        page = page.child(
            col()
                .key(date.to_string())
                .w_full()
                .mb(16.)
                .child(day_heading(s, p, date))
                .child(log_list(s, p, group)),
        );
    }
    page
}

fn days(s: &State, p: Paint, mut page: El, events: &[Event]) -> El {
    if events.is_empty() {
        return page.child(empty(p));
    }
    let covered = if events.len() < 100 {
        14
    } else {
        (s.today() - local_day(events.last().unwrap().started_at))
            .num_days()
            .clamp(1, 14) as u64
    };
    let mut shown = 0;
    for index in 0..covered {
        let day = s.today() - Days::new(index);
        let summary = Summary::day(day, events, s.now);
        if summary.entries == 0 && index != 0 {
            continue;
        }
        shown += 1;
        let date = day_label(day, s.today());
        let title = format!("{date}, {}", day_details(s, &summary));
        let heading = if index > 1 {
            day.format("%A, %b %-d").to_string()
        } else {
            date
        };
        let mut content = col()
            .w_full()
            .gap(8.)
            .a11y_hidden()
            .child(
                spread()
                    .px(8.)
                    .flex_wrap()
                    .child(p.caps(&heading, p.subtle, 500., 1.2).wrap())
                    .child(
                        row()
                            .center_y()
                            .gap(4.)
                            .child(p.label("Entries", 12., 400., p.subtle))
                            .child(glyph("next", 14., p.subtle, Stroke::Bold)),
                    ),
            )
            .child(summary::daily(s, p, day, &summary, None, true));
        if summary.pumps > 0 {
            content = content.child(
                p.label(
                    count_label(summary.pumps, "pump session", "pump sessions"),
                    12.,
                    400.,
                    p.subtle,
                )
                .ml(8.),
            );
        }
        page = page.child(
            p.button(day.to_string(), title)
                .w_full()
                .py(8.)
                .mb(8.)
                .radius(16.)
                .child(content)
                .on_press(move |s: &mut State| s.select_date(day)),
        );
    }
    let caption = if shown == 1 {
        "Showing today".into()
    } else if shown == covered {
        format!("Showing the last {covered} days")
    } else {
        format!("Showing {shown} days with entries from the last {covered}")
    };
    page.child(
        p.label(caption, 12., 400., p.weak)
            .wrap()
            .align(Align::Center)
            .mt(8.),
    )
}
