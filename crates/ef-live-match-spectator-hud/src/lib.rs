//! Live Match Spectator HUD & Broadcast Overlay crate.
//!
//! Pure-integer, deterministic, `wasm32-unknown-unknown`-clean broadcast state engine providing:
//! - Heuristic multi-seat win-probability bar summing strictly to `10_000` bps with sparkline history.
//! - Exact integer hypergeometric top-deck odds ticker from registered decklists minus revealed zones.
//! - Redaction-aware caster decklist sidebar.
//! - Configurable anti-snipe delay ring buffer (`0..=600` ticks) with caster live toggle.
//! - Timestamped highlight bookmarks with instant jump-to-frame navigation.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod bookmarks;
pub mod commander_fow_and_ticker;
pub mod delay;
pub mod delay_buffer_and_fow_projection;
pub mod odds;
pub mod showcase;
pub mod sidebar;
pub mod win_prob;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    SpectatorAddBookmarkEvent, SpectatorBookmarkButton, SpectatorHeaderText,
    SpectatorHudBevyPlugin, SpectatorHudRoot, SpectatorHudState, SpectatorIngestFrameEvent,
    SpectatorInitMatchEvent, SpectatorJumpBookmarkEvent, SpectatorOddsRow, SpectatorPrivacyBadge,
    SpectatorReturnLiveEvent, SpectatorSeatSidebarPanel, SpectatorSetAccessModeEvent,
    SpectatorSetCasterLiveOverrideEvent, SpectatorSetDelayTicksEvent, SpectatorWinProbBarSegment,
};
pub use bookmarks::{HighlightBookmark, HighlightBookmarkLog, HighlightKind};
pub use commander_fow_and_ticker::{
    COMMANDER_SEAT_COUNT, CommanderFowConfig, CommanderMatchFrame, CommanderSeatSnapshot,
    CommanderSpectatorDelayBuffer, KeyPlayBookmark, MAX_TICKER_LEN, NarratorTickerLine,
    ProjectedCommanderFrame, ProjectedCommanderSeat, REDACTED_TICKER_ALIAS, SparklinePoint,
    ZoneVisibilityClass, build_spoiler_safe_ticker_line, normalize_4seat_win_prob_bps,
    scrub_spoiler_text, should_expose_zone,
};
pub use delay::{
    AntiSnipeRingBuffer, BroadcastAccessMode, DEFAULT_DELAY_TICKS, DelayBufferError,
    MAX_DELAY_TICKS,
};
pub use delay_buffer_and_fow_projection::{
    AntiGhostDelayRing, AntiGhostError, AntiGhostFrame, MAX_ANTI_GHOST_CAPACITY,
    SPECTATOR_DELAY_FOW_KANI_HARNESS_COUNT, SpectatorFrameStripped, SpectatorSeatRaw,
    SpectatorSeatStripped, is_tick_visible_anti_ghost, project_frame_stripped,
    spectator_exposes_decklist_pure, spectator_exposes_private_cards_pure,
};
pub use odds::{
    DeckCardCategory, DecklistEntry, ODDS_SCALE_BPS, SeatZoneState, TopDeckOdd, TopDeckOddsTicker,
    compute_top_deck_odds, hypergeometric_at_least_one_bps,
};
pub use showcase::{SpectatorHudShowcase, showcase_live_match_spectator_hud};
pub use sidebar::{
    DecklistRedactionMode, SeatDecklistSidebar, SidebarCardRow, SidebarCategoryGroup,
    build_decklist_sidebar,
};
pub use win_prob::{
    LETHAL_COMMANDER_DAMAGE, LETHAL_POISON_COUNTERS, SeatWinProb, SeatWinProbInput,
    TOTAL_WIN_PROB_BPS, WinProbSparkPoint, compute_win_prob_bps, extract_seat_sparkline,
};

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Errors returned by [`BroadcastSpectatorHud`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SpectatorHudError {
    /// Anti-snipe delay buffer error.
    #[error(transparent)]
    Delay(#[from] DelayBufferError),
    /// Serialization or deserialization error.
    #[error("spectator HUD JSON error: {0}")]
    Json(String),
    /// Bookmark lookup failed.
    #[error("bookmark '{bookmark_id}' not found")]
    BookmarkNotFound {
        /// Missing bookmark identifier.
        bookmark_id: String,
    },
    /// Invalid seat count for HUD snapshot (expected non-empty seats).
    #[error("spectator HUD frame requires at least one seat")]
    EmptySeats,
}

/// Snapshot of a single broadcast tick stored inside the anti-snipe ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HudFrame {
    /// Authoritative simulation tick.
    pub tick: u64,
    /// Match turn number.
    pub turn: u32,
    /// Elapsed match clock timestamp in whole seconds.
    pub timestamp_secs: u64,
    /// Active seat ID taking the turn.
    pub active_seat_id: u8,
    /// Per-seat public inputs contributing to win probability.
    pub seats: Vec<SeatWinProbInput>,
    /// Computed pure-integer win-probability shares summing to `10_000` bps.
    pub win_probs: Vec<SeatWinProb>,
    /// Per-seat zone states used to build odds tickers and sidebars.
    pub seat_zones: BTreeMap<u8, SeatZoneState>,
    /// Optional concise banner describing the current stack action.
    pub stack_headline: Option<String>,
}

/// Redaction-safe view projected from a [`HudFrame`] for a given [`BroadcastAccessMode`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HudFrameView {
    /// Simulation tick of this frame.
    pub tick: u64,
    /// Match turn number.
    pub turn: u32,
    /// Broadcast timestamp in whole seconds.
    pub timestamp_secs: u64,
    /// Viewer access mode used to project this view.
    pub access_mode: BroadcastAccessMode,
    /// Active seat ID.
    pub active_seat_id: u8,
    /// Win-probability bar entries summing strictly to `10_000` bps.
    pub win_probs: Vec<SeatWinProb>,
    /// Per-seat top-deck odds tickers (respecting redaction policy).
    pub odds_tickers: BTreeMap<u8, TopDeckOddsTicker>,
    /// Per-seat decklist sidebars (respecting redaction policy).
    pub sidebars: BTreeMap<u8, SeatDecklistSidebar>,
    /// Optional stack headline.
    pub stack_headline: Option<String>,
}

/// Top-level deterministic broadcast spectator HUD state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BroadcastSpectatorHud {
    match_id: String,
    draw_horizon: u32,
    decklists: BTreeMap<u8, Vec<DecklistEntry>>,
    named_outs: BTreeMap<u8, Vec<String>>,
    ring_buffer: AntiSnipeRingBuffer<HudFrame>,
    sparkline: Vec<WinProbSparkPoint>,
    bookmarks: HighlightBookmarkLog,
    caster_live_override: bool,
}

impl BroadcastSpectatorHud {
    /// Constructs a new [`BroadcastSpectatorHud`] with validated anti-snipe delay and buffer capacity.
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::Delay`] if `delay_ticks > MAX_DELAY_TICKS` or `capacity == 0`.
    pub fn new(
        match_id: impl Into<String>,
        delay_ticks: u64,
        capacity: usize,
    ) -> Result<Self, SpectatorHudError> {
        Ok(Self {
            match_id: match_id.into(),
            draw_horizon: 1,
            decklists: BTreeMap::new(),
            named_outs: BTreeMap::new(),
            ring_buffer: AntiSnipeRingBuffer::new(delay_ticks, capacity)?,
            sparkline: Vec::new(),
            bookmarks: HighlightBookmarkLog::new(),
            caster_live_override: false,
        })
    }

    /// Match identifier.
    #[must_use]
    pub fn match_id(&self) -> &str {
        &self.match_id
    }

    /// Configures the number of upcoming draws evaluated in the top-deck odds ticker (minimum 1).
    pub fn set_draw_horizon(&mut self, draws: u32) {
        self.draw_horizon = draws.max(1);
    }

    /// Registers a seat's starting decklist used by the odds ticker and decklist sidebar.
    pub fn register_decklist(&mut self, seat_id: u8, entries: Vec<DecklistEntry>) {
        self.decklists.insert(seat_id, entries);
    }

    /// Configures specific named out cards tracked in a seat's top-deck odds ticker.
    pub fn set_named_outs(&mut self, seat_id: u8, card_names: Vec<String>) {
        self.named_outs.insert(seat_id, card_names);
    }

    /// Updates the anti-snipe delay window (`0..=600` ticks).
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::Delay`] if out of range.
    pub fn set_delay_ticks(&mut self, delay_ticks: u64) -> Result<(), SpectatorHudError> {
        self.ring_buffer.set_delay_ticks(delay_ticks)?;
        Ok(())
    }

    /// Current anti-snipe delay window in ticks.
    #[must_use]
    pub const fn delay_ticks(&self) -> u64 {
        self.ring_buffer.delay_ticks()
    }

    /// Toggles the authorized caster live-feed override.
    pub fn set_caster_live_override(&mut self, enabled: bool) {
        self.caster_live_override = enabled;
    }

    /// Returns whether authorized casters currently bypass anti-snipe delay.
    #[must_use]
    pub const fn is_caster_live_enabled(&self) -> bool {
        self.caster_live_override
    }

    /// Ingests an authoritative frame snapshot, computes win probabilities, appends a sparkline
    /// sample, and stores the frame inside the anti-snipe ring buffer.
    ///
    /// Returns the buffer frame index assigned to this ingested frame.
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::EmptySeats`] if `seats` is empty.
    #[allow(clippy::too_many_arguments)]
    pub fn ingest_frame(
        &mut self,
        tick: u64,
        turn: u32,
        timestamp_secs: u64,
        active_seat_id: u8,
        seats: Vec<SeatWinProbInput>,
        seat_zones: BTreeMap<u8, SeatZoneState>,
        stack_headline: Option<String>,
    ) -> Result<usize, SpectatorHudError> {
        if seats.is_empty() {
            return Err(SpectatorHudError::EmptySeats);
        }
        let win_probs = compute_win_prob_bps(&seats);
        let max_sparkline = self.ring_buffer.capacity().max(1_024);
        if self.sparkline.len() >= max_sparkline {
            let overflow = self.sparkline.len() + 1 - max_sparkline;
            self.sparkline.drain(..overflow);
        }
        self.sparkline.push(WinProbSparkPoint {
            tick,
            turn,
            seats: win_probs.clone(),
        });
        let frame = HudFrame {
            tick,
            turn,
            timestamp_secs,
            active_seat_id,
            seats,
            win_probs,
            seat_zones,
            stack_headline,
        };
        self.ring_buffer.push(tick, frame);
        Ok(self.ring_buffer.len().saturating_sub(1))
    }

    /// Records a timestamped highlight bookmark bound to the frame index for `tick`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_bookmark(
        &mut self,
        bookmark_id: impl Into<String>,
        tick: u64,
        turn: u32,
        timestamp_secs: u64,
        kind: HighlightKind,
        headline: impl Into<String>,
        featured_seat_id: u8,
    ) -> Option<HighlightBookmark> {
        let frame_index = self.ring_buffer.index_of_tick(tick)?;
        let bm = HighlightBookmark {
            bookmark_id: bookmark_id.into(),
            tick,
            turn,
            timestamp_secs,
            kind,
            headline: headline.into(),
            featured_seat_id,
            frame_index,
        };
        self.bookmarks.insert(bm.clone());
        Some(bm)
    }

    /// Projects the latest frame visible under `mode` (honoring `caster_live_override` for
    /// [`BroadcastAccessMode::CasterLive`]).
    #[must_use]
    pub fn latest_view(&self, mode: BroadcastAccessMode) -> Option<HudFrameView> {
        let effective_mode = self.effective_mode(mode);
        let (_, frame) = self.ring_buffer.latest_visible(effective_mode)?;
        Some(self.project_frame(frame, effective_mode))
    }

    /// Jumps directly to the frame referenced by `bookmark_id` under `mode`.
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::BookmarkNotFound`] if the bookmark ID is unknown, or
    /// [`SpectatorHudError::Delay`] if the bookmark's tick is withheld by anti-snipe delay.
    pub fn jump_to_bookmark(
        &self,
        bookmark_id: &str,
        mode: BroadcastAccessMode,
    ) -> Result<HudFrameView, SpectatorHudError> {
        let effective_mode = self.effective_mode(mode);
        let bm =
            self.bookmarks
                .get(bookmark_id)
                .ok_or_else(|| SpectatorHudError::BookmarkNotFound {
                    bookmark_id: bookmark_id.to_owned(),
                })?;
        let frame = self.ring_buffer.get_tick(bm.tick, effective_mode)?;
        Ok(self.project_frame(frame, effective_mode))
    }

    /// Returns a specific tick frame projected under `mode`.
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::Delay`] if withheld or absent.
    pub fn view_at_tick(
        &self,
        tick: u64,
        mode: BroadcastAccessMode,
    ) -> Result<HudFrameView, SpectatorHudError> {
        let effective_mode = self.effective_mode(mode);
        let frame = self.ring_buffer.get_tick(tick, effective_mode)?;
        Ok(self.project_frame(frame, effective_mode))
    }

    /// Returns all sparkline points visible under `mode`.
    #[must_use]
    pub fn visible_sparkline(&self, mode: BroadcastAccessMode) -> Vec<&WinProbSparkPoint> {
        let effective_mode = self.effective_mode(mode);
        if effective_mode.can_bypass_delay() {
            return self.sparkline.iter().collect();
        }
        let Some(cutoff) = self.ring_buffer.public_cutoff_tick() else {
            return Vec::new();
        };
        self.sparkline.iter().filter(|p| p.tick <= cutoff).collect()
    }

    /// Returns all highlight bookmarks visible under `mode`.
    #[must_use]
    pub fn visible_bookmarks(&self, mode: BroadcastAccessMode) -> Vec<&HighlightBookmark> {
        let effective_mode = self.effective_mode(mode);
        self.bookmarks
            .visible(effective_mode, self.ring_buffer.public_cutoff_tick())
    }

    /// Exposes read-only access to the underlying anti-snipe ring buffer.
    #[must_use]
    pub const fn ring_buffer(&self) -> &AntiSnipeRingBuffer<HudFrame> {
        &self.ring_buffer
    }

    /// Exposes read-only access to the bookmark log.
    #[must_use]
    pub const fn bookmarks(&self) -> &HighlightBookmarkLog {
        &self.bookmarks
    }

    /// Serializes the entire HUD snapshot to deterministic canonical JSON.
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::Json`] if serialization fails.
    pub fn to_json(&self) -> Result<String, SpectatorHudError> {
        serde_json::to_string(self).map_err(|e| SpectatorHudError::Json(e.to_string()))
    }

    /// Deserializes a HUD snapshot from canonical JSON.
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::Json`] if deserialization fails.
    pub fn from_json(json: &str) -> Result<Self, SpectatorHudError> {
        serde_json::from_str(json).map_err(|e| SpectatorHudError::Json(e.to_string()))
    }

    /// Computes the deterministic FNV-1a 64-bit digest over canonical JSON bytes.
    ///
    /// # Errors
    /// Returns [`SpectatorHudError::Json`] if serialization fails.
    pub fn fnv1a_64_digest(&self) -> Result<u64, SpectatorHudError> {
        let json = self.to_json()?;
        Ok(fnv1a_64(json.as_bytes()))
    }

    const fn effective_mode(&self, requested: BroadcastAccessMode) -> BroadcastAccessMode {
        match requested {
            BroadcastAccessMode::CasterLive if !self.caster_live_override => {
                BroadcastAccessMode::PublicDelayed
            }
            other => other,
        }
    }

    fn project_frame(&self, frame: &HudFrame, mode: BroadcastAccessMode) -> HudFrameView {
        let include_private_hand = mode.can_view_private_hands();
        let redaction_mode = if include_private_hand {
            DecklistRedactionMode::UnredactedCaster
        } else {
            DecklistRedactionMode::RedactedPublic
        };

        let mut odds_tickers = BTreeMap::new();
        let mut sidebars = BTreeMap::new();

        for (&seat_id, decklist) in &self.decklists {
            let zones = frame.seat_zones.get(&seat_id).cloned().unwrap_or_default();
            let outs = self
                .named_outs
                .get(&seat_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            odds_tickers.insert(
                seat_id,
                compute_top_deck_odds(
                    seat_id,
                    decklist,
                    &zones,
                    self.draw_horizon,
                    outs,
                    include_private_hand,
                ),
            );
            sidebars.insert(
                seat_id,
                build_decklist_sidebar(seat_id, decklist, &zones, redaction_mode),
            );
        }

        HudFrameView {
            tick: frame.tick,
            turn: frame.turn,
            timestamp_secs: frame.timestamp_secs,
            access_mode: mode,
            active_seat_id: frame.active_seat_id,
            win_probs: frame.win_probs.clone(),
            odds_tickers,
            sidebars,
            stack_headline: frame.stack_headline.clone(),
        }
    }
}
