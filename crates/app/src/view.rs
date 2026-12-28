//! How the page looks: its cover, icon and title, and every block under them
//! as static text, with a text field under the text of the block that has
//! the caret. See `doc.rs` for why.

use notely_core::highlight::LANGUAGES;
use notely_core::{Block, Kind, Numbering, Page, PageId};
use rune::{
    Color, Cursor, Cx, El, HelpLook, Link, Side, Span, TextHighlight, Transition, Tx, col, el, icon, rich, row, text,
    text_input,
};

use crate::doc::{Copied, Doc};
use crate::emoji;
use crate::icons;
use crate::math;
use crate::pages::shown_title;
use crate::popups::{self, LinkUi, Picker, openable};
use crate::theme::{self, BODY, Palette, STEP, label};
use crate::ui::{Fade, Scroll, button, popup};

/// Widest the text column is, and the space beside it; the left one holds
/// the block handles.
pub const WIDTH: f32 = 700.0;
pub const MARGIN: f32 = 52.0;
/// Widths of the add button and of the drag handle left of a block, their
/// height, and the gap between the handle and the block.
const ADD_WIDTH: f32 = 22.0;
const GRIP_WIDTH: f32 = 16.0;
const HANDLE_HEIGHT: f32 = 22.0;
const HANDLE_GAP: f32 = 6.0;
/// Height of the bar with the way to a page.
const PATH_HEIGHT: f32 = 40.0;
/// Space above the page's title, or above its icon, without a cover.
const TOP: f32 = 56.0;
/// Height of a page's cover, the size of its icon and of the square the
/// icon sits in.
const COVER_HEIGHT: f32 = 200.0;
const ICON_SIZE: f32 = 64.0;
const ICON_BOX: f32 = 78.0;
const CODE_PAD: (f32, f32) = (18.0, 14.0);
const CODE_RADIUS: f32 = 6.0;
/// Font size of formulas, as KaTeX sets them beside body text, and the
/// space above and below one.
pub const MATH_SIZE: f32 = BODY * 1.21;
const MATH_PAD: f32 = 10.0;
/// Tallest a formula is drawn; taller ones, and ones wider than the column,
/// are drawn smaller.
const MATH_MAX_HEIGHT: f32 = 800.0;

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

pub fn view(s: &Doc, cx: &mut Cx<Doc>) -> El {
    let pal = &Palette::new(cx.system_dark());
    cx.web_focus();
    // The app says itself what has the keyboard next.
    cx.no_focus_rescue();
    cx.foreground(pal.fg);
    cx.focus_ring(2.0, 1.0, pal.accent);
    cx.help_look(
        HelpLook::system(pal.dark)
            .fill(pal.bg)
            .ink(pal.fg)
            .ring(1.0, pal.line)
            .font(label(12.5))
            .delay(0.4)
            .side(Side::Top),
    );
    // What fades says so: text is there at once.
    cx.default_transition(Transition::none());

    let page = col().key("page").w_full().min_h_frac(1.0).child(head(s, pal)).child(document(s, cx, pal));
    let scroll = col()
        .key("scroll")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scrolls()
        .scroll_padding(32.0)
        .on_layout_tx(|s: &mut Doc, rect, tx| {
            s.viewport = rect;
            tx.live_only();
        })
        .on_scroll_offset_state(|s: &mut Doc, to, tx| {
            s.scrolled(to.offset[1]);
            tx.live_only();
        })
        .child(page);
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(pal.bg)
        .on_any_press(|s: &mut Doc, _, p, tx| s.pressed(p.window_x, p.window_y, tx))
        .on_touch(|s: &mut Doc, _, tx| {
            s.touch = true;
            tx.live_only();
            false
        })
        .on_pointer_move_local(|s: &mut Doc, p, tx| {
            s.pointer = [p.window_x, p.window_y];
            // Typing hides the block handles until the mouse moves.
            if !std::mem::take(&mut s.typing) {
                tx.live_only();
            }
        })
        .children(path(s, cx, pal))
        .child(scroll)
        .children(held(s));
    root = root
        .children(popups::toolbar(s, cx, pal))
        .children(popups::slash_menu(s, cx, pal))
        .children(popups::link_popup(s, pal))
        .children(popups::language_menu(s, pal))
        .children(popups::math_editor(s, pal))
        .children(s.colors.open.then(|| crate::colors::picker(s, pal)).filter(|_| s.ed.has_rich_selection()));
    root = match s.picker {
        Some(Picker::Icon) if !s.ed.page().icon.is_empty() => root.child(emoji::picker::show(s, pal)),
        Some(Picker::Cover) if !s.ed.page().cover.is_empty() => root.child(covers(s, pal)),
        _ => root,
    };
    root.children(marquee(s, pal)).children(ghost(s, pal))
}

/// The invisible field that has the keyboard while no block has one.
fn held(s: &Doc) -> Option<El> {
    if s.picked.is_none() && s.across().is_none() {
        return None;
    }
    // Not `opacity(0.0)`: Rune gives no focus to what isn't shown.
    let field = text_input(&s.held, label(14.0))
        .key("held")
        .label("Selected text")
        .absolute(0.0, 0.0)
        .w(1.0)
        .h(1.0)
        .color(Color::TRANSPARENT)
        .caret(Color::TRANSPARENT, Color::TRANSPARENT)
        .return_inserts_newline(true)
        .without_field_menu()
        .on_edit(|s: &mut Doc| &mut s.held)
        .on_input_change(|s: &mut Doc, tx| s.held_typed(tx))
        .on_input_key(|s: &mut Doc, ev, tx| s.held_key(ev, tx))
        .on_input_paste(|s: &mut Doc, content, tx| s.paste(content, tx))
        .on_input_copy(|s: &mut Doc, _, _| s.copy());
    Some(field)
}

// ---- the way to the page ----

/// The pages the open one is in, to go back to: of many the first and the
/// last ones.
fn path(s: &Doc, cx: &Cx<Doc>, pal: &Palette) -> Option<El> {
    const PAD: f32 = 12.0;
    const ICON: f32 = 15.0;
    /// Beside each title: its icon, the space around both, and the slash.
    const BESIDE: f32 = 47.0;
    let above = s.pages.above();
    if above.is_empty() {
        return None;
    }
    let hidden = if above.len() > 4 { 1..above.len() - 2 } else { 0..0 };
    let shown = (above.len() - hidden.len() + 1) as f32;
    let widest = ((cx.window_width() - 2.0 * PAD) / shown - BESIDE).clamp(0.0, 180.0);
    let small = |s: &str, color: Color| text(s.to_owned()).font(label(13.5)).color(color);
    let named = |page: Option<&Page>, title: &str, color: Color| {
        let icon = page_icon(page.map_or("", |page| &page.icon), ICON, pal);
        row().gap(6.0).center_y().child(icon).child(small(title, color).max_lines(1).ellipsis("…").max_w(widest))
    };
    let slash = || small("/", pal.faint).a11y_hidden();

    let bar = row().key("path").role("navigation").label("Path").w_full().h(PATH_HEIGHT).shrink_by(0.0);
    let mut bar = bar.px(PAD).gap(2.0).center_y();
    for (n, &id) in above.iter().enumerate() {
        if hidden.contains(&n) {
            if n == hidden.start {
                bar = bar.child(small("…", pal.muted).px(6.0)).child(slash());
            }
            continue;
        }
        let title = s.pages.title(id);
        let link = button(format!("path{id}"), title, pal, move |s, tx| s.open_page(id, tx)).role("link");
        bar = bar.child(link.h(26.0).px(6.0).child(named(s.pages.get(id), title, pal.muted))).child(slash());
    }
    let page = s.ed.page();
    Some(bar.child(named(Some(page), shown_title(page), pal.fg).px(6.0)))
}

/// The icon of a page beside its title, or a sheet of paper if it has none.
fn page_icon(emoji: &str, size: f32, pal: &Palette) -> El {
    if emoji.is_empty() { icon(&icons::PAGE, size).color(pal.muted) } else { emoji::draw(emoji, size) }
}

// ---- the page's cover, icon and title ----

fn head(s: &Doc, pal: &Palette) -> El {
    let page = s.ed.page();
    let covered = !page.cover.is_empty();
    let mut head = col()
        .key("head")
        .w_full()
        .items_center()
        .hover_group()
        // A press on nothing in particular leaves the keyboard in the text.
        .on_background_press(|s: &mut Doc, tx: &mut Tx| s.show(tx));
    if covered {
        head = head.child(cover(s, pal));
    }
    let mut column =
        col().key("head-column").w_full().max_w(WIDTH + 2.0 * MARGIN).px(MARGIN).pt(if covered { 12.0 } else { TOP });
    if !page.icon.is_empty() {
        let toggle = |s: &mut Doc, tx: &mut Tx| emoji::picker::toggle(s, tx);
        let icon = button("icon", "Page icon", pal, toggle)
            .size(ICON_BOX, ICON_BOX)
            .ml(-6.0)
            .mb(8.0)
            .hover_fill(Color::TRANSPARENT)
            .child(emoji::draw(&page.icon, ICON_SIZE));
        // Over a cover, the icon hangs half way off its bottom edge.
        column = column.child(if covered { icon.mt(-12.0 - ICON_BOX / 2.0) } else { icon });
    }
    let add = |key: &'static str, name: &'static str, change: fn(&mut Doc, usize)| {
        button(key, name, pal, move |s, tx| change(s, tx.unix_ms() as usize))
            .h(28.0)
            .px(8.0)
            .child(text(name).font(label(13.5)).color(pal.muted))
            .group_opacity(0.0, 1.0)
    };
    // New icons and covers are picked at random, as in Notion.
    let icon = page
        .icon
        .is_empty()
        .then(|| add("add-icon", "Add icon", |s, n| s.set_page(|p| p.icon = emoji::random(n).to_owned())));
    let cover = (!covered).then(|| {
        add("add-cover", "Add cover", |s, n| {
            s.set_page(|p| p.cover = theme::COVERS[n % theme::COVERS.len()].0.to_owned())
        })
    });
    if icon.is_some() || cover.is_some() {
        column = column.child(row().ml(-6.0).mb(6.0).gap(4.0).children(icon).children(cover));
    }
    let title = text_input(&s.title, theme::title())
        .key("title")
        .label("Page title")
        .w_full()
        .color(pal.fg)
        .placeholder("Untitled", pal.faint)
        .selection_color(pal.select)
        .on_edit(|s: &mut Doc| &mut s.title)
        .on_input_change(|s: &mut Doc, tx| s.title_typed(tx))
        .on_input_key(|s: &mut Doc, ev, tx| s.title_key(ev, tx))
        .on_focus_change(|s: &mut Doc, on, tx| {
            if on {
                s.title_focused(tx);
                tx.clear_text_selection();
            }
        });
    head.child(column.child(
        el().key("title-heading").role("heading").level(1).label(page.title.as_str()).w_full().mb(20.0).child(title),
    ))
}

/// A page's cover: one colour, or a gradient from its top left corner to
/// its bottom right one.
fn cover(s: &Doc, pal: &Palette) -> El {
    let on = |key: &'static str, name: &'static str, press: fn(&mut Doc)| {
        button(key, name, pal, move |s, _| press(s))
            .h(26.0)
            .px(8.0)
            .fill(pal.bg)
            .child(text(name).font(label(13.5)).color(pal.muted))
    };
    let buttons = row()
        .gap(6.0)
        .child(on("change-cover", "Change cover", |s| {
            s.picker = if s.picker == Some(Picker::Cover) { None } else { Some(Picker::Cover) };
        }))
        .child(on("remove-cover", "Remove", |s| s.set_page(|page| page.cover.clear())));
    let open = s.picker == Some(Picker::Cover);
    let buttons = if open { buttons } else { buttons.group_opacity(0.0, 1.0) };
    let column = row()
        .w_full()
        .max_w(WIDTH + 2.0 * MARGIN)
        .h_full()
        .px(MARGIN)
        .pb(12.0)
        .justify_end()
        .items_end()
        .child(buttons);
    let band = painted(&s.ed.page().cover).key("cover").w_full().h(COVER_HEIGHT).items_center().hover_group();
    band.child(column)
}

fn painted(name: &str) -> El {
    let (a, b) = theme::cover(name);
    let el = col().fill(a);
    if a == b { el } else { el.linear_gradient(std::f32::consts::PI * 0.75, [(0.0, a), (1.0, b)]) }
}

/// The covers to choose from. The picker stays open, to try another.
fn covers(s: &Doc, pal: &Palette) -> El {
    let remove = |s: &mut Doc, _: &mut Tx| {
        s.picker = None;
        s.set_page(|page| page.cover.clear());
    };
    let mut list = popup("cover-picker", pal).role("dialog").label("Choose a cover").padding(8.0).gap(4.0).child(
        button("no-cover", "Remove cover", pal, remove)
            .h(26.0)
            .w_fit()
            .px(8.0)
            .border(1.0, pal.line)
            .child(text("Remove").font(label(13.0)).color(pal.muted)),
    );
    for (n, line) in theme::COVERS.chunks(4).enumerate() {
        let cells = line.iter().map(|&(name, ..)| {
            let on = s.ed.page().cover == name;
            let set = move |s: &mut Doc, _: &mut Tx| s.set_page(|page| page.cover = name.to_owned());
            let cell = button(format!("cover-{name}"), format!("{name} cover"), pal, set)
                .size(76.0, 44.0)
                .radius(0.0)
                .checked(on)
                .child(painted(name).size(76.0, 44.0));
            if on {
                cell.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).border(2.0, pal.accent))
            } else {
                cell
            }
        });
        list = list.child(row().key(format!("covers{n}")).gap(4.0).children(cells));
    }
    list.on_escape(|s: &mut Doc, _| s.picker = None)
        .on_any_press(|s: &mut Doc, _, p, tx| {
            let inside = (0.0..=p.w).contains(&p.x) && (0.0..=p.h).contains(&p.y);
            if !inside && !tx.is_hovered("change-cover") {
                s.picker = None;
            }
        })
        .anchored("change-cover", Side::Bottom, rune::Align::Center, 18.0)
}

// ---- the document ----

fn document(s: &Doc, cx: &mut Cx<Doc>, pal: &Palette) -> El {
    let blocks = s.ed.blocks();
    let scale = cx.env().scale;
    // A formula has to know how wide the column is.
    let width = (cx.window_width() - 2.0 * MARGIN).clamp(120.0, WIDTH);
    let mut column = col().key("column").w_full().max_w(WIDTH + 2.0 * MARGIN);
    let mut numbering = Numbering::default();
    let mut list: Option<El> = None;
    let linking = matches!(s.link, LinkUi::Edit { .. });
    let across = s.across().map_or(0..0, |sel| sel.start().block..sel.end().block + 1);
    for (i, b) in blocks.iter().enumerate() {
        let number = numbering.number(b);
        // A block looks the same until something here changes. The one with the
        // caret is drawn anew every time: its field changes on its own. A
        // cached block goes by the cache's key, so that is its row's.
        let id = b.id;
        let build = || block(s, i, number, width, scale, pal);
        let el = if s.live == Some(id) || linking {
            build()
        } else {
            let on = |what: Option<u32>| what == Some(id);
            let drag = s.moving.as_ref().map(|m| (m.blocks.contains(&i), m.to == i, m.blocks.clone().contains(&m.to)));
            let open = (
                on(s.lang.as_ref().map(|m| m.block)),
                on(s.math.as_ref().map(|m| m.block)),
                s.copied.is_some_and(|(c, _)| c == Copied::Code(id)),
            );
            let math = (b.kind == Kind::Math).then(|| (s.shown_tex(i), width.to_bits(), scale.to_bits()));
            let picked = s.picked.is_some_and(|(a, z)| (a.min(z)..=a.max(z)).contains(&i));
            // Blocks of different pages can have the same id.
            let page = (s.pages.open(), linked_page(s, b).cloned());
            let hot = on(s.hot).then_some((s.typing, s.menu.is_some(), s.selecting));
            rune::memo(
                format!("w{id}"),
                (b.rev, i == 0, number, pal.dark, picked, across.contains(&i), hot, (drag, open, math, page)),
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
    if s.moving.as_ref().is_some_and(|m| m.to == blocks.len() && m.blocks.end != m.to) {
        column = column.child(el().h(0.0).w_full().child(drop_bar(pal)));
    }
    col()
        .key("doc")
        .role("main")
        .label("Document")
        .w_full()
        .grow(1.0)
        .items_center()
        .pb(cx.window_size().1 * 0.4)
        .selection_group(true)
        .on_selection_change(|s: &mut Doc, change, tx| match change.selection() {
            _ if change.dragging() => s.selecting = true,
            // The editor made the other changes itself.
            Some(sel) if s.selecting => {
                s.selecting = false;
                s.selected(sel, tx);
            }
            _ => s.selecting = false,
        })
        // Behind the blocks: a press on text never reaches it.
        .child(
            el().key("beside")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .on_drag(|s: &mut Doc, d, tx| s.beside(d, tx)),
        )
        .child(column)
}

/// Where dragged blocks would land.
fn drop_bar(pal: &Palette) -> El {
    el().pin(Some(MARGIN), Some(-1.5), Some(MARGIN), None).h(3.0).radius(1.5).fill(pal.accent.alpha(0.6)).inert()
}

fn block(s: &Doc, i: usize, number: u32, width: f32, scale: f32, pal: &Palette) -> El {
    let b = &s.ed.blocks()[i];
    let id = b.id;
    let indent = f32::from(b.indent) * STEP;
    let (above, below) = spacing(b.kind, i == 0);
    let line = theme::style(b.kind).line_px();

    let body = match b.kind {
        Kind::Divider => row()
            .key(format!("b{id}"))
            .grow(1.0)
            .h(BODY)
            .center_y()
            .child(el().key(format!("d{id}")).role("separator").w_full().h(1.0).fill(pal.line)),
        Kind::Math => formula(s, i, width - indent, scale, pal),
        Kind::Page(page) => page_link(s, id, page, pal),
        Kind::Code => code(s, i, pal),
        _ => col().key(format!("b{id}")).grow(1.0).shrink().min_w(0.0).child(lines(s, i, pal)),
    };
    let level = match b.kind {
        Kind::H1 => 1,
        Kind::H2 => 2,
        Kind::H3 => 3,
        _ => 0,
    };
    // Around static text Rune drops this, around a field it ignores the
    // field's own role.
    let body =
        if level > 0 && s.live == Some(id) { body.role("heading").level(level).label(b.text.as_str()) } else { body };

    let mut row_ =
        row().key(format!("w{id}")).w_full().pl(MARGIN + indent).pr(MARGIN).pt(above).pb(below).on_hover_change(
            move |s: &mut Doc, over, _| {
                if over {
                    s.hot = Some(id);
                } else if s.hot == Some(id) {
                    s.hot = None;
                }
            },
        );
    let gutter = || row().w(STEP).h(line).shrink_by(0.0).center_y();
    row_ = match b.kind {
        Kind::Bullet => row_
            .role("listitem")
            .child(gutter().justify_center().a11y_hidden().child(el().size(5.2, 5.2).radius(2.6).mt(2.0).fill(pal.fg))),
        Kind::Numbered => row_.role("listitem").child(
            gutter().justify_end().pr(6.0).child(text(format!("{number}.")).font(theme::style(b.kind)).color(pal.fg)),
        ),
        Kind::Todo => row_.role("listitem").child(gutter().pl(3.0).child(checkbox(b, pal))),
        Kind::Quote => row_.role("blockquote").child(el().w(3.0).mr(13.0).shrink_by(0.0).self_stretch().fill(pal.fg)),
        _ => row_,
    };
    row_ = row_.child(body);

    // The selection of whole blocks, over the block with the space that
    // belongs to it, less a small gap to its neighbours.
    let picked = s.picked.is_some_and(|(a, z)| (a.min(z)..=a.max(z)).contains(&i));
    let inside = s.across().is_some_and(|sel| (sel.start().block..=sel.end().block).contains(&i))
        && (b.kind == Kind::Math || !b.kind.has_text());
    if picked || inside {
        row_ = row_.child(
            el().key(format!("p{id}"))
                .pin(Some(MARGIN + indent - 4.0), Some(2.0), Some(MARGIN - 4.0), Some(2.0))
                .radius(3.0)
                .fill(pal.picked)
                .inert()
                .fade(),
        );
    }
    if let Some(moving) = &s.moving {
        if moving.blocks.contains(&i) {
            row_ = row_.opacity(0.4);
        }
        if moving.to == i && !(moving.blocks.start..=moving.blocks.end).contains(&i) {
            row_ = row_.child(drop_bar(pal));
        }
    }
    let busy = s.typing || s.menu.is_some() || s.selecting || matches!(s.link, LinkUi::Edit { .. });
    if s.hot == Some(id) && !busy {
        let middle = match b.kind {
            Kind::Divider => BODY / 2.0,
            Kind::Code => CODE_PAD.1 + line / 2.0,
            Kind::Math => 0.0,
            _ => line / 2.0,
        };
        let handles = handles(id, pal);
        let left = MARGIN + indent - HANDLE_GAP - GRIP_WIDTH - ADD_WIDTH;
        row_ = row_.child(match b.kind {
            Kind::Math => handles.h_full().pin(Some(left), Some(0.0), None, Some(0.0)),
            _ => handles.absolute(left, above + middle - HANDLE_HEIGHT / 2.0),
        });
    }
    row_
}

/// The add button and the drag handle of a block, left of its first line.
/// Not for screen readers: the keyboard does the same, and they would come
/// and go under the pointer.
fn handles(id: u32, pal: &Palette) -> El {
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
        .on_background_press(move |s: &mut Doc, tx: &mut Tx| {
            if let Some(i) = s.index(id) {
                s.edit(tx, |ed| ed.add_below(i));
            }
        });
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
        .on_drag(move |s: &mut Doc, d, tx| s.grip(id, d, tx));
    row().key(format!("h{id}")).center_y().a11y_hidden().preserve_focus_on_press(true).fade().child(add).child(grip)
}

fn checkbox(b: &Block, pal: &Palette) -> El {
    let id = b.id;
    let tick = el()
        .key(format!("c{id}"))
        .role("checkbox")
        .label("Done")
        .checked(b.checked)
        .focusable(true)
        .preserve_focus_on_press(true)
        .size(16.0, 16.0)
        .radius(3.0)
        .center()
        .hit_slop(4.0)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Doc| {
            if let Some(i) = s.index(id) {
                s.ed.toggle_todo(i);
            }
        });
    match b.checked {
        true => tick.fill(pal.accent).child(icon(&icons::CHECK_WHITE, 13.0)),
        false => tick.border(1.5, pal.muted),
    }
}

/// The text of a block: static, and under it, in the block that has the
/// caret, the text field, which then is what shows.
fn lines(s: &Doc, i: usize, pal: &Palette) -> El {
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
        .on_pressing_change(move |s: &mut Doc, down, tx| {
            if !down {
                s.released(id, tx);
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
            .on_link(|s: &mut Doc, link, tx| {
                if let Some(url) = s.link_of(link).and_then(|(_, url)| openable(&url)) {
                    let _ = tx.open_url(&url);
                }
            })
            .on_link_hover(|s: &mut Doc, link, rect, tx| s.link_hover(link.zip(rect), tx));
    }
    let level = match b.kind {
        Kind::H1 => 1,
        Kind::H2 => 2,
        Kind::H3 => 3,
        _ => 0,
    };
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
        .on_edit(|s: &mut Doc| &mut s.field)
        .on_input_change(|s: &mut Doc, tx| s.typed(tx))
        .on_input_selection(|s: &mut Doc, _| s.moved())
        .on_input_key(|s: &mut Doc, ev, tx| s.key(ev, tx))
        .on_input_paste(|s: &mut Doc, content, tx| s.paste(content, tx))
        .on_input_copy(|s: &mut Doc, _, _| s.copy());
    if let Some(menu) = &s.menu {
        field = field.controls("slash-menu").active_descendant(menu.active_key());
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

// ---- code ----

/// What a code block's language button says: the language it is set to, or
/// the one its text is guessed to be in.
fn language_name(b: &Block) -> &'static str {
    match LANGUAGES.get(usize::from(b.lang)) {
        Some(language) if b.lang != 0 => language.name,
        _ => notely_core::highlight::detected(b.text.as_str()),
    }
}

fn code(s: &Doc, i: usize, pal: &Palette) -> El {
    let b = &s.ed.blocks()[i];
    let id = b.id;
    let text_ = lines(s, i, pal);
    let text_ = if b.nowrap { col().key(format!("s{id}")).w_full().scroll_x().child(text_) } else { text_ };
    let language = button(format!("language{id}"), "Language", pal, move |s, tx| s.toggle_languages(id, tx))
        .h(HANDLE_HEIGHT)
        .px(8.0)
        .a11y_value(language_name(b))
        .child(text(language_name(b)).font(label(12.0)).color(pal.muted));
    let wrap = button(format!("wrap{id}"), "Wrap lines", pal, move |s, _| {
        if let Some(i) = s.index(id) {
            s.ed.toggle_wrap(i);
        }
    });
    // Lit while lines are wrapped.
    let wrap = wrap.size(26.0, HANDLE_HEIGHT).checked(!b.nowrap).child(icon(&icons::WRAP, 14.0).color(if b.nowrap {
        pal.faint
    } else {
        pal.fg
    }));
    let copied = matches!(s.copied, Some((Copied::Code(block), _)) if block == id);
    let copy = button(format!("copy{id}"), if copied { "Copied" } else { "Copy code" }, pal, move |s, tx| {
        if let Some(i) = s.index(id) {
            tx.copy(s.ed.blocks()[i].text.as_str());
            s.copied(Copied::Code(id), tx);
        }
    });
    let copy = copy
        .size(26.0, HANDLE_HEIGHT)
        .child(icon(if copied { &icons::TICK } else { &icons::COPY }, 14.0).color(pal.muted));
    // A plate of the block's own colour hides the code underneath.
    let options = row()
        .key(format!("o{id}"))
        .pin(None, Some(3.0), Some(3.0), None)
        .padding(3.0)
        .radius(5.0)
        .fill(pal.code_bg)
        .child(language)
        .child(wrap)
        .child(copy);
    let open = s.lang.as_ref().is_some_and(|menu| menu.block == id);
    let options = if open { options } else { options.group_opacity(0.0, 1.0) };
    col()
        .key(format!("b{id}"))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .px(CODE_PAD.0)
        .py(CODE_PAD.1)
        .radius(CODE_RADIUS)
        .fill(pal.code_bg)
        .role("group")
        .label("Code")
        .hover_group()
        .child(text_)
        .child(options)
}

// ---- pages ----

/// The page that a page block leads to.
fn linked_page<'a>(s: &'a Doc, b: &Block) -> Option<&'a Page> {
    match b.kind {
        Kind::Page(id) => s.pages.get(id),
        _ => None,
    }
}

/// A page inside the page: its icon and title, which open it.
fn page_link(s: &Doc, block: u32, page: PageId, pal: &Palette) -> El {
    let title = s.pages.title(page);
    let emoji = s.pages.get(page).map_or("", |page| &page.icon);
    let style = theme::style(Kind::Page(page));
    row()
        .key(format!("b{block}"))
        .role("link")
        .label(format!("{title}, page"))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .ml(-4.0)
        .px(4.0)
        .gap(7.0)
        .items_start()
        .radius(4.0)
        .hover_fill(pal.line)
        .cursor(Cursor::Pointer)
        .on_background_press(move |s: &mut Doc, tx: &mut Tx| s.open_page(page, tx))
        .child(row().h(style.line_px()).shrink_by(0.0).center_y().child(page_icon(emoji, 19.0, pal)))
        .child(col().grow(1.0).shrink().min_w(0.0).child(text(title.to_owned()).font(style).color(pal.fg).wrap()))
}

// ---- formulas ----

fn formula(s: &Doc, i: usize, width: f32, scale: f32, pal: &Palette) -> El {
    let b = &s.ed.blocks()[i];
    let id = b.id;
    let tex = s.shown_tex(i);
    let open = move |s: &mut Doc, tx: &mut Tx| {
        if let Some(i) = s.index(id) {
            s.open_math(i, tx);
        }
    };
    let edited = s.math.as_ref().is_some_and(|m| m.block == id);
    let plate = pal.code_bg.alpha(0.6);
    let body = col()
        .key(format!("b{id}"))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .radius(CODE_RADIUS)
        .cursor(Cursor::Pointer)
        .on_background_press(open);
    if tex.trim().is_empty() {
        let hint = text("Add a TeX equation").font(label(14.0)).color(pal.muted);
        body.role("img").label("Empty equation").h(48.0).px(CODE_PAD.0).justify_center().fill(pal.code_bg).child(hint)
    } else {
        match math::measure(tex, MATH_SIZE) {
            Ok((w, h)) => {
                let size = MATH_SIZE * (width / w).min(MATH_MAX_HEIGHT / h).min(1.0);
                let rgb =
                    u32::from_str_radix(pal.fg.hex().trim_start_matches('#').get(..6).unwrap_or("0"), 16).unwrap_or(0);
                let drawn = math::image(tex, size, scale, rgb).map(|image| {
                    let (w, h) = image.size;
                    el().size(w, h).shrink_by(0.0).pixels(&image.pixels).my(-image.pad)
                });
                body.role("img")
                    .label(format!("Equation: {tex}"))
                    .py(MATH_PAD)
                    .items_center()
                    .hover_fill(plate)
                    .fill(if edited { plate } else { plate.alpha(0.0) })
                    .children(drawn)
            }
            // Its TeX, with a line below saying what is wrong with it.
            Err(error) => body
                .role("img")
                .label(format!("Invalid equation: {tex}"))
                .px(CODE_PAD.0)
                .py(CODE_PAD.1)
                .gap(6.0)
                .fill(pal.code_bg)
                .child(text(tex.to_owned()).font(theme::style(Kind::Math)).color(pal.fg).w_full())
                .child(text(error).font(label(12.5)).color(pal.code_fg).w_full()),
        }
    }
}

// ---- drags ----

/// The box that selects the blocks it touches.
fn marquee(s: &Doc, pal: &Palette) -> Option<El> {
    let m = s.marquee?;
    let start = [m.start[0] + m.origin[0], m.start[1] + m.origin[1]];
    let (x, y) = (start[0].min(m.pointer[0]), start[1].min(m.pointer[1]));
    let (w, h) = ((start[0] - m.pointer[0]).abs(), (start[1] - m.pointer[1]).abs());
    Some(el().key("marquee").absolute(x, y).size(w, h).radius(2.0).fill(pal.select).inert())
}

/// The first of the blocks being dragged, which follows the pointer.
fn ghost(s: &Doc, pal: &Palette) -> Option<El> {
    let moving = s.moving.as_ref()?;
    let b = &s.ed.blocks()[moving.blocks.start];
    let words: String = b.text.as_str().chars().take(80).collect();
    if words.is_empty() {
        return None;
    }
    let words = text(words).font(theme::style(b.kind)).color(pal.fg).single_line();
    let [x, y] = moving.pointer;
    Some(
        el().key("ghost")
            .absolute(x + 8.0, y - 16.0)
            .max_w(420.0)
            .px(8.0)
            .py(4.0)
            .radius(CODE_RADIUS)
            .fill(pal.code_bg)
            .opacity(0.8)
            .inert()
            .child(words),
    )
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    use super::*;
    use crate::pages::Pages;

    /// What Rune finds wrong with the elements it is given, which it only
    /// writes to the terminal otherwise.
    #[test]
    fn rune_has_no_warnings() {
        let page = Page { title: "Title".into(), icon: "🌵".into(), cover: "ocean".into() };
        let blocks = notely_core::markdown::parse(notely_core::WELCOME);
        let (pages, page) = Pages::only(page, blocks);
        let mut app = Runtime::new(Doc::new(pages, page), view, (900.0, 700.0), Env::default());
        app.enable_key_warnings();
        let mut time = 0.0;
        let mut check = |change: fn(&mut Doc, &mut Tx), what: &str| {
            app.update(change);
            // What opens is measured in one frame and drawn in the next.
            for _ in 0..3 {
                time += 0.1;
                app.frame(time);
                assert_eq!(app.key_warnings(), Some(&[][..]), "{what}");
            }
        };
        check(|_, _| {}, "the page");
        check(emoji::picker::toggle, "the emoji picker");
        check(|s, _| s.picker = Some(Picker::Cover), "the covers");
    }
}
