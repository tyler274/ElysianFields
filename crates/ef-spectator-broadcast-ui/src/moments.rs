//! Key stack moment pins, non-overlapping clip bookmarks, and deterministic JSON reel export.

use ef_arena_table_ux::ComboLoopBanner;
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Category of broadcast-worthy moment pinned to a clip reel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MomentKind {
    /// Multi-spell interaction battle on the stack.
    CounterWar,
    /// Repeated combo trigger loop flagged on the stack overlay.
    ComboLoopDetected,
    /// Combat or burn turn capable of eliminating a seat.
    LethalSwing,
    /// High-impact commander cast or recast.
    CommanderCast,
    /// Boss encounter entering its escalated second phase.
    BossPhaseTwo,
    /// Dramatic political reversal or unexpected betrayal.
    RaccoonBetrayal,
}

impl MomentKind {
    /// Short broadcast badge label for this moment category.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CounterWar => "Counter War",
            Self::ComboLoopDetected => "Combo Loop Detected",
            Self::LethalSwing => "Lethal Swing",
            Self::CommanderCast => "Commander Cast",
            Self::BossPhaseTwo => "Boss Phase Two",
            Self::RaccoonBetrayal => "Raccoon Betrayal",
        }
    }
}

/// Pinned clip bookmark covering an inclusive `[tick_start, tick_end]` broadcast window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipBookmark {
    /// Unique identifier for this clip bookmark.
    pub bookmark_id: String,
    /// Highlight moment category.
    pub kind: MomentKind,
    /// Inclusive starting tick.
    pub tick_start: u64,
    /// Inclusive ending tick (`>= tick_start`).
    pub tick_end: u64,
    /// Short caster-facing headline.
    pub headline: String,
    /// Deterministically sorted, deduplicated players featured in this moment.
    pub featured_players: Vec<PlayerId>,
}

impl ClipBookmark {
    /// Returns `true` if `tick` falls inside `[tick_start, tick_end]`.
    #[must_use]
    pub const fn covers_tick(&self, tick: u64) -> bool {
        tick >= self.tick_start && tick <= self.tick_end
    }

    /// Returns `true` if this bookmark overlaps `other` inclusively.
    #[must_use]
    pub const fn overlaps(&self, other: &Self) -> bool {
        self.tick_start <= other.tick_end && other.tick_start <= self.tick_end
    }

    /// Inclusive duration in ticks (`tick_end - tick_start + 1`).
    #[must_use]
    pub const fn duration_ticks(&self) -> u64 {
        self.tick_end
            .saturating_sub(self.tick_start)
            .saturating_add(1)
    }
}

/// Errors returned when validating or exporting a [`BroadcastClipReel`].
#[derive(Debug, Error)]
pub enum MomentReelError {
    /// Bookmark identifier is empty or whitespace-only.
    #[error("bookmark id must be non-empty")]
    EmptyBookmarkId,
    /// Bookmark interval has `tick_start > tick_end`.
    #[error("bookmark {bookmark_id} has invalid tick range [{tick_start}, {tick_end}]")]
    InvalidTickRange {
        /// Offending bookmark identifier.
        bookmark_id: String,
        /// Start tick.
        tick_start: u64,
        /// End tick.
        tick_end: u64,
    },
    /// Bookmark headline is empty or whitespace-only.
    #[error("bookmark {bookmark_id} must have a non-empty headline")]
    EmptyHeadline {
        /// Offending bookmark identifier.
        bookmark_id: String,
    },
    /// Another bookmark with the same identifier already exists.
    #[error("duplicate bookmark id: {bookmark_id}")]
    DuplicateBookmarkId {
        /// Colliding bookmark identifier.
        bookmark_id: String,
    },
    /// New bookmark overlaps an existing pinned window.
    #[error(
        "bookmark {new_id} overlaps existing bookmark {existing_id} ([{existing_start}, {existing_end}])"
    )]
    OverlappingWindow {
        /// Rejected bookmark identifier.
        new_id: String,
        /// Existing bookmark identifier that collided.
        existing_id: String,
        /// Existing bookmark start tick.
        existing_start: u64,
        /// Existing bookmark end tick.
        existing_end: u64,
    },
    /// JSON encoding failed.
    #[error("failed to serialize clip reel: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Chronological, non-overlapping reel of pinned broadcast clip bookmarks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BroadcastClipReel {
    reel_id: String,
    bookmarks: Vec<ClipBookmark>,
}

impl BroadcastClipReel {
    /// Creates an empty clip reel identified by `reel_id`.
    #[must_use]
    pub fn new(reel_id: impl Into<String>) -> Self {
        Self {
            reel_id: reel_id.into(),
            bookmarks: Vec::new(),
        }
    }

    /// Identifier of this reel.
    #[must_use]
    pub fn reel_id(&self) -> &str {
        &self.reel_id
    }

    /// Chronologically sorted, non-overlapping bookmarks in this reel.
    #[must_use]
    pub fn bookmarks(&self) -> &[ClipBookmark] {
        &self.bookmarks
    }

    /// Number of bookmarks in this reel.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bookmarks.len()
    }

    /// Returns `true` when no bookmarks have been pinned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bookmarks.is_empty()
    }

    /// Validates and pins `bookmark`, maintaining strict non-overlapping chronological order.
    pub fn pin_moment(
        &mut self,
        mut bookmark: ClipBookmark,
    ) -> Result<&ClipBookmark, MomentReelError> {
        if bookmark.bookmark_id.trim().is_empty() {
            return Err(MomentReelError::EmptyBookmarkId);
        }
        if bookmark.tick_start > bookmark.tick_end {
            return Err(MomentReelError::InvalidTickRange {
                bookmark_id: bookmark.bookmark_id,
                tick_start: bookmark.tick_start,
                tick_end: bookmark.tick_end,
            });
        }
        if bookmark.headline.trim().is_empty() {
            return Err(MomentReelError::EmptyHeadline {
                bookmark_id: bookmark.bookmark_id,
            });
        }
        if self
            .bookmarks
            .iter()
            .any(|existing| existing.bookmark_id == bookmark.bookmark_id)
        {
            return Err(MomentReelError::DuplicateBookmarkId {
                bookmark_id: bookmark.bookmark_id,
            });
        }
        if let Some(conflict) = self
            .bookmarks
            .iter()
            .find(|existing| existing.overlaps(&bookmark))
        {
            return Err(MomentReelError::OverlappingWindow {
                new_id: bookmark.bookmark_id,
                existing_id: conflict.bookmark_id.clone(),
                existing_start: conflict.tick_start,
                existing_end: conflict.tick_end,
            });
        }

        bookmark.featured_players.sort();
        bookmark.featured_players.dedup();
        let inserted_id = bookmark.bookmark_id.clone();
        self.bookmarks.push(bookmark);
        self.bookmarks.sort_by(|a, b| {
            (a.tick_start, a.tick_end, &a.bookmark_id).cmp(&(
                b.tick_start,
                b.tick_end,
                &b.bookmark_id,
            ))
        });

        // Safe because we just pushed this exact unique bookmark_id.
        Ok(self
            .bookmarks
            .iter()
            .find(|b| b.bookmark_id == inserted_id)
            .expect("inserted bookmark must be present"))
    }

    /// Removes and returns the bookmark matching `bookmark_id`, if present.
    pub fn remove_bookmark(&mut self, bookmark_id: &str) -> Option<ClipBookmark> {
        let pos = self
            .bookmarks
            .iter()
            .position(|b| b.bookmark_id == bookmark_id)?;
        Some(self.bookmarks.remove(pos))
    }

    /// Returns the bookmark covering `tick`, if any.
    #[must_use]
    pub fn active_at(&self, tick: u64) -> Option<&ClipBookmark> {
        self.bookmarks.iter().find(|b| b.covers_tick(tick))
    }

    /// Returns all bookmarks matching `kind` in chronological order.
    #[must_use]
    pub fn filter_by_kind(&self, kind: MomentKind) -> Vec<&ClipBookmark> {
        self.bookmarks.iter().filter(|b| b.kind == kind).collect()
    }

    /// Exports this reel as deterministic pretty-printed JSON.
    pub fn export_json(&self) -> Result<String, MomentReelError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Exports this reel as deterministic compact JSON.
    pub fn export_json_compact(&self) -> Result<String, MomentReelError> {
        Ok(serde_json::to_string(self)?)
    }
}

/// Converts an [`ef_arena_table_ux::ComboLoopBanner`] into a pinnable [`ClipBookmark`].
#[must_use]
pub fn bookmark_from_combo_banner(
    bookmark_id: impl Into<String>,
    tick_start: u64,
    tick_end: u64,
    banner: &ComboLoopBanner,
    controller: PlayerId,
) -> ClipBookmark {
    ClipBookmark {
        bookmark_id: bookmark_id.into(),
        kind: MomentKind::ComboLoopDetected,
        tick_start,
        tick_end,
        headline: format!(
            "{} x{} ({})",
            banner.trigger_label, banner.repetition_count, banner.cumulative_summary
        ),
        featured_players: vec![controller],
    }
}
