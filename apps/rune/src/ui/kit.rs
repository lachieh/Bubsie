use std::{collections::HashMap, sync::LazyLock};

use rune::{
    Align, Autocapitalize, Autofill, Color, El, EnterKeyHint, Family, InputMode, OwnedIcon,
    TextStyle, Tx, col, el, icon, row, text, text_input,
};

use super::palette::Palette;
use crate::{State, model::Kind};

pub trait ControlState {
    fn disable_if(self, disabled: bool) -> Self;
}

impl ControlState for El {
    fn disable_if(self, disabled: bool) -> Self {
        if disabled {
            self.disabled(true).dim(0.5)
        } else {
            self
        }
    }
}

#[derive(Clone, Copy)]
pub struct Paint {
    pub width: f32,
    pub short_date: &'static str,
    pub scale: f32,
    pub colors: &'static Palette,
    pub bg: Color,
    pub weak: Color,
    pub subtle: Color,
    pub ink: Color,
    pub primary_fill: Color,
    pub border: Color,
    pub panel: Color,
    pub line: Color,
    pub soft: Color,
    pub fg: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
}

impl Paint {
    pub fn new(dark: bool, night: bool, width: f32, scale: f32, locale: Option<&str>) -> Self {
        let colors = if night {
            Palette::night()
        } else {
            Palette::for_theme(dark)
        };
        Self {
            width,
            short_date: match locale.unwrap_or("en-US").split(['-', '_']).nth(1) {
                Some("US" | "PH") | None => "%m/%d/%Y",
                Some("CA" | "CN" | "JP" | "KR" | "SE") => "%Y-%m-%d",
                _ => "%d/%m/%Y",
            },
            colors,
            scale: scale.clamp(1., 2.),
            bg: colors.get("surface"),
            panel: colors.get("surface-raised"),
            line: colors.get("neutral-200"),
            border: colors.get("neutral-300"),
            soft: colors.get("neutral-100"),
            fg: colors.get("neutral-800"),
            ink: colors.get("neutral-700"),
            muted: colors.get("neutral-600"),
            subtle: colors.get("neutral-500"),
            weak: colors.get("neutral-400"),
            accent: colors.get("primary-ink"),
            primary_fill: colors.get("primary-500"),
            on_accent: if night {
                colors.get("neutral-950")
            } else {
                Color::WHITE
            },
            danger: colors.get("danger-500"),
        }
    }

    pub fn tone(self, kind: Kind) -> (Color, Color) {
        (self.colors.event(kind, 100), self.colors.event(kind, 500))
    }

    pub fn kicker(self, title: impl Into<String>) -> El {
        let size = 18. * self.scale.sqrt();
        text(title.into())
            .font(
                TextStyle::new(size, 400.)
                    .family(Family::Named("Instrument Serif"))
                    .italic()
                    .lh(28. * self.scale.sqrt()),
            )
            .color(self.muted)
            .role("heading")
            .level(2)
    }

    pub fn caps(self, title: &str, color: Color, weight: f32, tracking: f32) -> El {
        let scale = self.scale.min(1.4);
        text(title.to_uppercase())
            .font(
                TextStyle::new(12. * scale, weight)
                    .lh(16. * scale)
                    .tracking(tracking * scale),
            )
            .color(color)
    }

    pub fn legend(self, title: &str) -> El {
        text(title.to_owned())
            .font(TextStyle::new(14. * self.scale, 500.).lh(20. * self.scale))
            .color(self.muted)
    }

    pub fn chip(self, key: impl Into<String>, name: &str, selected: bool) -> El {
        self.chip_control(key, name, selected, false)
    }
    pub fn check_chip(self, key: &str, name: &str, checked: bool) -> El {
        self.chip_control(key, name, checked, checked)
    }
    fn chip_control(self, key: impl Into<String>, name: &str, selected: bool, check: bool) -> El {
        let (fill, ink, outline) = if selected {
            (self.primary_fill, self.on_accent, self.primary_fill)
        } else {
            (self.bg, self.ink, self.line)
        };
        let mut chip = self
            .button(key, name)
            .gap(6.)
            .radius(100.)
            .px(17.)
            .min_h((24. * self.scale).max(44.))
            .checked(selected)
            .fill(fill)
            .border(1., outline);
        if check {
            chip = chip.child(glyph("check", 16., ink, Stroke::Bold));
        }
        chip.child(self.label(name, 14., 500., ink).a11y_hidden())
    }

    pub fn label(self, value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
        label(value, size * self.scale, weight, color)
    }
    pub fn serif(self, value: impl Into<String>, size: f32, color: Color) -> El {
        // Display type is already large. Grow it more gradually than body text.
        serif(value, size * self.scale.sqrt(), color)
    }
    pub fn body(self, value: impl Into<String>) -> El {
        self.label(value, 14., 400., self.ink).wrap()
    }
    pub fn help(self, value: impl Into<String>) -> El {
        self.label(value, 14., 400., self.muted).wrap_anywhere()
    }
    pub fn small(self, value: impl Into<String>) -> El {
        self.label(value, 12., 500., self.muted)
    }
    pub fn title(self, value: impl Into<String>) -> El {
        self.serif(value, 36., self.fg)
            .role("heading")
            .level(1)
            .wrap()
    }
    pub fn centered_title(self, title: &str, size: f32) -> El {
        self.serif(title, size, self.colors.get("neutral-900"))
            .role("heading")
            .level(1)
            .align(Align::Center)
            .wrap()
            .w_full()
            .min_h((if size == 24. { 32. } else { 36. }) * self.scale.sqrt())
    }
    pub fn centered_text(
        self,
        value: impl Into<String>,
        size: f32,
        height: f32,
        color: Color,
    ) -> El {
        text(value.into())
            .font(TextStyle::new(size * self.scale, 400.).lh(height * self.scale))
            .color(color)
            .w_full()
            .wrap()
            .align(Align::Center)
    }
    pub fn section(self, value: impl Into<String>) -> El {
        self.label(value, 16., 700., self.fg)
            .role("heading")
            .level(2)
            .wrap()
    }
    pub fn compact(self) -> bool {
        self.width / self.scale < 260.
    }
    pub fn card(self) -> El {
        col()
            .w_full()
            .gap(10.)
            .padding(16.)
            .radius(16.)
            .fill(self.panel)
            .border(1., self.line)
    }
    pub fn rule(self) -> El {
        el().w_full().h(1.).fill(self.line).a11y_hidden()
    }
    pub fn button(self, key: impl Into<String>, name: impl Into<String>) -> El {
        row()
            .key(key.into())
            .role("button")
            .label(name.into())
            .focusable(true)
            .min_h(44.)
            .center()
            .gap(8.)
            .radius(12.)
            .focus_ring(2., 2., self.accent)
            .hover(self.fg.alpha(0.05))
            .press(self.fg.alpha(0.12))
    }
    pub fn primary(self, key: &str, name: &str) -> El {
        self.button(key, name)
            .w_full()
            .min_h(52.)
            .px(14.)
            .fill(self.primary_fill)
            .child(
                self.label(name, 16., 600., self.on_accent)
                    .shrink()
                    .wrap()
                    .a11y_hidden(),
            )
    }
    pub fn secondary(self, key: &str, name: &str) -> El {
        self.button(key, name)
            .w_full()
            .min_h(48.)
            .px(12.)
            .fill(self.panel)
            .border(1., self.line)
            .child(
                self.label(name, 15., 600., self.fg)
                    .shrink()
                    .wrap()
                    .a11y_hidden(),
            )
    }
    pub fn link(self, key: &str, name: &str) -> El {
        self.button(key, name).px(6.).min_w(44.).child(
            self.label(name, 14., 500., self.accent)
                .shrink()
                .wrap()
                .a11y_hidden(),
        )
    }
    pub fn remove(self, key: &str, name: &str) -> El {
        self.button(key, name)
            .w_full()
            .fill(self.danger.alpha(0.08))
            .child(
                self.label(name, 15., 700., self.danger)
                    .shrink()
                    .wrap()
                    .a11y_hidden(),
            )
    }
    pub fn circle(self, key: &str, name: &str, glyph: &str) -> El {
        self.button(key, name)
            .size(44., 44.)
            .radius(22.)
            .fill(self.panel)
            .child(glyph_icon(glyph, 21., self.fg))
    }
    pub fn field(self, s: &State, key: &'static str, name: &str, hint: &str) -> El {
        self.bound_field(key, name, hint, s.fields.read(key), move |s| s.field(key))
    }

    pub fn form_input(self, s: &State, key: &'static str, name: &str, hint: &str) -> El {
        self.input(key, name, hint, s.fields.read(key), move |s| s.field(key))
            .h(26. + 24. * self.scale)
            .px(17.)
            .py(13.)
            .fill(self.panel)
    }

    pub fn input(
        self,
        key: &'static str,
        name: &str,
        hint: &str,
        value: &rune::TextEdit,
        edit: impl for<'a> Fn(&'a mut State) -> &'a mut rune::TextEdit + 'static,
    ) -> El {
        let mode = match key {
            "email" | "invite" | "partner" => InputMode::Email,
            "server" | "link" => InputMode::Url,
            "deletion" | "sign-in-code" => InputMode::Numeric,
            "weight" | "weightOz" | "amount" | "length" | "head" => InputMode::Decimal,
            _ => InputMode::Text,
        };
        let font = if matches!(key, "join" | "sign-in-code") {
            let size = (20. * self.scale).min((self.width - 34.) / 7.);
            TextStyle::new(size, 400.)
                .family(Family::Mono)
                .tracking(size * 0.25)
        } else {
            TextStyle::new(16. * self.scale, 400.)
        };
        let field = text_input(value, font)
            .key(key)
            .label(name)
            .placeholder(hint, self.weak)
            .input_mode(mode)
            .color(self.fg)
            .w_full()
            .px(13.)
            .py(11.)
            .radius(12.)
            .fill(self.bg)
            .border(1., self.line)
            .focus_ring(2., 1., self.accent)
            .on_edit(edit);
        let field = match key {
            "email" => field
                .autofill(Autofill::Username)
                .enter_key_hint(EnterKeyHint::Send),
            "password" => field
                .secure()
                .autofill(Autofill::CurrentPassword)
                .enter_key_hint(EnterKeyHint::Go),
            "deletion" | "sign-in-code" => field
                .autofill(Autofill::OneTimeCode)
                .enter_key_hint(EnterKeyHint::Go),
            "code" | "join" => field
                .autocapitalize(if key == "join" {
                    Autocapitalize::None
                } else {
                    Autocapitalize::Characters
                })
                .autocorrect(false)
                .autofill(Autofill::Off)
                .enter_key_hint(EnterKeyHint::Go),
            "server" | "link" => field
                .autofill(Autofill::Off)
                .enter_key_hint(EnterKeyHint::Go),
            "invite" => field.enter_key_hint(EnterKeyHint::Send),
            _ => field,
        };
        if matches!(key, "notes" | "station-note") {
            field
                .h(22. + (if name == "Note" { 72. } else { 48. }) * self.scale)
                .wrap()
                .return_inserts_newline(true)
                .indent_with_tab(false)
        } else {
            field.h(24. + 24. * self.scale).single_line().on_submit(
                move |s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    match key {
                        "email" | "password" => s.send_link(),
                        "link" => s.verify_link(),
                        "sign-in-code" => s.verify_code(),
                        "invite" => s.invite(),
                        "join" => s.join(),
                        "server" => s.connect(),
                        "code" => s.approve_code(),
                        "deletion" => s.review_deletion(),
                        _ => {}
                    }
                },
            )
        }
    }

    pub fn bound_field(
        self,
        key: &'static str,
        name: &str,
        hint: &str,
        value: &rune::TextEdit,
        edit: impl for<'a> Fn(&'a mut State) -> &'a mut rune::TextEdit + 'static,
    ) -> El {
        let field = self.input(key, name, hint, value, edit);
        let legend = if key != "measurement-notes"
            && let Some(label) = name.strip_suffix(" (optional)")
        {
            row()
                .gap(4.)
                .center_y()
                .flex_wrap()
                .child(self.legend(label))
                .child(self.label("optional", 14., 400., self.weak))
        } else {
            self.legend(name).shrink().wrap()
        };
        col()
            .key(format!("group-{key}"))
            .w_full()
            .gap(6.)
            .child(legend.a11y_hidden())
            .child(field)
    }
}

pub fn label(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}

pub fn serif(value: impl Into<String>, size: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, 400.).family(Family::Named("Instrument Serif")))
        .color(color)
}

pub fn stack() -> El {
    col().w_full().gap(16.)
}
pub fn line() -> El {
    row().w_full().center_y().gap(8.)
}
pub fn spread() -> El {
    line().justify_between()
}
pub fn spacer() -> El {
    el().grow(1.).a11y_hidden()
}
pub fn pad(height: f32) -> El {
    el().h(height).a11y_hidden()
}

pub fn wordmark(p: Paint, size: f32) -> El {
    row()
        .center_y()
        .gap(9.)
        .child(brand_icon(size))
        .child(serif("Bubsie", size * 1.02, p.fg))
}

pub fn brand_icon(size: f32) -> El {
    let svg = include_str!("../../../web/public/icons/icon.svg");
    let body = svg
        .split_once("</title>")
        .unwrap()
        .1
        .split_once("</svg>")
        .unwrap()
        .0;
    icon(OwnedIcon::from_parts("bubsie", 512., body), size).a11y_hidden()
}

pub(super) static ICON_PATHS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut paths: HashMap<String, String> =
        serde_json::from_str(include_str!("../../../web/src/components/icon-paths.json"))
            .expect("Bubsie icon paths");
    for (name, path) in [
        (
            "gear",
            "M9.594 3.94c.09-.542.56-.94 1.11-.94h2.593c.55 0 1.02.398 1.11.94l.213 1.281c.063.374.313.686.645.87.074.04.147.083.22.127.324.196.72.257 1.075.124l1.217-.456a1.125 1.125 0 011.37.49l1.296 2.247a1.125 1.125 0 01-.26 1.431l-1.003.827c-.293.24-.438.613-.431.992a6.759 6.759 0 010 .255c-.007.378.138.75.43.99l1.005.828c.424.35.534.954.26 1.43l-1.298 2.247a1.125 1.125 0 01-1.369.491l-1.217-.456c-.355-.133-.75-.072-1.076.124a6.57 6.57 0 01-.22.128c-.331.183-.581.495-.644.869l-.213 1.28c-.09.543-.56.941-1.11.941h-2.594c-.55 0-1.02-.398-1.11-.94l-.213-1.281c-.062-.374-.312-.686-.644-.87a6.52 6.52 0 01-.22-.127c-.325-.196-.72-.257-1.076-.124l-1.217.456a1.125 1.125 0 01-1.369-.49l-1.297-2.247a1.125 1.125 0 01.26-1.431l1.004-.827c.292-.24.437-.613.43-.992a6.932 6.932 0 010-.255c.007-.378-.138-.75-.43-.99l-1.004-.828a1.125 1.125 0 01-.26-1.43l1.297-2.247a1.125 1.125 0 011.37-.491l1.216.456c.356.133.751.072 1.076-.124.072-.044.146-.087.22-.128.332-.183.582-.495.644-.869l.214-1.281zM15 12a3 3 0 11-6 0 3 3 0 016 0z",
        ),
        ("plus", "M5 12h14M12 5v14"),
        ("minus", "M5 12h14"),
        #[cfg(feature = "android-voice")]
        (
            "microphone",
            "M9 6a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0ZM5 11a7 7 0 0 0 14 0M12 18v3M9 21h6",
        ),
        (
            "sun",
            "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5M16.5 12a4.5 4.5 0 1 1-9 0 4.5 4.5 0 1 1 9 0Z",
        ),
        ("back", "M15 5l-7 7 7 7"),
        ("next", "M9 5l7 7-7 7"),
        ("down", "M19 9l-7 7-7-7"),
        ("up", "M5 15l7-7 7 7"),
        ("check", "M5 13l4 4L19 7"),
        ("close", "M6 6l12 12M18 6L6 18"),
        ("copy", "M8 8h12v13H8zM4 16V3h12"),
        (
            "calendar",
            "M7 3v4M17 3v4M3 10h18M5 5h14a2 2 0 012 2v12a2 2 0 01-2 2H5a2 2 0 01-2-2V7a2 2 0 012-2z",
        ),
        ("clock", "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 7v5l3 2"),
        ("edit", "M4 16l12-12 4 4-12 12H4zM14 6l4 4"),
        (
            "device",
            "M7 3h10a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11 18h2",
        ),
        (
            "monitor",
            "M5 4h14a2 2 0 012 2v9a2 2 0 01-2 2H5a2 2 0 01-2-2V6a2 2 0 012-2zM8 21h8",
        ),
        (
            "phone",
            "M9 3h6a2 2 0 012 2v10a2 2 0 01-2 2H9a2 2 0 01-2-2V5a2 2 0 012-2zM11 19h2",
        ),
        ("share", "M12 3v12M7 8l5-5 5 5M5 11H4v10h16V11h-1"),
        ("mail", "M3 5h18v14H3zM3 6l9 7 9-7"),
        (
            "lock",
            "M8 11h8a3 3 0 0 1 3 3v3a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3v-3a3 3 0 0 1 3-3zM8 11V8a4 4 0 0 1 8 0v3",
        ),
        ("undo", "M8.5 5L4.5 9l4 4M5 9h9.5a5 5 0 0 1 0 10H10"),
        (
            "bell",
            "M6 9.5a6 6 0 0 1 12 0c0 5 2 6.5 2 6.5H4s2-1.5 2-6.5M10 19.5a2.2 2.2 0 0 0 4 0",
        ),
        (
            "info",
            "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 11.5V16M12 8h.01",
        ),
        (
            "shield",
            "M12 3.5l7 2.5v5.5c0 4.4-2.9 7.6-7 9-4.1-1.4-7-4.6-7-9V6zM9.2 12l2 2 3.6-3.8",
        ),
        (
            "user",
            "M7 8a5 5 0 1 1 10 0 5 5 0 1 1-10 0M3 21c0-8 18-8 18 0",
        ),
    ] {
        paths.insert(name.into(), path.into());
    }
    paths
});

static ICONS: LazyLock<HashMap<String, [OwnedIcon; 3]>> = LazyLock::new(|| {
    ICON_PATHS.iter().map(|(name, path)| {
        let icons = [1.5, 1.75, 2.].map(|weight| {
            let body = format!(
                r#"<path d="{path}" fill="none" stroke="currentColor" stroke-width="{weight}" stroke-linecap="round" stroke-linejoin="round"/>"#
            );
            OwnedIcon::from_parts(format!("bubsie-{name}-{weight}"), 24., body)
        });
        (name.clone(), icons)
    }).collect()
});

pub enum Stroke {
    Thin,
    Regular,
    Bold,
}

pub fn glyph(name: &str, size: f32, color: Color, stroke: Stroke) -> El {
    icon(ICONS[name][stroke as usize].clone(), size)
        .color(color)
        .a11y_hidden()
}

pub fn glyph_icon(name: &str, size: f32, color: Color) -> El {
    glyph(name, size, color, Stroke::Regular)
}

pub fn illustration(p: Paint, growth: bool) -> El {
    let pebble = rune::Shape::new()
        .fill_svg(
            "M36 23A24 22 0 0 1 60 45A18 18 0 0 1 42 63A22 18 0 0 1 20 45A16 22 0 0 1 36 23Z",
            p.colors.get("primary-200"),
        )
        .fill_svg("M16 62.625h64v1.75H16Z", p.border);
    let art = if growth {
        glyph("growth", 30., p.accent, Stroke::Thin).absolute(53., 36.5)
    } else {
        glyph("sleep", 19.2, p.accent, Stroke::Bold).absolute(56., 4.)
    };
    el().size(96., 72.)
        .a11y_hidden()
        .child(rune::canvas(pebble).size(96., 72.))
        .child(art)
}
