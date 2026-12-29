//! How the page peeked at is framed: over the right half of the other page or
//! over its middle, under a bar with its buttons.

use rune::{Color, Edge, El, Tx, el, row};

use super::head::path;
use crate::doc::Doc;
use crate::icons;
use crate::pages::shown_title;
use crate::theme::Palette;
use crate::ui::{Fade, Slide, TOOL, Tool, tool};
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
const SIDE: Tool = Tool::new("Side peek", &[], &icons::SIDE_PEEK);
const CENTER: Tool = Tool::new("Center peek", &[], &icons::CENTER_PEEK);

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

/// Where the other page is: right of the sidebar, below the bar.
#[derive(Clone, Copy)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// The place of the page peeked at.
pub struct Place {
    kind: Kind,
    area: Area,
    left: f32,
    top: f32,
    pub width: f32,
    height: f32,
}

impl Place {
    /// Whether nothing can be done with the other page meanwhile.
    pub fn is_modal(&self) -> bool {
        self.kind != Kind::Half
    }
}

pub fn place(mode: Mode, area: Area) -> Place {
    let (kind, width, around) = match mode {
        _ if area.width < 2.0 * NARROWEST => (Kind::Whole, area.width, 0.0),
        Mode::Side => (Kind::Half, (area.width / 2.0).round(), 0.0),
        Mode::Center => (Kind::Middle, (area.width - 2.0 * AROUND).min(WIDEST), AROUND),
    };
    let free = area.width - width;
    let left = area.left + if kind == Kind::Middle { (free / 2.0).round() } else { free };
    Place { kind, area, left, top: area.top + around, width, height: area.height - 2.0 * around }
}

/// Puts `page` into its place, over what darkens the other one if anything
/// does. It is the same element in every place, so it moves between them.
pub fn frame(doc: &Doc, page: El, place: &Place, pal: &Palette) -> Vec<El> {
    let page = page
        .role("complementary")
        .label(format!("{}, peek", shown_title(doc.ed.page())))
        .absolute(place.left, place.top)
        .h(place.height);
    match place.kind {
        Kind::Half => vec![page.border_sides([0.0, 0.0, 0.0, 1.0], pal.line).slide(Edge::Trailing)],
        Kind::Middle => {
            let shade = el()
                .key("peek-shade")
                .absolute(place.area.left, place.area.top)
                .size(place.area.width, place.area.height)
                .fill(Color::srgb(0).alpha(SHADE))
                .on_background_press(close)
                .fade();
            vec![shade, page.clip_rounded(10.0).border(1.0, pal.line).fade()]
        }
        Kind::Whole => vec![page.slide(Edge::Trailing)],
    }
}

fn close(w: &mut Window, tx: &mut Tx) {
    w.ask(Ask::Close, tx);
}

/// The buttons, and after going on from what was peeked at, the way back.
pub fn bar(w: &Window, doc: &Doc, place: &Place, pal: &Palette) -> El {
    let full_tab = |w: &mut Window, tx: &mut Tx| w.ask(Ask::FullTab(tx.mods().shift), tx);
    let full = move |w: &mut Window, tx: &mut Tx| if tx.mods().cmd { full_tab(w, tx) } else { w.ask(Ask::Full, tx) };
    // In the middle, a press around it closes it.
    let close_tool = match place.kind {
        Kind::Half => Some(&CLOSE_SIDE),
        Kind::Middle => None,
        Kind::Whole => Some(&CLOSE),
    };
    let other = match w.mode {
        Mode::Side => &CENTER,
        Mode::Center => &SIDE,
    };
    // One button, whatever it is for: the keyboard stays on it.
    let switch = (place.kind != Kind::Whole).then(|| tool(other, false, pal, Window::switch_mode).key("peek-mode"));
    let buttons = close_tool.map(|kind| tool(kind, false, pal, close).fade()).into_iter();
    let buttons = buttons.chain([tool(&FULL, false, pal, full).on_middle_press(full_tab)]).chain(switch);
    let taken = 3.0 * TOOL + 24.0;
    let way = doc.pages.path.parent().map(|_| path(doc, place.width - taken, 0.0, pal));
    row().key("peek-bar").w_full().h(BAR).shrink_by(0.0).px(8.0).gap(2.0).center_y().children(buttons).children(way)
}
