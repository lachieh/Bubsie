use rune::{El, Share, Tx, col, row};

use super::{account::identity, parts::*};
use crate::{
    State,
    app::{Confirm, Page, Setting},
    model::{Baby, Profile, User, age},
    ui::{copy, kit::*},
};

fn partner(profile: &Profile) -> Option<&User> {
    profile
        .household_members
        .iter()
        .find(|u| u.id != profile.me.id)
}

pub(super) fn nav(profile: &Profile, p: Paint) -> El {
    let value = match partner(profile) {
        Some(user) => format!("You and {}", user.name.as_deref().unwrap_or(&user.email)),
        None if !profile.archived_babies.is_empty() => {
            "Invite your partner or restore a child".into()
        }
        None => "Invite your partner".into(),
    };
    setting_row(p, "user", Setting::Family, &value)
}

pub(super) fn babies(s: &State, p: Paint, profile: &Profile) -> El {
    let multiple = profile.my_babies.len() > 1;
    col()
        .key("babies")
        .w_full()
        .gap(8.)
        .child(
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
        )
        .children(
            profile
                .my_babies
                .iter()
                .map(|baby| baby_row(s, p, baby, multiple)),
        )
}

pub(super) fn page(s: &State, p: Paint) -> El {
    let Some(profile) = &s.journal.profile else {
        return p.help("Loading profile…");
    };
    let mut page = stack().gap(20.);
    if let Some(partner) = partner(profile) {
        page = page.child(section(p, "Partner", identity(partner, p, true)));
    } else if let Some(family) = &profile.my_household {
        page = page.child(section(
            p,
            "Partner",
            partner_invite(s, p, &family.invite_code),
        ));
    }
    if !profile.can_manage_babies || s.journal.prefs.station {
        return page;
    }
    if !profile.archived_babies.is_empty() {
        let restore = profile.archived_babies.iter().map(|baby| {
            let (id, name) = (baby.id, baby.name.clone());
            p.link(&format!("restore-{id}"), &format!("Restore {name}"))
                .px(0.)
                .disable_if(s.busy())
                .on_press(move |s: &mut State| {
                    s.submit(crate::api::Request::Archive(id, name.clone(), None))
                })
        });
        page = page.child(section(
            p,
            "Removed children",
            col().w_full().items_start().children(restore),
        ));
    }
    if !profile.my_babies.is_empty() {
        let remove = profile.my_babies.iter().map(|baby| {
            let id = baby.id;
            p.link(&format!("remove-{id}"), &format!("Remove {}", baby.name))
                .px(0.)
                .on_press(move |s: &mut State| s.open(Page::Confirm(Confirm::Archive(id))))
        });
        page = page.child(section(
            p,
            "Remove a child",
            col()
                .w_full()
                .items_start()
                .child(hint(
                    p,
                    "Their history and measurements are kept, and you can restore them here.",
                ))
                .children(remove),
        ));
    }
    page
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
