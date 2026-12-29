//! Formulas, typeset as large as fits.

use notely_core::Kind;
use rune::{Cursor, El, col, el, text};

use super::code::{CODE_RADIUS, plate};
use crate::doc::Doc;
use crate::math;
use crate::theme::{self, BODY, Palette, label};

/// Font size of formulas, as KaTeX sets them beside body text, and the
/// space above and below one.
pub const MATH_SIZE: f32 = BODY * 1.21;
const MATH_PAD: f32 = 10.0;
/// Tallest a formula is drawn; taller ones, and ones wider than the column,
/// are drawn smaller.
const MATH_MAX_HEIGHT: f32 = 800.0;

pub fn formula(s: &Doc, i: usize, width: f32, scale: f32, pal: &Palette) -> El {
    let id = s.ed.blocks()[i].id;
    let open = s.pane.on(move |s, tx| {
        if let Some(i) = s.index(id) {
            s.open_math(i, tx);
        }
    });
    let edited = s.math.as_ref().is_some_and(|m| m.block == id);
    let (look, name) = typeset(s.shown_tex(i), edited, width, scale, pal);
    look.key(format!("b{id}"))
        .role("img")
        .label(name)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .cursor(Cursor::Pointer)
        .on_background_press(open)
}

/// How a formula looks in this width, and what a screen reader calls it.
pub fn typeset(tex: &str, edited: bool, width: f32, scale: f32, pal: &Palette) -> (El, String) {
    let tinted = pal.code_bg.alpha(0.6);
    if tex.trim().is_empty() {
        let hint = text("Add a TeX equation").font(label(14.0)).color(pal.muted);
        let look = plate(pal).h(48.0).py(0.0).justify_center().child(hint);
        return (look, "Empty equation".to_owned());
    }
    match math::measure(tex, MATH_SIZE) {
        Ok((w, h)) => {
            let size = MATH_SIZE * (width / w).min(MATH_MAX_HEIGHT / h).min(1.0);
            let rgb =
                u32::from_str_radix(pal.fg.hex().trim_start_matches('#').get(..6).unwrap_or("0"), 16).unwrap_or(0);
            let drawn = math::image(tex, size, scale, rgb).map(|image| {
                let (w, h) = image.size;
                el().size(w, h).shrink_by(0.0).pixels(&image.pixels).my(-image.pad)
            });
            let look = col()
                .py(MATH_PAD)
                .items_center()
                .radius(CODE_RADIUS)
                .hover_fill(tinted)
                .fill(if edited { tinted } else { tinted.alpha(0.0) })
                .children(drawn);
            (look, format!("Equation: {tex}"))
        }
        // Its TeX, with a line below saying what is wrong with it.
        Err(error) => {
            let look = plate(pal)
                .gap(6.0)
                .child(text(tex.to_owned()).font(theme::style(Kind::Math)).color(pal.fg).w_full())
                .child(text(error).font(label(12.5)).color(pal.code_fg).w_full());
            (look, format!("Invalid equation: {tex}"))
        }
    }
}
