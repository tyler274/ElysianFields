//! Timestamped highlight bookmarks with instant jump-to-frame indexing.

use serde::{Deserialize, Serialize};

use crate::delay::BroadcastAccessMode;

/// Broadcast highlight categories supported by the spectator HUD bookmark bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightKind {
    /// Combat or combo state presenting imminent lethal damage.
    LethalThreat,
    /// Mass removal spell resetting the board.
    BoardWipe,
    /// Multi-spell interaction battle on the stack.
    CounterWar,
    /// High-impact commander cast or recast.
    CommanderCast,
    /// Critical top-deck draw flipping momentum.
    TopdeckOut,
    /// Dramatic political reversal or alliance betrayal.
    Betrayal,
}

impl HighlightKind {
    /// Human-readable badge label for HUD display.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LethalThreat => "Lethal Threat",
            Self::BoardWipe => "Board Wipe",
            Self::CounterWar => "Counter War",
            Self::CommanderCast => "Commander Cast",
            Self::TopdeckOut => "Top-Deck Out",
            Self::Betrayal => "Betrayal",
        }
    }
}

/// Single timestamped bookmark linking directly to a frame index in the HUD ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightBookmark {
    /// Stable identifier (e.g. `"bm-001"`).
    pub bookmark_id: String,
    /// Simulation tick when the highlight occurred.
    pub tick: u64,
    /// Match turn number.
    pub turn: u32,
    /// Elapsed broadcast timestamp in whole seconds.
    pub timestamp_secs: u64,
    /// Event category badge.
    pub kind: HighlightKind,
    /// Concise broadcast headline.
    pub headline: String,
    /// Primary seat featured in the highlight.
    pub featured_seat_id: u8,
    /// Direct frame index inside the ring buffer for instant jump-to-frame navigation.
    pub frame_index: usize,
}

/// Deterministically ordered collection of [`HighlightBookmark`] entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightBookmarkLog {
    bookmarks: Vec<HighlightBookmark>,
}

impl HighlightBookmarkLog {
    /// Creates an empty bookmark log.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bookmarks: Vec::new(),
        }
    }

    /// Inserts a bookmark and keeps the log sorted by `(tick, bookmark_id)`.
    pub fn insert(&mut self, bookmark: HighlightBookmark) {
        self.bookmarks.push(bookmark);
        self.bookmarks
            .sort_by(|a, b| (a.tick, &a.bookmark_id).cmp(&(b.tick, &b.bookmark_id)));
    }

    /// Total number of bookmarks stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bookmarks.len()
    }

    /// Returns `true` if no bookmarks are recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bookmarks.is_empty()
    }

    /// Returns all bookmarks visible under `mode` given the optional public cutoff tick.
    #[must_use]
    pub fn visible(
        &self,
        mode: BroadcastAccessMode,
        public_cutoff_tick: Option<u64>,
    ) -> Vec<&HighlightBookmark> {
        if mode.can_bypass_delay() {
            return self.bookmarks.iter().collect();
        }
        let Some(cutoff) = public_cutoff_tick else {
            return Vec::new();
        };
        self.bookmarks.iter().filter(|b| b.tick <= cutoff).collect()
    }

    /// Filters bookmarks by [`HighlightKind`].
    #[must_use]
    pub fn by_kind(&self, kind: HighlightKind) -> Vec<&HighlightBookmark> {
        self.bookmarks.iter().filter(|b| b.kind == kind).collect()
    }

    /// Looks up a bookmark by exact `bookmark_id`.
    #[must_use]
    pub fn get(&self, bookmark_id: &str) -> Option<&HighlightBookmark> {
        self.bookmarks.iter().find(|b| b.bookmark_id == bookmark_id)
    }

    /// Iterates over all bookmarks in chronological order.
    #[must_use]
    pub fn all(&self) -> &[HighlightBookmark] {
        &self.bookmarks
    }
}
