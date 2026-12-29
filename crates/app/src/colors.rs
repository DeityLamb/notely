//! The colour button of the formatting toolbar and the picker it opens: the
//! colours used last, then a text colour or a background for the selected
//! text, each list starting with the default, which takes the colour away.

use notely_core::COLORS;
use rune::{Align, El, HasPopup, Side, Tx, col, el, row, text};

use crate::doc::Doc;
use crate::storage;
use crate::theme::{Palette, label};
use crate::ui::{TOOL, button as press, close_outside, popup};
use crate::window::Pane;

const COLUMNS: usize = 5;
const CELL: f32 = 32.0;
const SWATCH: f32 = 24.0;
/// Choices kept under "Recently used": one row.
const RECENT: usize = COLUMNS;
/// Where the recent choices are saved: one a line, most recent first, `t`
/// for a text colour or `b` for a background, then the colour's index.
const SAVED: &str = "colors";

/// A colour in the picker: an index into `COLORS`, for the text or for the
/// background behind it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Text(u8),
    Background(u8),
}

impl Choice {
    fn parse(s: &str) -> Option<Self> {
        let (kind, color) = s.split_at_checked(1)?;
        let color = color.parse().ok().filter(|&c: &u8| usize::from(c) < COLORS.len())?;
        match kind {
            "t" => Some(Choice::Text(color)),
            "b" => Some(Choice::Background(color)),
            _ => None,
        }
    }

    fn save(self) -> String {
        match self {
            Choice::Text(c) => format!("t{c}"),
            Choice::Background(c) => format!("b{c}"),
        }
    }

    /// What its tooltip calls it: "Red text", "Default background".
    fn name(self) -> String {
        let (color, what) = match self {
            Choice::Text(c) => (c, "text"),
            Choice::Background(c) => (c, "background"),
        };
        let name = COLORS[usize::from(color)];
        format!("{}{} {what}", name[..1].to_uppercase(), &name[1..])
    }
}

#[derive(Default)]
pub struct ColorPicker {
    pub open: bool,
    recent: Vec<Choice>,
    loaded: bool,
}

impl ColorPicker {
    fn toggle(&mut self) {
        self.open = !self.open;
        if !std::mem::replace(&mut self.loaded, true) {
            let saved = storage::load(SAVED).unwrap_or_default();
            self.recent = saved.lines().filter_map(Choice::parse).take(RECENT).collect();
        }
    }

    fn used(&mut self, choice: Choice) {
        self.recent.retain(|&c| c != choice);
        self.recent.insert(0, choice);
        self.recent.truncate(RECENT);
        let lines: Vec<String> = self.recent.iter().map(|c| c.save()).collect();
        // Losing them costs little; the picker works on without.
        let _ = storage::save(SAVED, &lines.join("\n"));
    }
}

fn choose(s: &mut Doc, choice: Choice, tx: &mut Tx) {
    s.edit(tx, |ed| match choice {
        Choice::Text(c) => ed.set_color(c),
        Choice::Background(c) => ed.set_background(c),
    });
    if !matches!(choice, Choice::Text(0) | Choice::Background(0)) {
        s.colors.used(choice);
    }
    s.colors.open = false;
}

/// The toolbar's button: an "A" over a bar, in the colours of the selection.
pub fn button(s: &Doc, pal: &Palette) -> El {
    let (color, bg) = s.ed.active_colors();
    let ink = pal.text[usize::from(color.unwrap_or(0))];
    let back = pal.back[usize::from(bg.unwrap_or(0))];
    let letter = col()
        .size(16.0, 18.0)
        .radius(3.0)
        .fill(back)
        .items_center()
        .child(text("A").font(label(14.0).lh(15.0)).color(ink).a11y_hidden())
        .child(el().w(14.0).h(2.0).radius(1.0).fill(ink));
    press(s.key_of("color-button"), "Color", pal, s.pane.on(|s, _| s.colors.toggle()))
        .size(TOOL, TOOL)
        .has_popup(HasPopup::Dialog)
        .expanded(s.colors.open)
        .child(letter)
}

/// The picker, below the button.
pub fn picker(s: &Doc, pal: &Palette) -> El {
    let current = s.ed.active_colors();
    let texts: Vec<Choice> = (0..COLORS.len() as u8).map(Choice::Text).collect();
    let backgrounds: Vec<Choice> = (0..COLORS.len() as u8).map(Choice::Background).collect();
    let sections = [("Recently used", &s.colors.recent), ("Text color", &texts), ("Background color", &backgrounds)];
    let mut list =
        popup(s.key_of("color-picker"), pal).role("dialog").label("Color").px(10.0).pb(8.0).keeps_text_selection();
    for (n, (title, choices)) in sections.into_iter().enumerate().filter(|(_, (_, choices))| !choices.is_empty()) {
        list = list.child(text(title).font(label(12.5)).color(pal.muted).pl(4.0).pt(8.0).pb(4.0));
        for (k, line) in choices.chunks(COLUMNS).enumerate() {
            let cells = line.iter().map(|&choice| {
                let on = match choice {
                    Choice::Text(c) => current.0 == Some(c),
                    Choice::Background(c) => current.1 == Some(c),
                };
                swatch(s.pane, format!("color{n}-{}", choice.save()), choice, on, pal)
            });
            list = list.child(row().key(format!("colors{n}-{k}")).children(cells));
        }
    }
    let (pane, opener) = (s.pane, s.key_of("color-button"));
    let close = |s: &mut Doc| s.colors.open = false;
    close_outside(list, Some(opener.clone()), pane.set(close)).on_escape(pane.on(move |s, _| close(s))).anchored(
        opener,
        Side::Bottom,
        Align::Start,
        12.0,
    )
}

/// One colour of the picker: an "A" in a text colour, or a square filled
/// with a background; `on` marks the selection's own.
fn swatch(pane: Pane, key: String, choice: Choice, on: bool, pal: &Palette) -> El {
    let (width, ring) = if on { (1.5, pal.accent) } else { (1.0, pal.line) };
    let square = el().size(SWATCH, SWATCH).radius(5.0).center().border(width, ring);
    let square = match choice {
        Choice::Text(c) => {
            let letter = text("A").font(label(15.0)).color(pal.text[usize::from(c)]).a11y_hidden();
            square.fill(pal.bg).child(letter)
        }
        Choice::Background(0) => square.fill(pal.bg),
        Choice::Background(c) => square.fill(pal.back[usize::from(c)]),
    };
    press(key, choice.name(), pal, pane.on(move |s, tx| choose(s, choice, tx)))
        .size(CELL, CELL)
        .checked(on)
        .child(square)
}
