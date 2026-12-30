//! What blocks are drawn from, and pictures of them: of those that are
//! dragged, and of a page that was found.

use notely_core::{Block, Kind, Numbering, PageId};
use rune::{Color, El, col, el, icon, rich, row, text};

use super::MARGIN;
use super::code::plate;
use super::formula::typeset;
use super::head::page_icon;
use crate::icons;
use crate::pages::Pages;
use crate::theme::{self, BODY, Palette, STEP};

/// Space above and below a block.
pub fn spacing(kind: Kind, first: bool) -> (f32, f32) {
    // A heading has twice the space above it that it has below. Both are
    // part of the block: its selection highlight covers them.
    let below = match kind {
        Kind::H1 => 10.0,
        Kind::H2 => 8.0,
        Kind::H3 => 6.0,
        Kind::Code => 6.0,
        _ => 0.0,
    };
    let above = match kind {
        Kind::H1 | Kind::H2 | Kind::H3 if first => 0.0,
        Kind::H1 | Kind::H2 | Kind::H3 => 2.0 * below,
        _ => below,
    };
    (above + 4.0, below + 4.0)
}

/// Wrapped to the block's width, unless it is code that is not.
pub fn wrapped(text: El, b: &Block) -> El {
    if b.kind == Kind::Code && b.nowrap { text.nowrap().min_w_frac(1.0) } else { text.w_full() }
}

/// A block's row, with the space around the block.
pub fn row_of(b: &Block, first: bool) -> El {
    let (above, below) = spacing(b.kind, first);
    row().w_full().pl(MARGIN + f32::from(b.indent) * STEP).pr(MARGIN).pt(above).pb(below)
}

/// Room before the text of an item of a list.
pub fn gutter(b: &Block) -> El {
    let look = row().w(STEP).h(theme::style(b.kind).line_px()).shrink_by(0.0).center_y();
    if b.kind == Kind::Todo { look.pl(3.0) } else { look }
}

/// What is before the text of a block, by its kind.
pub fn marker(b: &Block, number: u32, pal: &Palette) -> Option<El> {
    let marker = match b.kind {
        Kind::Bullet => {
            let dot = el().size(5.2, 5.2).radius(2.6).mt(2.0).fill(pal.fg);
            gutter(b).justify_center().a11y_hidden().child(dot)
        }
        Kind::Numbered => {
            let number = text(format!("{number}.")).font(theme::style(b.kind)).color(pal.fg);
            gutter(b).justify_end().pr(6.0).child(number)
        }
        Kind::Todo => gutter(b).child(tick_box(b, pal)),
        Kind::Quote => el().w(3.0).mr(13.0).shrink_by(0.0).self_stretch().fill(pal.fg),
        _ => return None,
    };
    Some(marker)
}

pub fn tick_box(b: &Block, pal: &Palette) -> El {
    let look = el().size(16.0, 16.0).radius(3.0).center();
    match b.checked {
        true => look.fill(pal.accent).child(icon(&icons::TICK, 13.0).color(Color::srgb(0xff_ff_ff))),
        false => look.border(1.5, pal.muted),
    }
}

/// The line of a divider.
pub fn rule(pal: &Palette) -> El {
    el().w_full().h(1.0).fill(pal.line)
}

/// The text of a block, as it is while it is not edited.
pub fn body_text(b: &Block, pal: &Palette) -> El {
    let text = rich(b.text.as_str().to_owned(), theme::spans(b, pal, true));
    wrapped(text.font(theme::style(b.kind)).color(pal.fg).strikes(theme::strikes(b, pal)), b)
}

/// The icon and the title of a page.
pub fn page_title(title: &str, emoji: &str, pal: &Palette) -> El {
    let style = theme::style(Kind::Page(PageId::FIRST));
    row()
        .gap(7.0)
        .items_start()
        .child(row().h(style.line_px()).shrink_by(0.0).center_y().child(page_icon(emoji, 19.0, pal)))
        .child(col().grow(1.0).shrink().min_w(0.0).child(text(title.to_owned()).font(style).color(pal.fg).wrap()))
}

/// Blocks as they look, without anything they do, in rows this wide. `names`
/// has the pages they lead to.
pub fn pictures<'a>(
    blocks: &'a [Block],
    names: &'a Pages,
    width: f32,
    scale: f32,
    pal: &'a Palette,
) -> impl Iterator<Item = El> + 'a {
    let mut numbering = Numbering::default();
    blocks.iter().enumerate().map(move |(i, b)| {
        let number = numbering.number(b);
        let body = match b.kind {
            Kind::Divider => row().h(BODY).center_y().child(rule(pal)),
            Kind::Math => {
                let room = width - 2.0 * MARGIN - f32::from(b.indent) * STEP;
                typeset(b.text.as_str(), false, room, scale, pal).0
            }
            Kind::Page(page) => page_title(names.title(page), names.icon(page), pal),
            Kind::Code => plate(pal).clip_x().child(body_text(b, pal)),
            _ => col().child(body_text(b, pal)),
        };
        row_of(b, i == 0).children(marker(b, number, pal)).child(body.grow(1.0).shrink().min_w(0.0))
    })
}
