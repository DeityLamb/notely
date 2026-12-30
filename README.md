# Notely

A block editor in the spirit of Notion, written in Rust. One core crate holds
the document model, editing, undo and Markdown handling. One app crate draws
it with [Rune](https://github.com/anomalyco/rune), as a native desktop app and,
compiled to WebAssembly, on a canvas in the browser. Screen readers get the
page as what it is, in both: headings, lists, links, check boxes and text
fields.

## Run

```
cargo install wasm-bindgen-cli --version 0.2.129

make serve      # browser: builds, then serves http://localhost:8080
make desktop    # native desktop app
make test       # all tests, run natively (includes random editing sessions)
make test-browser   # the app in a real browser, with real keys and mouse
```

`make serve` optimises for the size of the download and takes some minutes the
first time; `make serve PROFILE=quick` is for trying a change out.
`make test-browser` needs Node, and Chrome or Chromium: name its program in
`CHROME`.

Rune is pre-release and has no versions, so `crates/app/Cargo.toml` pins a
commit of it. To take a newer one, change `rev` in every place there, set
`rust-toolchain.toml` to what Rune's own says, and run both kinds of tests.

Pushes to `main` publish `www` to GitHub Pages, from the `gh-pages` branch.
Each pull request gets a preview at `pr-preview/pr-<number>/` on the same
site, linked in a comment and removed when it closes. A preview saves its
document under a key of its own, a convenience for development only: preview
documents are throwaway and need no protecting.

The Rust version and the wasm target are pinned in `rust-toolchain.toml`;
rustup installs them on first use.

## Layout

- `crates/core` — pure Rust, no UI dependencies.
  - `text.rs` rich text: a string plus run-length encoded formatting
  - `doc.rs` blocks, positions, selection, and the page's title, icon and cover
  - `editor/` editing commands, Markdown shortcuts, undo history
  - `highlight/` syntax colouring of code blocks, language guessed from the text
  - `markdown/` Markdown parse and serialize (paste, copy)
  - `store.rs` lossless line format used for saving
- `crates/app` — the front end, for desktop and browser.
  - `main.rs` start-up
  - `doc.rs` an editor of one page: what it shows of the selection. In `doc/`,
    what the keys, typing, the mouse and the title do, and saving
  - `view.rs` how the window looks. In `view/`, the top of a page, its blocks,
    code, formulas, the frame of the page peeked at, the sidebar, the search,
    the bar with the tabs, what a drag shows, and pictures of blocks
  - `popups.rs` the slash menu, formatting toolbar, link popup, language list
    and equation editor
  - `colors.rs` the toolbar's colour button and picker
  - `theme.rs` colours, fonts and text styles
  - `window.rs` what the window shows: a page, and the one peeked at over
    it; and going from page to page and from tab to tab
  - `tabs.rs` the tabs of the desktop app, and the history of each
  - `search.rs` finding pages by their titles and texts
  - `sidebar.rs` which pages the sidebar lists; `moves.rs` dragging them,
    `manage.rs` what their menu does
  - `pages.rs` pages within pages: where each is kept, and the way to it
  - `math.rs` formulas: TeX laid out by RaTeX (KaTeX's layout, in Rust) and
    drawn from the KaTeX fonts' outlines at the size shown. The fonts are in
    `crates/app/math/` (KaTeX, MIT; packed by `tools/katex.py`)
  - `emoji/` Twemoji's images and the emoji picker. The list and the images are
    in `crates/app/emoji/` (Twemoji CC-BY 4.0, names and search words from
    Emojibase, MIT; built by `tools/twemoji.py`)
  - `storage.rs` a file on desktop, `localStorage` in the browser
- `www` — the page that starts the app, and the built `pkg/`.
  - `index.html` the loading screen, `start.js` what loads the app
  - `sw.js` the service worker that keeps the app on the device
- `tests/browser.mjs` — runs the browser tests, which are in `editing.mjs`,
  `pages.mjs` and `site.mjs`. `harness.mjs` is the app as the tests use it.
- `tools/twemoji.py` — builds the emoji list and packs their Twemoji SVGs.
- `tools/build_info.py` — lists a build's files, for `start.js` and `sw.js`.
- `tools/lucide.py` — copies the icons of buttons out of Lucide (ISC and MIT).
- `tools/katex.py` — packs the KaTeX fonts formulas are drawn with.

## How screen readers can use it

Rune keeps a copy of the page beside the canvas, out of real elements (on
desktop, in the system's accessibility tree). For that copy to be right, every
block is drawn as static text: a heading, a list item, a paragraph with links.
Only the block with the caret has a text field, under its text.

A selection can cross blocks, which no text field can. While one does, an
invisible field that holds the selected text has the keyboard, so that a
screen reader stays in typing mode and input methods have somewhere to type.
The app says itself which block the caret came to and what a selection gained
or lost. `doc.rs` starts with how this fits together.

## How it stays fast

- The document is a flat list of blocks; nesting is an indent level.
- Each block has a revision number. A block is drawn again only when that, or
  something else its look depends on, has changed.
- In the browser the graphics card draws the page if WebGPU is there. Where it
  is not (often Chrome on Linux, and any page not served over https) Rune
  paints on the processor. `.cargo/config.toml` and the release profile see to
  it that this uses SIMD and is optimised for speed, not size.
- In the browser the app is one download of some megabytes, on the first visit
  only: a service worker saves it, and it opens from there, also without a
  connection. A new version is fetched while the old one is in use and opens on
  the next visit. `make serve` leaves this out, so that a reload shows what was
  just built.
- Undo records just the blocks an edit replaced, so history costs as much as
  the edits, not the document.
- Reading Markdown takes time in proportion to its length, whatever is in it.

## Editing

| | |
|---|---|
| `/` | block menu |
| `#`, `##`, `###`, `-`, `1.`, `[]`, `>` then space | block type |
| ` ``` ` then space or Enter, `---` | code block, divider |
| `$$` then space or Enter | block equation (TeX) |
| `**b**`, `*i*`, `~~s~~`, `` `c` ``, `[text](url)` | inline formatting |
| Ctrl+B / I / U / E, Ctrl+Shift+S, Ctrl+K | bold, italic, underline, code, strike, link |
| Ctrl+Shift+0…9 | text, H1–H3, to-do, bullet, numbered, quote, code, equation |
| Tab / Shift+Tab | indent / outdent, with what is nested; in code, the selected lines |
| Ctrl+Shift+↑ / ↓ | move blocks, with what is nested in them |
| Ctrl+Enter | check a to-do, or leave a code block |
| Shift+Enter | line break inside a block |
| Ctrl+Z / Ctrl+Shift+Z | undo / redo |

Selecting text shows the formatting toolbar: bold, italic, underline,
strikethrough, inline code, colour and link, each with its name and shortcut on
hover.

The toolbar's colour button (an underlined A) gives the selected text a
colour or a background, from Notion's muted set; Default takes it away, and
the last few choices are kept under Recently used. Typing on after coloured
text keeps the colour. In Markdown the colours are written as HTML,
`<span style="color:red;background:yellow">`, and read back.

Hovering a link shows its address with buttons to open, copy, edit and remove
it; clicking it opens it.
Ctrl+K or the toolbar's Link button on a selection, or Ctrl+K with the caret in
a link, edits the address.

Hovering a block shows two handles left of it: `+` opens a paragraph below, the
grip moves the block when dragged (with the blocks nested under it, or the
whole selection when it spans several) and selects it when clicked. When several
blocks are selected, any of them can be dragged too, not only the grip. Escape
cancels a drag.

Blocks can be selected as blocks: click a grip (Shift+click extends), press
Ctrl+A twice, or drag a box starting beside the text. Then ↑ / ↓ move the
selection (Shift extends), Backspace deletes, Ctrl+C / X / V copy, cut and
replace, Tab and the block shortcuts apply to all of them, Enter or Escape
returns to the text.

The page has a title above its blocks, and can have an icon (an emoji, drawn
by Twemoji) and a cover (a colour or gradient). Hovering above the title shows
Add icon and Add cover, which pick one at random; Change cover on the cover
opens a picker with Remove. Enter or ↓ on the title's last line goes on into
the document, and ↑ on the document's first line comes back to it.

Clicking the icon opens the emoji picker: a filter (Enter takes the first
match), a random emoji, the skin tone, the recent emoji and every emoji by
category, with a button for each category at the bottom. The skin tone and the
recent emoji are kept beside the document.

`/page` makes a page inside the page and opens it. There it is a block with the
page's icon and title: a click, or Enter with it selected, opens it. The path
at the top leads to the pages it is in. Back and forward are the browser's, or
the arrows at the top of the desktop app's window; Alt+← and Alt+→ do the same
(not on a Mac). Each page has an address, an undo history and a saved document
of its own (`page-<id>.notely`), and is loaded when it is opened. Deleting the
block of a page leaves that document where it is, so that it can be undone. In
Markdown a page is a link on a line of its own, `[Title](notely:<id>)`.

Alt+click on a page, or Alt+Enter with it selected, opens it over the right
half of the one it is in, which stays as it is, and both can be edited. The
buttons in its corner close it (Esc), open it in full (Ctrl+Enter), and move it
between that half (side peek) and the middle (center peek, which a click
outside closes). Where it was last is remembered. In a narrow window it covers
the page. A page inside it opens in full with a click, and in its place with
Alt+click; then the way back is beside the buttons.

The sidebar lists all pages, as they are in each other, and above them the
favorites, if there are any. The button at the top left, or Ctrl+\, shows and
hides it; in a narrow window it goes over the page. New page, or the + of a
group, makes a page that is in no other. A click on a page does what one on a
link to it does, also with Ctrl or Alt; the arrow in place of its icon lists
the pages in it. The dots at its end, or a right click, open a menu to copy it
with all that is in it, rename it, remove it, or make it a favorite. A removed
page can be brought back for ten seconds; its document stays where it is saved.

A page can be dragged to another place in the list, onto another page to put it
in there, among the favorites, or into the text of an open page; and from the
text, by its link or its handle, into the list. Its block goes along: what the
sidebar shows is only where the blocks of pages are, besides the lists of the
pages in no other (`pages`) and of the favorites (`favorites`).

Search, at the top of the sidebar, or Ctrl+K, or Ctrl+P, finds pages by the
words in their titles and texts; Title only leaves out the texts. Until something
is typed it lists the pages by when they were opened (`recent`). ↑ and ↓ choose
one, which is shown beside the list, and Enter opens it where the words are, with
Ctrl in a new tab and with Alt over the open page. With text selected, or in a
link, Ctrl+K edits the link instead.

Ctrl+click on a page, on the path or on the button that opens in full, or a
click with the middle button, opens a new tab: one of the browser's, or in the
desktop app one of its own. Those are in the bar at the top of the window,
which stands in for the system's title bar, also where a tiling window manager
would show none. With Shift as well the new tab is shown at once. Ctrl+T, or the
+ beside the tabs, searches for a page to open in one, Ctrl+W closes it, Ctrl+Shift+T opens the one closed last again, Ctrl+Tab
goes to the next one, and Alt+1…8 to one by its place, Alt+9 to the last (Cmd
on a Mac). Tabs that do not fit get narrower, then become icons, or the first
letters of their titles, and then scroll. They are there again the next time
the app starts. Each has its own history; a page open in several is still
edited as one. Browser tabs read a page again when they are gone back to after
another one saved it; two that are changed side by side overwrite each other.

An equation block holds a formula in TeX (`$$ … $$` in Markdown) and shows
it typeset, centred; formulas wider than the column are drawn smaller to fit.
Clicking it opens its TeX in a popup below, and the formula follows as you
type; TeX that cannot be read says why. Enter or Done goes on to the text
after it, Shift+Enter breaks the line, Escape leaves the block selected.
Arrows select a formula as a block on the way past; Enter opens it.

Hovering a code block shows its options in the top right corner: the
language (guessed from the text until one is chosen; ` ```rust ` in Markdown),
line wrapping, and a copy button. Unwrapped code scrolls sideways.

The document is saved as you type: to `localStorage` in the browser, to
`notely/document.notely` in the user data directory on desktop. Copy puts
Markdown on the clipboard, and pasting Markdown creates blocks.
Formatting that Markdown's asterisks cannot express, like italics that end in a
bracket inside a word, is written as HTML (`<i>`), which Markdown allows.

A damaged line in a saved document costs only that line. A document that
cannot be read at all, say because a newer version saved it, is copied to
`unreadable.notely` before anything is saved over it.
