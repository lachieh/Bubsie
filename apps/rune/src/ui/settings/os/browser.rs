use rune::El;

use super::super::parts::*;
use crate::{State, app::Page, platform, ui::kit::*};

pub(super) fn sections(p: Paint, page: Page) -> Vec<El> {
    match page {
        Page::Settings => install(p).into_iter().collect(),
        _ => vec![],
    }
}

fn install(p: Paint) -> Option<El> {
    let body = match platform::installation().as_str() {
        "installed" => card(p).child(p.body("App installed").role("status")),
        "available" => card(p)
            .gap(8.)
            .child(p.help("Add Bubsie to your home screen for one-tap access — works offline too."))
            .child(
                form_button(p, "install", "Install Bubsie")
                    .w_full()
                    .on_press(|_: &mut State| platform::install()),
            ),
        _ => return None,
    };
    Some(section(p, "Install", body))
}
