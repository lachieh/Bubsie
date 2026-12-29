use rune::{El, Tx, col, row};

use super::{kit::*, slider};
use crate::{
    State,
    app::{AmountDraft, Page, Prompt},
    forms::{Edge, When},
    model::{Details, Event, Feed, Kind, clock},
};

// Revealing the caret should also reveal the two rows of controls below the field.
pub(super) const REVEAL_BELOW: f32 = 16. + 12. + 52. + 12. + 48. + 8.;

pub(super) fn finished_feed(s: &State, p: Paint) -> El {
    let label = match s.entry.start {
        When::Ago(0) => "How much?".into(),
        _ => s.entry.time(Edge::Start, &s.fields, s.now).map_or_else(
            |_| "How much?".into(),
            |at| format!("How much? Logged at {}.", clock(at)),
        ),
    };
    input(s, p, Prompt::FinishedFeed, &label, Kind::Feed, &s.events())
}

pub(super) fn pending(s: &State, p: Paint, kind: Kind, events: &[Event], page: Page) -> Option<El> {
    let id = s.awaiting_amount(kind, events)?;
    let event = events.iter().find(|event| event.id == id)?;
    let label = match &event.details {
        Details::Pump { .. } if page == Page::Pump => "How much did you pump?",
        Details::Pump { .. } => "Amount pumped",
        Details::Feed {
            feed: Feed::Formula { .. },
            ..
        } => "Formula amount",
        _ => "Bottle amount",
    };
    let station = page == Page::Station;
    let inset = if station && p.width < 200. {
        9.
    } else if station {
        18.
    } else {
        17.
    };
    let inside = Paint {
        width: p.width - 2. * inset,
        ..p
    };
    let mut panel = p
        .card()
        .key(format!("amount-{id}"))
        .w(p.width)
        .padding(inset)
        .justify_center();
    if station {
        panel = panel.radius(24.).border(2., p.line);
    }
    Some(panel.child(input(
        s,
        inside,
        Prompt::Timer(kind, id),
        label,
        kind,
        events,
    )))
}

fn input(s: &State, p: Paint, key: Prompt, label: &str, kind: Kind, events: &[Event]) -> El {
    let suggestion;
    let draft = match s.draft(key) {
        Some(d) => d,
        None => {
            suggestion = AmountDraft::new(&s.journal.prefs, kind, events);
            &suggestion
        }
    };
    let mut units = row()
        .gap(2.)
        .padding(3.)
        .radius(12.)
        .border(1., p.border)
        .role("group")
        .label("Unit");
    for (oz, unit, name) in [(true, "oz", "ounces"), (false, "ml", "millilitres")] {
        let selected = draft.prefs.ounces == oz;
        let mut button = p
            .button(unit, name)
            .checked(selected)
            .radius(8.)
            .min_w(44.)
            .px(if p.width < 200. { 4. } else { 12. })
            .child(
                p.label(
                    unit,
                    14.,
                    if selected { 600. } else { 500. },
                    if selected { p.on_accent } else { p.muted },
                )
                .a11y_hidden(),
            );
        if selected {
            button = button.fill(p.primary_fill);
        }
        units = units.child(button.on_press(move |s: &mut State| {
            s.error = s.draft_mut(key).volume_unit(oz).err().map(str::to_owned);
        }));
    }
    let (skip, save) = match key {
        Prompt::FinishedFeed => ("Skip amount", "Save feed"),
        Prompt::Timer(..) => ("Skip", "Save"),
    };
    let enabled = matches!(draft.fields.amount(&draft.prefs), Ok(Some(_)));
    let skip = p
        .button("skip", skip)
        .min_h(48.)
        .border(1., p.border)
        .child(
            p.label(skip, 14., 500., p.ink)
                .wrap()
                .shrink()
                .a11y_hidden(),
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.complete_amount(key, true);
        });
    let save = p
        .button("save-amount", save)
        .min_h(48.)
        .fill(if enabled { p.primary_fill } else { p.line })
        .child(
            p.label(
                save,
                16.,
                600.,
                if enabled { p.on_accent } else { p.subtle },
            )
            .shrink()
            .wrap()
            .a11y_hidden(),
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.complete_amount(key, false);
            if s.error.is_none() {
                s.feedback(tx);
            }
        })
        .disabled(!enabled);
    let actions = if p.width / p.scale < 146. {
        col()
            .gap(8.)
            .w_full()
            .child(skip.w_full())
            .child(save.w_full())
    } else {
        line().child(skip.w(0.).grow(1.)).child(save.w(0.).grow(2.))
    };
    col()
        .w_full()
        .items_start()
        .gap(12.)
        .child(slider::amount(s, p, Some((key, draft)), label))
        .child(units)
        .child(actions)
}
