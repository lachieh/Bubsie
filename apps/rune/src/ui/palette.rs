// Both rendering paths use the same OKLCH declarations, including light/dark overrides.
use std::{collections::HashMap, sync::LazyLock};

use rune::{Color, oklch};

use crate::model::Kind;

const CSS: &str = include_str!("../../../web/src/app/globals.css");

pub(super) struct Palette {
    colors: HashMap<&'static str, Color>,
}

impl Palette {
    pub(super) fn night() -> &'static Self {
        static NIGHT: LazyLock<Palette> = LazyLock::new(|| {
            let mut palette = Palette::read(":root.dark {");
            // Rune stores linear light. Compress highlights more than midtones
            // and reduce blue, keeping small text legible on a black background.
            for color in palette.colors.values_mut() {
                let gain = (0.46 / (0.28 + color.g)).min(0.92);
                color.r *= gain;
                color.g *= gain * 0.85;
                color.b *= gain * 0.65;
            }
            palette.colors.extend([
                ("surface", Color::BLACK),
                ("primary-500", Color::srgb(0x413412)),
                ("primary-600", Color::srgb(0x382e12)),
                ("neutral-950", Color::srgb(0xb5a07f)),
            ]);
            palette
        });
        &NIGHT
    }

    pub(super) fn for_theme(dark: bool) -> &'static Self {
        static LIGHT: LazyLock<Palette> = LazyLock::new(|| Palette::read("@theme {"));
        static DARK: LazyLock<Palette> = LazyLock::new(|| Palette::read(":root.dark {"));
        if dark { &DARK } else { &LIGHT }
    }

    fn read(selector: &str) -> Self {
        let block = CSS
            .split_once(selector)
            .unwrap()
            .1
            .split_once('}')
            .unwrap()
            .0;
        let colors = block
            .lines()
            .filter_map(|line| {
                let (name, value) = line
                    .trim()
                    .strip_prefix("--color-")?
                    .split_once(": oklch(")?;
                let mut axes = value.split_once(')').unwrap().0.split_whitespace();
                let lightness: f32 = axes.next().unwrap().trim_end_matches('%').parse().unwrap();
                let chroma = axes.next().unwrap().parse().unwrap();
                let hue = axes.next().unwrap().parse().unwrap();
                Some((name, oklch(lightness / 100., chroma, hue)))
            })
            .collect();
        Self { colors }
    }

    pub(super) fn get(&self, name: &str) -> Color {
        self.colors[name]
    }

    #[cfg(any(target_os = "android", test))]
    pub(super) fn argb(&self) -> HashMap<&'static str, i32> {
        let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u8;
        // Android wants gamma-encoded sRGB. Rune keeps colours linear.
        let encode = |linear: f32| match linear {
            ..=0.003_130_8 => byte(linear * 12.92),
            _ => byte(1.055 * linear.powf(1. / 2.4) - 0.055),
        };
        self.colors
            .iter()
            .map(|(name, c)| {
                let argb = [byte(c.a), encode(c.r), encode(c.g), encode(c.b)];
                (*name, i32::from_be_bytes(argb))
            })
            .collect()
    }

    pub(super) fn event(&self, kind: Kind, shade: u16) -> Color {
        self.get(&format!("{}-{shade}", kind.key()))
    }
}

#[cfg(test)]
#[test]
fn night_mode_limits_highlights_and_keeps_text_readable() {
    let night = Palette::night();
    let light = |c: Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    let contrast = |ink, bg| (light(night.get(ink)) + 0.05) / (light(night.get(bg)) + 0.05);
    assert_eq!(night.get("surface"), Color::BLACK);
    assert!(night.colors.values().all(|color| light(*color) < 0.4));
    for background in ["surface", "surface-raised", "neutral-50"] {
        for text in ["neutral-500", "neutral-600", "neutral-700", "neutral-800"] {
            assert!(contrast(text, background) >= 4.5, "{text} on {background}");
        }
    }
    assert!(contrast("neutral-950", "primary-500") >= 4.5);
}
