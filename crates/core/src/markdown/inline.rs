//! Markdown to the formatted text of one block.
//!
//! The text is cut into pieces in one pass. What a piece is inside of is
//! known only later, when its closing marker comes, so the pass keeps the
//! openers it has met (`[`, tags) and the runs of `*`, `_` and `~`, and
//! formats the pieces in between once a pair is complete. The runs are paired
//! by CommonMark's rules, which is what makes `***a** b*` and `snake_case`
//! come out right. A marker that never finds its pair stays in the text.

use std::collections::HashMap;
use std::rc::Rc;
use std::str::Chars;

use crate::text::{Attrs, COLORS, RichText, mark};

pub fn parse_inline(src: &str) -> RichText {
    let mut parser = Parser {
        src,
        at: 0,
        lit: 0,
        last_ticks: last_ticks(src.as_bytes()),
        pieces: Vec::new(),
        runs: Vec::new(),
        openers: Vec::new(),
    };
    parser.scan();
    parser.pair_runs(0);
    let mut out = RichText::new();
    for piece in &parser.pieces {
        out.push(piece.text, &piece.attrs);
    }
    out
}

/// Tags read as formatting. The others stay text.
const TAGS: [(&str, u8); 7] = [
    ("u", mark::UNDERLINE),
    ("b", mark::BOLD),
    ("strong", mark::BOLD),
    ("i", mark::ITALIC),
    ("em", mark::ITALIC),
    ("s", mark::STRIKE),
    ("del", mark::STRIKE),
];

struct Piece<'a> {
    text: &'a str,
    attrs: Attrs,
}

/// A run of `*`, `_` or `~` that may open or close a span.
struct Run {
    /// The piece holding the characters of the run not used yet.
    piece: usize,
    c: u8,
    len: usize,
    left: usize,
    open: bool,
    close: bool,
}

impl Run {
    /// How many characters of the run the shortest span takes.
    fn least(&self) -> usize {
        if self.c == b'~' { 2 } else { 1 }
    }

    /// Whether a span can go from this run to `close`.
    fn pairs(&self, close: &Run) -> bool {
        // CommonMark's rule for telling `*a**b*` from `**a*b**`.
        let odd = (self.close || close.open)
            && (self.len + close.len).is_multiple_of(3)
            && !(self.len.is_multiple_of(3) && close.len.is_multiple_of(3));
        self.c == close.c && self.left >= self.least() && !odd
    }

    /// A number below `SORTS`, the same for runs that `pairs` treats alike
    /// when they close.
    fn sort(&self) -> usize {
        let c = match self.c {
            b'*' => 0,
            b'_' => 1,
            _ => 2,
        };
        (c * 2 + usize::from(self.open)) * 3 + self.len % 3
    }
}

const SORTS: usize = 18;

/// A `[` or a tag that may turn out to open a span.
struct Opener<'a> {
    /// The piece holding it as text.
    piece: usize,
    /// How many runs came before it.
    runs: usize,
    kind: OpenerKind<'a>,
}

enum OpenerKind<'a> {
    Bracket,
    /// A tag, and what it adds; `None` for one that stays text.
    Tag {
        name: &'a str,
        adds: Option<Attrs>,
    },
}

struct Parser<'a> {
    src: &'a str,
    /// Where the scan is, and the start of the text before it that is not
    /// cut into a piece yet.
    at: usize,
    lit: usize,
    /// Where the last run of backticks of every length starts.
    last_ticks: HashMap<usize, usize>,
    pieces: Vec<Piece<'a>>,
    runs: Vec<Run>,
    openers: Vec<Opener<'a>>,
}

impl<'a> Parser<'a> {
    fn scan(&mut self) {
        // Markers are ASCII, which is never part of another character.
        while let Some(&c) = self.src.as_bytes().get(self.at) {
            // Each of these gives the end of what it has read, or `None` if
            // the character is only text.
            let end = match c {
                b'\\' => self.escape(),
                b'`' => Some(self.code()),
                b'*' | b'_' | b'~' => Some(self.run(c)),
                b'[' => Some(self.open(self.at + 1, OpenerKind::Bracket)),
                b']' => self.close_bracket(),
                b'<' => self.tag(),
                _ => None,
            };
            match end {
                Some(end) => (self.at, self.lit) = (end, end),
                None => self.at += 1,
            }
        }
        self.cut();
    }

    /// Makes a piece of the plain text up to here.
    fn cut(&mut self) {
        self.push(&self.src[self.lit..self.at], 0);
        self.lit = self.at;
    }

    fn push(&mut self, text: &'a str, marks: u8) {
        self.pieces.push(Piece { text, attrs: Attrs { marks, ..Attrs::default() } });
    }

    /// A backslash makes the punctuation after it text.
    fn escape(&mut self) -> Option<usize> {
        let end = self.at + 2;
        let escaped = self.src.get(self.at + 1..end).filter(|c| c.as_bytes()[0].is_ascii_punctuation())?;
        self.cut();
        self.push(escaped, 0);
        Some(end)
    }

    /// Code goes from a run of backticks to the next one as long. Backticks
    /// without such a run are text.
    fn code(&mut self) -> usize {
        self.cut();
        let (src, n) = (self.src, run_len(self.src.as_bytes(), self.at));
        let start = self.at + n;
        match self.last_ticks.get(&n).and_then(|&last| code_end(src.as_bytes(), start, n, last)) {
            Some(end) => {
                self.push(code_text(&src[start..end]), mark::CODE);
                end + n
            }
            None => {
                self.push(&src[self.at..start], 0);
                start
            }
        }
    }

    /// Notes a run of `c`, and whether it can open or close a span.
    fn run(&mut self, c: u8) -> usize {
        self.cut();
        let (src, len) = (self.src, run_len(self.src.as_bytes(), self.at));
        let end = self.at + len;
        let before = src[..self.at].chars().next_back().unwrap_or(' ');
        let after = src[end..].chars().next().unwrap_or(' ');
        let punctuation = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
        let mut open = !after.is_whitespace() && (!punctuation(after) || !before.is_alphanumeric());
        let mut close = !before.is_whitespace() && (!punctuation(before) || !after.is_alphanumeric());
        if c == b'_' {
            // Not inside a word.
            (open, close) = (open && (!close || punctuation(before)), close && (!open || punctuation(after)));
        } else if len >= 2 {
            // CommonMark leaves the marks of `**Note:**text` in the text.
            (open, close) = (!after.is_whitespace(), !before.is_whitespace());
        }
        self.runs.push(Run { piece: self.pieces.len(), c, len, left: len, open, close });
        self.push(&src[self.at..end], 0);
        end
    }

    /// Notes the opener that ends at `end`.
    fn open(&mut self, end: usize, kind: OpenerKind<'a>) -> usize {
        self.cut();
        self.openers.push(Opener { piece: self.pieces.len(), runs: self.runs.len(), kind });
        self.push(&self.src[self.at..end], 0);
        end
    }

    /// Pairs the runs from the one numbered `from` on, and forgets them.
    fn pair_runs(&mut self, from: usize) {
        let mut stack: Vec<Run> = Vec::new();
        // For every sort of closing run, how much of the stack is known to
        // have no opener for it. Without this, text full of openers that are
        // never closed would be searched over and over.
        let mut searched = [0; SORTS];
        for mut run in self.runs.split_off(from) {
            while run.close && run.left >= run.least() {
                let unsearched = &mut searched[run.sort()];
                let Some(at) = (*unsearched..stack.len()).rev().find(|&i| stack[i].pairs(&run)) else {
                    *unsearched = stack.len();
                    break;
                };
                let opener = &mut stack[at];
                let n = opener.left.min(run.left).min(2);
                let mark = match (run.c, n) {
                    (b'~', _) => mark::STRIKE,
                    (_, 2) => mark::BOLD,
                    _ => mark::ITALIC,
                };
                for piece in &mut self.pieces[opener.piece + 1..run.piece] {
                    piece.attrs.marks |= mark;
                }
                for used in [&mut *opener, &mut run] {
                    used.left -= n;
                    let piece = &mut self.pieces[used.piece];
                    piece.text = &piece.text[n..];
                }
                let keep = if opener.left > 0 { at + 1 } else { at };
                stack.truncate(keep);
                searched = searched.map(|n| n.min(keep));
            }
            if run.open && run.left > 0 {
                stack.push(run);
            }
        }
    }

    /// Completes the link whose label a `]` ends, if an address follows.
    fn close_bracket(&mut self) -> Option<usize> {
        let nth = self.openers.iter().rposition(|o| matches!(o.kind, OpenerKind::Bracket))?;
        self.cut();
        let Opener { piece, runs, .. } = self.openers[nth];
        let labelled = self.pieces[piece + 1..].iter().any(|p| !p.text.is_empty());
        let Some((len, url)) = link_target(&self.src[self.at + 1..]).filter(|_| labelled) else {
            self.openers.remove(nth);
            return None;
        };
        self.pair_runs(runs);
        self.pieces[piece].text = "";
        let link: Rc<str> = url.into();
        for piece in &mut self.pieces[piece..] {
            piece.attrs.link = Some(link.clone());
        }
        self.openers.truncate(nth);
        // A link holds no other link.
        self.openers.retain(|o| !matches!(o.kind, OpenerKind::Bracket));
        Some(self.at + 1 + len)
    }

    fn tag(&mut self) -> Option<usize> {
        let rest = &self.src[self.at + 1..];
        match rest.strip_prefix('/') {
            Some(rest) => self.close_tag(split_name(rest)),
            None => self.open_tag(split_name(rest)),
        }
    }

    fn open_tag(&mut self, (name, rest): (&'a str, &str)) -> Option<usize> {
        // An unfinished tag ends where the next one starts.
        let len = rest.find(['<', '>']).filter(|&n| rest[n..].starts_with('>'))?;
        let adds = match TAGS.iter().find(|(tag, _)| *tag == name) {
            Some(&(_, marks)) if len == 0 => Some(Attrs { marks, ..Attrs::default() }),
            // Noted even if it adds nothing: its closing tag is not another's.
            _ if name == "span" => colors(&rest[..len]),
            _ => return None,
        };
        let end = self.at + "<".len() + name.len() + len + ">".len();
        Some(self.open(end, OpenerKind::Tag { name, adds }))
    }

    /// A closing tag that closes nothing is text.
    fn close_tag(&mut self, (name, rest): (&str, &str)) -> Option<usize> {
        let nth = self.openers.iter().rposition(|o| matches!(o.kind, OpenerKind::Tag { name: n, .. } if n == name))?;
        if !rest.starts_with('>') {
            return None;
        }
        self.cut();
        let end = self.at + "</".len() + name.len() + ">".len();
        let opener = self.openers.drain(nth..).next()?;
        let OpenerKind::Tag { adds: Some(adds), .. } = opener.kind else {
            self.push(&self.src[self.at..end], 0);
            return Some(end);
        };
        self.pair_runs(opener.runs);
        self.pieces[opener.piece].text = "";
        for Piece { attrs, .. } in &mut self.pieces[opener.piece + 1..] {
            attrs.marks |= adds.marks;
            // A colour set further in has already been given.
            if attrs.color == 0 {
                attrs.color = adds.color;
            }
            if attrs.bg == 0 {
                attrs.bg = adds.bg;
            }
        }
        Some(end)
    }
}

/// Splits the name of a tag off what follows it.
fn split_name(s: &str) -> (&str, &str) {
    s.split_at(s.bytes().take_while(u8::is_ascii_alphanumeric).count())
}

/// What the ` style="color:red;background:blue"` of a span sets. Only the
/// colours of `COLORS`, by name, are read.
fn colors(attributes: &str) -> Option<Attrs> {
    let style = attributes.strip_prefix(" style=\"")?.strip_suffix('"')?;
    let mut out = Attrs::default();
    for declaration in style.split(';').filter(|d| !d.trim().is_empty()) {
        let (property, value) = declaration.split_once(':')?;
        let color = COLORS.iter().skip(1).position(|c| c.eq_ignore_ascii_case(value.trim()))? as u8 + 1;
        match property.trim() {
            "color" => out.color = color,
            "background" | "background-color" => out.bg = color,
            _ => return None,
        }
    }
    Some(out)
}

/// Reads the `(address)` or `(address "title")` after a link's label: its
/// length and the address. The title is left out.
pub(crate) fn link_target(s: &str) -> Option<(usize, String)> {
    let inner = s.strip_prefix('(')?.trim_start();
    let (url, rest) = match inner.strip_prefix('<') {
        Some(inner) => pointed_address(inner)?,
        None => plain_address(inner)?,
    };
    let title = rest.trim_start();
    let rest = match title.chars().next() {
        Some(quote @ ('"' | '\'')) if title.len() < rest.len() => title[1..].split_once(quote)?.1.trim_start(),
        _ => title,
    };
    let rest = rest.strip_prefix(')').filter(|_| !url.is_empty())?;
    Some((s.len() - rest.len(), url))
}

/// Reads an address up to the `>` that ends it, which may have spaces. This
/// and the next give it and what follows.
fn pointed_address(s: &str) -> Option<(String, &str)> {
    let mut url = String::new();
    let mut chars = s.chars();
    loop {
        match chars.next()? {
            '>' => return Some((url, chars.as_str())),
            '<' | '\n' => return None,
            '\\' => url.push(unescaped(&mut chars)),
            c => url.push(c),
        }
    }
}

/// Reads an address up to a space or a bracket that is not one of a pair.
fn plain_address(s: &str) -> Option<(String, &str)> {
    // Deeper than any real address, so that text full of brackets that are
    // never closed is not read to its end again and again.
    const DEEPEST: usize = 32;
    let mut url = String::new();
    let mut depth = 0;
    let mut chars = s.chars();
    loop {
        let rest = chars.as_str();
        let c = chars.next()?;
        match c {
            '(' if depth == DEEPEST => return None,
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            c if c == ')' || c.is_whitespace() => return (depth == 0).then_some((url, rest)),
            _ => {}
        }
        url.push(if c == '\\' { unescaped(&mut chars) } else { c });
    }
}

/// The character that a backslash just read stands for: the punctuation after
/// it, or itself.
fn unescaped(chars: &mut Chars) -> char {
    let mut after = chars.clone();
    match after.next() {
        Some(c) if c.is_ascii_punctuation() => {
            *chars = after;
            c
        }
        _ => '\\',
    }
}

/// How many times in a row the character at `at` is there.
fn run_len(b: &[u8], at: usize) -> usize {
    b[at..].iter().take_while(|&&c| c == b[at]).count()
}

/// The runs of backticks from `at` on: where each starts, and its length.
fn ticks(b: &[u8], mut at: usize) -> impl Iterator<Item = (usize, usize)> {
    std::iter::from_fn(move || {
        at += b[at..].iter().position(|&c| c == b'`')?;
        let run = (at, run_len(b, at));
        at += run.1;
        Some(run)
    })
}

fn last_ticks(b: &[u8]) -> HashMap<usize, usize> {
    ticks(b, 0).map(|(at, len)| (len, at)).collect()
}

/// Start of the run of exactly `n` backticks that ends code starting at
/// `start`. The last run that long is at `last`.
fn code_end(b: &[u8], start: usize, n: usize, last: usize) -> Option<usize> {
    let mut ends = ticks(b, start).take_while(|&(at, _)| at <= last);
    ends.find(|&(_, len)| len == n).map(|(at, _)| at)
}

/// The text of code: without the space that keeps backticks in it apart from
/// the ones around it.
fn code_text(s: &str) -> &str {
    let inner = s.strip_prefix(' ').and_then(|s| s.strip_suffix(' '));
    inner.filter(|inner| !inner.trim().is_empty()).unwrap_or(s)
}
