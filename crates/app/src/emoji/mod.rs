//! Emoji, drawn by Twemoji.
//!
//! `emoji/emoji.txt` lists the emoji the picker offers and
//! `emoji/twemoji.br` holds their images as SVG (`tools/twemoji.py` builds
//! both). The images are unpacked the first time an emoji is drawn. Text
//! Twemoji has no image for is drawn by the emoji font instead.

pub mod picker;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use rune::{El, IconSource, OwnedIcon, el};

use crate::theme::label;

const LIST: &str = include_str!("../../emoji/emoji.txt");
const IMAGES: &[u8] = include_bytes!("../../emoji/twemoji.br");

/// A picker category: how it is named in `emoji.txt`, its heading, and the
/// emoji of its button.
pub struct Category {
    pub key: &'static str,
    pub title: &'static str,
    pub symbol: &'static str,
}

pub const CATEGORIES: [Category; 8] = [
    Category { key: "people", title: "People", symbol: "😀" },
    Category { key: "nature", title: "Nature", symbol: "🌿" },
    Category { key: "food", title: "Food", symbol: "🍔" },
    Category { key: "activity", title: "Activity", symbol: "⚽" },
    Category { key: "travel", title: "Travel", symbol: "✈️" },
    Category { key: "objects", title: "Objects", symbol: "💡" },
    Category { key: "symbols", title: "Symbols", symbol: "❤️" },
    Category { key: "flags", title: "Flags", symbol: "🚩" },
];

pub struct Emoji {
    /// Index into [`CATEGORIES`].
    pub category: usize,
    pub text: &'static str,
    pub name: &'static str,
    /// More words it is found by, space separated.
    pub words: &'static str,
    /// The emoji in each skin tone, light to dark, if it has them.
    pub skins: Option<[&'static str; 5]>,
}

impl Emoji {
    /// The emoji in a skin tone: 0 is the default yellow, 1 to 5 light to
    /// dark.
    pub fn in_tone(&self, tone: usize) -> &'static str {
        match (self.skins, tone) {
            (Some(skins), 1..=5) => skins[tone - 1],
            _ => self.text,
        }
    }

    /// Whether every word of `query` starts a word of its name or of its
    /// other words.
    pub fn matches(&self, query: &str) -> bool {
        let words = || self.name.split([' ', ':', '-']).chain(self.words.split(' '));
        query.split_whitespace().all(|q| words().any(|w| w.to_lowercase().starts_with(q)))
    }
}

/// Every emoji the picker offers, in order.
pub fn all() -> &'static [Emoji] {
    static ALL: OnceLock<Vec<Emoji>> = OnceLock::new();
    ALL.get_or_init(|| {
        LIST.lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let category = fields.next()?;
                let category = CATEGORIES.iter().position(|c| c.key == category)?;
                let (text, name, words) = (fields.next()?, fields.next()?, fields.next().unwrap_or(""));
                let skins: Vec<&str> = fields.collect();
                let skins = <[&str; 5]>::try_from(skins).ok();
                Some(Emoji { category, text, name, words, skins })
            })
            .collect()
    })
}

/// Text compared without the emoji variation selector, which only asks
/// for what Twemoji draws anyway.
fn key(text: &str) -> String {
    text.replace('\u{fe0f}', "")
}

/// The SVG of every emoji Twemoji draws, by [`key`].
fn svgs() -> &'static HashMap<String, &'static str> {
    static SVGS: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    SVGS.get_or_init(|| {
        let mut text = String::new();
        if brotli_decompressor::Decompressor::new(IMAGES, 1 << 16).read_to_string(&mut text).is_err() {
            return HashMap::new();
        }
        let text: &'static str = text.leak();
        text.lines().filter_map(|line| line.split_once('\t')).map(|(emoji, svg)| (key(emoji), svg)).collect()
    })
}

/// `text` as an icon, if Twemoji draws it.
pub fn icon(text: &str) -> Option<IconSource> {
    thread_local! {
        static ICONS: RefCell<HashMap<String, OwnedIcon>> = RefCell::default();
    }
    let name = key(text);
    let svg = *svgs().get(&name)?;
    let icon =
        ICONS.with_borrow_mut(|icons| icons.entry(name.clone()).or_insert_with(|| OwnedIcon::svg(name, svg)).clone());
    Some(IconSource::Dynamic(icon))
}

/// `text` in a square of side `size`. An emoji Twemoji does not know is drawn
/// by the system's emoji font.
pub fn draw(text: &str, size: f32) -> El {
    match icon(text) {
        Some(icon) => rune::icon(icon, size),
        None => el().size(size, size).center().child(rune::text(text.to_owned()).font(label(size * 0.8))),
    }
}

/// An emoji at random, for "Add icon".
pub fn random(seed: usize) -> &'static str {
    let all = all();
    all[seed % all.len()].text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_has_emoji() {
        for (n, category) in CATEGORIES.iter().enumerate() {
            assert!(all().iter().any(|e| e.category == n), "{} is empty", category.title);
        }
    }

    #[test]
    fn every_emoji_has_an_image() {
        for e in all() {
            for text in std::iter::once(e.text).chain(e.skins.into_iter().flatten()) {
                assert!(svgs().contains_key(&key(text)), "{text} ({}) has no image", e.name);
            }
        }
    }
}
