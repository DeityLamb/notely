//! The document: every block as static text, with a text field under the text
//! of the block that has the caret. See `doc.rs` for why.

use notely_core::{Block, Kind, Numbering, Page, PageId};
use rune::{Color, Cursor, Cx, El, Link, Mods, Span, TextHighlight, Tx, col, el, icon, rich, row, text, text_input};

use super::code::{CODE_PAD, code};
use super::drags::drop_bar;
use super::formula::formula;
use super::head::page_icon;
use super::{MARGIN, WIDTH};
use crate::doc::{Copied, Doc};
use crate::icons;
use crate::moves::{Dragged, From};
use crate::popups::{LinkUi, openable};
use crate::theme::{self, BODY, Palette, STEP};
use crate::ui::Fade;
use crate::window::{Pane, Window};

/// Widths of the add button and of the drag handle left of a block, their
/// height, and the gap between the handle and the block.
const ADD_WIDTH: f32 = 22.0;
const GRIP_WIDTH: f32 = 16.0;
pub const HANDLE_HEIGHT: f32 = 22.0;
const HANDLE_GAP: f32 = 6.0;

/// Space above and below a block.
fn spacing(kind: Kind, first: bool) -> (f32, f32) {
    // A heading has twice the space above it that it has below. Both are
    // part of the block: its selection highlight covers them.
    let below = match kind {
        Kind::H1 => 10.0,
        Kind::H2 => 8.0,
        Kind::H3 => 6.0,
        Kind::Code => 6.0,
        _ => 0.0,
    };
    let above = match kind {
        Kind::H1 | Kind::H2 | Kind::H3 if first => 0.0,
        Kind::H1 | Kind::H2 | Kind::H3 => 2.0 * below,
        _ => below,
    };
    (above + 4.0, below + 4.0)
}

/// The level of a heading, or 0 for other blocks.
fn level(kind: Kind) -> u32 {
    match kind {
        Kind::H1 => 1,
        Kind::H2 => 2,
        Kind::H3 => 3,
        _ => 0,
    }
}

/// What an empty block with the caret says it is.
fn hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Paragraph => "Type '/' for commands",
        Kind::H1 => "Heading 1",
        Kind::H2 => "Heading 2",
        Kind::H3 => "Heading 3",
        Kind::Bullet | Kind::Numbered => "List",
        Kind::Todo => "To-do",
        Kind::Quote => "Quote",
        _ => "",
    }
}

/// What a screen reader calls a block's text field.
fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Paragraph => "Text",
        Kind::H1 => "Heading 1",
        Kind::H2 => "Heading 2",
        Kind::H3 => "Heading 3",
        Kind::Bullet => "Bullet",
        Kind::Numbered => "Numbered item",
        Kind::Todo => "To-do",
        Kind::Quote => "Quote",
        Kind::Code => "Code",
        Kind::Math => "Equation",
        Kind::Divider => "Divider",
        Kind::Page(_) => "Page",
    }
}

pub fn document(s: &Doc, width: f32, cx: &mut Cx<Window>, pal: &Palette) -> El {
    let pane = s.pane;
    let blocks = s.ed.blocks();
    let scale = cx.env().scale;
    // A formula has to know how wide the column is.
    let width = (width - 2.0 * MARGIN).clamp(120.0, WIDTH);
    let mut column = col().key("column").w_full().max_w(WIDTH + 2.0 * MARGIN);
    let touch = cx.hover_none();
    let mut numbering = Numbering::default();
    let mut list: Option<El> = None;
    let linking = matches!(s.link, LinkUi::Edit { .. });
    let selected = s.selected_blocks();
    for (i, b) in blocks.iter().enumerate() {
        let number = numbering.number(b);
        // A block looks the same until something here changes. The one with the
        // caret is drawn anew every time: its field changes on its own. A
        // cached block goes by the cache's key, so that is its row's.
        let id = b.id;
        let build = || block(s, i, number, width, scale, touch, pal);
        let el = if s.live == Some(id) || linking {
            build()
        } else {
            let on = |what: Option<u32>| what == Some(id);
            let drag = s.moving.as_ref().map(|m| (m.blocks.contains(&i), m.to == i, m.blocks.clone().contains(&m.to)));
            let carry = s.carry.map(|(page, to)| (b.kind == Kind::Page(page), to == Some(i)));
            let open = (
                on(s.lang.as_ref().map(|m| m.block)),
                on(s.math.as_ref().map(|m| m.block)),
                s.copied.is_some_and(|(c, _)| c == Copied::Code(id)),
            );
            let math = (b.kind == Kind::Math).then(|| (s.shown_tex(i), width.to_bits(), scale.to_bits()));
            let selected = selected.contains(&i).then_some((selected.len() > 1, s.picked.is_some()));
            // A page can go from one pane to the other.
            let page = (pane, linked_page(s, b).cloned());
            let hot = on(s.hot).then_some((s.typing, s.shown_menu().is_some(), s.selecting));
            rune::memo(
                format!("w{id}"),
                (b.rev, i == 0, number, pal.dark, selected, hot, (drag, carry, open, math, page, touch)),
                build,
            )
        };
        // Items that follow each other are one list.
        if b.kind.is_list() {
            list = Some(list.unwrap_or_else(|| col().key(format!("l{}", b.id)).role("list").w_full()).child(el));
        } else {
            column = column.children(list.take()).child(el);
        }
    }
    column = column.children(list);
    let carried_to = s.carry.and_then(|(_, to)| to);
    let to_end = s.moving.as_ref().is_some_and(|m| m.to == blocks.len() && m.blocks.end != m.to);
    if to_end || carried_to == Some(blocks.len()) {
        column = column.child(el().h(0.0).w_full().child(drop_bar(MARGIN, 0.0, pal)));
    }
    col()
        .key(s.key_of("doc"))
        .role(if pane == Pane::Main { "main" } else { "region" })
        .label("Document")
        .w_full()
        .grow(1.0)
        .items_center()
        .pb(cx.window_size().1 * 0.4)
        .selection_group(true)
        .on_selection_change(move |w: &mut Window, change, tx| {
            pane.run(w, tx, |s, tx| match change.selection() {
                _ if change.dragging() => s.selecting = true,
                // The editor made the other changes itself.
                Some(sel) if s.selecting => {
                    s.selecting = false;
                    s.selected(sel, tx);
                }
                _ => s.selecting = false,
            });
        })
        // Behind the blocks: a press on text never reaches it.
        .child(
            el().key("beside")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .on_drag(move |w: &mut Window, d, tx| pane.run(w, tx, |s, tx| s.beside(d, tx))),
        )
        .child(column)
}

fn block(s: &Doc, i: usize, number: u32, width: f32, scale: f32, touch: bool, pal: &Palette) -> El {
    let pane = s.pane;
    let b = &s.ed.blocks()[i];
    let id = b.id;
    let indent = f32::from(b.indent) * STEP;
    let line = theme::style(b.kind).line_px();

    let body = match b.kind {
        Kind::Divider => row()
            .key(format!("b{id}"))
            .grow(1.0)
            .h(BODY)
            .center_y()
            .child(rule(pal).key(format!("d{id}")).role("separator")),
        Kind::Math => formula(s, i, width - indent, scale, pal),
        Kind::Page(page) => page_link(s, id, page, touch, pal),
        Kind::Code => code(s, i, pal),
        _ => col().key(format!("b{id}")).grow(1.0).shrink().min_w(0.0).child(lines(s, i, pal)),
    };
    let level = level(b.kind);
    // Around static text Rune drops this, around a field it ignores the
    // field's own role.
    let body =
        if level > 0 && s.live == Some(id) { body.role("heading").level(level).label(b.text.as_str()) } else { body };

    let mut row_ = row_of(b, i == 0).key(format!("w{id}")).on_hover_change(move |w: &mut Window, over, tx| {
        pane.run(w, tx, |s, _| {
            if over {
                s.hot = Some(id);
            } else if s.hot == Some(id) {
                s.hot = None;
            }
        });
    });
    row_ = match b.kind {
        Kind::Bullet | Kind::Numbered | Kind::Todo => row_.role("listitem"),
        Kind::Quote => row_.role("blockquote"),
        _ => row_,
    };
    let marker = match b.kind {
        Kind::Todo => Some(gutter(b).child(checkbox(pane, b, pal))),
        _ => marker(b, number, pal),
    };
    row_ = row_.children(marker).child(body);

    // The selection of whole blocks, over the block with the space that
    // belongs to it, less a small gap to its neighbours.
    let selected = s.selected_blocks();
    let is_selected = selected.contains(&i);
    // Text has a highlight of its own.
    if is_selected && (s.picked.is_some() || b.kind == Kind::Math || !b.kind.has_text()) {
        row_ = row_.child(
            el().key(format!("p{id}"))
                .pin(Some(MARGIN + indent - 4.0), Some(2.0), Some(MARGIN - 4.0), Some(2.0))
                .radius(3.0)
                .fill(pal.picked)
                .inert()
                .fade(),
        );
    }
    // Several are moved by any of them. A finger scrolls the page instead.
    if is_selected && selected.len() > 1 && !touch {
        let left = MARGIN + indent + if b.kind == Kind::Todo { STEP } else { 0.0 };
        row_ = row_.child(
            el().key(format!("grab{id}"))
                .pin(Some(left), Some(0.0), Some(MARGIN), Some(0.0))
                .preserve_focus_on_press(true)
                .cursor(Cursor::Grab)
                .on_drag(move |w: &mut Window, d, tx| w.grab(pane, id, d, tx)),
        );
    }
    if let Some(moving) = &s.moving {
        if moving.blocks.contains(&i) {
            row_ = row_.opacity(0.4);
        }
        if moving.to == i && !(moving.blocks.start..=moving.blocks.end).contains(&i) {
            row_ = row_.child(drop_bar(MARGIN, 0.0, pal));
        }
    }
    if let Some((page, to)) = s.carry {
        if b.kind == Kind::Page(page) {
            row_ = row_.opacity(0.4);
        }
        if to == Some(i) {
            row_ = row_.child(drop_bar(MARGIN, 0.0, pal));
        }
    }
    let busy = s.typing || s.shown_menu().is_some() || s.selecting || matches!(s.link, LinkUi::Edit { .. });
    if s.hot == Some(id) && !busy {
        let middle = match b.kind {
            Kind::Divider => BODY / 2.0,
            Kind::Code => CODE_PAD.1 + line / 2.0,
            Kind::Math => 0.0,
            _ => line / 2.0,
        };
        let handles = handles(pane, id, pal);
        let left = MARGIN + indent - HANDLE_GAP - GRIP_WIDTH - ADD_WIDTH;
        row_ = row_.child(match b.kind {
            Kind::Math => handles.h_full().pin(Some(left), Some(0.0), None, Some(0.0)),
            _ => handles.absolute(left, spacing(b.kind, i == 0).0 + middle - HANDLE_HEIGHT / 2.0),
        });
    }
    row_
}

// ---- pieces, also of the picture of a block that is dragged ----

/// A block's row, with the space around the block.
pub fn row_of(b: &Block, first: bool) -> El {
    let (above, below) = spacing(b.kind, first);
    row().w_full().pl(MARGIN + f32::from(b.indent) * STEP).pr(MARGIN).pt(above).pb(below)
}

/// Room before the text of an item of a list.
fn gutter(b: &Block) -> El {
    let look = row().w(STEP).h(theme::style(b.kind).line_px()).shrink_by(0.0).center_y();
    if b.kind == Kind::Todo { look.pl(3.0) } else { look }
}

/// What is before the text of a block, by its kind.
pub fn marker(b: &Block, number: u32, pal: &Palette) -> Option<El> {
    let marker = match b.kind {
        Kind::Bullet => {
            let dot = el().size(5.2, 5.2).radius(2.6).mt(2.0).fill(pal.fg);
            gutter(b).justify_center().a11y_hidden().child(dot)
        }
        Kind::Numbered => {
            let number = text(format!("{number}.")).font(theme::style(b.kind)).color(pal.fg);
            gutter(b).justify_end().pr(6.0).child(number)
        }
        Kind::Todo => gutter(b).child(tick_box(b, pal)),
        Kind::Quote => el().w(3.0).mr(13.0).shrink_by(0.0).self_stretch().fill(pal.fg),
        _ => return None,
    };
    Some(marker)
}

fn tick_box(b: &Block, pal: &Palette) -> El {
    let look = el().size(16.0, 16.0).radius(3.0).center();
    match b.checked {
        true => look.fill(pal.accent).child(icon(&icons::TICK, 13.0).color(Color::srgb(0xff_ff_ff))),
        false => look.border(1.5, pal.muted),
    }
}

/// The line of a divider.
pub fn rule(pal: &Palette) -> El {
    el().w_full().h(1.0).fill(pal.line)
}

/// The text of a block, as it is while it is not edited.
pub fn body_text(b: &Block, pal: &Palette) -> El {
    let text = rich(b.text.as_str().to_owned(), theme::spans(b, pal, true));
    wrapped(text.font(theme::style(b.kind)).color(pal.fg).strikes(theme::strikes(b, pal)), b)
}

/// The icon and the title of a page.
pub fn page_title(title: &str, emoji: &str, pal: &Palette) -> El {
    let style = theme::style(Kind::Page(PageId::FIRST));
    row()
        .gap(7.0)
        .items_start()
        .child(row().h(style.line_px()).shrink_by(0.0).center_y().child(page_icon(emoji, 19.0, pal)))
        .child(col().grow(1.0).shrink().min_w(0.0).child(text(title.to_owned()).font(style).color(pal.fg).wrap()))
}

// ---- what can be pressed ----

/// The add button and the drag handle of a block, left of its first line.
/// Not for screen readers: the keyboard does the same, and they would come
/// and go under the pointer.
fn handles(pane: Pane, id: u32, pal: &Palette) -> El {
    let add = el()
        .key(format!("add{id}"))
        .size(ADD_WIDTH, HANDLE_HEIGHT)
        .center()
        .radius(4.0)
        .hover_fill(pal.line)
        .cursor(Cursor::Pointer)
        .child(icon(&icons::PLUS, 16.0).color(pal.faint))
        .help("Add a block below")
        .help_above()
        .on_background_press(pane.on(move |s, tx| s.add_block(id, tx)));
    let grip = el()
        .key(format!("grip{id}"))
        .size(GRIP_WIDTH, HANDLE_HEIGHT)
        .center()
        .radius(4.0)
        .hover_fill(pal.line)
        .cursor(Cursor::Grab)
        .child(icon(&icons::GRIP, 16.0).color(pal.faint))
        .help("Drag to move, click to select")
        .help_above()
        .on_drag(move |w: &mut Window, d, tx| w.grip(pane, id, d, tx));
    row().key(format!("h{id}")).center_y().a11y_hidden().preserve_focus_on_press(true).fade().child(add).child(grip)
}

fn checkbox(pane: Pane, b: &Block, pal: &Palette) -> El {
    let id = b.id;
    tick_box(b, pal)
        .key(format!("c{id}"))
        .role("checkbox")
        .label("Done")
        .checked(b.checked)
        .focusable(true)
        .preserve_focus_on_press(true)
        .hit_slop(4.0)
        .cursor(Cursor::Pointer)
        .on_press(pane.on(move |s, _| {
            if let Some(i) = s.index(id) {
                s.ed.toggle_todo(i);
            }
        }))
}

/// The text of a block: static, and under it, in the block that has the
/// caret, the text field, which then is what shows.
pub fn lines(s: &Doc, i: usize, pal: &Palette) -> El {
    let pane = s.pane;
    let b = &s.ed.blocks()[i];
    let (id, style) = (b.id, theme::style(b.kind));
    let live = s.live == Some(id);
    // The text whose link is being edited, while the keyboard is elsewhere.
    let linked = match &s.link {
        LinkUi::Edit { span, .. } if (span.start().block..=span.end().block).contains(&i) => {
            let from = if span.start().block == i { span.start().offset } else { 0 };
            let to = if span.end().block == i { span.end().offset } else { b.text.len() };
            Some(TextHighlight::new(from..to, pal.select))
        }
        _ => None,
    };

    let spans: Vec<Span> = theme::spans(b, pal, !live);
    let mut fixed = rich(b.text.as_str().to_owned(), spans)
        .key(format!("r{id}"))
        .font(style)
        .color(if live { Color::TRANSPARENT } else { pal.fg })
        .selectable(true)
        .drag_selection(false)
        .selection_color(pal.select)
        .hit_slop_xy(0.0, 4.0)
        // A click. A drag or a double-click leaves a selection, which
        // `on_selection_change` hears. Not `on_press`: that makes the block a
        // button for a screen reader.
        .on_pressing_change(move |w: &mut Window, down, tx| {
            if !down {
                pane.run(w, tx, |s, tx| s.released(id, tx));
            }
        });
    let mut at = 0;
    let mut links = false;
    for (part, attrs) in b.text.runs() {
        if let Some(url) = &attrs.link {
            let link = Link::new(at..at + part.len(), format!("link{id}:{at}"));
            fixed = fixed.link(match openable(url) {
                Some(url) => link.href(url),
                None => link,
            });
            links = true;
        }
        at += part.len();
    }
    if links {
        fixed = fixed
            .on_link(move |w: &mut Window, link, tx| {
                let link = pane.doc(w).and_then(|s| s.link_of(link));
                if let Some(url) = link.and_then(|(_, url)| openable(&url)) {
                    let _ = tx.open_url(&url);
                }
            })
            .on_link_hover(move |w: &mut Window, link, rect, tx| {
                pane.run(w, tx, |s, tx| s.link_hover(link.zip(rect), tx));
            });
    }
    let level = level(b.kind);
    if !live {
        fixed = fixed.strikes(theme::strikes(b, pal));
        if level > 0 {
            fixed = fixed.role("heading").level(level);
        }
        if let Some(linked) = linked {
            fixed = fixed.text_highlight(linked);
        }
        return col().w_full().child(wrapped(fixed, b));
    }

    let mut field = text_input(&s.field, style)
        .key(format!("f{id}"))
        .label(name(b.kind))
        .color(pal.fg)
        .selection_color(pal.select)
        .placeholder(hint(b.kind), pal.faint)
        .spans(theme::spans(b, pal, true))
        .strikes(theme::strikes(b, pal))
        .multi_caret_click(false)
        .on_edit_opt(pane.text(|s| Some(&mut s.field)))
        .on_input_change(pane.on(Doc::typed))
        .on_input_selection(pane.on(|s, _| s.moved()))
        .on_input_key(pane.on_with(Doc::key))
        .on_input_paste(pane.on_with(Doc::paste))
        .on_input_copy(move |w: &mut Window, _, _| pane.doc(w).and_then(Doc::copy));
    if let Some(menu) = s.shown_menu() {
        field = field.controls(s.key_of("slash-menu")).active_descendant(menu.active_key());
    }
    if let Some(linked) = linked {
        field = field.text_highlight(linked);
    }
    col().w_full().child(wrapped(field, b)).child(wrapped(fixed, b).absolute(0.0, 0.0).a11y_hidden())
}

/// Wrapped to the block's width, unless it is code that is not.
fn wrapped(text: El, b: &Block) -> El {
    if b.kind == Kind::Code && b.nowrap { text.nowrap().min_w_frac(1.0) } else { text.w_full() }
}

/// The page that a page block leads to.
fn linked_page<'a>(s: &'a Doc, b: &Block) -> Option<&'a Page> {
    match b.kind {
        Kind::Page(id) => s.pages.get(id),
        _ => None,
    }
}

/// A page inside the page: its icon and title, which open it.
fn page_link(s: &Doc, block: u32, page: PageId, touch: bool, pal: &Palette) -> El {
    let (pane, dragged) = (s.pane, Dragged { page, from: From::Page(s.pages.open()) });
    let title = s.pages.title(page);
    let look = page_title(title, s.pages.icon(page), pal)
        .key(format!("b{block}"))
        .role("link")
        .label(format!("{title}, page"))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .ml(-4.0)
        .px(4.0)
        .radius(4.0)
        .hover_fill(pal.line)
        .cursor(Cursor::Pointer)
        .on_middle_press(s.pane.on(move |s, tx| s.open_page(page, Mods { cmd: true, ..tx.mods() })));
    let look = look.on_background_press(move |w: &mut Window, tx: &mut Tx| {
        if w.is_click(tx) {
            pane.run(w, tx, |s, tx| s.open_page(page, tx.mods()));
        }
    });
    // A finger scrolls the page instead of moving this.
    if touch { look } else { look.on_drag(move |w: &mut Window, d, tx| w.drag_page(dragged, d, tx)) }
}
