//! Dragging pages: in the sidebar, in the text, and from one to the other. A
//! page is in another by a block that leads to it, so that block is what
//! moves, from document to document. The favorites are only a list: a page put
//! there stays where it is as well.

use std::collections::HashSet;

use notely_core::{Editor, Kind, Page, PageId};
use rune::{Drag, ElementInfo, Phase, Tx};

use crate::doc::{DRAG, scroll_at_edge};
use crate::pages::{self, Closed};
use crate::sidebar::{GROUPS, Group, Spot};
use crate::view::{SIDEBAR_LIST, group_key, line_key};
use crate::window::{Pane, Window};

/// A page that is dragged, and where from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Dragged {
    pub page: PageId,
    pub from: From,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    /// The page it is in.
    Page(PageId),
    /// The list of the pages that are in no other.
    Separate,
    Favorites,
}

impl Dragged {
    /// The page of a line of the sidebar.
    pub fn at((group, path): &Spot) -> Dragged {
        let from = match (path.parent(), group) {
            (Some(page), _) => From::Page(page),
            (None, Group::Pages) => From::Separate,
            (None, Group::Favorites) => From::Favorites,
        };
        Dragged { page: path.page(), from }
    }
}

/// Where a page would go.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Target {
    /// In front of the page of a line, in the same page or list as that.
    Before(Spot),
    After(Spot),
    /// Into the page of a line.
    Into(Spot),
    /// After all others of a group.
    End(Group),
    /// Into the text of an open page, in front of this block.
    Text(Pane, usize),
}

/// A drag that is under way.
pub struct Carried {
    pub what: Dragged,
    /// The page, unless the editor it is from shows it.
    pub page: Option<Page>,
    /// Where the pointer is, in the window.
    pub at: [f32; 2],
    /// The page and all that are in it: it cannot go into those.
    inside: HashSet<PageId>,
}

/// How much of a line, at its top and at its bottom, stands for the place
/// between it and the next one.
const EDGE: f32 = 0.27;

/// A place in a document or a list: beside a page, or at the end.
#[derive(Clone, Copy)]
enum Place {
    Beside(PageId, bool),
    /// In front of a block.
    Block(usize),
    End,
}

impl Window {
    /// The line or the link of a page is dragged.
    pub fn drag_page(&mut self, what: Dragged, d: &Drag, tx: &mut Tx) {
        match d.phase {
            Phase::Move if self.carried.is_some() || d.dx.hypot(d.dy) >= DRAG => {
                if self.carried.is_none() {
                    self.carry(what, true);
                }
                self.carry_to(d.window_point(), None, tx);
            }
            Phase::Up if self.carried.is_some() => self.let_go(d.cancelled(), tx),
            _ => {}
        }
    }

    /// Whether a press is one, and not the end of a drag: Rune tells of both.
    pub fn is_click(&self, tx: &Tx) -> bool {
        self.carried.is_none() && self.dropped != Some(tx.clock())
    }

    /// The handle of a block is dragged. That of a page can also go to the
    /// sidebar and to the other editor.
    pub fn grip(&mut self, pane: Pane, block: u32, d: &Drag, tx: &mut Tx) {
        let page = pane.doc(self).and_then(|doc| {
            let page = doc.lone_page(block)?;
            Some(Dragged { page, from: From::Page(doc.pages.open()) })
        });
        if d.phase == Phase::Up && self.sidebar_or_text().is_some() && !d.cancelled() {
            if let Some(doc) = pane.doc_mut(self) {
                doc.moving = None;
            }
            return self.let_go(false, tx);
        }
        pane.run(self, tx, |s, tx| s.grip(block, d, tx));
        match (d.phase, page) {
            (Phase::Move, Some(page)) if pane.doc(self).is_some_and(|doc| doc.moving.is_some()) => {
                if self.carried.is_none() {
                    self.carry(page, false);
                }
                self.carry_to(d.window_point(), Some(pane), tx);
            }
            (Phase::Up, _) => self.let_go(true, tx),
            _ => {}
        }
    }

    /// One of several selected blocks is dragged, which moves them all, or
    /// clicked.
    pub fn grab(&mut self, pane: Pane, block: u32, d: &Drag, tx: &mut Tx) {
        let still = pane.doc(self).is_some_and(|doc| doc.moving.is_none());
        if d.phase == Phase::Up && still && !d.cancelled() {
            pane.run(self, tx, |s, tx| s.click_selected(block, d, tx));
        } else {
            self.grip(pane, block, d, tx);
        }
    }

    fn sidebar_or_text(&self) -> Option<&Target> {
        self.carried.as_ref().and(self.sidebar.target.as_ref())
    }

    /// `shown` is whether it follows the pointer: that of a handle does as a
    /// block.
    fn carry(&mut self, what: Dragged, shown: bool) {
        // What is in it is looked up in what is saved.
        self.save();
        let page = shown.then(|| pages::saved_page(what.page));
        let inside = pages::within(what.page);
        self.carried = Some(Carried { what, page, at: [0.0; 2], inside });
    }

    /// The page is over a point of the window. An editor whose handle is
    /// dragged finds the place in its own text itself.
    fn carry_to(&mut self, at: [f32; 2], from: Option<Pane>, tx: &mut Tx) {
        let Some(carried) = &mut self.carried else { return };
        carried.at = at;
        let [x, y] = at;
        for pane in [Pane::Peek, Pane::Main] {
            let Some(doc) = pane.doc(self).filter(|_| from != Some(pane)) else { continue };
            if holds(doc.viewport, at) {
                scroll_at_edge(doc.key_of("scroll"), doc.viewport, y, tx);
                break;
            }
        }
        tx.read_elements(move |w: &mut Window, all, tx| {
            let list = rect(all, SIDEBAR_LIST).filter(|&rect| holds(rect, [x, y]));
            if let Some(list) = list {
                scroll_at_edge(SIDEBAR_LIST.to_owned(), list, y, tx);
            }
            let target = if list.is_some() { w.line_at([x, y], all) } else { w.text_at([x, y], from, all) };
            w.aim(target);
            // It does not go to another place in its own page as well.
            if w.sidebar.target.is_some()
                && let Some(moving) = from.and_then(|pane| pane.doc_mut(w)).and_then(|doc| doc.moving.as_mut())
            {
                moving.to = moving.blocks.start;
            }
        });
    }

    /// The drag is over.
    fn let_go(&mut self, cancelled: bool, tx: &mut Tx) {
        let target = self.sidebar.target.take();
        let carried = self.carried.take();
        self.dropped = Some(tx.clock());
        self.docs().for_each(|doc| doc.carry = None);
        if let (Some(carried), Some(target), false) = (carried, target, cancelled) {
            self.drop_page(carried.what, &target, tx);
        }
        tx.animated();
    }

    // ---- what is under the pointer ----

    fn line_at(&self, [x, y]: [f32; 2], all: &[ElementInfo]) -> Option<Target> {
        for group in GROUPS {
            let Some(_) = rect(all, &group_key(group)).filter(|&rect| holds(rect, [x, y])) else { continue };
            let spots: Vec<Spot> = self.sidebar.lines(group).into_iter().map(|line| line.spot).collect();
            let over = spots.iter().enumerate().find_map(|(n, spot)| {
                let rect = rect(all, &line_key(spot)).filter(|&rect| holds(rect, [x, y]))?;
                Some((n, spot, (y - rect[1]) / rect[3]))
            });
            let Some((n, spot, down)) = over else { return Some(Target::End(group)) };
            return Some(match down {
                _ if down < EDGE => Target::Before(spot.clone()),
                _ if down <= 1.0 - EDGE => Target::Into(spot.clone()),
                // Below a page whose inner pages are listed is above the first.
                _ => match spots.get(n + 1).filter(|next| next.1.parent() == Some(spot.1.page())) {
                    Some(first) => Target::Before(first.clone()),
                    None => Target::After(spot.clone()),
                },
            });
        }
        // Below all of them.
        Some(Target::End(Group::Pages))
    }

    fn text_at(&self, at: [f32; 2], from: Option<Pane>, all: &[ElementInfo]) -> Option<Target> {
        let pane = [Pane::Peek, Pane::Main]
            .into_iter()
            .find(|pane| pane.doc(self).is_some_and(|doc| holds(doc.viewport, at)))?;
        let doc = pane.doc(self).filter(|_| from != Some(pane))?;
        Some(Target::Text(pane, doc.block_below(at[1], all)))
    }

    /// Shows where the page would go, if it can.
    fn aim(&mut self, target: Option<Target>) {
        let Some(carried) = &self.carried else { return };
        let page = carried.what.page;
        let target = target.filter(|target| self.can_go(carried, target));
        let text = match target {
            Some(Target::Text(pane, at)) => Some((pane, at)),
            _ => None,
        };
        self.sidebar.target = target;
        for pane in [Pane::Main, Pane::Peek] {
            if let Some(doc) = pane.doc_mut(self) {
                doc.carry = Some((page, text.filter(|&(over, _)| over == pane).map(|(_, at)| at)));
            }
        }
    }

    /// Not into itself, nor into a page that is in it, nor where it is.
    fn can_go(&self, carried: &Carried, target: &Target) -> bool {
        let page = carried.what.page;
        let can_be_in = |id: &PageId| !carried.inside.contains(id);
        match target {
            Target::Before((_, path)) | Target::After((_, path)) => {
                path.page() != page && path.parent().as_ref().is_none_or(can_be_in)
            }
            Target::Into((_, path)) => can_be_in(&path.page()) && carried.what.from != From::Page(path.page()),
            Target::End(_) => true,
            Target::Text(pane, _) => pane.doc(self).is_some_and(|doc| can_be_in(&doc.pages.open())),
        }
    }

    // ---- moving ----

    fn drop_page(&mut self, Dragged { page, from }: Dragged, target: &Target, tx: &mut Tx) {
        let beside = |(_, path): &Spot, after: bool| (path.parent(), Place::Beside(path.page(), after));
        let is_favorite = |(group, path): &Spot| *group == Group::Favorites && path.parent().is_none();
        let (to, place) = match target {
            Target::Before(spot) if is_favorite(spot) => return self.put_in_favorites(page, beside(spot, false).1, tx),
            Target::After(spot) if is_favorite(spot) => return self.put_in_favorites(page, beside(spot, true).1, tx),
            Target::End(Group::Favorites) => return self.put_in_favorites(page, Place::End, tx),
            Target::Before(spot) => beside(spot, false),
            Target::After(spot) => beside(spot, true),
            Target::Into((_, path)) => (Some(path.page()), Place::End),
            Target::End(Group::Pages) => (None, Place::End),
            Target::Text(pane, at) => match pane.doc(self) {
                Some(doc) => (Some(doc.pages.open()), Place::Block(*at)),
                None => return,
            },
        };
        let from = match from {
            From::Page(from) => Some(from),
            From::Separate => None,
            // It is somewhere else, and goes away from there.
            From::Favorites => pages::find(page).parent(),
        };
        // First there, then away: it is never nowhere.
        if from == to {
            self.reorder(to, page, place, tx);
        } else {
            self.put(page, to, place, tx);
            self.take_away(page, from, tx);
        }
        if let Target::Into((group, path)) = target {
            self.sidebar.fold(*group, path.page(), true);
        }
        self.sidebar.added();
        self.paths_changed(page);
        tx.animated();
    }

    fn put_in_favorites(&mut self, page: PageId, place: Place, tx: &mut Tx) {
        pages::set_favorites(&put_beside(pages::favorites(), page, place));
        self.sidebar.added();
        tx.animated();
    }

    fn reorder(&mut self, within: Option<PageId>, page: PageId, place: Place, tx: &mut Tx) {
        match within {
            Some(within) => self.change_page(within, tx, |ed| {
                if let Some(from) = find(ed, page) {
                    ed.move_range(ed.subtree(from), place_in(ed, place).0);
                }
            }),
            None => pages::set_separate(&put_beside(pages::separate(), page, place)),
        }
    }

    /// Puts a page into another one, or among those in no other.
    fn put(&mut self, page: PageId, to: Option<PageId>, place: Place, tx: &mut Tx) {
        match to {
            Some(to) => self.change_page(to, tx, |ed| put_in(ed, page, place)),
            None => pages::set_separate(&put_beside(pages::separate(), page, place)),
        }
    }

    /// The same below another page that is there.
    pub fn put_after(&mut self, page: PageId, sibling: PageId, within: Option<PageId>, tx: &mut Tx) {
        self.put(page, within, Place::Beside(sibling, true), tx);
    }

    /// Takes a page out of the one it is in, or of those in no other.
    pub fn take_away(&mut self, page: PageId, from: Option<PageId>, tx: &mut Tx) {
        match from {
            Some(from) => self.change_page(from, tx, |ed| {
                if let Some(i) = find(ed, page) {
                    ed.remove_block(i);
                }
            }),
            None => pages::set_separate(&without(pages::separate(), page)),
        }
    }

    /// Changes the document of a page, whether it is open or not.
    pub fn change_page(&mut self, id: PageId, tx: &mut Tx, change: impl FnOnce(&mut Editor)) {
        if let Some(doc) = self.docs().find(|doc| doc.pages.open() == id) {
            doc.change_in_place(tx, change);
            return doc.save();
        }
        let mut page = self.closed.remove(&id).unwrap_or_else(|| Closed::read(id));
        change(&mut page.ed);
        page.saver.save(id, &page.ed);
        self.sidebar.know(id, &page.ed);
        self.docs().for_each(|doc| doc.pages.know(id, page.ed.page()));
        self.tabs.know(id, page.ed.page());
        self.closed.insert(id, page);
    }

    /// `moved` is in another page now: so is the way to all that is in it.
    fn paths_changed(&mut self, moved: PageId) {
        for path in self.tabs.paths() {
            if path.has(moved) {
                *path = pages::find(path.page());
            }
        }
        let path = self.tabs.shown().path.clone();
        self.page.pages = self.page.pages.at(path, self.page.ed.blocks());
        self.tabs.save();
    }
}

fn holds([left, top, w, h]: [f32; 4], [x, y]: [f32; 2]) -> bool {
    (left..left + w).contains(&x) && (top..top + h).contains(&y)
}

fn rect(all: &[ElementInfo], key: &str) -> Option<[f32; 4]> {
    all.iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect)
}

// ---- in a document ----

/// The block that leads to a page.
pub fn find(ed: &Editor, page: PageId) -> Option<usize> {
    ed.blocks().iter().position(|b| b.kind == Kind::Page(page))
}

/// The index and indent for a block. At the end it is before an empty line
/// that is there to write on.
fn place_in(ed: &Editor, place: Place) -> (usize, u8) {
    let blocks = ed.blocks();
    let last = &blocks[blocks.len() - 1];
    let is_blank = last.kind == Kind::Paragraph && last.text.is_empty();
    let end = (blocks.len() - usize::from(is_blank), 0);
    match place {
        Place::Beside(sibling, after) => match find(ed, sibling) {
            Some(i) => (if after { ed.subtree(i).end } else { i }, blocks[i].indent),
            None => end,
        },
        Place::Block(i) => blocks.get(i).map_or((blocks.len(), 0), |b| (i, b.indent)),
        Place::End => end,
    }
}

/// Once is enough for a page.
fn put_in(ed: &mut Editor, page: PageId, place: Place) {
    if find(ed, page).is_none() {
        let (at, indent) = place_in(ed, place);
        ed.insert_page(at, indent, page);
    }
}

// ---- in a list of pages ----

pub fn without(mut list: Vec<PageId>, page: PageId) -> Vec<PageId> {
    list.retain(|&other| other != page);
    list
}

fn put_beside(list: Vec<PageId>, page: PageId, place: Place) -> Vec<PageId> {
    let mut list = without(list, page);
    let at = match place {
        Place::Beside(sibling, after) => {
            list.iter().position(|&other| other == sibling).map(|at| at + usize::from(after))
        }
        Place::Block(_) | Place::End => None,
    };
    list.insert(at.unwrap_or(list.len()), page);
    list
}

#[cfg(test)]
pub mod tests {
    use rune::{Env, Runtime};

    use super::*;
    use crate::pages::Path;
    use crate::tabs::Tabs;

    pub const HOME: PageId = PageId::FIRST;
    pub const A: PageId = PageId(1);
    pub const B: PageId = PageId(2);
    pub const C: PageId = PageId(3);

    /// Home with A in it, which has B in it, and C apart. Home is open.
    pub fn app() -> Runtime<Window> {
        for page in [HOME, A, B] {
            pages::make(page);
        }
        pages::make_separate(C);
        let mut app =
            Runtime::new(Window::new(Tabs::new(Path::to(HOME))), crate::view::view, (900.0, 700.0), Env::default());
        app.update(|w, tx| {
            w.put(A, Some(HOME), Place::End, tx);
            w.put(B, Some(A), Place::End, tx);
            w.toggle_sidebar(tx);
            w.sidebar.fold(Group::Pages, A, true);
        });
        app
    }

    /// The pages of a group, as saved, each with a dot for every one it is in.
    pub fn listed(app: &mut Runtime<Window>, group: Group) -> String {
        let mut listed = String::new();
        app.update(|w, _| {
            w.save();
            w.sidebar.forget();
            w.sidebar.learn();
            let line = |(_, path): &Spot| format!("{}{}", ".".repeat(path.above().len()), path.page());
            listed = w.sidebar.lines(group).iter().map(|one| line(&one.spot)).collect::<Vec<_>>().join(" ");
        });
        listed
    }

    /// The pages after one was dropped, if it can go there.
    fn after(app: &mut Runtime<Window>, from: &Spot, target: Target) -> String {
        app.update(|w, tx| {
            w.carry(Dragged::at(from), true);
            w.aim(Some(target));
            w.let_go(false, tx);
        });
        listed(app, Group::Pages)
    }

    fn spot(pages: &[PageId]) -> Spot {
        (Group::Pages, pages[1..].iter().copied().fold(Path::to(pages[0]), Path::then))
    }

    #[test]
    fn a_page_goes_into_another_out_of_it_and_beside_it() {
        let (home, a, b, c) = (spot(&[HOME]), spot(&[HOME, A]), spot(&[HOME, A, B]), spot(&[C]));
        let mut app = app();
        assert_eq!(after(&mut app, &a, Target::Into(b.clone())), "0 .1 ..2 3", "not into one that is in it");
        assert_eq!(after(&mut app, &a, Target::Before(a.clone())), "0 .1 ..2 3", "nor beside itself");
        assert_eq!(after(&mut app, &c, Target::Before(home.clone())), "3 0 .1 ..2");
        assert_eq!(after(&mut app, &c, Target::After(home.clone())), "0 .1 ..2 3");
        assert_eq!(after(&mut app, &c, Target::Before(b.clone())), "0 .1 ..3 ..2");
        assert_eq!(after(&mut app, &spot(&[HOME, A, C]), Target::After(b.clone())), "0 .1 ..2 ..3");
        assert_eq!(after(&mut app, &b, Target::End(Group::Pages)), "0 .1 ..3 2");
        assert_eq!(after(&mut app, &spot(&[HOME, A, C]), Target::Into(spot(&[B]))), "0 .1 2 .3");
        // Also the page all are in at first.
        assert_eq!(after(&mut app, &home, Target::Into(spot(&[B]))), "2 .3 .0 ..1");
    }

    #[test]
    fn a_page_goes_into_the_text() {
        let mut app = app();
        app.update(|w, _| w.page.ed.insert_text("text"));
        assert_eq!(after(&mut app, &spot(&[C]), Target::Text(Pane::Main, 0)), "0 .3 .1 ..2");
        assert_eq!(after(&mut app, &spot(&[HOME, C]), Target::Text(Pane::Main, 9)), "0 .1 ..2 .3");
        assert_eq!(after(&mut app, &spot(&[HOME]), Target::Text(Pane::Main, 0)), "0 .1 ..2 .3", "not into itself");
    }

    #[test]
    fn favorites_are_only_a_list() {
        let mut app = app();
        let end = Target::End(Group::Favorites);
        assert_eq!(after(&mut app, &spot(&[HOME, A, B]), end.clone()), "0 .1 ..2 3", "it stays where it is");
        after(&mut app, &spot(&[C]), end);
        assert_eq!(listed(&mut app, Group::Favorites), "2 3");
        let favorite = |page: PageId| (Group::Favorites, Path::to(page));
        after(&mut app, &favorite(C), Target::Before(favorite(B)));
        assert_eq!(listed(&mut app, Group::Favorites), "3 2");
        // A is what B is in, which the way from the favorite does not tell.
        assert_eq!(after(&mut app, &spot(&[HOME, A]), Target::Into(favorite(B))), "0 .1 ..2 3");
        // Dropped among the pages, it moves as from its line there.
        assert_eq!(after(&mut app, &favorite(B), Target::Before(spot(&[C]))), "0 .1 2 3");
        assert_eq!(listed(&mut app, Group::Favorites), "3 2");
    }

    #[test]
    fn the_way_to_an_open_page_follows() {
        let mut app = app();
        app.update(|w, tx| w.go(Path::to(HOME).then(A).then(B), rune::Mods::NONE, tx));
        after(&mut app, &spot(&[HOME, A]), Target::End(Group::Pages));
        app.update(|w, _| {
            assert_eq!(w.page.pages.path, Path::to(A).then(B));
            assert_eq!(w.tabs.shown().path, Path::to(A).then(B));
        });
    }

    #[test]
    fn a_page_is_put_before_the_empty_line_at_the_end() {
        let mut ed = Editor::default();
        ed.insert_text("text");
        put_in(&mut ed, A, Place::End);
        ed.focus_end();
        put_in(&mut ed, B, Place::End);
        put_in(&mut ed, B, Place::End);
        let kinds: Vec<Kind> = ed.blocks().iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [Kind::Paragraph, Kind::Page(A), Kind::Page(B), Kind::Paragraph]);
    }
}
