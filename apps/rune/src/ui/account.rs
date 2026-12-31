use qrcode::{QrCode, types::Color as Module};
use rune::{Align, Color, El, OwnedIcon, col, icon, row};

use super::{copy, kit::*};
use crate::{
    State,
    api::Request,
    app::{Confirm, Page, Transfer},
    model::elapsed,
};

pub fn page(s: &State, p: Paint, height: f32) -> El {
    match s.page {
        Page::Loading => loading(s, p, height),
        Page::Login => login(s, p),
        Page::Mail | Page::PasteLink => mail(s, p),
        Page::AppLink => app_link(s, p),
        Page::Device => device(s, p),
        Page::Approve => approve(s, p),
        Page::Redirect => redirect(s, p),
        _ => unreachable!(),
    }
}

fn loading(s: &State, p: Paint, height: f32) -> El {
    if s.recovering() {
        let mut page = stack()
            .pt((height * 0.14).max(16.))
            .child(p.title("Keep your unsynced entries"))
            .child(p.body("Your session ended before all entries were saved. Keep Bubsie open and free up storage, then retry. Sign back in with the same account to sync."));
        if s.can_retry_startup() {
            page = page
                .child(
                    p.primary("retry", "Retry")
                        .on_press(|s: &mut State| s.retry(None)),
                )
                .child(super::confirm_button(
                    p,
                    Confirm::SignOut,
                    "Discard changes",
                ));
        } else {
            page = page.child(p.help("Saving on this device…").role("status"));
        }
        return page;
    }
    let mut page = stack()
        .pt((height * 0.32).max(16.))
        .items_center()
        .child(wordmark(p, 42.))
        .child(p.help("Opening your log…").role("status"));
    if s.can_retry_startup() {
        page = page.child(
            p.primary("try-again", "Try again")
                .on_press(|s: &mut State| s.retry(None)),
        );
        if s.owner.is_some() {
            page = page.child(super::confirm_button(p, Confirm::SignOut, "Sign out"));
        }
    }
    page
}

fn approve(s: &State, p: Paint) -> El {
    let label = if s.owner.is_some() {
        "Approve device"
    } else {
        "Sign in to approve"
    };
    stack()
        .child(p.title("Pair a device"))
        .child(p.help(
            "Enter the code shown on the station. It will have access to your family’s logs.",
        ))
        .child(p.field(s, "code", "Pairing code", "ABCD EFGH"))
        .child(
            p.primary("approve", label)
                .disable_if(s.busy())
                .on_press(State::approve_code),
        )
        .child(
            p.link("redirect", "Use my own server")
                .on_press(|s: &mut State| {
                    if s.code().is_some() {
                        s.open(Page::Redirect);
                    }
                }),
        )
}

fn redirect(s: &State, p: Paint) -> El {
    let waiting = s.redirect_deadline.is_some();
    let label = if waiting {
        "Waiting for your station…"
    } else {
        "Continue"
    };
    stack()
        .child(p.title("Connect a station"))
        .child(p.help(
            "Your station will switch to this Bubsie server. You’ll approve the device there.",
        ))
        .child(p.field(s, "server", "Server address", "https://family.example.com"))
        .child(
            p.primary("redirect", label)
                .disable_if(waiting || s.busy())
                .on_press(State::connect),
        )
}

fn login(s: &State, p: Paint) -> El {
    let mut page = col()
        .w_full()
        .items_center()
        .child(
            line()
                .center()
                .gap(12.)
                .min_h(44.)
                .child(brand_icon(36.))
                .child(p.serif("Bubsie", 24., p.colors.get("neutral-900"))),
        )
        .child(sign_in(s, p).mt(40.))
        .child(
            p.link("advanced", "Advanced")
                .expanded(s.advanced)
                .disable_if(s.busy())
                .on_press(|s: &mut State, tx: &mut rune::Tx| {
                    tx.blur();
                    s.toggle_advanced();
                    if s.advanced {
                        tx.scroll_into_view("server-options");
                    }
                }),
        );
    if s.advanced {
        let help = "Use the web address of a Bubsie server you trust. \
                    This device remembers it when you’re signed out.";
        let mut options = stack()
            .key("server-options")
            .gap(12.)
            .py(12.)
            .child(
                p.label("Server URL", 14., 600., p.fg)
                    .min_h(20.)
                    .a11y_hidden(),
            )
            .child(p.form_input(s, "server", "Server URL", "https://family.example.com"))
            .child(
                p.centered_text(help, 14., 22.75, p.muted)
                    .align(Align::Start),
            )
            .child(
                p.secondary("save-server", "Save server")
                    .disable_if(s.busy())
                    .on_press(|s: &mut State, tx: &mut rune::Tx| {
                        tx.blur();
                        s.connect();
                    }),
            );
        if s.login_server() != &crate::api::default_web() {
            options = options.child(
                p.link("default-server", "Use default")
                    .self_center()
                    .disable_if(s.busy())
                    .on_press(|s: &mut State, tx: &mut rune::Tx| {
                        tx.blur();
                        s.submit(Request::SaveServer(crate::api::default_web()));
                    }),
            );
        }
        page = page.child(options);
    }
    page.child(super::privacy::policy_link(p))
}

fn sign_in(s: &State, p: Paint) -> El {
    let disabled = s.busy() || s.editing_server();
    #[cfg(target_arch = "wasm32")]
    if s.login_server() != &s.web {
        let server = s.login_server();
        let url = server.join("/auth/login").expect("Bubsie origin");
        return stack()
            .child(p.centered_title("Sign in on your server", 24.))
            .child(
                p.centered_text(server.origin().ascii_serialization(), 16., 24., p.ink)
                    .wrap_anywhere(),
            )
            .child(
                p.primary("open-server", "Open server")
                    .disable_if(disabled)
                    .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                        if tx.open_url_same_tab_redacted(url.as_str()).is_err() {
                            s.warn("Couldn’t open your server. Check the address in Advanced.");
                        }
                    }),
            )
            .mb(16.);
    }
    if crate::api::is_demo(&s.web) {
        return demo(s, p, disabled);
    }
    let mut intro = col()
        .w_full()
        .gap(4.)
        .child(p.centered_title("Sign in or get started", 24.))
        .child(p.centered_text(
            "We’ll email you a sign-in link and a six-digit code.",
            14.,
            20.,
            p.weak,
        ));
    if s.web != crate::api::default_web() {
        intro = intro.child(
            p.centered_text(s.web.origin().ascii_serialization(), 14., 20., p.muted)
                .wrap_anywhere(),
        );
    }
    let form = stack()
        .gap(12.)
        .child(p.form_input(s, "email", "Email address", "you@example.com"))
        .child(
            p.primary("send-link", "Continue with email")
                .min_h(48.)
                .disable_if(disabled)
                .on_press(State::send_link),
        )
        .child(
            line()
                .gap(12.)
                .py(4.)
                .child(p.rule().w(0.).grow(1.))
                .child(p.label("or", 12., 400., p.subtle).min_h(16.))
                .child(p.rule().w(0.).grow(1.)),
        )
        .child(
            p.button("passkey", "Sign in with a passkey")
                .w_full()
                .min_h(50.)
                .px(12.)
                .fill(p.panel)
                .border(1., p.line)
                .child(glyph_icon("passkey", 20., p.ink))
                .child(
                    p.label("Sign in with a passkey", 16., 600., p.ink)
                        .shrink()
                        .wrap()
                        .a11y_hidden(),
                )
                .disable_if(disabled)
                .on_press(|s: &mut State| s.passkey(false)),
        );
    col()
        .w_full()
        .child(intro)
        .child(form.mt(40.))
        .child(other_ways(p, disabled))
}

fn other_ways(p: Paint, disabled: bool) -> El {
    line()
        .center()
        .flex_wrap()
        .child(
            p.link("device", "Set up a station")
                .disable_if(disabled)
                .on_press(|s: &mut State| s.open(Page::Device)),
        )
        .child(
            p.link("paste", "Use a link")
                .disable_if(disabled)
                .on_press(|s: &mut State| s.open(Page::PasteLink)),
        )
}

// Store reviewers get a fictional family, so there is no email to wait for.
fn demo(s: &State, p: Paint, disabled: bool) -> El {
    col()
        .w_full()
        .child(
            col()
                .w_full()
                .gap(4.)
                .child(p.centered_title("Sign in to demo", 24.))
                .child(p.centered_text(
                    "This server has sample families for app reviewers.",
                    14.,
                    20.,
                    p.weak,
                ))
                .child(
                    p.centered_text(s.web.origin().ascii_serialization(), 14., 20., p.muted)
                        .wrap_anywhere(),
                ),
        )
        .child(
            stack()
                .gap(12.)
                .mt(40.)
                .child(p.form_input(s, "email", "Demo email", "you@example.com"))
                .child(p.form_input(s, "password", "Demo password", "Password"))
                .child(
                    p.primary("send-link", "Sign in to demo")
                        .min_h(48.)
                        .disable_if(disabled)
                        .on_press(State::send_link),
                ),
        )
        .child(other_ways(p, disabled))
}

fn app_link(s: &State, p: Paint) -> El {
    let page = stack()
        .items_center()
        .gap(16.)
        .child(p.centered_title("Return to the Bubsie app", 24.))
        .child(p.centered_text(
            "Enter the six-digit code from your email in the app that requested it. You can close this page.",
            16., 24., p.subtle,
        ));
    if s.owner.is_some() {
        return page;
    }
    page.child(
        p.secondary("browser-sign-in", "Sign in to this browser instead")
            .mt(12.)
            .disable_if(s.busy())
            .on_press(State::continue_in_browser),
    )
    .child(p.centered_text("Signing in here will use up the code.", 14., 21., p.subtle))
}

fn mail(s: &State, p: Paint) -> El {
    let mut page = col()
        .w_full()
        .items_center()
        .child(
            col()
                .size(64., 64.)
                .radius(32.)
                .center()
                .fill(p.colors.get("success-100"))
                .child(glyph(
                    "mail",
                    32.,
                    p.colors.get("success-600"),
                    Stroke::Bold,
                )),
        )
        .child(p.centered_title("Check your email", 24.).mt(24.));
    if s.page == Page::PasteLink {
        return page.child(paste_link(s, p));
    }
    let remaining = s.resend_delay().unwrap_or_default();
    let resend = if remaining == 0 {
        "Resend email".into()
    } else {
        format!("Resend email in {remaining}s")
    };
    page = page.child(
        p.label(s.fields.get("email"), 16., 500., p.fg)
            .min_h(24.)
            .wrap_anywhere()
            .align(Align::Center)
            .mt(8.),
    );
    if s.sign_in_request().is_some() {
        page = page
            .child(p.centered_text(
                "Tap the link in your email or enter the six-digit code below. Both expire in 15 minutes.",
                14., 21., p.subtle,
            ).mt(16.))
            .child(p.form_input(s, "sign-in-code", "Sign-in code", "6 digits").mt(24.))
            .child(p.primary("verify-code", "Sign in")
                .min_h(48.)
                .mt(12.)
                .disable_if(s.busy())
                .on_press(State::verify_code));
    } else {
        page = page.child(paste_link(s, p));
    }
    page.child(
        p.link("resend", &resend)
            .mt(20.)
            .disable_if(s.busy() || remaining > 0)
            .on_press(State::send_link),
    )
    .child(
        p.link("change-email", "Use a different email")
            .disable_if(s.busy())
            .on_press(|s: &mut State| {
                s.back();
            }),
    )
}

fn paste_link(s: &State, p: Paint) -> El {
    let help = if s.page == Page::PasteLink {
        "Paste a sign-in or invitation link from your Bubsie email."
    } else if cfg!(target_arch = "wasm32") {
        "Open the link in your email or paste it below. It works once and expires in 15 minutes."
    } else {
        "This server only sends a link. Copy it before opening it and paste it here to sign in."
    };
    stack()
        .gap(12.)
        .mt(20.)
        .child(p.centered_text(help, 14., 21., p.subtle))
        .child(p.form_input(s, "link", "Sign-in or invitation link", "Paste link"))
        .child(
            p.primary("verify", "Continue")
                .min_h(48.)
                .disable_if(s.busy())
                .on_press(State::verify_link),
        )
}

fn qr(value: &str, size: f32) -> El {
    let Ok(code) = QrCode::new(value) else {
        return pad(0.);
    };
    let width = code.width();
    let mut path = String::new();
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == Module::Dark {
                path.push_str(&format!("M{} {}h1v1h-1Z", x + 4, y + 4));
            }
        }
    }
    let body = format!(r#"<path fill="currentColor" d="{path}"/>"#);
    let image = OwnedIcon::from_parts("station-qr", (width + 8) as f32, body);
    icon(image, size)
        .fill(Color::WHITE)
        .color(Color::BLACK)
        .role("img")
        .label("Station pairing QR code")
}

fn device(s: &State, p: Paint) -> El {
    if let Some(transfer) = s.transfer.clone() {
        let (title, detail, button) = match &transfer {
            Transfer::Leave { to, .. } => (
                "Switch server?",
                format!(
                    "A phone asked this station to move to {}. Continue only if this is your Bubsie server.",
                    to.origin().ascii_serialization()
                ),
                "Open server",
            ),
            #[cfg(target_arch = "wasm32")]
            Transfer::Arrive { code, from } => (
                "Pair this station?",
                format!(
                    "Use code {code} from {} to pair with {}. Check that the code matches your phone.",
                    from.origin().ascii_serialization(),
                    s.web.origin().ascii_serialization()
                ),
                "Continue pairing",
            ),
        };
        return stack()
            .child(p.title(title))
            .child(p.help(detail).wrap_anywhere())
            .child(
                p.primary("transfer", button).disable_if(s.busy()).on_press(
                    move |s: &mut State, tx: &mut rune::Tx| transfer.clone().accept(s, tx),
                ),
            );
    }
    let mut page = stack().child(p.title("Set up a station")).child(p.help(
        "On your phone, scan this code or open Settings → Pair a device and enter the code below.",
    ));
    if let Some(link) = &s.pairing {
        let url = State::pairing_url(&s.web, &link.code);
        page = page.child(
            p.card()
                .items_center()
                .child(qr(url.as_str(), 216_f32.min(p.width - 32.)))
                .child(label(&link.code, 30. * p.scale.sqrt(), 700., p.fg))
                .child(p.help(format!("Expires in {}", elapsed(link.expires_at - s.now))))
                .child(copy(p, "copy-link", "Copy pairing link", url.into())),
        );
    } else {
        page = page.child(
            p.primary("new-code", "Get a new code")
                .disable_if(s.busy())
                .on_press(|s: &mut State| s.submit(Request::Device)),
        );
    }
    page.child(
        row().w_full().center().child(
            p.small(s.web.origin().ascii_serialization())
                .shrink()
                .truncate(),
        ),
    )
}
