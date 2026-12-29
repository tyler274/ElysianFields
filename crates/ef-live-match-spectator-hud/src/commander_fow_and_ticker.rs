//! Commander 4-seat spectator delay buffer, decklist fog-of-war redaction,
//! win-probability sparkline history, key-play event bookmarking, and
//! spoiler-safe pure-ASCII narrator ticker hook.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! pure-integer (zero floating-point math), and strictly ASCII.

use std::collections::VecDeque;

use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};

use crate::bookmarks::HighlightKind;
use crate::delay::MAX_DELAY_TICKS;
use crate::fnv1a_64;
use crate::win_prob::{SeatWinProb, SeatWinProbInput, TOTAL_WIN_PROB_BPS, compute_win_prob_bps};

/// Number of seats in a standard Commander pod.
pub const COMMANDER_SEAT_COUNT: usize = 4;

/// Maximum byte length of a rendered narrator ticker line.
pub const MAX_TICKER_LEN: usize = 160;

/// Placeholder string substituted when a ticker contains a gated future-arc alias.
pub const REDACTED_TICKER_ALIAS: &str = SPOILER_SCRUB_MARKER;

/// Classification of battlefield/player zones for spectator fog-of-war enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneVisibilityClass {
    /// Publicly observable zones (battlefield, graveyard, exile, command zone, stack).
    Public,
    /// Private hand contents.
    Hand,
    /// Ordered library card sequence.
    LibraryOrder,
    /// Face-down permanent identity (morph, manifest, cloak, foretell).
    FaceDownPermanent,
    /// Full private decklist contents.
    PrivateDecklist,
}

impl ZoneVisibilityClass {
    /// All zone classes in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::Public,
        Self::Hand,
        Self::LibraryOrder,
        Self::FaceDownPermanent,
        Self::PrivateDecklist,
    ];

    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 5 {
            0 => Self::Public,
            1 => Self::Hand,
            2 => Self::LibraryOrder,
            3 => Self::FaceDownPermanent,
            _ => Self::PrivateDecklist,
        }
    }

    /// Returns `true` when this zone holds hidden/private information.
    #[must_use]
    pub const fn is_hidden(self) -> bool {
        !matches!(self, Self::Public)
    }
}

/// Authoritative predicate controlling whether `zone` may be revealed to a viewer.
///
/// Invariants:
/// - If `replay_unlocked` is `false` and `frame_age_ticks < delay_ticks`, NO zone
///   (public or hidden) is exposed early.
/// - If `replay_unlocked` is `false` and `decklists_visible` is `false`, ALL hidden
///   zones (`Hand`, `LibraryOrder`, `FaceDownPermanent`, `PrivateDecklist`) are
///   strictly redacted even after the delay threshold clears.
#[must_use]
pub const fn should_expose_zone(
    zone: ZoneVisibilityClass,
    frame_age_ticks: u64,
    delay_ticks: u64,
    decklists_visible: bool,
    replay_unlocked: bool,
) -> bool {
    if replay_unlocked {
        return true;
    }
    if frame_age_ticks < delay_ticks {
        return false;
    }
    match zone {
        ZoneVisibilityClass::Public => true,
        ZoneVisibilityClass::Hand
        | ZoneVisibilityClass::LibraryOrder
        | ZoneVisibilityClass::FaceDownPermanent
        | ZoneVisibilityClass::PrivateDecklist => decklists_visible,
    }
}

/// Configuration for the 4-seat Commander spectator fog-of-war buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderFowConfig {
    /// Anti-snipe delay window in ticks (`0..=MAX_DELAY_TICKS`).
    pub delay_ticks: u64,
    /// When `false`, hands, library order, face-down permanents, and private
    /// decklists are strictly redacted even after the delay clears.
    pub decklists_visible: bool,
    /// When `true`, post-match replay theater unlocks all zones and ticks.
    pub replay_unlocked: bool,
    /// Maximum number of frames retained in the ring buffer (`>= 1`).
    pub max_frames: usize,
    /// Maximum number of sparkline points retained (`>= 1`).
    pub max_sparkline_points: usize,
    /// Active narrative book index (`0..=8`; `< SPOILER_BOOK_5A_INDEX` / `0..=4` gate future-arc aliases).
    pub spoiler_book_index: u8,
}

impl Default for CommanderFowConfig {
    fn default() -> Self {
        Self {
            delay_ticks: 180,
            decklists_visible: false,
            replay_unlocked: false,
            max_frames: 256,
            max_sparkline_points: 128,
            spoiler_book_index: 1,
        }
    }
}

impl CommanderFowConfig {
    /// Clamps delay and capacities to safe bounds.
    #[must_use]
    pub const fn sanitized(mut self) -> Self {
        if self.delay_ticks > MAX_DELAY_TICKS {
            self.delay_ticks = MAX_DELAY_TICKS;
        }
        if self.max_frames == 0 {
            self.max_frames = 1;
        }
        if self.max_sparkline_points == 0 {
            self.max_sparkline_points = 1;
        }
        self
    }
}

/// Authoritative per-seat state ingested into [`CommanderSpectatorDelayBuffer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSeatSnapshot {
    pub seat_id: u8,
    pub display_name: String,
    /// Public win-probability input metrics.
    pub win_prob_input: SeatWinProbInput,
    /// Publicly visible permanents and spells (battlefield / stack / command zone).
    pub public_cards: Vec<String>,
    /// Private hand card names (MUST be redacted when hidden).
    pub hand_cards: Vec<String>,
    /// Ordered library card names (MUST be redacted when hidden).
    pub library_order: Vec<String>,
    /// Face-down permanent true identities (MUST be redacted when hidden).
    pub face_down_cards: Vec<String>,
    /// Private starting decklist entries (MUST be redacted when hidden).
    pub private_decklist: Vec<String>,
}

/// Authoritative 4-seat frame stored inside the spectator delay buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderMatchFrame {
    pub tick: u64,
    pub turn: u32,
    pub active_seat_id: u8,
    pub seats: [CommanderSeatSnapshot; COMMANDER_SEAT_COUNT],
    pub win_probs_bps: [u16; COMMANDER_SEAT_COUNT],
    pub event_headline: Option<String>,
}

/// Redaction-safe per-seat projection safe to emit to spectators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedCommanderSeat {
    pub seat_id: u8,
    pub display_name: String,
    pub win_prob_bps: u16,
    pub public_cards: Vec<String>,
    pub hand_count: usize,
    pub library_count: usize,
    pub face_down_count: usize,
    pub hand_cards: Vec<String>,
    pub library_order: Vec<String>,
    pub face_down_cards: Vec<String>,
    pub private_decklist: Vec<String>,
    pub hidden_zones_redacted: bool,
}

/// Redaction-safe 4-seat frame emitted by [`CommanderSpectatorDelayBuffer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedCommanderFrame {
    pub tick: u64,
    pub turn: u32,
    pub active_seat_id: u8,
    pub frame_age_ticks: u64,
    pub delay_ticks: u64,
    pub decklists_visible: bool,
    pub seats: [ProjectedCommanderSeat; COMMANDER_SEAT_COUNT],
    pub ticker_line: Option<NarratorTickerLine>,
    pub digest_fnv1a64: u64,
}

impl ProjectedCommanderFrame {
    /// Returns `true` if any forbidden canary name appears inside any hidden-zone
    /// field of any projected seat.
    #[must_use]
    pub fn leaks_any_hidden_canary(&self, canaries: &[&str]) -> bool {
        for seat in &self.seats {
            for collection in [
                &seat.hand_cards,
                &seat.library_order,
                &seat.face_down_cards,
                &seat.private_decklist,
            ] {
                for card in collection {
                    let lower = card.to_ascii_lowercase();
                    for canary in canaries {
                        let needle = canary.to_ascii_lowercase();
                        if !needle.is_empty() && lower.contains(&needle) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Verifies that every seat's hidden zone vectors are empty whenever
    /// `hidden_zones_redacted` is `true`.
    #[must_use]
    pub fn satisfies_redaction_contract(&self) -> bool {
        for seat in &self.seats {
            if seat.hidden_zones_redacted
                && (!seat.hand_cards.is_empty()
                    || !seat.library_order.is_empty()
                    || !seat.face_down_cards.is_empty()
                    || !seat.private_decklist.is_empty())
            {
                return false;
            }
        }
        true
    }
}

/// Key-play bookmark tied to a frame tick and win-probability swing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyPlayBookmark {
    pub tick: u64,
    pub turn: u32,
    pub actor_seat_id: u8,
    pub kind: HighlightKind,
    pub swing_bps: i32,
    pub headline: String,
}

/// Sparkline snapshot holding 4-seat win probabilities summing to `<= 10_000` bps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparklinePoint {
    pub tick: u64,
    pub turn: u32,
    pub probs_bps: [u16; COMMANDER_SEAT_COUNT],
}

impl SparklinePoint {
    /// Total basis points summed across all 4 seats.
    #[must_use]
    pub fn total_bps(&self) -> u32 {
        self.probs_bps.iter().map(|&p| u32::from(p)).sum()
    }
}

/// Pure-ASCII spoiler-safe narrator ticker line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarratorTickerLine {
    pub tick: u64,
    pub turn: u32,
    pub text: String,
    pub spoiler_redacted: bool,
}

/// Normalizes 4 raw seat weights into basis points using integer Hamilton
/// largest-remainder apportionment.
///
/// Guarantees:
/// - Sum across all 4 seats is ALWAYS `<= TOTAL_WIN_PROB_BPS` (`10_000`).
/// - When at least one weight is positive, sum is EXACTLY `TOTAL_WIN_PROB_BPS`.
/// - When all weights are zero, returns `[0, 0, 0, 0]`.
#[must_use]
pub const fn normalize_4seat_win_prob_bps(
    raw: [u16; COMMANDER_SEAT_COUNT],
) -> [u16; COMMANDER_SEAT_COUNT] {
    let w0 = raw[0] as u64;
    let w1 = raw[1] as u64;
    let w2 = raw[2] as u64;
    let w3 = raw[3] as u64;
    let total = w0 + w1 + w2 + w3;
    if total == 0 {
        return [0, 0, 0, 0];
    }

    let target = TOTAL_WIN_PROB_BPS as u64;
    let mut out = [
        ((w0 * target) / total) as u16,
        ((w1 * target) / total) as u16,
        ((w2 * target) / total) as u16,
        ((w3 * target) / total) as u16,
    ];
    let mut rems = [
        (w0 * target) % total,
        (w1 * target) % total,
        (w2 * target) % total,
        (w3 * target) % total,
    ];
    let allocated = out[0] as u64 + out[1] as u64 + out[2] as u64 + out[3] as u64;
    let mut leftover = target - allocated;

    while leftover > 0 {
        let mut best_idx = 0usize;
        let mut best_rem = rems[0];
        let mut i = 1usize;
        while i < COMMANDER_SEAT_COUNT {
            if rems[i] > best_rem {
                best_rem = rems[i];
                best_idx = i;
            }
            i += 1;
        }
        out[best_idx] += 1;
        rems[best_idx] = 0;
        leftover -= 1;
    }

    out
}

/// Scrubs forbidden future-arc aliases (`concat!("ni", "hilux")` including
/// Unicode homoglyphs, fullwidth ASCII, zero-width formatters, combining marks,
/// leetspeak, and separator-stripped obfuscations) from broadcast text strictly
/// before Book 5A (`spoiler_book_index < SPOILER_BOOK_5A_INDEX`), normalizing
/// output to pure printable ASCII capped at `MAX_TICKER_LEN`.
#[must_use]
pub fn scrub_spoiler_text(input: &str, spoiler_book_index: u8) -> (String, bool) {
    let (raw_out, redacted) = if contains_gated_spoiler(input, spoiler_book_index) {
        scrub_gated_spoiler(input, spoiler_book_index)
    } else {
        (input.to_owned(), false)
    };
    let mut out: String = raw_out
        .chars()
        .map(|ch| {
            if ch.is_ascii() && !ch.is_ascii_control() {
                ch
            } else {
                ' '
            }
        })
        .collect();

    if out.len() > MAX_TICKER_LEN {
        out.truncate(MAX_TICKER_LEN);
    }
    debug_assert!(
        spoiler_book_index >= SPOILER_BOOK_5A_INDEX
            || !contains_gated_spoiler(&out, spoiler_book_index)
    );
    (out, redacted)
}

/// Builds a pure-ASCII spoiler-safe narrator ticker line.
#[must_use]
pub fn build_spoiler_safe_ticker_line(
    tick: u64,
    turn: u32,
    actor_name: &str,
    headline: &str,
    swing_bps: i32,
    spoiler_book_index: u8,
) -> NarratorTickerLine {
    let raw = if swing_bps == 0 {
        format!("[T{turn}] {actor_name}: {headline}")
    } else {
        format!("[T{turn}] {actor_name}: {headline} ({swing_bps:+} bps)")
    };
    let (text, spoiler_redacted) = scrub_spoiler_text(&raw, spoiler_book_index);
    NarratorTickerLine {
        tick,
        turn,
        text,
        spoiler_redacted,
    }
}

/// Bounded 4-seat Commander spectator delay buffer enforcing fog-of-war redaction,
/// win-probability sparkline history, and delayed key-play bookmarks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSpectatorDelayBuffer {
    config: CommanderFowConfig,
    latest_tick: Option<u64>,
    frames: VecDeque<CommanderMatchFrame>,
    sparkline: VecDeque<SparklinePoint>,
    bookmarks: Vec<KeyPlayBookmark>,
}

impl CommanderSpectatorDelayBuffer {
    /// Creates a new buffer with sanitized bounds.
    #[must_use]
    pub fn new(config: CommanderFowConfig) -> Self {
        let cfg = config.sanitized();
        Self {
            config: cfg,
            latest_tick: None,
            frames: VecDeque::with_capacity(cfg.max_frames.min(256)),
            sparkline: VecDeque::with_capacity(cfg.max_sparkline_points.min(256)),
            bookmarks: Vec::new(),
        }
    }

    /// Current buffer configuration.
    #[must_use]
    pub const fn config(&self) -> CommanderFowConfig {
        self.config
    }

    /// Latest authoritative tick ingested.
    #[must_use]
    pub const fn latest_tick(&self) -> Option<u64> {
        self.latest_tick
    }

    /// Public cutoff tick allowed for delayed spectators.
    #[must_use]
    pub fn public_cutoff_tick(&self) -> Option<u64> {
        let latest = self.latest_tick?;
        if self.config.replay_unlocked {
            return Some(latest);
        }
        if latest < self.config.delay_ticks {
            None
        } else {
            Some(latest - self.config.delay_ticks)
        }
    }

    /// Updates `decklists_visible` dynamically.
    pub fn set_decklists_visible(&mut self, visible: bool) {
        self.config.decklists_visible = visible;
    }

    /// Unlocks or locks post-match replay mode.
    pub fn set_replay_unlocked(&mut self, unlocked: bool) {
        self.config.replay_unlocked = unlocked;
    }

    /// Ingests a 4-seat authoritative frame, updates win probabilities & sparkline,
    /// and returns the computed normalized 4-seat basis points.
    pub fn ingest_frame(
        &mut self,
        tick: u64,
        turn: u32,
        active_seat_id: u8,
        seats: [CommanderSeatSnapshot; COMMANDER_SEAT_COUNT],
        event_headline: Option<String>,
    ) -> [u16; COMMANDER_SEAT_COUNT] {
        let inputs: Vec<SeatWinProbInput> =
            seats.iter().map(|s| s.win_prob_input.clone()).collect();
        let computed: Vec<SeatWinProb> = compute_win_prob_bps(&inputs);
        let mut raw_probs = [0u16; COMMANDER_SEAT_COUNT];
        for (idx, seat) in seats.iter().enumerate() {
            if let Some(entry) = computed.iter().find(|c| c.seat_id == seat.seat_id) {
                raw_probs[idx] = entry.win_prob_bps;
            }
        }
        let win_probs_bps = normalize_4seat_win_prob_bps(raw_probs);

        if self.frames.len() == self.config.max_frames {
            let _ = self.frames.pop_front();
        }
        self.frames.push_back(CommanderMatchFrame {
            tick,
            turn,
            active_seat_id,
            seats,
            win_probs_bps,
            event_headline,
        });

        if self.sparkline.len() == self.config.max_sparkline_points {
            let _ = self.sparkline.pop_front();
        }
        self.sparkline.push_back(SparklinePoint {
            tick,
            turn,
            probs_bps: win_probs_bps,
        });

        self.latest_tick = Some(match self.latest_tick {
            Some(prev) => prev.max(tick),
            None => tick,
        });

        win_probs_bps
    }

    /// Records a key-play bookmark (gated from public spectators until its tick
    /// clears anti-snipe delay).
    pub fn record_key_play(
        &mut self,
        tick: u64,
        turn: u32,
        actor_seat_id: u8,
        kind: HighlightKind,
        swing_bps: i32,
        headline: &str,
    ) {
        let (safe_headline, _) = scrub_spoiler_text(headline, self.config.spoiler_book_index);
        self.bookmarks.push(KeyPlayBookmark {
            tick,
            turn,
            actor_seat_id,
            kind,
            swing_bps,
            headline: safe_headline,
        });
        self.bookmarks.sort_by_key(|b| (b.tick, b.actor_seat_id));
    }

    /// Returns the newest frame cleared by anti-snipe delay, strictly redacted
    /// according to `self.config`.
    #[must_use]
    pub fn latest_visible_frame(&self) -> Option<ProjectedCommanderFrame> {
        let latest = self.latest_tick?;
        let cutoff = self.public_cutoff_tick()?;
        let frame = self.frames.iter().rev().find(|f| f.tick <= cutoff)?;
        Some(self.project_frame(frame, latest))
    }

    /// Projects a specific tick if it has cleared anti-snipe delay.
    #[must_use]
    pub fn visible_frame_at_tick(&self, tick: u64) -> Option<ProjectedCommanderFrame> {
        let latest = self.latest_tick?;
        let cutoff = self.public_cutoff_tick()?;
        if tick > cutoff {
            return None;
        }
        let frame = self.frames.iter().find(|f| f.tick == tick)?;
        Some(self.project_frame(frame, latest))
    }

    /// Returns sparkline points visible to spectators (delayed unless replay is unlocked).
    #[must_use]
    pub fn visible_sparkline(&self) -> Vec<SparklinePoint> {
        let Some(cutoff) = self.public_cutoff_tick() else {
            return Vec::new();
        };
        self.sparkline
            .iter()
            .filter(|p| p.tick <= cutoff)
            .cloned()
            .collect()
    }

    /// Returns key-play bookmarks visible to spectators (delayed unless replay is unlocked).
    #[must_use]
    pub fn visible_bookmarks(&self) -> Vec<KeyPlayBookmark> {
        let Some(cutoff) = self.public_cutoff_tick() else {
            return Vec::new();
        };
        self.bookmarks
            .iter()
            .filter(|b| b.tick <= cutoff)
            .cloned()
            .collect()
    }

    /// Returns the largest absolute single-step win-prob swing visible in the sparkline.
    #[must_use]
    pub fn biggest_visible_swing(&self) -> Option<(u64, u8, i32)> {
        let vis = self.visible_sparkline();
        if vis.len() < 2 {
            return None;
        }
        let mut best: Option<(u64, u8, i32)> = None;
        for pair in vis.windows(2) {
            let prev = &pair[0];
            let curr = &pair[1];
            for seat_idx in 0..COMMANDER_SEAT_COUNT {
                let delta =
                    i32::from(curr.probs_bps[seat_idx]) - i32::from(prev.probs_bps[seat_idx]);
                if best.is_none_or(|(_, _, b)| delta.abs() > b.abs()) {
                    best = Some((curr.tick, (seat_idx as u8) + 1, delta));
                }
            }
        }
        best
    }

    /// Deterministic FNV-1a 64-bit digest over canonical JSON state.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        serde_json::to_vec(self)
            .map(|bytes| fnv1a_64(&bytes))
            .unwrap_or(0)
    }

    fn project_frame(
        &self,
        frame: &CommanderMatchFrame,
        latest_tick: u64,
    ) -> ProjectedCommanderFrame {
        let age = latest_tick.saturating_sub(frame.tick);
        let expose_hand = should_expose_zone(
            ZoneVisibilityClass::Hand,
            age,
            self.config.delay_ticks,
            self.config.decklists_visible,
            self.config.replay_unlocked,
        );
        let expose_lib = should_expose_zone(
            ZoneVisibilityClass::LibraryOrder,
            age,
            self.config.delay_ticks,
            self.config.decklists_visible,
            self.config.replay_unlocked,
        );
        let expose_fd = should_expose_zone(
            ZoneVisibilityClass::FaceDownPermanent,
            age,
            self.config.delay_ticks,
            self.config.decklists_visible,
            self.config.replay_unlocked,
        );
        let expose_deck = should_expose_zone(
            ZoneVisibilityClass::PrivateDecklist,
            age,
            self.config.delay_ticks,
            self.config.decklists_visible,
            self.config.replay_unlocked,
        );
        let any_redacted = !(expose_hand && expose_lib && expose_fd && expose_deck);

        let projected_seats = std::array::from_fn(|idx| {
            let src = &frame.seats[idx];
            ProjectedCommanderSeat {
                seat_id: src.seat_id,
                display_name: src.display_name.clone(),
                win_prob_bps: frame.win_probs_bps[idx],
                public_cards: src.public_cards.clone(),
                hand_count: src.hand_cards.len(),
                library_count: src.library_order.len(),
                face_down_count: src.face_down_cards.len(),
                hand_cards: if expose_hand {
                    src.hand_cards.clone()
                } else {
                    Vec::new()
                },
                library_order: if expose_lib {
                    src.library_order.clone()
                } else {
                    Vec::new()
                },
                face_down_cards: if expose_fd {
                    src.face_down_cards.clone()
                } else {
                    Vec::new()
                },
                private_decklist: if expose_deck {
                    src.private_decklist.clone()
                } else {
                    Vec::new()
                },
                hidden_zones_redacted: any_redacted,
            }
        });

        let ticker_line = frame.event_headline.as_ref().map(|headline| {
            let actor = frame
                .seats
                .iter()
                .find(|s| s.seat_id == frame.active_seat_id)
                .map_or("Table", |s| s.display_name.as_str());
            build_spoiler_safe_ticker_line(
                frame.tick,
                frame.turn,
                actor,
                headline,
                0,
                self.config.spoiler_book_index,
            )
        });

        let mut projected = ProjectedCommanderFrame {
            tick: frame.tick,
            turn: frame.turn,
            active_seat_id: frame.active_seat_id,
            frame_age_ticks: age,
            delay_ticks: self.config.delay_ticks,
            decklists_visible: self.config.decklists_visible,
            seats: projected_seats,
            ticker_line,
            digest_fnv1a64: 0,
        };
        let digest = serde_json::to_vec(&projected)
            .map(|bytes| fnv1a_64(&bytes))
            .unwrap_or(0);
        projected.digest_fnv1a64 = digest;
        projected
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): hidden zones NEVER leak when `frame_age_ticks < delay_ticks`
    /// OR when `decklists_visible == false` (while `replay_unlocked == false`).
    #[kani::proof]
    fn kani_hidden_zone_redaction_never_leaks_below_delay() {
        let zone = ZoneVisibilityClass::from_u8_mod(kani::any());
        let age: u64 = kani::any();
        let delay: u64 = kani::any();
        let decklists_visible: bool = kani::any();

        let exposed = should_expose_zone(zone, age, delay, decklists_visible, false);
        if age < delay {
            assert!(!exposed);
        }
        if zone.is_hidden() && !decklists_visible {
            assert!(!exposed);
        }
    }

    /// Harness 2 (zero-escape): normalized 4-seat win probabilities ALWAYS sum to
    /// `<= TOTAL_WIN_PROB_BPS` (`10_000`), and strictly equal `TOTAL_WIN_PROB_BPS`
    /// whenever at least one seat has non-zero weight.
    #[kani::proof]
    fn kani_four_seat_win_prob_sum_bounded() {
        let raw: [u16; COMMANDER_SEAT_COUNT] = [kani::any(), kani::any(), kani::any(), kani::any()];
        let out = normalize_4seat_win_prob_bps(raw);
        let sum = u32::from(out[0]) + u32::from(out[1]) + u32::from(out[2]) + u32::from(out[3]);

        assert!(sum <= u32::from(TOTAL_WIN_PROB_BPS));
        let any_nonzero = raw[0] != 0 || raw[1] != 0 || raw[2] != 0 || raw[3] != 0;
        if any_nonzero {
            assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));
        } else {
            assert_eq!(sum, 0);
        }
    }
}
