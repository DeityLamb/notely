//! Whole blocks: indenting, moving, adding and removing them.

use std::ops::Range;

use super::Editor;
use super::history::Edit;
use crate::doc::{Kind, MAX_INDENT, PageId, Pos, Selection};
use crate::text::Attrs;

impl Editor {
    /// Tab / Shift+Tab: nests the selected blocks one level deeper or less
    /// deep, along with what is nested in them. In a code block, indents text.
    pub fn tab(&mut self, back: bool) {
        let (a, b) = (self.sel.start().block, self.sel.end().block);
        if a == b && self.blocks[a].kind == Kind::Code {
            return self.indent_code(a, back);
        }
        self.begin(Edit::Other);
        if back {
            self.outdent(a..b + 1);
        } else {
            let range = self.with_nested(a..b + 1);
            let deepest = self.blocks[range.clone()].iter().map(|b| b.indent).max();
            // Past the limit, blocks of different levels would end up on one.
            if self.blocks[a].indent < self.indent_limit(a) && deepest < Some(MAX_INDENT) {
                for i in range {
                    self.touch(i).indent += 1;
                }
            }
        }
        self.end();
    }

    /// Takes a run of blocks one level out, except those already at the
    /// edge, along with what is nested in the ones that move.
    pub(super) fn outdent(&mut self, range: Range<usize>) {
        let Some(depth) = self.blocks[range.clone()].iter().map(|b| b.indent).filter(|&d| d > 0).min() else {
            return;
        };
        for i in range.start..self.nested_end(range.end, depth) {
            if self.blocks[i].indent > 0 {
                self.touch(i).indent -= 1;
            }
        }
    }

    /// Tab in a code block: two spaces at the caret, or before every selected
    /// line. Shift+Tab takes them away again.
    fn indent_code(&mut self, i: usize, back: bool) {
        const STEP: &str = "  ";
        if self.sel.is_collapsed() && !back {
            return self.insert_text(STEP);
        }
        let (from, to) = (self.sel.start().offset, self.sel.end().offset);
        let text = self.blocks[i].text.as_str();
        let first = text[..from].rfind('\n').map_or(0, |n| n + 1);
        // A line the selection only reaches the start of is not in it.
        let more = text[first..to].match_indices('\n').map(|(n, _)| first + n + 1).filter(|&n| n < to);
        let lines: Vec<usize> = std::iter::once(first).chain(more).collect();
        self.begin(Edit::Other);
        // From the last line up, so that the places of the others stay right.
        for &line in lines.iter().rev() {
            let text = self.blocks[i].text.as_str();
            let spaces = text[line..].bytes().take(STEP.len()).take_while(|&b| b == b' ').count();
            // Where that puts an end of the selection that is at `at`.
            let moved = |at: usize| {
                if at <= line {
                    at
                } else if back {
                    at.saturating_sub(spaces).max(line)
                } else {
                    at + STEP.len()
                }
            };
            let Selection { anchor, focus } = self.sel;
            self.sel = Selection { anchor: Pos::new(i, moved(anchor.offset)), focus: Pos::new(i, moved(focus.offset)) };
            if !back {
                self.touch(i).text.insert(line, STEP, &Attrs::default());
            } else if spaces > 0 {
                self.touch(i).text.delete(line..line + spaces);
            }
        }
        self.end();
    }

    /// Moves the selected blocks, and what is nested in them, past the block
    /// above or below them and what is nested in that.
    pub fn move_blocks(&mut self, up: bool) {
        let range = self.with_nested(self.sel.start().block..self.sel.end().block + 1);
        let depth = self.depth(range.clone());
        let to = if up {
            let Some(mut to) = range.start.checked_sub(1) else { return };
            while to > 0 && self.blocks[to].indent > depth {
                to -= 1;
            }
            to
        } else {
            match self.blocks.get(range.end) {
                None => return,
                Some(next) if next.indent < depth => range.end + 1,
                Some(_) => self.subtree(range.end).end,
            }
        };
        self.move_range(range, to);
    }

    /// A block together with the more deeply indented blocks that follow it.
    pub fn subtree(&self, i: usize) -> Range<usize> {
        self.with_nested(i..i + 1)
    }

    /// A run of blocks together with the blocks after it that are nested in
    /// any of them.
    pub fn with_nested(&self, range: Range<usize>) -> Range<usize> {
        range.start..self.nested_end(range.end, self.depth(range))
    }

    /// The indent of the least nested block of a run.
    fn depth(&self, range: Range<usize>) -> u8 {
        self.blocks[range].iter().map(|b| b.indent).min().unwrap_or(0)
    }

    /// Where the blocks from `i` on that are nested deeper than `depth` end.
    fn nested_end(&self, i: usize, depth: u8) -> usize {
        i + self.blocks[i..].iter().take_while(|b| b.indent > depth).count()
    }

    /// Moves a run of blocks to start where block `to` is now; `to` may be
    /// the block count, for the end of the document.
    pub fn move_range(&mut self, range: Range<usize>, to: usize) {
        let n = self.blocks.len();
        if range.is_empty() || range.end > n || to > n || (range.start..=range.end).contains(&to) {
            return;
        }
        self.begin(Edit::Other);
        let mut moved = self.blocks[range.clone()].to_vec();
        self.splice(range.clone(), Vec::new());
        let count = moved.len();
        let dest = if to > range.start { to - count } else { to };
        let limit = self.indent_limit(dest);
        let excess = moved[0].indent.saturating_sub(limit);
        if excess > 0 {
            for b in &mut moved {
                self.clock += 1;
                b.rev = self.clock;
                b.indent = b.indent.saturating_sub(excess);
            }
        }
        self.splice(dest..dest, moved);
        let follow = |p: Pos| {
            let block = if range.contains(&p.block) {
                p.block - range.start + dest
            } else {
                let i = if p.block >= range.end { p.block - count } else { p.block };
                if i >= dest { i + count } else { i }
            };
            Pos::new(block, p.offset)
        };
        self.sel = Selection { anchor: follow(self.sel.anchor), focus: follow(self.sel.focus) };
        self.end();
    }

    /// Removes a run of blocks, leaving the caret where they were.
    pub fn delete_blocks(&mut self, range: Range<usize>) {
        let range = range.start..range.end.min(self.blocks.len());
        if range.is_empty() {
            return;
        }
        self.begin(Edit::Other);
        self.splice(range.clone(), Vec::new());
        self.sel = Selection::caret(Pos::new(range.start, 0));
        self.end();
    }

    /// Puts the block of a page in front of block `at`, or at the end. The
    /// selection stays with what is selected.
    pub fn insert_page(&mut self, at: usize, indent: u8, page: PageId) {
        let at = at.min(self.blocks.len());
        self.begin(Edit::Other);
        let mut block = self.new_block(Kind::Page(page));
        block.indent = indent.min(self.indent_limit(at));
        self.splice(at..at, vec![block]);
        self.keep_selection(|i| if i >= at { i + 1 } else { i });
        self.end();
    }

    /// Takes out a block, but not what is nested in it. The selection stays
    /// with what is selected.
    pub fn remove_block(&mut self, at: usize) {
        if at >= self.blocks.len() {
            return;
        }
        self.begin(Edit::Other);
        let depth = self.blocks[at].indent;
        let nested = at + 1..self.nested_end(at + 1, depth);
        for i in nested {
            self.touch(i).indent -= 1;
        }
        self.splice(at..at + 1, Vec::new());
        self.keep_selection(|i| if i > at { i - 1 } else { i });
        self.end();
    }

    /// After blocks came or went: `to` says where each is now.
    fn keep_selection(&mut self, to: impl Fn(usize) -> usize) {
        let last = self.blocks.len().saturating_sub(1);
        let follow = |p: Pos| Pos::new(to(p.block).min(last), p.offset);
        self.sel = Selection { anchor: follow(self.sel.anchor), focus: follow(self.sel.focus) };
    }

    /// Puts the caret in a new empty paragraph below a block and the blocks
    /// nested under it. An empty paragraph is used as it is.
    pub fn add_below(&mut self, i: usize) {
        let i = i.min(self.blocks.len() - 1);
        let b = &self.blocks[i];
        if b.kind == Kind::Paragraph && b.text.is_empty() {
            self.set_selection(Selection::caret(Pos::new(i, 0)));
            return;
        }
        let at = self.subtree(i).end;
        self.begin(Edit::Other);
        let mut nb = self.new_block(Kind::Paragraph);
        nb.indent = self.blocks[i].indent;
        self.splice(at..at, vec![nb]);
        self.sel = Selection::caret(Pos::new(at, 0));
        self.end();
    }

    /// Puts the caret in an empty paragraph at the end of the document,
    /// adding one if needed.
    pub fn focus_end(&mut self) {
        let n = self.blocks.len();
        let last = &self.blocks[n - 1];
        if last.kind == Kind::Paragraph && last.text.is_empty() {
            self.set_selection(Selection::caret(Pos::new(n - 1, 0)));
            return;
        }
        self.begin(Edit::Other);
        let nb = self.new_block(Kind::Paragraph);
        self.splice(n..n, vec![nb]);
        self.sel = Selection::caret(Pos::new(n, 0));
        self.end();
    }

    /// The deepest indent a block at `i` can have: a block can sit at most
    /// one level below the one above it.
    fn indent_limit(&self, i: usize) -> u8 {
        match i {
            0 => 0,
            _ => (self.blocks[i - 1].indent + 1).min(MAX_INDENT),
        }
    }
}
