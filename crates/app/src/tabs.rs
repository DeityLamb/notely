//! The tabs of the desktop app, in the bar at the top of its window. Each is
//! a page, the pages to go back and forward to, and the one peeked at. The
//! editors are the window's: a page is edited in one place however many tabs
//! show it. In a browser there is one tab here, and the browser's own do all
//! of this.

use notely_core::{Page, PageId};

use crate::pages::{self, Path};
use crate::storage;

/// Whether the window has tabs, and not the browser around it.
pub const IN_WINDOW: bool = cfg!(not(target_arch = "wasm32"));
/// Where the open tabs are saved.
const SAVED: &str = "tabs";

pub struct Tab {
    pub id: u32,
    pub path: Path,
    /// Title and icon of its page.
    pub page: Page,
    /// The way to the page peeked at, while another tab is shown.
    pub peek: Option<Path>,
    back: Vec<Path>,
    forward: Vec<Path>,
}

impl Tab {
    fn new(id: u32, path: Path) -> Tab {
        let page = pages::saved_page(path.page());
        Tab { id, path, page, peek: None, back: Vec::new(), forward: Vec::new() }
    }

    pub fn can_go(&self, forward: bool) -> bool {
        !if forward { &self.forward } else { &self.back }.is_empty()
    }

    /// Before the tab goes on to another page: keeps the one it shows, to go
    /// back to.
    pub fn leave(&mut self) {
        self.back.push(self.path.clone());
        self.forward.clear();
    }

    /// Goes back, or forward again. Gives the way to that page.
    pub fn step(&mut self, forward: bool) -> Option<Path> {
        let (from, to) = match forward {
            true => (&mut self.forward, &mut self.back),
            false => (&mut self.back, &mut self.forward),
        };
        let path = from.pop()?;
        to.push(std::mem::replace(&mut self.path, path.clone()));
        Some(path)
    }
}

/// One tab or more, of which one is shown.
pub struct Tabs {
    all: Vec<Tab>,
    shown: usize,
    /// Id of the tab made last.
    last: u32,
    /// Those closed, the last one at the end, and where each was.
    closed: Vec<(usize, Tab)>,
}

impl Tabs {
    pub fn new(path: Path) -> Tabs {
        Tabs { all: vec![Tab::new(0, path)], shown: 0, last: 0, closed: Vec::new() }
    }

    pub fn all(&self) -> &[Tab] {
        &self.all
    }

    pub fn shown(&self) -> &Tab {
        &self.all[self.shown]
    }

    pub fn shown_mut(&mut self) -> &mut Tab {
        &mut self.all[self.shown]
    }

    /// The ways to the pages of all tabs, also to those to go back to.
    pub fn paths(&mut self) -> impl Iterator<Item = &mut Path> {
        self.all.iter_mut().flat_map(|tab| [&mut tab.path].into_iter().chain(&mut tab.back).chain(&mut tab.forward))
    }

    /// A page was removed: its tabs show the one it was in, or `home`.
    pub fn forget(&mut self, gone: PageId, home: &Path) {
        for tab in &mut self.all {
            tab.back.retain(|path| !path.has(gone));
            tab.forward.retain(|path| !path.has(gone));
            tab.peek = tab.peek.take().filter(|path| !path.has(gone));
            if tab.path.has(gone) {
                tab.path = tab.path.before(gone).unwrap_or_else(|| home.clone());
                tab.page = pages::saved_page(tab.path.page());
            }
            // No step leads to the page that is shown, or twice to one.
            for steps in [&mut tab.back, &mut tab.forward] {
                steps.dedup();
                while steps.last() == Some(&tab.path) {
                    steps.pop();
                }
            }
        }
        self.closed.retain(|(_, tab)| !tab.path.has(gone));
    }

    /// Adds a tab after the others, which is not shown yet. Gives its id.
    pub fn add(&mut self, path: Path) -> u32 {
        self.last += 1;
        self.all.push(Tab::new(self.last, path));
        self.last
    }

    /// Makes a tab the shown one. False if it is, or is not there.
    pub fn show(&mut self, id: u32) -> bool {
        let to = self.all.iter().position(|tab| tab.id == id);
        let to = to.filter(|&to| to != self.shown);
        self.shown = to.unwrap_or(self.shown);
        to.is_some()
    }

    /// The tab after the shown one, or before it, round from end to end.
    pub fn beside(&self, back: bool) -> u32 {
        let n = self.all.len();
        self.all[(self.shown + if back { n - 1 } else { 1 }) % n].id
    }

    /// The tab a digit stands for: 1 is the first one, and 9 the last one,
    /// however many there are.
    pub fn nth(&self, digit: usize) -> Option<u32> {
        let tab = if digit == 9 { self.all.last() } else { self.all.get(digit.checked_sub(1)?) };
        tab.map(|tab| tab.id)
    }

    /// Takes away a tab, unless it is the only one. One beside it is shown if
    /// it was.
    pub fn remove(&mut self, id: u32) {
        let Some(n) = self.all.iter().position(|tab| tab.id == id).filter(|_| self.all.len() > 1) else { return };
        self.closed.push((n, self.all.remove(n)));
        if n < self.shown || self.shown == self.all.len() {
            self.shown -= 1;
        }
    }

    /// Puts back the tab closed last, where it was, with its history. Gives
    /// its id.
    pub fn reopen(&mut self) -> Option<u32> {
        let (n, tab) = self.closed.pop()?;
        let (n, id) = (n.min(self.all.len()), tab.id);
        self.all.insert(n, tab);
        if n <= self.shown {
            self.shown += 1;
        }
        Some(id)
    }

    /// A page now has this title and icon.
    pub fn know(&mut self, id: PageId, page: &Page) {
        for tab in self.all.iter_mut().filter(|tab| tab.path.page() == id && tab.page != *page) {
            tab.page.clone_from(page);
        }
    }

    // ---- from one run to the next ----

    /// The tabs that were open last, or one with the first page.
    pub fn load() -> Tabs {
        let saved = if IN_WINDOW { storage::load(SAVED) } else { None };
        saved.and_then(|saved| Tabs::parse(&saved, pages::exists)).unwrap_or_else(|| Tabs::new(pages::start()))
    }

    pub fn save(&self) {
        if IN_WINDOW && let Err(err) = storage::save(SAVED, &self.text()) {
            crate::log(&format!("notely: could not save the tabs: {err}"));
        }
    }

    /// Which tab is shown, then a line for each: the pages on the way to its
    /// page, and that.
    fn text(&self) -> String {
        let ways = self.all.iter().map(|tab| {
            let pages: Vec<String> = tab.path.pages().map(|page| page.to_string()).collect();
            pages.join(" ")
        });
        [self.shown.to_string()].into_iter().chain(ways).collect::<Vec<_>>().join("\n")
    }

    fn parse(text: &str, exists: impl Fn(PageId) -> bool) -> Option<Tabs> {
        let mut lines = text.lines();
        let shown: usize = lines.next()?.parse().ok()?;
        let path = |line: &str| {
            let pages = line.split(' ').map(str::parse).collect::<Result<Vec<PageId>, _>>().ok()?;
            let (&first, rest) = pages.split_first()?;
            pages.iter().all(|&page| exists(page)).then(|| rest.iter().copied().fold(Path::to(first), Path::then))
        };
        let mut paths = lines.filter_map(path);
        let mut tabs = Tabs::new(paths.next()?);
        for path in paths {
            tabs.add(path);
        }
        tabs.shown = shown.min(tabs.all.len() - 1);
        Some(tabs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PageId = PageId(1);
    const B: PageId = PageId(2);
    const C: PageId = PageId(3);

    fn to(tab: &mut Tab, page: PageId) {
        tab.leave();
        tab.path = tab.path.clone().then(page);
    }

    #[test]
    fn a_tab_goes_back_and_forward() {
        let mut tab = Tab::new(0, Path::to(A));
        assert!(!tab.can_go(false) && !tab.can_go(true) && tab.step(false).is_none());
        to(&mut tab, B);
        to(&mut tab, C);
        assert_eq!(tab.step(false), Some(Path::to(A).then(B)));
        assert_eq!(tab.step(false), Some(Path::to(A)));
        assert_eq!(tab.step(false), None);
        assert_eq!(tab.step(true), Some(Path::to(A).then(B)));
        assert_eq!(tab.path, Path::to(A).then(B));
        to(&mut tab, A);
        assert!(!tab.can_go(true), "going on forgets what was ahead");
        assert_eq!(tab.step(false), Some(Path::to(A).then(B)));
    }

    #[test]
    fn a_tab_beside_a_closed_one_is_shown() {
        let mut tabs = Tabs::new(Path::to(A));
        let (b, c) = (tabs.add(Path::to(B)), tabs.add(Path::to(C)));
        assert_eq!((tabs.shown().id, tabs.beside(false), tabs.beside(true)), (0, b, c));
        assert_eq!([1, 3, 4, 9, 0].map(|digit| tabs.nth(digit)), [Some(0), Some(c), None, Some(c), None]);
        assert!(tabs.show(b) && !tabs.show(b) && !tabs.show(99));
        tabs.remove(0);
        assert_eq!(tabs.shown().id, b, "closing another tab changes nothing");
        tabs.remove(b);
        assert_eq!(tabs.shown().id, c, "the next one");
        tabs.remove(c);
        assert_eq!(tabs.all().len(), 1, "the last one stays");
        let order = |tabs: &Tabs| tabs.all().iter().map(|tab| tab.id).collect::<Vec<_>>();
        assert_eq!((tabs.reopen(), order(&tabs), tabs.shown().id), (Some(b), vec![b, c], c));
        assert_eq!((tabs.reopen(), order(&tabs), tabs.shown().id), (Some(0), vec![0, b, c], c));
        assert_eq!(tabs.reopen(), None);
    }

    #[test]
    fn tabs_of_a_removed_page_go_up() {
        let mut tabs = Tabs::new(Path::to(A));
        to(tabs.shown_mut(), B);
        to(tabs.shown_mut(), C);
        let other = tabs.add(Path::to(B));
        tabs.forget(B, &Path::to(C));
        assert_eq!(tabs.shown().path, Path::to(A));
        assert!(!tabs.shown().can_go(false), "it is not gone back to from itself");
        tabs.show(other);
        assert_eq!(tabs.shown().path, Path::to(C), "home, from one in no other");
    }

    #[test]
    fn tabs_are_read_as_written() {
        let mut tabs = Tabs::new(Path::to(PageId::FIRST).then(A).then(B));
        let c = tabs.add(Path::to(PageId::FIRST).then(C));
        tabs.show(c);
        let text = tabs.text();
        assert_eq!(text, "1\n0 1 2\n0 3");
        assert_eq!(Tabs::parse(&text, |_| true).unwrap().text(), text);
        assert_eq!(Tabs::parse(&text, |page| page != C).unwrap().text(), "0\n0 1 2", "a page that is gone");
        assert!(Tabs::parse("", |_| true).is_none() && Tabs::parse("0\nx y", |_| true).is_none());
    }
}
