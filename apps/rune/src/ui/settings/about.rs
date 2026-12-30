use rune::El;

use super::parts::*;
use crate::{
    State,
    app::{Page, Setting},
    ui::kit::*,
};

fn server(s: &State) -> String {
    s.web.origin().ascii_serialization()
}

pub(super) fn nav(s: &State, p: Paint) -> El {
    setting_row(p, "info", Setting::About, &server(s))
}

pub(super) fn page(s: &State, p: Paint) -> El {
    stack()
        .gap(20.)
        .child(section(
            p,
            "Server",
            card(p).child(p.body(server(s)).min_h(20.).wrap_anywhere()),
        ))
        .child(group(
            p,
            vec![
                nav_row(
                    p,
                    "shield",
                    Page::Privacy,
                    "Privacy policy",
                    "What Bubsie stores and who can see it",
                ),
                nav_row(
                    p,
                    "note",
                    Page::Licenses,
                    "Open source licenses",
                    "The software and fonts in this app",
                ),
            ],
        ))
}

pub(super) fn licenses(p: Paint) -> El {
    let mut page = stack();
    for (name, notice) in [
        ("Rune", include_str!("../../../assets/Rune-MIT.txt")),
        (
            "Plus Jakarta Sans",
            include_str!("../../../../web/public/fonts/PlusJakartaSans-OFL.txt"),
        ),
        (
            "Instrument Serif",
            include_str!("../../../../web/public/fonts/InstrumentSerif-OFL.txt"),
        ),
    ] {
        page = page.child(p.section(name));
        for paragraph in notice.trim().split("\n\n") {
            page = page.child(p.help(paragraph.replace('\n', " ")).wrap_anywhere());
        }
    }
    page
}
