//! Random editing sessions. After every command the document must still be
//! well formed, and undoing the whole session must give back the start.

use notely_core::{Attrs, Block, COLORS, Editor, Kind, PageId, Pos, RichText, Selection, mark, markdown, store};

/// Small deterministic generator, so a failure can be replayed from its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.next(items.len())]
    }
}

const KINDS: [Kind; 12] = [
    Kind::Paragraph,
    Kind::H1,
    Kind::H2,
    Kind::H3,
    Kind::Bullet,
    Kind::Numbered,
    Kind::Todo,
    Kind::Quote,
    Kind::Code,
    Kind::Math,
    Kind::Divider,
    Kind::Page(PageId(0x19b_a5c3)),
];

const TEXT: [&str; 25] = [
    "a", "b", " ", " ", "é", "мир", "日本", "👍", "#", "-", "1.", "[]", ">", "*", "**", "`", "~~", "_", "[x](y)",
    "---", "```", "\\", "/", "word ", "$$",
];

const PASTE: [&str; 10] = [
    "[A page](notely:1f)\n\nafter",
    "plain",
    "# Title\n\ntext **bold** and `code`",
    "- one\n  - two\n- [x] done",
    "```rust\nfn x() {}\n```",
    "a\\\nb",
    "> quote *it* [l](https://e.x)\n\n---\n",
    "мир **жир** 日本",
    "$$\n\\frac{a}{b}\n$$\n\n$$x$$",
    "",
];

fn random_pos(rng: &mut Rng, blocks: &[Block]) -> Pos {
    let block = rng.next(blocks.len());
    let text = blocks[block].text.as_str();
    let mut offset = rng.next(text.len() + 1);
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    Pos::new(block, offset)
}

/// What copying cannot keep is left out: spaces at the ends of a line, and
/// formatting of spaces.
fn visible(text: &RichText, rich: bool) -> Vec<(char, Attrs)> {
    let mut lines: Vec<Vec<(char, Attrs)>> = vec![Vec::new()];
    for (s, attrs) in text.runs() {
        for c in s.chars() {
            let attrs = Attrs { marks: if c.is_whitespace() { 0 } else { attrs.marks }, ..attrs.clone() };
            if c == '\n' {
                lines.push(Vec::new());
            }
            lines.last_mut().unwrap().push((c, attrs));
        }
    }
    if rich {
        for line in &mut lines {
            while line.last().is_some_and(|(c, _)| *c != '\n' && c.is_whitespace()) {
                line.pop();
            }
            let from = line.iter().take_while(|(c, _)| *c == '\n').count();
            while line.get(from).is_some_and(|(c, _)| c.is_whitespace()) {
                line.remove(from);
            }
        }
    }
    let mut out: Vec<_> = lines.concat();
    while out.last().is_some_and(|(c, _)| rich && c.is_whitespace()) {
        out.pop();
    }
    out
}

/// Blocks copied and pasted are the same blocks.
fn check_markdown(blocks: &[Block], at: &str) {
    let blank = |b: &Block| b.kind == Kind::Paragraph && b.text.as_str().trim().is_empty();
    let src = markdown::serialize(blocks);
    let read: Vec<Block> = markdown::parse(&src).into_iter().filter(|b| !blank(b)).collect();
    let kept: Vec<&Block> = blocks.iter().filter(|b| !blank(b)).collect();
    assert_eq!(read.len(), kept.len(), "copied blocks became others, {at}: {src:?}");
    for (a, b) in read.iter().zip(kept) {
        assert_eq!((a.kind, a.checked, a.lang), (b.kind, b.checked, b.lang), "{at}: {src:?}");
        if b.kind == Kind::Math {
            assert_eq!(a.text.as_str().trim(), b.text.as_str().trim(), "copied formula changed, {at}: {src:?}");
            continue;
        }
        let rich = b.kind != Kind::Code;
        assert_eq!(visible(&a.text, rich), visible(&b.text, rich), "copied text changed, {at}: {src:?}");
    }
}

fn check(e: &Editor, seed: u64, step: usize, op: usize) {
    let at = format!("seed {seed} step {step} op {op}");
    let blocks = e.blocks();
    assert!(!blocks.is_empty(), "no blocks, {at}");
    for p in [e.selection().anchor, e.selection().focus] {
        let text = blocks.get(p.block).unwrap_or_else(|| panic!("selection past the end, {at}")).text.as_str();
        assert!(text.is_char_boundary(p.offset), "selection inside a character, {at}");
    }
    for b in blocks {
        assert!(b.kind.has_text() || b.text.is_empty(), "text in {:?}, {at}", b.kind);
        assert!(
            b.kind.is_rich() || b.text.raw_runs().iter().all(|r| r.attrs.is_plain()),
            "formatting in {:?}, {at}",
            b.kind
        );
        let mut end = 0;
        for run in b.text.raw_runs() {
            assert!(run.len > 0, "empty run, {at}");
            end += run.len;
            assert!(b.text.as_str().is_char_boundary(end), "run splits a character, {at}");
        }
        assert_eq!(end, b.text.len(), "runs do not cover the text, {at}");
    }
    // Saving must be lossless.
    let (_, loaded) = store::load(&store::save(&Default::default(), blocks))
        .unwrap_or_else(|| panic!("saved document does not load, {at}"));
    assert_eq!(loaded.len(), blocks.len(), "{at}");
    for (a, b) in loaded.iter().zip(blocks) {
        assert!(a.kind == b.kind && a.checked == b.checked && a.indent == b.indent && a.text == b.text, "{at}");
        assert!(a.lang == b.lang && a.nowrap == b.nowrap, "{at}");
    }
    check_markdown(blocks, &at);
    // On some steps only: it is slow next to the rest.
    for b in blocks.iter().filter(|_| step.is_multiple_of(8)) {
        let pieces = notely_core::highlight::highlight(b.text.as_str(), b.lang);
        let mut end = 0;
        for (len, _) in pieces {
            end += len;
            assert!(b.text.as_str().is_char_boundary(end), "highlighting splits a character, {at}");
        }
        assert_eq!(end, b.text.len(), "highlighting does not cover the text, {at}");
    }
    let _ = (
        e.selection_markdown(),
        e.active_marks(),
        e.active_colors(),
        e.link(),
        e.link_at_caret(),
        e.has_rich_selection(),
    );
}

/// A command that changed the document is undone by one undo, which also
/// puts the selection back, and redone by one redo. A command that changed
/// nothing leaves no step behind.
fn check_undo(e: &mut Editor, before: (String, Selection), seed: u64, step: usize, op: usize) {
    let at = format!("seed {seed} step {step} op {op}");
    let after = (store::save(e.page(), e.blocks()), e.selection());
    if after.0 == before.0 {
        if e.undo() {
            assert_ne!(
                store::save(e.page(), e.blocks()),
                before.0,
                "a command that changed nothing can be undone, {at}"
            );
            assert!(e.redo());
        }
        return;
    }
    assert!(e.undo(), "nothing to undo, {at}");
    assert_eq!(store::save(e.page(), e.blocks()), before.0, "undo did not restore the document, {at}");
    assert_eq!(e.selection(), before.1, "undo did not restore the selection, {at}");
    assert!(e.redo(), "nothing to redo, {at}");
    assert_eq!(store::save(e.page(), e.blocks()), after.0, "redo did not restore the document, {at}");
    assert_eq!(e.selection(), after.1, "redo did not restore the selection, {at}");
}

fn session(seed: u64, steps: usize) {
    let mut rng = Rng(seed);
    let mut e = Editor::from_blocks(markdown::parse(notely_core::WELCOME));
    let start = store::save(e.page(), e.blocks());
    let mut now = 0.0;
    for step in 0..steps {
        let gap = [5.0, 50.0, 2000.0][rng.next(3)];
        now += gap;
        e.set_time(now);
        let op = rng.next(38);
        let before = (store::save(e.page(), e.blocks()), e.selection());
        match op {
            0..=7 => e.insert_text(rng.pick(&TEXT)),
            8 => e.insert_paragraph(),
            9 => e.insert_line_break(),
            10 | 11 => e.delete_backward(),
            12 => e.delete_forward(),
            13 => e.delete_selection(),
            14 => e.toggle_mark([mark::BOLD, mark::ITALIC, mark::UNDERLINE, mark::STRIKE, mark::CODE][rng.next(5)]),
            15 => e.set_link([Some("https://e.x"), Some("other"), None][rng.next(3)]),
            16 => e.set_kind(KINDS[rng.next(KINDS.len())]),
            17 => e.tab(rng.next(2) == 0),
            18 => e.move_blocks(rng.next(2) == 0),
            19 => e.toggle_todo(rng.next(e.blocks().len())),
            20 => e.paste(rng.pick(&PASTE)),
            21 => drop(e.undo()),
            22 => drop(e.redo()),
            23 => e.mod_enter(),
            24 => {
                let (a, b) = (random_pos(&mut rng, e.blocks()), random_pos(&mut rng, e.blocks()));
                e.delete_span(a.min(b), a.max(b));
            }
            25 => {
                let at = random_pos(&mut rng, e.blocks());
                e.run_slash(at, KINDS[rng.next(KINDS.len())]);
            }
            26 => e.focus_end(),
            31 => e.set_lang(rng.next(e.blocks().len()), rng.next(20) as u8),
            32 => e.toggle_wrap(rng.next(e.blocks().len())),
            35 => e.set_color(rng.next(COLORS.len() + 1) as u8),
            36 => e.set_background(rng.next(COLORS.len() + 1) as u8),
            30 => {
                let n = e.blocks().len();
                let at = rng.next(n);
                match rng.next(3) {
                    0 => e.remove_block(at),
                    1 => e.insert_page(at, rng.next(4) as u8, PageId(7)),
                    _ => e.delete_blocks(at..at + 1 + rng.next(3)),
                }
            }
            28 => e.add_below(rng.next(e.blocks().len())),
            29 => {
                let n = e.blocks().len();
                let from = e.subtree(rng.next(n));
                e.move_range(from, rng.next(n + 1));
            }
            37 => {
                // Also places that are not there.
                let (at, len) = (rng.next(12), rng.next(4));
                e.replace_text(rng.next(e.blocks().len() + 1), at..at + len, rng.pick(&TEXT));
            }
            27 => e.set_selection(Selection {
                anchor: Pos::new(rng.next(99), rng.next(999)),
                focus: Pos::new(rng.next(99), rng.next(999)),
            }),
            _ => {
                let focus = random_pos(&mut rng, e.blocks());
                let anchor = if rng.next(2) == 0 { focus } else { random_pos(&mut rng, e.blocks()) };
                e.set_selection(Selection { anchor, focus });
            }
        }
        check(&e, seed, step, op);
        // Typing can be two steps (the text, then what it turns into) or
        // part of one; every other command after a pause is one step.
        let one_step = gap >= 2000.0 && !matches!(op, 0..=7 | 9 | 17 | 20..=22 | 27 | 33 | 34);
        if one_step && rng.next(3) == 0 {
            check_undo(&mut e, before, seed, step, op);
        }
    }
    while e.undo() {}
    assert_eq!(
        store::save(e.page(), e.blocks()),
        start,
        "undoing everything did not restore the document, seed {seed}"
    );
}

#[test]
fn random_sessions_keep_the_document_well_formed() {
    for seed in 0..300 {
        session(seed, 400);
    }
}

const PIECES: [&str; 32] = [
    "a",
    "b",
    "word",
    " ",
    "  ",
    "é",
    "日本",
    "👍",
    "*",
    "**",
    "_",
    "`",
    "``",
    " `",
    "~",
    "~~",
    "\\",
    "[",
    "]",
    "](",
    "(",
    ")",
    "<",
    "<u>",
    "</b>",
    "<span style=\"color:red\">",
    "\n",
    ".",
    ":",
    "$$",
    "# ",
    "1. ",
];

const LINKS: [&str; 8] = ["https://e.x/a_(b)", "u", "a b", "a)b", "<x>", "c:\\d", "(", "https://e.x/*_`"];

/// Text with formatting that starts and stops anywhere.
fn random_text(rng: &mut Rng) -> RichText {
    let mut text = RichText::new();
    let mut attrs = Attrs::default();
    for _ in 0..1 + rng.next(8) {
        match rng.next(6) {
            0 => attrs = Attrs::default(),
            1 => attrs.link = (rng.next(2) == 0).then(|| LINKS[rng.next(LINKS.len())].into()),
            2 => attrs.color = rng.next(3) as u8,
            _ => attrs.marks ^= 1 << rng.next(5),
        }
        text.push(rng.pick(&PIECES), &attrs);
    }
    text
}

#[test]
fn formatted_text_survives_being_copied() {
    let mut rng = Rng(7);
    for n in 0..200_000 {
        let text = random_text(&mut rng);
        let src = markdown::inline_to_string(&text);
        let read = markdown::parse_inline(&src.replace("\\\n", "\n"));
        assert_eq!(visible(&read, false), visible(&text, false), "text {n}: {src:?}");
        let block = Block::new([Kind::Paragraph, Kind::Quote, Kind::Bullet, Kind::H2][rng.next(4)], text);
        check_markdown(&[block], &format!("text {n}"));
    }
}

#[test]
fn any_text_can_be_pasted() {
    let mut rng = Rng(11);
    for _ in 0..100_000 {
        let src: String =
            (0..rng.next(14)).map(|_| if rng.next(5) == 0 { rng.pick(&PASTE) } else { rng.pick(&PIECES) }).collect();
        let blocks = markdown::parse(&src);
        // What is read is written so that it is read the same again.
        check_markdown(&blocks, &format!("{src:?}"));
    }
}
