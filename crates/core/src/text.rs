//! Rich text: a UTF-8 string plus run-length encoded formatting.
//! All offsets are byte offsets on char boundaries.

use std::ops::Range;
use std::rc::Rc;

use unicode_segmentation::UnicodeSegmentation;

pub mod mark {
    pub const BOLD: u8 = 1;
    pub const ITALIC: u8 = 2;
    pub const UNDERLINE: u8 = 4;
    pub const STRIKE: u8 = 8;
    pub const CODE: u8 = 16;
    pub const ALL: [u8; 5] = [BOLD, ITALIC, UNDERLINE, STRIKE, CODE];
    /// Every mark at once.
    pub const MASK: u8 = BOLD | ITALIC | UNDERLINE | STRIKE | CODE;
}

/// The colours text and its background can have, by name; `Attrs` holds an
/// index into this list, 0 meaning none. The order is part of the saved
/// format: new colours go at the end.
pub const COLORS: [&str; 10] =
    ["default", "gray", "brown", "orange", "yellow", "green", "blue", "purple", "pink", "red"];

#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Attrs {
    pub marks: u8,
    /// Colour of the letters and of the background behind them: indices
    /// into `COLORS`.
    pub color: u8,
    pub bg: u8,
    pub link: Option<Rc<str>>,
}

impl Attrs {
    pub fn is_plain(&self) -> bool {
        self.marks == 0 && self.color == 0 && self.bg == 0 && self.link.is_none()
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Run {
    pub len: usize,
    pub attrs: Attrs,
}

/// Invariants: run lengths sum to `text.len()`, no run is empty and adjacent
/// runs have different attributes.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct RichText {
    text: String,
    runs: Vec<Run>,
}

impl RichText {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn plain(s: &str) -> Self {
        let mut t = Self::new();
        t.push(s, &Attrs::default());
        t
    }

    /// Rebuilds a text from stored parts, rejecting runs that do not tile it.
    pub fn from_parts(text: String, runs: Vec<Run>) -> Option<Self> {
        let mut end = 0usize;
        for r in &runs {
            end = end.checked_add(r.len)?;
            if r.len == 0 || !text.is_char_boundary(end) {
                return None;
            }
        }
        if end != text.len() {
            return None;
        }
        let mut t = Self { text, runs };
        t.merge();
        Some(t)
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Where the character after `at` ends, if there is one: a character as
    /// readers see it, like a flag or a family emoji, which is many `char`s.
    pub fn next_offset(&self, at: usize) -> Option<usize> {
        self.text[at..].graphemes(true).next().map(|c| at + c.len())
    }

    /// Where the character before `at` starts, if there is one.
    pub fn prev_offset(&self, at: usize) -> Option<usize> {
        self.text[..at].graphemes(true).next_back().map(|c| at - c.len())
    }

    pub fn run_count(&self) -> usize {
        self.runs.len()
    }

    pub fn raw_runs(&self) -> &[Run] {
        &self.runs
    }

    pub fn runs(&self) -> impl Iterator<Item = (&str, &Attrs)> {
        self.spans().map(|(r, attrs)| (&self.text[r], attrs))
    }

    /// Every run as the range it covers.
    fn spans(&self) -> impl Iterator<Item = (Range<usize>, &Attrs)> {
        let mut start = 0;
        self.runs.iter().map(move |r| {
            let span = start..start + r.len;
            start = span.end;
            (span, &r.attrs)
        })
    }

    /// The runs that have a char in `r`.
    fn spans_in(&self, r: Range<usize>) -> impl Iterator<Item = (Range<usize>, &Attrs)> {
        self.spans().filter(move |(span, _)| span.start < r.end && span.end > r.start)
    }

    /// Attributes newly typed text takes at `at`: those of the char before
    /// it. A link is not extended past either of its ends.
    pub fn attrs_at(&self, at: usize) -> Attrs {
        let mut attrs = self.spans().find(|(span, _)| at <= span.end).map_or_else(Attrs::default, |(_, a)| a.clone());
        if at == 0 || attrs.link != self.link_at(at) {
            attrs.link = None;
        }
        attrs
    }

    /// Attributes that text put in place of `r` takes: those of the first
    /// char it replaces. A link replaced whole is gone.
    pub fn attrs_over(&self, r: Range<usize>) -> Attrs {
        if r.is_empty() {
            return self.attrs_at(r.start);
        }
        let mut attrs = self.spans_in(r.clone()).next().map_or_else(Attrs::default, |(_, a)| a.clone());
        let goes_on = self.link_at(r.end) == attrs.link || (r.start > 0 && self.link_at(r.start - 1) == attrs.link);
        if !goes_on {
            attrs.link = None;
        }
        attrs
    }

    /// Link of the char that has the byte `at`.
    pub fn link_at(&self, at: usize) -> Option<Rc<str>> {
        self.spans().find(|(span, _)| at < span.end)?.1.link.clone()
    }

    /// Extent and target of the link that covers or touches offset `at`.
    pub fn link_span(&self, at: usize) -> Option<(Range<usize>, Rc<str>)> {
        let hit = |span: &(Range<usize>, Rc<str>)| span.0.start <= at && at <= span.0.end;
        let mut link: Option<(Range<usize>, Rc<str>)> = None;
        for (span, attrs) in self.spans() {
            match (&mut link, &attrs.link) {
                (Some((range, url)), Some(next)) if url == next => range.end = span.end,
                _ => {
                    if link.as_ref().is_some_and(hit) {
                        return link;
                    }
                    link = attrs.link.clone().map(|url| (span, url));
                }
            }
        }
        link.filter(hit)
    }

    /// True when every char in `r` carries `mark`.
    pub fn has_mark(&self, r: Range<usize>, mark: u8) -> bool {
        !r.is_empty() && self.spans_in(r).all(|(_, a)| a.marks & mark != 0)
    }

    /// The value `get` gives every char in `r`, if they all agree.
    pub fn shared<T: PartialEq>(&self, r: Range<usize>, get: impl Fn(&Attrs) -> T) -> Option<T> {
        let mut values = self.spans_in(r).map(|(_, a)| get(a));
        let first = values.next()?;
        values.all(|v| v == first).then_some(first)
    }

    pub fn push(&mut self, s: &str, attrs: &Attrs) {
        if s.is_empty() {
            return;
        }
        self.text.push_str(s);
        match self.runs.last_mut() {
            Some(last) if last.attrs == *attrs => last.len += s.len(),
            _ => self.runs.push(Run { len: s.len(), attrs: attrs.clone() }),
        }
    }

    pub fn insert(&mut self, at: usize, s: &str, attrs: &Attrs) {
        if s.is_empty() {
            return;
        }
        let i = self.cut(at);
        self.text.insert_str(at, s);
        self.runs.insert(i, Run { len: s.len(), attrs: attrs.clone() });
        self.merge();
    }

    pub fn insert_rich(&mut self, at: usize, other: &RichText) {
        let i = self.cut(at);
        self.text.insert_str(at, &other.text);
        self.runs.splice(i..i, other.runs.iter().cloned());
        self.merge();
    }

    pub fn append(&mut self, other: RichText) {
        self.text.push_str(&other.text);
        self.runs.extend(other.runs);
        self.merge();
    }

    pub fn delete(&mut self, r: Range<usize>) {
        if r.is_empty() {
            return;
        }
        let a = self.cut(r.start);
        let b = self.cut(r.end);
        self.runs.drain(a..b);
        self.text.replace_range(r, "");
        self.merge();
    }

    pub fn slice(&self, r: Range<usize>) -> RichText {
        let runs = self
            .spans_in(r.clone())
            .map(|(span, attrs)| Run { len: span.end.min(r.end) - span.start.max(r.start), attrs: attrs.clone() });
        RichText { runs: runs.collect(), text: self.text[r].to_owned() }
    }

    /// Keeps `..at` and returns `at..`.
    pub fn split_off(&mut self, at: usize) -> RichText {
        let i = self.cut(at);
        RichText { runs: self.runs.split_off(i), text: self.text.split_off(at) }
    }

    pub fn set_mark(&mut self, r: Range<usize>, mark: u8, on: bool) {
        self.restyle(r, |a| {
            if on {
                a.marks |= mark;
            } else {
                a.marks &= !mark;
            }
        });
    }

    pub fn set_link(&mut self, r: Range<usize>, link: Option<Rc<str>>) {
        self.restyle(r, |a| a.link = link.clone());
    }

    /// Changes the attributes of the text in `r` with `f`.
    pub fn restyle(&mut self, r: Range<usize>, mut f: impl FnMut(&mut Attrs)) {
        if r.is_empty() {
            return;
        }
        let a = self.cut(r.start);
        let b = self.cut(r.end);
        for run in &mut self.runs[a..b] {
            f(&mut run.attrs);
        }
        self.merge();
    }

    /// Ensures a run boundary at `at` and returns the index of the run that
    /// starts there.
    fn cut(&mut self, at: usize) -> usize {
        let mut start = 0;
        for i in 0..self.runs.len() {
            if start == at {
                return i;
            }
            let len = self.runs[i].len;
            if at < start + len {
                let attrs = self.runs[i].attrs.clone();
                self.runs[i].len = at - start;
                self.runs.insert(i + 1, Run { len: start + len - at, attrs });
                return i + 1;
            }
            start += len;
        }
        self.runs.len()
    }

    fn merge(&mut self) {
        self.runs.retain(|r| r.len > 0);
        self.runs.dedup_by(|cur, prev| {
            if cur.attrs == prev.attrs {
                prev.len += cur.len;
                true
            } else {
                false
            }
        });
    }
}
