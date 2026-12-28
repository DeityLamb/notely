//! Pages within pages. Each is a document of its own, kept by itself; a page
//! block in one leads to another. One page is open at a time. This is where
//! the others are, what they are called, and going from one to another.

use std::collections::{HashMap, HashSet};

use notely_core::{Block, Editor, Kind, Page, PageId, markdown, store};
use rune::{Key, KeyEvent, KeyPlatform, Tx};

use crate::doc::{Doc, Saver};
use crate::storage;

/// A page as it is while another one is open.
pub struct Closed {
    pub ed: Editor,
    pub saver: Saver,
    /// How far down it was scrolled.
    pub scroll: f32,
}

#[derive(Default)]
pub struct Pages {
    /// The way to the open page from the first one, both included.
    path: Vec<PageId>,
    /// Titles and icons of the pages on the path and in the open page.
    known: HashMap<PageId, Page>,
    /// The pages that were open before, with their undo history.
    closed: HashMap<PageId, Closed>,
}

impl Pages {
    /// Only the page the app starts with: the one its address names, or else
    /// the first one.
    pub fn start() -> (Pages, Closed) {
        let path = find(address());
        let page = Closed::read(path[path.len() - 1]);
        let mut pages = Pages { path, ..Pages::default() };
        pages.learn(page.ed.blocks());
        (pages, page)
    }

    /// A page of its own, for tests: nothing is read from storage.
    #[cfg(test)]
    pub fn only(page: Page, blocks: Vec<Block>) -> (Pages, Closed) {
        let ed = Editor::from_page(page, blocks);
        let pages = Pages { path: vec![PageId::FIRST], ..Pages::default() };
        (pages, Closed { saver: Saver::saved(ed.version()), ed, scroll: 0.0 })
    }

    pub fn open(&self) -> PageId {
        self.path[self.path.len() - 1]
    }

    /// The pages the open one is in, from the first one on.
    pub fn above(&self) -> &[PageId] {
        &self.path[..self.path.len() - 1]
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
        for id in self.path.iter().copied().chain(links(blocks)) {
            self.known.entry(id).or_insert_with(|| {
                let saved = storage::load(&name(id)).unwrap_or_default();
                store::load_page(&mut saved.lines()).unwrap_or_default()
            });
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
    fn read(id: PageId) -> Closed {
        let saved = storage::load(&name(id)).filter(|saved| !saved.is_empty());
        let (page, blocks) = saved.as_deref().and_then(store::load).unwrap_or_else(|| {
            if let Some(saved) = &saved {
                keep_unreadable(id, saved);
            }
            if id == PageId::FIRST { crate::doc::welcome() } else { Default::default() }
        });
        let ed = Editor::from_page(page, blocks);
        Closed { saver: Saver::saved(ed.version()), ed, scroll: 0.0 }
    }
}

const UNTITLED: &str = "Untitled";

pub fn shown_title(page: &Page) -> &str {
    let title = page.title.trim();
    if title.is_empty() { UNTITLED } else { title }
}

/// What a page is saved under.
pub fn name(id: PageId) -> String {
    match id {
        PageId::FIRST => storage::DOCUMENT.to_owned(),
        _ => format!("page-{id}.notely"),
    }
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
fn find(id: PageId) -> Vec<PageId> {
    let mut seen = HashSet::from([PageId::FIRST]);
    let mut paths = vec![vec![PageId::FIRST]];
    while let Some(path) = paths.pop() {
        let last = path[path.len() - 1];
        if last == id {
            return path;
        }
        let blocks = storage::load(&name(last)).and_then(|saved| store::load(&saved)).unwrap_or_default().1;
        let deeper = links(&blocks).filter(|&id| seen.insert(id));
        paths.extend(deeper.map(|id| [path.as_slice(), &[id]].concat()));
    }
    match storage::load(&name(id)) {
        Some(_) => vec![PageId::FIRST, id],
        None => vec![PageId::FIRST],
    }
}

/// The page the browser's address names, in its part after the `#`.
#[cfg(target_arch = "wasm32")]
fn address() -> PageId {
    page_in(&rune::web::current_url().unwrap_or_default())
}

#[cfg(not(target_arch = "wasm32"))]
fn address() -> PageId {
    PageId::FIRST
}

fn page_in(url: &str) -> PageId {
    url.split_once('#').and_then(|(_, id)| id.parse().ok()).unwrap_or(PageId::FIRST)
}

impl Doc {
    /// Makes a page in place of the text from `at` to the caret, and opens it.
    pub fn new_page(&mut self, at: notely_core::Pos, tx: &mut Tx) {
        let id = PageId(tx.unix_ms() as u64);
        self.edit(tx, |ed| ed.run_slash(at, Kind::Page(id)));
        self.open_page(id, tx);
    }

    /// Opens a page that the open one leads to, or that it is in.
    pub fn open_page(&mut self, id: PageId, tx: &mut Tx) {
        let mut path = self.pages.path.clone();
        match path.iter().position(|&above| above == id) {
            Some(n) => path.truncate(n + 1),
            None => path.push(id),
        }
        let address = if id == PageId::FIRST { "./".to_owned() } else { format!("#{id}") };
        if let Err(err) = tx.push_url(&address) {
            crate::log(&format!("notely: could not change the address: {err}"));
        }
        self.switch(path, tx);
    }

    /// The browser went back or forward, or its address was edited.
    pub fn address_changed(&mut self, url: &str, tx: &mut Tx) {
        // The search goes through what is saved.
        self.save();
        let path = find(page_in(url));
        if path.last() != self.pages.path.last() {
            self.switch(path, tx);
        }
    }

    /// Alt+Left goes back, as in a browser: on desktop, to the page above.
    /// Not on a Mac, where it moves the caret by a word.
    pub fn back_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.key != Key::Left || !ev.mods.alt || KeyPlatform::current().mac() {
            return false;
        }
        if cfg!(target_arch = "wasm32") {
            tx.history_back();
        } else if let Some(&above) = self.pages.above().last() {
            self.open_page(above, tx);
        }
        true
    }

    fn switch(&mut self, path: Vec<PageId>, tx: &mut Tx) {
        self.save();
        let mut pages = std::mem::take(&mut self.pages);
        let left = pages.open();
        pages.known.insert(left, self.ed.page().clone());
        pages.path = path;
        let page = pages.closed.remove(&pages.open()).unwrap_or_else(|| Closed::read(pages.open()));
        pages.learn(page.ed.blocks());

        let scroll = page.scroll;
        let old = std::mem::replace(self, Doc::new(pages, page));
        self.keep_window(&old);
        self.emoji = old.emoji;
        self.colors = old.colors;
        self.pages.closed.insert(left, Closed { ed: old.ed, saver: old.saver, scroll: old.scroll });

        self.name_window(tx);
        let page = self.ed.page();
        let is_new = page.title.is_empty() && self.ed.blocks().iter().all(|b| b.text.is_empty() && b.kind.has_text());
        if is_new {
            self.focus_title(tx)
        } else {
            self.show(tx)
        }
        tx.scroll_to_y("scroll", scroll);
        tx.instant();
    }

    /// Names the window, or the browser's tab, after the page.
    pub fn name_window(&self, tx: &mut Tx) {
        let title = self.ed.page().title.trim();
        tx.set_title(if title.is_empty() { "Notely".to_owned() } else { format!("{title} – Notely") });
    }
}
