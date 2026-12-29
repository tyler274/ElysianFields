//! Tournament Best-of-3 sideboard guides, 10-card Commander Rule-0 wishboard &
//! Companion legality swaps, match-clock overtime turns, and anti-slowplay warnings.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, default features only
//! (zero Bevy dependency).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::companion::{CompanionKind, check_companion};
use crate::digest::fnv1a_64;
use crate::types::{CardMeta, CardSupertype, DeckPool, SeatId};

/// Standard Rule-0 Commander wishboard capacity cap.
pub const COMMANDER_WISHBOARD_MAX_CARDS: u32 = 10;

/// Default per-player Bo3 chess clock (25 minutes in milliseconds).
pub const DEFAULT_PLAYER_CHESS_CLOCK_MS: u64 = 25 * 60 * 1_000;

/// Default Bo3 tournament round clock (50 minutes in milliseconds).
pub const DEFAULT_ROUND_CLOCK_MS: u64 = 50 * 60 * 1_000;

/// Standard extra turns played after round clock expires (MTR 2.5).
pub const EXTRA_OVERTIME_TURNS: u8 = 5;

/// Default idle priority threshold before issuing a slow-play warning (30 seconds).
pub const DEFAULT_SLOW_PLAY_THRESHOLD_MS: u64 = 30 * 1_000;

/// Errors emitted while applying sideboard guides, wishboard swaps, or clock actions.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TournamentClockError {
    /// Sideboard guide has unequal total cards in vs out.
    #[error("unbalanced sideboard guide '{matchup_id}': in={cards_in} != out={cards_out}")]
    UnbalancedGuide {
        /// Guide matchup identifier.
        matchup_id: String,
        /// Total copies slated to come in.
        cards_in: u32,
        /// Total copies slated to come out.
        cards_out: u32,
    },
    /// Card copy requested by a guide or wishboard swap is missing or insufficient.
    #[error("insufficient copies of '{card}' in {zone}: need {need}, have {have}")]
    InsufficientCopies {
        /// Card name.
        card: String,
        /// Zone label (`mainboard`, `sideboard`, or `wishboard`).
        zone: &'static str,
        /// Copies requested.
        need: u32,
        /// Copies available.
        have: u32,
    },
    /// Commander Rule-0 wishboard is disabled.
    #[error("commander wishboard is disabled under current Rule-0 settings")]
    WishboardDisabled,
    /// Wishboard exceeds [`COMMANDER_WISHBOARD_MAX_CARDS`].
    #[error("wishboard size {actual} exceeds Rule-0 limit {max}")]
    WishboardTooLarge {
        /// Actual wishboard count.
        actual: u32,
        /// Maximum allowed count.
        max: u32,
    },
    /// Non-basic singleton rule violated in Commander wishboard.
    #[error("non-basic card '{card}' exceeds singleton limit in wishboard (qty={qty})")]
    WishboardNotSingleton {
        /// Offending card name.
        card: String,
        /// Quantity encountered.
        qty: u32,
    },
    /// Card color identity falls outside the commander's WUBRG color-identity mask.
    #[error("card '{card}' color identity {card_ci:#07b} exceeds commander {commander_ci:#07b}")]
    ColorIdentityViolation {
        /// Offending card name.
        card: String,
        /// Card color identity bitmask.
        card_ci: u8,
        /// Commander color identity bitmask.
        commander_ci: u8,
    },
    /// Resulting deck violated its declared Companion restriction.
    #[error("companion {companion:?} restriction violated after wishboard swap: {reason}")]
    CompanionInvalid {
        /// Declared companion.
        companion: CompanionKind,
        /// Diagnostic summary.
        reason: String,
    },
    /// Clock has already reached a terminal match resolution.
    #[error("match clock is already resolved: {resolution:?}")]
    ClockAlreadyResolved {
        /// Terminal resolution.
        resolution: ClockResolution,
    },
}

// ---------------------------------------------------------------------------
// 1. Matchup Sideboard In/Out Guides
// ---------------------------------------------------------------------------

/// Single card-quantity entry inside a [`SideboardGuide`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideboardSwapEntry {
    /// Exact canonical card name.
    pub card: String,
    /// Quantity to swap (`> 0`).
    pub qty: u32,
}

impl SideboardSwapEntry {
    /// Creates a new sideboard swap entry.
    #[must_use]
    pub fn new(card: impl Into<String>, qty: u32) -> Self {
        Self {
            card: card.into(),
            qty,
        }
    }
}

/// Curated matchup-specific sideboard in/out plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideboardGuide {
    /// Matchup identifier (e.g. `"mono_red_aggro"`).
    pub matchup_id: String,
    /// `true` for the on-the-play plan, `false` for on-the-draw.
    pub on_play: bool,
    /// Cards moving from sideboard into mainboard.
    pub cards_in: Vec<SideboardSwapEntry>,
    /// Cards moving from mainboard into sideboard.
    pub cards_out: Vec<SideboardSwapEntry>,
    /// Optional pilot notes.
    pub notes: String,
}

impl SideboardGuide {
    /// Returns total copies slated to come in.
    #[must_use]
    pub fn total_in(&self) -> u32 {
        self.cards_in
            .iter()
            .fold(0u32, |acc, e| acc.saturating_add(e.qty))
    }

    /// Returns total copies slated to come out.
    #[must_use]
    pub fn total_out(&self) -> u32 {
        self.cards_out
            .iter()
            .fold(0u32, |acc, e| acc.saturating_add(e.qty))
    }

    /// Computes a deterministic FNV-1a digest over this guide's canonical contents.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(self.matchup_id.as_bytes());
        bytes.push(u8::from(self.on_play));
        for e in &self.cards_in {
            bytes.extend_from_slice(e.card.as_bytes());
            bytes.extend_from_slice(&e.qty.to_le_bytes());
        }
        bytes.push(0xFF);
        for e in &self.cards_out {
            bytes.extend_from_slice(e.card.as_bytes());
            bytes.extend_from_slice(&e.qty.to_le_bytes());
        }
        fnv1a_64(&bytes)
    }
}

/// Atomically validates and applies a [`SideboardGuide`] to a [`DeckPool`],
/// guaranteeing strict mainboard, sideboard, and total card-count conservation.
pub fn validate_and_apply_guide(
    pool: &DeckPool,
    guide: &SideboardGuide,
) -> Result<DeckPool, TournamentClockError> {
    let total_in = guide.total_in();
    let total_out = guide.total_out();
    if total_in != total_out {
        return Err(TournamentClockError::UnbalancedGuide {
            matchup_id: guide.matchup_id.clone(),
            cards_in: total_in,
            cards_out: total_out,
        });
    }

    let mut next = pool.clone();

    // Remove out-cards from mainboard into sideboard.
    for entry in &guide.cards_out {
        if entry.qty == 0 {
            continue;
        }
        let have = next.mainboard.get(&entry.card).copied().unwrap_or(0);
        if have < entry.qty {
            return Err(TournamentClockError::InsufficientCopies {
                card: entry.card.clone(),
                zone: "mainboard",
                need: entry.qty,
                have,
            });
        }
        decrement_entry(&mut next.mainboard, &entry.card, entry.qty);
        let dst = next.sideboard.entry(entry.card.clone()).or_insert(0);
        *dst = dst.saturating_add(entry.qty);
    }

    // Remove in-cards from original sideboard pool into mainboard.
    // Track remaining original copies so duplicate `cards_in` entries cannot
    // validate against the same sideboard copies twice and fabricate extras.
    let mut remaining_orig_side = pool.sideboard.clone();
    for entry in &guide.cards_in {
        if entry.qty == 0 {
            continue;
        }
        let orig_have = remaining_orig_side.get(&entry.card).copied().unwrap_or(0);
        if orig_have < entry.qty {
            return Err(TournamentClockError::InsufficientCopies {
                card: entry.card.clone(),
                zone: "sideboard",
                need: entry.qty,
                have: orig_have,
            });
        }
        decrement_entry(&mut remaining_orig_side, &entry.card, entry.qty);
        decrement_entry(&mut next.sideboard, &entry.card, entry.qty);
        let dst = next.mainboard.entry(entry.card.clone()).or_insert(0);
        *dst = dst.saturating_add(entry.qty);
    }

    debug_assert_eq!(pool_sum(&pool.mainboard), pool_sum(&next.mainboard));
    debug_assert_eq!(pool_sum(&pool.sideboard), pool_sum(&next.sideboard));
    Ok(next)
}

fn decrement_entry(map: &mut BTreeMap<String, u32>, key: &str, qty: u32) {
    if let Some(val) = map.get_mut(key) {
        *val = val.saturating_sub(qty);
        if *val == 0 {
            let _ = map.remove(key);
        }
    }
}

fn pool_sum(map: &BTreeMap<String, u32>) -> u32 {
    map.values().fold(0u32, |acc, &v| acc.saturating_add(v))
}

// ---------------------------------------------------------------------------
// 2. 10-Card Commander Rule-0 Wishboard & Companion Swaps
// ---------------------------------------------------------------------------

/// Policy toggle controlling whether a Commander Rule-0 wishboard is permitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WishboardMode {
    /// Standard Commander default: outside-the-game wishboards are disabled.
    #[default]
    Disabled,
    /// Rule-0 opt-in: up to 10 singleton cards matching commander color identity.
    Rule0TenCardWishboard,
}

/// 10-card Commander Rule-0 wishboard with color-identity and Companion checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderWishboard {
    /// Active Rule-0 policy.
    pub mode: WishboardMode,
    /// 5-bit WUBRG color-identity mask of the commander(s).
    pub commander_color_identity_mask: u8,
    /// Cards currently residing in the wishboard.
    pub cards: BTreeMap<String, u32>,
    /// Optional declared Companion card whose restriction must stay valid.
    pub companion: Option<CompanionKind>,
}

/// Summary returned after executing a valid [`execute_wish_swap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WishboardSwapSummary {
    /// Card removed from the 99-card mainboard.
    pub out_card: String,
    /// Card pulled from the wishboard into the mainboard.
    pub in_card: String,
    /// Conserved total card count across mainboard + wishboard.
    pub total_cards_conserved: u32,
}

impl CommanderWishboard {
    /// Returns total card count inside this wishboard.
    #[must_use]
    pub fn total_cards(&self) -> u32 {
        pool_sum(&self.cards)
    }

    /// Validates wishboard size cap, singleton non-basic rule, and color identity.
    pub fn validate(
        &self,
        catalog: &BTreeMap<String, CardMeta>,
        card_ci_masks: &BTreeMap<String, u8>,
    ) -> Result<(), TournamentClockError> {
        let total = self.total_cards();
        if total > COMMANDER_WISHBOARD_MAX_CARDS {
            return Err(TournamentClockError::WishboardTooLarge {
                actual: total,
                max: COMMANDER_WISHBOARD_MAX_CARDS,
            });
        }
        for (card, &qty) in &self.cards {
            let is_basic = catalog
                .get(card)
                .is_some_and(|m| m.supertypes.contains(&CardSupertype::Basic));
            if !is_basic && qty > 1 {
                return Err(TournamentClockError::WishboardNotSingleton {
                    card: card.clone(),
                    qty,
                });
            }
            if let Some(&ci) = card_ci_masks.get(card)
                && (ci & !self.commander_color_identity_mask) != 0
            {
                return Err(TournamentClockError::ColorIdentityViolation {
                    card: card.clone(),
                    card_ci: ci,
                    commander_ci: self.commander_color_identity_mask,
                });
            }
        }
        Ok(())
    }
}

/// Atomically swaps `out_card` from `main_99` with `in_card` from `wishboard`,
/// enforcing Rule-0 opt-in, color identity, size cap, card-count conservation,
/// and optional Companion restriction checks.
pub fn execute_wish_swap(
    main_99: &mut BTreeMap<String, u32>,
    wishboard: &mut CommanderWishboard,
    out_card: &str,
    in_card: &str,
    catalog: &BTreeMap<String, CardMeta>,
    in_card_ci_mask: u8,
    min_deck_size: u32,
) -> Result<WishboardSwapSummary, TournamentClockError> {
    if wishboard.mode != WishboardMode::Rule0TenCardWishboard {
        return Err(TournamentClockError::WishboardDisabled);
    }
    if (in_card_ci_mask & !wishboard.commander_color_identity_mask) != 0 {
        return Err(TournamentClockError::ColorIdentityViolation {
            card: in_card.to_owned(),
            card_ci: in_card_ci_mask,
            commander_ci: wishboard.commander_color_identity_mask,
        });
    }
    let main_have = main_99.get(out_card).copied().unwrap_or(0);
    if main_have < 1 {
        return Err(TournamentClockError::InsufficientCopies {
            card: out_card.to_owned(),
            zone: "mainboard",
            need: 1,
            have: main_have,
        });
    }
    let wish_have = wishboard.cards.get(in_card).copied().unwrap_or(0);
    if wish_have < 1 {
        return Err(TournamentClockError::InsufficientCopies {
            card: in_card.to_owned(),
            zone: "wishboard",
            need: 1,
            have: wish_have,
        });
    }

    let mut next_main = main_99.clone();
    let mut next_wish = wishboard.cards.clone();
    decrement_entry(&mut next_main, out_card, 1);
    let wish_dst = next_wish.entry(out_card.to_owned()).or_insert(0);
    *wish_dst = wish_dst.saturating_add(1);
    decrement_entry(&mut next_wish, in_card, 1);
    let main_dst = next_main.entry(in_card.to_owned()).or_insert(0);
    *main_dst = main_dst.saturating_add(1);

    let out_is_basic = catalog
        .get(out_card)
        .is_some_and(|m| m.supertypes.contains(&CardSupertype::Basic));
    let out_wish_qty = next_wish.get(out_card).copied().unwrap_or(0);
    if !out_is_basic && out_wish_qty > 1 {
        return Err(TournamentClockError::WishboardNotSingleton {
            card: out_card.to_owned(),
            qty: out_wish_qty,
        });
    }

    if pool_sum(&next_wish) > COMMANDER_WISHBOARD_MAX_CARDS {
        return Err(TournamentClockError::WishboardTooLarge {
            actual: pool_sum(&next_wish),
            max: COMMANDER_WISHBOARD_MAX_CARDS,
        });
    }

    if let Some(companion) = wishboard.companion {
        let candidate_pool = DeckPool {
            mainboard: next_main.clone(),
            sideboard: next_wish.clone(),
            companion: Some(companion.card_name().to_owned()),
        };
        let check = check_companion(companion, &candidate_pool, catalog, min_deck_size);
        if !check.is_legal {
            let reason = check
                .violations
                .first()
                .map_or_else(|| "invalid".to_owned(), |v| format!("{v:?}"));
            return Err(TournamentClockError::CompanionInvalid { companion, reason });
        }
    }

    let before_total = pool_sum(main_99).saturating_add(wishboard.total_cards());
    *main_99 = next_main;
    wishboard.cards = next_wish;
    let after_total = pool_sum(main_99).saturating_add(wishboard.total_cards());
    debug_assert_eq!(before_total, after_total);

    Ok(WishboardSwapSummary {
        out_card: out_card.to_owned(),
        in_card: in_card.to_owned(),
        total_cards_conserved: after_total,
    })
}

// ---------------------------------------------------------------------------
// 3. Bo3 Match Clock, Overtime Turns & Anti-Slowplay Warnings
// ---------------------------------------------------------------------------

/// Terminal resolution emitted by [`Bo3MatchClock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockResolution {
    /// Match ended cleanly on standard Bo3 game wins.
    WinnerByScore { winner: SeatId, score: (u8, u8, u8) },
    /// Opponent ran out of individual chess clock time.
    WinnerByClockExpiry {
        winner: SeatId,
        expired_seat: SeatId,
    },
    /// Opponent conceded the match.
    WinnerByConcession {
        winner: SeatId,
        conceded_seat: SeatId,
    },
    /// Extra turns ended with a game-score lead.
    WinnerByGameScoreInOvertime { winner: SeatId, score: (u8, u8, u8) },
    /// Extra turns ended tied.
    DrawByOvertimeTurns { score: (u8, u8, u8) },
}

/// Deterministic Best-of-3 match clock with per-player chess clocks and
/// 5-turn MTR overtime resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bo3MatchClock {
    /// Remaining chess clock milliseconds for `[SeatA, SeatB]` (monotonic, >= 0).
    pub remaining_ms: [u64; 2],
    /// Remaining tournament round clock milliseconds (monotonic, >= 0).
    pub round_remaining_ms: u64,
    /// Seat whose clock is currently draining.
    pub active_seat: SeatId,
    /// `None` in regulation; `Some(5..=0)` during MTR extra turns.
    pub overtime_turns_remaining: Option<u8>,
    /// Match game wins `[SeatA, SeatB]`.
    pub game_wins: [u8; 2],
    /// Drawn games recorded in this match.
    pub game_draws: u8,
    /// Terminal match resolution once decided.
    pub resolved: Option<ClockResolution>,
}

impl Default for Bo3MatchClock {
    fn default() -> Self {
        Self::new(DEFAULT_PLAYER_CHESS_CLOCK_MS, DEFAULT_ROUND_CLOCK_MS)
    }
}

impl Bo3MatchClock {
    /// Creates a new Bo3 match clock starting with `SeatA` active.
    #[must_use]
    pub const fn new(player_clock_ms: u64, round_clock_ms: u64) -> Self {
        Self {
            remaining_ms: [player_clock_ms, player_clock_ms],
            round_remaining_ms: round_clock_ms,
            active_seat: SeatId::SeatA,
            overtime_turns_remaining: None,
            game_wins: [0, 0],
            game_draws: 0,
            resolved: None,
        }
    }

    /// Switches priority/clock ownership to `seat`.
    pub fn set_active_seat(&mut self, seat: SeatId) {
        self.active_seat = seat;
    }

    /// Advances the active player's chess clock and the round clock by `elapsed_ms`.
    ///
    /// Strictly monotonic non-increasing and saturating at `0`.
    pub fn tick(&mut self, elapsed_ms: u64) -> Option<ClockResolution> {
        if let Some(res) = self.resolved {
            return Some(res);
        }

        let idx = seat_index(self.active_seat);
        self.remaining_ms[idx] = self.remaining_ms[idx].saturating_sub(elapsed_ms);
        self.round_remaining_ms = self.round_remaining_ms.saturating_sub(elapsed_ms);

        if self.remaining_ms[idx] == 0 {
            let res = ClockResolution::WinnerByClockExpiry {
                winner: self.active_seat.opponent(),
                expired_seat: self.active_seat,
            };
            self.resolved = Some(res);
            return Some(res);
        }

        if self.round_remaining_ms == 0 && self.overtime_turns_remaining.is_none() {
            self.overtime_turns_remaining = Some(EXTRA_OVERTIME_TURNS);
        }
        None
    }

    /// Records the end of a game (win or draw). Resolves match at 2 game wins.
    pub fn record_game_result(
        &mut self,
        winner: Option<SeatId>,
    ) -> Result<Option<ClockResolution>, TournamentClockError> {
        if let Some(resolution) = self.resolved {
            return Err(TournamentClockError::ClockAlreadyResolved { resolution });
        }
        match winner {
            Some(seat) => {
                let idx = seat_index(seat);
                self.game_wins[idx] = self.game_wins[idx].saturating_add(1);
                if self.game_wins[idx] >= 2 {
                    let res = ClockResolution::WinnerByScore {
                        winner: seat,
                        score: self.score_tuple(),
                    };
                    self.resolved = Some(res);
                    return Ok(Some(res));
                }
            }
            None => {
                self.game_draws = self.game_draws.saturating_add(1);
            }
        }
        Ok(None)
    }

    /// Records completion of one extra turn after round expiry.
    ///
    /// Resolves to the leading seat or [`ClockResolution::DrawByOvertimeTurns`]
    /// when `overtime_turns_remaining` reaches `0`.
    pub fn complete_overtime_turn(&mut self) -> Option<ClockResolution> {
        if let Some(res) = self.resolved {
            return Some(res);
        }
        let turns = self.overtime_turns_remaining?;
        let next = turns.saturating_sub(1);
        self.overtime_turns_remaining = Some(next);
        if next == 0 {
            let res = if self.game_wins[0] > self.game_wins[1] {
                ClockResolution::WinnerByGameScoreInOvertime {
                    winner: SeatId::SeatA,
                    score: self.score_tuple(),
                }
            } else if self.game_wins[1] > self.game_wins[0] {
                ClockResolution::WinnerByGameScoreInOvertime {
                    winner: SeatId::SeatB,
                    score: self.score_tuple(),
                }
            } else {
                ClockResolution::DrawByOvertimeTurns {
                    score: self.score_tuple(),
                }
            };
            self.resolved = Some(res);
            return Some(res);
        }
        None
    }

    /// Resolves the match immediately via concession.
    pub fn record_concession(&mut self, seat: SeatId) -> ClockResolution {
        if let Some(res) = self.resolved {
            return res;
        }
        let res = ClockResolution::WinnerByConcession {
            winner: seat.opponent(),
            conceded_seat: seat,
        };
        self.resolved = Some(res);
        res
    }

    /// Returns `(seat_a_wins, seat_b_wins, draws)`.
    #[must_use]
    pub const fn score_tuple(&self) -> (u8, u8, u8) {
        (self.game_wins[0], self.game_wins[1], self.game_draws)
    }
}

/// Escalation level produced by [`AntiSlowPlayTracker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlowPlayEscalation {
    /// Player is within the allowed decision window.
    Normal,
    /// First slow-play warning issued.
    Warning,
    /// Second warning issued (final warning before game loss penalty).
    FinalWarning,
    /// Repeated slow play triggers an automatic game-loss penalty.
    GameLossPenalty,
}

/// Tracks per-seat idle priority timers and escalating slow-play infractions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiSlowPlayTracker {
    /// Allowed idle duration per priority hold before emitting a warning.
    pub threshold_ms: u64,
    /// Current idle duration for `[SeatA, SeatB]`.
    pub idle_ms: [u64; 2],
    /// Cumulative slow-play infractions recorded for `[SeatA, SeatB]`.
    pub warnings: [u32; 2],
}

impl Default for AntiSlowPlayTracker {
    fn default() -> Self {
        Self::new(DEFAULT_SLOW_PLAY_THRESHOLD_MS)
    }
}

impl AntiSlowPlayTracker {
    /// Creates a new anti-slowplay tracker with the given threshold in milliseconds.
    #[must_use]
    pub const fn new(threshold_ms: u64) -> Self {
        Self {
            threshold_ms: if threshold_ms == 0 {
                DEFAULT_SLOW_PLAY_THRESHOLD_MS
            } else {
                threshold_ms
            },
            idle_ms: [0, 0],
            warnings: [0, 0],
        }
    }

    /// Advances idle timer for `seat` and returns any triggered escalation.
    pub fn record_idle(&mut self, seat: SeatId, elapsed_ms: u64) -> SlowPlayEscalation {
        let idx = seat_index(seat);
        self.idle_ms[idx] = self.idle_ms[idx].saturating_add(elapsed_ms);
        if self.idle_ms[idx] < self.threshold_ms {
            return SlowPlayEscalation::Normal;
        }
        self.idle_ms[idx] = 0;
        self.warnings[idx] = self.warnings[idx].saturating_add(1);
        match self.warnings[idx] {
            1 => SlowPlayEscalation::Warning,
            2 => SlowPlayEscalation::FinalWarning,
            _ => SlowPlayEscalation::GameLossPenalty,
        }
    }

    /// Resets the current idle timer when `seat` takes a meaningful game action.
    pub fn record_action(&mut self, seat: SeatId) {
        self.idle_ms[seat_index(seat)] = 0;
    }

    /// Returns total slow-play warnings accumulated by `seat`.
    #[must_use]
    pub const fn warning_count(&self, seat: SeatId) -> u32 {
        self.warnings[seat_index(seat)]
    }
}

const fn seat_index(seat: SeatId) -> usize {
    match seat {
        SeatId::SeatA => 0,
        SeatId::SeatB => 1,
    }
}

// ---------------------------------------------------------------------------
// Bounded zero-escape formal verification proofs (Kani)
// ---------------------------------------------------------------------------

/// Pure integer model of a balanced sideboard swap transaction.
///
/// Returns `(main_after, side_after)`. Invalid swaps fail closed with no change.
#[must_use]
pub const fn model_sideboard_swap(
    main_cnt: u16,
    side_cnt: u16,
    swap_in: u16,
    swap_out: u16,
) -> (u16, u16) {
    if swap_in != swap_out || swap_in > side_cnt || swap_out > main_cnt {
        return (main_cnt, side_cnt);
    }
    let main_after = main_cnt - swap_out + swap_in;
    let side_after = side_cnt - swap_in + swap_out;
    (main_after, side_after)
}

/// Pure saturating match-clock tick model guaranteed monotonic and non-negative.
#[must_use]
pub const fn model_clock_tick(remaining_ms: u64, elapsed_ms: u64) -> u64 {
    remaining_ms.saturating_sub(elapsed_ms)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_sideboard_swap_conserves_total_deck_size() {
        let main_cnt: u16 = kani::any();
        let side_cnt: u16 = kani::any();
        let swap_in: u16 = kani::any();
        let swap_out: u16 = kani::any();

        let (m_after, s_after) = model_sideboard_swap(main_cnt, side_cnt, swap_in, swap_out);
        let before_total = (main_cnt as u32) + (side_cnt as u32);
        let after_total = (m_after as u32) + (s_after as u32);

        assert!(after_total == before_total);
        assert!(m_after == main_cnt);
        assert!(s_after == side_cnt);
    }

    #[kani::proof]
    fn verify_match_clock_monotonic_and_non_negative() {
        let remaining: u64 = kani::any();
        let elapsed: u64 = kani::any();

        let after = model_clock_tick(remaining, elapsed);
        assert!(after <= remaining);
        if elapsed >= remaining {
            assert!(after == 0);
        }
    }
}
