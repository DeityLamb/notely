//! The app's state, and what the keyboard and the mouse do to it.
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

use std::cell::Cell;
use std::ops::Range;

use notely_core::{Block, Editor, Kind, Page, Pos, Selection, mark, markdown, store};
use rune::{ClipboardContent, Drag, Key, KeyEvent, LiveRegion, Mods, Phase, TextEdit, TextSelection, Tx};

use crate::colors::ColorPicker;
use crate::emoji::picker::EmojiPicker;
use crate::pages::{Closed, Pages};
use crate::popups::{LangMenu, LinkUi, MathEdit, Menu, Picker};
use crate::{pages, storage};

/// Seconds the document must be left alone before it is saved, and the
/// longest unsaved changes wait while editing never pauses.
const SAVE_DELAY: f64 = 0.4;
const SAVE_AT_MOST: f64 = 3.0;
/// Seconds a copy button shows a tick after copying.
const COPIED: f64 = 1.2;
/// Seconds a tap waits, to see whether it was the start of a swipe.
const TAP: f64 = 0.06;
/// Seconds after a press on the title that blocks stop being selected.
const UNPICK: f64 = 0.02;
/// How far the pointer moves, in points, before a press is a drag.
const DRAG: f32 = 4.0;
/// How near the edge of the window a drag scrolls, and how fast at most.
const EDGE: f32 = 24.0;
const EDGE_SPEED: f32 = 16.0;

/// Blocks being dragged by their handle.
pub struct Moving {
    pub blocks: Range<usize>,
    /// The block they would be dropped in front of.
    pub to: usize,
    /// Where the pointer is, in the window.
    pub pointer: [f32; 2],
}

/// A box drawn beside the text, which selects the blocks it touches: where
/// it started, from the document's top left, and where the document and the
/// pointer are, in the window.
#[derive(Clone, Copy)]
pub struct Marquee {
    pub start: [f32; 2],
    pub origin: [f32; 2],
    pub pointer: [f32; 2],
}

/// What was copied with a button, which shows a tick for a moment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    Link,
    Code(u32),
}

#[derive(Default)]
pub struct Saver {
    /// Document version last written to storage.
    saved: u32,
    /// Latest unsaved version and the time it was first seen.
    pending: Option<(u32, f64)>,
    /// When the oldest unsaved change was made.
    dirty_since: Option<f64>,
    /// Version whose save failed; not retried until the document changes.
    failed: Option<u32>,
}

impl Saver {
    /// For a document whose version `saved` is what storage has.
    pub fn saved(saved: u32) -> Saver {
        Saver { saved, ..Saver::default() }
    }
}

pub struct Doc {
    /// The open page, and the others.
    pub ed: Editor,
    pub pages: Pages,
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
    started: bool,
}

/// The document a new user starts with: its heading becomes the page's
/// title, under an icon and a cover.
pub fn welcome() -> (Page, Vec<Block>) {
    let mut blocks = markdown::parse(notely_core::WELCOME);
    let mut page = Page { icon: "👋".into(), cover: "lavender".into(), ..Page::default() };
    if blocks.first().is_some_and(|b| b.kind == Kind::H1) {
        page.title = blocks.remove(0).text.as_str().to_owned();
    }
    (page, blocks)
}

impl Doc {
    pub fn load() -> Doc {
        let (pages, page) = Pages::start();
        Doc::new(pages, page)
    }

    /// Shows `page`, which is the open one of `pages`.
    pub fn new(pages: Pages, Closed { ed, saver, scroll }: Closed) -> Doc {
        Doc {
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
            started: false,
        }
    }

    /// Takes over what is known of the window from the page shown before.
    pub fn keep_window(&mut self, old: &Doc) {
        (self.viewport, self.pointer, self.touch) = (old.viewport, old.pointer, old.touch);
        self.started = old.started;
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
        tx.focus("held", false);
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

    // ---- typing ----

    /// The text field's text changed: the editor makes the same change.
    pub fn typed(&mut self, tx: &mut Tx) {
        let Some(i) = self.live.and_then(|id| self.index(id)) else { return };
        let (old, new) = (self.ed.blocks()[i].text.as_str().to_owned(), self.field.text.clone());
        if old == new {
            return;
        }
        self.ed.set_time(tx.clock() * 1000.0);
        self.typing = true;
        self.goal_x = None;
        let sel = self.ed.selection();
        let (from, to) = (sel.start().offset, sel.end().offset);
        // What came in place of the selection, if that is all that changed.
        let tail = old.len() - to.min(old.len());
        let put = (new.len() >= from + tail && new.is_char_boundary(from) && new.is_char_boundary(new.len() - tail))
            .then(|| &new[from..new.len() - tail])
            .filter(|_| new[..from] == old[..from] && new.ends_with(&old[to..]));
        match put {
            Some("") => self.ed.delete_selection(),
            Some(text) if !text.contains('\n') => {
                self.ed.type_text(text);
                if text == "/" {
                    self.open_menu();
                }
            }
            Some(text) => self.ed.insert_text(text),
            None => {
                let (range, text) = difference(&old, &new);
                if text.is_empty() {
                    self.ed.delete_span(Pos::new(i, range.start), Pos::new(i, range.end));
                } else {
                    self.ed.replace_text(i, range, text);
                }
            }
        }
        self.resync(tx);
    }

    /// After the text field changed: shows what the editor made of it, unless
    /// that is just what the field shows already.
    fn resync(&mut self, tx: &mut Tx) {
        let sel = self.ed.selection();
        let b = &self.ed.blocks()[sel.focus.block];
        let same = self.live == Some(b.id)
            && b.kind != Kind::Math
            && sel.anchor.block == sel.focus.block
            && self.field.text == b.text.as_str()
            && (self.field.anchor, self.field.focus) == (sel.anchor.offset, sel.focus.offset);
        if same { self.changed() } else { self.show(tx) }
    }

    /// The caret or the selection moved inside the text field.
    pub fn moved(&mut self) {
        let Some(i) = self.live.and_then(|id| self.index(id)) else { return };
        if self.field.text != self.ed.blocks()[i].text.as_str() {
            return;
        }
        let sel = Selection { anchor: Pos::new(i, self.field.anchor), focus: Pos::new(i, self.field.focus) };
        if sel != self.ed.selection() {
            self.ed.set_selection(sel);
            self.changed();
        }
    }

    /// The invisible field's text changed without a key press the app heard:
    /// an input method or dictation put something in place of the selected
    /// text, or the browser or the field's menu deleted it.
    pub fn held_typed(&mut self, tx: &mut Tx) {
        if self.held.text == self.held_text {
            return;
        }
        let text = self.held.text.clone();
        if text.is_empty() {
            self.delete_selected(tx);
        } else if self.across().is_some() {
            self.edit(tx, |ed| ed.insert_text(&text));
        } else if let Some((anchor, focus)) = self.picked {
            self.pick(anchor, focus, tx);
        }
    }

    /// Deletes the selection that the invisible field stands for.
    fn delete_selected(&mut self, tx: &mut Tx) {
        match self.picked {
            Some((a, b)) => self.edit(tx, |ed| ed.delete_blocks(a.min(b)..a.max(b) + 1)),
            None => self.edit(tx, Editor::delete_selection),
        }
        tx.announce("Selection deleted", LiveRegion::Polite);
    }

    pub fn paste(&mut self, content: &ClipboardContent, tx: &mut Tx) -> bool {
        let text = content.text().replace('\r', "");
        if text.is_empty() {
            return false;
        }
        if self.picked.is_some() {
            self.select_picked();
        }
        self.edit(tx, |ed| ed.paste(&text));
        true
    }

    /// What Copy puts on the clipboard: Markdown.
    fn markdown(&self) -> String {
        self.pages.with_titles(match self.picked {
            Some((a, b)) => markdown::serialize(&self.ed.blocks()[a.min(b)..=a.max(b)]),
            None => self.ed.selection_markdown(),
        })
    }

    pub fn copy(&self) -> Option<ClipboardContent> {
        let some = self.picked.is_some() || !self.ed.selection().is_collapsed();
        some.then(|| ClipboardContent::new(self.markdown()))
    }

    // ---- keys ----

    /// Keys in the block with the text field; false leaves the key to it.
    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(i) = self.live.and_then(|id| self.index(id)) else { return false };
        if self.menu_key(&ev.key, tx) || self.back_key(ev, tx) {
            return true;
        }
        if !matches!(ev.key, Key::Up | Key::Down | Key::Modifier { .. }) {
            self.goal_x = None;
        }
        if self.command_key(ev, tx) {
            return true;
        }
        let (a, b) = self.field.range();
        let (focus, len, n) = (self.field.focus, self.field.text.len(), self.ed.blocks().len());
        let shift = ev.mods.shift;
        match ev.key {
            Key::Command('a') => {
                // First the text of the block, then every block.
                if a > 0 || b < len {
                    return false;
                }
                self.pick_and_reveal(0, n - 1, tx);
            }
            Key::Enter if shift => self.edit(tx, Editor::insert_line_break),
            Key::Enter => self.edit(tx, Editor::insert_paragraph),
            Key::Backspace if b == 0 => self.edit(tx, Editor::delete_backward),
            Key::Delete if a == len => self.edit(tx, Editor::delete_forward),
            Key::Escape => {
                let open = self.link.is_open() || self.lang.is_some();
                (self.link, self.lang) = (LinkUi::Closed, None);
                return open;
            }
            Key::Up | Key::Down => return self.vertical(i, ev.key == Key::Down, shift, tx),
            Key::Home if ev.mods.cmd => self.go_and_reveal(Pos::default(), shift, tx),
            Key::End if ev.mods.cmd => self.go_and_reveal(Pos::new(n - 1, self.len(n - 1)), shift, tx),
            // At the edge of the block's text, on into the next block.
            Key::Right if focus == len && (shift || a == b) => {
                let next = if shift { self.text_after(i) } else { Some(i + 1).filter(|&j| j < n) };
                let Some(j) = next else { return false };
                self.go_and_reveal(Pos::new(j, 0), shift, tx);
            }
            Key::Left if focus == 0 && (shift || a == b) => {
                let next = if shift { self.text_before(i) } else { i.checked_sub(1) };
                let Some(j) = next else { return false };
                self.go_and_reveal(Pos::new(j, self.len(j)), shift, tx);
            }
            _ => return false,
        }
        true
    }

    /// Moves the caret, or with `extend` the end of the selection, to
    /// another block. A formula or a divider is selected rather than entered:
    /// arrows go on past it.
    fn go(&mut self, to: Pos, extend: bool, tx: &mut Tx) {
        let was = self.ed.selection();
        if !extend && !self.has_text(to.block) {
            return self.pick_and_reveal(to.block, to.block, tx);
        }
        self.ed.set_selection(Selection { anchor: if extend { was.anchor } else { to }, focus: to });
        self.picked = None;
        self.say_change(was, tx);
        self.show(tx);
    }

    /// `go` from the keyboard, which can reach places out of view.
    fn go_and_reveal(&mut self, to: Pos, extend: bool, tx: &mut Tx) {
        let leaves_blocks = self.picked.is_some();
        self.go(to, extend, tx);
        if leaves_blocks {
            // Their selection fades, and what is next to them is in view.
            tx.scroll_into_view(format!("w{}", self.id(to.block)));
        } else {
            self.reveal(to.block, tx);
        }
    }

    /// Up and Down: past the block's first and last line they go on into the
    /// next block, in the same column.
    fn vertical(&mut self, i: usize, down: bool, shift: bool, tx: &mut Tx) -> bool {
        let field = format!("f{}", self.id(i));
        if tx.input_at_visual_edge(&field, !down) == Some(false) {
            return false;
        }
        let x = self.goal_x.or_else(|| tx.input_caret(&field).map(|c| c[0])).unwrap_or(0.0);
        self.goal_x = Some(x);
        let next = match (down, shift) {
            (true, true) => self.text_after(i),
            (false, true) => self.text_before(i),
            (true, false) => Some(i + 1).filter(|&j| j < self.ed.blocks().len()),
            (false, false) => i.checked_sub(1),
        };
        match next {
            Some(j) => self.go_line(j, down, x, shift, tx),
            None if !down && !shift => self.focus_title(tx),
            None => return false,
        }
        true
    }

    /// Goes to block `j`: its first line coming down, its last coming up.
    fn go_line(&mut self, j: usize, down: bool, x: f32, extend: bool, tx: &mut Tx) {
        if !self.has_text(j) {
            return self.go_and_reveal(Pos::new(j, 0), extend, tx);
        }
        let end = if down { 0 } else { self.len(j) };
        tx.text_offset_on_edge_line(format!("r{}", self.id(j)), down, x, move |s: &mut Doc, at, tx| {
            s.go_and_reveal(Pos::new(j, at.unwrap_or(end)), extend, tx);
        });
    }

    /// Shortcuts that act on the selection, whatever it is; true if `ev` is
    /// one of them.
    fn command_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Mods { shift, cmd, .. } = ev.mods;
        let toggle = |s: &mut Doc, tx: &mut Tx, m: u8| s.edit(tx, |ed| ed.toggle_mark(m));
        match (&ev.key, cmd, shift) {
            (Key::Tab, false, back) => self.edit(tx, |ed| ed.tab(back)),
            (Key::Enter, true, _) => self.edit(tx, Editor::mod_enter),
            (Key::Up, true, true) => self.edit(tx, |ed| ed.move_blocks(true)),
            (Key::Down, true, true) => self.edit(tx, |ed| ed.move_blocks(false)),
            (Key::Command(_), ..) => match (letter(ev, tx), shift) {
                (Some('b'), false) => toggle(self, tx, mark::BOLD),
                (Some('i'), false) => toggle(self, tx, mark::ITALIC),
                (Some('u'), false) => toggle(self, tx, mark::UNDERLINE),
                (Some('e'), false) => toggle(self, tx, mark::CODE),
                (Some('s' | 'x'), true) => toggle(self, tx, mark::STRIKE),
                (Some('k'), false) => self.edit_link(tx),
                (Some('z'), false) => self.edit(tx, |ed| _ = ed.undo()),
                (Some('z'), true) | (Some('y'), false) => self.edit(tx, |ed| _ = ed.redo()),
                (Some(digit @ '0'..='9'), true) => {
                    const KINDS: [Kind; 10] = [
                        Kind::Paragraph,
                        Kind::H1,
                        Kind::H2,
                        Kind::H3,
                        Kind::Todo,
                        Kind::Bullet,
                        Kind::Numbered,
                        Kind::Quote,
                        Kind::Code,
                        Kind::Math,
                    ];
                    self.edit(tx, |ed| ed.set_kind(KINDS[usize::from(digit as u8 - b'0')]));
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Keys while the invisible field has the keyboard.
    pub fn held_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.back_key(ev, tx) {
            return true;
        }
        match self.picked {
            Some(picked) => self.picked_key(picked, ev, tx),
            None => self.across_key(ev, tx),
        }
    }

    fn across_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(sel) = self.across() else { return false };
        if self.command_key(ev, tx) {
            return true;
        }
        let arrow = matches!(ev.key, Key::Home | Key::End | Key::Left | Key::Right | Key::Up | Key::Down);
        if arrow && ev.mods.shift {
            if let Some(focus) = self.reach(sel, &ev.key, ev.mods) {
                self.go_and_reveal(focus, true, tx);
            }
            return true;
        }
        match &ev.key {
            Key::Text(t) if !ev.mods.cmd => self.edit(tx, |ed| ed.type_text(t)),
            Key::Backspace | Key::Delete => self.delete_selected(tx),
            Key::Enter => self.edit(tx, Editor::insert_paragraph),
            Key::Command('c') => tx.copy(self.markdown()),
            Key::Command('x') => {
                tx.copy(self.markdown());
                self.delete_selected(tx);
            }
            Key::Command('a') => self.pick_and_reveal(0, self.ed.blocks().len() - 1, tx),
            // Without Shift, an arrow collapses the selection.
            Key::Left | Key::Up | Key::Home => self.go_and_reveal(sel.start(), false, tx),
            Key::Right | Key::Down | Key::End => self.go_and_reveal(sel.end(), false, tx),
            Key::Escape => self.go_and_reveal(sel.focus, false, tx),
            _ => return false,
        }
        true
    }

    /// Where Shift and a key take the end of a selection that covers several
    /// blocks. Up and Down go by whole blocks.
    fn reach(&self, sel: Selection, key: &Key, mods: Mods) -> Option<Pos> {
        let Pos { block: i, offset } = sel.focus;
        let (next, prev) = (self.text_after(i), self.text_before(i));
        let forward = sel.focus >= sel.anchor;
        let text = &self.ed.blocks()[i].text;
        let n = self.ed.blocks().len();
        Some(match key {
            Key::Home if mods.cmd => Pos::new((0..=i).find(|&j| self.has_text(j))?, 0),
            Key::End if mods.cmd => {
                let j = (i..n).rev().find(|&j| self.has_text(j))?;
                Pos::new(j, self.len(j))
            }
            Key::Home => Pos::new(i, 0),
            Key::End => Pos::new(i, text.len()),
            Key::Right => match text.next_offset(offset) {
                Some(offset) => Pos::new(i, offset),
                None => Pos::new(next?, 0),
            },
            Key::Left => match text.prev_offset(offset) {
                Some(offset) => Pos::new(i, offset),
                None => prev.map(|j| Pos::new(j, self.len(j)))?,
            },
            Key::Down if forward && offset < text.len() => Pos::new(i, text.len()),
            Key::Down => next.map(|j| Pos::new(j, if j > sel.anchor.block { self.len(j) } else { 0 }))?,
            Key::Up if !forward && offset > 0 => Pos::new(i, 0),
            Key::Up => prev.map(|j| Pos::new(j, if j < sel.anchor.block { 0 } else { self.len(j) }))?,
            _ => return None,
        })
    }

    /// Selects as text the blocks selected as blocks, for commands that take
    /// a selection.
    fn select_picked(&mut self) {
        if let Some((a, b)) = self.picked {
            let (lo, hi) = (a.min(b), a.max(b));
            self.ed.set_selection(Selection { anchor: Pos::new(lo, 0), focus: Pos::new(hi, self.len(hi)) });
        }
    }

    fn picked_key(&mut self, (anchor, focus): (usize, usize), ev: &KeyEvent, tx: &mut Tx) -> bool {
        let last = self.ed.blocks().len() - 1;
        let (lo, hi) = (anchor.min(focus), anchor.max(focus));
        let Mods { shift, cmd, .. } = ev.mods;
        let object = lo == hi && !self.has_text(lo);
        match &ev.key {
            Key::Backspace | Key::Delete => self.delete_selected(tx),
            Key::Command('c') => tx.copy(self.markdown()),
            Key::Command('x') if !shift => {
                tx.copy(self.markdown());
                self.delete_selected(tx);
            }
            Key::Command('a') => self.pick_and_reveal(0, last, tx),
            Key::Enter if object && !cmd => match self.ed.blocks()[lo].kind {
                Kind::Math => self.open_math(lo, tx),
                Kind::Page(id) => self.open_page(id, tx),
                _ => self.edit(tx, |ed| ed.add_below(lo)),
            },
            Key::Escape | Key::Enter if !cmd => {
                let to =
                    if self.has_text(hi) { hi } else { self.text_after(hi).or(self.text_before(hi)).unwrap_or(hi) };
                if self.has_text(to) {
                    self.go_and_reveal(Pos::new(to, self.len(to)), false, tx);
                }
            }
            // Arrows step over a formula or a divider picked on the way.
            Key::Up | Key::Left if object && !shift && !cmd => match lo.checked_sub(1) {
                Some(j) => self.go_and_reveal(Pos::new(j, self.len(j)), false, tx),
                None => self.focus_title(tx),
            },
            Key::Down | Key::Right if object && !shift && !cmd => {
                if hi < last {
                    self.go_and_reveal(Pos::new(hi + 1, 0), false, tx);
                }
            }
            Key::Up | Key::Down if !cmd => {
                let to = if ev.key == Key::Up { focus.saturating_sub(1) } else { (focus + 1).min(last) };
                self.pick_and_reveal(if shift { anchor } else { to }, to, tx);
            }
            Key::Command(_) if matches!(letter(ev, tx), Some('z' | 'y')) => return self.command_key(ev, tx),
            // Commands that work on the blocks of a text selection.
            Key::Tab | Key::Up | Key::Down | Key::Command(_) => {
                let blocks = matches!(ev.key, Key::Command(_)) && !matches!(letter(ev, tx), Some('0'..='9'));
                if blocks || !(shift || ev.key == Key::Tab) {
                    return false;
                }
                self.select_picked();
                self.command_key(ev, tx);
                let sel = self.ed.selection();
                let (a, b) = (sel.start().block, sel.end().block);
                let (anchor, focus) = if anchor <= focus { (a, b) } else { (b, a) };
                self.pick_and_reveal(anchor, focus, tx);
            }
            // Typing leaves them as they are.
            Key::Text(_) => {}
            _ => return false,
        }
        true
    }

    // ---- the title ----

    pub fn focus_title(&mut self, tx: &mut Tx) {
        self.title.set_caret(self.title.text.len());
        tx.focus("title", false);
        self.title_focused(tx);
    }

    /// The title has the keyboard: the document shows no caret.
    pub fn title_focused(&mut self, tx: &mut Tx) {
        (self.live, self.menu) = (None, None);
        // Not at once: Rune does not animate what a press on a field changes,
        // and the selection of blocks is to fade.
        self.unpick = Some(tx.clock() + UNPICK);
        tx.request_poll();
        self.ed.set_selection(Selection::caret(self.ed.selection().focus));
        self.link = LinkUi::Closed;
    }

    pub fn title_typed(&mut self, tx: &mut Tx) {
        // A pasted line break or tab has no place in a title.
        if self.title.text.contains(['\n', '\r', '\t']) {
            let at = self.title.focus;
            self.title = TextEdit::new(self.title.text.replace(['\n', '\r', '\t'], " "));
            self.title.set_caret(at);
        }
        let mut page = self.ed.page().clone();
        page.title.clone_from(&self.title.text);
        self.ed.set_page(page);
        self.name_window(tx);
    }

    pub fn title_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.back_key(ev, tx) {
            return true;
        }
        let on = match ev.key {
            Key::Enter => true,
            Key::Down if !ev.mods.shift => tx.input_at_visual_edge("title", false) != Some(false),
            _ => false,
        };
        if on {
            self.go_and_reveal(Pos::default(), false, tx);
        }
        on
    }

    pub fn set_page(&mut self, change: impl FnOnce(&mut Page)) {
        let mut page = self.ed.page().clone();
        change(&mut page);
        self.ed.set_page(page);
    }

    // ---- the mouse ----

    /// A press anywhere in the window.
    pub fn pressed(&mut self, x: f32, y: f32, tx: &mut Tx) {
        self.down = (x, y, tx.mods().shift);
        self.goal_x = None;
        self.typing = false;
    }

    /// A press on a block's text ended: a click, unless it left a selection.
    pub fn released(&mut self, id: u32, tx: &mut Tx) {
        if tx.text_selection().is_some() {
            return;
        }
        if std::mem::take(&mut self.touch) {
            // A swipe that begins to scroll ends its press too.
            self.tap = Some((id, tx.clock() + TAP));
            return tx.request_poll();
        }
        self.click(id, tx);
    }

    /// The page scrolled: the finger on it is not tapping.
    pub fn scrolled(&mut self, to: f32) {
        self.scroll = to;
        self.tap = None;
    }

    /// A click in a block, where the last press landed.
    fn click(&mut self, id: u32, tx: &mut Tx) {
        let (x, y, shift) = self.down;
        tx.text_offset_at(format!("r{id}"), x, y, move |s: &mut Doc, at, tx| {
            if let Some(i) = s.index(id) {
                s.go(Pos::new(i, at.unwrap_or(0)), shift, tx);
            }
        });
    }

    /// The mouse finished a selection: a drag, a double-click or a
    /// Shift+click.
    pub fn selected(&mut self, sel: &TextSelection, tx: &mut Tx) {
        let place = |key: Option<&str>| self.index(key?.strip_prefix('r')?.parse().ok()?);
        let mut ends = sel.texts().iter().filter_map(|t| Some((place(t.key())?, t.range())));
        let Some((i, first)) = ends.next() else { return };
        let (j, last) = ends.next_back().unwrap_or((i, first.clone()));
        let (a, b) = (Pos::new(i, first.start), Pos::new(j, last.end));
        let (anchor, focus) = if sel.backward() { (b, a) } else { (a, b) };
        self.picked = None;
        self.ed.set_selection(Selection { anchor, focus });
        self.say_change(Selection::caret(anchor), tx);
        self.show(tx);
    }

    /// Presses beside, between and below the blocks: a click goes to the
    /// nearest text, a drag draws a box that selects the blocks it touches.
    pub fn beside(&mut self, d: &Drag, tx: &mut Tx) {
        let pointer = d.window_point();
        match d.phase {
            Phase::Down => {}
            Phase::Move if self.marquee.is_none() && d.dx.hypot(d.dy) < DRAG => {}
            Phase::Move => {
                let from = [pointer[0] - d.dx, pointer[1] - d.dy];
                self.scroll_at_edge(pointer[1], tx);
                tx.read_elements(move |s: &mut Doc, all, tx| {
                    let rect = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect);
                    let Some([x, y, ..]) = rect("doc") else { return };
                    let start = s.marquee.map_or([from[0] - x, from[1] - y], |m| m.start);
                    s.marquee = Some(Marquee { start, origin: [x, y], pointer });
                    let (x0, x1) = ((start[0] + x).min(pointer[0]), (start[0] + x).max(pointer[0]));
                    let (y0, y1) = ((start[1] + y).min(pointer[1]), (start[1] + y).max(pointer[1]));
                    let touched: Vec<usize> = rows(s, all)
                        .filter(|(_, [_, top, _, h])| *top < y1 && top + h > y0)
                        .filter(|(i, _)| {
                            let body = rect(&format!("b{}", s.id(*i)));
                            body.is_some_and(|[left, _, w, _]| left < x1 && left + w > x0)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    let ends = touched
                        .first()
                        .zip(touched.last())
                        .map(|(&a, &b)| if d_up(start[1] + y, pointer[1]) { (b, a) } else { (a, b) });
                    match ends {
                        Some(ends) if s.picked != Some(ends) => s.pick(ends.0, ends.1, tx),
                        Some(_) => {}
                        None => s.picked = None,
                    }
                });
            }
            Phase::Up if self.marquee.take().is_some() => {
                if self.picked.is_none() {
                    self.show(tx);
                }
            }
            Phase::Up if d.cancelled() => {}
            Phase::Up => self.click_beside(pointer, d.press_mods().shift, tx),
        }
    }

    fn click_beside(&mut self, [x, y]: [f32; 2], shift: bool, tx: &mut Tx) {
        tx.read_elements(move |s: &mut Doc, all, tx| {
            let near = rows(s, all).find(|(_, [_, top, _, h])| y < top + h);
            let Some((i, [left, ..])) = near else {
                return s.edit(tx, Editor::focus_end);
            };
            let id = s.id(i);
            if !s.has_text(i) {
                return s.pick(i, i, tx);
            }
            let end = if x < left + crate::view::MARGIN { 0 } else { s.len(i) };
            tx.text_offset_at(format!("r{id}"), x, y, move |s: &mut Doc, at, tx| {
                s.go(Pos::new(i, at.unwrap_or(end)), shift, tx)
            });
        });
    }

    /// The handle of a block: a click selects the block, a drag moves it.
    pub fn grip(&mut self, id: u32, d: &Drag, tx: &mut Tx) {
        let Some(i) = self.index(id) else { return };
        let pointer = d.window_point();
        match d.phase {
            Phase::Down => {}
            Phase::Move if self.moving.is_none() && d.dx.hypot(d.dy) < DRAG => {}
            Phase::Move => {
                if self.moving.is_none() {
                    // A handle inside a selection of several blocks takes them all.
                    let sel = self.ed.selection();
                    let (a, b) =
                        self.picked.map_or((sel.start().block, sel.end().block), |(a, b)| (a.min(b), a.max(b)));
                    let several = a != b || self.picked.is_some();
                    let all = several && (a..=b).contains(&i);
                    let blocks = if all { self.ed.with_nested(a..b + 1) } else { self.ed.subtree(i) };
                    self.moving = Some(Moving { blocks, to: i, pointer });
                }
                self.scroll_at_edge(pointer[1], tx);
                tx.read_elements(move |s: &mut Doc, all, _| {
                    let to = rows(s, all).filter(|(_, [_, top, _, h])| top + h / 2.0 < pointer[1]).count();
                    if let Some(moving) = &mut s.moving {
                        (moving.to, moving.pointer) = (to, pointer);
                    }
                });
            }
            Phase::Up => match self.moving.take() {
                Some(_) if d.cancelled() => {}
                Some(Moving { blocks, to, .. }) => {
                    // The selection follows the blocks: it says where they went.
                    let ends = Selection { anchor: Pos::new(blocks.start, 0), focus: Pos::new(blocks.end - 1, 0) };
                    self.ed.set_selection(ends);
                    self.ed.move_range(blocks, to);
                    let sel = self.ed.selection();
                    self.pick(sel.anchor.block, sel.focus.block, tx);
                }
                None if d.cancelled() => {}
                None => {
                    // With Shift, from where the selection started up to here.
                    let end = self.ed.subtree(i).end - 1;
                    match self.picked.filter(|_| d.press_mods().shift) {
                        Some((anchor, _)) if anchor > i => self.pick(anchor, i, tx),
                        Some((anchor, _)) => self.pick(anchor, end, tx),
                        None => self.pick(i, end, tx),
                    }
                }
            },
        }
    }

    /// A drag at or past the top or bottom edge scrolls that way.
    fn scroll_at_edge(&mut self, y: f32, tx: &mut Tx) {
        let [_, top, _, h] = self.viewport;
        let push = (y - (top + h - EDGE)).max(0.0) - (top + EDGE - y).max(0.0);
        if push != 0.0 && h > 0.0 {
            let step = push.clamp(-EDGE_SPEED, EDGE_SPEED);
            tx.read_scroll_offset("scroll", move |_: &mut Doc, at, tx| {
                if let Some(at) = at {
                    tx.scroll_to_y("scroll", at.offset[1] + step);
                }
            });
            tx.drag_repeat_next_frame();
        }
    }

    // ---- time ----

    pub fn copied(&mut self, what: Copied, tx: &mut Tx) {
        self.copied = Some((what, tx.clock() + COPIED));
    }

    /// Runs before every frame: whatever waits for its time.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !std::mem::replace(&mut self.started, true) {
            self.name_window(tx);
            self.show(tx);
            changed = true;
        }
        if let Some(due) = self.unpick {
            if now >= due {
                (self.unpick, self.picked) = (None, None);
                tx.animated();
                changed = true;
            } else {
                tx.wake_at(due);
            }
        }
        if let Some((_, until)) = self.copied {
            if now >= until {
                self.copied = None;
                changed = true;
            } else {
                tx.wake_at(until);
            }
        }
        if let Some((id, due)) = self.tap {
            if now >= due {
                self.tap = None;
                self.click(id, tx);
                // Where it landed is known after this poll.
                tx.wake_after(std::time::Duration::ZERO);
                changed = true;
            } else {
                tx.wake_at(due);
            }
        }
        changed |= self.link_due(now, tx);
        if self.ed.version() != self.drawn {
            self.pages.learn(self.ed.blocks());
            self.drawn = self.ed.version();
        }
        self.autosave(now, tx);
        #[cfg(feature = "probe")]
        crate::probe::report(self);
        changed
    }

    /// Saves once the document has been left alone for `SAVE_DELAY`.
    fn autosave(&mut self, now: f64, tx: &mut Tx) {
        let version = self.ed.version();
        if version == self.saver.saved || self.saver.failed == Some(version) {
            return;
        }
        let since = *self.saver.dirty_since.get_or_insert(now);
        let seen = match self.saver.pending {
            Some((v, seen)) if v == version => seen,
            _ => now,
        };
        self.saver.pending = Some((version, seen));
        let due = (seen + SAVE_DELAY).min(since + SAVE_AT_MOST);
        if now >= due { self.save() } else { tx.wake_at(due) }
    }

    /// Writes the document to storage, if it changed.
    pub fn save(&mut self) {
        let version = self.ed.version();
        if version != self.saver.saved {
            match storage::save(&pages::name(self.pages.open()), &store::save(self.ed.page(), self.ed.blocks())) {
                Ok(()) => self.saver.saved = version,
                Err(err) => {
                    self.saver.failed = Some(version);
                    crate::log(&format!("notely: could not save: {err}"));
                }
            }
        }
        (self.saver.pending, self.saver.dirty_since) = (None, None);
    }
}

/// Whether a box drawn from `start` goes up to `end`.
fn d_up(start: f32, end: f32) -> bool {
    end < start
}

/// The index of every block and where its row is in the window.
fn rows<'a>(s: &'a Doc, all: &'a [rune::ElementInfo]) -> impl Iterator<Item = (usize, [f32; 4])> + 'a {
    // Both are in the order of the document.
    let mut blocks = s.ed.blocks().iter().enumerate();
    all.iter().filter_map(move |e| {
        let id: u32 = e.key.as_deref()?.strip_prefix('w')?.parse().ok()?;
        let (i, _) = blocks.find(|(_, b)| b.id == id)?;
        Some((i, e.rect))
    })
}

/// The letter or digit of a shortcut, wherever the keyboard's layout has it.
pub fn letter(ev: &KeyEvent, tx: &Tx) -> Option<char> {
    let Key::Command(c) = ev.key else { return None };
    let key = tx.physical_key().map(|key| format!("{key:?}")).unwrap_or_default();
    if let Some(digit) = key.strip_prefix("Digit").filter(|_| ev.mods.shift) {
        return digit.chars().next();
    }
    if !c.is_ascii()
        && let Some(letter) = key.strip_prefix("Key")
    {
        return letter.chars().next().map(|c| c.to_ascii_lowercase());
    }
    Some(c.to_ascii_lowercase())
}

/// The part of `old` that `new` has something else in place of, and that.
pub fn difference<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let mut start = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let (rest, put) = (&old[start..], &new[start..]);
    let mut end = rest.bytes().rev().zip(put.bytes().rev()).take_while(|(a, b)| a == b).count();
    while !rest.is_char_boundary(rest.len() - end) || !put.is_char_boundary(put.len() - end) {
        end -= 1;
    }
    (start..old.len() - end, &put[..put.len() - end])
}

/// Text for a screen reader to say: not a whole page of it.
fn spoken(text: &str) -> String {
    let short: String = text.chars().take(200).collect();
    if short.trim().is_empty() { "blank".to_owned() } else { short }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difference_is_the_part_that_changed() {
        assert_eq!(difference("one two", "one big two"), (4..4, "big "));
        assert_eq!(difference("one big two", "one two"), (4..8, ""));
        assert_eq!(difference("aaa", "aaaa"), (3..3, "a"));
        assert_eq!(difference("", "new"), (0..0, "new"));
        // Letters that share a byte are replaced whole.
        assert_eq!(difference("жук", "зук"), (0..2, "з"));
    }

    #[test]
    fn new_users_get_the_welcome_page() {
        let (page, blocks) = welcome();
        assert_eq!(page.title, "Welcome to Notely");
        assert!(blocks.iter().any(|b| b.kind == Kind::Math) && blocks.iter().any(|b| b.kind == Kind::Todo));
    }
}
