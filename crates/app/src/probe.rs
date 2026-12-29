//! What the browser tests read (`tests/browser.mjs`): the blocks, and what
//! is selected, in `window.__notely`, and the same of the page peeked at.

use crate::doc::Doc;
use crate::window::Window;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "export function report_js(s) { window.__notely = JSON.parse(s); }")]
extern "C" {
    fn report_js(s: &str);
}

pub fn report(window: &Window) {
    let peek = window.peek.as_ref().map_or_else(|| "null".to_owned(), state);
    let json = state(&window.page).trim_end_matches('}').to_owned() + &format!(",\"peek\":{peek}}}");
    #[cfg(target_arch = "wasm32")]
    report_js(&json);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = json;
}

fn state(s: &Doc) -> String {
    let blocks: Vec<String> =
        s.ed.blocks().iter().map(|b| format!("{:?}|{}|{}", b.kind, b.indent, b.text.as_str())).collect();
    let sel = s.ed.selection();
    let mode = match (s.picked, s.math.is_some(), s.live) {
        (Some((a, b)), ..) => format!("blocks {a} {b}"),
        (_, true, _) => "math".to_owned(),
        _ if s.across().is_some() => "across".to_owned(),
        (_, _, Some(_)) => "text".to_owned(),
        _ => "none".to_owned(),
    };
    let ends = format!("{}:{} {}:{}", sel.anchor.block, sel.anchor.offset, sel.focus.block, sel.focus.offset);
    format!("{{\"blocks\":{},\"mode\":{mode:?},\"sel\":{ends:?},\"title\":{}}}", list(&blocks), quote(&s.title.text))
}

fn list(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|s| quote(s)).collect::<Vec<_>>().join(","))
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if u32::from(c) < 32 => out += &format!("\\u{:04x}", u32::from(c)),
            c => out.push(c),
        }
    }
    out + "\""
}
