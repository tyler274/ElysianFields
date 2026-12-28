#![forbid(unsafe_code)]
//! Player profile, match history, pure-integer bps win-rates, fair-share deltas,
//! per-deck and per-commander breakdowns, head-to-head opponent ledgers,
//! filtered `.efreplay` launcher entries, and tamper-detecting FNV-1a JSON
//! persistence.
//!
//! Designed to be `wasm32-unknown-unknown`-clean, allocation-modest, strictly
//! deterministic, and free of floating-point arithmetic.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod commander_ratings_and_trophies;
pub mod mmr_elo_and_history_ring_bounds;
pub use commander_ratings_and_trophies::{
    ArchetypeAnalyticsRow, ArchetypeMatchEntry, CommanderArchetype, CommanderArchetypeRow,
    DEFAULT_POD_K_FACTOR, DEFAULT_POD_RATING, LapidaryTrophyCase, MAX_POD_K_FACTOR, MAX_POD_RATING,
    MIN_POD_RATING, PodRatingUpdate, TROPHY_BPS_FULL, TrophyEvent, apply_pod_rating_update,
    clamp_pod_rating, compute_archetype_analytics, compute_commander_archetype_rows,
    pairwise_expected_bps,
};
pub use mmr_elo_and_history_ring_bounds::{
    CommanderMatchHistoryRing, HistoryRingEntry, HistoryRingError, MAX_ELO_DELTA,
    MAX_HISTORY_RING_LEN, MIN_HISTORY_RING_LEN, apply_bounded_elo_update_pure,
    clamp_history_ring_capacity, compute_elo_delta_pure, is_rating_in_bounds_pure,
    win_rate_bps_safe_pure,
};

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;
const BPS_SCALE: u64 = 10_000;

/// Supported match formats recorded in a player profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MatchMode {
    Commander4p,
    Story,
    Roguelike,
    PvPvEBetrayal,
    Draft,
    Sealed,
    Standard,
}

impl MatchMode {
    /// Returns a stable lowercase tag for UI display and filtering.
    #[must_use]
    pub const fn as_tag(self) -> &'static str {
        match self {
            Self::Commander4p => "commander_4p",
            Self::Story => "story",
            Self::Roguelike => "roguelike",
            Self::PvPvEBetrayal => "pvpve_betrayal",
            Self::Draft => "draft",
            Self::Sealed => "sealed",
            Self::Standard => "standard",
        }
    }
}

/// Launcher reference pointing to a recorded `.efreplay` artifact and its SHA-256 tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayRef {
    pub launcher_link: String,
    pub sha256: String,
}

impl ReplayRef {
    /// Creates a new replay reference without altering its fields.
    #[must_use]
    pub fn new(launcher_link: impl Into<String>, sha256: impl Into<String>) -> Self {
        Self {
            launcher_link: launcher_link.into(),
            sha256: sha256.into(),
        }
    }

    fn validate(&self) -> Result<(), ProfileError> {
        if self.launcher_link.trim().is_empty() || !self.launcher_link.contains(".efreplay") {
            return Err(ProfileError::InvalidReplayRef(
                "launcher_link must be non-empty and reference a .efreplay file".to_owned(),
            ));
        }
        if self.launcher_link.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        }) {
            return Err(ProfileError::InvalidReplayRef(
                "launcher_link must not contain control, format, or whitespace characters"
                    .to_owned(),
            ));
        }
        let lower_link = self.launcher_link.to_ascii_lowercase();
        if lower_link.contains("..")
            || lower_link.contains("%2e")
            || lower_link.contains("%2f")
            || lower_link.contains('\\')
            || lower_link.contains("%5c")
            || lower_link.contains("%00")
            || lower_link.contains("%25")
            || lower_link.contains("%3a")
            || lower_link.contains("%40")
        {
            return Err(ProfileError::InvalidReplayRef(
                "launcher_link must not contain path traversal or encoded NUL".to_owned(),
            ));
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ProfileError::InvalidReplayRef(
                "sha256 must be a 64-character hex digest".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Single completed match entry stored inside [`PlayerProfileV1`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchRecord {
    pub match_id: String,
    pub mode: MatchMode,
    pub deck_id: String,
    pub commander_name: String,
    pub pod_size: u8,
    pub seat_index: u8,
    pub placement: u8,
    pub won: bool,
    pub turn_ended: u32,
    pub bracket: u8,
    pub auto_pass_count: u32,
    pub opponents: Vec<String>,
    pub replay_ref: ReplayRef,
    pub timestamp_epoch_s: u64,
}

fn has_control_or_invisible(text: &str) -> bool {
    text.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
    })
}

impl MatchRecord {
    fn validate(&self) -> Result<(), ProfileError> {
        if self.match_id.trim().is_empty() || has_control_or_invisible(&self.match_id) {
            return Err(ProfileError::EmptyMatchId);
        }
        if self.deck_id.trim().is_empty() || has_control_or_invisible(&self.deck_id) {
            return Err(ProfileError::EmptyDeckId);
        }
        if self.pod_size < 1 {
            return Err(ProfileError::InvalidPodSize(self.pod_size));
        }
        if self.seat_index >= self.pod_size {
            return Err(ProfileError::InvalidSeatIndex {
                seat_index: self.seat_index,
                pod_size: self.pod_size,
            });
        }
        if self.placement < 1 || self.placement > self.pod_size {
            return Err(ProfileError::InvalidPlacement {
                placement: self.placement,
                pod_size: self.pod_size,
            });
        }
        if self.won != (self.placement == 1) {
            return Err(ProfileError::PlacementWinMismatch {
                placement: self.placement,
                won: self.won,
            });
        }
        self.replay_ref.validate()?;
        Ok(())
    }
}

/// Aggregated statistics for a specific deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckStats {
    pub deck_id: String,
    pub commander_name: String,
    pub matches: u32,
    pub wins: u32,
    pub top2_finishes: u32,
    pub win_rate_bps: u32,
    pub top2_rate_bps: u32,
    pub expected_win_rate_bps: u32,
    pub delta_vs_fair_bps: i32,
    pub avg_end_turn_x100: u32,
    pub total_auto_pass_saves: u64,
}

/// Aggregated leaderboard row keyed by commander name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderLeaderboardRow {
    pub rank: u32,
    pub commander_name: String,
    pub matches: u32,
    pub wins: u32,
    pub top2_finishes: u32,
    pub win_rate_bps: u32,
    pub top2_rate_bps: u32,
    pub expected_win_rate_bps: u32,
    pub delta_vs_fair_bps: i32,
    pub avg_end_turn_x100: u32,
}

/// Head-to-head ledger entry against a single opponent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentHeadToHead {
    pub opponent_id: String,
    pub matches: u32,
    pub wins: u32,
    pub losses: u32,
    pub win_rate_bps: u32,
    pub last_played_epoch_s: u64,
}

/// Filtered entry ready for rendering in a `.efreplay` launcher list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayLauncherEntry {
    pub match_id: String,
    pub mode: MatchMode,
    pub deck_id: String,
    pub commander_name: String,
    pub won: bool,
    pub timestamp_epoch_s: u64,
    pub replay_ref: ReplayRef,
}

/// Optional filter criteria for the `.efreplay` launcher list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayFilter {
    pub mode: Option<MatchMode>,
    pub deck_id: Option<String>,
    pub commander_name: Option<String>,
    pub won_only: bool,
    pub opponent_id: Option<String>,
}

/// High-level profile summary derived deterministically from match history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSummaryView {
    pub player_id: String,
    pub display_name: String,
    pub favorite_commander: String,
    pub bracket_preference: u8,
    pub mode_filter: Option<MatchMode>,
    pub total_matches: u32,
    pub wins: u32,
    pub losses: u32,
    pub top2_finishes: u32,
    pub win_rate_bps: u32,
    pub top2_rate_bps: u32,
    pub expected_fair_win_rate_bps: u32,
    pub delta_vs_fair_bps: i32,
    pub avg_end_turn_x100: u32,
    pub current_win_streak: u32,
    pub best_win_streak: u32,
    pub total_auto_pass_saves: u64,
    pub digest_fnv1a: u64,
}

/// Versioned player profile with tamper-detecting FNV-1a digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerProfileV1 {
    pub player_id: String,
    pub display_name: String,
    pub favorite_commander: String,
    pub bracket_preference: u8,
    pub total_matches: u32,
    pub match_history: Vec<MatchRecord>,
    pub digest_fnv1a: u64,
}

/// Errors returned by profile validation, recording, and JSON verification.
#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("duplicate match_id: {0}")]
    DuplicateMatchId(String),
    #[error("match_id must not be empty")]
    EmptyMatchId,
    #[error("deck_id must not be empty")]
    EmptyDeckId,
    #[error("invalid pod_size: {0} (must be >= 1)")]
    InvalidPodSize(u8),
    #[error("invalid seat_index {seat_index} for pod_size {pod_size}")]
    InvalidSeatIndex { seat_index: u8, pod_size: u8 },
    #[error("invalid placement {placement} for pod_size {pod_size}")]
    InvalidPlacement { placement: u8, pod_size: u8 },
    #[error("won={won} does not match placement={placement} (only placement 1 wins)")]
    PlacementWinMismatch { placement: u8, won: bool },
    #[error("invalid replay_ref: {0}")]
    InvalidReplayRef(String),
    #[error("JSON serialization error: {0}")]
    JsonError(#[from] serde_json::Error),
    #[error("profile digest mismatch: expected {expected:#018x}, actual {actual:#018x}")]
    DigestMismatch { expected: u64, actual: u64 },
    #[error("total_matches mismatch: recorded {recorded}, actual {actual}")]
    TotalMatchesMismatch { recorded: u32, actual: usize },
}

/// Computes the pure-integer fair-share win rate in basis points (`10_000 / pod_size`).
#[must_use]
pub const fn expected_fair_win_rate_bps(pod_size: u8) -> u32 {
    if pod_size == 0 {
        return 0;
    }
    (BPS_SCALE / pod_size as u64) as u32
}

/// Computes an integer basis-points rate (`numerator * 10_000 / denominator`), clamped to `0..=10_000`.
#[must_use]
pub const fn rate_bps(numerator: u32, denominator: u32) -> u32 {
    if denominator == 0 {
        return 0;
    }
    let raw = (numerator as u64 * BPS_SCALE) / denominator as u64;
    if raw > BPS_SCALE {
        BPS_SCALE as u32
    } else {
        raw as u32
    }
}

impl PlayerProfileV1 {
    /// Creates an empty player profile with an initialized FNV-1a digest.
    #[must_use]
    pub fn new(
        player_id: impl Into<String>,
        display_name: impl Into<String>,
        favorite_commander: impl Into<String>,
        bracket_preference: u8,
    ) -> Self {
        let mut profile = Self {
            player_id: player_id.into(),
            display_name: display_name.into(),
            favorite_commander: favorite_commander.into(),
            bracket_preference,
            total_matches: 0,
            match_history: Vec::new(),
            digest_fnv1a: 0,
        };
        profile.refresh_digest();
        profile
    }

    /// Recomputes and stores `digest_fnv1a` from the profile payload.
    pub fn refresh_digest(&mut self) {
        self.total_matches = u32::try_from(self.match_history.len()).unwrap_or(u32::MAX);
        self.digest_fnv1a = self.compute_digest();
    }

    /// Computes the canonical 64-bit FNV-1a digest over all profile fields except `digest_fnv1a`.
    #[must_use]
    pub fn compute_digest(&self) -> u64 {
        let mut h = Fnv1a::new();
        h.write_str(&self.player_id);
        h.write_str(&self.display_name);
        h.write_str(&self.favorite_commander);
        h.write_u8(self.bracket_preference);
        h.write_u32(self.total_matches);
        h.write_u64(self.match_history.len() as u64);
        for m in &self.match_history {
            h.write_str(&m.match_id);
            h.write_str(m.mode.as_tag());
            h.write_str(&m.deck_id);
            h.write_str(&m.commander_name);
            h.write_u8(m.pod_size);
            h.write_u8(m.seat_index);
            h.write_u8(m.placement);
            h.write_u8(u8::from(m.won));
            h.write_u32(m.turn_ended);
            h.write_u8(m.bracket);
            h.write_u32(m.auto_pass_count);
            h.write_u64(m.opponents.len() as u64);
            for opp in &m.opponents {
                h.write_str(opp);
            }
            h.write_str(&m.replay_ref.launcher_link);
            h.write_str(&m.replay_ref.sha256);
            h.write_u64(m.timestamp_epoch_s);
        }
        h.finish()
    }

    /// Records a match idempotently, rejecting duplicates and invalid fields.
    pub fn record_match(&mut self, record: MatchRecord) -> Result<(), ProfileError> {
        record.validate()?;
        let incoming_id = record.match_id.trim();
        if self
            .match_history
            .iter()
            .any(|existing| existing.match_id.trim() == incoming_id)
        {
            return Err(ProfileError::DuplicateMatchId(record.match_id));
        }
        self.match_history.push(record);
        self.refresh_digest();
        Ok(())
    }

    /// Returns a summary view over all matches or filtered by a single [`MatchMode`].
    #[must_use]
    pub fn summary(&self, mode_filter: Option<MatchMode>) -> ProfileSummaryView {
        let mut filtered: Vec<&MatchRecord> = self
            .match_history
            .iter()
            .filter(|m| mode_filter.is_none_or(|mode| m.mode == mode))
            .collect();
        filtered.sort_by(|a, b| {
            a.timestamp_epoch_s
                .cmp(&b.timestamp_epoch_s)
                .then_with(|| a.match_id.cmp(&b.match_id))
        });

        let total_matches = u32::try_from(filtered.len()).unwrap_or(u32::MAX);
        let mut wins = 0u32;
        let mut top2_finishes = 0u32;
        let mut expected_sum = 0u64;
        let mut turns_sum = 0u64;
        let mut total_auto_pass_saves = 0u64;
        let mut current_streak = 0u32;
        let mut best_streak = 0u32;

        for m in &filtered {
            if m.won {
                wins = wins.saturating_add(1);
                current_streak = current_streak.saturating_add(1);
                if current_streak > best_streak {
                    best_streak = current_streak;
                }
            } else {
                current_streak = 0;
            }
            if m.placement <= 2 {
                top2_finishes = top2_finishes.saturating_add(1);
            }
            expected_sum =
                expected_sum.saturating_add(u64::from(expected_fair_win_rate_bps(m.pod_size)));
            turns_sum = turns_sum.saturating_add(u64::from(m.turn_ended));
            total_auto_pass_saves =
                total_auto_pass_saves.saturating_add(u64::from(m.auto_pass_count));
        }

        let losses = total_matches.saturating_sub(wins);
        let win_rate_bps = rate_bps(wins, total_matches);
        let top2_rate_bps = rate_bps(top2_finishes, total_matches);
        let expected_fair = if total_matches == 0 {
            0
        } else {
            u32::try_from(expected_sum / u64::from(total_matches)).unwrap_or(u32::MAX)
        };
        let delta_vs_fair_bps = (win_rate_bps as i32) - (expected_fair as i32);
        let avg_end_turn_x100 = if total_matches == 0 {
            0
        } else {
            u32::try_from(turns_sum.saturating_mul(100) / u64::from(total_matches))
                .unwrap_or(u32::MAX)
        };

        ProfileSummaryView {
            player_id: self.player_id.clone(),
            display_name: self.display_name.clone(),
            favorite_commander: self.favorite_commander.clone(),
            bracket_preference: self.bracket_preference,
            mode_filter,
            total_matches,
            wins,
            losses,
            top2_finishes,
            win_rate_bps,
            top2_rate_bps,
            expected_fair_win_rate_bps: expected_fair,
            delta_vs_fair_bps,
            avg_end_turn_x100,
            current_win_streak: current_streak,
            best_win_streak: best_streak,
            total_auto_pass_saves,
            digest_fnv1a: self.digest_fnv1a,
        }
    }

    /// Computes per-deck statistics sorted by `deck_id`, optionally filtered by mode.
    #[must_use]
    pub fn deck_stats(&self, mode_filter: Option<MatchMode>) -> Vec<DeckStats> {
        let mut groups: BTreeMap<&str, (&str, Accumulator)> = BTreeMap::new();
        for m in &self.match_history {
            if mode_filter.is_some_and(|mode| m.mode != mode) {
                continue;
            }
            let entry = groups
                .entry(m.deck_id.as_str())
                .or_insert_with(|| (m.commander_name.as_str(), Accumulator::default()));
            entry.1.push(m);
        }

        groups
            .into_iter()
            .map(|(deck_id, (commander_name, acc))| {
                let win_rate_bps = rate_bps(acc.wins, acc.matches);
                let top2_rate_bps = rate_bps(acc.top2_finishes, acc.matches);
                let expected = acc.expected_bps();
                DeckStats {
                    deck_id: deck_id.to_owned(),
                    commander_name: commander_name.to_owned(),
                    matches: acc.matches,
                    wins: acc.wins,
                    top2_finishes: acc.top2_finishes,
                    win_rate_bps,
                    top2_rate_bps,
                    expected_win_rate_bps: expected,
                    delta_vs_fair_bps: (win_rate_bps as i32) - (expected as i32),
                    avg_end_turn_x100: acc.avg_end_turn_x100(),
                    total_auto_pass_saves: acc.auto_pass_saves,
                }
            })
            .collect()
    }

    /// Computes a deterministic commander leaderboard sorted by win rate desc, delta desc,
    /// matches desc, and commander name asc.
    #[must_use]
    pub fn commander_leaderboard(
        &self,
        mode_filter: Option<MatchMode>,
    ) -> Vec<CommanderLeaderboardRow> {
        let mut groups: BTreeMap<&str, Accumulator> = BTreeMap::new();
        for m in &self.match_history {
            if mode_filter.is_some_and(|mode| m.mode != mode) {
                continue;
            }
            groups.entry(m.commander_name.as_str()).or_default().push(m);
        }

        let mut rows: Vec<CommanderLeaderboardRow> = groups
            .into_iter()
            .map(|(commander_name, acc)| {
                let win_rate_bps = rate_bps(acc.wins, acc.matches);
                let top2_rate_bps = rate_bps(acc.top2_finishes, acc.matches);
                let expected = acc.expected_bps();
                CommanderLeaderboardRow {
                    rank: 0,
                    commander_name: commander_name.to_owned(),
                    matches: acc.matches,
                    wins: acc.wins,
                    top2_finishes: acc.top2_finishes,
                    win_rate_bps,
                    top2_rate_bps,
                    expected_win_rate_bps: expected,
                    delta_vs_fair_bps: (win_rate_bps as i32) - (expected as i32),
                    avg_end_turn_x100: acc.avg_end_turn_x100(),
                }
            })
            .collect();

        rows.sort_by(|a, b| {
            b.win_rate_bps
                .cmp(&a.win_rate_bps)
                .then_with(|| b.delta_vs_fair_bps.cmp(&a.delta_vs_fair_bps))
                .then_with(|| b.matches.cmp(&a.matches))
                .then_with(|| a.commander_name.cmp(&b.commander_name))
        });

        for (idx, row) in rows.iter_mut().enumerate() {
            row.rank = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        }
        rows
    }

    /// Computes head-to-head statistics against every opponent encountered, sorted by
    /// `matches` desc then `opponent_id` asc.
    #[must_use]
    pub fn head_to_head_ledger(&self, mode_filter: Option<MatchMode>) -> Vec<OpponentHeadToHead> {
        let mut ledger: BTreeMap<&str, (u32, u32, u64)> = BTreeMap::new();
        for m in &self.match_history {
            if mode_filter.is_some_and(|mode| m.mode != mode) {
                continue;
            }
            for opp in &m.opponents {
                let entry = ledger.entry(opp.as_str()).or_insert((0, 0, 0));
                entry.0 = entry.0.saturating_add(1);
                if m.won {
                    entry.1 = entry.1.saturating_add(1);
                }
                if m.timestamp_epoch_s > entry.2 {
                    entry.2 = m.timestamp_epoch_s;
                }
            }
        }

        let mut rows: Vec<OpponentHeadToHead> = ledger
            .into_iter()
            .map(|(opp_id, (matches, wins, last_ts))| OpponentHeadToHead {
                opponent_id: opp_id.to_owned(),
                matches,
                wins,
                losses: matches.saturating_sub(wins),
                win_rate_bps: rate_bps(wins, matches),
                last_played_epoch_s: last_ts,
            })
            .collect();

        rows.sort_by(|a, b| {
            b.matches
                .cmp(&a.matches)
                .then_with(|| a.opponent_id.cmp(&b.opponent_id))
        });
        rows
    }

    /// Returns filtered `.efreplay` launcher entries sorted newest-first, then `match_id` asc.
    #[must_use]
    pub fn replay_launcher_entries(&self, filter: &ReplayFilter) -> Vec<ReplayLauncherEntry> {
        let mut entries: Vec<ReplayLauncherEntry> = self
            .match_history
            .iter()
            .filter(|m| {
                filter.mode.is_none_or(|mode| m.mode == mode)
                    && filter
                        .deck_id
                        .as_deref()
                        .is_none_or(|deck| m.deck_id == deck)
                    && filter
                        .commander_name
                        .as_deref()
                        .is_none_or(|cmd| m.commander_name == cmd)
                    && (!filter.won_only || m.won)
                    && filter
                        .opponent_id
                        .as_deref()
                        .is_none_or(|opp| m.opponents.iter().any(|o| o == opp))
            })
            .map(|m| ReplayLauncherEntry {
                match_id: m.match_id.clone(),
                mode: m.mode,
                deck_id: m.deck_id.clone(),
                commander_name: m.commander_name.clone(),
                won: m.won,
                timestamp_epoch_s: m.timestamp_epoch_s,
                replay_ref: m.replay_ref.clone(),
            })
            .collect();

        entries.sort_by(|a, b| {
            b.timestamp_epoch_s
                .cmp(&a.timestamp_epoch_s)
                .then_with(|| a.match_id.cmp(&b.match_id))
        });
        entries
    }

    /// Serializes this profile to JSON after verifying its digest is current.
    pub fn to_json_verified(&self) -> Result<String, ProfileError> {
        self.verify()?;
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Deserializes a profile from JSON and rejects tampered, inconsistent, or duplicate data.
    pub fn from_json_verified(json: &str) -> Result<Self, ProfileError> {
        let profile: Self = serde_json::from_str(json)?;
        profile.verify()?;
        Ok(profile)
    }

    /// Verifies `total_matches`, record invariants, duplicate `match_id`s, and FNV-1a digest.
    pub fn verify(&self) -> Result<(), ProfileError> {
        if self.total_matches as usize != self.match_history.len() {
            return Err(ProfileError::TotalMatchesMismatch {
                recorded: self.total_matches,
                actual: self.match_history.len(),
            });
        }
        let mut seen = BTreeSet::new();
        for record in &self.match_history {
            record.validate()?;
            if !seen.insert(record.match_id.trim()) {
                return Err(ProfileError::DuplicateMatchId(record.match_id.clone()));
            }
        }
        let actual = self.compute_digest();
        if actual != self.digest_fnv1a {
            return Err(ProfileError::DigestMismatch {
                expected: self.digest_fnv1a,
                actual,
            });
        }
        Ok(())
    }
}

#[derive(Default)]
struct Accumulator {
    matches: u32,
    wins: u32,
    top2_finishes: u32,
    expected_sum: u64,
    turns_sum: u64,
    auto_pass_saves: u64,
}

impl Accumulator {
    fn push(&mut self, m: &MatchRecord) {
        self.matches = self.matches.saturating_add(1);
        if m.won {
            self.wins = self.wins.saturating_add(1);
        }
        if m.placement <= 2 {
            self.top2_finishes = self.top2_finishes.saturating_add(1);
        }
        self.expected_sum = self
            .expected_sum
            .saturating_add(u64::from(expected_fair_win_rate_bps(m.pod_size)));
        self.turns_sum = self.turns_sum.saturating_add(u64::from(m.turn_ended));
        self.auto_pass_saves = self
            .auto_pass_saves
            .saturating_add(u64::from(m.auto_pass_count));
    }

    fn expected_bps(&self) -> u32 {
        if self.matches == 0 {
            0
        } else {
            u32::try_from(self.expected_sum / u64::from(self.matches)).unwrap_or(u32::MAX)
        }
    }

    fn avg_end_turn_x100(&self) -> u32 {
        if self.matches == 0 {
            0
        } else {
            u32::try_from(self.turns_sum.saturating_mul(100) / u64::from(self.matches))
                .unwrap_or(u32::MAX)
        }
    }
}

struct Fnv1a(u64);

impl Fnv1a {
    const fn new() -> Self {
        Self(FNV1A_OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(FNV1A_PRIME);
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    const fn finish(self) -> u64 {
        self.0
    }
}

/// Returns a deterministic showcase profile exercising multiple formats, decks,
/// commanders, opponents, streaks, and `.efreplay` launcher entries.
#[must_use]
pub fn showcase_match_stats_profile() -> PlayerProfileV1 {
    let mut profile =
        PlayerProfileV1::new("player-showcase-001", "Astraea", "Seraphine, Tideweaver", 3);

    let records = vec![
        MatchRecord {
            match_id: "m-0001".to_owned(),
            mode: MatchMode::Commander4p,
            deck_id: "deck-tideweaver".to_owned(),
            commander_name: "Seraphine, Tideweaver".to_owned(),
            pod_size: 4,
            seat_index: 0,
            placement: 1,
            won: true,
            turn_ended: 9,
            bracket: 3,
            auto_pass_count: 14,
            opponents: vec![
                "op-bryn".to_owned(),
                "op-cael".to_owned(),
                "op-dara".to_owned(),
            ],
            replay_ref: ReplayRef::new(
                "ef://replay/m-0001.efreplay",
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ),
            timestamp_epoch_s: 1_760_000_100,
        },
        MatchRecord {
            match_id: "m-0002".to_owned(),
            mode: MatchMode::Commander4p,
            deck_id: "deck-tideweaver".to_owned(),
            commander_name: "Seraphine, Tideweaver".to_owned(),
            pod_size: 4,
            seat_index: 2,
            placement: 2,
            won: false,
            turn_ended: 11,
            bracket: 3,
            auto_pass_count: 18,
            opponents: vec![
                "op-bryn".to_owned(),
                "op-elen".to_owned(),
                "op-finn".to_owned(),
            ],
            replay_ref: ReplayRef::new(
                "ef://replay/m-0002.efreplay",
                "1123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ),
            timestamp_epoch_s: 1_760_001_200,
        },
        MatchRecord {
            match_id: "m-0003".to_owned(),
            mode: MatchMode::Standard,
            deck_id: "deck-ember-tempo".to_owned(),
            commander_name: "None (Standard)".to_owned(),
            pod_size: 2,
            seat_index: 1,
            placement: 1,
            won: true,
            turn_ended: 6,
            bracket: 2,
            auto_pass_count: 9,
            opponents: vec!["op-cael".to_owned()],
            replay_ref: ReplayRef::new(
                "ef://replay/m-0003.efreplay",
                "2123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ),
            timestamp_epoch_s: 1_760_002_300,
        },
        MatchRecord {
            match_id: "m-0004".to_owned(),
            mode: MatchMode::Commander4p,
            deck_id: "deck-ironroot".to_owned(),
            commander_name: "Thane of Ironroot".to_owned(),
            pod_size: 4,
            seat_index: 3,
            placement: 1,
            won: true,
            turn_ended: 10,
            bracket: 3,
            auto_pass_count: 21,
            opponents: vec![
                "op-bryn".to_owned(),
                "op-cael".to_owned(),
                "op-gwen".to_owned(),
            ],
            replay_ref: ReplayRef::new(
                "ef://replay/m-0004.efreplay",
                "3123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ),
            timestamp_epoch_s: 1_760_003_400,
        },
        MatchRecord {
            match_id: "m-0005".to_owned(),
            mode: MatchMode::Draft,
            deck_id: "deck-draft-04".to_owned(),
            commander_name: "None (Draft)".to_owned(),
            pod_size: 2,
            seat_index: 0,
            placement: 2,
            won: false,
            turn_ended: 8,
            bracket: 1,
            auto_pass_count: 7,
            opponents: vec!["op-dara".to_owned()],
            replay_ref: ReplayRef::new(
                "ef://replay/m-0005.efreplay",
                "4123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ),
            timestamp_epoch_s: 1_760_004_500,
        },
        MatchRecord {
            match_id: "m-0006".to_owned(),
            mode: MatchMode::PvPvEBetrayal,
            deck_id: "deck-tideweaver".to_owned(),
            commander_name: "Seraphine, Tideweaver".to_owned(),
            pod_size: 3,
            seat_index: 1,
            placement: 1,
            won: true,
            turn_ended: 12,
            bracket: 3,
            auto_pass_count: 16,
            opponents: vec!["op-elen".to_owned(), "op-gwen".to_owned()],
            replay_ref: ReplayRef::new(
                "ef://replay/m-0006.efreplay",
                "5123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ),
            timestamp_epoch_s: 1_760_005_600,
        },
    ];

    for record in records {
        let _ = profile.record_match(record);
    }
    profile
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_replay(id: &str, ch: char) -> ReplayRef {
        ReplayRef::new(
            format!("ef://replay/{id}.efreplay"),
            std::iter::repeat_n(ch, 64).collect::<String>(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn make_record(
        match_id: &str,
        mode: MatchMode,
        deck_id: &str,
        commander: &str,
        pod_size: u8,
        seat_index: u8,
        placement: u8,
        turn_ended: u32,
        auto_pass_count: u32,
        opponents: &[&str],
        ts: u64,
    ) -> MatchRecord {
        MatchRecord {
            match_id: match_id.to_owned(),
            mode,
            deck_id: deck_id.to_owned(),
            commander_name: commander.to_owned(),
            pod_size,
            seat_index,
            placement,
            won: placement == 1,
            turn_ended,
            bracket: 3,
            auto_pass_count,
            opponents: opponents.iter().map(|s| (*s).to_owned()).collect(),
            replay_ref: sample_replay(match_id, 'a'),
            timestamp_epoch_s: ts,
        }
    }

    #[test]
    fn empty_profile_summary_is_zeroed_and_verified() {
        let p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let s = p.summary(None);
        assert_eq!(s.total_matches, 0);
        assert_eq!(s.wins, 0);
        assert_eq!(s.losses, 0);
        assert_eq!(s.top2_finishes, 0);
        assert_eq!(s.win_rate_bps, 0);
        assert_eq!(s.top2_rate_bps, 0);
        assert_eq!(s.expected_fair_win_rate_bps, 0);
        assert_eq!(s.delta_vs_fair_bps, 0);
        assert_eq!(s.avg_end_turn_x100, 0);
        assert_eq!(s.current_win_streak, 0);
        assert_eq!(s.best_win_streak, 0);
        assert_eq!(s.total_auto_pass_saves, 0);
        assert!(p.verify().is_ok());
    }

    #[test]
    fn expected_fair_win_rate_integer_math() {
        assert_eq!(expected_fair_win_rate_bps(0), 0);
        assert_eq!(expected_fair_win_rate_bps(1), 10_000);
        assert_eq!(expected_fair_win_rate_bps(2), 5_000);
        assert_eq!(expected_fair_win_rate_bps(3), 3_333);
        assert_eq!(expected_fair_win_rate_bps(4), 2_500);
        assert_eq!(expected_fair_win_rate_bps(5), 2_000);
    }

    #[test]
    fn rate_bps_handles_zero_and_exact_ratios() {
        assert_eq!(rate_bps(0, 0), 0);
        assert_eq!(rate_bps(1, 4), 2_500);
        assert_eq!(rate_bps(2, 3), 6_666);
        assert_eq!(rate_bps(4, 4), 10_000);
    }

    #[test]
    fn record_match_updates_total_and_digest() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let d0 = p.digest_fnv1a;
        p.record_match(make_record(
            "m1",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            0,
            1,
            8,
            12,
            &["o1", "o2", "o3"],
            100,
        ))
        .unwrap();
        assert_eq!(p.total_matches, 1);
        assert_ne!(p.digest_fnv1a, d0);
        assert!(p.verify().is_ok());
    }

    #[test]
    fn duplicate_match_id_is_rejected_idempotently() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let r = make_record(
            "dup-1",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            0,
            1,
            8,
            5,
            &["o1"],
            100,
        );
        p.record_match(r.clone()).unwrap();
        let before_digest = p.digest_fnv1a;
        let err = p.record_match(r).unwrap_err();
        assert!(matches!(err, ProfileError::DuplicateMatchId(id) if id == "dup-1"));
        assert_eq!(p.total_matches, 1);
        assert_eq!(p.digest_fnv1a, before_digest);
    }

    #[test]
    fn empty_match_id_is_rejected() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let err = p
            .record_match(make_record(
                "   ",
                MatchMode::Standard,
                "d1",
                "None",
                2,
                0,
                1,
                5,
                0,
                &["o1"],
                100,
            ))
            .unwrap_err();
        assert!(matches!(err, ProfileError::EmptyMatchId));
    }

    #[test]
    fn empty_deck_id_is_rejected() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let err = p
            .record_match(make_record(
                "m1",
                MatchMode::Standard,
                "",
                "None",
                2,
                0,
                1,
                5,
                0,
                &["o1"],
                100,
            ))
            .unwrap_err();
        assert!(matches!(err, ProfileError::EmptyDeckId));
    }

    #[test]
    fn invalid_pod_size_zero_is_rejected() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let mut r = make_record(
            "m1",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            0,
            1,
            5,
            0,
            &[],
            100,
        );
        r.pod_size = 0;
        let err = p.record_match(r).unwrap_err();
        assert!(matches!(err, ProfileError::InvalidPodSize(0)));
    }

    #[test]
    fn invalid_seat_index_is_rejected() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let err = p
            .record_match(make_record(
                "m1",
                MatchMode::Commander4p,
                "d1",
                "Vael",
                4,
                4,
                1,
                5,
                0,
                &[],
                100,
            ))
            .unwrap_err();
        assert!(matches!(
            err,
            ProfileError::InvalidSeatIndex {
                seat_index: 4,
                pod_size: 4
            }
        ));
    }

    #[test]
    fn invalid_placement_zero_and_above_pod_size_rejected() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let mut r0 = make_record(
            "m1",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            0,
            1,
            5,
            0,
            &[],
            100,
        );
        r0.placement = 0;
        r0.won = false;
        assert!(matches!(
            p.record_match(r0),
            Err(ProfileError::InvalidPlacement {
                placement: 0,
                pod_size: 4
            })
        ));

        let mut r5 = make_record(
            "m2",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            0,
            1,
            5,
            0,
            &[],
            101,
        );
        r5.placement = 5;
        r5.won = false;
        assert!(matches!(
            p.record_match(r5),
            Err(ProfileError::InvalidPlacement {
                placement: 5,
                pod_size: 4
            })
        ));
    }

    #[test]
    fn placement_win_mismatch_is_rejected() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let mut r = make_record(
            "m1",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            0,
            2,
            5,
            0,
            &[],
            100,
        );
        r.won = true;
        assert!(matches!(
            p.record_match(r),
            Err(ProfileError::PlacementWinMismatch {
                placement: 2,
                won: true
            })
        ));
    }

    #[test]
    fn invalid_replay_ref_extension_and_sha_rejected() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let mut r1 = make_record(
            "m1",
            MatchMode::Standard,
            "d1",
            "None",
            2,
            0,
            1,
            5,
            0,
            &[],
            100,
        );
        r1.replay_ref.launcher_link = "ef://replay/m1.json".to_owned();
        assert!(matches!(
            p.record_match(r1),
            Err(ProfileError::InvalidReplayRef(_))
        ));

        let mut r2 = make_record(
            "m2",
            MatchMode::Standard,
            "d1",
            "None",
            2,
            0,
            1,
            5,
            0,
            &[],
            101,
        );
        r2.replay_ref.sha256 = "not-hex".to_owned();
        assert!(matches!(
            p.record_match(r2),
            Err(ProfileError::InvalidReplayRef(_))
        ));
    }

    #[test]
    fn summary_computes_exact_integer_metrics_and_fair_delta() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        // 4 matches in 4-player Commander: placements 1, 2, 3, 1
        // wins = 2 (5000 bps), top2 = 3 (7500 bps), fair = 2500 bps, delta = +2500 bps
        // turns = 8 + 10 + 9 + 11 = 38 => avg_end_turn_x100 = 950
        p.record_match(make_record(
            "m1",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            0,
            1,
            8,
            10,
            &["a"],
            10,
        ))
        .unwrap();
        p.record_match(make_record(
            "m2",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            1,
            2,
            10,
            12,
            &["a"],
            20,
        ))
        .unwrap();
        p.record_match(make_record(
            "m3",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            2,
            3,
            9,
            8,
            &["b"],
            30,
        ))
        .unwrap();
        p.record_match(make_record(
            "m4",
            MatchMode::Commander4p,
            "d1",
            "Vael",
            4,
            3,
            1,
            11,
            20,
            &["b"],
            40,
        ))
        .unwrap();

        let s = p.summary(Some(MatchMode::Commander4p));
        assert_eq!(s.total_matches, 4);
        assert_eq!(s.wins, 2);
        assert_eq!(s.losses, 2);
        assert_eq!(s.top2_finishes, 3);
        assert_eq!(s.win_rate_bps, 5_000);
        assert_eq!(s.top2_rate_bps, 7_500);
        assert_eq!(s.expected_fair_win_rate_bps, 2_500);
        assert_eq!(s.delta_vs_fair_bps, 2_500);
        assert_eq!(s.avg_end_turn_x100, 950);
        assert_eq!(s.total_auto_pass_saves, 50);
    }

    #[test]
    fn negative_delta_vs_fair_share_works() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        p.record_match(make_record(
            "m1",
            MatchMode::Standard,
            "d1",
            "None",
            2,
            0,
            2,
            7,
            3,
            &["o"],
            10,
        ))
        .unwrap();
        let s = p.summary(None);
        assert_eq!(s.win_rate_bps, 0);
        assert_eq!(s.expected_fair_win_rate_bps, 5_000);
        assert_eq!(s.delta_vs_fair_bps, -5_000);
    }

    #[test]
    fn win_streaks_are_chronological_regardless_of_insertion_order() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        // Insert out of timestamp order: W(10), W(20), L(30), W(40), W(50), W(60)
        p.record_match(make_record(
            "m5",
            MatchMode::Standard,
            "d1",
            "N",
            2,
            0,
            1,
            5,
            1,
            &[],
            50,
        ))
        .unwrap();
        p.record_match(make_record(
            "m3",
            MatchMode::Standard,
            "d1",
            "N",
            2,
            0,
            2,
            5,
            1,
            &[],
            30,
        ))
        .unwrap();
        p.record_match(make_record(
            "m1",
            MatchMode::Standard,
            "d1",
            "N",
            2,
            0,
            1,
            5,
            1,
            &[],
            10,
        ))
        .unwrap();
        p.record_match(make_record(
            "m6",
            MatchMode::Standard,
            "d1",
            "N",
            2,
            0,
            1,
            5,
            1,
            &[],
            60,
        ))
        .unwrap();
        p.record_match(make_record(
            "m2",
            MatchMode::Standard,
            "d1",
            "N",
            2,
            0,
            1,
            5,
            1,
            &[],
            20,
        ))
        .unwrap();
        p.record_match(make_record(
            "m4",
            MatchMode::Standard,
            "d1",
            "N",
            2,
            0,
            1,
            5,
            1,
            &[],
            40,
        ))
        .unwrap();

        let s = p.summary(None);
        assert_eq!(s.best_win_streak, 3);
        assert_eq!(s.current_win_streak, 3);
    }

    #[test]
    fn mode_filter_isolates_every_supported_format() {
        let mut p = PlayerProfileV1::new("p1", "Kestrel", "Vael", 3);
        let modes = [
            (MatchMode::Commander4p, 4),
            (MatchMode::Story, 2),
            (MatchMode::Roguelike, 2),
            (MatchMode::PvPvEBetrayal, 3),
            (MatchMode::Draft, 2),
            (MatchMode::Sealed, 2),
            (MatchMode::Standard, 2),
        ];
        for (i, (mode, pod)) in modes.iter().enumerate() {
            p.record_match(make_record(
                &format!("m-{i}"),
                *mode,
                &format!("deck-{i}"),
                "Cmd",
                *pod,
                0,
                1,
                6,
                2,
                &["opp"],
                100 + i as u64,
            ))
            .unwrap();
        }
        assert_eq!(p.summary(None).total_matches, 7);
        for (mode, pod) in modes {
            let s = p.summary(Some(mode));
            assert_eq!(s.total_matches, 1);
            assert_eq!(
                s.expected_fair_win_rate_bps,
                expected_fair_win_rate_bps(pod)
            );
        }
    }

    #[test]
    fn deck_stats_groups_and_sorts_deterministically() {
        let p = showcase_match_stats_profile();
        let decks = p.deck_stats(Some(MatchMode::Commander4p));
        assert_eq!(decks.len(), 2);
        assert_eq!(decks[0].deck_id, "deck-ironroot");
        assert_eq!(decks[0].win_rate_bps, 10_000);
        assert_eq!(decks[0].delta_vs_fair_bps, 7_500);
        assert_eq!(decks[1].deck_id, "deck-tideweaver");
        assert_eq!(decks[1].matches, 2);
        assert_eq!(decks[1].wins, 1);
        assert_eq!(decks[1].top2_finishes, 2);
        assert_eq!(decks[1].top2_rate_bps, 10_000);
        assert_eq!(decks[1].total_auto_pass_saves, 32);
    }

    #[test]
    fn commander_leaderboard_ranks_by_win_rate_then_delta_then_matches() {
        let p = showcase_match_stats_profile();
        let board = p.commander_leaderboard(Some(MatchMode::Commander4p));
        assert_eq!(board.len(), 2);
        assert_eq!(board[0].rank, 1);
        assert_eq!(board[0].commander_name, "Thane of Ironroot");
        assert_eq!(board[1].rank, 2);
        assert_eq!(board[1].commander_name, "Seraphine, Tideweaver");
    }

    #[test]
    fn head_to_head_ledger_counts_wins_losses_and_last_played() {
        let p = showcase_match_stats_profile();
        let ledger = p.head_to_head_ledger(None);
        let bryn = ledger.iter().find(|r| r.opponent_id == "op-bryn").unwrap();
        assert_eq!(bryn.matches, 3);
        assert_eq!(bryn.wins, 2);
        assert_eq!(bryn.losses, 1);
        assert_eq!(bryn.win_rate_bps, 6_666);
        assert_eq!(bryn.last_played_epoch_s, 1_760_003_400);
    }

    #[test]
    fn replay_launcher_filters_by_mode_deck_commander_won_and_opponent() {
        let p = showcase_match_stats_profile();
        let all = p.replay_launcher_entries(&ReplayFilter::default());
        assert_eq!(all.len(), 6);
        assert_eq!(all[0].match_id, "m-0006");

        let wins_vs_bryn = p.replay_launcher_entries(&ReplayFilter {
            mode: Some(MatchMode::Commander4p),
            won_only: true,
            opponent_id: Some("op-bryn".to_owned()),
            ..ReplayFilter::default()
        });
        assert_eq!(wins_vs_bryn.len(), 2);
        assert_eq!(wins_vs_bryn[0].match_id, "m-0004");
        assert_eq!(wins_vs_bryn[1].match_id, "m-0001");

        let by_deck = p.replay_launcher_entries(&ReplayFilter {
            deck_id: Some("deck-ember-tempo".to_owned()),
            ..ReplayFilter::default()
        });
        assert_eq!(by_deck.len(), 1);
        assert_eq!(by_deck[0].match_id, "m-0003");

        let by_cmd = p.replay_launcher_entries(&ReplayFilter {
            commander_name: Some("Seraphine, Tideweaver".to_owned()),
            ..ReplayFilter::default()
        });
        assert_eq!(by_cmd.len(), 3);
    }

    #[test]
    fn json_round_trip_verified_preserves_exact_profile() {
        let p = showcase_match_stats_profile();
        let json = p.to_json_verified().unwrap();
        let restored = PlayerProfileV1::from_json_verified(&json).unwrap();
        assert_eq!(p, restored);
    }

    #[test]
    fn json_tampering_display_name_is_rejected() {
        let p = showcase_match_stats_profile();
        let json = p.to_json_verified().unwrap();
        let tampered = json.replace("Astraea", "Tampered");
        assert!(matches!(
            PlayerProfileV1::from_json_verified(&tampered),
            Err(ProfileError::DigestMismatch { .. })
        ));
    }

    #[test]
    fn json_tampering_match_outcome_is_rejected() {
        let p = showcase_match_stats_profile();
        let json = p.to_json_verified().unwrap();
        let tampered = json.replace("\"turn_ended\": 9", "\"turn_ended\": 1");
        assert!(matches!(
            PlayerProfileV1::from_json_verified(&tampered),
            Err(ProfileError::DigestMismatch { .. })
        ));
    }

    #[test]
    fn json_tampering_total_matches_is_rejected() {
        let p = showcase_match_stats_profile();
        let json = p.to_json_verified().unwrap();
        let tampered = json.replace("\"total_matches\": 6", "\"total_matches\": 99");
        assert!(matches!(
            PlayerProfileV1::from_json_verified(&tampered),
            Err(ProfileError::TotalMatchesMismatch {
                recorded: 99,
                actual: 6
            })
        ));
    }

    #[test]
    fn digest_is_deterministic_across_rebuilds() {
        let a = showcase_match_stats_profile();
        let b = showcase_match_stats_profile();
        assert_eq!(a.digest_fnv1a, b.digest_fnv1a);
        assert_eq!(a.summary(None), b.summary(None));
        assert_eq!(a.deck_stats(None), b.deck_stats(None));
        assert_eq!(a.commander_leaderboard(None), b.commander_leaderboard(None));
        assert_eq!(a.head_to_head_ledger(None), b.head_to_head_ledger(None));
    }

    #[test]
    fn match_mode_tags_are_unique_and_non_empty() {
        let modes = [
            MatchMode::Commander4p,
            MatchMode::Story,
            MatchMode::Roguelike,
            MatchMode::PvPvEBetrayal,
            MatchMode::Draft,
            MatchMode::Sealed,
            MatchMode::Standard,
        ];
        let mut set = BTreeSet::new();
        for m in modes {
            assert!(!m.as_tag().is_empty());
            assert!(set.insert(m.as_tag()));
        }
    }
}
