use chrono::{Datelike, Days, Months};
use rune::{El, Tx, col, row};

use super::kit::*;
use crate::{State, app::Page, model::Day, reports::sunday};

pub(super) fn choose_day(s: &mut State, day: Day) {
    s.fields.set("date", day.to_string());
    s.back();
}

pub(super) fn view(s: &State, p: Paint, page: Page) -> El {
    let picker = page == Page::PickDate;
    let month = s.month.with_day(1).unwrap();
    let prev = month - Months::new(1);
    let next = month + Months::new(1);
    let start = sunday(month);
    let mut page = stack();
    let selected = s.fields.date("picked-date", s.today()).ok();
    if picker {
        let current = selected.unwrap_or(s.today());
        let mut buttons = row().gap(8.);
        for (key, label, icon, next) in [
            ("previous-date", "Previous day", "back", current.pred_opt()),
            ("next-date", "Next day", "next", current.succ_opt()),
        ] {
            buttons = buttons.child(
                p.circle(key, label, icon)
                    .disable_if(next.is_none_or(|d| d.year() < 1 || d > s.today()))
                    .on_press(move |s: &mut State| {
                        if let Some(day) = next {
                            s.fields.set("picked-date", day.to_string());
                            s.month = day;
                            s.error = None;
                        }
                    }),
            );
        }
        let input = p.field(s, "picked-date", "Date (YYYY-MM-DD)", "YYYY-MM-DD");
        page = page.child(if p.compact() {
            col()
                .w_full()
                .gap(4.)
                .child(input)
                .child(buttons.self_end())
        } else {
            line()
                .items_end()
                .child(input.w(0.).grow(1.))
                .child(buttons)
        });
    }
    page = page.child(
        spread()
            .child(
                p.button("prev-month", "Previous month")
                    .size(44., 44.)
                    .radius(22.)
                    .child(glyph("back", 16., p.subtle, Stroke::Bold))
                    .disable_if(prev.year() < 1)
                    .on_press(move |s: &mut State| s.month = prev),
            )
            .child(
                p.label(month.format("%B %Y").to_string(), 14., 500., p.ink)
                    .role("heading")
                    .level(2)
                    .shrink()
                    .wrap_anywhere(),
            )
            .child(
                p.button("next-month", "Next month")
                    .size(44., 44.)
                    .radius(22.)
                    .child(glyph("next", 16., p.subtle, Stroke::Bold))
                    .disable_if(next > s.today())
                    .on_press(move |s: &mut State| s.month = next),
            ),
    );
    let mut labels = line().gap(0.).a11y_hidden();
    for name in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] {
        let short = if p.width / p.scale < 224. {
            &name[..1]
        } else {
            name
        };
        labels = labels.child(
            col()
                .w(0.)
                .grow(1.)
                .center()
                .child(p.caps(short, p.weak, 500., 0.6).min_h(16.)),
        );
    }
    let mut calendar = col().w_full().gap(4.).child(labels);
    for week in 0..6 {
        let first = start + Days::new(week * 7);
        let mut days = line().gap(0.).key(first.to_string());
        for n in 0..7 {
            let day = first + Days::new(n);
            let active = if picker {
                Some(day) == selected
            } else {
                first == s.week
            };
            let disabled = day.year() < 1 || day > s.today();
            let today = day == s.today() && !active;
            let ink = if active {
                p.on_accent
            } else if disabled {
                p.border
            } else if today {
                p.accent
            } else if day.month() != month.month() {
                p.weak
            } else {
                p.ink
            };
            let mut date = p
                .button(day.to_string(), day.format("%A, %B %-d, %Y").to_string())
                .w(0.)
                .grow(1.)
                .checked(active)
                .disabled(disabled)
                .radius(if picker { 12. } else { 0. })
                .child(label_day(day, p, today, ink))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    if picker {
                        choose_day(s, day)
                    } else {
                        s.choose_week(day)
                    }
                });
            if active {
                date = date.fill(if disabled {
                    p.primary_fill.alpha(0.4)
                } else {
                    p.primary_fill
                });
            }
            days = days.child(date);
        }
        calendar = calendar.child(days);
    }
    page.child(calendar)
}

fn label_day(day: Day, p: Paint, today: bool, ink: rune::Color) -> El {
    label(
        day.day().to_string(),
        14. * p.scale.sqrt().min(p.width / 203.),
        if today { 700. } else { 400. },
        ink,
    )
    .a11y_hidden()
}
