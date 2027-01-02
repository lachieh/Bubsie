use rune::{Anim, Curve, Easing, Edge, El, ScrollSpec, Transition, col, el};

use super::{Viewport, back_gesture, body, calendar, editor, entry, kit::*, notice};
use crate::{
    State,
    app::{Confirm, Page},
    model::Kind,
};

const SETTINGS_HEIGHT: f32 = 720.;

pub(super) fn title(s: &State, page: Page) -> Option<&'static str> {
    Some(match page {
        Page::Entry if s.entry.original.is_some() => "Edit entry",
        Page::Entry if s.entry.asking_amount() => match s.entry.details {
            crate::model::Details::Feed {
                feed: crate::model::Feed::Formula { .. },
                ..
            } => "Formula, finished",
            _ => "Bottle, finished",
        },
        Page::Entry if s.entry.quick => s.entry.details.kind().label(),
        Page::Entry => "Add entry",
        Page::Measurement(None) => "Add measurement",
        Page::Measurement(Some(_)) => "Edit measurement",
        Page::Baby(None) => "Add a baby",
        Page::Baby(Some(_)) => "Edit baby",
        Page::Calendar => "Choose a week",
        Page::Settings => "Settings",
        Page::Setting(page) => page.title(),
        #[cfg(any(target_os = "android", test, feature = "scenes"))]
        Page::Confirm(Confirm::PinPartnerTimers(_)) => "Pin partner timers?",
        Page::Confirm(Confirm::Resolve(_)) => "Discard local changes?",
        Page::Confirm(Confirm::SignOut) => "Sign out?",
        Page::Confirm(Confirm::Archive(_) | Confirm::ArchiveName(_)) => "Remove child?",
        Page::Confirm(Confirm::Passkey(_)) => "Remove this passkey?",
        Page::Confirm(Confirm::Certificate)
            if s.untrusted.as_ref().is_some_and(|ask| ask.server.changed) =>
        {
            "Certificate changed"
        }
        Page::Confirm(Confirm::Certificate) => "Trust this server?",
        Page::StationSettings => "Station settings",
        Page::Passkeys => "Passkeys",
        Page::Licenses => "Open source licenses",
        _ => return None,
    })
}

fn close(s: &mut State) {
    if s.page.in_settings() {
        s.close_settings();
    } else {
        s.back();
    }
}

/// `nested` settings pages offer Back beside Close.
pub(super) fn view(s: &State, p: Paint, page: Page, nested: bool, viewport: Viewport) -> El {
    let [top, right, bottom, left] = viewport.safe;
    // The warning and typed name are consecutive steps in the same sheet.
    let sheet = match page {
        Page::Confirm(Confirm::ArchiveName(id)) => Page::Confirm(Confirm::Archive(id)),
        _ if page.in_settings() => Page::Settings,
        _ => page,
    };
    let keyboard = if s.page == page {
        viewport.keyboard
    } else {
        0.
    };
    let backdrop = col()
        .key(format!("backdrop-{sheet:?}"))
        .absolute(0., 0.)
        .size(viewport.width, viewport.height)
        .transition(Transition::none())
        .pl(left)
        .pr(right)
        .pb(keyboard)
        .items_center();
    if page == Page::Calendar {
        let width = (viewport.width - left - right - 32.).min(384.);
        let available = viewport.height - top - bottom - 32.;
        let p = Paint {
            width: width - 40.,
            ..p
        };
        let panel = col()
            .key("week-picker")
            .instant_changes()
            .role("dialog")
            .label("Choose a week")
            .modal(true, close)
            .on_back_gesture(back_gesture)
            .w(width)
            .max_h(available)
            .radius(16.)
            .fill(p.panel)
            .shadow(10., 18., rune::Color::srgb(0).alpha(0.12))
            .child(
                col()
                    .w_full()
                    .padding(20.)
                    .shrink()
                    .min_h(0.)
                    .scroll(ScrollSpec::default())
                    .child(calendar::view(s, p)),
            );
        return backdrop
            .pt(top)
            .pb(bottom)
            .justify_center()
            .fill(p.colors.get("neutral-900").alpha(0.4))
            .child(panel);
    }
    let width = (viewport.width - left - right).min(512.);
    let height = viewport.height - keyboard - top.max(32.);
    let p = Paint {
        width: width - 40.,
        ..p
    };
    let title = title(s, page).unwrap();
    let (alert, clearance) = notice(s, p, page);
    let padding = if keyboard > 0. {
        8.
    } else {
        super::safe_bottom(bottom)
    };
    let compact = height < 360.;
    // Rune reveals the caret, which can sit on the first line of a multiline field.
    // Leave room below it for the rest of the box when the keyboard opens.
    let reveal_bottom = if keyboard > 0. && s.editing_amount() {
        super::amount::REVEAL_BELOW
    } else if keyboard > 0. && s.fields.read("notes").focused && page == Page::Entry {
        let lines = if s.entry.details.kind() == Kind::Note {
            2.
        } else {
            1.
        };
        20. + lines * 24. * p.scale
    } else {
        12.
    };
    let variants = page == Page::Entry
        && s.entry.quick
        && s.entry.details.kind() != Kind::Note
        && !s.entry.asking_amount();
    let body_padding = match page {
        Page::Measurement(_) => 28.,
        _ if page.in_settings() => 24.,
        Page::Entry if s.entry.quick => 4.,
        _ => 16.,
    };
    let mut panel = col()
        .key(format!("sheet-{sheet:?}"))
        .instant_changes()
        .role(if matches!(page, Page::Confirm(_)) {
            "alertdialog"
        } else {
            "dialog"
        })
        .label(title)
        .modal(true, close)
        .on_back_gesture(back_gesture)
        .w(width)
        .max_h(height)
        .items_center()
        .pb(if compact { 4. } else { padding })
        .corners([16., 16., 0., 0.])
        .fill(p.panel)
        .shadow(10., 18., rune::Color::srgb(0).alpha(0.12));
    if page.in_settings() {
        // Hold one height so Back and Close stay put between pages.
        panel = panel.min_h(height.min(SETTINGS_HEIGHT));
    }
    if !viewport.reduced_motion {
        panel = panel
            .transition(Transition::move_edge(Edge::Bottom).combined(Transition::opacity()))
            .transition_motion(
                Curve::tween(0.25, Easing::cubic(0.16, 1., 0.3, 1.)),
                Anim::INSTANT,
            );
    } else {
        panel = panel.transition(Transition::none());
    }
    if !compact {
        panel = panel.child(
            el().mt(12.)
                .mb(4.)
                .size(40., 4.)
                .radius(2.)
                .fill(p.line)
                .a11y_hidden(),
        );
    }
    let heading = p
        .label(title, 16., 600., p.ink)
        .role("heading")
        .level(2)
        .shrink()
        .wrap();
    let heading = match entry::sync_status(s, p, page) {
        Some(status) => line()
            .w(0.)
            .grow(1.)
            .flex_wrap()
            .child(heading)
            .child(status),
        None => heading,
    };
    let mut bar = spread()
        .w(p.width)
        .pt(if compact { 0. } else { 8. })
        .pb(if compact { 0. } else { 16. });
    if nested {
        bar = bar.child(
            p.button("back", "Back")
                .size(44., 44.)
                .radius(22.)
                .ml(-14.)
                .mr(-6.)
                .child(glyph("back", 20., p.weak, Stroke::Bold))
                .on_press(|s: &mut State| {
                    s.back();
                })
                .disable_if(s.busy()),
        );
    }
    let heading = if nested { heading.grow(1.) } else { heading };
    panel = panel.child(
        bar.child(heading).child(
            p.button("close", "Close")
                .size(44., 44.)
                .radius(22.)
                .child(glyph("close", 20., p.weak, Stroke::Bold))
                .on_press(close)
                .disable_if(s.busy()),
        ),
    );
    let mut content = col()
        .key(format!("scroll-{page:?}"))
        .w_full()
        .shrink()
        .min_h(0.)
        .items_center()
        .scroll(ScrollSpec::default())
        .scroll_margin_sides([4., 0., reveal_bottom, 0.])
        .pb(body_padding + clearance)
        .child(body(s, p, page, height).w(if variants { width } else { p.width }));
    if page.in_settings() {
        content = content.grow(1.);
    }
    panel = panel.child(content);
    if let Some(alert) = alert {
        panel = panel.child(alert);
    }
    if let Some(footer) = editor::footer(s, p, page) {
        panel = panel.child(footer.mt(if compact { 4. } else { 12. }));
    }
    backdrop
        .justify_end()
        .fill(p.colors.get("neutral-900").alpha(0.3))
        .child(panel)
}
