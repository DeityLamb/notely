//! What the window shows: a page, and over it the page peeked at, if any. Both
//! are complete editors (`doc.rs`); the keyboard is in one of them. Going from
//! page to page and from tab to tab is done here: an editor only asks for it.

use std::collections::HashMap;

use notely_core::{PageId, Pos};
use rune::{Curve, Easing, Key, KeyEvent, KeyPlatform, Mods, PointerButton, TextEdit, Tx};

use crate::doc::{Doc, digit, is_backslash, is_due, letter};
use crate::manage::Removed;
use crate::moves::Carried;
use crate::pages::{self, Closed, Pages, Path};
use crate::search::Search;
use crate::sidebar::{Group, Sidebar, Spot};
use crate::storage;
use crate::tabs::{self, Tabs};
use crate::theme::MOVE;
use crate::view::{line_key, tab_key};

/// Where the way to look at a page is saved.
const SAVED: &str = "peek";

/// One of the places for an editor.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Pane {
    Main,
    Peek,
}

impl Pane {
    /// The key of an element that both editors have. Blocks need none of
    /// this: their ids differ.
    pub fn key(self, name: &str) -> String {
        match self {
            Pane::Main => name.to_owned(),
            Pane::Peek => format!("peek-{name}"),
        }
    }

    pub fn doc(self, window: &Window) -> Option<&Doc> {
        match self {
            Pane::Main => Some(&window.page),
            Pane::Peek => window.peek.as_ref(),
        }
    }

    pub fn doc_mut(self, window: &mut Window) -> Option<&mut Doc> {
        match self {
            Pane::Main => Some(&mut window.page),
            Pane::Peek => window.peek.as_mut(),
        }
    }

    /// Has the editor in this place handle an event, and does what it asks
    /// for. Nothing happens if there is none, or not any more.
    pub fn run<R: Default>(self, window: &mut Window, tx: &mut Tx, f: impl FnOnce(&mut Doc, &mut Tx) -> R) -> R {
        let Some(doc) = self.doc_mut(window) else { return R::default() };
        let out = f(doc, tx);
        let (ask, focused) = (doc.ask.take(), std::mem::take(&mut doc.focused));
        if focused {
            window.leave_other(self);
        }
        if let Some(ask) = ask {
            window.answer(self, ask, tx);
        }
        out
    }

    /// `run` as a handler of a press, or of anything else that says no more.
    pub fn on(self, f: impl Fn(&mut Doc, &mut Tx) + 'static) -> impl Fn(&mut Window, &mut Tx) + 'static {
        move |window, tx| self.run(window, tx, &f)
    }

    /// `run` as a handler of what comes with something: a key, or a paste.
    pub fn on_with<A: ?Sized, R: Default>(
        self,
        f: impl Fn(&mut Doc, &A, &mut Tx) -> R + 'static,
    ) -> impl Fn(&mut Window, &A, &mut Tx) -> R + 'static {
        move |window, with, tx| self.run(window, tx, |doc, tx| f(doc, with, tx))
    }

    /// Changes the editor in this place, if there is one.
    pub fn set(self, f: impl Fn(&mut Doc) + 'static) -> impl Fn(&mut Window) + 'static {
        move |window| {
            if let Some(doc) = self.doc_mut(window) {
                f(doc);
            }
        }
    }

    /// The text of a field, for the field to change.
    pub fn text(
        self,
        f: impl Fn(&mut Doc) -> Option<&mut TextEdit> + 'static,
    ) -> impl Fn(&mut Window) -> Option<&mut TextEdit> + 'static {
        move |window| self.doc_mut(window).and_then(&f)
    }
}

/// What moves in this change takes its time.
fn glide(tx: &mut Tx) {
    tx.animated();
    tx.motion_curve(Curve::tween(MOVE, Easing::ENTER));
}

/// What an editor asks of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// Go to a page that this one leads to.
    Open(PageId),
    /// The same in this editor's own place, which may be over another page.
    Here(PageId),
    /// Show a page over this one.
    Peek(PageId),
    /// Open a page in a new tab, and show that or not.
    Tab(PageId, bool),
    /// Go back to the page shown before.
    Back,
    /// And forward again.
    Forward,
    /// Close the page peeked at.
    Close,
    /// Go to the page peeked at.
    Full,
    /// Open the page peeked at in a new tab, and show that or not.
    FullTab(bool),
}

/// Where the page peeked at is.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Over the right half of the page it was opened from.
    #[default]
    Side,
    /// Over the middle of it.
    Center,
}

impl Mode {
    fn load() -> Mode {
        match storage::load(SAVED).as_deref() {
            Some("center") => Mode::Center,
            _ => Mode::Side,
        }
    }

    fn save(self) {
        let name = match self {
            Mode::Side => "side",
            Mode::Center => "center",
        };
        // Losing it costs little.
        let _ = storage::save(SAVED, name);
    }
}

pub struct Window {
    pub tabs: Tabs,
    /// The page of the tab that is shown.
    pub page: Doc,
    pub peek: Option<Doc>,
    pub mode: Mode,
    pub sidebar: Sidebar,
    /// The search, while it is open.
    pub search: Option<Search>,
    /// Where to go to in the page that is opened next.
    pub place: Option<Pos>,
    /// The page that is dragged.
    pub carried: Option<Carried>,
    /// When a drag of one ended.
    pub dropped: Option<f64>,
    /// The page removed last, while it can be brought back.
    pub removed: Option<Removed>,
    /// The pages that were open before.
    pub closed: HashMap<PageId, Closed>,
    started: bool,
}

impl Window {
    pub fn load() -> Window {
        Window { mode: Mode::load(), sidebar: Sidebar::load(), ..Window::new(Tabs::load()) }
    }

    pub fn new(tabs: Tabs) -> Window {
        let path = tabs.shown().path.clone();
        let page = Closed::read(path.page());
        let page = Doc::new(Pane::Main, Pages::new(path).at_blocks(page.ed.blocks()), page);
        Window {
            tabs,
            page,
            peek: None,
            mode: Mode::default(),
            sidebar: Sidebar::default(),
            search: None,
            place: None,
            carried: None,
            dropped: None,
            removed: None,
            closed: HashMap::new(),
            started: false,
        }
    }

    /// The editors shown.
    pub fn docs(&mut self) -> impl Iterator<Item = &mut Doc> {
        std::iter::once(&mut self.page).chain(&mut self.peek)
    }

    pub fn save(&mut self) {
        self.docs().for_each(Doc::save);
    }

    /// The keyboard went to `pane`: the other editor shows no caret and no
    /// selection.
    fn leave_other(&mut self, pane: Pane) {
        let other = if pane == Pane::Main { Pane::Peek } else { Pane::Main };
        if let Some(doc) = other.doc_mut(self) {
            doc.leave();
        }
    }

    // ---- from page to page ----

    /// Does what a button of the page peeked at is for.
    pub fn ask(&mut self, ask: Ask, tx: &mut Tx) {
        self.answer(Pane::Peek, ask, tx);
    }

    fn answer(&mut self, pane: Pane, ask: Ask, tx: &mut Tx) {
        match ask {
            Ask::Open(id) => self.open(self.path(pane).then(id), tx),
            Ask::Tab(id, show) => self.open_tab(self.path(pane).then(id), show, tx),
            Ask::Full => self.open(self.path(Pane::Peek), tx),
            Ask::FullTab(show) => self.open_tab(self.path(Pane::Peek), show, tx),
            Ask::Here(id) if pane == Pane::Main => self.open(self.path(pane).then(id), tx),
            Ask::Here(id) => self.open_in_peek(id, tx),
            Ask::Peek(id) if pane == Pane::Main => self.start_peek(id, tx),
            Ask::Peek(id) => self.open_in_peek(id, tx),
            Ask::Back if pane == Pane::Main => self.step(false, tx),
            Ask::Back => match self.peek.as_ref().and_then(|peek| peek.pages.path.parent()) {
                Some(above) => self.open_in_peek(above, tx),
                None => self.close_peek(tx),
            },
            Ask::Forward if pane == Pane::Main => self.step(true, tx),
            Ask::Forward => {}
            Ask::Close => self.close_peek(tx),
        }
    }

    /// The way to the page in a place, from the first page on: one peeked at
    /// is behind the one it was opened from.
    fn path(&self, pane: Pane) -> Path {
        let main = self.page.pages.path.clone();
        match &self.peek {
            Some(peek) if pane == Pane::Peek => peek.pages.path.pages().fold(main, Path::then),
            _ => main,
        }
    }

    /// Goes to a page, and keeps the one shown now to go back to.
    fn open(&mut self, path: Path, tx: &mut Tx) {
        // A page can lead to itself.
        if path.page() == self.page.pages.open() {
            return self.close_peek(tx);
        }
        if let Err(err) = tx.push_url(&pages::address_of(path.page())) {
            crate::log(&format!("notely: could not change the address: {err}"));
        }
        self.tabs.shown_mut().leave();
        self.show(path, tx);
    }

    /// Shows a page in the tab that is shown.
    fn show(&mut self, path: Path, tx: &mut Tx) {
        self.search = None;
        pages::visit(path.page(), tx.unix_ms());
        self.put_away_peek();
        self.page.save();
        self.tabs.shown_mut().path = path.clone();
        if path.page() == self.page.pages.open() {
            // Another tab has the same one, maybe by another way.
            self.page.pages = self.page.pages.at(path, self.page.ed.blocks());
        } else {
            let doc = self.take(Pane::Main, path);
            let old = std::mem::replace(&mut self.page, doc);
            self.put_away(old);
        }
        self.tabs.know(self.page.pages.open(), self.page.ed.page());
        self.tabs.save();
        tx.scroll_into_view(tab_key(self.tabs.shown().id));
        self.reveal_page(tx);
        self.page.name_window(tx);
        self.page.arrive(self.place.take(), tx);
    }

    /// Goes back, or forward again. In a browser that is up to it, and
    /// `address_changed` hears of it.
    pub fn step(&mut self, forward: bool, tx: &mut Tx) {
        if !tabs::IN_WINDOW {
            pages::browser_step(forward);
        } else if let Some(path) = self.tabs.shown_mut().step(forward) {
            self.show(path, tx);
        }
    }

    /// The browser went back or forward, or its address was edited.
    pub fn address_changed(&mut self, url: &str, tx: &mut Tx) {
        // The search goes through what is saved.
        self.save();
        let path = pages::find(pages::page_in(url));
        if path.page() != self.page.pages.open() {
            self.show(path, tx);
        }
    }

    /// Shows a page over the open one.
    fn start_peek(&mut self, id: PageId, tx: &mut Tx) {
        if id == self.page.pages.open() {
            return self.close_peek(tx);
        }
        pages::visit(id, tx.unix_ms());
        self.show_in_peek(Path::to(id), tx);
        tx.animated();
    }

    fn open_in_peek(&mut self, id: PageId, tx: &mut Tx) {
        let Some(peek) = &self.peek else { return };
        // A page is open in one place only.
        if id == self.page.pages.open() {
            return self.close_peek(tx);
        }
        self.show_in_peek(peek.pages.path.clone().then(id), tx);
    }

    fn show_in_peek(&mut self, path: Path, tx: &mut Tx) {
        if self.peek.as_ref().is_some_and(|peek| peek.pages.open() == path.page()) {
            return;
        }
        self.save();
        let doc = self.take(Pane::Peek, path);
        if let Some(old) = self.peek.replace(doc) {
            self.put_away(old);
        }
        self.leave_other(Pane::Peek);
        if let Some(peek) = &mut self.peek {
            peek.arrive(self.place.take(), tx);
        }
    }

    fn close_peek(&mut self, tx: &mut Tx) {
        if self.peek.is_none() {
            return;
        }
        self.put_away_peek();
        self.page.show(tx);
        tx.animated();
    }

    /// Moves the page peeked at to the other place.
    pub fn switch_mode(&mut self, tx: &mut Tx) {
        self.mode = match self.mode {
            Mode::Side => Mode::Center,
            Mode::Center => Mode::Side,
        };
        self.mode.save();
        glide(tx);
    }

    // ---- the sidebar ----

    pub fn toggle_sidebar(&mut self, tx: &mut Tx) {
        self.sidebar.toggle();
        self.reveal_page(tx);
        glide(tx);
    }

    /// Makes a page that is in no other, and opens it.
    pub fn new_page(&mut self, group: Group, mods: Mods, tx: &mut Tx) {
        let id = PageId(tx.unix_ms() as u64);
        pages::make_separate(id);
        if group == Group::Favorites {
            pages::set_favorites(&pages::favorites().into_iter().chain([id]).collect::<Vec<_>>());
        }
        self.sidebar.added();
        self.go(Path::to(id), mods, tx);
    }

    /// Lists the pages of a group, or not.
    pub fn toggle_group(&mut self, group: Group, tx: &mut Tx) {
        self.sidebar.toggle_group(group);
        self.list_pages();
        tx.animated();
    }

    /// Lists the pages in one, or stops.
    pub fn fold(&mut self, group: Group, id: PageId, unfold: bool, tx: &mut Tx) {
        self.sidebar.fold(group, id, unfold);
        self.list_pages();
        glide(tx);
    }

    /// A line of the sidebar was pressed.
    pub fn press_line(&mut self, (group, path): &Spot, mods: Mods, tx: &mut Tx) {
        if !self.is_click(tx) {
            return;
        }
        let path = match group {
            Group::Pages => path.clone(),
            // It is in other pages, wherever it is listed.
            Group::Favorites => {
                self.save();
                pages::find(path.page())
            }
        };
        self.go(path, mods, tx);
    }

    /// Opens a page of the sidebar, as a link to it would.
    pub fn go(&mut self, path: Path, mods: Mods, tx: &mut Tx) {
        if mods.cmd {
            return self.open_tab(path, mods.shift, tx);
        }
        if self.sidebar.uncover() {
            tx.animated();
        }
        if mods.alt { self.start_peek(path.page(), tx) } else { self.open(path, tx) }
    }

    /// Has the sidebar list the open page, where it is seen.
    fn reveal_page(&mut self, tx: &mut Tx) {
        self.sidebar.reveal(&self.page.pages.path);
        if self.list_pages() {
            tx.scroll_into_view(line_key(&(Group::Pages, self.page.pages.path.clone())));
        }
    }

    /// Brings the sidebar's list up to date. True if it may have changed.
    fn list_pages(&mut self) -> bool {
        for doc in std::iter::once(&self.page).chain(&self.peek) {
            self.sidebar.know(doc.pages.open(), &doc.ed);
        }
        self.sidebar.learn()
    }

    // ---- tabs ----

    /// Opens a page in a new tab, and stays in this one unless it is to
    /// `show` that.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_tab(&mut self, path: Path, show: bool, tx: &mut Tx) {
        self.save();
        let id = self.tabs.add(path);
        if show {
            self.show_tab(id, tx);
        } else {
            self.tabs.save();
        }
        tx.animated();
    }

    /// The browser decides whether it shows a tab, by the keys held.
    #[cfg(target_arch = "wasm32")]
    pub fn open_tab(&mut self, path: Path, _: bool, tx: &mut Tx) {
        // It reads what is saved.
        self.save();
        let here = rune::web::current_url().unwrap_or_default();
        let app = here.split('#').next().unwrap_or_default();
        if let Err(err) = tx.open_url(&format!("{app}#{}", path.page())) {
            crate::log(&format!("notely: could not open a tab: {err}"));
        }
    }

    pub fn show_tab(&mut self, id: u32, tx: &mut Tx) {
        self.keep_peek();
        if self.tabs.show(id) {
            self.show_tabs_page(tx);
        }
    }

    /// Has the tab that is shown remember what is peeked at in it.
    fn keep_peek(&mut self) {
        self.tabs.shown_mut().peek = self.peek.as_ref().map(|peek| peek.pages.path.clone());
    }

    /// Opens the tab closed last again, as it was.
    fn reopen_tab(&mut self, tx: &mut Tx) {
        self.keep_peek();
        if let Some(id) = self.tabs.reopen() {
            self.tabs.show(id);
            self.show_tabs_page(tx);
        }
        tx.animated();
    }

    /// Closes a tab, and with the last one the window.
    pub fn close_tab(&mut self, id: u32, tx: &mut Tx) {
        if self.tabs.all().len() == 1 {
            return tx.close_window();
        }
        self.keep_peek();
        let shown = self.tabs.shown().id;
        self.tabs.remove(id);
        if self.tabs.shown().id == shown {
            self.tabs.save();
        } else {
            self.show_tabs_page(tx);
        }
        tx.animated();
    }

    /// Shows the page of the tab that has come to be shown, and the one that
    /// was peeked at in it.
    fn show_tabs_page(&mut self, tx: &mut Tx) {
        let tab = self.tabs.shown_mut();
        let (path, peek) = (tab.path.clone(), tab.peek.take());
        self.show(path, tx);
        if let Some(peek) = peek {
            self.show_in_peek(peek, tx);
        }
    }

    /// An editor for the page `path` leads to: as it was left, or as saved.
    fn take(&mut self, pane: Pane, path: Path) -> Doc {
        let id = path.page();
        let page = self.closed.remove(&id).unwrap_or_else(|| Closed::read(id));
        let from = if pane == Pane::Peek { self.peek.as_ref().unwrap_or(&self.page) } else { &self.page };
        let mut doc = Doc::new(pane, from.pages.at(path, page.ed.blocks()), page);
        doc.keep_window(from);
        doc
    }

    /// A page was removed: shows what the tab has instead, if it was open.
    pub fn leave_removed(&mut self, gone: PageId, tx: &mut Tx) {
        self.tabs.forget(gone, &pages::home());
        if self.peek.as_ref().is_some_and(|peek| peek.pages.path.has(gone)) {
            self.close_peek(tx);
        }
        let path = self.tabs.shown().path.clone();
        if path.page() == self.page.pages.open() {
            return self.tabs.save();
        }
        if let Err(err) = tx.replace_url(&pages::address_of(path.page())) {
            crate::log(&format!("notely: could not change the address: {err}"));
        }
        self.show(path, tx);
    }

    fn put_away_peek(&mut self) {
        if let Some(peek) = self.peek.take() {
            self.put_away(peek);
        }
    }

    /// Keeps a page that is not shown any more, to go on with it later.
    fn put_away(&mut self, mut doc: Doc) {
        doc.save();
        let id = doc.pages.open();
        for shown in self.docs() {
            shown.pages.know(id, doc.ed.page());
        }
        let Doc { ed, saver, scroll, .. } = doc;
        self.closed.insert(id, Closed { ed, saver, scroll });
    }

    /// The window came to have the keyboard, or lost it. Another tab of the
    /// browser reads what this one saved, and may have saved something itself.
    pub fn focus(&mut self, has: bool, tx: &mut Tx) {
        if !has {
            return self.save();
        }
        self.sidebar.forget();
        self.closed.retain(|&id, page| !page.saver.is_outdated(id));
        for pane in [Pane::Main, Pane::Peek] {
            let Some(old) = pane.doc_mut(self).filter(|doc| doc.is_outdated()) else { continue };
            let path = old.pages.path.clone();
            let page = Closed { scroll: old.scroll, ..Closed::read(path.page()) };
            let mut doc = Doc::new(pane, Pages::new(path).at_blocks(page.ed.blocks()), page);
            doc.keep_window(old);
            doc.ed.set_selection(old.ed.selection());
            let has_keyboard = old.live.is_some() || old.picked.is_some();
            *old = doc;
            if has_keyboard {
                old.show(tx);
            }
        }
    }

    // ---- keys and time ----

    /// Keys that nothing else has a use for.
    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.search.is_some() {
            return self.search_key(ev, tx);
        }
        if tabs::IN_WINDOW && self.tab_key(ev, tx) {
            return true;
        }
        match ev.key {
            _ if ev.mods.cmd && is_backslash(ev, tx) => self.toggle_sidebar(tx),
            _ if !ev.mods.shift && matches!(letter(ev, tx), Some('k' | 'p')) => self.toggle_search(tx),
            Key::Escape if self.sidebar.uncover() => tx.animated(),
            Key::Escape if self.peek.is_some() => self.close_peek(tx),
            _ => return false,
        }
        true
    }

    fn tab_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        // As in browsers. On a Mac Alt with a digit types a sign.
        let Mods { shift, cmd, alt, .. } = ev.mods;
        let picks = !shift && if KeyPlatform::current().mac() { cmd && !alt } else { alt && !cmd };
        if let Some(n @ 1..) = digit(tx).filter(|_| picks) {
            if let Some(id) = self.tabs.nth(n) {
                self.show_tab(id, tx);
            }
            return true;
        }
        match (letter(ev, tx), &ev.key) {
            (Some('t'), _) if shift => self.reopen_tab(tx),
            (Some('t'), _) => self.search_for_tab(tx),
            (Some('w'), _) if !shift => self.close_tab(self.tabs.shown().id, tx),
            (_, Key::Tab) if ev.mods.ctrl => self.show_tab(self.tabs.beside(shift), tx),
            _ => return false,
        }
        true
    }

    /// The buttons for back and forward that some mice have.
    pub fn mouse_button(&mut self, button: PointerButton, tx: &mut Tx) -> bool {
        match button {
            _ if !tabs::IN_WINDOW => return false,
            PointerButton::Back => self.step(false, tx),
            PointerButton::Forward => self.step(true, tx),
            _ => return false,
        }
        true
    }

    /// Runs before every frame: whatever waits for its time.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !std::mem::replace(&mut self.started, true) {
            pages::visit(self.page.pages.open(), tx.unix_ms());
            self.page.name_window(tx);
            self.page.show(tx);
            tx.scroll_into_view(tab_key(self.tabs.shown().id));
            changed = true;
        }
        for doc in self.docs() {
            changed |= doc.poll(now, tx);
        }
        // Each shows the title of the other where it leads to it.
        if let Some(peek) = &mut self.peek {
            self.page.pages.know(peek.pages.open(), peek.ed.page());
            peek.pages.know(self.page.pages.open(), self.page.ed.page());
            self.tabs.know(peek.pages.open(), peek.ed.page());
        }
        self.tabs.know(self.page.pages.open(), self.page.ed.page());
        changed |= self.list_pages();
        if let Some(removed) = &self.removed
            && is_due(removed.until, now, tx)
        {
            self.removed = None;
            tx.animated();
            changed = true;
        }
        #[cfg(feature = "probe")]
        crate::probe::report(self);
        changed
    }
}

#[cfg(test)]
mod tests {
    use notely_core::Kind;
    use rune::{Env, Runtime};

    use super::*;

    const HOME: PageId = PageId::FIRST;
    const A: PageId = PageId(1);
    const B: PageId = PageId(2);

    /// The app, after each of these was done to it.
    fn after(steps: &[fn(&mut Window, &mut Tx)]) -> Runtime<Window> {
        let mut app =
            Runtime::new(Window::new(Tabs::new(Path::to(HOME))), crate::view::view, (900.0, 700.0), Env::default());
        for step in steps {
            app.update(step);
        }
        app
    }

    fn write(doc: &mut Doc, text: &str) {
        doc.ed.set_selection(notely_core::Selection::caret(Pos::default()));
        doc.ed.insert_text(text);
    }

    #[test]
    fn each_tab_has_a_page_a_history_and_a_peek() {
        let mut app = after(&[
            |w, tx| w.answer(Pane::Main, Ask::Open(A), tx),
            |w, tx| w.answer(Pane::Main, Ask::Peek(B), tx),
            |w, tx| w.open_tab(pages::home(), true, tx),
        ]);
        app.update(|w, tx| {
            let (first, second) = (w.tabs.all()[0].id, w.tabs.all()[1].id);
            assert_eq!((w.page.pages.open(), w.peek.is_none()), (HOME, true));
            assert!(!w.tabs.shown().can_go(false), "the new one has nothing to go back to");
            w.show_tab(first, tx);
            assert_eq!(w.page.pages.path, Path::to(HOME).then(A));
            assert_eq!(w.peek.as_ref().map(|peek| peek.pages.open()), Some(B), "the peek is back");
            w.step(false, tx);
            assert_eq!((w.page.pages.open(), w.peek.is_none()), (HOME, true));
            w.step(true, tx);
            assert_eq!(w.page.pages.open(), A);
            w.close_tab(first, tx);
            assert_eq!((w.tabs.shown().id, w.page.pages.open()), (second, HOME));
            w.reopen_tab(tx);
            assert_eq!((w.tabs.shown().id, w.page.pages.open()), (first, A), "it is back");
            assert!(w.tabs.shown().can_go(false), "with its history");
            w.answer(Pane::Main, Ask::Peek(B), tx);
            w.close_tab(first, tx);
            assert!(w.peek.is_none());
            w.reopen_tab(tx);
            assert!(w.peek.is_some(), "and its peek");
            w.answer(Pane::Main, Ask::Tab(B, true), tx);
            assert_eq!((w.page.pages.open(), w.tabs.shown().id), (B, 2), "a new one that is shown");
        });
    }

    #[test]
    fn a_page_in_two_tabs_is_one() {
        let mut app = after(&[
            |w, tx| w.answer(Pane::Main, Ask::Open(A), tx),
            |w, _| write(&mut w.page, "one "),
            // As a tab that is not shown, then as one that is, by another way.
            |w, tx| w.answer(Pane::Main, Ask::Tab(A, false), tx),
            |w, tx| w.show_tab(1, tx),
            |w, _| write(&mut w.page, "two "),
            |w, tx| w.answer(Pane::Main, Ask::Open(B), tx),
            |w, tx| w.show_tab(0, tx),
            |w, _| write(&mut w.page, "three "),
            |w, tx| w.show_tab(1, tx),
            |w, tx| w.step(false, tx),
        ]);
        app.update(|w, _| {
            assert_eq!(w.page.ed.blocks()[0].text.as_str(), "three two one ");
            w.page.ed.undo();
            w.page.ed.undo();
            assert_eq!(w.page.ed.blocks()[0].text.as_str(), "one ", "with its undo history");
            assert_eq!(w.page.ed.blocks()[0].kind, Kind::Paragraph);
        });
    }

    #[test]
    fn the_peek_opens_in_full_behind_the_page_it_is_from() {
        let mut app = after(&[
            |w, tx| w.answer(Pane::Main, Ask::Open(A), tx),
            |w, tx| w.answer(Pane::Main, Ask::Peek(B), tx),
            |w, tx| w.ask(Ask::FullTab(false), tx),
        ]);
        app.update(|w, tx| {
            assert!(w.peek.is_some() && w.tabs.shown().id == 0, "a new tab changes nothing here");
            assert_eq!(w.tabs.all()[1].path, Path::to(HOME).then(A).then(B));
            w.ask(Ask::Full, tx);
            assert_eq!((w.page.pages.path.clone(), w.peek.is_none()), (Path::to(HOME).then(A).then(B), true));
        });
    }
}
