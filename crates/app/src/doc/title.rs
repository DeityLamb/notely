//! The page's title, icon and cover, and going to other pages.

use notely_core::{Kind, Page, PageId, Pos, Selection};
use rune::{Key, KeyEvent, Mods, TextEdit, Tx};

use super::Doc;
use crate::pages;
use crate::popups::LinkUi;
use crate::window::{Ask, Pane};

/// Seconds after a press on the title that blocks stop being selected.
const UNPICK: f64 = 0.02;

impl Doc {
    pub fn focus_title(&mut self, tx: &mut Tx) {
        self.title.set_caret(self.title.text.len());
        tx.focus(self.key_of("title"), false);
        self.title_focused(tx);
    }

    /// The title has the keyboard: the document shows no caret.
    pub fn title_focused(&mut self, tx: &mut Tx) {
        self.focused = true;
        (self.live, self.menu) = (None, None);
        // Not at once: Rune does not animate what a press on a field changes,
        // and the selection of blocks is to fade.
        self.unpick = Some(tx.clock() + UNPICK);
        tx.request_poll();
        self.ed.set_selection(Selection::caret(self.ed.selection().focus));
        self.link = LinkUi::Closed;
    }

    pub fn title_typed(&mut self, tx: &mut Tx) {
        // A pasted line break or tab has no place in a title.
        if self.title.text.contains(['\n', '\r', '\t']) {
            let at = self.title.focus;
            self.title = TextEdit::new(self.title.text.replace(['\n', '\r', '\t'], " "));
            self.title.set_caret(at);
        }
        let mut page = self.ed.page().clone();
        page.title.clone_from(&self.title.text);
        self.ed.set_page(page);
        if self.pane == Pane::Main {
            self.name_window(tx);
        }
    }

    pub fn title_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.page_key(ev) {
            return true;
        }
        let on = match ev.key {
            Key::Escape => {
                self.ask = Some(Ask::Close);
                false
            }
            Key::Enter => true,
            Key::Down if !ev.mods.shift => tx.input_at_visual_edge(&self.key_of("title"), false) != Some(false),
            _ => false,
        };
        if on {
            self.go_and_reveal(Pos::default(), false, tx);
        }
        on
    }

    pub fn set_page(&mut self, change: impl FnOnce(&mut Page)) {
        let mut page = self.ed.page().clone();
        change(&mut page);
        self.ed.set_page(page);
    }

    /// Makes a page in place of the text from `at` to the caret, and opens it.
    pub fn new_page(&mut self, at: Pos, tx: &mut Tx) {
        let id = PageId(tx.unix_ms() as u64);
        pages::make(id);
        self.edit(tx, |ed| ed.run_slash(at, Kind::Page(id)));
        self.ask = Some(Ask::Here(id));
    }

    /// Opens a page: in full, with Alt over this one, with Ctrl in a tab, and
    /// with Shift too in one that is shown.
    pub fn open_page(&mut self, id: PageId, mods: Mods) {
        self.ask = Some(match mods {
            Mods { cmd: true, shift, .. } => Ask::Tab(id, shift),
            Mods { alt: true, .. } => Ask::Peek(id),
            _ => Ask::Open(id),
        });
    }

    /// Goes back to a page this one is in, or with Ctrl opens it in a tab.
    pub fn go_up(&mut self, id: PageId, mods: Mods) {
        self.ask = Some(if mods.cmd { Ask::Tab(id, mods.shift) } else { Ask::Here(id) });
    }
}
