use rune::{El, Share, TextStyle, Tx, col, el, row, text};

use super::{copy, kit::*};
use crate::{
    State,
    app::{Confirm, Page},
    model::{Baby, Id, Kind, Theme, User, age, clock, local_day},
};

pub fn page(s: &State, p: Paint, screen: Page) -> El {
    match screen {
        Page::Confirm(action) => confirm(s, p, action),
        Page::Passkeys => passkeys(s, p),
        Page::Licenses => licenses(p),
        Page::StationSettings => station(s, p),
        Page::Settings => profile(s, p),
        _ => unreachable!(),
    }
}

fn heading(p: Paint, name: &str) -> El {
    p.caps(name, p.weak, 500., 0.6)
        .role("heading")
        .label(name)
        .level(3)
        .wrap()
}

fn section(p: Paint, name: &str, body: El) -> El {
    col()
        .key(name)
        .w_full()
        .gap(8.)
        .child(heading(p, name))
        .child(body)
}

fn card(p: Paint) -> El {
    col()
        .w_full()
        .px(16.)
        .py(12.)
        .radius(12.)
        .fill(p.colors.get("neutral-50"))
}

fn hint(p: Paint, detail: &str) -> El {
    text(detail.to_owned())
        .font(TextStyle::new(12. * p.scale, 400.).lh(16. * p.scale))
        .color(p.subtle)
        .wrap_anywhere()
}

fn identity(user: &User, p: Paint, partner: bool) -> El {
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

fn baby_row(s: &State, p: Paint, baby: &Baby, multiple: bool) -> El {
    let id = baby.id;
    let selected = s.journal.selected == Some(id);
    let gender = match baby.gender.as_deref() {
        Some("male") => Some("Boy"),
        Some("female") => Some("Girl"),
        Some("other") => Some("Other"),
        _ => None,
    };
    let mut description = age(baby.birth_date, s.today());
    let weight = |v| s.journal.prefs.weight(v);
    if let Some(value) = s
        .journal
        .growth
        .get(&id)
        .and_then(|items| items.iter().find_map(|m| m.weight_g))
    {
        description.push_str(&format!(" · {}", weight(value)));
    } else if let Some(value) = baby.birth_weight_g {
        description.push_str(&format!(" · {} at birth", weight(value)));
    }
    let mut title = row().w_full().gap(6.).center_y().child(
        p.label(&baby.name, 14., 500., p.fg)
            .min_h(20.)
            .wrap_anywhere()
            .shrink(),
    );
    if let Some(gender) = gender {
        title = title.child(p.label(gender, 12., 400., p.weak));
    }
    let info = col()
        .w(0.)
        .grow(1.)
        .gap(2.)
        .a11y_hidden()
        .child(title)
        .child(p.label(&description, 14., 400., p.weak).min_h(20.).wrap());
    let mut edit = p
        .button(format!("edit-{id}"), format!("Edit {}", baby.name))
        .description(&description)
        .on_press(move |s: &mut State| s.baby_form(Some(id)));
    let arrow = glyph("next", 16., p.weak, Stroke::Bold);
    if !multiple {
        return edit
            .w_full()
            .px(16.)
            .py(12.)
            .fill(p.colors.get("neutral-50"))
            .child(info)
            .child(arrow);
    }
    let mut choose = p
        .button(format!("choose-{id}"), &baby.name)
        .checked(selected)
        .description(description)
        .justify_start()
        .w(0.)
        .grow(1.)
        .pl(16.)
        .py(12.)
        .on_press(move |s: &mut State| s.choose_baby(id));
    if selected {
        choose = choose.child(glyph_icon("check", 18., p.accent));
    }
    edit = edit.w(48.).min_h(60.).child(arrow);
    line()
        .key(id.to_string())
        .radius(12.)
        .fill(p.colors.get("neutral-50"))
        .child(choose.child(info))
        .child(edit)
}

fn link_row(p: Paint, key: &str, icon: &str, title: &str, detail: &str) -> El {
    p.button(key, title)
        .description(detail)
        .w_full()
        .gap(12.)
        .px(16.)
        .py(12.)
        .fill(p.colors.get("neutral-50"))
        .child(
            el().size(36., 36.)
                .radius(18.)
                .fill(p.colors.get("primary-100"))
                .center()
                .a11y_hidden()
                .child(glyph_icon(icon, 20., p.accent)),
        )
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

fn form_button(p: Paint, key: &str, title: &str) -> El {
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

fn partner_invite(s: &State, p: Paint, code: &str) -> El {
    let url = s.invitation_url(code);
    let input = p
        .input(
            "invite",
            "Partner's email",
            "partner@email.com",
            s.fields.read("invite"),
            |s| s.field("invite"),
        )
        .radius(8.)
        .h(20. + 24. * p.scale);
    let send = form_button(p, "send-invite", "Send invite")
        .disable_if(s.busy() || s.fields.get("invite").is_empty())
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.invite()
        });
    let controls = if p.width / p.scale < 312. {
        col().w_full().gap(8.).child(input).child(send.w_full())
    } else {
        line().child(input.w(0.).grow(1.)).child(send)
    };
    let share = p
        .button("share", "Share invite")
        .size(44., 44.)
        .child(glyph_icon("share", 18., p.accent))
        .on_press({
            let url = url.clone();
            move |_: &mut State, tx: &mut Tx| {
                let offer = Share::new()
                    .title("Bubsie")
                    .text("Join my family on Bubsie")
                    .url(url.as_str());
                tx.share(offer, "share", |s: &mut State, result, _| {
                    if result.is_err() {
                        s.warn("Sharing isn’t available here. Use Copy invite link instead.");
                    }
                });
            }
        });
    let copy_code = p
        .button("copy-code", "Copy code")
        .description(code)
        .size(44., 44.)
        .child(glyph_icon("copy", 18., p.accent))
        .on_press({
            let code = code.to_owned();
            move |_: &mut State, tx: &mut Tx| {
                let saved = code.clone();
                tx.copy_then(&code, move |s: &mut State, result, _| {
                    if result.is_ok() {
                        s.toast(format!("Invite code {saved} copied"), None);
                    } else {
                        s.warn(format!("Your invite code is {saved}."));
                    }
                });
            }
        });
    col()
        .w_full()
        .gap(12.)
        .child(
            card(p)
                .py(16.)
                .gap(8.)
                .child(
                    p.label("Partner's email", 14., 500., p.ink)
                        .min_h(26.)
                        .wrap()
                        .a11y_hidden(),
                )
                .child(controls),
        )
        .child(
            card(p)
                .items_center()
                .gap(4.)
                .child(
                    p.label("Or share this link", 12., 400., p.weak)
                        .min_h(16.)
                        .wrap(),
                )
                .child(
                    line()
                        .gap(2.)
                        .child(copy_code)
                        .child(
                            copy(p, "copy-invite", "Copy invite link", url.to_string())
                                .w(0.)
                                .grow(1.),
                        )
                        .child(share),
                ),
        )
}

fn outline(p: Paint, key: &str, name: &str) -> El {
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

fn profile(s: &State, p: Paint) -> El {
    let Some(profile) = &s.journal.profile else {
        return p.help("Loading profile…");
    };
    let multiple = profile.my_babies.len() > 1;
    let mut babies = col().key("babies").w_full().gap(8.).child(
        spread()
            .mt(-20.)
            .mb(-8.)
            .child(
                heading(p, if multiple { "Babies" } else { "Baby" })
                    .mt(12.)
                    .shrink(),
            )
            .child(
                p.link("add-baby", "+ Add baby")
                    .on_press(|s: &mut State| s.baby_form(None)),
            ),
    );
    for baby in &profile.my_babies {
        babies = babies.child(baby_row(s, p, baby, multiple));
        if profile.can_manage_babies && !s.journal.prefs.station {
            let id = baby.id;
            babies = babies.child(
                p.link(&format!("remove-{id}"), &format!("Remove {}", baby.name))
                    .on_press(move |s: &mut State| s.open(Page::Confirm(Confirm::Archive(id)))),
            );
        }
    }
    if profile.can_manage_babies && !s.journal.prefs.station && !profile.archived_babies.is_empty()
    {
        babies = babies.child(heading(p, "Removed children"));
        for baby in &profile.archived_babies {
            let id = baby.id;
            let name = baby.name.clone();
            babies = babies.child(
                p.link(&format!("restore-{id}"), &format!("Restore {name}"))
                    .disable_if(s.busy())
                    .on_press(move |s: &mut State| {
                        s.submit(crate::api::Request::Archive(id, name.clone(), None))
                    }),
            );
        }
    }
    let mut page = stack()
        .gap(20.)
        .child(section(p, "Your account", identity(&profile.me, p, false)))
        .child(babies);
    if let Some(partner) = profile
        .household_members
        .iter()
        .find(|u| u.id != profile.me.id)
    {
        page = page.child(section(p, "Partner", identity(partner, p, true)));
    } else if let Some(family) = &profile.my_household {
        page = page.child(section(
            p,
            "Partner",
            partner_invite(s, p, &family.invite_code),
        ));
    }
    let pair = link_row(
        p,
        "pair",
        "phone",
        "Add a station device",
        "A station is a shared screen for the nursery with one-tap logging. \
         Sign in a spare phone or tablet as one.",
    )
    .on_press(|s: &mut State| {
        s.fields.set("code", "");
        s.open(Page::Approve);
    });
    let station = link_row(
        p,
        "station",
        "monitor",
        "Use this device as a station",
        "Turn this screen into the nursery’s shared one-tap logger. It will reopen as a station.",
    )
    .on_press(|s: &mut State| s.station(true));
    let sign_in = link_row(
        p,
        "passkeys",
        "profile-passkey",
        "Passkeys",
        "Sign in with Face ID, Touch ID, or 1Password.",
    )
    .on_press(|s: &mut State| s.open(Page::Passkeys));
    page = page
        .child(section(
            p,
            "Devices",
            col().w_full().gap(8.).child(pair).child(station),
        ))
        .child(section(p, "Sign-in", sign_in));
    #[cfg(target_arch = "wasm32")]
    match crate::browser::installation().as_str() {
        "installed" => {
            page = page.child(section(
                p,
                "Install",
                card(p).child(p.body("App installed").role("status")),
            ))
        }
        "available" => {
            page = page.child(section(
                p,
                "Install",
                card(p)
                    .gap(8.)
                    .child(p.help(
                        "Add Bubsie to your home screen for one-tap access — works offline too.",
                    ))
                    .child(
                        form_button(p, "install", "Install Bubsie")
                            .w_full()
                            .on_press(|_: &mut State| crate::browser::install()),
                    ),
            ))
        }
        _ => {}
    }
    page.child(section(p, "Preferences", preferences(s, p)))
        .child(section(
            p,
            "Account and privacy",
            super::privacy::account_links(p),
        ))
        .child(
            col()
                .w_full()
                .key("about")
                .items_center()
                .child(
                    p.small(s.web.origin().ascii_serialization())
                        .wrap_anywhere(),
                )
                .child(
                    p.link("licenses", "Open source licenses")
                        .on_press(|s: &mut State| s.open(Page::Licenses)),
                ),
        )
        .child(
            outline(p, "sign-out", "Sign out")
                .on_press(|s: &mut State| s.open(Page::Confirm(Confirm::SignOut))),
        )
}
fn licenses(p: Paint) -> El {
    let mut page = stack();
    for (name, notice) in [
        ("Rune", include_str!("../../assets/Rune-MIT.txt")),
        (
            "Plus Jakarta Sans",
            include_str!("../../../web/public/fonts/PlusJakartaSans-OFL.txt"),
        ),
        (
            "Instrument Serif",
            include_str!("../../../web/public/fonts/InstrumentSerif-OFL.txt"),
        ),
    ] {
        page = page.child(p.section(name));
        for paragraph in notice.trim().split("\n\n") {
            page = page.child(p.help(paragraph.replace('\n', " ")).wrap_anywhere());
        }
    }
    page
}

fn station_action(s: &State, p: Paint, kind: Kind) -> El {
    let checked = s.journal.prefs.actions.contains(&kind);
    let detail = match kind {
        Kind::Feed => "Bottle, breast, formula, solid",
        Kind::Diaper => "Wet, soiled, or both",
        Kind::Sleep => "Naps and stretches",
        Kind::Pump => "Pumping sessions",
        Kind::Note => "Quick text notes",
    };
    p.button(kind.key(), kind.label())
        .role("switch")
        .checked(checked)
        .description(detail)
        .min_h(56.)
        .w_full()
        .gap(12.)
        .px(16.)
        .py(12.)
        .fill(p.colors.get("neutral-50"))
        .child(
            col()
                .w(0.)
                .grow(1.)
                .gap(2.)
                .a11y_hidden()
                .child(p.label(kind.label(), 14., 500., p.fg).min_h(20.).wrap())
                .child(hint(p, detail)),
        )
        .child(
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
        .on_press(move |s: &mut State| s.toggle_action(kind))
}

fn station(s: &State, p: Paint) -> El {
    let actions = col()
        .w_full()
        .gap(8.)
        .child(
            hint(
                p,
                "Pick which buttons appear on this device. Settings stay on this device only.",
            )
            .mb(4.),
        )
        .children(Kind::ALL.into_iter().map(|kind| station_action(s, p, kind)));
    stack()
        .gap(20.)
        .child(section(p, "Visible actions", actions))
        .child(
            col()
                .w_full()
                .gap(8.)
                .child(
                    spread()
                        .mt(-20.)
                        .mb(-8.)
                        .child(heading(p, "Preferences").mt(12.).shrink())
                        .child(
                            p.link("profile", "Profile")
                                .on_press(|s: &mut State| s.open(Page::Settings)),
                        ),
                )
                .child(volume(s, p, true)),
        )
        .child(
            outline(p, "exit-station", "Exit station mode")
                .on_press(|s: &mut State| s.station(false)),
        )
}

fn choice(p: Paint, label: &str, spoken: &str, active: bool) -> El {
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
        super::kit::label(
            label,
            14. * p.scale.sqrt(),
            500.,
            if active { p.on_accent } else { p.subtle },
        )
        .a11y_hidden(),
    )
}

fn preference(p: Paint, title: &str, description: Option<&str>, options: El) -> El {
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
        col().w_full().gap(8.).child(name.w_full()).child(options)
    } else {
        line().gap(12.).child(name.w(0.).grow(1.)).child(options)
    };
    card(p).key(title).py(8.).child(layout)
}

fn volume(s: &State, p: Paint, station: bool) -> El {
    let ounces = s.journal.prefs.ounces;
    let oz = choice(
        p,
        if station { "fl oz" } else { "oz" },
        "Fluid ounces",
        ounces,
    )
    .on_press(|s: &mut State| s.preferences(|p| p.ounces = true));
    let ml = choice(p, "ml", "Millilitres", !ounces)
        .on_press(|s: &mut State| s.preferences(|p| p.ounces = false));
    if station {
        return card(p).child(
            spread().flex_wrap().child(p.body("Volume unit")).child(
                row()
                    .role("group")
                    .label("Volume unit")
                    .radius(8.)
                    .padding(1.)
                    .border(1., p.line)
                    .child(oz.corners([8., 0., 0., 8.]))
                    .child(ml.corners([0., 8., 8., 0.])),
            ),
        );
    }
    preference(p, "Volume unit", None, row().child(oz).child(ml))
}

fn preferences(s: &State, p: Paint) -> El {
    let prefs = &s.journal.prefs;
    let mut theme = row();
    for (value, label) in [
        (Theme::Auto, "Auto"),
        (Theme::Light, "Light"),
        (Theme::Dark, "Dark"),
    ] {
        theme = theme.child(
            choice(p, label, label, prefs.theme == value)
                .on_press(move |s: &mut State| s.preferences(|p| p.theme = value)),
        );
    }
    let mut sounds = row();
    for (value, label) in [(false, "Off"), (true, "On")] {
        sounds = sounds.child(choice(p, label, label, prefs.sound == value).on_press(
            move |s: &mut State, tx: &mut Tx| {
                s.preferences(|p| p.sound = value);
                if value {
                    s.feedback(tx);
                }
            },
        ));
    }
    let mut units = row();
    for (imperial, label, name) in [
        (true, "lb / in", "lb and in"),
        (false, "kg / cm", "kg and cm"),
    ] {
        units = units.child(
            choice(p, label, name, prefs.imperial == imperial)
                .on_press(move |s: &mut State| s.measurement_unit(imperial)),
        );
    }
    col()
        .w_full()
        .gap(8.)
        .child(volume(s, p, false))
        .child(preference(p, "Height & weight unit", None, units))
        .child(preference(
            p,
            "Sounds",
            Some("A soft chime when you log, on phones that can’t vibrate."),
            sounds,
        ))
        .child(preference(
            p,
            "Appearance",
            Some("Auto follows your device and dims the screen from 8 pm to 7 am."),
            theme,
        ))
}

fn passkeys(s: &State, p: Paint) -> El {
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

fn conflict_detail(s: &State, id: Id) -> String {
    let entries = s.journal.conflict_entries(id);
    let Some(first) = entries.first() else {
        return "This removes all unsynced changes to this entry on this device. The server copy will be kept.".into();
    };
    let child = s
        .journal
        .profile
        .as_ref()
        .and_then(|p| {
            p.my_babies
                .iter()
                .chain(&p.archived_babies)
                .find(|b| b.id == first.baby_id)
        })
        .map(|baby| format!(" for {}", baby.name))
        .unwrap_or_default();
    let kind = first.kind().key();
    let mut detail = match entries.len() {
        1 if s.journal.only_on_this_device(first.id) => {
            format!(
                "This {kind} entry{child} never reached the server. Discarding it deletes the only copy.\n"
            )
        }
        1 => format!(
            "This discards unsynced changes to this {kind} entry{child}. The server copy will be kept.\n"
        ),
        n => format!(
            "This discards unsynced changes to {n} linked {kind} entries{child}. The server copy will be kept.\n"
        ),
    };
    for e in entries {
        detail.push_str(&format!(
            "\n{} at {} · {}",
            local_day(e.started_at).format("%b %-d"),
            clock(e.started_at),
            e.description(&s.journal.prefs)
        ));
    }
    detail
}

fn confirm(s: &State, p: Paint, action: Confirm) -> El {
    let account_detail;
    let (title, detail, button) = match action {
        Confirm::Account => {
            let Some(profile) = &s.journal.profile else {
                return p.help("Loading profile…");
            };
            account_detail = format!(
                "Permanently delete {} and all entries and measurements you logged? If you’re the last caregiver, this also deletes your family and all baby profiles. This cannot be undone.",
                profile.me.email
            );
            (
                "Delete your account?",
                account_detail.as_str(),
                "Permanently delete account",
            )
        }
        Confirm::SignOut if !s.journal.outbox.is_empty() => (
            "Sign out?",
            "Unsynced changes on this device will be lost. Cancel and let them sync first to keep them.",
            "Sign out and discard",
        ),
        Confirm::SignOut => (
            "Sign out?",
            "Your family’s saved logs will be here when you sign back in.",
            "Sign out",
        ),
        Confirm::Archive(id) | Confirm::ArchiveName(id) => {
            let Some(baby) = s
                .journal
                .profile
                .as_ref()
                .and_then(|p| p.my_babies.iter().find(|b| b.id == id))
            else {
                return p.help("This child is no longer active.");
            };
            if matches!(action, Confirm::ArchiveName(_)) {
                let typed = s.fields.get("archive-name");
                return stack()
                    .child(p.field(
                        s,
                        "archive-name",
                        &format!("Enter {} to remove", baby.name.trim()),
                        "Child’s name",
                    ))
                    .child(
                        p.remove("confirm-name", "Remove child")
                            .disable_if(s.busy() || typed.is_empty() || typed != baby.name.trim())
                            .on_press(move |s: &mut State| s.confirm(action)),
                    )
                    .child(
                        p.secondary("cancel", "Cancel")
                            .disable_if(s.busy())
                            .on_press(|s: &mut State| {
                                s.back();
                            }),
                    );
            }
            account_detail = format!(
                "Remove {} for everyone in your family? Running timers will stop. History and measurements are saved. You can restore this child in Settings.",
                baby.name
            );
            ("Remove child?", account_detail.as_str(), "Continue")
        }
        Confirm::Resolve(id) => {
            account_detail = conflict_detail(s, id);
            (
                "Discard local changes?",
                account_detail.as_str(),
                "Discard local changes",
            )
        }
        Confirm::Passkey(_) => (
            "Remove this passkey?",
            "You’ll still be able to sign in by email.",
            "Remove passkey",
        ),
    };
    let mut page = stack();
    if action == Confirm::Account {
        page = page
            .pt(20.)
            .role("alertdialog")
            .label(title)
            .child(p.title(title));
    }
    page.child(p.body(detail).wrap_anywhere())
        .child(
            p.remove("confirm", button)
                .disable_if(s.busy())
                .on_press(move |s: &mut State| s.confirm(action)),
        )
        .child(
            p.secondary("cancel", "Cancel")
                .disable_if(s.busy())
                .on_press(|s: &mut State| {
                    s.back();
                }),
        )
}
