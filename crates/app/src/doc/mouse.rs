//! What the mouse and fingers do: clicks, drags of blocks by their handle, and
//! boxes that select blocks.

use std::ops::Range;

use notely_core::{Editor, Pos, Selection};
use rune::{Drag, ElementInfo, Phase, TextSelection, Tx};

use super::Doc;
use crate::window::Window;

/// Seconds a tap waits, to see whether it was the start of a swipe.
const TAP: f64 = 0.06;
/// How far the pointer moves, in points, before a press is a drag.
const DRAG: f32 = 4.0;
/// How near the edge of the window a drag scrolls, and how fast at most.
const EDGE: f32 = 24.0;
const EDGE_SPEED: f32 = 16.0;

/// Blocks being dragged by their handle.
pub struct Moving {
    pub blocks: Range<usize>,
    /// The block they would be dropped in front of.
    pub to: usize,
    /// Where the pointer is, in the window.
    pub pointer: [f32; 2],
}

/// A box drawn beside the text, which selects the blocks it touches: where
/// it started, from the document's top left, and where the document and the
/// pointer are, in the window.
#[derive(Clone, Copy)]
pub struct Marquee {
    pub start: [f32; 2],
    pub origin: [f32; 2],
    pub pointer: [f32; 2],
}

impl Doc {
    /// A press anywhere in the window.
    pub fn pressed(&mut self, x: f32, y: f32, tx: &mut Tx) {
        self.down = (x, y, tx.mods().shift);
        self.goal_x = None;
        self.typing = false;
    }

    /// A press on a block's text ended: a click, unless it left a selection.
    pub fn released(&mut self, id: u32, tx: &mut Tx) {
        if tx.text_selection().is_some() {
            return;
        }
        if std::mem::take(&mut self.touch) {
            // A swipe that begins to scroll ends its press too.
            self.tap = Some((id, tx.clock() + TAP));
            return tx.request_poll();
        }
        self.click(id, tx);
    }

    /// The page scrolled: the finger on it is not tapping.
    pub fn scrolled(&mut self, to: f32) {
        self.scroll = to;
        self.tap = None;
    }

    /// A click in a block, where the last press landed.
    pub(super) fn click(&mut self, id: u32, tx: &mut Tx) {
        let (x, y, shift) = self.down;
        let pane = self.pane;
        tx.text_offset_at(format!("r{id}"), x, y, move |w: &mut Window, at, tx| {
            pane.run(w, tx, |s, tx| {
                if let Some(i) = s.index(id) {
                    s.go(Pos::new(i, at.unwrap_or(0)), shift, tx);
                }
            });
        });
    }

    /// The mouse finished a selection: a drag, a double-click or a
    /// Shift+click.
    pub fn selected(&mut self, sel: &TextSelection, tx: &mut Tx) {
        let place = |key: Option<&str>| self.index(key?.strip_prefix('r')?.parse().ok()?);
        let mut ends = sel.texts().iter().filter_map(|t| Some((place(t.key())?, t.range())));
        let Some((i, first)) = ends.next() else { return };
        let (j, last) = ends.next_back().unwrap_or((i, first.clone()));
        let (a, b) = (Pos::new(i, first.start), Pos::new(j, last.end));
        let (anchor, focus) = if sel.backward() { (b, a) } else { (a, b) };
        self.picked = None;
        self.ed.set_selection(Selection { anchor, focus });
        self.say_change(Selection::caret(anchor), tx);
        self.show(tx);
    }

    /// Presses beside, between and below the blocks: a click goes to the
    /// nearest text, a drag draws a box that selects the blocks it touches.
    pub fn beside(&mut self, d: &Drag, tx: &mut Tx) {
        let pointer = d.window_point();
        match d.phase {
            Phase::Down => {}
            Phase::Move if self.marquee.is_none() && d.dx.hypot(d.dy) < DRAG => {}
            Phase::Move => {
                let from = [pointer[0] - d.dx, pointer[1] - d.dy];
                self.scroll_at_edge(pointer[1], tx);
                let pane = self.pane;
                tx.read_elements(move |w: &mut Window, all, tx| {
                    pane.run(w, tx, |s, tx| s.draw_box(from, pointer, all, tx));
                });
            }
            Phase::Up if self.marquee.take().is_some() => {
                if self.picked.is_none() {
                    self.show(tx);
                }
            }
            Phase::Up if d.cancelled() => {}
            Phase::Up => self.click_beside(pointer, d.press_mods().shift, tx),
        }
    }

    /// Selects the blocks in the box between two points of the window.
    fn draw_box(&mut self, from: [f32; 2], pointer: [f32; 2], all: &[ElementInfo], tx: &mut Tx) {
        let rect = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect);
        let Some([x, y, ..]) = rect(&self.key_of("doc")) else { return };
        let start = self.marquee.map_or([from[0] - x, from[1] - y], |m| m.start);
        self.marquee = Some(Marquee { start, origin: [x, y], pointer });
        let (x0, x1) = ((start[0] + x).min(pointer[0]), (start[0] + x).max(pointer[0]));
        let (y0, y1) = ((start[1] + y).min(pointer[1]), (start[1] + y).max(pointer[1]));
        let touched: Vec<usize> = rows(self, all)
            .filter(|(_, [_, top, _, h])| *top < y1 && top + h > y0)
            .filter(|(i, _)| {
                let body = rect(&format!("b{}", self.id(*i)));
                body.is_some_and(|[left, _, w, _]| left < x1 && left + w > x0)
            })
            .map(|(i, _)| i)
            .collect();
        let goes_up = pointer[1] < start[1] + y;
        let ends = touched.first().zip(touched.last()).map(|(&a, &b)| if goes_up { (b, a) } else { (a, b) });
        match ends {
            Some(ends) if self.picked != Some(ends) => self.pick(ends.0, ends.1, tx),
            Some(_) => {}
            None => self.picked = None,
        }
    }

    fn click_beside(&mut self, at: [f32; 2], shift: bool, tx: &mut Tx) {
        let pane = self.pane;
        tx.read_elements(move |w: &mut Window, all, tx| {
            pane.run(w, tx, |s, tx| s.click_near(at, shift, all, tx));
        });
    }

    /// A click at a point beside the text: goes to the block at its height.
    fn click_near(&mut self, [x, y]: [f32; 2], shift: bool, all: &[ElementInfo], tx: &mut Tx) {
        let near = rows(self, all).find(|(_, [_, top, _, h])| y < top + h);
        let Some((i, [left, ..])) = near else {
            return self.edit(tx, Editor::focus_end);
        };
        if !self.has_text(i) {
            return self.pick(i, i, tx);
        }
        let end = if x < left + crate::view::MARGIN { 0 } else { self.len(i) };
        let pane = self.pane;
        tx.text_offset_at(format!("r{}", self.id(i)), x, y, move |w: &mut Window, at, tx| {
            pane.run(w, tx, |s, tx| s.go(Pos::new(i, at.unwrap_or(end)), shift, tx));
        });
    }

    /// The handle of a block: a click selects the block, a drag moves it.
    pub fn grip(&mut self, id: u32, d: &Drag, tx: &mut Tx) {
        let Some(i) = self.index(id) else { return };
        let pointer = d.window_point();
        match d.phase {
            Phase::Down => {}
            Phase::Move if self.moving.is_none() && d.dx.hypot(d.dy) < DRAG => {}
            Phase::Move => {
                if self.moving.is_none() {
                    // A handle inside a selection of several blocks takes them all.
                    let sel = self.ed.selection();
                    let (a, b) =
                        self.picked.map_or((sel.start().block, sel.end().block), |(a, b)| (a.min(b), a.max(b)));
                    let several = a != b || self.picked.is_some();
                    let all = several && (a..=b).contains(&i);
                    let blocks = if all { self.ed.with_nested(a..b + 1) } else { self.ed.subtree(i) };
                    self.moving = Some(Moving { blocks, to: i, pointer });
                }
                self.scroll_at_edge(pointer[1], tx);
                let pane = self.pane;
                tx.read_elements(move |w: &mut Window, all, tx| {
                    pane.run(w, tx, |s, _| s.carry_to(pointer, all));
                });
            }
            Phase::Up => match self.moving.take() {
                Some(_) if d.cancelled() => {}
                Some(Moving { blocks, to, .. }) => {
                    // The selection follows the blocks: it says where they went.
                    let ends = Selection { anchor: Pos::new(blocks.start, 0), focus: Pos::new(blocks.end - 1, 0) };
                    self.ed.set_selection(ends);
                    self.ed.move_range(blocks, to);
                    let sel = self.ed.selection();
                    self.pick(sel.anchor.block, sel.focus.block, tx);
                }
                None if d.cancelled() => {}
                None => {
                    // With Shift, from where the selection started up to here.
                    let end = self.ed.subtree(i).end - 1;
                    match self.picked.filter(|_| d.press_mods().shift) {
                        Some((anchor, _)) if anchor > i => self.pick(anchor, i, tx),
                        Some((anchor, _)) => self.pick(anchor, end, tx),
                        None => self.pick(i, end, tx),
                    }
                }
            },
        }
    }

    /// The blocks being dragged are at `pointer`.
    fn carry_to(&mut self, pointer: [f32; 2], all: &[ElementInfo]) {
        let to = rows(self, all).filter(|(_, [_, top, _, h])| top + h / 2.0 < pointer[1]).count();
        if let Some(moving) = &mut self.moving {
            (moving.to, moving.pointer) = (to, pointer);
        }
    }

    /// A drag at or past the top or bottom edge scrolls that way.
    fn scroll_at_edge(&mut self, y: f32, tx: &mut Tx) {
        let [_, top, _, h] = self.viewport;
        let push = (y - (top + h - EDGE)).max(0.0) - (top + EDGE - y).max(0.0);
        if push != 0.0 && h > 0.0 {
            let step = push.clamp(-EDGE_SPEED, EDGE_SPEED);
            let scroll = self.key_of("scroll");
            tx.read_scroll_offset(scroll.clone(), move |_: &mut Window, at, tx| {
                if let Some(at) = at {
                    tx.scroll_to_y(scroll.clone(), at.offset[1] + step);
                }
            });
            tx.drag_repeat_next_frame();
        }
    }
}

/// The index of every block and where its row is in the window.
fn rows<'a>(s: &'a Doc, all: &'a [ElementInfo]) -> impl Iterator<Item = (usize, [f32; 4])> + 'a {
    // Both are in the order of the document.
    let mut blocks = s.ed.blocks().iter().enumerate();
    all.iter().filter_map(move |e| {
        let id: u32 = e.key.as_deref()?.strip_prefix('w')?.parse().ok()?;
        let (i, _) = blocks.find(|(_, b)| b.id == id)?;
        Some((i, e.rect))
    })
}
