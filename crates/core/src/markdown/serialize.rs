//! Blocks to Markdown.

use std::borrow::Cow;
use std::rc::Rc;

use super::inline::parse_inline;
use super::parse::prefix;
use crate::doc::{Block, Kind, Numbering, PageId};
use crate::highlight;
use crate::text::{COLORS, RichText, mark};

pub fn serialize(blocks: &[Block]) -> String {
    let mut out = String::new();
    let mut numbering = Numbering::default();
    // The indent of each list item the block is nested in, and how far to
    // the right that puts it: under the text of the item.
    let mut parents: Vec<(u8, usize)> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            out.push('\n');
            if !(b.kind.is_list() && blocks[i - 1].kind.is_list()) {
                out.push('\n');
            }
        }
        while parents.last().is_some_and(|(indent, _)| *indent >= b.indent) {
            parents.pop();
        }
        let column = parents.last().map_or(0, |(_, column)| *column);
        let marker = marker(b, numbering.number(b));
        if b.kind.is_list() {
            // A to-do's box is part of its text, not of the marker.
            let width = if b.kind == Kind::Todo { 2 } else { marker.len() };
            parents.push((b.indent, column + width));
        }
        let text = format!("{marker}{}", content(b));
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                out.push('\n');
            }
            if !line.is_empty() {
                out.extend(std::iter::repeat_n(' ', column));
                out.push_str(line);
            }
        }
    }
    out
}

/// What a line of a block's type starts with.
fn marker(b: &Block, number: u32) -> Cow<'static, str> {
    let marker = match b.kind {
        Kind::Numbered => return format!("{number}. ").into(),
        Kind::H1 => "# ",
        Kind::H2 => "## ",
        Kind::H3 => "### ",
        Kind::Bullet => "- ",
        Kind::Todo if b.checked => "- [x] ",
        Kind::Todo => "- [ ] ",
        Kind::Quote => "> ",
        Kind::Paragraph | Kind::Code | Kind::Math | Kind::Divider | Kind::Page(_) => "",
    };
    marker.into()
}

/// A block's text, without its marker.
fn content(b: &Block) -> String {
    let text = b.text.as_str();
    match b.kind {
        Kind::Divider => "---".to_owned(),
        Kind::Page(id) => page_link(id, ""),
        Kind::Code => fenced(highlight::tag(b.lang), text),
        // No way to write `$$` inside `$$`.
        Kind::Math if text.contains("$$") => fenced("math", text),
        Kind::Math => format!("$$\n{text}\n$$"),
        Kind::Paragraph => {
            // Text that merely looks like a block marker stays text.
            let mut out = inline_to_string(&b.text);
            let start = out.len() - out.trim_start().len();
            match prefix(&out[start..]) {
                Some((Kind::Numbered, ..)) => {
                    let digits = out[start..].bytes().take_while(u8::is_ascii_digit).count();
                    out.insert(start + digits, '\\');
                }
                Some(_) => out.insert(start, '\\'),
                None if out[start..].starts_with("$$") => out.insert(start, '\\'),
                None => {}
            }
            out
        }
        _ => inline_to_string(&b.text),
    }
}

/// A page block. What the page is called is not known to the block.
pub fn page_link(id: PageId, title: &str) -> String {
    format!("[{}](notely:{id})", inline_to_string(&RichText::plain(title)))
}

/// A code block. Its fence is longer than any run of backticks in the text.
fn fenced(tag: &str, text: &str) -> String {
    let fence = "`".repeat(longest_ticks(text).max(2) + 1);
    format!("{fence}{tag}\n{text}\n{fence}")
}

fn longest_ticks(s: &str) -> usize {
    s.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

/// The formatted text of one block. Some formatting cannot be written with
/// asterisks, like half a word up to a bracket: then it is written as HTML,
/// which Markdown allows.
pub fn inline_to_string(text: &RichText) -> String {
    let text = &tidy(text);
    let out = write_inline(text, &MARKDOWN);
    if parse_inline(&out.replace("\\\n", "\n")) == *text {
        return out;
    }
    write_inline(text, &HTML)
}

type Marks = [(u8, &'static str, &'static str); 4];
const MARKDOWN: Marks =
    [(mark::BOLD, "**", "**"), (mark::ITALIC, "*", "*"), (mark::STRIKE, "~~", "~~"), (mark::UNDERLINE, "<u>", "</u>")];
const HTML: Marks = [
    (mark::BOLD, "<b>", "</b>"),
    (mark::ITALIC, "<i>", "</i>"),
    (mark::STRIKE, "<s>", "</s>"),
    (mark::UNDERLINE, "<u>", "</u>"),
];

/// Takes away the formatting that Markdown has no place for and nobody sees:
/// of the spaces at the ends of bold, italic and struck text, and of line
/// breaks in code.
fn tidy(text: &RichText) -> RichText {
    let mut out = text.clone();
    for (at, _) in text.as_str().match_indices('\n') {
        out.set_mark(at..at + 1, mark::CODE, false);
    }
    for m in [mark::BOLD, mark::ITALIC, mark::STRIKE] {
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut at = 0;
        for (s, attrs) in text.runs() {
            if attrs.marks & m != 0 {
                match spans.last_mut() {
                    Some((_, end)) if *end == at => *end += s.len(),
                    _ => spans.push((at, at + s.len())),
                }
            }
            at += s.len();
        }
        for (start, end) in spans {
            let s = &text.as_str()[start..end];
            let kept = s.trim_start();
            out.set_mark(start..end - kept.len(), m, false);
            out.set_mark(start + s.trim_end().len()..end, m, false);
        }
    }
    out
}

fn write_inline(text: &RichText, marks: &Marks) -> String {
    let mut out = String::new();
    // Indices into `marks` of the currently open marks, outermost first.
    let mut open: Vec<usize> = Vec::new();
    let mut link: Option<Rc<str>> = None;
    // Text colour and background of the open span, inside the link.
    let mut colors = (0, 0);
    let close_to = |open: &mut Vec<usize>, depth: usize, out: &mut String| {
        for k in open.drain(depth..).rev() {
            out.push_str(marks[k].2);
        }
    };
    for (s, attrs) in text.runs() {
        if attrs.link != link || (attrs.color, attrs.bg) != colors {
            close_to(&mut open, 0, &mut out);
            if colors != (0, 0) {
                out.push_str("</span>");
            }
            if attrs.link != link {
                if let Some(url) = link.take() {
                    write_target(&url, &mut out);
                }
                if attrs.link.is_some() {
                    out.push('[');
                    link = attrs.link.clone();
                }
            }
            colors = (attrs.color, attrs.bg);
            if colors != (0, 0) {
                out.push_str(&color_span(colors));
            }
        }
        if let Some(depth) = open.iter().position(|&k| attrs.marks & marks[k].0 == 0) {
            close_to(&mut open, depth, &mut out);
        }
        for (k, m) in marks.iter().enumerate() {
            if attrs.marks & m.0 != 0 && !open.contains(&k) {
                out.push_str(m.1);
                open.push(k);
            }
        }
        if attrs.marks & mark::CODE != 0 {
            write_code(s, &mut out);
        } else {
            write_text(s, &mut out);
        }
    }
    close_to(&mut open, 0, &mut out);
    if colors != (0, 0) {
        out.push_str("</span>");
    }
    if let Some(url) = link {
        write_target(&url, &mut out);
    }
    out
}

fn write_text(s: &str, out: &mut String) {
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let special = match c {
            '\\' | '*' | '_' | '`' | '[' | ']' | '~' | '\n' => true,
            // The start of a tag.
            '<' => chars.peek().is_some_and(|c| c.is_ascii_alphabetic() || *c == '/'),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
}

fn write_code(s: &str, out: &mut String) {
    let ticks = "`".repeat(longest_ticks(s) + 1);
    // Reading takes away one space at both ends, if both have one.
    let apart =
        s.starts_with('`') || s.ends_with('`') || (s.starts_with(' ') && s.ends_with(' ') && !s.trim().is_empty());
    let space = if apart { " " } else { "" };
    out.extend([&ticks, space, s, space, &ticks]);
}

/// The end of a link: `](address)`.
fn write_target(url: &str, out: &mut String) {
    let mut depth = 0i32;
    let paired = url.chars().all(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth >= 0
    }) && depth == 0;
    let plain = paired && !url.starts_with('<') && !url.contains(|c: char| c == '\\' || c.is_whitespace());
    if plain {
        out.extend(["](", url, ")"]);
        return;
    }
    out.push_str("](<");
    for c in url.chars() {
        match c {
            '\n' => out.push(' '),
            '<' | '>' | '\\' => out.extend(['\\', c]),
            _ => out.push(c),
        }
    }
    out.push_str(">)");
}

/// Opening tag of a span of coloured text, naming its colours as CSS does.
fn color_span((color, bg): (u8, u8)) -> String {
    let mut style = Vec::new();
    if color != 0 {
        style.push(format!("color:{}", COLORS[usize::from(color)]));
    }
    if bg != 0 {
        style.push(format!("background:{}", COLORS[usize::from(bg)]));
    }
    format!("<span style=\"{}\">", style.join(";"))
}
