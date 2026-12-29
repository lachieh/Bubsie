use super::{entry, kit::*};
use crate::{State, app::Page};
use rune::{Align, El, Tx, col};

pub fn page(s: &State, p: Paint, screen: Page) -> El {
    match screen {
        Page::Entry => entry::form(s, p),
        Page::Baby(_) => baby(s, p),
        Page::Measurement(_) => measurement(s, p),
        _ => unreachable!(),
    }
}

pub(super) fn paired_fields(p: Paint, first: El, second: El, ratio: f32) -> El {
    if p.compact() {
        stack().gap(8.).child(first).child(second)
    } else {
        line()
            .items_end()
            .child(first.w(0.).grow(ratio))
            .child(second.w(0.).grow(1.))
    }
}

pub fn unit_switch(s: &State, p: Paint) -> El {
    let imperial = s.journal.prefs.imperial;
    col()
        .w_full()
        .gap(8.)
        .role("group")
        .label("Height and weight unit")
        .child(p.legend("Units").a11y_hidden())
        .child(
            line()
                .flex_wrap()
                .child(
                    p.chip("metric", "kg and cm", !imperial)
                        .on_press(|s: &mut State| s.measurement_unit(false)),
                )
                .child(
                    p.chip("imperial", "lb and in", imperial)
                        .on_press(|s: &mut State| s.measurement_unit(true)),
                ),
        )
}

fn weight(s: &State, p: Paint, title: &str) -> El {
    if s.journal.prefs.imperial {
        let part = |key: &'static str, name: &str, unit: &str| {
            let width = if p.compact() {
                p.width
            } else {
                (p.width - 12.) / 2.
            };
            let suffix = 12. + 20. * p.scale;
            col()
                .w(width)
                .child(
                    p.input(key, name, "", s.fields.read(key), move |s| s.field(key))
                        .align_y(Align::Center)
                        .pr(suffix),
                )
                .child(
                    p.label(unit, 14., 400., p.weak)
                        .absolute(width - suffix, 0.)
                        .w(suffix - 12.)
                        .h_full()
                        .align(Align::End)
                        .align_y(Align::Center)
                        .a11y_hidden(),
                )
        };
        let inputs = if p.compact() { col() } else { rune::row() };
        col().w_full().gap(6.).child(p.legend(title)).child(
            inputs
                .w_full()
                .gap(12.)
                .child(part("weight", "Pounds (lb)", "lb"))
                .child(part("weightOz", "Ounces (oz)", "oz")),
        )
    } else {
        p.field(s, "weight", &format!("{title} (kg)"), "")
    }
}

pub(super) fn date(s: &State, p: Paint, title: &str) -> El {
    let selected = s.fields.date("date", s.today()).ok();
    let day = selected.unwrap_or(s.today());
    let value = selected.map_or_else(
        || {
            p.short_date
                .replace("%m", "mm")
                .replace("%d", "dd")
                .replace("%Y", "yyyy")
        },
        |date| date.format(p.short_date).to_string(),
    );
    let setup = s.fields.setup.is_some() && title == "Birthday";
    col()
        .w_full()
        .gap(if setup { 4. } else { 6. })
        .child(p.legend(title).a11y_hidden())
        .child(
            p.button("date", title)
                .description(selected.map_or_else(
                    || "Choose a date".to_owned(),
                    |d| d.format("%A, %B %-d, %Y").to_string(),
                ))
                .w_full()
                .min_h((if setup { 26. } else { 24. }) + 24. * p.scale)
                .justify_between()
                .px(if setup { 17. } else { 13. })
                .fill(if setup { p.panel } else { p.bg })
                .border(1., p.line)
                .child(
                    p.label(value, 16., 400., p.fg)
                        .shrink()
                        .wrap()
                        .a11y_hidden(),
                )
                .child(glyph_icon("calendar", 16., p.muted))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    s.month = day;
                    s.fields.set("picked-date", day.to_string());
                    s.open(Page::PickDate);
                }),
        )
}

pub(super) const GENDERS: [(&str, &str); 4] = [
    ("male", "Boy"),
    ("female", "Girl"),
    ("other", "Other"),
    ("", "Prefer not to say"),
];

fn baby(s: &State, p: Paint) -> El {
    let mut genders = line().flex_wrap().role("group").label("Gender");
    for (key, label) in GENDERS {
        genders = genders.child(
            p.chip(label, label, s.fields.get("gender") == key)
                .on_press(move |s: &mut State| s.fields.set("gender", key)),
        );
    }
    stack()
        .gap(20.)
        .child(p.field(s, "name", "Name", "What do you call them?"))
        .child(
            col()
                .w_full()
                .gap(8.)
                .child(p.legend("Gender"))
                .child(genders),
        )
        .child(date(s, p, "Birthday"))
        .child(weight(s, p, "Birth weight"))
}

fn measurement(s: &State, p: Paint) -> El {
    let unit = if s.journal.prefs.imperial { "in" } else { "cm" };
    stack()
        .gap(20.)
        .child(date(s, p, "Date measured"))
        .child(weight(s, p, "Weight"))
        .child(p.field(s, "length", &format!("Length ({unit})"), ""))
        .child(p.field(s, "head", &format!("Head circumference ({unit})"), ""))
        .child(p.bound_field(
            "measurement-notes",
            "Notes (optional)",
            "",
            s.fields.read("notes"),
            |s| s.field("notes"),
        ))
}

pub(super) fn delete_button(s: &State, p: Paint, name: &str) -> El {
    let label = if s.delete_until.is_some() {
        "Tap again to delete"
    } else {
        name
    };
    p.button("delete", label)
        .min_h(48.)
        .px(12.)
        .border(1., p.colors.get("danger-200"))
        .child(
            p.label(label, 14., 500., p.danger)
                .wrap()
                .shrink()
                .a11y_hidden(),
        )
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.delete_current();
            if s.delete_until.is_some() {
                tx.wake_after(std::time::Duration::from_secs(4));
            } else {
                tx.blur();
                s.feedback(tx);
            }
        })
}

fn save_button(p: Paint, key: &str, name: &str) -> El {
    p.button(key, name)
        .w_full()
        .min_h(48.)
        .fill(p.primary_fill)
        .child(
            p.label(name, 14., 600., p.on_accent)
                .wrap()
                .shrink()
                .a11y_hidden(),
        )
}

pub fn footer(s: &State, p: Paint, screen: Page) -> Option<El> {
    let button = match screen {
        Page::Entry if !s.entry.asking_amount() => entry::actions(s, p),
        Page::PickDate => {
            save_button(p, "use-date", "Use date").on_press(|s: &mut State, tx: &mut Tx| {
                tx.blur();
                match s.fields.date("picked-date", s.today()) {
                    Ok(day) => super::calendar::choose_day(s, day),
                    Err(message) => s.warn(message),
                }
            })
        }
        Page::Measurement(id) => {
            let mut actions = col().gap(8.).pb(16.).child(
                save_button(p, "save-measurement", "Save")
                    .fill(p.colors.get("primary-600"))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        tx.blur();
                        s.save_measurement(id);
                    }),
            );
            if id.is_some() {
                actions = actions.child(delete_button(s, p, "Delete measurement").w_full());
            }
            actions
        }
        Page::Baby(id) => save_button(
            p,
            "save-baby",
            if id.is_none() { "Add baby" } else { "Save" },
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.save_baby(id);
        }),
        _ => return None,
    };
    Some(button.disable_if(s.busy()).w(p.width))
}
