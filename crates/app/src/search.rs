//! Search: every page, found by its title and its text, in a dialog over the
//! window. Without anything typed it lists the pages by when they were opened.
//! How it looks is in `view/search.rs`.

use std::ops::Range;

use notely_core::{Editor, PageId, Pos};
use rune::{Key, KeyEvent, LocalTime, Mods, TextEdit, Tx};

use crate::doc::letter;
use crate::pages::{self, Pages, Path, shown_title};
use crate::storage;
use crate::view::{hit_key, shown_key};
use crate::window::Window;

/// Where it is saved that the preview is hidden.
const SAVED: &str = "search";
/// Most pages listed.
const MOST: usize = 100;
/// How many letters of a text are shown before what was found in it, and of
/// all of it.
const BEFORE: usize = 24;
const SHOWN: usize = 160;

pub struct Search {
    pub query: TextEdit,
    /// Only the titles are searched.
    pub titles_only: bool,
    /// The page chosen opens in a new tab.
    pub for_tab: bool,
    /// The page that Enter would open is shown beside the list.
    pub preview: bool,
    /// Those opened last come first.
    pages: Vec<Entry>,
    /// The titles and icons of all of them.
    pub names: Pages,
    pub hits: Vec<Hit>,
    /// The one that Enter would open.
    pub active: usize,
}

/// A page to search in.
pub struct Entry {
    pub path: Path,
    pub ed: Editor,
    /// The title and the text of each block, in small letters.
    title: String,
    texts: Vec<String>,
    /// How long ago it was opened.
    age: &'static str,
}

/// A page that was found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hit {
    page: usize,
    /// The block of its text that has what was typed, unless the title does.
    pub block: Option<usize>,
}

impl Search {
    /// Reads all pages, as they are saved.
    fn new(for_tab: bool, open: PageId, now: i64) -> Search {
        let visits = pages::visits();
        let last = |id: PageId| visits.iter().find(|(visited, _)| *visited == id).map(|&(_, at)| at);
        let mut names = Pages::new(pages::home());
        let mut all: Vec<_> = pages::all().into_iter().map(|(path, ed)| (last(path.page()), path, ed)).collect();
        all.sort_by_key(|&(at, ..)| std::cmp::Reverse(at));
        let entry = |(at, path, ed): (Option<i64>, Path, Editor)| {
            names.know(path.page(), ed.page());
            Entry {
                title: shown_title(ed.page()).to_lowercase(),
                texts: ed.blocks().iter().map(|b| b.text.as_str().to_lowercase()).collect(),
                age: age(day(now), at.map(day)),
                path,
                ed,
            }
        };
        let pages: Vec<Entry> = all.into_iter().map(entry).collect();
        let mut search = Search {
            query: TextEdit::new(""),
            titles_only: false,
            for_tab,
            preview: storage::load(SAVED).as_deref() != Some("no preview"),
            pages,
            names,
            hits: Vec::new(),
            active: 0,
        };
        search.find();
        // The page that is open is the last one opened: Enter is for another.
        let is_open = search.hits.first().is_some_and(|&hit| search.page(hit).path.page() == open);
        search.active = usize::from(is_open && !for_tab && search.hits.len() > 1);
        search
    }

    pub fn page(&self, hit: Hit) -> &Entry {
        &self.pages[hit.page]
    }

    /// The page that Enter would open.
    pub fn chosen(&self) -> Option<Hit> {
        self.hits.get(self.active).copied()
    }

    /// What was typed: a page has to have all of these.
    pub fn words(&self) -> Vec<String> {
        self.query.text.split_whitespace().map(str::to_lowercase).collect()
    }

    /// The heading above a line of the list, where one starts.
    pub fn heading(&self, n: usize) -> Option<&'static str> {
        let age = |n: usize| self.page(self.hits[n]).age;
        let starts = self.words().is_empty() && (n == 0 || age(n - 1) != age(n));
        starts.then(|| age(n))
    }

    /// Lists the pages that have the words typed.
    fn find(&mut self) {
        let words = self.words();
        let found = |(page, entry): (usize, &Entry)| {
            let (rank, block) = entry.rank(&words, self.titles_only)?;
            Some((rank, Hit { page, block }))
        };
        let mut found: Vec<(u8, Hit)> = self.pages.iter().enumerate().filter_map(found).collect();
        found.sort_by_key(|&(rank, _)| rank);
        self.hits = found.into_iter().map(|(_, hit)| hit).take(MOST).collect();
        self.active = 0;
    }
}

impl Entry {
    /// How well the page fits the words, less being better, and the block that
    /// has them. Nothing if one is missing.
    fn rank(&self, words: &[String], titles_only: bool) -> Option<(u8, Option<usize>)> {
        let missing: Vec<&String> = words.iter().filter(|word| !self.title.contains(*word)).collect();
        if missing.is_empty() {
            let starts = words.first().is_none_or(|word| self.title.starts_with(word));
            return Some((if starts { 0 } else { 1 }, None));
        }
        if titles_only {
            return None;
        }
        if let Some(block) = self.texts.iter().position(|text| missing.iter().all(|word| text.contains(*word))) {
            return Some((2, Some(block)));
        }
        let place = |word: &&String| self.texts.iter().position(|text| text.contains(*word));
        let places = missing.iter().map(place).collect::<Option<Vec<usize>>>()?;
        Some((3, places.into_iter().min()))
    }
}

/// The day something was, counted from 1970, where the user is.
fn day(at: i64) -> i64 {
    (at.div_euclid(1000) + i64::from(LocalTime::at(at).offset)).div_euclid(24 * 60 * 60)
}

fn age(today: i64, day: Option<i64>) -> &'static str {
    match day.map(|day| today - day) {
        Some(..=0) => "Today",
        Some(1) => "Yesterday",
        Some(2..=7) => "Past week",
        Some(8..=30) => "Past 30 days",
        _ => "Older",
    }
}

/// Where the words are in a text, in order and apart from each other.
pub fn marks(text: &str, words: &[String]) -> Vec<Range<usize>> {
    // Small letters can take more or less room than the ones they are of.
    let mut lower = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        lower.extend(c.to_lowercase());
        from.resize(lower.len(), at..at + c.len_utf8());
    }
    let place = |word: &String| {
        let len = word.len();
        lower.match_indices(word).map(|(at, _)| from[at].start..from[at + len - 1].end).collect::<Vec<_>>()
    };
    let mut found: Vec<Range<usize>> = words.iter().flat_map(place).collect();
    found.sort_by_key(|range| range.start);
    let mut marks: Vec<Range<usize>> = Vec::new();
    for range in found {
        match marks.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => marks.push(range),
        }
    }
    marks
}

/// A text on one line, from shortly before the first of the words.
pub fn excerpt(text: &str, words: &[String]) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let first = marks(&line, words).first().map_or(0, |range| range.start);
    let skip = line[..first].chars().count().saturating_sub(BEFORE);
    let shown = line.chars().skip(skip).take(SHOWN);
    if skip > 0 { ['…'].into_iter().chain(shown).collect() } else { shown.collect() }
}

impl Window {
    /// Opens the search, or closes it.
    pub fn toggle_search(&mut self, tx: &mut Tx) {
        if self.search.is_some() { self.close_search(tx) } else { self.start_search(false, tx) }
    }

    /// Asks which page is to be in a new tab.
    pub fn search_for_tab(&mut self, tx: &mut Tx) {
        self.start_search(true, tx);
    }

    fn start_search(&mut self, for_tab: bool, tx: &mut Tx) {
        // It goes through what is saved.
        self.save();
        self.search = Some(Search::new(for_tab, self.page.pages.open(), tx.unix_ms()));
        tx.focus_when_shown("search-field", false);
        tx.animated();
    }

    /// The keyboard goes back to where it was.
    pub fn close_search(&mut self, tx: &mut Tx) {
        self.search = None;
        let had_it = |peek: &&mut crate::doc::Doc| peek.live.is_some() || peek.picked.is_some();
        self.peek.as_mut().filter(had_it).unwrap_or(&mut self.page).show(tx);
        tx.animated();
    }

    /// The words were changed, or where they are looked for.
    pub fn search_changed(&mut self, tx: &mut Tx) {
        if let Some(search) = &mut self.search {
            search.find();
            tx.scroll_to_y("search-list", 0.0);
        }
        self.show_found(tx);
    }

    pub fn toggle_titles_only(&mut self, tx: &mut Tx) {
        if let Some(search) = &mut self.search {
            search.titles_only = !search.titles_only;
        }
        self.search_changed(tx);
    }

    pub fn toggle_preview(&mut self, _: &mut Tx) {
        if let Some(search) = &mut self.search {
            search.preview = !search.preview;
            // Losing it costs little.
            let _ = storage::save(SAVED, if search.preview { "preview" } else { "no preview" });
        }
    }

    pub fn search_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(search) = &mut self.search else { return false };
        let (n, active) = (search.hits.len().max(1), search.active);
        let to = match ev.key {
            Key::Down => (active + 1) % n,
            Key::Up => (active + n - 1) % n,
            Key::Enter => {
                self.open_hit(active, ev.mods, tx);
                return true;
            }
            Key::Escape => {
                self.close_search(tx);
                return true;
            }
            _ if matches!(letter(ev, tx), Some('k' | 'p')) => {
                self.close_search(tx);
                return true;
            }
            _ => return false,
        };
        self.choose_hit(to, tx);
        tx.scroll_into_view(hit_key(to));
        true
    }

    /// Opens a page that was found as a link to it would be, or in the new tab
    /// it was looked for, and goes to what was found in it.
    pub fn open_hit(&mut self, n: usize, mods: Mods, tx: &mut Tx) {
        let Some(search) = &self.search else { return };
        let Some(&hit) = search.hits.get(n) else { return };
        let entry = search.page(hit);
        let (path, page, for_tab) = (entry.path.clone(), entry.path.page(), search.for_tab);
        let place = hit.block.map(|block| {
            let found = marks(entry.ed.blocks()[block].text.as_str(), &search.words());
            Pos::new(block, found.first().map_or(0, |range| range.start))
        });
        self.close_search(tx);
        self.place = place;
        if for_tab {
            self.open_tab(path, true, tx);
        } else {
            self.go(path, mods, tx);
        }
        // Unless it was opened just now, it is there already.
        let place = self.place.take().filter(|_| !mods.cmd);
        let open = self.docs().find(|doc| doc.pages.open() == page);
        if let Some((place, doc)) = place.zip(open) {
            doc.go_and_reveal(place, false, tx);
        }
    }

    /// Shows in the preview what was found in the page chosen.
    fn show_found(&self, tx: &mut Tx) {
        let found = self.search.as_ref().and_then(Search::chosen).and_then(|hit| hit.block);
        if let Some(block) = found {
            tx.scroll_center_in_instant("preview", shown_key(block));
        }
    }

    /// Another page is the one that Enter would open.
    pub fn choose_hit(&mut self, n: usize, tx: &mut Tx) {
        if let Some(search) = &mut self.search {
            search.active = n;
        }
        self.show_found(tx);
    }
}

#[cfg(test)]
mod tests {
    use notely_core::{Block, Kind, Page, RichText, store};
    use rune::{Env, Runtime};

    use super::*;
    use crate::tabs::Tabs;

    fn save(id: u64, title: &str, text: &[&str], inner: &[u64]) {
        let page = Page { title: title.into(), ..Page::default() };
        let texts = text.iter().map(|text| Block::new(Kind::Paragraph, RichText::plain(text)));
        let inner = inner.iter().map(|&id| Block::new(Kind::Page(PageId(id)), RichText::default()));
        let blocks: Vec<Block> = texts.chain(inner).collect();
        storage::save(&pages::name(PageId(id)), &store::save(&page, &blocks)).unwrap();
    }

    fn some_pages() {
        save(0, "Home", &["Welcome"], &[1, 2]);
        save(1, "Budget", &["Rent and food", "Travel to Київ"], &[3]);
        save(2, "Travel plans", &["Food in Rome"], &[]);
        save(3, "", &["A budget for travel"], &[0]);
    }

    fn found(search: &mut Search, query: &str) -> String {
        search.query = TextEdit::new(query);
        search.find();
        let line = |&hit: &Hit| {
            let block = hit.block.map(|block| format!(":{block}")).unwrap_or_default();
            format!("{}{block}", shown_title(search.page(hit).ed.page()))
        };
        search.hits.iter().map(line).collect::<Vec<_>>().join(", ")
    }

    #[test]
    fn titles_come_before_texts() {
        some_pages();
        let mut search = Search::new(false, PageId::FIRST, 0);
        assert_eq!(found(&mut search, ""), "Home, Budget, Untitled, Travel plans", "all of them, each once");
        assert_eq!(found(&mut search, "TRAVEL"), "Travel plans, Budget:1, Untitled:0");
        assert_eq!(found(&mut search, "plans tra"), "Travel plans", "words in any order");
        assert_eq!(found(&mut search, "food budget"), "Budget:0", "one in the title and one in the text");
        assert_eq!(found(&mut search, "київ"), "Budget:1");
        assert_eq!(found(&mut search, "rent travel"), "Budget:0", "in two blocks");
        assert_eq!(found(&mut search, "nowhere"), "");
        search.titles_only = true;
        assert_eq!(found(&mut search, "travel"), "Travel plans");
    }

    #[test]
    fn pages_are_listed_by_when_they_were_opened() {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        some_pages();
        pages::visit(PageId(3), 10 * DAY);
        pages::visit(PageId(2), 19 * DAY);
        pages::visit(PageId(1), 20 * DAY);
        let mut search = Search::new(false, PageId(1), 20 * DAY + 1000);
        assert_eq!(search.active, 1, "not the one that is open");
        assert_eq!(found(&mut search, ""), "Budget, Travel plans, Untitled, Home");
        let headings: Vec<_> = (0..4).map(|n| search.heading(n)).collect();
        assert_eq!(headings, [Some("Today"), Some("Yesterday"), Some("Past 30 days"), Some("Older")]);
        assert_eq!(found(&mut search, "o"), "Home, Budget:0, Travel plans:0, Untitled:0");
        assert_eq!(search.heading(0), None, "by how well they fit there are none");
        pages::visit(PageId(3), 21 * DAY);
        assert_eq!(pages::visits()[0], (PageId(3), 21 * DAY));
        assert_eq!(pages::visits().len(), 3, "each once");
    }

    #[test]
    fn what_was_found_is_marked() {
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let marked = |text: &'static str, looked_for: &str| {
            marks(text, &words(looked_for)).into_iter().map(|range| &text[range]).collect::<Vec<_>>()
        };
        assert_eq!(marked("One, two, ONE", "one"), ["One", "ONE"]);
        assert_eq!(marked("abcdef", "cde bcd"), ["bcde"], "what overlaps is one");
        // A small İ takes three bytes, and a capital one two.
        assert_eq!(marked("İİ dot", "dot"), ["dot"]);
        assert!(marks("any", &[]).is_empty());
        let long = format!("{}needle\nand more", "word ".repeat(20));
        assert_eq!(excerpt(&long, &words("needle")), format!("…{}needle and more", &"word ".repeat(20)[76..]));
        assert_eq!(excerpt("short needle", &words("needle")), "short needle");
    }

    #[test]
    fn a_page_opens_where_it_was_found() {
        some_pages();
        let window = Window::new(Tabs::new(Path::to(PageId::FIRST)));
        let mut app = Runtime::new(window, crate::view::view, (900.0, 700.0), Env::default());
        let look_for = |w: &mut Window, query: &str, tx: &mut Tx| {
            if let Some(search) = &mut w.search {
                search.query = TextEdit::new(query);
            }
            w.search_changed(tx);
        };
        app.update(|w, tx| {
            w.toggle_search(tx);
            look_for(w, "київ", tx);
            w.open_hit(0, Mods::default(), tx);
            assert!(w.search.is_none());
            assert_eq!(w.page.pages.path, Path::to(PageId::FIRST).then(PageId(1)));
            assert_eq!(w.page.ed.selection().focus, Pos::new(1, "Travel to ".len()));
            w.search_for_tab(tx);
            assert_eq!(w.tabs.all().len(), 1, "there is a tab once a page is chosen");
            look_for(w, "plans", tx);
            w.open_hit(0, Mods::default(), tx);
            assert_eq!((w.tabs.all().len(), w.page.pages.open()), (2, PageId(2)));
            w.search_for_tab(tx);
            w.close_search(tx);
            assert_eq!(w.tabs.all().len(), 2, "and none without");
        });
    }
}
