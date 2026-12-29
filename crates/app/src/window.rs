//! What the window shows: a page, and over it the page peeked at, if any. Both
//! are complete editors (`doc.rs`); the keyboard is in one of them. Going from
//! page to page is done here: an editor only asks for it.

use std::collections::HashMap;

use notely_core::PageId;
use rune::{Curve, Easing, Key, KeyEvent, TextEdit, Tx};

use crate::doc::Doc;
use crate::pages::{self, Closed, Pages, Path};
use crate::storage;
use crate::theme::MOVE;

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

/// What an editor asks of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// Go to a page that this one leads to, or that it is in.
    Open(PageId),
    /// Show a page over this one.
    Peek(PageId),
    /// Go back to where this page was opened from.
    Back,
    /// Close the page peeked at.
    Close,
    /// Go to the page peeked at.
    Full,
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
    pub page: Doc,
    pub peek: Option<Doc>,
    pub mode: Mode,
    /// The pages that were open before.
    closed: HashMap<PageId, Closed>,
    started: bool,
}

impl Window {
    pub fn load() -> Window {
        let (pages, page) = Pages::start();
        Window { mode: Mode::load(), ..Window::new(Doc::new(Pane::Main, pages, page)) }
    }

    pub fn new(page: Doc) -> Window {
        Window { page, peek: None, mode: Mode::default(), closed: HashMap::new(), started: false }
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
        let is_open = |pane: Pane, id| pane.doc(self).is_some_and(|doc| doc.pages.open() == id);
        match (ask, pane) {
            // A page can lead to itself.
            (Ask::Open(id), _) if is_open(pane, id) => {}
            (Ask::Peek(id), _) if is_open(Pane::Peek, id) => {}
            (Ask::Open(id), Pane::Main) => self.open(self.page.pages.path.clone().then(id), tx),
            (Ask::Open(id), Pane::Peek) => self.open_in_peek(id, tx),
            (Ask::Peek(id), _) => self.start_peek(id, tx),
            (Ask::Back, Pane::Main) if cfg!(target_arch = "wasm32") => tx.history_back(),
            (Ask::Back, _) => match pane.doc(self).and_then(|doc| doc.pages.path.above().last()) {
                Some(&above) => self.answer(pane, Ask::Open(above), tx),
                None => self.close_peek(tx),
            },
            (Ask::Close, _) => self.close_peek(tx),
            (Ask::Full, _) => self.open_in_full(tx),
        }
    }

    /// Goes to a page, and puts it into the browser's history.
    fn open(&mut self, path: Path, tx: &mut Tx) {
        if let Err(err) = tx.push_url(&pages::address_of(path.page())) {
            crate::log(&format!("notely: could not change the address: {err}"));
        }
        self.show(path, tx);
    }

    fn show(&mut self, path: Path, tx: &mut Tx) {
        self.put_away_peek();
        self.page.save();
        let doc = self.take(Pane::Main, path);
        let old = std::mem::replace(&mut self.page, doc);
        self.put_away(old);
        self.page.name_window(tx);
        self.page.arrive(tx);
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
        self.save();
        let doc = self.take(Pane::Peek, path);
        if let Some(old) = self.peek.replace(doc) {
            self.put_away(old);
        }
        self.leave_other(Pane::Peek);
        if let Some(peek) = &mut self.peek {
            peek.arrive(tx);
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

    /// Goes to the page peeked at, by the way it was opened.
    fn open_in_full(&mut self, tx: &mut Tx) {
        let Some(peek) = &self.peek else { return };
        let path = peek.pages.path.pages().fold(self.page.pages.path.clone(), Path::then);
        self.open(path, tx);
    }

    /// Moves the page peeked at to the other place.
    pub fn switch_mode(&mut self, tx: &mut Tx) {
        self.mode = match self.mode {
            Mode::Side => Mode::Center,
            Mode::Center => Mode::Side,
        };
        self.mode.save();
        tx.animated();
        tx.motion_curve(Curve::tween(MOVE, Easing::ENTER));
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

    // ---- keys and time ----

    /// Keys that nothing else has a use for.
    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let closes = ev.key == Key::Escape && self.peek.is_some();
        if closes {
            self.close_peek(tx);
        }
        closes
    }

    /// Runs before every frame: whatever waits for its time.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !std::mem::replace(&mut self.started, true) {
            self.page.name_window(tx);
            self.page.show(tx);
            changed = true;
        }
        for doc in self.docs() {
            changed |= doc.poll(now, tx);
        }
        // Each shows the title of the other where it leads to it.
        if let Some(peek) = &mut self.peek {
            self.page.pages.know(peek.pages.open(), peek.ed.page());
            peek.pages.know(self.page.pages.open(), self.page.ed.page());
        }
        #[cfg(feature = "probe")]
        crate::probe::report(self);
        changed
    }
}
