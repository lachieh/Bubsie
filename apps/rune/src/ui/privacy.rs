use std::sync::LazyLock;

use rune::{El, Tx};
use serde::Deserialize;

use super::{copy, kit::*};
use crate::{State, app::Page};

#[derive(Deserialize)]
struct Policy {
    updated: String,
    contact: String,
    intro: String,
    sections: Vec<Section>,
}

#[derive(Deserialize)]
struct Section {
    title: String,
    paragraphs: Vec<String>,
}

static POLICY: LazyLock<Policy> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../web/src/lib/privacy.json"))
        .expect("bundled Bubsie privacy policy")
});

pub fn policy_link(p: Paint) -> El {
    p.link("privacy", "Privacy policy")
        .on_press(|s: &mut State| s.open(Page::Privacy))
}

pub fn account_links(p: Paint) -> El {
    rune::col()
        .w_full()
        .px(16.)
        .radius(12.)
        .fill(p.colors.get("neutral-50"))
        .child(policy_link(p).w_full().justify_start().px(0.))
        .child(p.rule())
        .child(
            p.button("delete-account", "Delete account")
                .w_full()
                .justify_start()
                .child(
                    p.label("Delete account", 14., 500., p.danger)
                        .shrink()
                        .wrap()
                        .a11y_hidden(),
                )
                .on_press(|s: &mut State| s.open(Page::DeleteAccount)),
        )
}

fn policy(p: Paint) -> El {
    let mut page = stack()
        .child(p.title("Privacy policy"))
        .child(p.help(format!("Last updated {}", POLICY.updated)))
        .child(p.body(&POLICY.intro))
        .child(p.link("public-policy", "Open policy in browser").on_press(
            |s: &mut State, tx: &mut Tx| {
                let url = s.web.join("/privacy").expect("Bubsie origin");
                if tx.open_url(url.as_str()).is_err() {
                    s.warn(format!("Read the policy at {url}"));
                }
            },
        ));
    for section in &POLICY.sections {
        page = page.child(p.section(&section.title));
        for paragraph in &section.paragraphs {
            page = page.child(p.body(paragraph));
        }
    }
    page.child(p.body(&POLICY.contact).wrap_anywhere())
        .child(copy(
            p,
            "copy-support",
            "Copy support email",
            POLICY.contact.to_owned(),
        ))
}

fn request(s: &State, p: Paint, email: &str) -> El {
    let mut page = stack()
        .child(p.title("Delete account"))
        .child(p.body(email).wrap_anywhere())
        .child(p.help(s.web.origin().ascii_serialization()))
        .child(p.section("What will be deleted"))
        .child(p.body("Bubsie permanently deletes your account, passkeys and the entries and measurements you created, including their notes. All your devices lose server access."))
        .child(p.section("What happens to your family"))
        .child(p.body("Other caregivers keep the baby profiles and the records they created, including edits and notes you added to those records. The invitation code changes. If you’re the last caregiver, Bubsie deletes the family, baby profiles and all remaining records."));
    if !s.journal.outbox.is_empty() {
        page = page.child(p.body("Unsent changes on this device will be lost."));
    }
    let action = if s.deletion_delay() > 0 {
        "Enter deletion code"
    } else {
        "Send deletion code"
    };
    page.child(p.help("Requesting a code leaves your account active. You’ll review the deletion before confirming."))
        .child(p.primary("request-deletion", action).disable_if(s.busy()).on_press(State::request_deletion))
        .child(policy_link(p))
}

fn code(s: &State, p: Paint, email: &str) -> El {
    let wait = s.deletion_delay();
    let resend = if wait > 0 {
        format!("Send again in {wait}s")
    } else {
        "Send another code".into()
    };
    stack()
        .child(p.title("Check your email"))
        .child(
            p.body(format!(
                "Enter the 8 digits sent to {email}. Use the latest email within 15 minutes."
            ))
            .wrap_anywhere(),
        )
        .child(p.field(s, "deletion", "Deletion code", "8 digits"))
        .child(
            p.primary("review-deletion", "Review deletion")
                .disable_if(s.busy())
                .on_press(State::review_deletion),
        )
        .child(
            p.secondary("resend-deletion", &resend)
                .disable_if(s.busy() || wait > 0)
                .on_press(State::request_deletion),
        )
        .child(p.help("Check your spam folder if the email hasn’t arrived. Never share this code."))
}

pub fn page(s: &State, p: Paint) -> El {
    match s.page {
        Page::Privacy => policy(p),
        Page::AccountDeleted => stack()
            .pt(32.)
            .child(wordmark(p, 34.))
            .child(p.title("Account deleted"))
            .child(p.body("Your account has been deleted. Your devices can no longer access the server with this account."))
            .child(p.help("Clear local app or browser data on other devices and remove any saved passkey from your password manager."))
            .child(p.primary("continue", "Continue").on_press(|s: &mut State| s.root(Page::Login))),
        Page::DeleteAccount | Page::DeletionCode => {
            let Some(profile) = &s.journal.profile else { return p.help("Loading profile…") };
            if s.page == Page::DeletionCode {
                code(s, p, &profile.me.email)
            } else {
                request(s, p, &profile.me.email)
            }
        }
        _ => unreachable!(),
    }
}
