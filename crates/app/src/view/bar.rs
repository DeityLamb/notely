//! The bar at the top of the desktop app's window, in place of the system's:
//! back and forward, the tabs, and room to drag the window by. The system's
//! own buttons, where it has them, are drawn over its ends.

use rune::{Cx, El, Tx, col, row, text};

use super::head::page_icon;
use crate::icons;
use crate::pages::shown_title;
use crate::tabs::{IN_WINDOW, Tab};
use crate::theme::{Palette, label};
use crate::ui::{Fade, TOOL, Tool, button, tool};
use crate::window::Window;

pub const HEIGHT: f32 = 40.0;
const PAD: f32 = 8.0;
/// Between the tabs, and between the buttons.
const GAP: f32 = 2.0;
/// Room to drag the window by that is always left.
const FREE: f32 = 48.0;

/// Widest a tab is, narrowest with its title, and as just an icon.
const WIDEST: f32 = 220.0;
const NARROWEST: f32 = 76.0;
const SMALL: f32 = 38.0;
const TAB_HEIGHT: f32 = 30.0;
const CLOSE_SIZE: f32 = 20.0;
/// How much of its title a small tab without an icon shows.
const LETTERS: usize = 3;

const BACK: Tool = Tool::new("Back", &["Alt", "←"], &icons::BACK);
const FORWARD: Tool = Tool::new("Forward", &["Alt", "→"], &icons::FORWARD);
const NEW: Tool = Tool::new("New tab", &["Ctrl", "T"], &icons::PLUS);

/// How wide the shown tab is and the others are, for `n` of them in `room`.
/// They get narrower together, then all but the shown one become icons, then
/// that too. After that they scroll.
fn widths(room: f32, n: usize) -> (f32, f32) {
    let others = (n - 1) as f32;
    let each = (room - others * GAP) / n as f32;
    if each >= NARROWEST {
        return (each.min(WIDEST), each.min(WIDEST));
    }
    let left = room - others * (SMALL + GAP);
    (if left >= NARROWEST { left.min(WIDEST) } else { SMALL }, SMALL)
}

/// The bar over a page this wide, with `left` for what is over its beginning.
/// Nothing in a browser: it has a bar of its own.
pub fn bar(w: &Window, width: f32, left: f32, cx: &mut Cx<Window>, pal: &Palette) -> Option<El> {
    if !IN_WINDOW {
        return None;
    }
    cx.caption_color(pal.fg);
    let trailing = cx.chrome_insets().trailing;
    let taken = left + trailing + 4.0 * PAD + 3.0 * TOOL + GAP + FREE;
    let room = (width - taken).max(SMALL);

    let tabs = w.tabs.all();
    let (shown, other) = widths(room, tabs.len());
    let all = shown + (tabs.len() - 1) as f32 * (other + GAP);
    let list = row().gap(GAP).center_y().children(tabs.iter().map(|one| {
        let on = one.id == w.tabs.shown().id;
        tab(one, on, if on { shown } else { other }, pal)
    }));
    let strip = col()
        .key("tabs")
        .role("tablist")
        .label("Tabs")
        .w(all.min(room))
        .shrink_by(0.0)
        .scroll_x()
        .scroll_x_wheel(true)
        .scroll_edge_fade(16.0)
        .child(list);

    // As grey as the titles of the tabs beside it.
    let grey = Palette { fg: pal.muted, ..*pal };
    let step = |kind: &Tool, forward: bool| {
        let can = w.tabs.shown().can_go(forward);
        tool(kind, false, pal, move |w, tx| w.step(forward, tx)).disabled(!can).opacity(if can { 1.0 } else { 0.35 })
    };
    let bar = row()
        .key("bar")
        .role("banner")
        .w_full()
        .h(HEIGHT)
        .shrink_by(0.0)
        .pl(left + PAD)
        .pr(trailing + PAD)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.line)
        .window_drag()
        .child(row().gap(GAP).child(step(&BACK, false)).child(step(&FORWARD, true)))
        .child(strip.ml(PAD))
        .child(tool(&NEW, false, &grey, Window::search_for_tab).ml(PAD / 2.0));
    Some(bar)
}

fn tab(tab: &Tab, on: bool, width: f32, pal: &Palette) -> El {
    let id = tab.id;
    let title = shown_title(&tab.page);
    let small = width <= SMALL;
    let emoji = &tab.page.icon;
    let words = |words: String| text(words).font(label(13.5)).color(if on { pal.fg } else { pal.muted }).single_line();

    let look = button(tab_key(id), title, pal, move |w, tx| w.show_tab(id, tx))
        .role("tab")
        .checked(on)
        .w(width)
        .h(TAB_HEIGHT)
        .shrink_by(0.0)
        .radius(6.0)
        .hover_group()
        .on_middle_press(move |w: &mut Window, tx: &mut Tx| w.close_tab(id, tx))
        .fade();
    let look = if on { look.fill(pal.code_bg).hover_fill(pal.code_bg) } else { look };
    let icon = (!emoji.is_empty()).then(|| page_icon(emoji, 16.0, pal).shrink_by(0.0));
    if small {
        return look.child(icon.unwrap_or_else(|| words(title.chars().take(LETTERS).collect())));
    }

    // Over the end of the title, while the mouse is there. The keyboard has
    // Ctrl+W, and would come to a button that is not seen.
    let close = button(format!("close-tab{id}"), "Close tab", pal, move |w, tx| w.close_tab(id, tx))
        .focusable(false)
        .size(CLOSE_SIZE, CLOSE_SIZE)
        .fill(if on { pal.code_bg } else { pal.line })
        .group_opacity(0.0, 1.0)
        .absolute(width - CLOSE_SIZE - 5.0, 0.0)
        .child(rune::icon(&icons::CLOSE, 14.0).color(pal.muted));
    let name = words(title.to_owned()).truncate().grow(1.0).shrink().min_w(0.0);
    let line = row().w_full().h(CLOSE_SIZE).px(10.0).gap(7.0).center_y().children(icon).child(name);
    look.child(line.child(close))
}

/// The key of a tab, to scroll to.
pub fn tab_key(id: u32) -> String {
    format!("tab{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_get_narrower_then_small() {
        assert_eq!(widths(1000.0, 1), (WIDEST, WIDEST));
        assert_eq!(widths(1000.0, 3), (WIDEST, WIDEST));
        let (shown, other) = widths(1000.0, 8);
        assert!(shown == other && (NARROWEST..WIDEST).contains(&other), "they share the room: {other}");
        assert_eq!(widths(1000.0, 15), (WIDEST, SMALL), "all but the shown one");
        let (shown, other) = widths(1000.0, 23);
        assert!((NARROWEST..WIDEST).contains(&shown) && other == SMALL, "which gets the rest: {shown}");
        assert_eq!(widths(1000.0, 40), (SMALL, SMALL));
        for n in 1..=24 {
            let (shown, other) = widths(1000.0, n);
            assert!(shown + (n - 1) as f32 * (other + GAP) <= 1000.0, "{n} fit");
        }
    }
}
