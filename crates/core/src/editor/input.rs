//! Typing, line breaks and Enter.

use std::ops::Range;

use super::Editor;
use super::history::Edit;
use crate::doc::{Block, Kind, Pos, Selection};
use crate::text::{Attrs, RichText};

impl Editor {
    pub fn insert_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let mut chars = s.chars();
        let single = match (chars.next(), chars.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        };
        let kind = match single {
            Some(c) if self.sel.is_collapsed() => {
                if c.is_whitespace() {
                    Edit::Space
                } else {
                    Edit::Typing
                }
            }
            _ => Edit::Other,
        };
        self.begin(kind);
        let (start, end) = (self.sel.start(), self.sel.end());
        let attrs = self.attrs_between(start, end);
        let pos = self.delete_range(start, end);
        let pos = self.text_target(pos);
        self.pending = None;
        self.touch(pos.block).text.insert(pos.offset, s, &attrs);
        self.sel = Selection::caret(Pos::new(pos.block, pos.offset + s.len()));
        self.end();
        if let Some(c) = single {
            self.auto_format(c);
        }
    }

    /// Types `s` as if by key presses, each of which can complete a Markdown
    /// shortcut.
    pub fn type_text(&mut self, s: &str) {
        for c in s.chars() {
            self.insert_text(c.encode_utf8(&mut [0; 4]));
        }
    }

    pub fn insert_line_break(&mut self) {
        self.insert_text("\n");
    }

    /// Replaces part of a block's text with what the browser put there
    /// (IME composition, spellcheck), keeping surrounding formatting.
    pub fn replace_text(&mut self, block: usize, range: Range<usize>, s: &str) {
        if block >= self.blocks.len() || self.blocks[block].kind == Kind::Divider {
            return;
        }
        let start = self.clamp_pos(Pos::new(block, range.start));
        let end = self.clamp_pos(Pos::new(block, range.end)).max(start);
        self.begin(Edit::Typing);
        let attrs = self.attrs_between(start, end);
        self.pending = None;
        let text = &mut self.touch(block).text;
        text.delete(start.offset..end.offset);
        text.insert(start.offset, s, &attrs);
        self.sel = Selection::caret(Pos::new(block, start.offset + s.len()));
        self.end();
    }

    /// Enter.
    pub fn insert_paragraph(&mut self) {
        self.begin(Edit::Other);
        let pos = self.delete_range(self.sel.start(), self.sel.end());
        let i = pos.block;
        let (kind, indent, len) = {
            let b = &self.blocks[i];
            (b.kind, b.indent, b.text.len())
        };
        let text = self.blocks[i].text.as_str();
        let at_end = kind == Kind::Paragraph && pos.offset == len;
        let fence = at_end && text.starts_with("```");
        if kind == Kind::Divider || kind == Kind::Math {
            // A formula is one block however long: Enter goes on below it.
            self.open_below(i);
        } else if at_end && text == "$$" {
            let b = self.touch(i);
            b.kind = Kind::Math;
            b.text = RichText::new();
            self.sel = Selection::caret(Pos::new(i, 0));
        } else if kind == Kind::Code {
            self.touch(i).text.insert(pos.offset, "\n", &Attrs::default());
            self.sel = Selection::caret(Pos::new(i, pos.offset + 1));
        } else if fence {
            // What follows the fence names the language.
            let lang = crate::highlight::language(&self.blocks[i].text.as_str()[3..]);
            let b = self.touch(i);
            (b.kind, b.lang) = (Kind::Code, lang);
            b.text = RichText::new();
            self.sel = Selection::caret(Pos::new(i, 0));
        } else if len == 0 && (kind.is_list() || kind == Kind::Quote) {
            // Enter on an empty item steps out of the list.
            if indent > 0 {
                self.outdent(i..i + 1);
            } else {
                let b = self.touch(i);
                (b.kind, b.checked) = (Kind::Paragraph, false);
            }
        } else {
            let mut nb = self.new_block(if kind.is_list() { kind } else { Kind::Paragraph });
            nb.indent = indent;
            if pos.offset == 0 && len > 0 {
                self.splice(i..i, vec![nb]);
            } else {
                nb.text = self.touch(i).text.split_off(pos.offset);
                self.splice(i + 1..i + 1, vec![nb]);
            }
            self.sel = Selection::caret(Pos::new(i + 1, 0));
        }
        self.end();
    }

    /// Mod+Enter: checks a to-do, otherwise opens a paragraph below.
    pub fn mod_enter(&mut self) {
        let i = self.sel.focus.block;
        self.begin(Edit::Other);
        if self.blocks[i].kind == Kind::Todo {
            self.touch(i).checked ^= true;
        } else {
            self.open_below(i);
        }
        self.end();
    }

    /// Puts the caret in a new paragraph right below block `i`, as deep.
    fn open_below(&mut self, i: usize) {
        let nb = Block { indent: self.blocks[i].indent, ..self.new_block(Kind::Paragraph) };
        self.splice(i + 1..i + 1, vec![nb]);
        self.sel = Selection::caret(Pos::new(i + 1, 0));
    }

    /// Dividers hold no text: typing on one goes to a new paragraph below.
    pub(super) fn text_target(&mut self, pos: Pos) -> Pos {
        if self.blocks[pos.block].kind != Kind::Divider {
            return pos;
        }
        let nb = self.new_block(Kind::Paragraph);
        self.splice(pos.block + 1..pos.block + 1, vec![nb]);
        Pos::new(pos.block + 1, 0)
    }
}
