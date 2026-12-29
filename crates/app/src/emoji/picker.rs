//! The emoji picker of a page's icon: a filter, a random emoji, the skin
//! tone, the recent emoji and then every emoji by category, with a button
//! below for each category.

use std::borrow::Cow;
use std::ops::Range;

use rune::{Align, El, Key, KeyEvent, Side, TextEdit, Tx, col, el, icon, row, text, text_input};

use super::{CATEGORIES, all, draw, key};
use crate::doc::Doc;
use crate::icons;
use crate::popups::Picker;
use crate::storage;
use crate::theme::{Palette, label};
use crate::ui::{Scroll, button, close_outside, popup};
use crate::window::Window;

const COLUMNS: usize = 12;
const CELL: f32 = 32.0;
const EMOJI: f32 = 24.0;
const PAD: f32 = 12.0;
const WIDTH: f32 = COLUMNS as f32 * CELL + 2.0 * PAD;
const TOOLS: f32 = 32.0;
const LIST: f32 = 300.0;
const HEADING: f32 = 30.0;
const BAR: f32 = 44.0;
/// Recent emoji kept: two rows.
const RECENT: usize = 2 * COLUMNS;
/// Where the skin tone and the recent emoji are saved: the tone on the
/// first line, then an emoji on each line, most recent first.
const SAVED: &str = "emoji";
/// The emoji the skin tone button shows, in the tone chosen.
const HAND: &str = "✋";

/// A row of the list.
enum Line {
    /// The heading of a section: 0 is the recent emoji, then the categories.
    Heading(usize),
    /// Emoji, with their names.
    Cells(Vec<(String, &'static str)>),
}

#[derive(Default)]
pub struct EmojiPicker {
    filter: TextEdit,
    /// 0 is the default yellow, 1 to 5 light to dark.
    tone: usize,
    /// The tones are shown in place of the filter, to choose one.
    choosing_tone: bool,
    recent: Vec<String>,
    loaded: bool,
    lines: Vec<Line>,
    /// The section at the top of the list.
    shown: usize,
}

impl EmojiPicker {
    /// Starts afresh, as the picker opens.
    fn open(&mut self) {
        (self.filter, self.choosing_tone, self.shown) = (TextEdit::new(""), false, 0);
        if !std::mem::replace(&mut self.loaded, true) {
            let saved = storage::load(SAVED).unwrap_or_default();
            let mut lines = saved.lines();
            self.tone = lines.next().and_then(|l| l.parse().ok()).filter(|&t| t <= 5).unwrap_or(0);
            self.recent = lines.filter(|l| !l.is_empty()).take(RECENT).map(str::to_owned).collect();
        }
        self.fill();
    }

    fn save(&self) {
        let lines: Vec<String> = std::iter::once(self.tone.to_string()).chain(self.recent.iter().cloned()).collect();
        // Losing them costs little; the picker works on without.
        let _ = storage::save(SAVED, &lines.join("\n"));
    }

    fn used(&mut self, emoji: &str) {
        self.recent.retain(|r| key(r) != key(emoji));
        self.recent.insert(0, emoji.to_owned());
        self.recent.truncate(RECENT);
        self.save();
    }

    fn query(&self) -> String {
        self.filter.text.trim().to_lowercase()
    }

    /// Lists the emoji matching the filter, or the recent ones and every
    /// category.
    fn fill(&mut self) {
        self.lines.clear();
        let (query, tone) = (self.query(), self.tone);
        let mut add = |heading: Option<usize>, emoji: Vec<(String, &'static str)>| {
            if emoji.is_empty() {
                return;
            }
            self.lines.extend(heading.map(Line::Heading));
            self.lines.extend(emoji.chunks(COLUMNS).map(|line| Line::Cells(line.to_vec())));
        };
        let toned = |e: &super::Emoji| (e.in_tone(tone).to_owned(), e.name);
        if !query.is_empty() {
            return add(None, all().iter().filter(|e| e.matches(&query)).map(toned).collect());
        }
        let name = |text: &str| {
            let same = |e: &&super::Emoji| {
                key(e.text) == key(text) || e.skins.is_some_and(|s| s.iter().any(|s| key(s) == key(text)))
            };
            all().iter().find(same).map_or("emoji", |e| e.name)
        };
        add(Some(0), self.recent.iter().map(|e| (e.clone(), name(e))).collect());
        for n in 0..CATEGORIES.len() {
            add(Some(n + 1), all().iter().filter(|e| e.category == n).map(toned).collect());
        }
    }

    fn first(&self) -> Option<String> {
        self.lines.iter().find_map(|line| match line {
            Line::Cells(cells) => cells.first().map(|(emoji, _)| emoji.clone()),
            Line::Heading(_) => None,
        })
    }

    /// Rows `seen` of the list are in view; true when that changes the
    /// section it is in.
    fn scrolled(&mut self, seen: Range<usize>) -> bool {
        let section = self.lines[..(seen.start + 1).min(self.lines.len())].iter().rev().find_map(|line| match line {
            Line::Heading(section) => Some(*section),
            Line::Cells(_) => None,
        });
        let section = section.unwrap_or(0);
        std::mem::replace(&mut self.shown, section) != section
    }

    /// How far down the list a section starts. The recent emoji may not be
    /// there; then their button goes to the top.
    fn top(&self, section: usize) -> f32 {
        let before =
            self.lines.iter().take_while(|line| !matches!(line, Line::Heading(s) if *s == section && section > 0));
        if section == 0 { 0.0 } else { before.map(height).sum() }
    }
}

fn height(line: &Line) -> f32 {
    match line {
        Line::Heading(_) => HEADING,
        Line::Cells(_) => CELL,
    }
}

/// Opens the picker, or closes it.
pub fn toggle(s: &mut Doc, tx: &mut Tx) {
    if s.picker == Some(Picker::Icon) {
        return close(s, tx);
    }
    s.emoji.open();
    s.picker = Some(Picker::Icon);
    tx.focus_when_shown(s.key_of("emoji-filter"), false);
}

fn close(s: &mut Doc, tx: &mut Tx) {
    s.picker = None;
    s.show(tx);
}

fn pick(s: &mut Doc, emoji: &str, tx: &mut Tx) {
    s.emoji.used(emoji);
    s.set_page(|page| page.icon = emoji.to_owned());
    close(s, tx);
}

fn filter_key(s: &mut Doc, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Enter => {
            if let Some(emoji) = s.emoji.first().filter(|_| !s.emoji.query().is_empty()) {
                pick(s, &emoji, tx);
            }
        }
        Key::Escape => close(s, tx),
        _ => return false,
    }
    true
}

/// The picker, under the page's icon.
pub fn show(s: &Doc, pal: &Palette) -> El {
    let pane = s.pane;
    let picker = &s.emoji;
    let hand = all().iter().find(|e| key(e.text) == HAND).unwrap_or(&all()[0]);

    // The filter, or the tones to choose from.
    let field = if picker.choosing_tone {
        let tones = (0..=5).map(|tone| {
            let set = move |s: &mut Doc, tx: &mut Tx| {
                (s.emoji.tone, s.emoji.choosing_tone) = (tone, false);
                s.emoji.save();
                s.emoji.fill();
                tx.focus_when_shown(s.key_of("emoji-filter"), false);
            };
            button(format!("tone{tone}"), format!("Skin tone {tone}"), pal, pane.on(set))
                .size(TOOLS, TOOLS)
                .checked(tone == picker.tone)
                .fill(pal.line.alpha(if tone == picker.tone { 1.0 } else { 0.0 }))
                .child(draw(hand.in_tone(tone), 22.0))
        });
        row().key("tones").grow(1.0).children(tones)
    } else {
        let input = text_input(&picker.filter, label(14.0))
            .key(s.key_of("emoji-filter"))
            .single_line()
            .label("Filter emoji")
            .grow(1.0)
            .color(pal.fg)
            .placeholder("Filter…", pal.faint)
            .on_edit_opt(pane.text(|s| Some(&mut s.emoji.filter)))
            .on_input_change(pane.on(|s, tx| {
                s.emoji.fill();
                tx.scroll_to_y(s.key_of("emoji-list"), 0.0);
            }))
            .on_input_key(pane.on_with(filter_key));
        row()
            .key("filter")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h(TOOLS)
            .px(8.0)
            .gap(7.0)
            .center_y()
            .radius(6.0)
            .fill(pal.code_bg)
            .border(1.0, pal.line)
            .child(icon(&icons::SEARCH, 14.0).color(pal.muted).a11y_hidden())
            .child(input)
    };
    let random = |s: &mut Doc, tx: &mut Tx| {
        let all = all();
        let emoji = all[tx.unix_ms() as usize % all.len()].in_tone(s.emoji.tone).to_owned();
        s.set_page(|page| page.icon = emoji);
    };
    let remove = |s: &mut Doc, tx: &mut Tx| {
        s.set_page(|page| page.icon.clear());
        close(s, tx);
    };
    let tools = row()
        .w_full()
        .px(PAD)
        .pt(PAD)
        .pb(8.0)
        .gap(6.0)
        .center_y()
        .child(field)
        .child(
            button("random", "Random emoji", pal, pane.on(random))
                .size(TOOLS, TOOLS)
                .border(1.0, pal.line)
                .child(icon(&icons::SHUFFLE, 16.0).color(pal.muted)),
        )
        .child(
            button("tone", "Skin tone", pal, pane.on(|s, _| s.emoji.choosing_tone = !s.emoji.choosing_tone))
                .size(TOOLS, TOOLS)
                .expanded(picker.choosing_tone)
                .child(draw(hand.in_tone(picker.tone), 22.0)),
        )
        .child(
            button("remove-icon", "Remove icon", pal, pane.on(remove))
                .h(TOOLS)
                .px(10.0)
                .border(1.0, pal.line)
                .child(text("Remove").font(label(13.5)).color(pal.muted)),
        );

    let dark = pal.dark;
    // Rune looks for what scrolls the rows around them, not on them.
    let rows = col()
        .key("emoji-rows")
        .w_full()
        .virtual_rows(
            picker.lines.len(),
            CELL,
            move |w: &Window, i| Cow::Owned(pane.doc(w).map_or_else(String::new, |s| line_key(s, i))),
            move |w: &Window, i| pane.doc(w).map_or_else(el, |s| line(s, i, &Palette::new(dark))),
        )
        .on_visible_rows(move |w: &mut Window, seen| pane.doc_mut(w).is_some_and(|s| s.emoji.scrolled(seen)));
    let list = col()
        .key(s.key_of("emoji-list"))
        .role("grid")
        .label("Emoji")
        .w_full()
        .h(LIST)
        .max_h(LIST)
        .shrink_by(0.0)
        .focus_group()
        .scrolls()
        .child(rows);
    let list = if picker.lines.is_empty() {
        el().w_full().h(LIST).px(PAD + 4.0).child(text("No results").font(label(13.0)).color(pal.muted))
    } else {
        list
    };

    // A button for each section.
    let searching = !picker.query().is_empty();
    let sections = (0..=CATEGORIES.len()).map(|n| {
        let go = move |s: &mut Doc, tx: &mut Tx| {
            s.emoji.filter = TextEdit::new("");
            s.emoji.fill();
            tx.scroll_to_y(s.key_of("emoji-list"), s.emoji.top(n));
        };
        let (title, symbol) = match n {
            0 => ("Recent", icon(&icons::CLOCK, 18.0).color(pal.muted)),
            n => (CATEGORIES[n - 1].title, draw(CATEGORIES[n - 1].symbol, 18.0)),
        };
        let on = !searching && picker.shown == n;
        button(format!("section{n}"), title, pal, pane.on(go))
            .size(TOOLS, TOOLS)
            .checked(on)
            .fill(pal.line.alpha(if on { 1.0 } else { 0.0 }))
            .child(symbol)
    });
    let bar = row()
        .w_full()
        .h(BAR)
        .px(PAD)
        .center_y()
        .justify_between()
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.line)
        .children(sections);

    let picker = popup(s.key_of("emoji-picker"), pal)
        .role("dialog")
        .label("Choose an icon")
        .padding(0.0)
        .w(WIDTH)
        .child(tools)
        .child(list)
        .child(bar);
    let opener = s.key_of("icon");
    close_outside(picker, Some(opener.clone()), pane.set(|s| s.picker = None)).on_escape(pane.on(close)).anchored(
        opener,
        Side::Bottom,
        Align::Start,
        6.0,
    )
}

fn line_key(s: &Doc, i: usize) -> String {
    match s.emoji.lines.get(i) {
        Some(Line::Heading(section)) => format!("heading{section}"),
        _ => format!("line{i}"),
    }
}

fn line(s: &Doc, i: usize, pal: &Palette) -> El {
    match s.emoji.lines.get(i) {
        Some(Line::Heading(section)) => {
            let title = if *section == 0 { "Recent" } else { CATEGORIES[section - 1].title };
            row().h(HEADING).px(PAD + 4.0).center_y().child(text(title).font(label(13.0)).color(pal.muted))
        }
        Some(Line::Cells(cells)) => {
            let current = key(&s.ed.page().icon);
            row().role("row").h(CELL).px(PAD).children(cells.iter().enumerate().map(|(n, (emoji, name))| {
                let (text, on) = (emoji.clone(), key(emoji) == current);
                button(format!("emoji{i}-{n}"), *name, pal, s.pane.on(move |s, tx| pick(s, &text, tx)))
                    .size(CELL, CELL)
                    .fill(pal.line.alpha(if on { 1.0 } else { 0.0 }))
                    .child(draw(emoji, EMOJI))
            }))
        }
        None => el(),
    }
}
