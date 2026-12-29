use std::fmt;
use std::num::ParseIntError;
use std::str::FromStr;

use crate::text::RichText;

pub const MAX_INDENT: u8 = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Paragraph,
    H1,
    H2,
    H3,
    Bullet,
    Numbered,
    Todo,
    Quote,
    Code,
    /// A formula: its text is the LaTeX source, shown typeset.
    Math,
    Divider,
    /// Another page, which this one leads to.
    Page(PageId),
}

impl Kind {
    pub fn is_list(self) -> bool {
        matches!(self, Kind::Bullet | Kind::Numbered | Kind::Todo)
    }

    /// Blocks whose text can carry inline formatting.
    pub fn is_rich(self) -> bool {
        self.has_text() && !matches!(self, Kind::Code | Kind::Math)
    }

    /// Blocks that hold text at all. The others are what they are: they are
    /// not typed into, joined with others or turned into another type.
    pub fn has_text(self) -> bool {
        !matches!(self, Kind::Divider | Kind::Page(_))
    }
}

/// What tells a page from the others: when it was made, in milliseconds
/// since 1970. Nobody makes two at once.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PageId(pub u64);

impl PageId {
    /// The page the app opens with, which all others are under.
    pub const FIRST: PageId = PageId(0);
}

/// Written as in addresses and saved documents, which `parse` reads.
impl fmt::Display for PageId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:x}", self.0)
    }
}

impl FromStr for PageId {
    type Err = ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        u64::from_str_radix(s, 16).map(PageId)
    }
}

/// What a page has besides its blocks: a title, an icon (an emoji) and a
/// cover (the name of one of the app's covers). Each is empty when not set.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Page {
    pub title: String,
    pub icon: String,
    pub cover: String,
}

/// The document is a flat list of blocks; nesting is expressed by `indent`.
#[derive(Clone, Debug)]
pub struct Block {
    /// Stable identity, which no other block has, in any open document. The
    /// view names what it draws by it.
    pub id: u32,
    /// Bumped on every change, so the view can skip untouched blocks.
    pub rev: u32,
    pub kind: Kind,
    pub checked: bool,
    pub indent: u8,
    /// Language of a code block: an index into `highlight::LANGUAGES`.
    pub lang: u8,
    /// A code block whose long lines are cut off rather than wrapped.
    pub nowrap: bool,
    pub text: RichText,
}

impl Block {
    pub fn new(kind: Kind, text: RichText) -> Self {
        Block { id: 0, rev: 0, kind, checked: false, indent: 0, lang: 0, nowrap: false, text }
    }

    /// Whether two blocks hold the same thing, whichever blocks they are.
    pub fn same_content(&self, other: &Block) -> bool {
        (self.kind, self.checked, self.indent, self.lang, self.nowrap)
            == (other.kind, other.checked, other.indent, other.lang, other.nowrap)
            && self.text == other.text
    }
}

/// Counts the items of numbered lists. It is shown every block in order: a
/// list goes on past what is nested in it, and ends at anything else.
#[derive(Default)]
pub struct Numbering([u32; MAX_INDENT as usize + 1]);

impl Numbering {
    /// The number of the next block, or 0 if it has none.
    pub fn number(&mut self, b: &Block) -> u32 {
        let depth = usize::from(b.indent.min(MAX_INDENT));
        let numbered = b.kind == Kind::Numbered;
        self.0[depth + usize::from(numbered)..].fill(0);
        if numbered {
            self.0[depth] += 1;
        }
        self.0[depth]
    }
}

/// Block index plus byte offset into its text.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos {
    pub block: usize,
    pub offset: usize,
}

impl Pos {
    pub fn new(block: usize, offset: usize) -> Self {
        Pos { block, offset }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Selection {
    pub anchor: Pos,
    pub focus: Pos,
}

impl Selection {
    pub fn caret(pos: Pos) -> Self {
        Selection { anchor: pos, focus: pos }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }

    pub fn start(&self) -> Pos {
        self.anchor.min(self.focus)
    }

    pub fn end(&self) -> Pos {
        self.anchor.max(self.focus)
    }
}
