//! What can be done with a page from its menu in the sidebar: copy it, rename
//! it, remove it, and keep it among the favorites.

use std::collections::HashSet;

use notely_core::PageId;
use rune::{LiveRegion, TextEdit, Tx};

use crate::moves::{find, without};
use crate::pages::{self, shown_title};
use crate::sidebar::{Menu, Renaming, Spot};
use crate::window::Window;

/// Seconds a removed page can be brought back.
const UNDO: f64 = 10.0;

/// A page just removed, and all that takes to bring it back.
pub struct Removed {
    page: PageId,
    pub title: String,
    /// The page it was in, and the index and indent of its block there.
    from: Option<(PageId, usize, u8)>,
    separate: Vec<PageId>,
    favorites: Vec<PageId>,
    pub until: f64,
}

impl Window {
    /// Opens the menu of a page, at a point of the window or under its button.
    pub fn open_page_menu(&mut self, spot: Spot, at: Option<[f32; 2]>) {
        let is_open = self.sidebar.menu.as_ref().is_some_and(|menu| menu.spot == spot && menu.at == at);
        self.sidebar.menu = (!is_open).then_some(Menu { spot, at });
    }

    /// The page another one is in, whatever the group of its line.
    fn parent(&self, (_, path): &Spot) -> Option<PageId> {
        path.parent().or_else(|| pages::find(path.page()).parent())
    }

    pub fn duplicate(&mut self, spot: &Spot, tx: &mut Tx) {
        self.save();
        let page = spot.1.page();
        let above = pages::find(page);
        let copy = pages::copy(page, above.above(), tx.unix_ms() as u64);
        self.put_after(copy, page, self.parent(spot), tx);
        self.sidebar.added();
        tx.animated();
    }

    pub fn toggle_favorite(&mut self, page: PageId, tx: &mut Tx) {
        let mut favorites = without(pages::favorites(), page);
        if !self.sidebar.is_favorite(page) {
            favorites.push(page);
        }
        pages::set_favorites(&favorites);
        self.sidebar.added();
        tx.animated();
    }

    // ---- its title ----

    pub fn start_renaming(&mut self, spot: Spot, tx: &mut Tx) {
        self.save();
        let mut text = TextEdit::new(pages::saved_page(spot.1.page()).title);
        text.set_selection(0, text.text.len());
        self.sidebar.renaming = Some(Renaming { spot, text });
        tx.focus_when_shown("rename", false);
    }

    /// Takes the title that was typed, or leaves the old one. Gives the
    /// keyboard back to the page if it is still in the field.
    pub fn end_renaming(&mut self, take: bool, give_back: bool, tx: &mut Tx) {
        let Some(Renaming { spot, text }) = self.sidebar.renaming.take() else { return };
        if take {
            let title = text.text.replace(['\n', '\r', '\t'], " ").trim().to_owned();
            self.change_page(spot.1.page(), tx, |ed| {
                let mut page = ed.page().clone();
                page.title = title;
                ed.set_page(page);
            });
            self.page.name_window(tx);
        }
        if give_back {
            self.page.show(tx);
        }
    }

    // ---- removing ----

    /// Whether a page can be removed: there is always one left.
    pub fn can_remove(&self, spot: &Spot) -> bool {
        self.parent(spot).is_some() || pages::separate().len() > 1
    }

    /// Removes a page with all that are in it. What was saved of them stays,
    /// and for a while there is a button to bring them back.
    pub fn remove(&mut self, spot: &Spot, tx: &mut Tx) {
        if !self.can_remove(spot) {
            return;
        }
        self.save();
        let page = spot.1.page();
        let parent = self.parent(spot);
        let (separate, favorites) = (pages::separate(), pages::favorites());
        let mut from = None;
        if let Some(parent) = parent {
            self.change_page(parent, tx, |ed| {
                from = find(ed, page).map(|i| (parent, i, ed.blocks()[i].indent));
            });
        }
        self.take_away(page, parent, tx);
        let gone: HashSet<PageId> = pages::within(page);
        pages::set_favorites(&favorites.iter().copied().filter(|id| !gone.contains(id)).collect::<Vec<_>>());

        let title = shown_title(&pages::saved_page(page)).to_owned();
        tx.announce(format!("{title} removed"), LiveRegion::Polite);
        self.removed = Some(Removed { page, title, from, separate, favorites, until: tx.clock() + UNDO });
        self.sidebar.added();
        self.leave_removed(page, tx);
        tx.animated();
        tx.request_poll();
    }

    pub fn undo_remove(&mut self, tx: &mut Tx) {
        let Some(Removed { page, from, separate, favorites, .. }) = self.removed.take() else { return };
        match from {
            Some((parent, at, indent)) => self.change_page(parent, tx, |ed| {
                if find(ed, page).is_none() {
                    ed.insert_page(at, indent, page);
                }
            }),
            None => pages::set_separate(&separate),
        }
        pages::set_favorites(&favorites);
        self.sidebar.added();
        tx.animated();
    }
}

#[cfg(test)]
mod tests {
    use rune::Mods;

    use super::*;
    use crate::moves::tests::{A, B, C, HOME, app, listed};
    use crate::pages::Path;
    use crate::sidebar::Group;

    fn spot(pages: &[PageId]) -> Spot {
        (Group::Pages, pages[1..].iter().copied().fold(Path::to(pages[0]), Path::then))
    }

    #[test]
    fn a_removed_page_can_be_brought_back() {
        let mut app = app();
        app.update(|w, tx| {
            w.toggle_favorite(B, tx);
            w.sidebar.learn();
            w.go(Path::to(HOME).then(A).then(B), Mods::NONE, tx);
            w.remove(&spot(&[HOME, A]), tx);
            assert_eq!(w.page.pages.path, Path::to(HOME), "what was open is gone: up to what it was in");
            assert!(!w.tabs.shown().can_go(false), "nor can one go back to it");
        });
        assert_eq!(listed(&mut app, Group::Pages), "0 3");
        assert_eq!(listed(&mut app, Group::Favorites), "", "nor is one in it a favorite");
        app.update(|w, tx| w.undo_remove(tx));
        assert_eq!(listed(&mut app, Group::Pages), "0 .1 ..2 3");
        assert_eq!(listed(&mut app, Group::Favorites), "2");
    }

    #[test]
    fn one_page_is_always_left() {
        let mut app = app();
        app.update(|w, tx| w.remove(&spot(&[HOME]), tx));
        assert_eq!(listed(&mut app, Group::Pages), "3", "also the first one can go");
        app.update(|w, tx| {
            assert_eq!(w.page.pages.open(), C);
            w.remove(&spot(&[C]), tx);
            assert_eq!(pages::home(), Path::to(C));
        });
        assert_eq!(listed(&mut app, Group::Pages), "3");
    }

    #[test]
    fn a_copy_is_below_the_page() {
        let mut app = app();
        app.update(|w, tx| {
            w.start_renaming(spot(&[HOME, A]), tx);
            w.sidebar.renaming.as_mut().unwrap().text = TextEdit::new("Name");
            w.end_renaming(true, true, tx);
            w.duplicate(&spot(&[HOME, A]), tx);
            w.duplicate(&(Group::Favorites, Path::to(C)), tx);
        });
        listed(&mut app, Group::Pages);
        app.update(|w, _| {
            let lines = w.sidebar.lines(Group::Pages);
            let titles: Vec<&str> = lines.iter().map(|line| shown_title(line.page)).collect();
            assert_eq!(titles, ["Untitled", "Name", "Untitled", "Name (copy)", "Untitled", "Untitled (copy)"]);
        });
    }
}
