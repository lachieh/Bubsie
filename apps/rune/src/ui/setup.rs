use rune::{Align, El, LiveRegion, Tx, col, row};

use super::{editor, kit::*, privacy};
use crate::{
    State,
    api::Request,
    app::{Confirm, Page},
    forms::{BabySetup, invite_code},
};

pub(super) fn view(s: &State, p: Paint, page: Page) -> El {
    let content = match page {
        Page::Family => family(s, p),
        Page::Join => join(s, p),
        Page::Setup => first_baby(s, p, s.fields.setup.as_ref().expect("setup form")),
        _ => unreachable!(),
    };
    let mut links = line()
        .key("account-links")
        .center()
        .flex_wrap()
        .gap(12.)
        .role("navigation")
        .label("Account and privacy")
        .child(privacy::policy_link(p))
        .child(
            p.link("delete-account", "Delete account")
                .on_press(|s: &mut State| s.open(Page::DeleteAccount)),
        );
    if page == Page::Family {
        links = links.child(
            p.link("sign-out", "Sign out")
                .on_press(|s: &mut State| s.open(Page::Confirm(Confirm::SignOut))),
        );
    }
    content.child(links.mt(24.))
}

fn family(s: &State, p: Paint) -> El {
    let joined = s
        .journal
        .profile
        .as_ref()
        .is_some_and(|p| p.my_household.is_some());
    if joined {
        return col()
            .w_full()
            .items_center()
            .child(p.centered_title("Add your first baby", 30.))
            .child(
                p.centered_text(
                    "Add a baby to begin logging care with your family.",
                    16.,
                    26.,
                    p.subtle,
                )
                .mt(24.),
            )
            .child(
                p.primary("add-baby", "Add baby")
                    .min_h(56.)
                    .mt(48.)
                    .on_press(|s: &mut State| s.baby_form(None)),
            );
    }
    let intro = "Bubsie keeps track of feeds, sleep, and diapers. Most things are a single tap, \
                 and everyone in the family stays caught up.";
    col()
        .w_full()
        .items_center()
        .child(p.centered_text(
            "Welcome. The days are long right now.",
            18.,
            29.25,
            p.subtle,
        ))
        .child(p.centered_title("We've got this.", 30.).mt(8.))
        .child(p.centered_text(intro, 16., 26., p.subtle).mt(24.))
        .child(
            p.primary("create-family", "Let’s get started")
                .min_h(56.)
                .mt(48.)
                .disable_if(s.busy())
                .on_press(|s: &mut State| s.submit(Request::CreateHousehold)),
        )
        .child(
            p.link("join", "Join your partner's family")
                .mt(12.)
                .mb(16.)
                .on_press(|s: &mut State| s.open(Page::Join)),
        )
}

fn submit(p: Paint, key: &str, name: &str, disabled: bool) -> El {
    let (bg, fg) = if disabled {
        (p.line, p.muted)
    } else {
        (p.primary_fill, p.on_accent)
    };
    p.button(key, name)
        .min_h(56.)
        .w_full()
        .px(16.)
        .fill(bg)
        .disabled(disabled)
        .child(p.label(name, 16., 600., fg).wrap().shrink().a11y_hidden())
}

fn hint(p: Paint, text: &str) -> El {
    p.centered_text(text, 14., 20., p.subtle)
        .key("form-hint")
        .min_h(20.)
        .live_region(LiveRegion::Polite)
}

fn join(s: &State, p: Paint) -> El {
    let value = s.fields.get("join");
    let valid = invite_code(value).is_some();
    let remaining = 8usize.saturating_sub(value.chars().filter(|c| c.is_ascii_hexdigit()).count());
    let message = match remaining {
        _ if valid => String::new(),
        8 => "The code is 8 letters and numbers.".to_owned(),
        0 => "Check the 8 characters from the invite.".to_owned(),
        1 => "1 more character to go.".to_owned(),
        n => format!("{n} more characters to go."),
    };
    let instructions = "Enter the code from their invite. If they sent you a link, \
                        opening it fills this in for you.";
    col()
        .w_full()
        .items_center()
        .child(p.centered_title("Join your partner", 30.))
        .child(p.centered_text(instructions, 16., 24., p.subtle).mt(8.))
        .child(p.legend("Invite code").min_h(20.).mt(40.).a11y_hidden())
        .child(
            p.form_input(s, "join", "Invite code", "a1b2c3d4")
                .align(Align::Center)
                .h(34. + 28. * p.scale)
                .mt(12.),
        )
        .child(
            submit(p, "join-family", "Join family", !valid || s.busy())
                .mt(12.)
                .on_press(State::join),
        )
        .child(hint(p, &message).mt(12.))
        .child(
            p.link("new-family", "No code? Set up a new family instead")
                .mt(24.)
                .on_press(|s: &mut State| {
                    s.back();
                }),
        )
}

fn first_baby(s: &State, p: Paint, setup: &BabySetup) -> El {
    let message = match (
        s.fields.get("name").is_empty(),
        s.fields.get("date").is_empty(),
    ) {
        (true, true) => "Add a name and birthday to continue.",
        (true, false) => "Add a name to continue.",
        (false, true) => "Add a birthday to continue.",
        _ => "",
    };
    let mut page = col()
        .w_full()
        .child(p.centered_title("Tell us about your little one", 30.))
        .child(
            p.centered_text(
                "Just a name and birthday to start. You can change these later.",
                14.,
                20.,
                p.subtle,
            )
            .mt(8.),
        )
        .child(p.legend("Name").mt(32.).a11y_hidden())
        .child(
            p.form_input(s, "name", "Name", "What do you call them?")
                .mt(4.),
        )
        .child(editor::date(s, p, "Birthday").mt(16.))
        .child(p.rule().mt(24.))
        .child(
            p.button("more", "Add more")
                .w_full()
                .justify_between()
                .min_h(48.)
                .mt(8.)
                .description("Weight, gender, partner (optional)")
                .expanded(setup.expanded)
                .child(
                    row()
                        .center_y()
                        .shrink()
                        .flex_wrap()
                        .gap(4.)
                        .a11y_hidden()
                        .child(p.label("Add more", 16., 500., p.ink))
                        .child(
                            p.label("weight, gender, partner (optional)", 14., 400., p.subtle)
                                .wrap()
                                .shrink(),
                        ),
                )
                .child(glyph(
                    if setup.expanded { "up" } else { "down" },
                    20.,
                    p.subtle,
                    Stroke::Bold,
                ))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    if let Some(setup) = &mut s.fields.setup {
                        setup.expanded = !setup.expanded;
                        setup.gender_menu = false;
                    }
                }),
        );
    if setup.expanded {
        page = page
            .child(weight(s, p, setup).key("birth-weight").mt(8.))
            .child(gender(s, p, setup).key("birth-gender").mt(16.))
            .child(
                optional(p, "Invite your partner")
                    .key("partner-title")
                    .mt(16.),
            )
            .child(
                p.centered_text(
                    "We'll email them a link to join your family.",
                    14.,
                    20.,
                    p.subtle,
                )
                .key("partner-help")
                .align(Align::Start)
                .mt(4.),
            )
            .child(
                p.form_input(
                    s,
                    "partner",
                    "Invite your partner (optional)",
                    "partner@email.com",
                )
                .mt(8.),
            );
    }
    page.child(
        submit(
            p,
            "save-baby",
            "Start tracking",
            !message.is_empty() || s.busy(),
        )
        .mt(24.)
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.save_baby(None);
        }),
    )
    .child(hint(p, message).mt(8.))
}

fn optional(p: Paint, name: &str) -> El {
    row()
        .max_w(p.width)
        .center_y()
        .flex_wrap()
        .gap(4.)
        .a11y_hidden()
        .child(p.legend(name).wrap().shrink())
        .child(p.label("(optional)", 14., 400., p.subtle))
}

fn weight(s: &State, p: Paint, setup: &BabySetup) -> El {
    let mut units = row()
        .padding(3.)
        .radius(12.)
        .border(1., p.line)
        .role("group")
        .label("Weight unit");
    for (key, grams) in [("lb", false), ("g", true)] {
        let active = setup.grams == grams;
        let color = if active { p.on_accent } else { p.muted };
        let mut control = p
            .button(key, key)
            .min_w(52.)
            .checked(active)
            .radius(8.)
            .child(p.label(key, 14., 500., color).a11y_hidden())
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                if let Err(message) = s.fields.setup_unit(grams) {
                    s.warn(message);
                } else {
                    s.error = None;
                }
            });
        if active {
            control = control.fill(p.primary_fill);
        }
        units = units.child(control);
    }
    let field = |key: &'static str, title: &str| {
        col()
            .w_full()
            .gap(6.)
            .child(p.label(title, 12., 400., p.muted).min_h(16.).a11y_hidden())
            .child(p.form_input(s, key, title, ""))
    };
    let inputs = if setup.grams {
        field("weight", "Grams")
    } else {
        editor::paired_fields(
            p,
            field("weight", "Pounds"),
            field("weightOz", "Ounces"),
            1.,
        )
    };
    col()
        .w_full()
        .gap(16.)
        .role("group")
        .label("Birth weight (optional)")
        .child(
            spread()
                .flex_wrap()
                .child(optional(p, "Birth weight"))
                .child(units),
        )
        .child(inputs)
}

fn gender(s: &State, p: Paint, setup: &BabySetup) -> El {
    let selected = s.fields.get("gender");
    let value = editor::GENDERS
        .iter()
        .find(|(key, _)| *key == selected)
        .map_or("Prefer not to say", |(_, label)| *label);
    let mut group = col().w_full().gap(4.).child(optional(p, "Gender")).child(
        p.button("gender", "Gender (optional)")
            .expanded(setup.gender_menu)
            .description(value)
            .w_full()
            .justify_between()
            .min_h(49.)
            .px(17.)
            .fill(p.panel)
            .border(1., p.line)
            .child(
                p.label(value, 16., 400., p.fg)
                    .wrap()
                    .shrink()
                    .a11y_hidden(),
            )
            .child(glyph(
                if setup.gender_menu { "up" } else { "down" },
                16.,
                p.ink,
                Stroke::Bold,
            ))
            .on_press(|s: &mut State, tx: &mut Tx| {
                tx.blur();
                if let Some(setup) = &mut s.fields.setup {
                    setup.gender_menu = !setup.gender_menu;
                    if setup.gender_menu {
                        tx.scroll_into_view("gender-options");
                    }
                }
            }),
    );
    if setup.gender_menu {
        let mut choices = line()
            .flex_wrap()
            .key("gender-options")
            .role("group")
            .label("Gender");
        for (key, label) in editor::GENDERS {
            choices = choices.child(p.chip(label, label, selected == key).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    s.fields.set("gender", key);
                    if let Some(setup) = &mut s.fields.setup {
                        setup.gender_menu = false;
                    }
                    tx.focus("gender", false);
                },
            ));
        }
        group = group.child(choices);
    }
    group
}
