//! What the keys do: in the text, and to a selection of text or blocks.

use notely_core::{Editor, Kind, Pos, Selection, mark};
use rune::{Key, KeyEvent, KeyPlatform, Mods, Tx};

use super::Doc;
use crate::popups::LinkUi;
use crate::window::{Ask, Pane, Window};

impl Doc {
    /// Keys in the block with the text field; false leaves the key to it.
    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(i) = self.live.and_then(|id| self.index(id)) else { return false };
        if self.menu_key(&ev.key, tx) || self.page_key(ev) {
            return true;
        }
        if !matches!(ev.key, Key::Up | Key::Down | Key::Modifier { .. }) {
            self.goal_x = None;
        }
        if self.command_key(ev, tx) {
            return true;
        }
        let (a, b) = self.field.range();
        let (focus, len, n) = (self.field.focus, self.field.text.len(), self.ed.blocks().len());
        let shift = ev.mods.shift;
        match ev.key {
            Key::Command('a') => {
                // First the text of the block, then every block.
                if a > 0 || b < len {
                    return false;
                }
                self.pick_and_reveal(0, n - 1, tx);
            }
            Key::Enter if shift => self.edit(tx, Editor::insert_line_break),
            Key::Enter => self.edit(tx, Editor::insert_paragraph),
            Key::Backspace if b == 0 => self.edit(tx, Editor::delete_backward),
            Key::Delete if a == len => self.edit(tx, Editor::delete_forward),
            Key::Escape => {
                let open = self.link.is_open() || self.lang.is_some();
                (self.link, self.lang) = (LinkUi::Closed, None);
                if !open {
                    self.ask = Some(Ask::Close);
                }
                return open;
            }
            Key::Up | Key::Down => return self.vertical(i, ev.key == Key::Down, shift, tx),
            Key::Home if ev.mods.cmd => self.go_and_reveal(Pos::default(), shift, tx),
            Key::End if ev.mods.cmd => self.go_and_reveal(Pos::new(n - 1, self.len(n - 1)), shift, tx),
            // At the edge of the block's text, on into the next block.
            Key::Right if focus == len && (shift || a == b) => {
                let next = if shift { self.text_after(i) } else { Some(i + 1).filter(|&j| j < n) };
                let Some(j) = next else { return false };
                self.go_and_reveal(Pos::new(j, 0), shift, tx);
            }
            Key::Left if focus == 0 && (shift || a == b) => {
                let next = if shift { self.text_before(i) } else { i.checked_sub(1) };
                let Some(j) = next else { return false };
                self.go_and_reveal(Pos::new(j, self.len(j)), shift, tx);
            }
            _ => return false,
        }
        true
    }

    /// Moves the caret, or with `extend` the end of the selection, to
    /// another block. A formula or a divider is selected rather than entered:
    /// arrows go on past it.
    pub(super) fn go(&mut self, to: Pos, extend: bool, tx: &mut Tx) {
        let was = self.ed.selection();
        if !extend && !self.has_text(to.block) {
            return self.pick_and_reveal(to.block, to.block, tx);
        }
        self.ed.set_selection(Selection { anchor: if extend { was.anchor } else { to }, focus: to });
        self.picked = None;
        self.say_change(was, tx);
        self.show(tx);
    }

    /// `go` from the keyboard, which can reach places out of view.
    pub(super) fn go_and_reveal(&mut self, to: Pos, extend: bool, tx: &mut Tx) {
        let leaves_blocks = self.picked.is_some();
        self.go(to, extend, tx);
        if leaves_blocks {
            // Their selection fades, and what is next to them is in view.
            tx.scroll_into_view(format!("w{}", self.id(to.block)));
        } else {
            self.reveal(to.block, tx);
        }
    }

    /// Up and Down: past the block's first and last line they go on into the
    /// next block, in the same column.
    fn vertical(&mut self, i: usize, down: bool, shift: bool, tx: &mut Tx) -> bool {
        let field = format!("f{}", self.id(i));
        if tx.input_at_visual_edge(&field, !down) == Some(false) {
            return false;
        }
        let x = self.goal_x.or_else(|| tx.input_caret(&field).map(|c| c[0])).unwrap_or(0.0);
        self.goal_x = Some(x);
        let next = match (down, shift) {
            (true, true) => self.text_after(i),
            (false, true) => self.text_before(i),
            (true, false) => Some(i + 1).filter(|&j| j < self.ed.blocks().len()),
            (false, false) => i.checked_sub(1),
        };
        match next {
            Some(j) => self.go_line(j, down, x, shift, tx),
            None if !down && !shift => self.focus_title(tx),
            None => return false,
        }
        true
    }

    /// Goes to block `j`: its first line coming down, its last coming up.
    fn go_line(&mut self, j: usize, down: bool, x: f32, extend: bool, tx: &mut Tx) {
        if !self.has_text(j) {
            return self.go_and_reveal(Pos::new(j, 0), extend, tx);
        }
        let end = if down { 0 } else { self.len(j) };
        let pane = self.pane;
        tx.text_offset_on_edge_line(format!("r{}", self.id(j)), down, x, move |w: &mut Window, at, tx| {
            pane.run(w, tx, |s, tx| s.go_and_reveal(Pos::new(j, at.unwrap_or(end)), extend, tx));
        });
    }

    /// Shortcuts that act on the selection, whatever it is; true if `ev` is
    /// one of them.
    fn command_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Mods { shift, cmd, .. } = ev.mods;
        let toggle = |s: &mut Doc, tx: &mut Tx, m: u8| s.edit(tx, |ed| ed.toggle_mark(m));
        match (&ev.key, cmd, shift) {
            (Key::Tab, false, back) => self.edit(tx, |ed| ed.tab(back)),
            (Key::Enter, true, _) => self.edit(tx, Editor::mod_enter),
            (Key::Up, true, true) => self.edit(tx, |ed| ed.move_blocks(true)),
            (Key::Down, true, true) => self.edit(tx, |ed| ed.move_blocks(false)),
            (Key::Command(_), ..) => match (letter(ev, tx), shift) {
                (Some('b'), false) => toggle(self, tx, mark::BOLD),
                (Some('i'), false) => toggle(self, tx, mark::ITALIC),
                (Some('u'), false) => toggle(self, tx, mark::UNDERLINE),
                (Some('e'), false) => toggle(self, tx, mark::CODE),
                (Some('s' | 'x'), true) => toggle(self, tx, mark::STRIKE),
                (Some('k'), false) => self.edit_link(tx),
                (Some('z'), false) => self.edit(tx, |ed| _ = ed.undo()),
                (Some('z'), true) | (Some('y'), false) => self.edit(tx, |ed| _ = ed.redo()),
                (Some(digit @ '0'..='9'), true) => {
                    const KINDS: [Kind; 10] = [
                        Kind::Paragraph,
                        Kind::H1,
                        Kind::H2,
                        Kind::H3,
                        Kind::Todo,
                        Kind::Bullet,
                        Kind::Numbered,
                        Kind::Quote,
                        Kind::Code,
                        Kind::Math,
                    ];
                    self.edit(tx, |ed| ed.set_kind(KINDS[usize::from(digit as u8 - b'0')]));
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Keys while the invisible field has the keyboard.
    pub fn held_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.page_key(ev) {
            return true;
        }
        match self.picked {
            Some(picked) => self.picked_key(picked, ev, tx),
            None => self.across_key(ev, tx),
        }
    }

    fn across_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(sel) = self.across() else { return false };
        if self.command_key(ev, tx) {
            return true;
        }
        let arrow = matches!(ev.key, Key::Home | Key::End | Key::Left | Key::Right | Key::Up | Key::Down);
        if arrow && ev.mods.shift {
            if let Some(focus) = self.reach(sel, &ev.key, ev.mods) {
                self.go_and_reveal(focus, true, tx);
            }
            return true;
        }
        match &ev.key {
            Key::Text(t) if !ev.mods.cmd => self.edit(tx, |ed| ed.type_text(t)),
            Key::Backspace | Key::Delete => self.delete_selected(tx),
            Key::Enter => self.edit(tx, Editor::insert_paragraph),
            Key::Command('c') => tx.copy(self.markdown()),
            Key::Command('x') => {
                tx.copy(self.markdown());
                self.delete_selected(tx);
            }
            Key::Command('a') => self.pick_and_reveal(0, self.ed.blocks().len() - 1, tx),
            // Without Shift, an arrow collapses the selection.
            Key::Left | Key::Up | Key::Home => self.go_and_reveal(sel.start(), false, tx),
            Key::Right | Key::Down | Key::End => self.go_and_reveal(sel.end(), false, tx),
            Key::Escape => self.go_and_reveal(sel.focus, false, tx),
            _ => return false,
        }
        true
    }

    /// Where Shift and a key take the end of a selection that covers several
    /// blocks. Up and Down go by whole blocks.
    fn reach(&self, sel: Selection, key: &Key, mods: Mods) -> Option<Pos> {
        let Pos { block: i, offset } = sel.focus;
        let (next, prev) = (self.text_after(i), self.text_before(i));
        let forward = sel.focus >= sel.anchor;
        let text = &self.ed.blocks()[i].text;
        let n = self.ed.blocks().len();
        Some(match key {
            Key::Home if mods.cmd => Pos::new((0..=i).find(|&j| self.has_text(j))?, 0),
            Key::End if mods.cmd => {
                let j = (i..n).rev().find(|&j| self.has_text(j))?;
                Pos::new(j, self.len(j))
            }
            Key::Home => Pos::new(i, 0),
            Key::End => Pos::new(i, text.len()),
            Key::Right => match text.next_offset(offset) {
                Some(offset) => Pos::new(i, offset),
                None => Pos::new(next?, 0),
            },
            Key::Left => match text.prev_offset(offset) {
                Some(offset) => Pos::new(i, offset),
                None => prev.map(|j| Pos::new(j, self.len(j)))?,
            },
            Key::Down if forward && offset < text.len() => Pos::new(i, text.len()),
            Key::Down => next.map(|j| Pos::new(j, if j > sel.anchor.block { self.len(j) } else { 0 }))?,
            Key::Up if !forward && offset > 0 => Pos::new(i, 0),
            Key::Up => prev.map(|j| Pos::new(j, if j < sel.anchor.block { 0 } else { self.len(j) }))?,
            _ => return None,
        })
    }

    /// Selects as text the blocks selected as blocks, for commands that take
    /// a selection.
    pub(super) fn select_picked(&mut self) {
        if let Some(blocks) = self.picked_blocks() {
            let last = blocks.end - 1;
            self.ed
                .set_selection(Selection { anchor: Pos::new(blocks.start, 0), focus: Pos::new(last, self.len(last)) });
        }
    }

    fn picked_key(&mut self, (anchor, focus): (usize, usize), ev: &KeyEvent, tx: &mut Tx) -> bool {
        let last = self.ed.blocks().len() - 1;
        let (lo, hi) = (anchor.min(focus), anchor.max(focus));
        let Mods { shift, cmd, .. } = ev.mods;
        let object = lo == hi && !self.has_text(lo);
        match &ev.key {
            Key::Backspace | Key::Delete => self.delete_selected(tx),
            Key::Command('c') => tx.copy(self.markdown()),
            Key::Command('x') if !shift => {
                tx.copy(self.markdown());
                self.delete_selected(tx);
            }
            Key::Command('a') => self.pick_and_reveal(0, last, tx),
            Key::Enter if object => match self.ed.blocks()[lo].kind {
                Kind::Page(id) => self.open_page(id, ev.mods),
                _ if cmd => return false,
                Kind::Math => self.open_math(lo, tx),
                _ => self.edit(tx, |ed| ed.add_below(lo)),
            },
            Key::Escape | Key::Enter if !cmd => {
                let to =
                    if self.has_text(hi) { hi } else { self.text_after(hi).or(self.text_before(hi)).unwrap_or(hi) };
                if self.has_text(to) {
                    self.go_and_reveal(Pos::new(to, self.len(to)), false, tx);
                }
            }
            // Arrows step over a formula or a divider picked on the way.
            Key::Up | Key::Left if object && !shift && !cmd => match lo.checked_sub(1) {
                Some(j) => self.go_and_reveal(Pos::new(j, self.len(j)), false, tx),
                None => self.focus_title(tx),
            },
            Key::Down | Key::Right if object && !shift && !cmd => {
                if hi < last {
                    self.go_and_reveal(Pos::new(hi + 1, 0), false, tx);
                }
            }
            Key::Up | Key::Down if !cmd => {
                let to = if ev.key == Key::Up { focus.saturating_sub(1) } else { (focus + 1).min(last) };
                self.pick_and_reveal(if shift { anchor } else { to }, to, tx);
            }
            Key::Command(_) if matches!(letter(ev, tx), Some('z' | 'y')) => return self.command_key(ev, tx),
            // Commands that work on the blocks of a text selection.
            Key::Tab if cmd => return false,
            Key::Tab | Key::Up | Key::Down | Key::Command(_) => {
                let blocks = matches!(ev.key, Key::Command(_)) && !matches!(letter(ev, tx), Some('0'..='9'));
                if blocks || !(shift || ev.key == Key::Tab) {
                    return false;
                }
                self.select_picked();
                self.command_key(ev, tx);
                let sel = self.ed.selection();
                let (a, b) = (sel.start().block, sel.end().block);
                let (anchor, focus) = if anchor <= focus { (a, b) } else { (b, a) };
                self.pick_and_reveal(anchor, focus, tx);
            }
            // Typing leaves them as they are.
            Key::Text(_) if !ev.mods.alt => {}
            _ => return false,
        }
        true
    }

    /// Keys that lead to other pages, wherever the keyboard is in this one.
    pub(super) fn page_key(&mut self, ev: &KeyEvent) -> bool {
        // On a Mac these move the caret by a word.
        let goes = ev.mods.alt && !KeyPlatform::current().mac();
        if goes && ev.key == Key::Left {
            self.ask = Some(Ask::Back);
        } else if goes && ev.key == Key::Right {
            self.ask = Some(Ask::Forward);
        } else if ev.key == Key::Enter && ev.mods.cmd && self.pane == Pane::Peek {
            self.ask = Some(Ask::Full);
        } else {
            return false;
        }
        true
    }
}

/// The digit on the key pressed, whatever the keyboard's layout and the keys
/// held with it make of it.
pub fn digit(tx: &Tx) -> Option<usize> {
    format!("{:?}", tx.physical_key()?).strip_prefix("Digit")?.parse().ok()
}

/// Whether the key pressed is the one that is a backslash in most layouts.
pub fn is_backslash(ev: &KeyEvent, tx: &Tx) -> bool {
    ev.key == Key::Command('\\') || tx.physical_key().is_some_and(|key| format!("{key:?}") == "Backslash")
}

/// The letter or digit of a shortcut, wherever the keyboard's layout has it.
pub fn letter(ev: &KeyEvent, tx: &Tx) -> Option<char> {
    let Key::Command(c) = ev.key else { return None };
    let key = tx.physical_key().map(|key| format!("{key:?}")).unwrap_or_default();
    if let Some(digit) = key.strip_prefix("Digit").filter(|_| ev.mods.shift) {
        return digit.chars().next();
    }
    if !c.is_ascii()
        && let Some(letter) = key.strip_prefix("Key")
    {
        return letter.chars().next().map(|c| c.to_ascii_lowercase());
    }
    Some(c.to_ascii_lowercase())
}
