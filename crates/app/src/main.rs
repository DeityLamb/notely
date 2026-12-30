//! The app, drawn with Rune: a native window, and the same code on a canvas
//! in the browser, with the page's headings, lists and links in the DOM for
//! screen readers. It only turns input into `notely_core::Editor` commands
//! and shows the result; the document, editing rules, undo and Markdown all
//! live in the core crate.

mod colors;
mod doc;
mod emoji;
mod icons;
mod manage;
mod math;
mod moves;
mod pages;
mod popups;
#[cfg(feature = "probe")]
mod probe;
mod search;
mod sidebar;
mod storage;
mod tabs;
mod theme;
mod ui;
mod view;
mod window;

use rune::{App, AppSpec, Titlebar};
use window::Window;

fn app(init: fn() -> Window) -> App<Window> {
    let spec = AppSpec {
        min_size: Some((360.0, 240.0)),
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        poll: Some(Window::poll),
        on_key: Some(Window::key),
        ..AppSpec::new("Notely", (900.0, 700.0), init, view::view)
    };
    App::new(spec)
        .app_id("notely")
        .on_url_change(Window::address_changed)
        .on_quit(|w, _| w.save())
        .on_close(|w, _| w.save())
        .on_focus(Window::focus)
        .titlebar(Titlebar::new(view::BAR).own_frame(true))
        .on_visibility(|w, shown, _| {
            if !shown {
                w.save();
            }
        })
}

fn main() {
    app(Window::load).run();
}

#[cfg(not(target_arch = "wasm32"))]
fn log(msg: &str) {
    eprintln!("{msg}");
}

#[cfg(target_arch = "wasm32")]
fn log(msg: &str) {
    web_sys::console::error_1(&msg.into());
}
