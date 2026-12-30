use rune::{El, Tx, col, el};

use super::parts::*;
use crate::{
    State,
    app::{Confirm, Page, Setting},
    model::{Profile, User},
    ui::kit::*,
};

pub(super) fn nav(profile: &Profile, p: Paint) -> El {
    let me = &profile.me;
    let title = Setting::Account.title();
    p.button("account", title)
        .description(me.name.as_deref().unwrap_or(&me.email))
        .w_full()
        .fill(p.colors.get("neutral-50"))
        .child(identity(me, p, false).w(0.).grow(1.).a11y_hidden())
        .child(glyph("next", 16., p.weak, Stroke::Bold).mr(16.))
        .on_press(|s: &mut State| s.open(Page::Setting(Setting::Account)))
}

pub(super) fn page(s: &State, p: Paint) -> El {
    let Some(profile) = &s.journal.profile else {
        return p.help("Loading profile…");
    };
    stack()
        .gap(20.)
        .child(identity(&profile.me, p, false))
        .child(section(
            p,
            "Sign-in",
            group(
                p,
                vec![nav_row(
                    p,
                    "passkey",
                    Page::Passkeys,
                    "Passkeys",
                    "Sign in with Face ID, Touch ID, or 1Password.",
                )],
            ),
        ))
        .child(
            outline(p, "sign-out", "Sign out")
                .on_press(|s: &mut State| s.open(Page::Confirm(Confirm::SignOut))),
        )
        .child(
            p.button("delete-account", "Delete account")
                .w_full()
                .child(
                    p.label("Delete account", 14., 500., p.danger)
                        .shrink()
                        .wrap()
                        .a11y_hidden(),
                )
                .on_press(|s: &mut State| s.open(Page::DeleteAccount)),
        )
}

pub(super) fn identity(user: &User, p: Paint, partner: bool) -> El {
    let name = user
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let initial = name
        .unwrap_or(&user.email)
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let (fill, ink) = if partner {
        (p.colors.get("success-100"), p.colors.get("success-600"))
    } else {
        (p.colors.get("primary-100"), p.accent)
    };
    let mut details = col().w(0.).grow(1.);
    if let Some(name) = name {
        details = details.child(p.label(name, 14., 500., p.fg).min_h(20.).wrap_anywhere());
    }
    card(p).child(
        line()
            .gap(12.)
            .child(
                el().size(40., 40.)
                    .radius(20.)
                    .fill(fill)
                    .center()
                    .a11y_hidden()
                    .child(label(initial, 14. * p.scale.sqrt(), 600., ink)),
            )
            .child(
                details.child(
                    p.label(&user.email, 14., 400., p.subtle)
                        .min_h(20.)
                        .wrap_anywhere(),
                ),
            ),
    )
}

pub(super) fn passkeys(s: &State, p: Paint) -> El {
    let enroll = card(p)
        .py(16.)
        .child(
            p.label("Name (optional)", 12., 500., p.subtle)
                .min_h(16.)
                .wrap()
                .a11y_hidden(),
        )
        .child(
            p.input(
                "nickname",
                "Name (optional)",
                "e.g. iPhone, 1Password",
                s.fields.read("nickname"),
                |s| s.field("nickname"),
            )
            .h(20. + 24. * p.scale)
            .mt(4.)
            .radius(8.),
        )
        .child(
            form_button(p, "enroll", "Add passkey")
                .w_full()
                .mt(12.)
                .disable_if(s.busy())
                .on_press(|s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    s.passkey(true)
                }),
        )
        .child(
            hint(
                p,
                "Use Face ID, Touch ID, Windows Hello, or a password manager like 1Password.",
            )
            .mt(8.),
        );
    let mut list = col().w_full().gap(8.);
    if let Some(keys) = &s.passkeys {
        if keys.is_empty() {
            list = list
                .child(card(p).child(p.help("No passkeys yet. Add one above for faster sign in.")));
        }
        for key in keys {
            let id = key.id;
            let name = key.nickname.as_deref().unwrap_or("Unnamed passkey");
            let used = key.last_used_at.map_or(String::new(), |d| {
                format!(" · Last used {}", d.format("%b %-d, %Y"))
            });
            let created = key.created_at.format("%b %-d, %Y");
            let sync = if key.backed_up {
                "Synced across devices"
            } else {
                "This device only"
            };
            let details = col()
                .gap(2.)
                .child(p.label(name, 14., 500., p.fg).min_h(20.).wrap_anywhere())
                .child(hint(p, &format!("{sync} · Added {created}{used}")));
            let remove = p
                .button("remove", format!("Remove {name}"))
                .px(12.)
                .child(p.label("Remove", 14., 500., p.danger).a11y_hidden())
                .on_press(move |s: &mut State| s.open(Page::Confirm(Confirm::Passkey(id))));
            list = list.child(card(p).key(id.to_string()).child(if p.compact() {
                col().w_full().child(details.w_full()).child(remove)
            } else {
                line().gap(12.).child(details.w(0.).grow(1.)).child(remove)
            }));
        }
    } else if s.error.is_none() {
        list = list.child(p.help("Checking passkeys…").role("status"));
    }
    stack()
        .gap(20.)
        .child(section(p, "Add a passkey", enroll))
        .child(section(p, "Your passkeys", list))
}
