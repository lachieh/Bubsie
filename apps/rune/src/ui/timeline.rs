use chrono::TimeDelta;
use rune::{El, Span, TextStyle, col, row, text};

use super::kit::*;
use crate::{
    State,
    model::{Details, Event, Feed, Kind, Preferences, capitalize, clock, duration},
};

pub fn log_list<'a>(s: &State, p: Paint, events: impl IntoIterator<Item = &'a Event>) -> El {
    let mut list = col().w_full().gap(2.).role("list").label("Entries");
    for event in events {
        list = list.child(log_row(s, p, event));
    }
    list
}

fn row_times(p: Paint, event: &Event, compact: bool) -> (String, El) {
    let start = clock(event.started_at);
    let time = |v: &str| {
        text(v.to_owned())
            .font(
                TextStyle::new(12. * p.scale, 400.)
                    .lh(16. * p.scale)
                    .features("'tnum' 1"),
            )
            .color(p.weak)
    };
    let mut times = row()
        .flex_wrap()
        .gap(4. * p.scale)
        .child(time(&start).w(54. * p.scale));
    if !compact {
        times = times.w(112. * p.scale);
    }
    if event.running() {
        return (format!("{start}, in progress"), times.child(time("—")));
    }
    if let Some(end) = event.effective_end()
        && end - event.started_at >= TimeDelta::minutes(1)
        && let end = clock(end)
        && start != end
    {
        return (format!("{start} to {end}"), times.child(time(&end)));
    }
    (start, times)
}

fn detail(event: &Event, prefs: &Preferences) -> String {
    let label = match &event.details {
        Details::Feed { feed, .. } => match feed {
            Feed::Breast { side } => side.map_or_else(
                || "Breast".to_string(),
                |side| format!("Breast, {}", side.label().to_lowercase()),
            ),
            Feed::Solid { food_desc } => food_desc
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map_or_else(
                    || "Solid".to_string(),
                    |food| format!("Solid, {}", food.trim().to_lowercase()),
                ),
            Feed::Formula { .. } => "Formula".into(),
            Feed::Bottle { .. } => "Bottle".into(),
        },
        Details::Sleep { location, .. } => location.as_deref().map_or_else(String::new, capitalize),
        Details::Diaper {
            wet, soiled, color, ..
        } => {
            let kind = match (wet, soiled) {
                (true, true) => "Wet and soiled",
                (_, true) => "Soiled",
                _ => "Wet",
            };
            return color
                .as_deref()
                .filter(|c| !c.trim().is_empty())
                .map_or_else(
                    || kind.to_owned(),
                    |c| format!("{kind}, {}", c.trim().to_lowercase()),
                );
        }
        Details::Pump { side, .. } => side.label().to_owned(),
        Details::Note { text } => return text.trim().into(),
    };
    let mut parts = Vec::new();
    if !label.is_empty() {
        parts.push(label);
    }
    if let Some(ml) = event.details.amount().filter(|v| *v > 0) {
        parts.push(prefs.volume(ml));
    }
    if let Some(end) = event.effective_end() {
        let span = end - event.started_at;
        let minutes = (span.num_seconds() + 30) / 60;
        if minutes >= 60 {
            parts.push(duration(span));
        } else if minutes > 0 {
            parts.push(format!("{minutes} min"));
        }
    }
    parts.join(" · ")
}

fn info(p: Paint, event: &Event, detail: &str, saving: bool) -> El {
    let mut title = event.kind().label().to_owned();
    let mut styles = vec![Span::new(0, title.len()).weight(500.).color(p.ink)];
    if !detail.is_empty() {
        title.push_str(" · ");
        title.push_str(detail);
    }
    for (show, label, color) in [
        (event.running(), "in progress", p.colors.get("primary-400")),
        (saving, "Saving…", p.weak),
    ] {
        if show {
            let start = title.len();
            title.push_str("  ");
            title.push_str(label);
            styles.push(
                Span::new(start, title.len())
                    .size(12. * p.scale)
                    .color(color),
            );
        }
    }
    let mut description = col().gap(2.).child(
        text(title)
            .font(TextStyle::new(14. * p.scale, 400.).lh(20. * p.scale))
            .color(p.subtle)
            .spans(styles)
            .wrap_anywhere(),
    );
    if event.kind() != Kind::Note
        && let Some(note) = event.details.notes().filter(|n| !n.trim().is_empty())
    {
        description = description.child(p.label(note.trim(), 12., 400., p.weak).truncate());
    }
    description
}

fn log_row(s: &State, p: Paint, event: &Event) -> El {
    let id = event.id;
    let kind = event.kind();
    let name = kind.label();
    let compact = p.width / p.scale < 265.;
    let (time, times) = row_times(p, event, compact);
    let detail = detail(event, &s.journal.prefs);
    let pending = s.journal.pending(id);
    let error = pending.and_then(|op| op.error.as_deref());
    let saving = pending.is_some() && error.is_none();
    let mut spoken = format!("Edit {name} at {time}");
    if !detail.is_empty() {
        spoken.push_str(&format!(", {detail}"));
    }
    if kind != Kind::Note
        && let Some(note) = event.details.notes()
    {
        spoken.push_str(&format!(", {note}"));
    }
    if saving {
        spoken.push_str(", Pending");
    } else if s.journal.blocked(id) {
        spoken.push_str(", Sync conflict");
    } else if error.is_some() {
        spoken.push_str(", Not saved");
    }
    let mut description = info(p, event, &detail, saving);
    let mut content = line().gap(12.).a11y_hidden();
    if compact {
        description = col().gap(4.).child(times).child(description);
    } else {
        content = content.child(times);
    }
    let entry = p
        .button(format!("edit-{id}"), spoken)
        .w_full()
        .px(16.)
        .py(12.)
        .child(
            content
                .child(glyph_icon(kind.key(), 16., p.colors.event(kind, 500)))
                .child(description.grow(1.).w(0.))
                .child(glyph("next", 14., p.weak, Stroke::Bold)),
        )
        .on_press(move |s: &mut State| s.edit(id));
    let mut item = col()
        .key(id.to_string())
        .w_full()
        .role("listitem")
        .child(entry);
    if let Some(op) = pending.filter(|_| s.journal.blocked(id)) {
        let operation = op.id;
        item = item.child(
            p.link(&format!("resolve-{id}"), "Conflict · Use server copy…")
                .on_press(move |s: &mut State| {
                    s.open(crate::app::Page::Confirm(crate::app::Confirm::Resolve(
                        operation,
                    )))
                }),
        );
    } else if let Some(message) = error {
        item = item.child(
            p.button(
                format!("retry-{id}"),
                format!("Retry saving {name} at {}", clock(event.started_at)),
            )
            .description(message)
            .w_full()
            .child(
                p.label("Not saved · Retry", 14., 500., p.danger)
                    .a11y_hidden(),
            )
            .on_press(move |s: &mut State| s.retry(Some(id))),
        );
    }
    item.child(p.rule().fill(p.soft))
}
