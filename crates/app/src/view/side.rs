//! The sidebar: a button for a new page, the favorites and all pages, as high
//! as the window, beside the page or, in a narrow window, over it.

use rune::{
    Align, Color, Current, Edge, El, HasPopup, Icon, Key, KeyEvent, Mods, PointerPress, Side, Tx, col, el, icon, row,
    text, text_input,
};

use super::drags::drop_bar;
use super::head::{PATH_HEIGHT, page_icon};
use crate::icons;
use crate::manage::Removed;
use crate::moves::{Dragged, Target};
use crate::pages::shown_title;
use crate::sidebar::{GROUPS, Group, Line, Menu, Renaming, Spot};
use crate::theme::{Palette, label};
use crate::ui::{Fade, Scroll, Slide, Tool, bare_button, button, close_outside, popup, tool, with_command};
use crate::window::Window;

pub const WIDTH: f32 = 260.0;
/// Narrowest a page is beside it.
const NARROWEST: f32 = 480.0;
const PAD: f32 = 8.0;
const LINE: f32 = 30.0;
/// Between the ends of a line and what is in it.
const LINE_PAD: f32 = 8.0;
/// How far the pages in a page are moved to the right.
const STEP: f32 = 18.0;
/// The small buttons in a line.
const SMALL: f32 = 22.0;
const ICON: f32 = 16.0;
/// Between the lines.
const GAP: f32 = 2.0;
/// How dark the page is under it.
const SHADE: f32 = 0.4;

/// The key of what scrolls in it.
pub const LIST: &str = "sidebar-list";
const TOGGLE: Tool = Tool::new("Sidebar", &["Ctrl", "\\"], &icons::SIDEBAR);

/// Whether it goes over the page in a window this wide.
pub fn is_over(window: f32) -> bool {
    window < WIDTH + NARROWEST
}

/// The button that shows and hides it. It is in the corner of the window, and
/// stays there.
pub fn toggle(w: &Window, pal: &Palette) -> El {
    tool(&TOGGLE, false, pal, Window::toggle_sidebar).expanded(w.sidebar.is_shown())
}

/// `touch` is for a pointer that cannot hover: then nothing waits for that.
pub fn side(w: &Window, height: f32, touch: bool, pal: &Palette) -> El {
    let pal = &pal.sidebar();
    let groups = GROUPS.into_iter().filter(|&one| one == Group::Pages || !w.sidebar.pages(one).is_empty());
    let list = col().w_full().px(PAD).pb(PAD).gap(12.0).children(groups.map(|one| group(w, one, touch, pal)));
    col()
        .key("sidebar")
        .role("navigation")
        .label("Sidebar pages")
        .w(WIDTH)
        .shrink_by(0.0)
        .h(height)
        .fill(pal.bg)
        // The button is over it; on the desktop the window is moved by it.
        .child(el().w_full().h(PATH_HEIGHT).shrink_by(0.0).window_drag())
        .child(col().w_full().px(PAD).pb(12.0).gap(6.0).shrink_by(0.0).child(search(pal)).child(new_page(pal)))
        .child(col().key(LIST).w_full().grow(1.0).shrink().min_h(0.0).scrolls().scroll_padding(PAD).child(list))
        .slide(Edge::Leading)
}

/// Something to press that is as wide as the sidebar.
fn wide_button(
    key: impl Into<String>,
    name: impl Into<String>,
    pal: &Palette,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    bare_button(key, name, press).hover_fill(pal.line).w_full().shrink_by(0.0)
}

/// Looks like a field, and opens the search, which has one.
fn search(pal: &Palette) -> El {
    let keys = with_command("K");
    let keys =
        el().h(20.0).px(6.0).center().radius(4.0).fill(pal.line).child(text(keys).font(label(11.5)).color(pal.muted));
    wide_button("search", "Search", pal, Window::toggle_search)
        .has_popup(HasPopup::Dialog)
        .h(LINE + 2.0)
        .radius(7.0)
        .border(1.0, pal.line)
        .hover_fill(pal.line.alpha(0.4))
        .child(
            row()
                .w_full()
                .pl(LINE_PAD)
                .pr(6.0)
                .center_y()
                .justify_between()
                .child(text("Search").font(label(14.0)).color(pal.muted))
                .child(keys.a11y_hidden()),
        )
}

fn new_page(pal: &Palette) -> El {
    wide_button("new-page", "New page", pal, |w, tx| w.new_page(Group::Pages, tx.mods(), tx))
        .on_middle_press(|w: &mut Window, tx: &mut Tx| {
            w.new_page(Group::Pages, Mods { cmd: true, ..tx.mods() }, tx);
        })
        .h(LINE)
        .child(
            row()
                .w_full()
                .px(LINE_PAD)
                .gap(LINE_PAD)
                .center_y()
                .child(icon(&icons::NEW_PAGE, ICON).color(pal.muted))
                .child(text("New page").font(label(14.0)).color(pal.fg)),
        )
}

fn name(group: Group) -> &'static str {
    match group {
        Group::Favorites => "Favorites",
        Group::Pages => "Pages",
    }
}

pub fn group_key(group: Group) -> String {
    format!("group-{}", name(group))
}

/// A group: its heading, which folds it, and its pages.
fn group(w: &Window, group: Group, touch: bool, pal: &Palette) -> El {
    let listed = !w.sidebar.is_folded(group);
    let rest = if touch { 1.0 } else { 0.0 };
    let arrow = if listed { &icons::UNFOLDED } else { &icons::FORWARD };
    let add = small(format!("add-{}", name(group)), "Add a page", &icons::PLUS, pal, move |w, tx| {
        w.new_page(group, tx.mods(), tx);
    });
    let fold = move |w: &mut Window, tx: &mut Tx| w.toggle_group(group, tx);
    let heading = wide_button(format!("fold-{}", name(group)), name(group), pal, fold)
        .expanded(listed)
        .hover_group()
        .h(LINE - 4.0)
        .child(
            row()
                .w_full()
                .pl(LINE_PAD)
                .pr(4.0)
                .gap(4.0)
                .center_y()
                .child(text(name(group)).font(label(12.5)).color(pal.muted))
                .child(icon(arrow, 13.0).color(pal.muted).group_opacity(rest, 1.0))
                .child(el().grow(1.0))
                .child(add.group_opacity(rest, 1.0)),
        );
    let lines = w.sidebar.lines(group);
    let tree = col().role("tree").label(name(group)).w_full().gap(GAP).focus_group();
    let tree = tree.children(lines.into_iter().map(|one| line(w, one, touch, pal)));
    let end = w.sidebar.target == Some(Target::End(group));
    col()
        .key(group_key(group))
        .w_full()
        .gap(GAP)
        .child(heading)
        .child(tree)
        .children(end.then(|| el().h(0.0).w_full().child(drop_bar(0.0, 0.0, pal))))
}

/// A page: its icon, or on hover the arrow that lists the pages in it, its
/// title, and the button of its menu.
fn line(w: &Window, line: Line, touch: bool, pal: &Palette) -> El {
    let Line { spot, page, unfolded } = line;
    let (group, path) = spot.clone();
    let (id, title, level) = (path.page(), shown_title(page), path.above().len());
    let left = LINE_PAD + STEP * level as f32;
    let key = line_key(&spot);
    let on = id == w.page.pages.open();
    let has_menu = w.sidebar.menu.as_ref().is_some_and(|menu| menu.spot == spot);
    let dragged = Dragged::at(&spot);
    let is_dragged = w.carried.as_ref().is_some_and(|carried| carried.what == dragged);
    let rest = if touch || has_menu { 1.0 } else { 0.0 };

    let (open, middle, asked) = (spot.clone(), spot.clone(), spot.clone());
    let look = wide_button(key.clone(), title, pal, move |w, tx| w.press_line(&open, tx.mods(), tx))
        .role("treeitem")
        .level(level as u32 + 1)
        .a11y_selected(on)
        .on_middle_press(move |w: &mut Window, tx: &mut Tx| w.press_line(&middle, Mods { cmd: true, ..tx.mods() }, tx))
        .on_secondary_press(move |w: &mut Window, at: PointerPress, tx: &mut Tx| {
            w.open_page_menu(asked.clone(), Some([at.x, at.y]));
            tx.animated();
        })
        .hover_group()
        .h(LINE);
    let look = if on || has_menu { look.fill(pal.line) } else { look };
    let look = if on { look.current(Current::Page) } else { look };
    let look = if is_dragged { look.opacity(0.4) } else { look };
    // A finger scrolls the list instead.
    let look = if touch { look } else { look.on_drag(move |w: &mut Window, d, tx| w.drag_page(dragged, d, tx)) };
    let look = match unfolded {
        Some(unfolded) => look.expanded(unfolded).on_key(move |w: &mut Window, ev: &KeyEvent, tx| {
            let unfold = ev.key == Key::Right;
            let used = matches!(ev.key, Key::Left | Key::Right) && unfold != unfolded;
            if used {
                w.fold(group, id, unfold, tx);
            }
            used
        }),
        None => look,
    };

    // The arrow is in the place of the icon.
    let emoji = page_icon(&page.icon, ICON, pal);
    let front = el().size(ICON, ICON).shrink_by(0.0).center();
    let front = match unfolded {
        Some(unfolded) => {
            let (what, arrow) = if unfolded { ("Fold", &icons::UNFOLDED) } else { ("Unfold", &icons::FORWARD) };
            let fold = small(format!("arrow-{key}"), what, arrow, pal, move |w, tx| w.fold(group, id, !unfolded, tx));
            let inset = (ICON - SMALL) / 2.0;
            front
                .child(emoji.group_opacity(if touch { 0.0 } else { 1.0 }, 0.0))
                .child(fold.group_opacity(if touch { 1.0 } else { 0.0 }, 1.0).absolute(inset, inset))
        }
        None => front.child(emoji),
    };
    let renaming = w.sidebar.renaming.as_ref().filter(|renaming| renaming.spot == spot);
    let name = match renaming {
        Some(renaming) => title_field(renaming, pal),
        None => {
            let color = if on { pal.fg } else { pal.muted };
            text(title.to_owned()).font(label(14.0)).color(color).single_line().truncate()
        }
    };
    let menu = spot.clone();
    let more = small(more_key(&spot), "More", &icons::MORE, pal, move |w, tx| {
        w.open_page_menu(menu.clone(), None);
        tx.animated();
    });
    let more = more.has_popup(HasPopup::Menu).expanded(has_menu).group_opacity(rest, 1.0);
    let target = match &w.sidebar.target {
        Some(Target::Before(at)) if *at == spot => Some(drop_bar(left, -GAP / 2.0, pal)),
        Some(Target::After(at)) if *at == spot => Some(drop_bar(left, LINE + GAP / 2.0, pal)),
        Some(Target::Into(at)) if *at == spot => {
            Some(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(5.0).fill(pal.accent.alpha(0.18)).inert())
        }
        _ => None,
    };
    look.child(
        row()
            .w_full()
            .pl(left)
            .pr(4.0)
            .gap(LINE_PAD)
            .center_y()
            .child(front)
            .child(name.grow(1.0).shrink().min_w(0.0))
            .children(renaming.is_none().then_some(more)),
    )
    .children(target)
}

fn title_field(renaming: &Renaming, pal: &Palette) -> El {
    text_input(&renaming.text, label(14.0))
        .key("rename")
        .single_line()
        .label("Name of the page")
        .color(pal.fg)
        .selection_color(pal.select)
        .placeholder("Untitled", pal.faint)
        .on_edit_opt(|w: &mut Window| w.sidebar.renaming.as_mut().map(|renaming| &mut renaming.text))
        .on_input_key(|w: &mut Window, ev: &KeyEvent, tx: &mut Tx| {
            let ends = matches!(ev.key, Key::Enter | Key::Escape);
            if ends {
                w.end_renaming(ev.key == Key::Enter, true, tx);
            }
            ends
        })
        .on_focus_change(|w: &mut Window, on, tx: &mut Tx| {
            if !on {
                w.end_renaming(true, false, tx);
            }
        })
}

/// A button in a line. The keyboard does what it is for on the line itself.
fn small(
    key: String,
    name: &'static str,
    kind: &'static Icon,
    pal: &Palette,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    button(key, name, pal, press)
        .focusable(false)
        .hover_fill(pal.faint.alpha(0.3))
        .size(SMALL, SMALL)
        .shrink_by(0.0)
        .child(icon(kind, 15.0).color(pal.muted))
}

/// The key of a line. A page can be in several, so it is by the way to it.
pub fn line_key((group, path): &Spot) -> String {
    path.pages().fold(format!("line-{}", name(*group)), |key, page| format!("{key}-{page}"))
}

fn more_key(spot: &Spot) -> String {
    format!("more-{}", line_key(spot))
}

// ---- over the window ----

/// What is behind it over a page: a press there puts it away.
pub fn shade() -> El {
    el().key("sidebar-shade")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::srgb(0).alpha(SHADE))
        .on_background_press(Window::toggle_sidebar)
        .fade()
}

/// The menu of a page.
pub fn menu(w: &Window, pal: &Palette) -> Option<El> {
    let Menu { spot, at } = w.sidebar.menu.as_ref()?;
    let page = spot.1.page();
    let item = |name: &'static str, kind: &'static Icon, act: fn(&mut Window, Spot, &mut Tx)| {
        bare_button(format!("menu-{name}"), name, move |w: &mut Window, tx: &mut Tx| {
            if let Some(menu) = w.sidebar.menu.take() {
                tx.animated();
                act(w, menu.spot, tx);
            }
        })
        .role("menuitem")
        .hover_fill(pal.line)
        .w_full()
        .h(LINE)
        .child(
            row()
                .w_full()
                .px(10.0)
                .gap(10.0)
                .center_y()
                .child(icon(kind, ICON).color(pal.muted))
                .child(text(name).font(label(14.0)).color(pal.fg)),
        )
    };
    let (star, kind) = if w.sidebar.is_favorite(page) {
        ("Remove from favorites", &icons::STAR_OFF)
    } else {
        ("Add to favorites", &icons::STAR)
    };
    let can_remove = w.can_remove(spot);
    let list = popup("page-menu", pal)
        .role("menu")
        .label("Page")
        .w(220.0)
        .focus_group()
        .child(item("Duplicate", &icons::COPY, |w, spot, tx| w.duplicate(&spot, tx)))
        .child(item("Rename", &icons::PENCIL, |w, spot, tx| w.start_renaming(spot, tx)))
        .child(
            item("Remove", &icons::TRASH, |w, spot, tx| w.remove(&spot, tx))
                .disabled(!can_remove)
                .opacity(if can_remove { 1.0 } else { 0.4 }),
        )
        .child(item(star, kind, |w, spot, tx| w.toggle_favorite(spot.1.page(), tx)));
    let close = |w: &mut Window| w.sidebar.menu = None;
    let list = close_outside(list, Some(more_key(spot)), close).on_escape(move |w: &mut Window, tx: &mut Tx| {
        close(w);
        tx.animated();
    });
    Some(match at {
        Some([x, y]) => list.anchored_rect([*x, *y, 0.0, 0.0], Side::Bottom, Align::Start, 2.0),
        None => list.anchored(more_key(spot), Side::Bottom, Align::Start, 4.0),
    })
}

/// Says that a page was removed, with a button that brings it back.
pub fn removed(removed: &Removed, width: f32, pal: &Palette) -> El {
    const WIDEST: f32 = 360.0;
    let undo = bare_button("undo-remove", "Undo", Window::undo_remove)
        .hover_fill(pal.line)
        .h(26.0)
        .px(8.0)
        .shrink_by(0.0)
        .child(text("Undo").font(label(14.0)).color(pal.accent));
    let words = text(format!("Removed “{}”", removed.title)).font(label(14.0)).color(pal.fg).single_line().truncate();
    let plate = popup("removed", pal)
        .role("status")
        .max_w(WIDEST)
        .child(row().pl(10.0).gap(12.0).center_y().child(words.shrink().min_w(0.0)).child(undo));
    row().key("removed-place").pin(Some(0.0), None, Some(0.0), Some(24.0)).w(width).justify_center().child(plate)
}
