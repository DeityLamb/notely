//! The search: a dialog over the window with a field, the pages found, and
//! the one Enter would open as it looks. See `search.rs` for what it finds.

use rune::tok::TextStyle;
use rune::{Color, Cursor, Cx, El, PointerEvent, TextHighlight, Tx, col, el, icon, row, text, text_input};

use super::MARGIN;
use super::head::{page_icon, painted};
use super::picture::pictures;
use crate::icons;
use crate::pages::shown_title;
use crate::search::{Hit, Search, excerpt, marks};
use crate::theme::{Palette, label};
use crate::ui::{Fade, Scroll, Tool, bare_button, tool, with_command};
use crate::window::Window;

/// Largest it is, without the preview, and the space around it.
const WIDEST: f32 = 960.0;
const LIST: f32 = 600.0;
const HIGHEST: f32 = 620.0;
const AROUND: f32 = 24.0;
/// Narrowest it is with a preview, and how wide that is.
const NARROWEST: f32 = 720.0;
const PREVIEW: f32 = 0.4;
/// Between its edge and what is in it.
const PAD: f32 = 10.0;
const FIELD: f32 = 52.0;
const FOOT: f32 = 38.0;
const ICON: f32 = 18.0;
/// Space beside the text in the preview.
const PAPER: f32 = 24.0;
/// Most blocks of a page the preview shows.
const BLOCKS: usize = 200;
/// How dark it gets around it.
const SHADE: f32 = 0.4;

const SHOW: Tool = Tool::new("Preview", &[], &icons::SIDE_PEEK);
const CLOSE: Tool = Tool::new("Close", &["Esc"], &icons::CLOSE);

/// What darkens the window, and the dialog over it.
pub fn dialog(s: &Search, (width, height): (f32, f32), cx: &mut Cx<Window>, pal: &Palette) -> [El; 2] {
    let page = pal;
    let pal = &pal.sidebar();
    let room = width - 2.0 * AROUND;
    let can_preview = room.min(WIDEST) >= NARROWEST;
    let preview = can_preview && s.preview;
    // On a phone it takes all of the window, and has a button that closes it.
    let whole = room < 400.0;
    let (w, h, round) = if whole {
        (width, height, 0.0)
    } else {
        (room.min(if preview { WIDEST } else { LIST }), (height - 2.0 * AROUND).min(HIGHEST), 12.0)
    };

    let words = s.words();
    let list = col()
        .key("search-list")
        .role("listbox")
        .label("Pages")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .px(PAD)
        .pb(PAD)
        .scrolls()
        .scroll_padding(PAD);
    let list = if s.hits.is_empty() {
        list.child(text("No pages found").font(label(14.0)).color(pal.muted).px(PAD).py(6.0))
    } else {
        let lines = s.hits.iter().enumerate();
        list.children(
            lines
                .flat_map(|(n, &hit)| [s.heading(n).map(|name| heading(name, pal)), Some(line(s, n, hit, &words, pal))])
                .flatten(),
        )
    };
    let shown = s.chosen().filter(|_| preview);
    let paper = shown.map(|hit| preview_of(s, hit, &words, (w * PREVIEW).round(), cx.env().scale, page));
    let body = row().w_full().grow(1.0).shrink().min_h(0.0).child(list).children(paper);

    let shade = el()
        .key("search-shade")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::srgb(0).alpha(SHADE))
        .fade();
    let dialog = col()
        .key("search-dialog")
        .role("dialog")
        .label("Search")
        .absolute(((width - w) / 2.0).round(), ((height - h) / 2.0).round())
        .size(w, h)
        .fill(pal.bg)
        .border(1.0, pal.line)
        .clip_rounded(round)
        .modal_tx(true, Window::close_search)
        .child(field(s, can_preview, whole, pal))
        .child(filters(s, pal))
        .child(body)
        .children((!whole && !cx.hover_none()).then(|| foot(s, pal)))
        .fade();
    [shade, dialog]
}

fn field(s: &Search, can_preview: bool, can_close: bool, pal: &Palette) -> El {
    let input = text_input(&s.query, label(17.0))
        .key("search-field")
        .single_line()
        .label("Search pages")
        .grow(1.0)
        .color(pal.fg)
        .selection_color(pal.select)
        .placeholder(if s.for_tab { "Open in a new tab…" } else { "Search pages…" }, pal.faint)
        .controls("search-list")
        .active_descendant(s.chosen().map(|_| hit_key(s.active)).unwrap_or_default())
        .on_edit_opt(|w: &mut Window| w.search.as_mut().map(|search| &mut search.query))
        .on_input_change(Window::search_changed)
        .on_input_key(Window::search_key);
    row()
        .w_full()
        .h(FIELD)
        .shrink_by(0.0)
        .pl(2.0 * PAD)
        .pr(PAD + 2.0)
        .gap(PAD)
        .center_y()
        .child(icon(&icons::SEARCH, ICON).color(pal.muted).a11y_hidden())
        .child(input)
        .children(can_preview.then(|| tool(&SHOW, s.preview, pal, Window::toggle_preview)))
        .children(can_close.then(|| tool(&CLOSE, false, pal, Window::close_search)))
}

fn filters(s: &Search, pal: &Palette) -> El {
    let on = s.titles_only;
    let color = if on { pal.accent } else { pal.muted };
    let titles = bare_button("titles-only", "Title only", Window::toggle_titles_only)
        .checked(on)
        .h(26.0)
        .px(8.0)
        .fill(pal.accent.alpha(if on { 0.16 } else { 0.0 }))
        .hover_fill(if on { pal.accent.alpha(0.16) } else { pal.line })
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(icon(&icons::LETTERS, 17.0).color(color))
                .child(text("Title only").font(label(13.5)).color(color)),
        );
    row().w_full().shrink_by(0.0).px(PAD + 2.0).pb(8.0).child(titles)
}

fn heading(name: &'static str, pal: &Palette) -> El {
    text(name).key(format!("age-{name}")).font(label(12.5)).color(pal.muted).px(PAD).pt(8.0).pb(4.0)
}

/// The key of a page that was found, to scroll to.
pub fn hit_key(n: usize) -> String {
    format!("hit{n}")
}

/// A page that was found: its icon and title, the page it is in, and the text
/// that has the words.
fn line(s: &Search, n: usize, hit: Hit, words: &[String], pal: &Palette) -> El {
    let entry = s.page(hit);
    let title = shown_title(entry.ed.page());
    let on = n == s.active;
    let found = |shown: String, size: f32, color: Color| {
        let marks = marks(&shown, words).into_iter().map(|range| TextHighlight::new(range, pal.accent.alpha(0.3)));
        text(shown).font(label(size)).color(color).text_highlights(marks).truncate()
    };
    let parent = entry.path.parent().map(|page| {
        text(format!("— {}", s.names.title(page))).font(label(13.0)).color(pal.muted).truncate().shrink().min_w(40.0)
    });
    let name =
        row().w_full().gap(6.0).center_y().child(found(title.to_owned(), 14.5, pal.fg).shrink()).children(parent);
    let excerpt =
        hit.block.map(|block| found(excerpt(entry.ed.blocks()[block].text.as_str(), words), 12.5, pal.muted).w_full());
    let look = row()
        .key(hit_key(n))
        .role("option")
        .label(title)
        .checked(on)
        .w_full()
        .shrink_by(0.0)
        .px(PAD)
        .py(8.0)
        .gap(PAD)
        .items_start()
        .radius(7.0)
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        // As the pointer moves, not as the list does under it.
        .on_pointer_move_local(move |w: &mut Window, _: PointerEvent, tx: &mut Tx| match &w.search {
            Some(search) if search.active != n => w.choose_hit(n, tx),
            _ => tx.live_only(),
        })
        .on_press(move |w: &mut Window, tx: &mut Tx| w.open_hit(n, tx.mods(), tx))
        .child(el().h(20.0).center().shrink_by(0.0).child(page_icon(&entry.ed.page().icon, ICON, pal)))
        .child(col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(name).children(excerpt));
    if on { look.fill(pal.line) } else { look }
}

/// A page as it looks, which a press opens. Screen readers have the list.
fn preview_of(s: &Search, hit: Hit, words: &[String], width: f32, scale: f32, pal: &Palette) -> El {
    let entry = s.page(hit);
    let (id, page) = (entry.path.page(), entry.ed.page());
    let key = format!("preview-{id}");
    let inner = width - PAD - 2.0;
    let look = (width.to_bits(), scale.to_bits(), pal.dark, words, page);
    let paper = rune::memo(format!("{key}-paper"), look, || {
        let icon = (!page.icon.is_empty()).then(|| page_icon(&page.icon, 40.0, pal));
        let title = text(shown_title(page).to_owned()).font(TextStyle::new(26.0, 700.0).lh(32.0)).color(pal.fg).wrap();
        let covered = !page.cover.is_empty();
        let head = col()
            .w_full()
            .px(PAPER)
            .pt(if covered && icon.is_some() { 0.0 } else { PAPER })
            .pb(10.0)
            .gap(10.0)
            .children(icon.map(|icon| if covered { icon.mt(-20.0) } else { icon }))
            .child(title.w_full());
        // Blocks have room for their handles beside them.
        let (wide, beside) = (inner + 2.0 * (MARGIN - PAPER), PAPER - MARGIN);
        let blocks = &entry.ed.blocks()[..entry.ed.blocks().len().min(BLOCKS)];
        let blocks = pictures(blocks, &s.names, wide, scale, pal).enumerate();
        let blocks = blocks.map(|(i, block)| block.key(shown_key(i)));
        let text = col().w(wide).ml(beside).children(blocks);
        col()
            .w_full()
            .pb(PAPER)
            .children(covered.then(|| painted(&page.cover).w_full().h(90.0)))
            .child(head)
            .child(text)
            .highlight_texts(|shown| {
                marks(shown, words).into_iter().map(|at| TextHighlight::new(at, pal.accent.alpha(0.3)))
            })
    });
    let open = |w: &mut Window, tx: &mut Tx| {
        if let Some(active) = w.search.as_ref().map(|search| search.active) {
            w.open_hit(active, tx.mods(), tx);
        }
    };
    let sheet = col().key(key).w_full().h_full().scrolls().child(paper.inert());
    el().key("preview")
        .w(width)
        .shrink_by(0.0)
        .h_full()
        .pr(PAD)
        .pb(PAD)
        .a11y_hidden()
        .preserve_focus_on_press(true)
        .cursor(Cursor::Pointer)
        .on_background_press(open)
        .child(col().w_full().h_full().fill(pal.bg).border(1.0, pal.line).clip_rounded(8.0).child(sheet))
}

/// The key of a block in the preview, to scroll to.
pub fn shown_key(i: usize) -> String {
    format!("shown{i}")
}

/// What the keys do.
fn foot(s: &Search, pal: &Palette) -> El {
    let hint = |keys: String, what: &'static str| {
        row()
            .gap(6.0)
            .child(text(keys).font(label(12.5)).color(pal.muted))
            .child(text(what).font(label(12.5)).color(pal.faint))
    };
    let line = row().w_full().h(FOOT).shrink_by(0.0).px(2.0 * PAD).gap(20.0).center_y().a11y_hidden();
    let line = line.border_sides([1.0, 0.0, 0.0, 0.0], pal.line).child(hint("↑↓".into(), "Select"));
    if s.for_tab {
        return line.child(hint("Enter".into(), "Open in a new tab"));
    }
    line.child(hint("Enter".into(), "Open"))
        .child(hint(with_command("Enter"), "In a new tab"))
        .child(hint("Alt+Enter".into(), "Peek"))
}
