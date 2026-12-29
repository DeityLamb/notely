//! Pages within pages. Each is a document of its own, kept by itself; a page
//! block in one leads to another. This is where they are kept, what they are
//! called, and the way to each. `window.rs` goes from one to another.

use std::collections::{HashMap, HashSet};

use notely_core::{Block, Editor, Kind, Page, PageId, markdown, store};

use crate::doc::Saver;
use crate::storage;

/// A page that is not shown, as it was left.
pub struct Closed {
    pub ed: Editor,
    pub saver: Saver,
    /// How far down it was scrolled.
    pub scroll: f32,
}

/// The way to a page: the pages it is in, from the first one on, or from the
/// one that was peeked at.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Path {
    above: Vec<PageId>,
    page: PageId,
}

impl Path {
    /// To a page that is in no other.
    pub fn to(page: PageId) -> Path {
        Path { above: Vec::new(), page }
    }

    pub fn page(&self) -> PageId {
        self.page
    }

    pub fn above(&self) -> &[PageId] {
        &self.above
    }

    /// On to a page that this one leads to, or back to one it is in.
    pub fn then(mut self, page: PageId) -> Path {
        match self.above.iter().position(|&above| above == page) {
            Some(n) => self.above.truncate(n),
            None if page != self.page => self.above.push(self.page),
            None => {}
        }
        Path { page, ..self }
    }

    /// Every page on the way, and the page itself.
    pub fn pages(&self) -> impl Iterator<Item = PageId> {
        self.above.iter().copied().chain([self.page])
    }
}

/// What an open page knows of the others.
pub struct Pages {
    /// The way to the open page.
    pub path: Path,
    /// Titles and icons of the pages on the way and of those the open one
    /// leads to.
    known: HashMap<PageId, Page>,
}

impl Pages {
    pub fn new(path: Path) -> Pages {
        Pages { path, known: HashMap::new() }
    }

    /// The same for the page `path` leads to, which has `blocks`.
    pub fn at(&self, path: Path, blocks: &[Block]) -> Pages {
        Pages { path, known: self.known.clone() }.at_blocks(blocks)
    }

    /// With what `blocks` lead to looked up.
    pub fn at_blocks(mut self, blocks: &[Block]) -> Pages {
        self.learn(blocks);
        self
    }

    pub fn open(&self) -> PageId {
        self.path.page()
    }

    /// The title and icon of a page on the path or in the open one.
    pub fn get(&self, id: PageId) -> Option<&Page> {
        self.known.get(&id)
    }

    /// What a page is called, wherever its title is shown.
    pub fn title(&self, id: PageId) -> &str {
        self.get(id).map_or(UNTITLED, shown_title)
    }

    /// Looks up the pages on the path and those that `blocks` lead to, unless
    /// they are known.
    pub fn learn(&mut self, blocks: &[Block]) {
        for id in self.path.pages().chain(links(blocks)).collect::<Vec<_>>() {
            self.known.entry(id).or_insert_with(|| saved_page(id));
        }
    }

    /// A page now has this title and icon.
    pub fn know(&mut self, id: PageId, page: &Page) {
        if self.known.get(&id) != Some(page) {
            self.known.insert(id, page.clone());
        }
    }

    /// Writes the titles into copied Markdown, whose page blocks have none.
    pub fn with_titles(&self, src: String) -> String {
        self.known
            .keys()
            .fold(src, |src, &id| src.replace(&markdown::page_link(id, ""), &markdown::page_link(id, self.title(id))))
    }
}

impl Closed {
    /// A page as it was read from `saved`, if it has been saved.
    pub fn new(ed: Editor, saved: Option<&str>) -> Closed {
        Closed { saver: Saver::new(ed.version(), saved), ed, scroll: 0.0 }
    }

    pub fn read(id: PageId) -> Closed {
        let stored = storage::load(&name(id));
        let saved = stored.as_deref().filter(|saved| !saved.is_empty());
        let (page, blocks) = saved.and_then(store::load).unwrap_or_else(|| {
            if let Some(saved) = saved {
                keep_unreadable(id, saved);
            }
            if id == PageId::FIRST { welcome() } else { Default::default() }
        });
        Closed::new(Editor::from_page(page, blocks), stored.as_deref())
    }
}

const UNTITLED: &str = "Untitled";

pub fn shown_title(page: &Page) -> &str {
    let title = page.title.trim();
    if title.is_empty() { UNTITLED } else { title }
}

/// The document a new user starts with: its heading becomes the page's
/// title, under an icon and a cover.
fn welcome() -> (Page, Vec<Block>) {
    let mut blocks = markdown::parse(notely_core::WELCOME);
    let mut page = Page { icon: "👋".into(), cover: "lavender".into(), ..Page::default() };
    if blocks.first().is_some_and(|b| b.kind == Kind::H1) {
        page.title = blocks.remove(0).text.as_str().to_owned();
    }
    (page, blocks)
}

/// What a page is saved under.
pub fn name(id: PageId) -> String {
    match id {
        PageId::FIRST => storage::DOCUMENT.to_owned(),
        _ => format!("page-{id}.notely"),
    }
}

pub fn exists(id: PageId) -> bool {
    id == PageId::FIRST || storage::load(&name(id)).is_some()
}

/// The title, icon and cover a page was saved with.
pub fn saved_page(id: PageId) -> Page {
    let saved = storage::load(&name(id)).unwrap_or_default();
    store::load_page(&mut saved.lines()).unwrap_or_default()
}

/// Keeps a page this version cannot read under another name: the first
/// change to the one shown instead is saved over it.
fn keep_unreadable(id: PageId, saved: &str) {
    let copy = match id {
        PageId::FIRST => storage::UNREADABLE.to_owned(),
        _ => format!("page-{id}.{}", storage::UNREADABLE),
    };
    let kept = match storage::save(&copy, saved) {
        Ok(()) => format!("it is kept as {copy}"),
        Err(err) => format!("nor keep a copy: {err}"),
    };
    crate::log(&format!("notely: could not read the document; {kept}"));
}

/// The pages that page blocks lead to.
fn links(blocks: &[Block]) -> impl Iterator<Item = PageId> {
    blocks.iter().filter_map(|b| match b.kind {
        Kind::Page(id) => Some(id),
        _ => None,
    })
}

/// The way to a page from the first one, through the saved pages. One that
/// no page leads to any more is taken to be in the first one.
pub fn find(id: PageId) -> Path {
    let first = Path::to(PageId::FIRST);
    let mut seen = HashSet::from([PageId::FIRST]);
    let mut paths = vec![first.clone()];
    while let Some(path) = paths.pop() {
        if path.page() == id {
            return path;
        }
        let saved = storage::load(&name(path.page()));
        let blocks = saved.and_then(|saved| store::load(&saved)).unwrap_or_default().1;
        paths.extend(links(&blocks).filter(|&id| seen.insert(id)).map(|id| path.clone().then(id)));
    }
    if exists(id) { first.then(id) } else { first }
}

/// The way to the page the app starts with: the one the browser's address
/// names, or else the first one.
#[cfg(target_arch = "wasm32")]
pub fn start() -> Path {
    find(page_in(&rune::web::current_url().unwrap_or_default()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start() -> Path {
    Path::to(PageId::FIRST)
}

/// Has the browser go back or forward.
#[cfg(target_arch = "wasm32")]
pub fn browser_step(forward: bool) {
    if let Some(history) = web_sys::window().and_then(|window| window.history().ok()) {
        let _ = if forward { history.forward() } else { history.back() };
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn browser_step(_: bool) {}

/// The page an address names, in its part after the `#`.
pub fn page_in(url: &str) -> PageId {
    url.split_once('#').and_then(|(_, id)| id.parse().ok()).unwrap_or(PageId::FIRST)
}

/// The address of a page, from that of the app.
pub fn address_of(id: PageId) -> String {
    if id == PageId::FIRST { "./".to_owned() } else { format!("#{id}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_goes_on_and_back() {
        let [a, b, c] = [1, 2, 3].map(PageId);
        let path = Path::to(a).then(b).then(c);
        assert_eq!((path.above(), path.page()), (&[a, b][..], c));
        assert_eq!(path.clone().then(c), path, "a page can lead to itself");
        assert_eq!(path.then(b), Path::to(a).then(b));
        assert_eq!(Path::to(a).then(b).then(a), Path::to(a));
    }

    #[test]
    fn new_users_get_the_welcome_page() {
        let (page, blocks) = welcome();
        assert_eq!(page.title, "Welcome to Notely");
        assert!(blocks.iter().any(|b| b.kind == Kind::Math) && blocks.iter().any(|b| b.kind == Kind::Todo));
    }
}
