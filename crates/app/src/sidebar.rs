//! What the sidebar lists: the favorites and all pages, each with those in it.
//! What is in a page is read when it comes to be listed, and follows the
//! editors of the open ones.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use notely_core::{Editor, Page, PageId};
use rune::TextEdit;

use crate::moves::Target;
use crate::pages::{self, Path};
use crate::storage;

/// Where it is saved whether it is shown, and which pages are unfolded.
const SAVED: &str = "sidebar";

/// The lists of pages. Each page is listed with those in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Group {
    /// Pages of any kind, picked by the user.
    Favorites,
    /// The pages that are in no other.
    Pages,
}

pub const GROUPS: [Group; 2] = [Group::Favorites, Group::Pages];

/// A line of the sidebar: the way to its page, from the one its group has.
pub type Spot = (Group, Path);

pub struct Sidebar {
    /// Shown beside the page.
    docked: bool,
    /// Shown over the page, in a window too narrow for both.
    over: bool,
    /// Whether the window is that narrow, as last drawn.
    pub narrow: Cell<bool>,
    /// The groups whose pages are not listed.
    folded: HashSet<Group>,
    /// Where a page that is dragged would go.
    pub target: Option<Target>,
    pub menu: Option<Menu>,
    pub renaming: Option<Renaming>,
    /// The pages whose inner pages are listed too.
    unfolded: HashSet<(Group, PageId)>,
    /// The pages of each group.
    favorites: Vec<PageId>,
    separate: Vec<PageId>,
    known: HashMap<PageId, Entry>,
    /// Something may be listed that is not known.
    stale: bool,
}

/// The open menu of a page.
pub struct Menu {
    pub spot: Spot,
    /// Where it was asked for, in the window, if not with the button.
    pub at: Option<[f32; 2]>,
}

/// The title being typed in a line.
pub struct Renaming {
    pub spot: Spot,
    pub text: TextEdit,
}

/// What is known of a page.
struct Entry {
    page: Page,
    /// The pages it leads to, each once.
    inner: Vec<PageId>,
    /// The version of the document this is from, if it is open.
    version: Option<u32>,
}

/// A page in the list.
pub struct Line<'a> {
    pub spot: Spot,
    pub page: &'a Page,
    /// Whether the pages in it are listed, if there are any.
    pub unfolded: Option<bool>,
}

impl Default for Sidebar {
    fn default() -> Sidebar {
        Sidebar {
            docked: false,
            over: false,
            narrow: Cell::new(false),
            folded: HashSet::new(),
            target: None,
            menu: None,
            renaming: None,
            unfolded: HashSet::from([(Group::Pages, PageId::FIRST)]),
            favorites: Vec::new(),
            separate: Vec::new(),
            known: HashMap::new(),
            stale: true,
        }
    }
}

/// What tells the groups apart in what is saved.
fn sign(group: Group) -> &'static str {
    match group {
        Group::Favorites => "*",
        Group::Pages => "",
    }
}

impl Sidebar {
    pub fn load() -> Sidebar {
        let first = Sidebar::default();
        let Some(saved) = storage::load(SAVED) else { return first };
        let mut sidebar = Sidebar { docked: saved.starts_with("shown"), unfolded: HashSet::new(), ..first };
        for word in saved.split(' ').skip(1) {
            let (group, word) = word.strip_prefix('*').map_or((Group::Pages, word), |rest| (Group::Favorites, rest));
            if word == "folded" {
                sidebar.folded.insert(group);
            } else if let Ok(id) = word.parse() {
                sidebar.unfolded.insert((group, id));
            }
        }
        sidebar
    }

    /// "shown" or "hidden", then for each folded group its sign and "folded",
    /// and for each unfolded page the sign of its group and its id.
    fn save(&self) {
        let folded = self.folded.iter().map(|&group| format!("{}folded", sign(group)));
        let unfolded = self.unfolded.iter().map(|(group, id)| format!("{}{id}", sign(*group)));
        let mut words: Vec<String> = folded.chain(unfolded).collect();
        words.sort();
        words.insert(0, if self.docked { "shown" } else { "hidden" }.to_owned());
        // Losing it costs little.
        let _ = storage::save(SAVED, &words.join(" "));
    }

    pub fn is_shown(&self) -> bool {
        if self.narrow.get() { self.over } else { self.docked }
    }

    pub fn toggle(&mut self) {
        (self.menu, self.renaming) = (None, None);
        if self.narrow.get() {
            self.over = !self.over;
        } else {
            self.docked = !self.docked;
            self.save();
        }
    }

    pub fn is_folded(&self, group: Group) -> bool {
        self.folded.contains(&group)
    }

    /// Lists the pages of a group, or not.
    pub fn toggle_group(&mut self, group: Group) {
        if !self.folded.remove(&group) {
            self.folded.insert(group);
        }
        self.stale = true;
        self.save();
    }

    /// Puts it away if it is over the page. False if it was not.
    pub fn uncover(&mut self) -> bool {
        self.narrow.get() && std::mem::take(&mut self.over)
    }

    pub fn fold(&mut self, group: Group, id: PageId, unfold: bool) {
        let line = (group, id);
        let changed = if unfold { self.unfolded.insert(line) } else { self.unfolded.remove(&line) };
        if changed {
            self.stale = true;
            self.save();
        }
    }

    /// Unfolds the pages on the way to one, so that it is listed.
    pub fn reveal(&mut self, path: &Path) {
        path.above().iter().for_each(|&id| self.fold(Group::Pages, id, true));
    }

    pub fn is_favorite(&self, id: PageId) -> bool {
        self.favorites.contains(&id)
    }

    // ---- what is in the pages ----

    /// Takes over what is in an open page, if that changed.
    pub fn know(&mut self, id: PageId, ed: &Editor) {
        let version = Some(ed.version());
        if self.known.get(&id).is_none_or(|entry| entry.version != version) {
            self.known.insert(id, Entry { version, ..Entry::of(ed) });
            self.stale = true;
        }
    }

    /// There is a page more, or one is in another place.
    pub fn added(&mut self) {
        self.stale = true;
    }

    /// Another tab of the browser may have changed any page.
    pub fn forget(&mut self) {
        self.known.clear();
        self.stale = true;
    }

    /// Reads the pages that are listed and not known. True if the list may
    /// have changed.
    pub fn learn(&mut self) -> bool {
        if !self.is_shown() || !std::mem::take(&mut self.stale) {
            return false;
        }
        (self.favorites, self.separate) = (pages::favorites(), pages::separate());
        for group in GROUPS {
            let mut paths: Vec<Path> = self.pages(group).iter().copied().map(Path::to).collect();
            while let Some(path) = paths.pop() {
                let id = path.page();
                let entry = self.known.entry(id).or_insert_with(|| Entry::of(&pages::Closed::read(id).ed));
                if self.unfolded.contains(&(group, id)) {
                    paths.extend(entry.within(&path));
                }
            }
        }
        true
    }

    /// The pages of a group, without those in them.
    pub fn pages(&self, group: Group) -> &[PageId] {
        match group {
            Group::Favorites => &self.favorites,
            Group::Pages => &self.separate,
        }
    }

    /// The pages a group lists, from the top.
    pub fn lines(&self, group: Group) -> Vec<Line<'_>> {
        let mut lines = Vec::new();
        if !self.is_folded(group) {
            self.pages(group).iter().for_each(|&id| self.list((group, Path::to(id)), &mut lines));
        }
        lines
    }

    fn list<'a>(&'a self, spot: Spot, lines: &mut Vec<Line<'a>>) {
        let (group, path) = &spot;
        let Some(entry) = self.known.get(&path.page()) else { return };
        let inner: Vec<Spot> = entry.within(path).map(|path| (*group, path)).collect();
        let unfolded = self.unfolded.contains(&(*group, path.page()));
        lines.push(Line { spot, page: &entry.page, unfolded: (!inner.is_empty()).then_some(unfolded) });
        if unfolded {
            inner.into_iter().for_each(|spot| self.list(spot, lines));
        }
    }
}

impl Entry {
    fn of(ed: &Editor) -> Entry {
        let mut seen = HashSet::new();
        let inner = pages::links(ed.blocks()).filter(|&id| seen.insert(id)).collect();
        Entry { page: ed.page().clone(), inner, version: None }
    }

    /// The ways to the pages in this one, which `path` leads to. One that it
    /// is itself in is left out: that would go on for ever.
    fn within(&self, path: &Path) -> impl Iterator<Item = Path> {
        self.inner.iter().filter(|&&id| !path.has(id)).map(|&id| path.clone().then(id))
    }
}

#[cfg(test)]
mod tests {
    use notely_core::{Block, Kind, RichText, store};

    use super::*;

    /// Saves a page that leads to others.
    fn save(id: u64, title: &str, inner: &[u64]) {
        let page = Page { title: title.into(), ..Page::default() };
        let blocks: Vec<Block> =
            inner.iter().map(|&id| Block::new(Kind::Page(PageId(id)), RichText::default())).collect();
        storage::save(&pages::name(PageId(id)), &store::save(&page, &blocks)).unwrap();
    }

    fn listed(sidebar: &mut Sidebar) -> String {
        sidebar.learn();
        let line = |line: &Line| format!("{}{}", ".".repeat(line.spot.1.above().len()), line.page.title);
        let of = |group| sidebar.lines(group).iter().map(line).collect::<Vec<_>>().join(" ");
        [of(Group::Favorites), of(Group::Pages)].join(" ").trim_start().to_owned()
    }

    #[test]
    fn pages_are_listed_as_they_are_in_each_other() {
        save(0, "home", &[1, 2, 1]);
        // It leads back up, and to itself.
        save(1, "a", &[3, 0, 1]);
        save(2, "b", &[]);
        save(3, "c", &[]);
        let mut sidebar = Sidebar::load();
        assert_eq!(listed(&mut sidebar), "", "nothing is read while it is not shown");
        sidebar.toggle();
        assert_eq!(listed(&mut sidebar), "home .a .b");
        assert_eq!(
            sidebar.lines(Group::Pages).iter().map(|line| line.unfolded).collect::<Vec<_>>(),
            [Some(true), Some(false), None]
        );
        sidebar.reveal(&Path::to(PageId::FIRST).then(PageId(1)).then(PageId(3)));
        assert_eq!(listed(&mut sidebar), "home .a ..c .b");
        assert_eq!(listed(&mut Sidebar::load()), "home .a ..c .b", "it is as it was left");
        sidebar.fold(Group::Pages, PageId::FIRST, false);
        assert_eq!(listed(&mut sidebar), "home");
        pages::make_separate(PageId(9));
        sidebar.added();
        assert_eq!(listed(&mut sidebar), "home ", "one more, without a title");
    }

    #[test]
    fn favorites_come_first_and_fold_by_themselves() {
        save(0, "home", &[1]);
        save(1, "a", &[2]);
        save(2, "b", &[]);
        pages::set_favorites(&[PageId(1)]);
        let mut sidebar = Sidebar::load();
        sidebar.toggle();
        assert_eq!(listed(&mut sidebar), "a home .a");
        sidebar.fold(Group::Favorites, PageId(1), true);
        assert_eq!(listed(&mut sidebar), "a .b home .a");
        sidebar.toggle_group(Group::Pages);
        assert_eq!(listed(&mut sidebar), "a .b ", "one group is folded");
        assert_eq!(listed(&mut Sidebar::load()), "a .b ", "and stays so");
    }

    #[test]
    fn the_list_follows_an_open_page() {
        save(0, "home", &[1]);
        save(1, "a", &[]);
        let mut sidebar = Sidebar::load();
        sidebar.toggle();
        assert_eq!(listed(&mut sidebar), "home .a");
        let mut ed = pages::Closed::read(PageId::FIRST).ed;
        ed.set_page(Page { title: "house".into(), ..Page::default() });
        sidebar.know(PageId::FIRST, &ed);
        assert_eq!(listed(&mut sidebar), "house .a");
        ed.delete_blocks(0..1);
        sidebar.know(PageId::FIRST, &ed);
        assert_eq!(listed(&mut sidebar), "house");
    }

    #[test]
    fn over_the_page_it_is_not_kept() {
        let mut sidebar = Sidebar::load();
        sidebar.narrow.set(true);
        sidebar.toggle();
        assert!(sidebar.is_shown() && !Sidebar::load().docked);
        assert!(sidebar.uncover() && !sidebar.is_shown() && !sidebar.uncover());
    }
}
