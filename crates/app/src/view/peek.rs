//! How the page peeked at is framed: over the right half of the other page or
//! over its middle, under a bar with its buttons.

use rune::{Align, Color, El, HasPopup, Side, Tx, el, icon, row, text};

use super::head::path;
use crate::doc::Doc;
use crate::icons;
use crate::pages::shown_title;
use crate::theme::{Palette, label};
use crate::ui::{Fade, Slide, TOOL, Tool, button, close_outside, popup, tool};
use crate::window::{Ask, Mode, Window};

/// Narrowest a page is over half of another one. In a window too narrow for
/// that it covers the other one.
const NARROWEST: f32 = 420.0;
/// Widest a page is in the middle of the window, and the space around it.
const WIDEST: f32 = 860.0;
const AROUND: f32 = 48.0;
/// Height of the bar with the buttons.
const BAR: f32 = 40.0;
/// How dark it gets around a page in the middle.
const SHADE: f32 = 0.4;

const CLOSE: Tool = Tool::new("Close", &["Esc"], &icons::CLOSE);
const CLOSE_SIDE: Tool = Tool::new("Close", &["Esc"], &icons::CLOSE_SIDE);
const FULL: Tool = Tool::new("Open in full page", &["Ctrl", "Enter"], &icons::EXPAND);
/// The key of the button that opens the menu with the modes.
const MODE: &str = "peek-mode";

/// What the page peeked at covers of the other one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Its right half. The other one can still be used.
    Half,
    /// Its middle, with what is around darkened.
    Middle,
    /// All of it: the window is too narrow for more.
    Whole,
}

/// The place of the page peeked at.
pub struct Place {
    kind: Kind,
    left: f32,
    pub width: f32,
    height: f32,
}

impl Place {
    /// Whether nothing can be done with the other page meanwhile.
    pub fn is_modal(&self) -> bool {
        self.kind != Kind::Half
    }
}

pub fn place(mode: Mode, (window, height): (f32, f32)) -> Place {
    let (kind, width) = match mode {
        _ if window < 2.0 * NARROWEST => (Kind::Whole, window),
        Mode::Side => (Kind::Half, (window / 2.0).round()),
        Mode::Center => (Kind::Middle, (window - 2.0 * AROUND).min(WIDEST)),
    };
    let height = if kind == Kind::Middle { height - 2.0 * AROUND } else { height };
    Place { kind, left: ((window - width) / 2.0).round(), width, height }
}

/// Puts `page` into its place.
pub fn frame(doc: &Doc, page: El, place: &Place, pal: &Palette) -> El {
    let page = page.role("complementary").label(format!("{}, peek", shown_title(doc.ed.page())));
    match place.kind {
        Kind::Half => {
            page.border_sides([0.0, 0.0, 0.0, 1.0], pal.line).pin(None, Some(0.0), Some(0.0), Some(0.0)).slide()
        }
        Kind::Middle => {
            let whole = || el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
            let shade = whole().fill(Color::srgb(0).alpha(SHADE)).on_background_press(close);
            let page = page.h(place.height).clip_rounded(10.0).border(1.0, pal.line);
            whole().key("peek-frame").fade().child(shade).child(page.absolute(place.left, AROUND))
        }
        Kind::Whole => page.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).slide(),
    }
}

fn close(w: &mut Window, tx: &mut Tx) {
    w.ask(Ask::Close, tx);
}

/// The buttons, and the way within what was peeked at.
pub fn bar(w: &Window, doc: &Doc, place: &Place, pal: &Palette) -> El {
    let full = |w: &mut Window, tx: &mut Tx| w.ask(Ask::Full, tx);
    let mode = button(MODE, "Peek mode", pal, |w, _| w.choosing_mode = !w.choosing_mode)
        .size(TOOL, TOOL)
        .has_popup(HasPopup::Menu)
        .expanded(w.choosing_mode)
        .child(icon(mode_icon(w.mode), 16.0).color(pal.fg));
    // In the middle, a press around it closes it.
    let close_tool = match place.kind {
        Kind::Half => Some(&CLOSE_SIDE),
        Kind::Middle => None,
        Kind::Whole => Some(&CLOSE),
    };
    let buttons = close_tool.map(|kind| tool(kind, false, pal, close)).into_iter();
    let buttons = buttons.chain([tool(&FULL, false, pal, full), mode]);
    let taken = 3.0 * TOOL + 24.0;
    row().key("peek-bar").w_full().h(BAR).shrink_by(0.0).px(8.0).gap(2.0).center_y().children(buttons).children(path(
        doc,
        place.width - taken,
        pal,
    ))
}

fn mode_icon(mode: Mode) -> &'static rune::Icon {
    match mode {
        Mode::Side => &icons::SIDE_PEEK,
        Mode::Center => &icons::CENTER_PEEK,
    }
}

/// The menu of ways to look at the page.
pub fn modes(w: &Window, pal: &Palette) -> Option<El> {
    if !w.choosing_mode {
        return None;
    }
    let line =
        |key: &str, name: &'static str, icon_: &'static rune::Icon, on: bool, press: fn(&mut Window, &mut Tx)| {
            let tick = on.then(|| icon(&icons::TICK, 13.0).color(pal.muted));
            let label = row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(icon(icon_, 16.0).color(pal.muted))
                .child(text(name).font(label(14.0)).color(pal.fg))
                .child(el().grow(1.0))
                .children(tick);
            button(key, name, pal, press).role("menuitemradio").checked(on).w_full().h(30.0).px(10.0).child(label)
        };
    let menu = popup("peek-modes", pal)
        .role("menu")
        .label("Peek mode")
        .w(190.0)
        .focus_group()
        .child(line("mode-side", "Side peek", &icons::SIDE_PEEK, w.mode == Mode::Side, |w, tx| {
            w.set_mode(Mode::Side, tx);
        }))
        .child(line("mode-center", "Center peek", &icons::CENTER_PEEK, w.mode == Mode::Center, |w, tx| {
            w.set_mode(Mode::Center, tx);
        }))
        .child(line("mode-full", "Full page", &icons::FULL_PAGE, false, |w, tx| w.ask(Ask::Full, tx)));
    let close = |w: &mut Window| w.choosing_mode = false;
    Some(
        close_outside(menu, Some(MODE.to_owned()), close)
            .on_escape(move |w: &mut Window, _: &mut Tx| close(w))
            .anchored(MODE, Side::Bottom, Align::Start, 6.0),
    )
}
