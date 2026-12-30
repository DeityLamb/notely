//! An editor of one page: its state, and what it shows of the selection. What
//! the keyboard and the mouse do to it is in the files of `doc/`.
//!
//! `notely_core::Editor` holds the document and its selection, and is the
//! only thing that changes either. A screen reader wants the page to be real
//! headings, lists and links, and wants typing to happen in a real text
//! field; a selection has to cross blocks, which a text field cannot. So the
//! view (`view.rs`) draws every block as static text, and:
//!
//! - the block with the caret (`live`) has a text field under its static
//!   text, which has the keyboard. What is typed into it goes to the editor
//!   (`typed`), and what the editor makes of it comes back (`show`);
//! - while the selection covers several blocks, or blocks are selected as
//!   blocks (`picked`), no block has a field. An invisible one holding the
//!   selected text (`held`) has the keyboard: without a focused field a
//!   screen reader takes letters as its own commands, and input methods and
//!   dictation have nowhere to type.
//!
//! Mouse presses always land on the static text, so a drag can start and end
//! in any block, the one with the field included.

mod keys;
mod mouse;
mod saver;
mod title;
mod typing;

use std::cell::Cell;
use std::ops::Range;

use notely_core::{Block, Editor, Kind, PageId, Pos, Selection};
use rune::{LiveRegion, TextEdit, Tx};

pub use keys::{digit, is_backslash, letter};
pub use mouse::{DRAG, Marquee, Moving, scroll_at_edge};
pub use saver::Saver;
pub use typing::difference;

use crate::colors::ColorPicker;
use crate::emoji::picker::EmojiPicker;
use crate::pages::{Closed, Pages};
use crate::popups::{LangMenu, LinkUi, MathEdit, Menu, Picker};
use crate::window::{Ask, Pane};

/// Seconds a copy button shows a tick after copying.
const COPIED: f64 = 1.2;

/// What was copied with a button, which shows a tick for a moment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    Link,
    Code(u32),
}

pub struct Doc {
    /// Where in the window it is.
    pub pane: Pane,
    /// The page, and what it knows of the others.
    pub ed: Editor,
    pub pages: Pages,
    /// What the window should do once the event is handled.
    pub ask: Option<Ask>,
    /// The keyboard was moved to this editor.
    pub focused: bool,
    /// The text field, and the id of the block it is in.
    pub field: TextEdit,
    pub live: Option<u32>,
    /// The invisible field, and the text it was given.
    pub held: TextEdit,
    held_text: String,
    /// Blocks selected as blocks rather than as text: where the selection
    /// started and where it reaches, both included.
    pub picked: Option<(usize, usize)>,
    /// When they stop being selected, after a press on the title.
    unpick: Option<f64>,
    /// Column Up and Down try to stay in, across blocks.
    goal_x: Option<f32>,
    /// The mouse is selecting text.
    pub selecting: bool,
    /// Where the last press landed in the window, and whether with Shift.
    down: (f32, f32, bool),
    /// The last press was a finger's.
    pub touch: bool,
    /// A finger lifted from this block, and when that counts as a tap.
    tap: Option<(u32, f64)>,
    /// Where the pointer is, in the window.
    pub pointer: [f32; 2],
    /// Block under the pointer, whose handles and options are shown.
    pub hot: Option<u32>,
    /// The pointer has not moved since the last typing: no handles meanwhile.
    pub typing: bool,
    pub moving: Option<Moving>,
    /// A page that is dragged over the window, and the block it would be put
    /// in front of here.
    pub carry: Option<(PageId, Option<usize>)>,
    pub marquee: Option<Marquee>,
    /// The scrolled area, in the window.
    pub viewport: [f32; 4],
    /// How far down the page is scrolled.
    pub scroll: f32,
    pub menu: Option<Menu>,
    pub link: LinkUi,
    pub lang: Option<LangMenu>,
    pub math: Option<MathEdit>,
    pub picker: Option<Picker>,
    pub colors: ColorPicker,
    pub emoji: EmojiPicker,
    pub title: TextEdit,
    pub copied: Option<(Copied, f64)>,
    /// Where the selected text was when last drawn, in the window.
    pub anchor: Cell<[f32; 4]>,
    pub saver: Saver,
    /// Document version of the last frame.
    drawn: u32,
}

impl Doc {
    /// Shows `page`, which is the open one of `pages`.
    pub fn new(pane: Pane, pages: Pages, Closed { ed, saver, scroll }: Closed) -> Doc {
        Doc {
            pane,
            ask: None,
            focused: false,
            title: TextEdit::new(ed.page().title.as_str()),
            drawn: ed.version(),
            ed,
            pages,
            saver,
            field: TextEdit::new(""),
            live: None,
            held: TextEdit::new(""),
            held_text: String::new(),
            picked: None,
            unpick: None,
            goal_x: None,
            selecting: false,
            down: (0.0, 0.0, false),
            touch: false,
            tap: None,
            pointer: [-1.0; 2],
            hot: None,
            typing: false,
            moving: None,
            carry: None,
            marquee: None,
            viewport: [0.0; 4],
            scroll,
            menu: None,
            link: LinkUi::Closed,
            lang: None,
            math: None,
            picker: None,
            colors: ColorPicker::default(),
            emoji: EmojiPicker::default(),
            copied: None,
            anchor: Cell::default(),
        }
    }

    /// Takes over what is known of the window from another editor.
    pub fn keep_window(&mut self, from: &Doc) {
        (self.pointer, self.touch) = (from.pointer, from.touch);
        if self.pane == from.pane {
            self.viewport = from.viewport;
        }
    }

    /// The key of an element that the other editor has as well.
    pub fn key_of(&self, name: &str) -> String {
        self.pane.key(name)
    }

    /// The page has just been opened, at a place in it or where it was left.
    /// In a new one the title comes first.
    pub fn arrive(&mut self, place: Option<Pos>, tx: &mut Tx) {
        if let Some(place) = place.filter(|place| place.block < self.ed.blocks().len()) {
            return self.go_and_reveal(place, false, tx);
        }
        let blank = |b: &Block| b.text.is_empty() && b.kind.has_text();
        if self.ed.page().title.is_empty() && self.ed.blocks().iter().all(blank) {
            self.focus_title(tx);
        } else {
            self.show(tx);
        }
        tx.scroll_to_y(self.key_of("scroll"), self.scroll);
        tx.instant();
    }

    /// The keyboard went to the other editor.
    pub fn leave(&mut self) {
        (self.live, self.picked, self.unpick, self.math) = (None, None, None, None);
        (self.menu, self.link, self.lang, self.picker) = (None, LinkUi::Closed, None, None);
        self.colors.open = false;
        self.ed.set_selection(Selection::caret(self.ed.selection().focus));
    }

    /// Names the window, or the browser's tab, after the page.
    pub fn name_window(&self, tx: &mut Tx) {
        let title = self.ed.page().title.trim();
        tx.set_title(if title.is_empty() { "Notely".to_owned() } else { format!("{title} – Notely") });
    }

    // ---- what is where ----

    pub fn index(&self, id: u32) -> Option<usize> {
        self.ed.blocks().iter().position(|b| b.id == id)
    }

    fn id(&self, i: usize) -> u32 {
        self.ed.blocks()[i].id
    }

    fn len(&self, i: usize) -> usize {
        self.ed.blocks()[i].text.len()
    }

    /// Whether a caret can be in the block. A formula, a divider and a page
    /// are selected as blocks instead.
    fn has_text(&self, i: usize) -> bool {
        let kind = self.ed.blocks()[i].kind;
        kind.has_text() && kind != Kind::Math
    }

    fn text_after(&self, i: usize) -> Option<usize> {
        (i + 1..self.ed.blocks().len()).find(|&j| self.has_text(j))
    }

    fn text_before(&self, i: usize) -> Option<usize> {
        (0..i).rev().find(|&j| self.has_text(j))
    }

    /// The selection, while it covers several blocks as text.
    pub fn across(&self) -> Option<Selection> {
        let sel = self.ed.selection();
        (self.picked.is_none() && sel.anchor.block != sel.focus.block).then_some(sel)
    }

    // ---- showing the editor's selection ----

    /// Runs commands of the editor and shows what they did.
    pub fn edit(&mut self, tx: &mut Tx, f: impl FnOnce(&mut Editor)) {
        self.ed.set_time(tx.clock() * 1000.0);
        f(&mut self.ed);
        self.picked = None;
        self.show(tx);
    }

    /// Runs commands of the editor that are not for the keyboard to follow:
    /// what is selected stays so, and the page where it is scrolled to.
    pub fn change_in_place(&mut self, tx: &mut Tx, f: impl FnOnce(&mut Editor)) {
        let picked = self.picked.map(|(a, b)| (self.id(a), self.id(b)));
        self.ed.set_time(tx.clock() * 1000.0);
        f(&mut self.ed);
        self.pages.learn(self.ed.blocks());
        if self.title.text != self.ed.page().title {
            self.title = TextEdit::new(self.ed.page().title.as_str());
        }
        (self.menu, self.math) = (None, None);
        self.picked = picked.and_then(|(a, b)| self.index(a).zip(self.index(b)));
        if picked.is_some() && self.picked.is_none() {
            self.show(tx);
        }
    }

    /// Gives the keyboard to what the editor's selection is in.
    pub fn show(&mut self, tx: &mut Tx) {
        let sel = self.ed.selection();
        if sel.anchor.block != sel.focus.block {
            self.show_span(sel, tx);
            return self.changed();
        }
        let i = sel.focus.block;
        let b = &self.ed.blocks()[i];
        match b.kind {
            Kind::Math => return self.open_math(i, tx),
            Kind::Divider | Kind::Page(_) => return self.pick_and_reveal(i, i, tx),
            _ => {}
        }
        if self.live != Some(b.id) {
            // Rune moves one hidden field from block to block, so a screen
            // reader sees no change of focus and would say nothing.
            tx.announce(spoken(b.text.as_str()), LiveRegion::Polite);
            self.live = Some(b.id);
        }
        if self.field.text != b.text.as_str() {
            self.field = TextEdit::new(b.text.as_str());
        }
        self.field.set_selection(sel.anchor.offset, sel.focus.offset);
        let field = format!("f{}", b.id);
        self.picked = None;
        self.math = None;
        tx.clear_text_selection();
        // Not `focus_when_shown`: a key pressed before it is honoured would
        // cancel it.
        tx.focus(field, false);
        self.focused = true;
        self.set_motion(tx);
        self.changed();
    }

    /// Whether what has just happened is animated. A change to the document
    /// is there at once: text does not slide into place. Without one, all that
    /// comes and goes is what fades, like the toolbar and the selection of
    /// blocks.
    pub fn set_motion(&self, tx: &mut Tx) {
        if self.ed.version() == self.drawn { tx.animated() } else { tx.instant() }
    }

    fn show_span(&mut self, sel: Selection, tx: &mut Tx) {
        if !self.has_text(sel.anchor.block) || !self.has_text(sel.focus.block) {
            return self.pick_and_reveal(sel.anchor.block, sel.focus.block, tx);
        }
        self.hold(self.between(sel.start(), sel.end()), tx);
        let key = |p: Pos| format!("r{}", self.id(p.block));
        tx.select_text_span(key(sel.anchor), sel.anchor.offset, key(sel.focus), sel.focus.offset);
    }

    /// Gives the keyboard to the invisible field, with `text` in it.
    fn hold(&mut self, text: String, tx: &mut Tx) {
        self.live = None;
        self.math = None;
        self.held = TextEdit::new(text.as_str());
        self.held.set_selection(0, text.len());
        self.held_text = text;
        // Every time: selecting static text from code takes the focus.
        tx.focus(self.key_of("held"), false);
        self.focused = true;
        self.set_motion(tx);
    }

    /// Says what a selection across blocks gained or lost, as a screen reader
    /// does by itself in one text field.
    fn say_change(&self, was: Selection, tx: &mut Tx) {
        let sel = self.ed.selection();
        if was.focus == sel.focus || sel.anchor.block == sel.focus.block {
            return;
        }
        let grew = (sel.focus > was.focus) == (sel.focus >= sel.anchor);
        let text = spoken(&self.between(was.focus.min(sel.focus), was.focus.max(sel.focus)));
        let blocks = sel.end().block - sel.start().block + 1;
        let what = if grew { "selected" } else { "unselected" };
        tx.announce(format!("{text} {what}, {blocks} blocks"), LiveRegion::Polite);
    }

    /// The blocks selected as blocks.
    pub fn picked_blocks(&self) -> Option<Range<usize>> {
        self.picked.map(|(a, b)| a.min(b)..a.max(b) + 1)
    }

    /// Those, or the ones that the selected text is in, if it is in several.
    pub fn selected_blocks(&self) -> Range<usize> {
        let across = || self.across().map(|sel| sel.start().block..sel.end().block + 1);
        self.picked_blocks().or_else(across).unwrap_or(0..0)
    }

    /// The text between two positions.
    fn between(&self, a: Pos, b: Pos) -> String {
        let parts = (a.block..=b.block).map(|i| {
            let text = self.ed.blocks()[i].text.as_str();
            let from = if i == a.block { a.offset } else { 0 };
            let to = if i == b.block { b.offset } else { text.len() };
            text.get(from..to).unwrap_or_default()
        });
        parts.filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ")
    }

    /// Selects blocks `anchor` to `focus` as blocks.
    pub fn pick(&mut self, anchor: usize, focus: usize, tx: &mut Tx) {
        let new = self.picked != Some((anchor, focus));
        self.unpick = None;
        self.picked = Some((anchor, focus));
        self.ed.set_selection(Selection::caret(Pos::new(focus, 0)));
        tx.clear_text_selection();
        let names = self.ed.blocks()[anchor.min(focus)..=anchor.max(focus)].iter().map(|b| match b.kind {
            Kind::Divider => "divider".to_owned(),
            Kind::Page(id) => format!("page {}", self.pages.title(id)),
            Kind::Math => format!("equation {}", b.text.as_str()),
            _ => b.text.as_str().to_owned(),
        });
        let names = names.filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ");
        if new {
            let n = anchor.abs_diff(focus) + 1;
            let blocks = if n == 1 { "block" } else { "blocks" };
            tx.announce(format!("{}, {n} {blocks} selected", spoken(&names)), LiveRegion::Polite);
        }
        self.hold(if names.is_empty() { "blank".to_owned() } else { names }, tx);
        (self.menu, self.link, self.lang) = (None, LinkUi::Closed, None);
    }

    /// Selects blocks from the keyboard, which can reach ones out of view.
    fn pick_and_reveal(&mut self, anchor: usize, focus: usize, tx: &mut Tx) {
        self.pick(anchor, focus, tx);
        self.reveal(focus, tx);
    }

    /// Scrolls to a block, at once: with a key held down, a scroll that is
    /// still under way would lag behind.
    fn reveal(&self, i: usize, tx: &mut Tx) {
        tx.scroll_into_view(format!("w{}", self.id(i)));
        tx.instant();
    }

    /// After any change: what was open for the old text closes.
    fn changed(&mut self) {
        self.link = LinkUi::Closed;
        self.lang = None;
        self.update_menu();
    }

    // ---- time ----

    pub fn copied(&mut self, what: Copied, tx: &mut Tx) {
        self.copied = Some((what, tx.clock() + COPIED));
    }

    /// Runs before every frame: whatever waits for its time.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(due) = self.unpick
            && is_due(due, now, tx)
        {
            (self.unpick, self.picked) = (None, None);
            tx.animated();
            changed = true;
        }
        if let Some((_, until)) = self.copied
            && is_due(until, now, tx)
        {
            self.copied = None;
            changed = true;
        }
        if let Some((id, due)) = self.tap
            && is_due(due, now, tx)
        {
            self.tap = None;
            self.click(id, tx);
            // Where it landed is known after this poll.
            tx.wake_after(std::time::Duration::ZERO);
            changed = true;
        }
        changed |= self.link_due(now, tx);
        if self.ed.version() != self.drawn {
            self.pages.learn(self.ed.blocks());
            self.drawn = self.ed.version();
        }
        self.autosave(now, tx);
        changed
    }
}

/// Whether it is time for what is `due`. If not, there is another frame then.
pub fn is_due(due: f64, now: f64, tx: &mut Tx) -> bool {
    if now < due {
        tx.wake_at(due);
    }
    now >= due
}

/// Text for a screen reader to say: not a whole page of it.
fn spoken(text: &str) -> String {
    let short: String = text.chars().take(200).collect();
    if short.trim().is_empty() { "blank".to_owned() } else { short }
}
