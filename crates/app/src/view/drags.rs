//! What a drag shows: the box that selects blocks, the blocks or the page that
//! are moved, and where they would go.

use notely_core::{Kind, Numbering};
use rune::{El, col, el, row};

use super::MARGIN;
use super::blocks::{body_text, marker, page_title, row_of, rule};
use super::code::plate;
use super::formula::typeset;
use crate::doc::Doc;
use crate::pages::shown_title;
use crate::theme::{BODY, Palette, STEP};
use crate::window::Window;

/// How much of what is dragged shows: what is under it does too.
const GHOST: f32 = 0.6;

/// Where what is dragged would go: a line this far below the top, with room
/// at its left end, and in a document at the other one too.
pub fn drop_bar(left: f32, top: f32, pal: &Palette) -> El {
    let right = if left == MARGIN { MARGIN } else { 0.0 };
    el().pin(Some(left), Some(top - 1.5), Some(right), None).h(3.0).radius(1.5).fill(pal.accent.alpha(0.6)).inert()
}

/// The box that selects the blocks it touches.
pub fn marquee(s: &Doc, pal: &Palette) -> Option<El> {
    let m = s.marquee?;
    let start = [m.start[0] + m.origin[0], m.start[1] + m.origin[1]];
    let (x, y) = (start[0].min(m.pointer[0]), start[1].min(m.pointer[1]));
    let (w, h) = ((start[0] - m.pointer[0]).abs(), (start[1] - m.pointer[1]).abs());
    Some(el().key(s.key_of("marquee")).absolute(x, y).size(w, h).radius(2.0).fill(pal.select).inert())
}

/// The blocks that are dragged, as they are in the text, held where they were
/// taken.
pub fn blocks_ghost(s: &Doc, scale: f32, pal: &Palette) -> Option<El> {
    let moving = s.moving.as_ref()?;
    let ([x, y], width) = moving.place()?;
    let key = s.key_of("ghost");
    let look = (moving.blocks.clone(), s.ed.version(), width.to_bits(), scale.to_bits(), pal.dark);
    let blocks = rune::memo(format!("{key}-blocks"), look, || {
        let mut numbering = Numbering::default();
        let numbered = s.ed.blocks().iter().map(|b| numbering.number(b)).enumerate();
        let dragged = numbered.skip(moving.blocks.start).take(moving.blocks.len());
        col().w_full().children(dragged.map(|(i, number)| picture(s, i, number, width, scale, pal)))
    });
    Some(ghost(key, [x, y]).w(width).child(blocks))
}

/// The page that is dragged, by its icon.
pub fn page_ghost(w: &Window, pal: &Palette) -> Option<El> {
    let carried = w.carried.as_ref()?;
    let page = carried.page.as_ref()?;
    let [x, y] = carried.at;
    let title = page_title(shown_title(page), &page.icon, pal);
    Some(ghost("page-ghost".to_owned(), [x - 10.0, y - 13.0]).max_w(420.0).child(title))
}

/// The pointer and screen readers do not find it.
fn ghost(key: String, [x, y]: [f32; 2]) -> El {
    col().key(key).absolute(x, y).layer_opacity(GHOST).inert().a11y_hidden()
}

/// A block as it looks, without anything it does: it is there twice.
fn picture(s: &Doc, i: usize, number: u32, width: f32, scale: f32, pal: &Palette) -> El {
    let b = &s.ed.blocks()[i];
    let body = match b.kind {
        Kind::Divider => row().h(BODY).center_y().child(rule(pal)),
        Kind::Math => {
            let room = width - 2.0 * MARGIN - f32::from(b.indent) * STEP;
            typeset(s.shown_tex(i), false, room, scale, pal).0
        }
        Kind::Page(page) => page_title(s.pages.title(page), s.pages.icon(page), pal),
        Kind::Code => plate(pal).clip_x().child(body_text(b, pal)),
        _ => col().child(body_text(b, pal)),
    };
    row_of(b, i == 0).children(marker(b, number, pal)).child(body.grow(1.0).shrink().min_w(0.0))
}
