//! Markdown to blocks.

use super::inline::parse_inline;
use crate::doc::{Block, Kind, MAX_INDENT};
use crate::highlight;
use crate::text::RichText;

pub fn parse(src: &str) -> Vec<Block> {
    let lines: Vec<&str> = src.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let mut out = Vec::new();
    // Columns of the list items that the next block may be nested in.
    let mut parents: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let body = line.trim_start();
        i += 1;
        if body.is_empty() {
            continue;
        }
        let column = line[..line.len() - body.len()].chars().map(width).sum();
        while parents.last().is_some_and(|&parent| column < parent + 2) {
            parents.pop();
        }
        let (mut block, used) = code_block(body, column, &lines[i..])
            .or_else(|| math_block(body, column, &lines[i..]))
            .or_else(|| page_block(body))
            .unwrap_or_else(|| text_block(body, &lines[i..]));
        i += used;
        block.indent = parents.len().min(usize::from(MAX_INDENT)) as u8;
        if block.kind.is_list() {
            parents.push(column);
        }
        out.push(block);
    }
    out
}

/// Reads a line that starts with `body`, and the lines of `rest` that a
/// backslash at the end of each joins to it. This and the next three give the
/// block and how many of `rest` it took.
fn text_block(body: &str, rest: &[&str]) -> (Block, usize) {
    let (kind, checked, text) = prefix(body).unwrap_or((Kind::Paragraph, false, body));
    let mut text = text.trim_end().to_owned();
    let mut used = 0;
    while let Some(next) = rest.get(used).filter(|_| ends_with_break(&text)) {
        text.pop();
        text.push('\n');
        text.push_str(next.trim());
        used += 1;
    }
    (Block { checked, ..Block::new(kind, parse_inline(&text)) }, used)
}

/// Reads a code block up to its closing fence, or to the end without one.
fn code_block(body: &str, column: usize, rest: &[&str]) -> Option<(Block, usize)> {
    let c = body.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let tag = body.trim_start_matches(c);
    let fence = body.len() - tag.len();
    // Text that starts with code (```` ```like this``` ````) is no fence.
    if fence < 3 || (c == '`' && tag.contains(c)) {
        return None;
    }
    let closes = |line: &&str| line.trim().len() >= fence && line.trim().chars().all(|l| l == c);
    let end = rest.iter().position(closes).unwrap_or(rest.len());
    let code = RichText::plain(&dedent(&rest[..end], column));
    // What follows the language is for other programs.
    let tag = tag.trim().split([' ', ',', '{']).next().unwrap_or_default();
    let block = if tag.eq_ignore_ascii_case("math") {
        Block::new(Kind::Math, code)
    } else {
        Block { lang: highlight::language(tag), ..Block::new(Kind::Code, code) }
    };
    Some((block, (end + 1).min(rest.len())))
}

/// Reads a formula up to the `$$` that closes it, on the same line or a
/// later one. One that starts on a line of its own can go on to the end.
fn math_block(body: &str, column: usize, rest: &[&str]) -> Option<(Block, usize)> {
    let formula = |tex: &str| Block::new(Kind::Math, RichText::plain(tex.trim()));
    let closes = |line: &str| line.trim_end().ends_with("$$");
    let first = body.strip_prefix("$$")?.trim_end();
    if let Some((tex, after)) = first.split_once("$$") {
        return after.is_empty().then(|| (formula(tex), 0));
    }
    let used = if first.is_empty() {
        rest.iter().position(|line| closes(line)).map_or(rest.len(), |end| end + 1)
    } else {
        // `$$ 5` may just be text: a formula has no empty lines.
        let stops = |line: &str| closes(line) || line.trim().is_empty() || line.trim_start().starts_with("$$");
        let end = rest.iter().position(|line| stops(line))?;
        closes(rest[end]).then_some(end + 1)?
    };
    let tex = dedent(&rest[..used], column);
    let tex = tex.trim_end();
    let tex = tex.strip_suffix("$$").unwrap_or(tex);
    Some((formula(&format!("{first}\n{tex}")), used))
}

/// Reads a link to a page that is alone on its line.
fn page_block(body: &str) -> Option<(Block, usize)> {
    let (title, rest) = body.trim_end().strip_prefix('[')?.rsplit_once("](notely:")?;
    let id = rest.strip_suffix(')')?.parse().ok()?;
    let is_alone = !title.replace("\\]", "").contains(']');
    is_alone.then(|| (Block::new(Kind::Page(id), RichText::new()), 0))
}

/// How many columns wide a space or a tab is.
fn width(space: char) -> usize {
    if space == '\t' { 4 } else { 1 }
}

/// Joins lines, without the first `column` columns of space in each.
fn dedent(lines: &[&str], column: usize) -> String {
    let dedent = |line: &&str| {
        let mut left = column;
        let text = line.trim_start_matches(|c: char| {
            let strip = c.is_whitespace() && left > 0;
            left = left.saturating_sub(width(c));
            strip
        });
        text.to_owned()
    };
    lines.iter().map(dedent).collect::<Vec<_>>().join("\n")
}

/// Splits a block marker off the start of a line.
pub(crate) fn prefix(s: &str) -> Option<(Kind, bool, &str)> {
    let line = s.trim_end();
    if line.len() >= 3 && ['-', '*', '_'].iter().any(|&c| line.trim_start_matches(c).is_empty()) {
        return Some((Kind::Divider, false, ""));
    }
    let hashes = s.bytes().take_while(|&b| b == b'#').count();
    if let Some(rest) = s[hashes..].strip_prefix(' ').filter(|_| (1..=6).contains(&hashes)) {
        let kind = match hashes {
            1 => Kind::H1,
            2 => Kind::H2,
            _ => Kind::H3,
        };
        return Some((kind, false, rest.trim_start()));
    }
    if let Some(rest) = s.strip_prefix('>') {
        return Some((Kind::Quote, false, rest.strip_prefix(' ').unwrap_or(rest)));
    }
    if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|bullet| s.strip_prefix(bullet)) {
        let todo = |(tag, checked)| Some((Kind::Todo, checked, rest.strip_prefix(tag)?));
        return [("[ ] ", false), ("[] ", false), ("[x] ", true), ("[X] ", true)]
            .into_iter()
            .find_map(todo)
            .or(Some((Kind::Bullet, false, rest)));
    }
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &s[digits..];
    let rest = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))?;
    (1..=9).contains(&digits).then_some((Kind::Numbered, false, rest))
}

fn ends_with_break(s: &str) -> bool {
    s.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}
