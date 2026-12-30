mod account;
mod activity;
mod amount;
mod averages;
mod calendar;
mod charts;
mod editor;
mod entry;
mod growth;
mod kit;
mod palette;
mod privacy;
mod pump;
mod records;
mod settings;
mod setup;
mod sheet;
mod slider;
mod summary;
mod timeline;
mod timers;
#[cfg(any(target_os = "android", test))]
mod tokens;
mod week;

use crate::{
    app::{Confirm, Page, State},
    model::dark_mode,
};
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) use activity::{concise, running_name};
use kit::*;
use rune::{BackGestureEvent, Cx, El, LiveRegion, ScrollSpec, Tx, col, el, row};
#[cfg(any(target_os = "ios", test))]
pub(crate) use summary::RADII;
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) use summary::{detail, shape_count};
#[cfg(any(target_os = "android", test))]
pub(crate) use tokens::tokens;

const STATUS_GAP: f32 = 6.;
const MAX_COLUMN: f32 = 576.;
const HEADER_HEIGHT: f32 = 92.;
const NAV_HEIGHT: f32 = 57.;
const TAB_PADDING: f32 = 16.;
const ACTION_CLEARANCE: f32 = 76.;

fn safe_bottom(bottom: f32) -> f32 {
    bottom.max(24.) + 16.
}

#[derive(Clone, Copy)]
struct Viewport {
    width: f32,
    height: f32,
    safe: [f32; 4],
    keyboard: f32,
    reduced_motion: bool,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.press_on_return();
    let (width, height) = cx.window_size();
    let viewport = Viewport {
        width,
        height,
        safe: cx.safe_area(),
        keyboard: cx.keyboard_inset(),
        reduced_motion: cx.system_reduced_motion(),
    };
    let [_, right, _, left] = viewport.safe;
    let p = Paint::new(
        dark_mode(s.journal.prefs.appearance(), s.now, cx.system_dark()),
        s.journal.prefs.night_mode,
        (width - left - right).min(MAX_COLUMN) - 32.,
        cx.system_text_scale(),
        cx.locale(),
    );
    let mut root = col().key("bubsie").w_full().h_full().fill(p.bg);
    let back = s.can_go_back()
        || (s.page.tab() && s.page != Page::Home)
        || (s.page == Page::Login && s.advanced)
        || (s.page == Page::Station && s.station_note);
    if back {
        root = root.on_back_gesture(back_gesture);
    }
    let layers = match s.trail() {
        [.., Page::Setup] => &[Page::Setup][..],
        trail => trail,
    };
    if let Some((&base, rest)) = layers.split_first()
        && (base.tab() || matches!(base, Page::Station | Page::Setup))
        && rest
            .iter()
            .copied()
            .chain([s.page])
            .all(|page| sheet::title(s, page).is_some())
    {
        root = root.child(screen(
            s,
            p,
            base,
            Viewport {
                keyboard: 0.,
                ..viewport
            },
        ));
        let sheets: Vec<_> = rest.iter().copied().chain([s.page]).collect();
        for (i, &layer) in sheets.iter().enumerate() {
            let settings = |page: Option<&Page>| page.is_some_and(|page| page.in_settings());
            if layer.in_settings() && settings(sheets.get(i + 1)) {
                continue;
            }
            let nested = layer.in_settings() && i > 0 && settings(sheets.get(i - 1));
            root = root.child(sheet::view(s, p, layer, nested, viewport));
        }
        root
    } else {
        root.child(screen(s, p, s.page, viewport))
    }
}

fn back_gesture(s: &mut State, event: BackGestureEvent, _: &mut Tx) -> bool {
    !matches!(event, BackGestureEvent::Committed) || s.back()
}

fn screen(s: &State, p: Paint, page: Page, viewport: Viewport) -> El {
    let [top, right, bottom, left] = viewport.safe;
    let keyboard = viewport.keyboard;
    let active = page == s.page;
    let tab = page.tab();
    let centered = matches!(
        page,
        Page::Login
            | Page::Family
            | Page::Join
            | Page::Setup
            | Page::Mail
            | Page::PasteLink
            | Page::AppLink
    );
    let show_back = active
        && s.can_go_back()
        && !matches!(page, Page::Setup | Page::Join)
        && !(page == Page::Mail && s.resend_delay().is_some());
    let pad = if tab || page == Page::Station {
        16.
    } else if centered {
        24.
    } else {
        20.
    };
    let width = (viewport.width - left - right - pad * 2.).clamp(
        180.,
        match page {
            _ if centered => 384.,
            Page::Device => 400.,
            Page::Station => 736.,
            _ => MAX_COLUMN - pad * 2.,
        },
    );
    let p = Paint { width, ..p };
    let mut shell = col()
        .key("screen")
        // Reflow and expose the new bounds in the same frame. A spring here can
        // leave the old hit targets under a newly logged row in the canvas.
        .instant_changes()
        .w_full()
        .h_full()
        .items_center()
        .pl(left)
        .pr(right)
        .pt(top)
        .pb(if tab && keyboard < 1. {
            0.
        } else {
            bottom.max(keyboard)
        });
    if tab || page == Page::Station {
        shell = shell.child(header(s, p, page));
    } else if show_back {
        shell = shell.child(
            spread()
                .w(width)
                .min_h(54.)
                .child(
                    p.circle("back", "Back", "back")
                        .on_press(|s: &mut State| {
                            s.back();
                        })
                        .disable_if(s.busy()),
                )
                .child(wordmark(p, 25.))
                .child(el().w(44.)),
        );
    }
    if page == Page::History {
        shell = shell.child(records::tabs(s, p).mt(8.).mb(12.));
    }
    let (alert, clearance) = notice(s, p, page);
    let available = viewport.height - top - HEADER_HEIGHT;
    let status_height = if alert.is_some() {
        s.status_space
            .filter(|(last, _)| *last == page)
            .map_or(48. + STATUS_GAP, |(_, height)| height)
    } else {
        0.
    };
    let body_height = match page {
        Page::Home | Page::Pump => {
            available - NAV_HEIGHT - safe_bottom(bottom) - TAB_PADDING - status_height
        }
        Page::History => {
            available - NAV_HEIGHT - safe_bottom(bottom) - TAB_PADDING - status_height - 72.
        }
        Page::Station => available - bottom.max(8.) - ACTION_CLEARANCE,
        _ => viewport.height - top - bottom.max(keyboard),
    };
    let mut content = body(s, p, page, body_height);
    if let Some(title) = sheet::title(s, page) {
        content = stack().child(p.title(title)).child(content);
    }
    if centered {
        let header = if show_back { 54. } else { 0. };
        let space = body_height - header - status_height;
        content = col()
            .min_h(space.max(0.))
            .justify_center()
            .pt((40. - top - header).max(8.))
            .pb(if keyboard > 0. {
                16.
            } else {
                safe_bottom(bottom) - bottom
            })
            .child(content);
    }
    // Keep the pump controls above the tabs when the list and the expanded
    // amount picker can both fit. Small windows scroll the controls with the list.
    let mut pump_footer = None;
    if page == Page::Pump && s.has_recent() {
        let fixed = keyboard < 1. && body_height / p.scale.sqrt() >= 430.;
        let space = if fixed {
            (ACTION_CLEARANCE - status_height).max(8.)
        } else {
            8.
        };
        let controls = pump::controls(s, p, space);
        if fixed {
            pump_footer = Some(controls);
        } else {
            content = col().w_full().gap(16.).child(content).child(controls);
        }
    }
    let key = if page == Page::History {
        format!("scroll-History-{:?}-{:?}", s.history, s.day)
    } else {
        format!("scroll-{page:?}")
    };
    let wide = matches!(page, Page::Home | Page::Pump)
        || (page == Page::History && s.history == crate::app::History::List);
    let reveal_bottom = if keyboard > 0. && s.editing_amount() {
        amount::REVEAL_BELOW
    } else {
        keyboard.min(24.)
    };
    let scroll = col()
        .key(key)
        .role("main")
        .w_full()
        .grow(1.)
        .shrink()
        .items_center()
        .scroll(ScrollSpec::default())
        .scroll_margin_sides([0., 0., reveal_bottom, 0.])
        .pt(
            if centered
                || matches!(
                    page,
                    Page::Home | Page::History | Page::Growth | Page::Station
                )
            {
                0.
            } else if tab {
                8.
            } else {
                12.
            },
        )
        .pb(if centered {
            0.
        } else if tab {
            TAB_PADDING
        } else if page == Page::Station {
            (ACTION_CLEARANCE - status_height).max(8.)
        } else {
            28.
        } + clearance)
        .child(content.w(if wide { width + 32. } else { width }));
    shell = shell.child(scroll);
    if let Some(controls) = pump_footer {
        shell = shell.child(controls);
    }
    if let Some(alert) = alert {
        shell = shell.child(alert);
    }
    if let Some(footer) = editor::footer(s, p, page) {
        shell = shell.child(footer.mt(6.).mb(10.));
    }
    if tab && keyboard < 1. {
        shell = shell.child(navigation(page, p, bottom));
    }
    shell
}

fn body(s: &State, p: Paint, page: Page, height: f32) -> El {
    match page {
        Page::Loading
        | Page::Login
        | Page::Mail
        | Page::PasteLink
        | Page::AppLink
        | Page::Approve
        | Page::Device
        | Page::Redirect => account::page(s, p, height),
        Page::Family | Page::Join | Page::Setup => setup::view(s, p, page),
        Page::Home | Page::Pump | Page::Station => activity::page(s, p, page, height),
        Page::History => records::history(s, p, height),
        Page::Calendar => calendar::view(s, p),
        Page::Growth => growth::view(s, p),
        Page::Privacy | Page::DeleteAccount | Page::DeletionCode | Page::AccountDeleted => {
            privacy::page(s, p)
        }
        Page::Settings
        | Page::Setting(_)
        | Page::Licenses
        | Page::Passkeys
        | Page::StationSettings
        | Page::Confirm(_) => settings::page(s, p, page),
        Page::Entry | Page::Baby(_) | Page::Measurement(_) => editor::page(s, p, page),
    }
}

fn notice(s: &State, p: Paint, page: Page) -> (Option<El>, f32) {
    // A recent log's Undo belongs to the dashboard, never to the edit form.
    let editing = matches!(s.page, Page::Entry | Page::Measurement(_) | Page::Baby(_));
    let behind_entry = editing && s.trail().first() == Some(&page);
    if s.page != page && !behind_entry {
        return (None, 0.);
    }
    if editing && s.page == page && s.error.is_none() && !s.unsaved && !s.busy() {
        return (None, 0.);
    }
    if behind_entry && (s.error.is_some() || s.unsaved || s.busy()) {
        return (None, 0.);
    }
    let alert = status(s, p).map(|alert| {
        alert
            .key(format!("status-{page:?}"))
            .w(p.width)
            .mb(STATUS_GAP)
            .on_layout_tx(move |s: &mut State, [_, _, _, height], tx| {
                s.status_space = Some((page, height + STATUS_GAP));
                tx.live_only();
            })
    });
    let clearance = match s.status_space {
        Some((last, height)) if alert.is_none() && last == page => height,
        _ => 0.,
    };
    (alert, clearance)
}

fn android_voice(s: &State) -> bool {
    cfg!(feature = "android-voice")
        && s.os == crate::platform::Os::Android
        && !s.journal.prefs.station
}

fn header(s: &State, p: Paint, page: Page) -> El {
    const BUTTON: f32 = 44.;
    let name = s.baby().map_or("Bubsie", |baby| &baby.name);
    let station = page == Page::Station;
    let (key, title) = if station {
        ("station-settings", "Station settings")
    } else {
        ("settings", "Settings")
    };
    let mut bar = col()
        .key("header")
        .w(p.width)
        .items_center()
        .pt(24.)
        .pb(16.)
        .gap(4.);
    if station {
        bar = bar.child(
            p.caps("Station", p.subtle, 500., 1.92)
                .role("heading")
                .label("Station")
                .level(2),
        );
    }
    bar = bar.child(
        p.serif(name, 24., p.fg)
            .min_h(32.)
            .max_w(p.width - 2. * (BUTTON + 1.))
            .align(rune::Align::Center)
            .truncate()
            .role("heading")
            .level(1),
    );
    if !station {
        bar = bar.child(p.caps(
            &s.today().format("%A, %b %-d").to_string(),
            p.subtle,
            500.,
            1.92,
        ));
    }
    if station || !android_voice(s) {
        let night = s.journal.prefs.night_mode;
        bar = bar.child(
            p.button("night-mode", "Night mode")
                .role("switch")
                .checked(night)
                .size(BUTTON, BUTTON)
                .absolute(0., 24.)
                .child(glyph(
                    if night { "sun" } else { "sleep" },
                    20.,
                    if night { p.fg } else { p.subtle },
                    Stroke::Thin,
                ))
                .on_press(State::toggle_night_mode),
        );
    } else if s.ready() && !s.voice_off {
        bar = bar.child(
            p.button("ask-bubsie", "Ask Bubsie")
                .size(BUTTON, BUTTON)
                .absolute(0., 24.)
                .child(glyph("microphone", 20., p.subtle, Stroke::Thin))
                .on_press(|s: &mut State| {
                    if crate::platform::open_ask().is_none() {
                        s.warn("Couldn’t open Ask Bubsie. Try again.");
                    }
                }),
        );
    }
    bar.child(
        p.button(key, title)
            .size(BUTTON, BUTTON)
            .absolute(p.width - BUTTON, 24.)
            .child(glyph(
                if station { "gear" } else { "settings" },
                20.,
                p.subtle,
                Stroke::Thin,
            ))
            .on_press(move |s: &mut State| {
                s.open(if station {
                    Page::StationSettings
                } else {
                    Page::Settings
                })
            }),
    )
}

fn navigation(page: Page, p: Paint, bottom: f32) -> El {
    let width = p.width + 32.;
    let p = Paint {
        scale: p.scale.min(width / 240.),
        ..p
    };
    let mut nav = row().role("navigation").label("Main").w(width).center_y();
    for (target, name, glyph) in [
        (Page::Home, "Home", "home"),
        (Page::History, "History", "history"),
        (Page::Growth, "Growth", "growth"),
        (Page::Pump, "Pump", "pump"),
    ] {
        let active = page == target;
        let color = if active { p.fg } else { p.subtle };
        let mut item = p
            .button(format!("nav-{glyph}"), name)
            .checked(active)
            .min_h(56.)
            .w(0.)
            .grow(1.)
            .child(
                col()
                    .center()
                    .gap(2.)
                    .a11y_hidden()
                    .child(kit::glyph(
                        glyph,
                        20.,
                        color,
                        if active { Stroke::Bold } else { Stroke::Thin },
                    ))
                    .child(p.caps(name, color, if active { 600. } else { 500. }, 0.6)),
            );
        if active {
            item = item.child(
                el().key("indicator")
                    .absolute(width / 8. - 16., 0.)
                    .size(32., 2.)
                    .radius(1.)
                    .fill(p.fg)
                    .a11y_hidden(),
            );
        }
        nav = nav.child(item.on_press(move |s: &mut State| s.tab(target)));
    }
    col()
        .w_full()
        .items_center()
        .fill(p.panel)
        .pb(safe_bottom(bottom))
        .child(p.rule())
        .child(nav)
}

fn status(s: &State, p: Paint) -> Option<El> {
    if s.recovering() {
        return None;
    }
    let alert = spread()
        .px(12.)
        .min_h(48.)
        .radius(16.)
        .fill(p.soft)
        .live_region(LiveRegion::Polite);
    if let Some(error) = &s.error {
        return Some(
            alert
                .role("alert")
                .child(p.label(error, 14., 600., p.danger).py(10.).wrap().shrink())
                .child(
                    p.circle("close-error", "Dismiss message", "close")
                        .on_press(|s: &mut State| s.error = None),
                ),
        );
    }
    if s.unsaved {
        let mut actions = col().items_end();
        if s.toast.as_ref().is_some_and(|t| t.undo.is_some()) {
            actions = actions.child(p.link("undo", "Undo").on_press(State::undo));
        }
        return Some(
            alert
                .role("alert")
                .child(
                    p.label(
                        "Couldn’t save on this device. Keep the app open.",
                        14.,
                        600.,
                        p.danger,
                    )
                    .py(8.)
                    .wrap()
                    .shrink(),
                )
                .child(
                    actions.child(
                        p.link("retry", "Retry")
                            .disable_if(s.busy())
                            .on_press(|s: &mut State| s.retry(None)),
                    ),
                ),
        );
    }
    if let Some(toast) = &s.toast {
        let mut item = alert.role("status").child(p.body(&toast.text).shrink());
        if toast.undo.is_some() {
            item = item.child(p.link("undo", "Undo").on_press(State::undo));
        }
        return Some(item);
    }
    if s.busy() {
        return Some(
            alert
                .role("status")
                .child(p.body(if s.credential.is_some() {
                    "Waiting for your passkey…"
                } else {
                    "Working…"
                })),
        );
    }
    if matches!(s.page, Page::Confirm(Confirm::Resolve(_))) {
        return None;
    }
    if let Some(op) = s
        .journal
        .outbox
        .iter()
        .find(|p| p.error.as_deref().is_some_and(|e| e.starts_with("SYNC_")))
    {
        let id = op.id;
        let removed = op.error.as_deref().unwrap().starts_with("SYNC_REMOVED");
        let label = if removed {
            "Child unavailable"
        } else {
            "Sync conflict"
        };
        let event = op.change.event();
        let title = format!(
            "{label} · {} {}",
            event.kind().key(),
            event.started_at.format("%b %e %H:%M UTC")
        );
        return Some(
            alert
                .role("alert")
                .child(p.help(&title).shrink().py(8.))
                .child(
                    p.link("resolve", "Discard…")
                        .on_press(move |s: &mut State| s.open(Page::Confirm(Confirm::Resolve(id)))),
                ),
        );
    }
    let problem = if s.journal.outbox.iter().any(|op| op.error.is_some()) {
        "Not saved"
    } else if s.server_outdated && s.owner.is_some() {
        "Server needs an update · Logs will sync after."
    } else if s.offline && s.owner.is_some() {
        "Offline · Logs will sync when you reconnect."
    } else if s.owner.is_some() && !s.journal.outbox.is_empty() {
        "Waiting to sync"
    } else {
        return None;
    };
    Some(
        alert
            .role("status")
            .child(p.help(problem).shrink().py(8.))
            .child(
                p.link("retry", "Retry")
                    .disable_if(s.busy())
                    .on_press(|s: &mut State| s.retry(None)),
            ),
    )
}

fn confirm_button(p: Paint, action: Confirm, title: &str) -> El {
    p.remove("delete", title)
        .on_press(move |s: &mut State| s.open(Page::Confirm(action)))
}

fn copy(p: Paint, key: &str, name: &str, value: String) -> El {
    p.link(key, name)
        .on_press(move |_: &mut State, tx: &mut Tx| {
            tx.copy_then(&value, |s: &mut State, result, _| {
                if result.is_ok() {
                    s.toast("Copied", None);
                } else {
                    s.warn("Couldn’t copy. Check clipboard access.");
                }
            });
        })
}
