//! The top of a page: the way to it, its cover, icon and title.

use notely_core::Page;
use rune::{Color, El, Mods, Side, Tx, col, el, icon, row, text, text_input};

use super::{MARGIN, WIDTH};
use crate::doc::Doc;
use crate::emoji;
use crate::icons;
use crate::pages::shown_title;
use crate::popups::Picker;
use crate::theme::{self, Palette, label};
use crate::ui::{button, close_outside, popup};
use crate::window::{Pane, Window};

/// Height of the bar with the way to a page.
pub const PATH_HEIGHT: f32 = 40.0;
/// Space at its ends.
pub const PATH_PAD: f32 = 12.0;
/// Space above the page's title, or above its icon, without a cover.
const TOP: f32 = 56.0;
/// Height of a page's cover, the size of its icon and of the square the
/// icon sits in.
const COVER_HEIGHT: f32 = 200.0;
const ICON_SIZE: f32 = 64.0;
const ICON_BOX: f32 = 78.0;

/// The way to a page: those it is in, to go back to, of many the first and the
/// last ones, and itself, unless it is peeked at: then its title is just below.
/// There is `room` before it.
pub fn path(s: &Doc, width: f32, room: f32, pal: &Palette) -> El {
    const ICON: f32 = 15.0;
    /// Beside each title: its icon, the space around both, and the slash.
    const BESIDE: f32 = 47.0;
    let above = s.pages.path.above();
    let width = width - room;
    let hidden = if above.len() > 4 { 1..above.len() - 2 } else { 0..0 };
    let itself = s.pane == Pane::Main;
    let shown = (above.len() - hidden.len() + usize::from(itself)) as f32;
    let widest = ((width - 2.0 * PATH_PAD) / shown - BESIDE).clamp(0.0, 180.0);
    let small = |s: &str, color: Color| text(s.to_owned()).font(label(13.5)).color(color);
    let named = |page: Option<&Page>, title: &str, color: Color| {
        let icon = page_icon(page.map_or("", |page| &page.icon), ICON, pal);
        row().gap(6.0).center_y().child(icon).child(small(title, color).max_lines(1).ellipsis("…").max_w(widest))
    };
    let slash = || small("/", pal.faint).a11y_hidden();

    let bar = row().key(s.key_of("path")).role("navigation").label("Path").w_full().h(PATH_HEIGHT).shrink_by(0.0);
    let mut bar = bar.pl(PATH_PAD + room).pr(PATH_PAD).gap(2.0).center_y();
    for (n, &id) in above.iter().enumerate() {
        if hidden.contains(&n) && n != hidden.start {
            continue;
        }
        if n > 0 {
            bar = bar.child(slash());
        }
        if n == hidden.start && !hidden.is_empty() {
            bar = bar.child(small("…", pal.muted).px(6.0));
            continue;
        }
        let title = s.pages.title(id);
        let link = button(s.key_of(&format!("path{id}")), title, pal, s.pane.on(move |s, tx| s.go_up(id, tx.mods())))
            .role("link")
            .on_middle_press(s.pane.on(move |s, tx| s.go_up(id, Mods { cmd: true, ..tx.mods() })));
        bar = bar.child(link.h(26.0).px(6.0).child(named(s.pages.get(id), title, pal.muted)));
    }
    if itself {
        let page = s.ed.page();
        bar = bar.children((!above.is_empty()).then(slash));
        bar = bar.child(named(Some(page), shown_title(page), pal.fg).px(6.0));
    }
    bar
}

/// The icon of a page beside its title, or a sheet of paper if it has none.
pub fn page_icon(emoji: &str, size: f32, pal: &Palette) -> El {
    if emoji.is_empty() { icon(&icons::PAGE, size).color(pal.muted) } else { emoji::draw(emoji, size) }
}

pub fn head(s: &Doc, pal: &Palette) -> El {
    let pane = s.pane;
    let page = s.ed.page();
    let covered = !page.cover.is_empty();
    let mut head = col()
        .key("head")
        .w_full()
        .items_center()
        .hover_group()
        // A press on nothing in particular leaves the keyboard in the text.
        .on_background_press(pane.on(Doc::show));
    if covered {
        head = head.child(cover(s, pal));
    }
    let mut column =
        col().key("head-column").w_full().max_w(WIDTH + 2.0 * MARGIN).px(MARGIN).pt(if covered { 12.0 } else { TOP });
    if !page.icon.is_empty() {
        let icon = button(s.key_of("icon"), "Page icon", pal, pane.on(emoji::picker::toggle))
            .size(ICON_BOX, ICON_BOX)
            .ml(-6.0)
            .mb(8.0)
            .hover_fill(Color::TRANSPARENT)
            .child(emoji::draw(&page.icon, ICON_SIZE));
        // Over a cover, the icon hangs half way off its bottom edge.
        column = column.child(if covered { icon.mt(-12.0 - ICON_BOX / 2.0) } else { icon });
    }
    let add = |key: &'static str, name: &'static str, change: fn(&mut Doc, usize)| {
        button(key, name, pal, pane.on(move |s, tx| change(s, tx.unix_ms() as usize)))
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
        .key(s.key_of("title"))
        .label("Page title")
        .w_full()
        .color(pal.fg)
        .placeholder("Untitled", pal.faint)
        .selection_color(pal.select)
        .on_edit_opt(pane.text(|s| Some(&mut s.title)))
        .on_input_change(pane.on(Doc::title_typed))
        .on_input_key(pane.on_with(Doc::title_key))
        .on_focus_change(move |w: &mut Window, on, tx| {
            if on {
                pane.run(w, tx, Doc::title_focused);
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
    let pane = s.pane;
    let on = |key: &str, name: &'static str, press: fn(&mut Doc)| {
        button(s.key_of(key), name, pal, pane.on(move |s, _| press(s)))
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

/// What is painted on a cover.
pub fn painted(name: &str) -> El {
    let (a, b) = theme::cover(name);
    let el = col().fill(a);
    if a == b { el } else { el.linear_gradient(std::f32::consts::PI * 0.75, [(0.0, a), (1.0, b)]) }
}

/// The covers to choose from. The picker stays open, to try another.
pub fn covers(s: &Doc, pal: &Palette) -> El {
    let pane = s.pane;
    let remove = |s: &mut Doc, _: &mut Tx| {
        s.picker = None;
        s.set_page(|page| page.cover.clear());
    };
    let mut list =
        popup(s.key_of("cover-picker"), pal).role("dialog").label("Choose a cover").padding(8.0).gap(4.0).child(
            button("no-cover", "Remove cover", pal, pane.on(remove))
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
            let cell = button(format!("cover-{name}"), format!("{name} cover"), pal, pane.on(set))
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
    let opener = s.key_of("change-cover");
    let close = |s: &mut Doc| s.picker = None;
    close_outside(list, Some(opener.clone()), pane.set(close)).on_escape(pane.on(move |s, _| close(s))).anchored(
        opener,
        Side::Bottom,
        rune::Align::Center,
        18.0,
    )
}
