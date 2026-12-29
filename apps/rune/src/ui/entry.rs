use rune::{El, Tx, col, row};

use super::{amount, kit::*, slider};
use crate::{
    State,
    app::Page,
    forms::Edge,
    model::{Details, Feed, Kind, Side},
};

pub(super) fn form(s: &State, p: Paint) -> El {
    let entry = &s.entry;
    if entry.quick {
        return quick(s, p);
    }
    let kind = entry.details.kind();
    let mut form = stack().gap(20.);
    if entry.original.is_none() {
        let mut types = chips();
        for option in [
            Kind::Feed,
            Kind::Pump,
            Kind::Diaper,
            Kind::Sleep,
            Kind::Note,
        ] {
            types = types.child(
                p.chip(option.key(), option.label(), kind == option)
                    .on_press(move |s: &mut State| s.change_kind(option)),
            );
        }
        form = form.child(group(p, "Type", types));
    }
    form = form.child(details(s, p));
    if entry.details.takes_amount() {
        form = form.child(slider::amount(s, p, None, "Amount"));
    }
    if entry.details.instant() {
        form = form.child(slider::time(s, p, entry.instant_edge(), "Time"));
    } else {
        form = form.child(slider::time(s, p, Edge::Start, "Started"));
        let mut end =
            col()
                .items_start()
                .w_full()
                .gap(8.)
                .child(slider::time(s, p, Edge::End, "Ended"));
        if entry.original.as_ref().is_none_or(|event| event.running()) {
            end = end.child(
                p.check_chip("running", "Still going", entry.running)
                    .on_press(|s: &mut State| {
                        s.entry.running = !s.entry.running;
                        s.entry.end_picker = false;
                        s.set_when(Edge::End, crate::forms::When::Ago(0));
                    }),
            );
        }
        form = form.child(end);
    }
    if kind != Kind::Note {
        form = form.child(p.field(s, "notes", "Notes (optional)", "Anything to remember?"));
    }
    form
}

pub(super) fn sync_status(s: &State, p: Paint, page: Page) -> Option<El> {
    if page != Page::Entry || s.entry.quick {
        return None;
    }
    let event = s.entry.original.as_ref()?;
    let status = match s.journal.pending(event.id) {
        None => "Synced",
        Some(_) if s.journal.blocked(event.id) => "Sync conflict",
        Some(op) if op.error.is_some() => "Not saved",
        Some(_) => "Pending sync",
    };
    Some(p.small(status).role("status").wrap().shrink())
}

fn chips() -> El {
    row().w_full().gap(8.).flex_wrap()
}

fn group(p: Paint, name: &str, items: El) -> El {
    col()
        .w_full()
        .gap(8.)
        .role("group")
        .label(name)
        .child(p.legend(name).a11y_hidden())
        .child(items)
}

fn sides(p: Paint, side: Option<Side>) -> El {
    let mut items = chips();
    for which in [Side::Left, Side::Right, Side::Both] {
        items = items.child(
            p.chip(which.label(), which.label(), side == Some(which))
                .on_press(move |s: &mut State| s.set_side(which)),
        );
    }
    group(p, "Side", items)
}

const LOCATIONS: [(&str, &str); 4] = [
    ("crib", "Crib"),
    ("bassinet", "Bassinet"),
    ("held", "Held"),
    ("carrier", "Carrier"),
];

fn details(s: &State, p: Paint) -> El {
    match &s.entry.details {
        Details::Note { .. } => p.field(s, "notes", "Note", ""),
        Details::Pump { side, .. } => sides(p, Some(*side)),
        Details::Feed { feed, .. } => {
            let mut methods = chips();
            for (name, option) in [
                (
                    "Breast",
                    Feed::Breast {
                        side: Some(Side::Left),
                    },
                ),
                ("Bottle", Feed::Bottle { amount_ml: None }),
                ("Formula", Feed::Formula { amount_ml: None }),
                ("Solid", Feed::Solid { food_desc: None }),
            ] {
                let selected = std::mem::discriminant(feed) == std::mem::discriminant(&option);
                methods =
                    methods.child(p.chip(name, name, selected).on_press(move |s: &mut State| {
                        if !selected {
                            s.set_feed(option.clone())
                        }
                    }));
            }
            let mut fields = stack().gap(20.).child(group(p, "Method", methods));
            if let Feed::Breast { side } = feed {
                fields = fields.child(sides(p, *side));
            }
            if let Feed::Solid { .. } = feed {
                fields = fields.child(p.field(s, "food", "Food", "What did they eat?"));
            }
            fields
        }
        Details::Sleep { location, .. } => {
            let mut locations = chips();
            for (value, name) in LOCATIONS {
                locations = locations.child(
                    p.chip(value, name, location.as_deref() == Some(value))
                        .on_press(move |s: &mut State| {
                            if let Details::Sleep { location, .. } = &mut s.entry.details {
                                *location = Some(value.into());
                            }
                        }),
                );
            }
            group(p, "Where", locations)
        }
        Details::Diaper { wet, soiled, .. } => {
            let items = chips()
                .child(p.check_chip("wet", "Wet", *wet).on_press(|s: &mut State| {
                    if let Details::Diaper { wet, .. } = &mut s.entry.details {
                        *wet = !*wet;
                    }
                }))
                .child(
                    p.check_chip("soiled", "Soiled", *soiled)
                        .on_press(|s: &mut State| {
                            if let Details::Diaper { soiled, color, .. } = &mut s.entry.details {
                                *soiled = !*soiled;
                                if !*soiled {
                                    *color = None;
                                }
                            }
                        }),
                );
            group(p, "What was in it", items)
        }
    }
}

fn variants(kind: Kind) -> Vec<(&'static str, Details)> {
    match kind {
        Kind::Feed => [
            (
                "Breast · Left",
                Feed::Breast {
                    side: Some(Side::Left),
                },
            ),
            (
                "Breast · Right",
                Feed::Breast {
                    side: Some(Side::Right),
                },
            ),
            ("Bottle", Feed::Bottle { amount_ml: None }),
            ("Formula", Feed::Formula { amount_ml: None }),
            ("Solid", Feed::Solid { food_desc: None }),
        ]
        .map(|(label, feed)| (label, Details::Feed { feed, notes: None }))
        .into(),
        Kind::Sleep => LOCATIONS
            .map(|(location, label)| {
                (
                    label,
                    Details::Sleep {
                        location: Some(location.into()),
                        quality: None,
                        notes: None,
                    },
                )
            })
            .into(),
        Kind::Diaper => [
            ("Wet", true, false),
            ("Soiled", false, true),
            ("Wet + Soiled", true, true),
        ]
        .map(|(label, wet, soiled)| {
            (
                label,
                Details::Diaper {
                    wet,
                    soiled,
                    color: None,
                    notes: None,
                },
            )
        })
        .into(),
        Kind::Pump => [
            ("Both sides", Side::Both),
            ("Left", Side::Left),
            ("Right", Side::Right),
        ]
        .map(|(label, side)| {
            (
                label,
                Details::Pump {
                    side,
                    amount_ml: None,
                    notes: None,
                },
            )
        })
        .into(),
        Kind::Note => vec![],
    }
}

fn quick(s: &State, p: Paint) -> El {
    let entry = &s.entry;
    let kind = entry.details.kind();
    if entry.asking_amount() {
        return amount::finished_feed(s, p);
    }
    let mut options = col().w_full().items_center();
    if kind == Kind::Note {
        options = options.child(details(s, p));
    }
    for (label, variant) in variants(kind) {
        let selected = variant == entry.details;
        let mut item = p
            .button(label, label)
            .w_full()
            .min_h(56.)
            .radius(0.)
            .px(20.)
            .justify_start()
            .checked(selected)
            .child(
                p.label(
                    label,
                    16.,
                    if selected { 600. } else { 400. },
                    if selected { p.fg } else { p.ink },
                )
                .shrink()
                .wrap()
                .a11y_hidden(),
            );
        if selected {
            item = item
                .fill(p.soft)
                .child(spacer())
                .child(glyph_icon("check", 20., p.accent));
        }
        options =
            options.child(item.on_press(move |s: &mut State| s.choose_variant(variant.clone())));
    }
    let label = match kind {
        Kind::Diaper => "Changed",
        Kind::Note => "Logged",
        Kind::Sleep => "Fell asleep",
        _ => "Started",
    };
    options.child(slider::time(s, p, Edge::Start, label).w(p.width).mt(16.))
}

fn save(s: &mut State, tx: &mut Tx) {
    s.save_entry();
    if s.page != Page::Entry {
        tx.blur();
        s.feedback(tx);
    }
}

pub(super) fn actions(s: &State, p: Paint) -> El {
    let entry = &s.entry;
    let mut actions = line().gap(12.);
    let mut submit = "Add";
    if entry.quick {
        actions = actions.gap(8.);
        if entry.details.kind() == Kind::Feed && !entry.details.instant() {
            actions = actions.child(
                p.button("finished", "Already finished")
                    .border(1., p.border)
                    .px(13.)
                    .child(
                        p.label("Already finished", 14., 500., p.ink)
                            .wrap()
                            .shrink()
                            .a11y_hidden(),
                    )
                    .w(0.)
                    .grow(1.)
                    .min_h(52.)
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.entry.running = false;
                        if !s.entry.details.takes_amount() {
                            save(s, tx);
                        }
                    }),
            );
        }
        submit = match entry.details.kind() {
            Kind::Feed if entry.details.instant() => "Log feed",
            Kind::Diaper => "Log diaper",
            Kind::Note => "Log note",
            _ => "Start timer",
        };
    } else if entry.original.is_some() {
        actions = actions.child(super::editor::delete_button(s, p, "Delete").w(0.).grow(1.));
        submit = "Save";
    }
    actions.child(
        p.button("save-entry", submit)
            .w(0.)
            .grow(1.)
            .px(12.)
            .min_h(if entry.quick { 52. } else { 48. })
            .fill(p.primary_fill)
            .child(
                p.label(
                    submit,
                    if entry.quick { 16. } else { 14. },
                    600.,
                    p.on_accent,
                )
                .wrap()
                .shrink()
                .a11y_hidden(),
            )
            .on_press(save),
    )
}
