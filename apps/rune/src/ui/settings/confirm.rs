use rune::{El, Family, TextStyle, text};

use crate::{
    State,
    api::Untrusted,
    app::Confirm,
    model::{Id, clock, local_day},
    ui::kit::*,
};

fn conflict_detail(s: &State, id: Id) -> String {
    const KEPT: &str = "Anything already on the server will be kept.";
    let entries = s.journal.conflict_entries(id);
    let Some(first) = entries.first() else {
        return format!("This discards all unsynced changes to this entry. {KEPT}");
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
    let which = match entries.len() {
        1 => format!("this {kind} entry"),
        n => format!("{n} linked {kind} entries"),
    };
    let mut detail = format!("This discards unsynced changes to {which}{child}. {KEPT}\n");
    for e in entries {
        detail.push_str(&format!(
            "\n{} at {} · {}",
            local_day(e.started_at).format("%b %-d"),
            clock(e.started_at),
            e.description(&s.journal.prefs)
        ));
        if s.journal.may_be_only_copy(e.id) {
            detail.push_str(" · May be the only copy");
        }
    }
    detail
}

fn certificate(s: &State, p: Paint, server: &Untrusted) -> El {
    let reason = if server.changed {
        format!(
            "{} is using a different certificate from the one you trusted. Continue only if you replaced it.",
            server.address
        )
    } else {
        format!(
            "Bubsie can’t verify the certificate at {}. That’s normal if you made it yourself.",
            server.address
        )
    };
    let pairs: Vec<_> = server.fingerprint.split(':').collect();
    let lines: Vec<_> = pairs.chunks(8).map(|line| line.join(" ")).collect();
    let size = (15. * p.scale).min(p.width / 15.);
    stack()
        .child(p.body(reason).wrap_anywhere())
        .child(p.body(
            "Compare this SHA-256 fingerprint with the one on your server. If they differ, someone could be intercepting your connection.",
        ))
        .child(
            text(lines.join("\n"))
                .font(TextStyle::new(size, 500.).lh(size * 1.6).family(Family::Mono))
            .color(p.fg)
            .key("fingerprint")
            .label(format!("Fingerprint {}", pairs.join(" "))),
        )
        .child(
            if server.changed {
                p.remove("trust", "Trust the new certificate")
            } else {
                p.primary("trust", "Trust this certificate")
            }
                .disable_if(s.busy())
                .on_press(|s: &mut State| s.confirm(Confirm::Certificate)),
        )
        .child(
            p.secondary("cancel", "Cancel")
                .disable_if(s.busy())
                .on_press(|s: &mut State| {
                    s.back();
                }),
        )
}

pub(super) fn page(s: &State, p: Paint, action: Confirm) -> El {
    let account_detail;
    let (title, detail, button) = match action {
        #[cfg(any(target_os = "android", test, feature = "scenes"))]
        Confirm::PinPartnerTimers(id) => {
            let Some(baby) = s
                .journal
                .profile
                .as_ref()
                .and_then(|p| p.my_babies.iter().find(|b| b.id == id))
            else {
                return p.help("This child is no longer active.");
            };
            return stack()
                .child(p.body(format!(
                    "Show elapsed time in the status bar for this timer and future timers a partner starts for {}?",
                    baby.name
                )).wrap_anywhere())
                .child(p.help("You can turn this off in Settings → Timer notifications."))
                .child(p.primary("pin-partner", "Pin automatically")
                    .disable_if(s.busy() || !s.can_pin_partner_timers())
                    .on_press(move |s: &mut State| s.confirm(action)))
                .child(p.secondary("keep-off", "Keep off").on_press(|s: &mut State| { s.back(); }));
        }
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
        Confirm::Certificate => {
            let Some(ask) = &s.untrusted else {
                return p.help("This server doesn’t need your approval any more.");
            };
            return certificate(s, p, &ask.server);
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
