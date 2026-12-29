//! Saving a page by itself, soon after it changed.

use notely_core::store;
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
    /// Latest unsaved version and the time it was first seen.
    pending: Option<(u32, f64)>,
    /// When the oldest unsaved change was made.
    dirty_since: Option<f64>,
    /// Version whose save failed; not retried until the document changes.
    failed: Option<u32>,
}

impl Saver {
    /// For a document whose version `saved` is what storage has.
    pub fn saved(saved: u32) -> Saver {
        Saver { saved, ..Saver::default() }
    }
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

    /// Writes the document to storage, if it changed.
    pub fn save(&mut self) {
        let version = self.ed.version();
        if version != self.saver.saved {
            match storage::save(&pages::name(self.pages.open()), &store::save(self.ed.page(), self.ed.blocks())) {
                Ok(()) => self.saver.saved = version,
                Err(err) => {
                    self.saver.failed = Some(version);
                    crate::log(&format!("notely: could not save: {err}"));
                }
            }
        }
        (self.saver.pending, self.saver.dirty_since) = (None, None);
    }
}
