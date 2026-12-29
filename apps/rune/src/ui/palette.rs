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

    pub(super) fn event(&self, kind: Kind, shade: u16) -> Color {
        self.get(&format!("{}-{shade}", kind.key()))
    }
}
