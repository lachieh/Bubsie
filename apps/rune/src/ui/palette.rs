// Both rendering paths use the same OKLCH declarations, including light/dark overrides.
use std::{collections::HashMap, sync::LazyLock};

use rune::{Color, oklch};

use crate::model::Kind;

const CSS: &str = include_str!("../../../web/src/app/globals.css");

pub(super) struct Palette {
    colors: HashMap<&'static str, Color>,
}

impl Palette {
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
