//! Formulas, typeset as large as fits.

use notely_core::Kind;
use rune::{Cursor, El, col, el, text};

use super::code::{CODE_PAD, CODE_RADIUS};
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
    let b = &s.ed.blocks()[i];
    let id = b.id;
    let tex = s.shown_tex(i);
    let open = s.pane.on(move |s, tx| {
        if let Some(i) = s.index(id) {
            s.open_math(i, tx);
        }
    });
    let edited = s.math.as_ref().is_some_and(|m| m.block == id);
    let plate = pal.code_bg.alpha(0.6);
    let body = col()
        .key(format!("b{id}"))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .radius(CODE_RADIUS)
        .cursor(Cursor::Pointer)
        .on_background_press(open);
    if tex.trim().is_empty() {
        let hint = text("Add a TeX equation").font(label(14.0)).color(pal.muted);
        body.role("img").label("Empty equation").h(48.0).px(CODE_PAD.0).justify_center().fill(pal.code_bg).child(hint)
    } else {
        match math::measure(tex, MATH_SIZE) {
            Ok((w, h)) => {
                let size = MATH_SIZE * (width / w).min(MATH_MAX_HEIGHT / h).min(1.0);
                let rgb =
                    u32::from_str_radix(pal.fg.hex().trim_start_matches('#').get(..6).unwrap_or("0"), 16).unwrap_or(0);
                let drawn = math::image(tex, size, scale, rgb).map(|image| {
                    let (w, h) = image.size;
                    el().size(w, h).shrink_by(0.0).pixels(&image.pixels).my(-image.pad)
                });
                body.role("img")
                    .label(format!("Equation: {tex}"))
                    .py(MATH_PAD)
                    .items_center()
                    .hover_fill(plate)
                    .fill(if edited { plate } else { plate.alpha(0.0) })
                    .children(drawn)
            }
            // Its TeX, with a line below saying what is wrong with it.
            Err(error) => body
                .role("img")
                .label(format!("Invalid equation: {tex}"))
                .px(CODE_PAD.0)
                .py(CODE_PAD.1)
                .gap(6.0)
                .fill(pal.code_bg)
                .child(text(tex.to_owned()).font(theme::style(Kind::Math)).color(pal.fg).w_full())
                .child(text(error).font(label(12.5)).color(pal.code_fg).w_full()),
        }
    }
}
