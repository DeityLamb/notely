//! Typing and the clipboard: what the text fields hear.

use std::ops::Range;

use notely_core::{Editor, Kind, Pos, Selection, markdown};
use rune::{ClipboardContent, LiveRegion, Tx};

use super::Doc;

impl Doc {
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
    pub(super) fn delete_selected(&mut self, tx: &mut Tx) {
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
    pub(super) fn markdown(&self) -> String {
        self.pages.with_titles(match self.picked {
            Some((a, b)) => markdown::serialize(&self.ed.blocks()[a.min(b)..=a.max(b)]),
            None => self.ed.selection_markdown(),
        })
    }

    pub fn copy(&self) -> Option<ClipboardContent> {
        let some = self.picked.is_some() || !self.ed.selection().is_collapsed();
        some.then(|| ClipboardContent::new(self.markdown()))
    }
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
}
