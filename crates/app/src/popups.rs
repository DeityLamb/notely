//! What opens over the document: the slash menu, the formatting toolbar, a
//! link's address, a code block's languages and the editor of a formula.
//! Each has its state, what its keys do, and how it looks.

use std::rc::Rc;

use notely_core::highlight::LANGUAGES;
use notely_core::{Editor, Kind, Pos, Selection, mark};
use rune::{Align, Cx, El, Key, KeyEvent, Side, TextEdit, Tx, col, el, icon, row, text, text_input};

use crate::doc::{Copied, Doc, difference};
use crate::icons;
use crate::math;
use crate::theme::{self, Palette, STEP, label};
use crate::ui::{Fade, Scroll, TOOL, Tool, close_outside, popup, tool};
use crate::view::{MATH_SIZE, WIDTH};
use crate::window::Window;

/// Seconds the pointer rests on a link before its address is shown, and
/// seconds the address stays once the pointer has left.
const HOVER_SHOW: f64 = 0.3;
const HOVER_HIDE: f64 = 0.25;
/// Widest the math editor is.
const MATH_EDITOR_WIDTH: f32 = 560.0;

/// What a slash menu entry makes.
#[derive(Clone, Copy)]
enum Make {
    Block(Kind),
    Page,
}

/// Slash menu entries: label, typed shortcut shown as a hint, extra lowercase
/// search words, and what they make.
const ITEMS: [(&str, &str, &str, Make); 12] = [
    ("Text", "", "paragraph plain", Make::Block(Kind::Paragraph)),
    ("Heading 1", "#", "h1 title", Make::Block(Kind::H1)),
    ("Heading 2", "##", "h2 subtitle", Make::Block(Kind::H2)),
    ("Heading 3", "###", "h3", Make::Block(Kind::H3)),
    ("Bulleted list", "-", "ul unordered", Make::Block(Kind::Bullet)),
    ("Numbered list", "1.", "ol ordered", Make::Block(Kind::Numbered)),
    ("To-do list", "[]", "todo task checkbox", Make::Block(Kind::Todo)),
    ("Page", "", "subpage child nested new", Make::Page),
    ("Quote", ">", "blockquote", Make::Block(Kind::Quote)),
    ("Code", "```", "snippet pre", Make::Block(Kind::Code)),
    ("Block equation", "$$", "math equation formula latex tex katex", Make::Block(Kind::Math)),
    ("Divider", "---", "hr rule line separator", Make::Block(Kind::Divider)),
];

pub struct Menu {
    /// Position of the `/` that opened the menu.
    at: Pos,
    /// Indices into `ITEMS` matching what was typed after it. Without any the
    /// menu is not shown, but it waits for that text to be deleted.
    items: Vec<usize>,
    active: usize,
}

impl Menu {
    /// The key of the entry Enter would choose.
    pub fn active_key(&self) -> String {
        format!("item{}", self.items[self.active])
    }
}

/// The open language list of a code block.
pub struct LangMenu {
    /// Id of the block.
    pub block: u32,
    /// What was typed into its search field.
    query: TextEdit,
    /// Which of the matching languages Enter would choose.
    active: usize,
}

impl LangMenu {
    fn items(&self) -> Vec<usize> {
        let query = self.query.text.trim().to_ascii_lowercase();
        (0..LANGUAGES.len()).filter(|&n| LANGUAGES[n].matches(&query)).collect()
    }
}

/// The link popup. The rectangles are of the linked text, in the window.
pub enum LinkUi {
    Closed,
    /// The pointer is resting on a link.
    Hover {
        span: Selection,
        url: Rc<str>,
        rect: [f32; 4],
        since: f64,
    },
    /// Shows a link's address, until `leave` once the pointer has left it.
    View {
        span: Selection,
        url: Rc<str>,
        rect: [f32; 4],
        leave: Option<f64>,
    },
    /// Edits the address of the text in `span`. It holds the keyboard.
    Edit {
        span: Selection,
        input: Box<TextEdit>,
        had_link: bool,
        rect: [f32; 4],
    },
}

impl LinkUi {
    pub fn is_open(&self) -> bool {
        matches!(self, LinkUi::View { .. } | LinkUi::Edit { .. })
    }
}

/// The editor of a math block's TeX: a popup under the block, which holds
/// the keyboard while it is open.
pub struct MathEdit {
    /// Id of the block.
    pub block: u32,
    input: TextEdit,
    /// The TeX the block shows: the input, or while that cannot be read,
    /// the last that could, so the formula does not come and go as it is
    /// typed.
    pub shown: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Icon,
    Cover,
}

/// Only plain web and mail addresses are opened.
pub fn openable(url: &str) -> Option<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
        Some(url.to_string())
    } else if url.contains(':') || url.is_empty() {
        None
    } else {
        Some(format!("https://{url}"))
    }
}

// ---- state ----

impl Doc {
    /// The slash menu, while it is shown.
    pub fn shown_menu(&self) -> Option<&Menu> {
        self.menu.as_ref().filter(|menu| !menu.items.is_empty())
    }

    /// Starts a block below another one, and the menu to choose what it is.
    pub fn add_block(&mut self, id: u32, tx: &mut Tx) {
        let Some(i) = self.index(id) else { return };
        self.edit(tx, |ed| {
            ed.add_below(i);
            ed.type_text("/");
        });
        self.open_menu();
    }

    /// Opens the menu for a `/` just typed at the start of a word.
    pub fn open_menu(&mut self) {
        let p = self.ed.selection().focus;
        let b = &self.ed.blocks()[p.block];
        if !b.kind.is_rich() || p.offset == 0 {
            return;
        }
        let at = p.offset - 1;
        if !b.text.as_str()[..at].ends_with(|c: char| !c.is_whitespace()) {
            self.menu = Some(Menu { at: Pos::new(p.block, at), items: Vec::new(), active: 0 });
            self.update_menu();
        }
    }

    /// Refilters the menu from the text after the `/`, closing it once the
    /// caret leaves that text.
    pub fn update_menu(&mut self) {
        let Some(menu) = &mut self.menu else { return };
        let s = self.ed.selection();
        let query = self.ed.blocks().get(menu.at.block).and_then(|b| {
            let inside = s.is_collapsed() && s.focus.block == menu.at.block;
            let q = b.text.as_str().get(menu.at.offset..s.focus.offset)?.strip_prefix('/')?;
            (inside && !q.contains(char::is_whitespace)).then(|| q.to_lowercase())
        });
        let Some(q) = query else {
            self.menu = None;
            return;
        };
        let matches = |&i: &usize| ITEMS[i].0.to_lowercase().contains(&q) || ITEMS[i].2.contains(&q);
        menu.items = (0..ITEMS.len()).filter(matches).collect();
        menu.active = menu.active.min(menu.items.len().saturating_sub(1));
    }

    /// Handles a key while the menu is open; true when the key was used.
    pub fn menu_key(&mut self, key: &Key, tx: &mut Tx) -> bool {
        let Some(menu) = self.menu.as_mut().filter(|menu| !menu.items.is_empty()) else { return false };
        let n = menu.items.len();
        match key {
            Key::Down => menu.active = (menu.active + 1) % n,
            Key::Up => menu.active = (menu.active + n - 1) % n,
            Key::Enter | Key::Tab => {
                let item = menu.items[menu.active];
                self.choose(item, tx);
            }
            Key::Escape => self.menu = None,
            _ => return false,
        }
        true
    }

    fn choose(&mut self, item: usize, tx: &mut Tx) {
        if let Some(menu) = self.menu.take() {
            match ITEMS[item].3 {
                Make::Block(kind) => self.edit(tx, |ed| ed.run_slash(menu.at, kind)),
                Make::Page => self.new_page(menu.at, tx),
            }
        }
    }

    // ---- links ----

    /// The pointer came onto a link, or left it.
    pub fn link_hover(&mut self, link: Option<(&str, [f32; 4])>, tx: &mut Tx) {
        let now = tx.clock();
        let over = link.filter(|_| !tx.pressing() && self.shown_menu().is_none()).and_then(|(link, rect)| {
            let (span, url) = self.link_of(link)?;
            Some((span, url, rect))
        });
        match (&mut self.link, over) {
            (LinkUi::Edit { .. }, _) => {}
            (LinkUi::View { span, leave, .. }, Some((over, ..))) if *span == over => *leave = None,
            (LinkUi::View { leave, .. }, None) => *leave = Some(now + HOVER_HIDE),
            (_, Some((span, url, rect))) => self.link = LinkUi::Hover { span, url, rect, since: now },
            (_, None) => self.link = LinkUi::Closed,
        }
        tx.request_poll();
    }

    /// The extent and address of a link, by its key in the view.
    pub fn link_of(&self, link: &str) -> Option<(Selection, Rc<str>)> {
        let (id, at) = link.strip_prefix("link")?.split_once(':')?;
        // Inside the link: at its start another one may end.
        self.ed.link_span_at(Pos::new(self.index(id.parse().ok()?)?, at.parse::<usize>().ok()? + 1))
    }

    /// Shows and hides the address of a link when its time has come.
    pub fn link_due(&mut self, now: f64, tx: &mut Tx) -> bool {
        match &mut self.link {
            LinkUi::Hover { span, url, rect, since } => {
                let due = *since + HOVER_SHOW;
                if now < due {
                    tx.wake_at(due);
                    return false;
                }
                self.link = LinkUi::View { span: *span, url: url.clone(), rect: *rect, leave: None };
            }
            LinkUi::View { rect, leave: Some(leave), .. } => {
                // Rune takes the pointer to have left when the popup opens.
                let [x, y, w, h] = *rect;
                let over = (x..=x + w).contains(&self.pointer[0]) && (y..=y + h).contains(&self.pointer[1]);
                if now >= *leave && over {
                    *leave = now + HOVER_HIDE;
                }
                if now < *leave {
                    tx.wake_at(*leave);
                    return false;
                }
                self.link = LinkUi::Closed;
            }
            _ => return false,
        }
        true
    }

    /// Opens the link editor for the selection, or for the link at the caret.
    /// False if there is neither.
    pub fn edit_link(&mut self, tx: &mut Tx) -> bool {
        let (span, url) = if self.ed.has_rich_selection() {
            (self.ed.selection(), self.ed.link())
        } else if let Some((span, url)) = self.ed.link_at_caret() {
            (span, Some(url))
        } else {
            return false;
        };
        self.open_link_editor(span, url, self.anchor.get(), tx);
        // Under the text itself, when that is in the text field.
        if let Some(id) = self.live {
            let range = span.start().offset..span.end().offset;
            let pane = self.pane;
            tx.text_range_rects(format!("f{id}"), range, move |w: &mut Window, rects, _| {
                let link = pane.doc_mut(w).map(|s| &mut s.link);
                if let (Some(LinkUi::Edit { rect, .. }), Some(first)) = (link, rects.first()) {
                    *rect = *first;
                }
            });
        }
        true
    }

    fn open_link_editor(&mut self, span: Selection, url: Option<Rc<str>>, rect: [f32; 4], tx: &mut Tx) {
        let mut input = TextEdit::new(url.as_deref().unwrap_or_default());
        input.set_selection(0, input.text.len());
        self.link = LinkUi::Edit { span, input: Box::new(input), had_link: url.is_some(), rect };
        tx.focus_when_shown(self.key_of("link-field"), false);
    }

    /// Links the text of the popup's link to `url`, or to nothing.
    fn apply_link(&mut self, url: Option<String>, tx: &mut Tx) {
        let (LinkUi::View { span, .. } | LinkUi::Edit { span, .. }) = self.link else { return };
        let url = url.map(|url| url.trim().to_owned()).filter(|url| !url.is_empty());
        self.edit(tx, |ed| {
            ed.set_selection(span);
            ed.set_link(url.as_deref());
            ed.set_selection(Selection::caret(span.end()));
        });
    }

    fn typed_link(&self) -> Option<String> {
        match &self.link {
            LinkUi::Edit { input, .. } => Some(input.text.clone()),
            _ => None,
        }
    }

    fn link_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        match ev.key {
            Key::Enter => self.apply_link(self.typed_link(), tx),
            Key::Escape => {
                self.link = LinkUi::Closed;
                self.show(tx);
            }
            _ => return false,
        }
        true
    }

    // ---- languages ----

    pub fn toggle_languages(&mut self, id: u32, tx: &mut Tx) {
        if self.lang.take().is_some_and(|menu| menu.block == id) {
            return self.show(tx);
        }
        let Some(i) = self.index(id) else { return };
        let active = usize::from(self.ed.blocks()[i].lang);
        self.lang = Some(LangMenu { block: id, query: TextEdit::new(""), active });
        tx.focus_when_shown(self.key_of("language-field"), false);
    }

    fn language_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(menu) = &mut self.lang else { return false };
        let items = menu.items();
        let n = items.len().max(1);
        match ev.key {
            Key::Down => menu.active = (menu.active + 1) % n,
            Key::Up => menu.active = (menu.active.min(n - 1) + n - 1) % n,
            Key::Enter => {
                if let Some(&language) = items.get(menu.active) {
                    self.set_language(language, tx);
                }
            }
            Key::Escape | Key::Tab => {
                self.lang = None;
                self.show(tx);
            }
            _ => return false,
        }
        true
    }

    fn set_language(&mut self, language: usize, tx: &mut Tx) {
        if let Some(i) = self.lang.take().and_then(|menu| self.index(menu.block)) {
            self.edit(tx, |ed| {
                ed.set_lang(i, language as u8);
                ed.set_selection(Selection::caret(Pos::new(i, ed.blocks()[i].text.len())));
            });
        }
    }

    // ---- formulas ----

    /// Opens the editor of math block `i`.
    pub fn open_math(&mut self, i: usize, tx: &mut Tx) {
        let b = &self.ed.blocks()[i];
        let tex = b.text.as_str().to_owned();
        let mut input = TextEdit::new(tex.as_str());
        input.set_caret(tex.len());
        self.math = Some(MathEdit { block: b.id, input, shown: tex });
        (self.picked, self.menu, self.link, self.lang, self.live) = (None, None, LinkUi::Closed, None, None);
        self.ed.set_selection(Selection::caret(Pos::new(i, self.ed.blocks()[i].text.len())));
        tx.clear_text_selection();
        tx.focus_when_shown(self.key_of("math-field"), false);
        self.set_motion(tx);
    }

    fn math_typed(&mut self, tx: &mut Tx) {
        let Some(m) = &mut self.math else { return };
        let Some(i) = self.ed.blocks().iter().position(|b| b.id == m.block) else { return };
        // Only what differs, so that it is undone as the typing it was.
        let (range, new) = difference(self.ed.blocks()[i].text.as_str(), &m.input.text);
        self.ed.set_time(tx.clock() * 1000.0);
        self.ed.replace_text(i, range, new);
        if m.input.text.trim().is_empty() || math::measure(&m.input.text, MATH_SIZE).is_ok() {
            m.shown.clone_from(&m.input.text);
        }
    }

    fn math_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        match ev.key {
            Key::Enter if !ev.mods.shift => self.math_done(tx),
            Key::Escape | Key::Tab => {
                if let Some(i) = self.math.take().and_then(|m| self.index(m.block)) {
                    self.pick(i, i, tx);
                }
            }
            _ => return false,
        }
        true
    }

    /// On to the text after the formula.
    fn math_done(&mut self, tx: &mut Tx) {
        let Some(i) = self.math.take().and_then(|m| self.index(m.block)) else { return };
        self.edit(tx, |ed| match ed.blocks().get(i + 1).filter(|next| next.kind.is_rich()) {
            Some(_) => ed.set_selection(Selection::caret(Pos::new(i + 1, 0))),
            None => ed.add_below(i),
        });
    }

    /// The TeX a math block shows: its own, or while it is edited, the last
    /// that could be read.
    pub fn shown_tex(&self, i: usize) -> &str {
        let b = &self.ed.blocks()[i];
        match &self.math {
            Some(m) if m.block == b.id => &m.shown,
            _ => b.text.as_str(),
        }
    }
}

// ---- looks ----

/// A line of a menu.
fn option(key: String, active: bool, pal: &Palette) -> El {
    row()
        .key(key)
        .role("option")
        .checked(active)
        .w_full()
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(5.0)
        .fill(if active { pal.line } else { pal.line.alpha(0.0) })
        .hover_fill(pal.line)
        .cursor(rune::Cursor::Pointer)
}

pub fn slash_menu(s: &Doc, cx: &mut Cx<Window>, pal: &Palette) -> Option<El> {
    let menu = s.shown_menu()?;
    let pane = s.pane;
    let caret = cx.caret(&format!("f{}", s.live?))?;
    let items = menu.items.iter().enumerate().map(|(n, &i)| {
        let (name, hint, ..) = ITEMS[i];
        option(format!("item{i}"), n == menu.active, pal)
            .h(28.0)
            .justify_between()
            .child(text(name).font(label(14.0)).color(pal.fg))
            .child(text(hint).font(label(12.0).mono()).color(pal.muted).a11y_hidden())
            .on_press(pane.on(move |s, tx| s.choose(i, tx)))
    });
    let list = col().children(items);
    let menu = popup(s.key_of("slash-menu"), pal)
        .role("listbox")
        .label("Block types")
        .w(252.0)
        .keeps_text_selection()
        .child(list);
    Some(menu.anchored_rect(caret, Side::Bottom, Align::Start, 6.0))
}

const MARKS: [(u8, Tool); 5] = [
    (mark::BOLD, Tool::new("Bold", &["Ctrl", "B"], &icons::BOLD)),
    (mark::ITALIC, Tool::new("Italic", &["Ctrl", "I"], &icons::ITALIC)),
    (mark::UNDERLINE, Tool::new("Underline", &["Ctrl", "U"], &icons::UNDERLINE)),
    (mark::STRIKE, Tool::new("Strikethrough", &["Ctrl", "Shift", "S"], &icons::STRIKE)),
    (mark::CODE, Tool::new("Inline code", &["Ctrl", "E"], &icons::CODE)),
];
const LINK: Tool = Tool::new("Link", &["Ctrl", "K"], &icons::LINK);
const OPEN: Tool = Tool::new("Open link", &[], &icons::OPEN);
const COPY: Tool = Tool::new("Copy link", &[], &icons::COPY);
const COPIED: Tool = Tool::new("Copied", &[], &icons::TICK);
const EDIT: Tool = Tool::new("Edit link", &[], &icons::PENCIL);
const REMOVE: Tool = Tool::new("Remove link", &[], &icons::UNLINK);
const APPLY: Tool = Tool::new("Apply", &["Enter"], &icons::TICK);
const DONE: Tool = Tool::new("Done", &["Enter"], &icons::TICK);

/// The formatting toolbar, over selected text.
pub fn toolbar(s: &Doc, cx: &mut Cx<Window>, pal: &Palette) -> Option<El> {
    let busy = s.selecting || s.shown_menu().is_some() || s.picked.is_some() || s.link.is_open() || s.moving.is_some();
    if busy || !s.ed.has_rich_selection() {
        return None;
    }
    let rects = match s.live {
        Some(id) => cx.field_selection_rects(&format!("f{id}")),
        None => cx.selection_rects(),
    };
    let rect = *rects.first()?;
    s.anchor.set(rect);
    let marks = s.ed.active_marks();
    let mut bar = row().gap(2.0).center_y();
    for (m, tool_) in MARKS {
        let toggle = s.pane.on(move |s, tx| s.edit(tx, |ed: &mut Editor| ed.toggle_mark(m)));
        bar = bar.child(tool(&tool_, marks & m != 0, pal, toggle));
    }
    let bar = bar.child(el().w(1.0).h(18.0).mx(4.0).fill(pal.line)).child(crate::colors::button(s, pal)).child(tool(
        &LINK,
        s.ed.link().is_some(),
        pal,
        s.pane.on(|s, tx| _ = s.edit_link(tx)),
    ));
    let bar = popup(s.key_of("toolbar"), pal).role("toolbar").label("Formatting").keeps_text_selection().child(bar);
    Some(bar.anchored_rect(rect, Side::Top, Align::Start, 8.0))
}

/// A globe before a link's address.
fn globe(pal: &Palette) -> El {
    el().size(24.0, TOOL).center().child(icon(&icons::GLOBE, 14.0).color(pal.muted)).a11y_hidden()
}

pub fn link_popup(s: &Doc, pal: &Palette) -> Option<El> {
    let pane = s.pane;
    match &s.link {
        LinkUi::View { url, rect, .. } => {
            let mut shown: String = url.chars().take(48).collect();
            if shown.len() < url.len() {
                shown.push('…');
            }
            let mut bar = row()
                .gap(2.0)
                .center_y()
                .child(globe(pal))
                .child(text(shown).font(label(12.5)).color(pal.muted).mr(6.0));
            if let Some(url) = openable(url) {
                bar = bar.child(tool(&OPEN, false, pal, move |_, tx| drop(tx.open_url(&url))));
            }
            let copied = matches!(s.copied, Some((Copied::Link, _)));
            let copy = url.clone();
            let copy = pane.on(move |s, tx| {
                tx.copy(copy.to_string());
                s.copied(Copied::Link, tx);
            });
            let edit = pane.on(|s, tx| {
                if let LinkUi::View { span, url, rect, .. } = &s.link {
                    let (span, url, rect) = (*span, url.clone(), *rect);
                    s.open_link_editor(span, Some(url), rect, tx);
                }
            });
            bar = bar.child(tool(if copied { &COPIED } else { &COPY }, false, pal, copy));
            bar = bar.child(tool(&EDIT, false, pal, edit));
            bar = bar.child(tool(&REMOVE, false, pal, pane.on(|s, tx| s.apply_link(None, tx))));
            let bar = popup(s.key_of("link"), pal)
                .role("group")
                .label("Link")
                .keeps_text_selection()
                .child(bar)
                .on_hover_change(move |w: &mut Window, over, tx| {
                    if let Some(LinkUi::View { leave, .. }) = pane.doc_mut(w).map(|s| &mut s.link) {
                        *leave = (!over).then_some(tx.clock() + HOVER_HIDE);
                    }
                });
            Some(bar.anchored_rect(*rect, Side::Bottom, Align::Start, 6.0))
        }
        LinkUi::Edit { input, had_link, rect, .. } => {
            let field = text_input(input, label(14.0))
                .key(s.key_of("link-field"))
                .single_line()
                .label("Link address")
                .w(240.0)
                .color(pal.fg)
                .placeholder("Paste or type a link", pal.faint)
                .on_edit_opt(pane.text(|s| match &mut s.link {
                    LinkUi::Edit { input, .. } => Some(input),
                    _ => None,
                }))
                .on_input_key(pane.on_with(Doc::link_key));
            let mut bar = row().gap(2.0).center_y().child(globe(pal)).child(field).child(tool(
                &APPLY,
                false,
                pal,
                pane.on(|s, tx| s.apply_link(s.typed_link(), tx)),
            ));
            if *had_link {
                bar = bar.child(tool(&REMOVE, false, pal, pane.on(|s, tx| s.apply_link(None, tx))));
            }
            let bar = popup(s.key_of("link-editor"), pal).role("group").label("Edit link").child(bar);
            let bar = close_outside(bar, None, pane.set(|s| s.link = LinkUi::Closed));
            Some(bar.anchored_rect(*rect, Side::Bottom, Align::Start, 6.0))
        }
        _ => None,
    }
}

/// The languages a code block can be set to: a search field and those that
/// match it.
pub fn language_menu(s: &Doc, pal: &Palette) -> Option<El> {
    let pane = s.pane;
    let menu = s.lang.as_ref()?;
    let current = usize::from(s.ed.blocks()[s.index(menu.block)?].lang);
    let items = menu.items();
    let active = items.get(menu.active).map(|n| format!("language{n}")).unwrap_or_default();
    let field = text_input(&menu.query, label(13.5))
        .key(s.key_of("language-field"))
        .single_line()
        .label("Search languages")
        .w_full()
        .color(pal.fg)
        .placeholder("Search", pal.faint)
        .active_descendant(active)
        .on_edit_opt(pane.text(|s| s.lang.as_mut().map(|menu| &mut menu.query)))
        .on_input_change(pane.on(|s, _| {
            if let Some(menu) = &mut s.lang {
                menu.active = 0;
            }
        }))
        .on_input_key(pane.on_with(Doc::language_key));
    let mut list = col().key("languages").role("listbox").label("Languages");
    for (k, &n) in items.iter().enumerate() {
        let mut item = option(format!("language{n}"), k == menu.active, pal)
            .h(24.0)
            .justify_between()
            .child(text(LANGUAGES[n].name).font(label(13.0)).color(pal.fg));
        if n == current {
            item = item.child(icon(&icons::TICK, 13.0).color(pal.muted));
        }
        list = list.child(item.on_press(pane.on(move |s, tx| s.set_language(n, tx))));
    }
    if items.is_empty() {
        list = list.child(text("No match").font(label(13.0)).color(pal.muted).px(10.0));
    }
    let menu = popup(s.key_of("language-menu"), pal)
        .w(178.0)
        .preserve_focus_on_press(true)
        .child(el().w_full().px(8.0).py(5.0).mb(4.0).radius(5.0).border(1.0, pal.line).child(field))
        .child(list.shrink().min_h(0.0).scrolls());
    // The button that opened it closes it itself.
    let opener = language_key(s.lang.as_ref()?.block);
    let menu = close_outside(menu, Some(opener.clone()), pane.set(|s| s.lang = None));
    Some(menu.anchored_fit(opener, Side::Bottom, Align::End, 6.0))
}

/// The key of a code block's language button.
pub fn language_key(block: u32) -> String {
    format!("language{block}")
}

/// The math editor: the TeX in a field under its block, Done, and what is
/// wrong with the TeX when it cannot be read.
pub fn math_editor(s: &Doc, pal: &Palette) -> Option<El> {
    let pane = s.pane;
    let m = s.math.as_ref()?;
    let indent = f32::from(s.ed.blocks()[s.index(m.block)?].indent) * STEP;
    let error =
        Some(&m.input.text).filter(|tex| !tex.trim().is_empty()).and_then(|tex| math::measure(tex, MATH_SIZE).err());
    let field = text_input(&m.input, theme::style(Kind::Math))
        .key(s.key_of("math-field"))
        .label("TeX")
        .w_full()
        .color(pal.fg)
        .placeholder(r"TeX, like e^{i\pi} = -1", pal.faint)
        .on_edit_opt(pane.text(|s| s.math.as_mut().map(|m| &mut m.input)))
        .on_input_change(pane.on(Doc::math_typed))
        .on_input_key(pane.on_with(Doc::math_key));
    let line = row()
        .w_full()
        .gap(2.0)
        .child(col().grow(1.0).shrink().min_w(0.0).px(8.0).py(4.0).child(field))
        .child(tool(&DONE, false, pal, pane.on(Doc::math_done)));
    let mut editor = popup(s.key_of("math-editor"), pal)
        .role("group")
        .label("Edit equation")
        .w((WIDTH - indent).min(MATH_EDITOR_WIDTH))
        .child(line);
    if let Some(error) = error {
        editor =
            editor.child(text(error).key("math-error").font(label(12.5)).color(pal.code_fg).w_full().px(8.0).pb(4.0));
    }
    let editor = close_outside(editor, None, pane.set(|s| s.math = None));
    Some(editor.fade().anchored(format!("b{}", m.block), Side::Bottom, Align::Start, 2.0))
}
