//! Pages within pages. Each is a document of its own, kept by itself; a page
//! block in one leads to another, and a page that is in no other is separate.
//! This is where they are kept, what they are called, and the way to each.
//! `window.rs` goes from one to another.

use std::collections::{HashMap, HashSet};

use notely_core::{Block, Editor, Kind, Page, PageId, RichText, markdown, store};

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

    /// The page it is in, on this way.
    pub fn parent(&self) -> Option<PageId> {
        self.above.last().copied()
    }

    /// Whether the way leads to a page or through it.
    pub fn has(&self, page: PageId) -> bool {
        self.pages().any(|other| other == page)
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

    /// The way to the page that one on this way is in, if it is on it.
    pub fn before(&self, page: PageId) -> Option<Path> {
        let mut pages = self.pages().take_while(|&other| other != page);
        let first = Path::to(pages.next()?);
        Some(pages.fold(first, Path::then))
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

    /// Its emoji, or nothing.
    pub fn icon(&self, id: PageId) -> &str {
        self.get(id).map_or("", |page| &page.icon)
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

/// Where the separate pages and the favorites are listed.
const SEPARATE: &str = "pages";
const FAVORITES: &str = "favorites";

/// The pages that are in no other, in their order. At first that is one.
pub fn separate() -> Vec<PageId> {
    let ids = listed(SEPARATE);
    if ids.is_empty() { vec![PageId::FIRST] } else { ids }
}

pub fn set_separate(ids: &[PageId]) {
    list(SEPARATE, ids);
}

pub fn favorites() -> Vec<PageId> {
    listed(FAVORITES)
}

pub fn set_favorites(ids: &[PageId]) {
    list(FAVORITES, ids);
}

fn listed(name: &str) -> Vec<PageId> {
    storage::load(name).unwrap_or_default().split(' ').filter_map(|id| id.parse().ok()).collect()
}

fn list(name: &str, ids: &[PageId]) {
    keep(name, &ids.iter().map(PageId::to_string).collect::<Vec<_>>().join(" "));
}

/// The page that new tabs open.
pub fn home() -> Path {
    Path::to(separate()[0])
}

/// A page and all that are in it, or in one of those, as saved.
pub fn within(id: PageId) -> HashSet<PageId> {
    let mut seen = HashSet::from([id]);
    let mut ids = vec![id];
    while let Some(id) = ids.pop() {
        ids.extend(links(Closed::read(id).ed.blocks()).filter(|&id| seen.insert(id)));
    }
    seen
}

/// Copies a page and all that are in it. Links up to the pages `above` it
/// stay as they are. Gives the copy.
pub fn copy(id: PageId, above: &[PageId], now: u64) -> PageId {
    let mut free = (now..).map(PageId).filter(|&id| !exists(id));
    let mut ids = within(id);
    ids.retain(|id| !above.contains(id));
    let copies: HashMap<PageId, PageId> = ids.into_iter().zip(&mut free).collect();
    for (&from, &to) in &copies {
        let ed = Closed::read(from).ed;
        let mut page = ed.page().clone();
        if from == id {
            page.title = format!("{} (copy)", shown_title(&page));
        }
        let mut blocks = ed.blocks().to_vec();
        for block in &mut blocks {
            if let Kind::Page(id) = &mut block.kind {
                *id = copies.get(id).copied().unwrap_or(*id);
            }
        }
        keep(&name(to), &store::save(&page, &blocks));
    }
    copies[&id]
}

/// Makes an empty page, to be led to.
pub fn make(id: PageId) {
    let blocks = [Block::new(Kind::Paragraph, RichText::default())];
    keep(&name(id), &store::save(&Page::default(), &blocks));
}

/// Makes an empty page that is in no other.
pub fn make_separate(id: PageId) {
    make(id);
    set_separate(&separate().into_iter().chain([id]).collect::<Vec<_>>());
}

fn keep(name: &str, text: &str) {
    if let Err(err) = storage::save(name, text) {
        crate::log(&format!("notely: could not make a page: {err}"));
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
pub fn links(blocks: &[Block]) -> impl Iterator<Item = PageId> {
    blocks.iter().filter_map(|b| match b.kind {
        Kind::Page(id) => Some(id),
        _ => None,
    })
}

/// Every saved page that is in no other or in one of those, each once, and
/// the way to it. A page comes before those in it.
pub fn all() -> Vec<(Path, Editor)> {
    let mut ways: Vec<Path> = separate().into_iter().rev().map(Path::to).collect();
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    while let Some(way) = ways.pop() {
        if seen.insert(way.page()) {
            let ed = Closed::read(way.page()).ed;
            let inner: Vec<PageId> = links(ed.blocks()).filter(|id| !seen.contains(id)).collect();
            ways.extend(inner.into_iter().rev().map(|id| way.clone().then(id)));
            all.push((way, ed));
        }
    }
    all
}

/// Where it is saved when pages were last opened, and of how many.
const VISITS: &str = "recent";
const VISITS_KEPT: usize = 100;

/// The pages opened last and when that was, in milliseconds since 1970. The
/// last one comes first.
pub fn visits() -> Vec<(PageId, i64)> {
    let saved = storage::load(VISITS).unwrap_or_default();
    let visit = |line: &str| line.split_once(' ').and_then(|(id, at)| Some((id.parse().ok()?, at.parse().ok()?)));
    saved.lines().filter_map(visit).collect()
}

/// A page is opened now.
pub fn visit(id: PageId, now: i64) {
    let others = visits().into_iter().filter(|(other, _)| *other != id);
    let lines: Vec<String> =
        [(id, now)].into_iter().chain(others).take(VISITS_KEPT).map(|(id, at)| format!("{id} {at}")).collect();
    // Losing it costs little.
    let _ = storage::save(VISITS, &lines.join("\n"));
}

/// The way to a page from one that is in no other, through the saved pages.
/// One that no page leads to any more is in no other. In place of one that is
/// not there it is the way home.
pub fn find(id: PageId) -> Path {
    let mut paths: Vec<Path> = separate().into_iter().map(Path::to).collect();
    let mut seen: HashSet<PageId> = paths.iter().map(Path::page).collect();
    while let Some(path) = paths.pop() {
        if path.page() == id {
            return path;
        }
        let saved = storage::load(&name(path.page()));
        let blocks = saved.and_then(|saved| store::load(&saved)).unwrap_or_default().1;
        paths.extend(links(&blocks).filter(|&id| seen.insert(id)).map(|id| path.clone().then(id)));
    }
    // The address without a page is that of the first one, removed or not.
    if exists(id) && id != PageId::FIRST { Path::to(id) } else { home() }
}

/// The way to the page the app starts with: the one the browser's address
/// names, or else the first one.
#[cfg(target_arch = "wasm32")]
pub fn start() -> Path {
    find(page_in(&rune::web::current_url().unwrap_or_default()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start() -> Path {
    home()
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
    fn a_copy_has_copies_of_what_is_in_it() {
        let [top, a, b] = [1, 2, 3].map(PageId);
        let save = |id: PageId, title: &str, inner: &[PageId]| {
            let blocks: Vec<Block> = inner.iter().map(|&id| Block::new(Kind::Page(id), RichText::default())).collect();
            keep(&name(id), &store::save(&Page { title: title.into(), ..Page::default() }, &blocks));
        };
        save(top, "top", &[a]);
        save(a, "a", &[b, top]);
        save(b, "b", &[a]);
        let copy = copy(a, &[top], 2);
        assert_eq!(saved_page(copy).title, "a (copy)");
        let inner = |id: PageId| links(Closed::read(id).ed.blocks()).collect::<Vec<_>>();
        let [b2, up] = inner(copy)[..] else { panic!("both links") };
        assert!(up == top && ![a, b, top, copy].contains(&b2), "a page of its own in it, and the way up");
        assert_eq!((saved_page(b2).title.as_str(), inner(b2)), ("b", vec![copy]));
        assert_eq!(inner(a), [b, top], "what was copied is as it was");
    }

    #[test]
    fn separate_pages_are_found() {
        let [a, b] = [1, 2].map(PageId);
        make_separate(a);
        make_separate(b);
        assert_eq!(separate(), [PageId::FIRST, a, b]);
        assert_eq!(find(b), Path::to(b));
        make(PageId(3));
        assert_eq!(find(PageId(3)), Path::to(PageId(3)), "one that nothing leads to");
        assert_eq!(find(PageId(4)), Path::to(PageId::FIRST), "one that is not there");
    }

    #[test]
    fn new_users_get_the_welcome_page() {
        let (page, blocks) = welcome();
        assert_eq!(page.title, "Welcome to Notely");
        assert!(blocks.iter().any(|b| b.kind == Kind::Math) && blocks.iter().any(|b| b.kind == Kind::Todo));
    }
}
