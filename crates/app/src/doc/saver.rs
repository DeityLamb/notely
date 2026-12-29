//! Saving a page by itself, soon after it changed.

use std::hash::{DefaultHasher, Hash, Hasher};

use notely_core::{PageId, store};
use rune::Tx;

use super::{Doc, is_due};
use crate::{pages, storage};

/// Seconds the document must be left alone before it is saved, and the
/// longest unsaved changes wait while editing never pauses.
const SAVE_DELAY: f64 = 0.4;
const SAVE_AT_MOST: f64 = 3.0;

#[derive(Default)]
pub struct Saver {
    /// Document version last written to storage.
    saved: u32,
    /// What storage has, hashed: another tab of the browser can change it.
    stored: Option<u64>,
    /// Latest unsaved version and the time it was first seen.
    pending: Option<(u32, f64)>,
    /// When the oldest unsaved change was made.
    dirty_since: Option<f64>,
    /// Version whose save failed; not retried until the document changes.
    failed: Option<u32>,
}

impl Saver {
    /// For a document whose version `saved` is what storage has: `stored`.
    pub fn new(saved: u32, stored: Option<&str>) -> Saver {
        Saver { saved, stored: stored.map(hash), ..Saver::default() }
    }

    /// Whether storage has something else than was read or written here.
    pub fn is_outdated(&self, id: PageId) -> bool {
        storage::load(&pages::name(id)).as_deref().map(hash) != self.stored
    }
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Doc {
    /// Saves once the document has been left alone for `SAVE_DELAY`.
    pub(super) fn autosave(&mut self, now: f64, tx: &mut Tx) {
        let version = self.ed.version();
        if version == self.saver.saved || self.saver.failed == Some(version) {
            return;
        }
        let since = *self.saver.dirty_since.get_or_insert(now);
        let seen = match self.saver.pending {
            Some((v, seen)) if v == version => seen,
            _ => now,
        };
        self.saver.pending = Some((version, seen));
        let due = (seen + SAVE_DELAY).min(since + SAVE_AT_MOST);
        if is_due(due, now, tx) {
            self.save();
        }
    }

    /// Whether another tab of the browser saved the page, and nothing was
    /// changed here meanwhile.
    pub fn is_outdated(&self) -> bool {
        self.ed.version() == self.saver.saved && self.saver.is_outdated(self.pages.open())
    }

    /// Writes the document to storage, if it changed.
    pub fn save(&mut self) {
        let version = self.ed.version();
        if version != self.saver.saved {
            let text = store::save(self.ed.page(), self.ed.blocks());
            match storage::save(&pages::name(self.pages.open()), &text) {
                Ok(()) => (self.saver.saved, self.saver.stored) = (version, Some(hash(&text))),
                Err(err) => {
                    self.saver.failed = Some(version);
                    crate::log(&format!("notely: could not save: {err}"));
                }
            }
        }
        (self.saver.pending, self.saver.dirty_since) = (None, None);
    }
}
