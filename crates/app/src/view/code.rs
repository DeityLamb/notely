//! Code blocks: the text on a plate, with the language and other options.

use notely_core::Block;
use notely_core::highlight::{self, LANGUAGES};
use rune::{El, col, icon, row, text};

use super::blocks::{HANDLE_HEIGHT, lines};
use crate::doc::{Copied, Doc};
use crate::icons;
use crate::popups;
use crate::theme::{Palette, label};
use crate::ui::button;

pub const CODE_PAD: (f32, f32) = (18.0, 14.0);
pub const CODE_RADIUS: f32 = 6.0;

/// What a code block's language button says: the language it is set to, or
/// the one its text is guessed to be in.
fn language_name(b: &Block) -> &'static str {
    match LANGUAGES.get(usize::from(b.lang)) {
        Some(language) if b.lang != 0 => language.name,
        _ => highlight::detected(b.text.as_str()),
    }
}

/// What the text of a code block is on.
pub fn plate(pal: &Palette) -> El {
    col().px(CODE_PAD.0).py(CODE_PAD.1).radius(CODE_RADIUS).fill(pal.code_bg)
}

pub fn code(s: &Doc, i: usize, pal: &Palette) -> El {
    let pane = s.pane;
    let b = &s.ed.blocks()[i];
    let id = b.id;
    let text_ = lines(s, i, pal);
    let text_ = if b.nowrap { col().key(format!("s{id}")).w_full().scroll_x().child(text_) } else { text_ };
    let toggle = pane.on(move |s, tx| s.toggle_languages(id, tx));
    let language = button(popups::language_key(id), "Language", pal, toggle)
        .h(HANDLE_HEIGHT)
        .px(8.0)
        .a11y_value(language_name(b))
        .child(text(language_name(b)).font(label(12.0)).color(pal.muted));
    let toggle = pane.on(move |s, _| {
        if let Some(i) = s.index(id) {
            s.ed.toggle_wrap(i);
        }
    });
    let wrap = button(format!("wrap{id}"), "Wrap lines", pal, toggle);
    // Lit while lines are wrapped.
    let wrap = wrap.size(26.0, HANDLE_HEIGHT).checked(!b.nowrap).child(icon(&icons::WRAP, 14.0).color(if b.nowrap {
        pal.faint
    } else {
        pal.fg
    }));
    let copied = matches!(s.copied, Some((Copied::Code(block), _)) if block == id);
    let copy = pane.on(move |s, tx| {
        if let Some(i) = s.index(id) {
            tx.copy(s.ed.blocks()[i].text.as_str());
            s.copied(Copied::Code(id), tx);
        }
    });
    let copy = button(format!("copy{id}"), if copied { "Copied" } else { "Copy code" }, pal, copy);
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
    plate(pal)
        .key(format!("b{id}"))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .role("group")
        .label("Code")
        .hover_group()
        .child(text_)
        .child(options)
}
