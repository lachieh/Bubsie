use rune::{El, TextStyle, col, el, text};

use crate::{
    State,
    app::{Page, Setting},
    ui::kit::*,
};

pub(super) fn heading(p: Paint, name: &str) -> El {
    p.caps(name, p.weak, 500., 0.6)
        .role("heading")
        .label(name)
        .level(3)
        .wrap()
}

pub(super) fn section(p: Paint, name: &str, body: El) -> El {
    col()
        .key(name)
        .w_full()
        .gap(8.)
        .child(heading(p, name))
        .child(body)
}

pub(super) fn card(p: Paint) -> El {
    col()
        .w_full()
        .px(16.)
        .py(12.)
        .radius(12.)
        .fill(p.colors.get("neutral-50"))
}

pub(super) fn hint(p: Paint, detail: &str) -> El {
    text(detail.to_owned())
        .font(TextStyle::new(12. * p.scale, 400.).lh(16. * p.scale))
        .color(p.subtle)
        .wrap_anywhere()
}

pub(super) fn form_button(p: Paint, key: &str, title: &str) -> El {
    p.button(key, title)
        .px(16.)
        .py(8.)
        .radius(8.)
        .fill(p.primary_fill)
        .child(
            p.label(title, 14., 500., p.on_accent)
                .wrap()
                .shrink()
                .a11y_hidden(),
        )
}

pub(super) fn outline(p: Paint, key: &str, name: &str) -> El {
    p.button(key, name)
        .min_h(46.)
        .w_full()
        .px(16.)
        .py(12.)
        .border(1., p.line)
        .child(
            p.label(name, 14., 500., p.subtle)
                .shrink()
                .wrap()
                .a11y_hidden(),
        )
}

pub(super) fn switch(p: Paint, key: &str, title: &str, detail: Option<&str>, checked: bool) -> El {
    switch_row(p, key, None, title, detail, checked)
}

pub(super) fn switch_row(
    p: Paint,
    key: &str,
    icon: Option<&str>,
    title: &str,
    detail: Option<&str>,
    checked: bool,
) -> El {
    let mut words = col()
        .w(0.)
        .grow(1.)
        .gap(2.)
        .a11y_hidden()
        .child(p.label(title, 14., 500., p.fg).min_h(20.).wrap());
    let mut control = p
        .button(key, title)
        .role("switch")
        .checked(checked)
        .min_h(56.)
        .w_full()
        .gap(12.)
        .px(16.)
        .py(12.)
        .fill(p.colors.get("neutral-50"));
    if let Some(detail) = detail {
        words = words.child(hint(p, detail));
        control = control.description(detail);
    }
    if let Some(icon) = icon {
        control = control.child(glyph_icon(icon, 20., p.accent));
    }
    control.child(words).child(
        el().size(48., 28.)
            .radius(14.)
            .fill(if checked { p.primary_fill } else { p.border })
            .child(
                el().size(24., 24.)
                    .radius(12.)
                    .fill(p.on_accent)
                    .shadow(1., 2., rune::Color::srgb(0).alpha(0.08))
                    .absolute(if checked { 22. } else { 2. }, 2.),
            )
            .a11y_hidden(),
    )
}

/// Rows that belong together, on one surface.
pub(super) fn group(p: Paint, rows: Vec<El>) -> El {
    let mut group = col().w_full().radius(12.).fill(p.colors.get("neutral-50"));
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            group = group.child(p.rule().w((p.width - 48.).max(0.)).ml(48.));
        }
        group = group.child(row);
    }
    group
}

/// One line of a `group`. The caller says what pressing it does.
pub(super) fn item(p: Paint, icon: &str, title: &str, detail: &str) -> El {
    p.button(format!("open-{title}"), title)
        .description(detail)
        .w_full()
        .min_h(60.)
        .gap(12.)
        .px(16.)
        .py(10.)
        .child(glyph_icon(icon, 20., p.accent))
        .child(
            col()
                .w(0.)
                .grow(1.)
                .gap(2.)
                .a11y_hidden()
                .child(p.label(title, 14., 500., p.fg).min_h(20.).wrap_anywhere())
                .child(hint(p, detail)),
        )
        .child(glyph("next", 16., p.weak, Stroke::Bold))
}

pub(super) fn nav_row(p: Paint, icon: &str, page: Page, title: &str, detail: &str) -> El {
    item(p, icon, title, detail).on_press(move |s: &mut State| s.open(page))
}

/// The hub's row for a page, with what it is set to now.
pub(super) fn setting_row(p: Paint, icon: &str, page: Setting, value: &str) -> El {
    nav_row(p, icon, Page::Setting(page), page.title(), value)
}

pub(super) fn choice(p: Paint, label: &str, spoken: &str, active: bool) -> El {
    let mut option = p
        .button(spoken, spoken)
        .checked(active)
        .min_w(44.)
        .px(12.)
        .radius(8.);
    if active {
        option = option.fill(p.primary_fill);
    }
    option.child(
        crate::ui::kit::label(
            label,
            14. * p.scale.sqrt(),
            500.,
            if active { p.on_accent } else { p.subtle },
        )
        .a11y_hidden(),
    )
}

pub(super) fn preference(p: Paint, title: &str, description: Option<&str>, options: El) -> El {
    let mut name = col()
        .gap(2.)
        .child(p.body(title).min_h(20.).wrap_anywhere());
    if let Some(detail) = description {
        name = name.child(hint(p, detail));
    }
    let options = options
        .role("group")
        .label(title)
        .border(1., p.line)
        .padding(3.)
        .radius(12.);
    let layout = if p.compact() || (title == "Appearance" && p.width / p.scale < 360.) {
        col()
            .w_full()
            .items_start()
            .gap(8.)
            .child(name.w_full())
            .child(options)
    } else {
        line().gap(12.).child(name.w(0.).grow(1.)).child(options)
    };
    card(p).key(title).py(8.).child(layout)
}
