//! Markdown in and out: paste, copy and export.
//!
//! One line is one block. A trailing backslash continues the block on the
//! next line (a soft break inside the block). What is indented to the text of
//! a list item is nested in it.
//!
//! Markdown has no colours: coloured text is written as HTML,
//! `<span style="color:red;background:blue">`, the colours by name, and
//! read back from that same form.
//!
//! Nor has it pages within pages: one is a link on a line of its own, to
//! `notely:` and the id of the page.

mod inline;
mod parse;
mod serialize;

pub(crate) use inline::link_target;
pub use inline::parse_inline;
pub use parse::parse;
pub(crate) use parse::prefix;
pub use serialize::{inline_to_string, page_link, serialize};
