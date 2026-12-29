//! Timestamped cast/director commentary markers and highlight reel synthesis.

use ef_spectator_broadcast_ui::{BroadcastClipReel, ClipBookmark, MomentKind};
use ef_stage3d_theater_player::CameraShotKind;
use serde::{Deserialize, Serialize};

use crate::error::ReplayTheaterError;

/// Authorship role attached to a [`CommentaryMarker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentaryRole {
    /// Play-by-play or color commentator note.
    Caster,
    /// Broadcast director camera/pacing cue.
    Director,
    /// Post-game referee or rules-audit annotation.
    Judge,
    /// Player perspective note recorded for review.
    PlayerNote,
    /// Automatically detected highlight marker.
    AutoHighlight,
}

impl CommentaryRole {
    /// Stable snake_case label for telemetry and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Caster => "caster",
            Self::Director => "director",
            Self::Judge => "judge",
            Self::PlayerNote => "player_note",
            Self::AutoHighlight => "auto_highlight",
        }
    }
}

/// Timestamped commentary or director cue spanning `[tick_start, tick_end]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentaryMarker {
    /// Unique identifier for this marker inside its track.
    pub marker_id: String,
    /// Inclusive start tick.
    pub tick_start: u64,
    /// Inclusive end tick (`>= tick_start`).
    pub tick_end: u64,
    /// Role of the marker author.
    pub role: CommentaryRole,
    /// Display name of the speaker or director desk.
    pub speaker: String,
    /// Marker body text.
    pub text: String,
    /// Optional broadcast moment category promoting this marker into highlight reels.
    pub moment_kind: Option<MomentKind>,
    /// Optional Stage3D camera framing hint synchronized with this marker.
    pub camera_shot: Option<CameraShotKind>,
    /// Zero-based pod seat indices featured in this marker.
    pub featured_seats: Vec<u8>,
    /// Whether this marker is safe to expose on public spectator feeds without leaking hidden zones.
    pub spoiler_safe: bool,
}

impl CommentaryMarker {
    /// Returns `true` when `tick` lies inside `[tick_start, tick_end]`.
    #[must_use]
    pub const fn covers_tick(&self, tick: u64) -> bool {
        tick >= self.tick_start && tick <= self.tick_end
    }

    /// Returns `true` when this marker's inclusive range intersects `start_tick..=end_tick`.
    #[must_use]
    pub const fn overlaps_range(&self, start_tick: u64, end_tick: u64) -> bool {
        self.tick_start <= end_tick && start_tick <= self.tick_end
    }

    /// Converts this marker into an [`ef_spectator_broadcast_ui::ClipBookmark`] if it carries a
    /// [`MomentKind`]. Seat indices are mapped deterministically to 1-based `PlayerId` values.
    pub fn to_clip_bookmark(&self) -> Result<Option<ClipBookmark>, ReplayTheaterError> {
        let Some(kind) = self.moment_kind else {
            return Ok(None);
        };
        let mut featured_players: Vec<u32> = self
            .featured_seats
            .iter()
            .map(|seat| u32::from(*seat).saturating_add(1))
            .collect();
        featured_players.sort_unstable();
        featured_players.dedup();

        let value = serde_json::json!({
            "bookmark_id": self.marker_id,
            "kind": kind,
            "tick_start": self.tick_start,
            "tick_end": self.tick_end,
            "headline": self.text,
            "featured_players": featured_players,
        });
        let bookmark: ClipBookmark = serde_json::from_value(value)
            .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))?;
        Ok(Some(bookmark))
    }

    fn validate(&self, max_seat_count: usize) -> Result<(), ReplayTheaterError> {
        if self.marker_id.trim().is_empty()
            || self.speaker.trim().is_empty()
            || self.text.trim().is_empty()
            || self
                .marker_id
                .chars()
                .chain(self.speaker.chars())
                .chain(self.text.chars())
                .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        {
            return Err(ReplayTheaterError::EmptyMarkerText {
                marker_id: self.marker_id.clone(),
            });
        }
        if self.tick_start > self.tick_end {
            return Err(ReplayTheaterError::InvalidMarkerRange {
                marker_id: self.marker_id.clone(),
                tick_start: self.tick_start,
                tick_end: self.tick_end,
            });
        }
        for &seat_id in &self.featured_seats {
            if usize::from(seat_id) >= max_seat_count {
                return Err(ReplayTheaterError::InvalidSeatId {
                    seat_id,
                    seat_count: max_seat_count,
                });
            }
        }
        Ok(())
    }
}

/// Sorted collection of timestamped cast/director commentary markers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentaryTrack {
    /// Stable identifier for this commentary track.
    pub track_id: String,
    /// Deterministically sorted markers ordered by `(tick_start, tick_end, marker_id)`.
    pub markers: Vec<CommentaryMarker>,
}

impl CommentaryTrack {
    /// Creates an empty commentary track identified by `track_id`.
    #[must_use]
    pub fn new(track_id: impl Into<String>) -> Self {
        Self {
            track_id: track_id.into(),
            markers: Vec::new(),
        }
    }

    /// Number of markers in this track.
    #[must_use]
    pub fn len(&self) -> usize {
        self.markers.len()
    }

    /// Returns `true` when no markers have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.markers.is_empty()
    }

    /// Validates and inserts `marker`, keeping `markers` sorted deterministically.
    pub fn add_marker(&mut self, mut marker: CommentaryMarker) -> Result<(), ReplayTheaterError> {
        if marker.marker_id.trim().is_empty()
            || marker.speaker.trim().is_empty()
            || marker.text.trim().is_empty()
            || marker
                .marker_id
                .chars()
                .chain(marker.speaker.chars())
                .chain(marker.text.chars())
                .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        {
            return Err(ReplayTheaterError::EmptyMarkerText {
                marker_id: marker.marker_id,
            });
        }
        if marker.tick_start > marker.tick_end {
            return Err(ReplayTheaterError::InvalidMarkerRange {
                marker_id: marker.marker_id,
                tick_start: marker.tick_start,
                tick_end: marker.tick_end,
            });
        }
        if self
            .markers
            .iter()
            .any(|existing| existing.marker_id == marker.marker_id)
        {
            return Err(ReplayTheaterError::DuplicateMarkerId {
                marker_id: marker.marker_id,
            });
        }

        marker.featured_seats.sort_unstable();
        marker.featured_seats.dedup();
        self.markers.push(marker);
        self.markers.sort_by(|a, b| {
            (a.tick_start, a.tick_end, &a.marker_id).cmp(&(b.tick_start, b.tick_end, &b.marker_id))
        });
        Ok(())
    }

    /// Returns all markers covering `tick`.
    #[must_use]
    pub fn markers_at_tick(&self, tick: u64) -> Vec<&CommentaryMarker> {
        self.markers
            .iter()
            .filter(|m| m.covers_tick(tick))
            .collect()
    }

    /// Returns all markers overlapping `start_tick..=end_tick`.
    #[must_use]
    pub fn markers_in_range(&self, start_tick: u64, end_tick: u64) -> Vec<&CommentaryMarker> {
        self.markers
            .iter()
            .filter(|m| m.overlaps_range(start_tick, end_tick))
            .collect()
    }

    /// Returns all markers authored by `role`.
    #[must_use]
    pub fn markers_by_role(&self, role: CommentaryRole) -> Vec<&CommentaryMarker> {
        self.markers.iter().filter(|m| m.role == role).collect()
    }

    /// Returns only markers explicitly flagged safe for public broadcast.
    #[must_use]
    pub fn spoiler_safe_markers(&self) -> Vec<&CommentaryMarker> {
        self.markers.iter().filter(|m| m.spoiler_safe).collect()
    }

    /// Validates every marker inside the track for uniqueness, ordering, and seat bounds.
    pub fn validate(&self, max_seat_count: usize) -> Result<(), ReplayTheaterError> {
        let mut prev_id_set = std::collections::BTreeSet::new();
        for marker in &self.markers {
            marker.validate(max_seat_count)?;
            if !prev_id_set.insert(marker.marker_id.as_str()) {
                return Err(ReplayTheaterError::DuplicateMarkerId {
                    marker_id: marker.marker_id.clone(),
                });
            }
        }
        for pair in self.markers.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            if (a.tick_start, a.tick_end, &a.marker_id) > (b.tick_start, b.tick_end, &b.marker_id) {
                return Err(ReplayTheaterError::NonMonotonicFrame {
                    prev_tick: a.tick_start,
                    got_tick: b.tick_start,
                });
            }
        }
        Ok(())
    }

    /// Builds a chronological, non-overlapping [`BroadcastClipReel`] from markers that carry a
    /// [`MomentKind`]. When `public_only` is `true`, only `spoiler_safe` markers are included.
    /// Overlapping candidates are resolved deterministically by keeping the earliest marker.
    pub fn build_highlight_reel(
        &self,
        reel_id: impl Into<String>,
        public_only: bool,
    ) -> Result<BroadcastClipReel, ReplayTheaterError> {
        let mut reel = BroadcastClipReel::new(reel_id);
        let mut last_end: Option<u64> = None;
        for marker in &self.markers {
            if public_only && !marker.spoiler_safe {
                continue;
            }
            if let Some(end) = last_end
                && marker.tick_start <= end
            {
                continue;
            }
            if let Some(bookmark) = marker.to_clip_bookmark()? {
                let end = bookmark.tick_end;
                reel.pin_moment(bookmark)
                    .map_err(|err| ReplayTheaterError::HighlightReel(err.to_string()))?;
                last_end = Some(end);
            }
        }
        Ok(reel)
    }
}
