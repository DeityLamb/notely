//! How the window looks: the page, and the one peeked at over it. Each part of
//! a page has a file in `view/`.

mod bar;
mod blocks;
mod code;
mod drags;
mod formula;
mod head;
mod peek;
mod picture;
mod search;
mod side;

use rune::{Color, Cx, El, HelpLook, Side, Transition, col, el, row, text_input};

pub use bar::{HEIGHT as BAR, tab_key};
pub use formula::MATH_SIZE;
pub use search::{hit_key, shown_key};
pub use side::{LIST as SIDEBAR_LIST, group_key, line_key};

use crate::doc::Doc;
use crate::emoji;
use crate::popups::{self, Picker};
use crate::theme::{Palette, label};
use crate::ui::{Scroll, TOOL};
use crate::window::Window;
use blocks::document;
use head::{PATH_HEIGHT, PATH_PAD, covers, head, path};
use peek::Area;

/// Widest the text column is, and the space beside it; the left one holds
/// the block handles.
pub const WIDTH: f32 = 700.0;
pub const MARGIN: f32 = 52.0;

pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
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

    let (window, height) = cx.window_size();
    let touch = cx.hover_none();
    let over_page = side::is_over(window);
    w.sidebar.narrow.set(over_page);
    let sidebar = w.sidebar.is_shown().then(|| side::side(w, height, touch, pal));
    let (docked, drawer) = if over_page { (None, sidebar) } else { (sidebar, None) };
    // Its button is always in the corner of the window, over what is there.
    let corner = cx.chrome_insets().leading + PATH_PAD;
    let toggle = side::toggle(w, pal).absolute(corner, (PATH_HEIGHT - TOOL) / 2.0);
    let room = if docked.is_some() { 0.0 } else { corner + TOOL };

    let left = if docked.is_some() { side::WIDTH } else { 0.0 };
    let bar = bar::bar(w, window - left, room, cx, pal);
    let (top, room) = if bar.is_some() { (BAR, 0.0) } else { (0.0, room - if room > 0.0 { PATH_PAD } else { 0.0 }) };
    let area = Area { left, top, width: window - left, height: height - top };
    let peek = w.peek.as_ref().map(|doc| (doc, peek::place(w.mode, area)));
    let main = editor(&w.page, area.width, path(&w.page, area.width, room, pal), cx, pal).h(area.height);
    // Under another page it is only a picture.
    let main = if peek.as_ref().is_some_and(|(_, place)| place.is_modal()) { main.inert() } else { main };
    let content = col().key("content").w(area.width).h(height).shrink_by(0.0).children(bar).child(main);
    // The button is over the sidebar in either place, but under a page that
    // covers the one it is beside.
    let (toggle, last) = if drawer.is_some() { (None, Some(toggle)) } else { (Some(toggle), None) };
    let mut body = row().key("body").w_full().h(height).children(docked).child(content).children(toggle);
    if let Some((doc, place)) = &peek {
        let page = editor(doc, place.width, peek::bar(w, doc, place, pal), cx, pal);
        body = body.children(peek::frame(doc, page, place, pal));
    }
    if let Some(sidebar) = drawer {
        body = body.child(side::shade()).child(sidebar.absolute(0.0, 0.0)).children(last);
    }
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(pal.bg)
        .on_any_press(|w: &mut Window, _, p, tx| w.docs().for_each(|s| s.pressed(p.window_x, p.window_y, tx)))
        .on_touch(|w: &mut Window, _, tx| {
            w.docs().for_each(|s| s.touch = true);
            tx.live_only();
            false
        })
        .on_pointer_move_local(|w: &mut Window, p, tx| {
            // Typing hides the block handles until the mouse moves.
            let typing = w.docs().fold(false, |typing, s| {
                s.pointer = [p.window_x, p.window_y];
                std::mem::take(&mut s.typing) || typing
            });
            if !typing {
                tx.live_only();
            }
        })
        .on_button(|w: &mut Window, button, tx| w.mouse_button(button, tx))
        .child(body);
    for doc in std::iter::once(&w.page).chain(&w.peek) {
        root = root.children(over(doc, cx, pal));
    }
    let removed = w.removed.as_ref().map(|removed| side::removed(removed, window, pal));
    let search = w.search.as_ref().map(|found| search::dialog(found, (window, height), cx, pal));
    root.children(side::menu(w, pal))
        .children(removed)
        .children(drags::page_ghost(w, pal))
        .children(search.into_iter().flatten())
}

/// A page with everything that is part of it, `width` wide, under a bar that
/// stays when it is scrolled.
fn editor(s: &Doc, width: f32, bar: El, cx: &mut Cx<Window>, pal: &Palette) -> El {
    let pane = s.pane;
    let page =
        col().key(s.key_of("page")).w_full().min_h_frac(1.0).child(head(s, pal)).child(document(s, width, cx, pal));
    let scroll = col()
        .key(s.key_of("scroll"))
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scrolls()
        .scroll_padding(32.0)
        .on_layout_tx(move |w: &mut Window, rect, tx| {
            pane.run(w, tx, |s, _| s.viewport = rect);
            tx.live_only();
        })
        .on_scroll_offset_state(move |w: &mut Window, to, tx| {
            pane.run(w, tx, |s, _| s.scrolled(to.offset[1]));
            tx.live_only();
        })
        .child(page);
    col()
        .key(s.key_of("editor"))
        .w(width)
        .shrink_by(0.0)
        .h_full()
        .fill(pal.bg)
        // Behind everything in it: a press on nothing does not get to the
        // page under this one.
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).on_background_press(|_: &mut Window| {}))
        .child(bar)
        .child(scroll)
        .children(held(s))
}

/// What a page shows over the window.
fn over(s: &Doc, cx: &mut Cx<Window>, pal: &Palette) -> Vec<El> {
    let page = s.ed.page();
    let picker = match s.picker {
        Some(Picker::Icon) if !page.icon.is_empty() => Some(emoji::picker::show(s, pal)),
        Some(Picker::Cover) if !page.cover.is_empty() => Some(covers(s, pal)),
        _ => None,
    };
    let colors = (s.colors.open && s.ed.has_rich_selection()).then(|| crate::colors::picker(s, pal));
    let all = [
        popups::toolbar(s, cx, pal),
        popups::slash_menu(s, cx, pal),
        popups::link_popup(s, pal),
        popups::language_menu(s, pal),
        popups::math_editor(s, pal),
        colors,
        picker,
        drags::marquee(s, pal),
        drags::blocks_ghost(s, cx.env().scale, pal),
    ];
    all.into_iter().flatten().collect()
}

/// The invisible field that has the keyboard while no block has one.
fn held(s: &Doc) -> Option<El> {
    if s.picked.is_none() && s.across().is_none() {
        return None;
    }
    // Not `opacity(0.0)`: Rune gives no focus to what isn't shown.
    let pane = s.pane;
    let field = text_input(&s.held, label(14.0))
        .key(s.key_of("held"))
        .label("Selected text")
        .absolute(0.0, 0.0)
        .w(1.0)
        .h(1.0)
        .color(Color::TRANSPARENT)
        .caret(Color::TRANSPARENT, Color::TRANSPARENT)
        .return_inserts_newline(true)
        .without_field_menu()
        .on_edit_opt(pane.text(|s| Some(&mut s.held)))
        .on_input_change(pane.on(Doc::held_typed))
        .on_input_key(pane.on_with(Doc::held_key))
        .on_input_paste(pane.on_with(Doc::paste))
        .on_input_copy(move |w: &mut Window, _, _| pane.doc(w).and_then(Doc::copy));
    Some(field)
}

#[cfg(test)]
mod tests {
    use notely_core::PageId;
    use rune::{Env, Runtime, Tx};

    use super::*;
    use crate::pages::Path;
    use crate::sidebar::Group;
    use crate::tabs::Tabs;
    use crate::window::{Ask, Mode};

    /// What Rune finds wrong with the elements it is given, which it only
    /// writes to the terminal otherwise.
    #[test]
    fn rune_has_no_warnings() {
        // A new user's page: it has an icon, a cover and blocks of all kinds.
        let window = Window::new(Tabs::new(Path::to(PageId::FIRST)));
        let mut app = Runtime::new(window, view, (900.0, 700.0), Env::default());
        app.enable_key_warnings();
        let mut time = 0.0;
        let mut check = |change: &dyn Fn(&mut Window, &mut Tx), what: &str| {
            app.update(change);
            // What opens is measured in one frame and drawn in the next.
            for _ in 0..3 {
                time += 0.1;
                app.frame(time);
                assert_eq!(app.key_warnings(), Some(&[][..]), "{what}");
            }
        };
        check(&|_, _| {}, "the page");
        check(&|w, tx| emoji::picker::toggle(&mut w.page, tx), "the emoji picker");
        check(&|w, _| w.page.picker = Some(Picker::Cover), "the covers");
        check(&|w, tx| w.ask(Ask::Peek(PageId(1)), tx), "a page over half of it");
        check(&|w, _| w.mode = Mode::Center, "a page over its middle");
        check(&|w, tx| w.ask(Ask::Close, tx), "the page again");
        check(&Window::toggle_sidebar, "the sidebar");
        let home = (Group::Pages, Path::to(PageId::FIRST));
        let line = home.clone();
        check(&|w, _| w.open_page_menu(line.clone(), None), "the menu of a page");
        let line = home.clone();
        check(&|w, tx| w.start_renaming(line.clone(), tx), "a page that is renamed");
        check(&|w, tx| w.duplicate(&home, tx), "a copy");
        check(&|w, tx| w.toggle_favorite(PageId::FIRST, tx), "a favorite");
        check(&|w, tx| w.remove(&home, tx), "a page removed");
        check(&Window::toggle_search, "the search");
        check(&Window::toggle_preview, "without a preview");
        check(&Window::toggle_search, "and none");
        let new_tab = |w: &mut Window, tx: &mut Tx| w.open_tab(crate::pages::home(), true, tx);
        check(&|w, tx| (0..3).for_each(|_| new_tab(w, tx)), "some tabs");
        check(&|w, tx| (0..60).for_each(|_| new_tab(w, tx)), "too many of them");
    }
}
