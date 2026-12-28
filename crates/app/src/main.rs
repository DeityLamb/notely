//! The app, drawn with Rune: a native window, and the same code on a canvas
//! in the browser, with the page's headings, lists and links in the DOM for
//! screen readers. It only turns input into `notely_core::Editor` commands
//! and shows the result; the document, editing rules, undo and Markdown all
//! live in the core crate.

mod colors;
mod doc;
mod emoji;
mod icons;
mod math;
mod pages;
mod popups;
#[cfg(feature = "probe")]
mod probe;
mod storage;
mod theme;
mod ui;
mod view;

use doc::Doc;
use rune::{App, AppSpec};

fn app(init: fn() -> Doc) -> App<Doc> {
    let spec = AppSpec {
        min_size: Some((360.0, 240.0)),
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        poll: Some(Doc::poll),
        ..AppSpec::new("Notely", (900.0, 700.0), init, view::view)
    };
    App::new(spec)
        .app_id("notely")
        .on_url_change(Doc::address_changed)
        .on_quit(|s, _| s.save())
        .on_close(|s, _| s.save())
        .on_visibility(|s, shown, _| {
            if !shown {
                s.save();
            }
        })
}

fn main() {
    app(Doc::load).run();
}

#[cfg(not(target_arch = "wasm32"))]
fn log(msg: &str) {
    eprintln!("{msg}");
}

#[cfg(target_arch = "wasm32")]
fn log(msg: &str) {
    web_sys::console::error_1(&msg.into());
}
