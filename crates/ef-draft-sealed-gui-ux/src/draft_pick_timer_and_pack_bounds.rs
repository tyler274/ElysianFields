//! Pure-integer pick countdown monotonic clamping, exact pack-card conservation
//! (`picked + remaining == pack_size`), and deterministic autopick fallback
//! index bounds for the Booster Draft GUI controller.

use ef_draft_sealed_engine::PassDirection;

use crate::draft_ui::pass_target_seat;

/// Minimum allowed draft pick countdown window in milliseconds.
pub const MIN_PICK_WINDOW_MS: u32 = 1_000;

/// Maximum allowed draft pick countdown window in milliseconds.
pub const MAX_PICK_WINDOW_MS: u32 = 300_000;

/// Default Arena-style booster draft pick window in milliseconds.
pub const DEFAULT_PICK_WINDOW_MS: u32 = 45_000;

/// Standard card count per booster draft pack.
pub const STANDARD_DRAFT_PACK_SIZE: u16 = 15;

/// Maximum supported booster draft pack size.
pub const MAX_DRAFT_PACK_SIZE: u16 = 30;

/// Number of unconditional Kani proof harnesses in this module.
pub const DRAFT_PICK_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded draft pack or autopick operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftBoundsError {
    /// Pack accounting violated `picked + remaining == pack_size`.
    InvalidPackBalance,
    /// Cannot pick from a pack with zero remaining cards.
    PackEmpty,
    /// Cannot resolve an autopick index when zero cards remain.
    NoCardsAvailable,
}

/// Exact card-conservation ledger for one booster pack during drafting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftPackBalance {
    /// Total clamped pack size (`1..=MAX_DRAFT_PACK_SIZE`).
    pub pack_size: u16,
    /// Cards already picked from this pack.
    pub picked: u16,
    /// Cards currently remaining in this pack.
    pub remaining: u16,
}

impl DraftPackBalance {
    /// Returns `true` when `pack_size` is in bounds and
    /// `picked + remaining == pack_size`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        self.pack_size >= 1
            && self.pack_size <= MAX_DRAFT_PACK_SIZE
            && (self.picked as u32) + (self.remaining as u32) == (self.pack_size as u32)
    }
}

/// Clamps a draft pick window into `[MIN_PICK_WINDOW_MS, MAX_PICK_WINDOW_MS]`.
#[must_use]
pub const fn clamp_pick_window_ms_pure(requested_ms: u32) -> u32 {
    if requested_ms < MIN_PICK_WINDOW_MS {
        MIN_PICK_WINDOW_MS
    } else if requested_ms > MAX_PICK_WINDOW_MS {
        MAX_PICK_WINDOW_MS
    } else {
        requested_ms
    }
}

/// Clamps remaining pick time into `[0, clamp_pick_window_ms_pure(pick_window_ms)]`.
#[must_use]
pub const fn clamp_remaining_ms_pure(pick_window_ms: u32, remaining_ms: u32) -> u32 {
    let eff_window = clamp_pick_window_ms_pure(pick_window_ms);
    if remaining_ms > eff_window {
        eff_window
    } else {
        remaining_ms
    }
}

/// Advances the pick countdown monotonically by `elapsed_ms`.
/// Returns `(next_remaining_ms, timed_out)` satisfying
/// `0 <= next_remaining_ms <= eff_remaining_ms <= eff_pick_window_ms`.
#[must_use]
pub const fn tick_pick_countdown_pure(
    pick_window_ms: u32,
    remaining_ms: u32,
    elapsed_ms: u32,
) -> (u32, bool) {
    let eff_remaining = clamp_remaining_ms_pure(pick_window_ms, remaining_ms);
    let next_remaining = eff_remaining.saturating_sub(elapsed_ms);
    (next_remaining, next_remaining == 0)
}

/// Clamps a booster pack size into `[1, MAX_DRAFT_PACK_SIZE]`.
#[must_use]
pub const fn clamp_pack_size_pure(raw_pack_size: u16) -> u16 {
    if raw_pack_size < 1 {
        1
    } else if raw_pack_size > MAX_DRAFT_PACK_SIZE {
        MAX_DRAFT_PACK_SIZE
    } else {
        raw_pack_size
    }
}

/// Initializes a conserved pack ledger with zero picked cards.
#[must_use]
pub const fn new_pack_balance_pure(raw_pack_size: u16) -> DraftPackBalance {
    let eff_size = clamp_pack_size_pure(raw_pack_size);
    DraftPackBalance {
        pack_size: eff_size,
        picked: 0,
        remaining: eff_size,
    }
}

/// Records exactly one pick from a conserved, non-empty pack.
///
/// # Errors
///
/// Returns [`DraftBoundsError::InvalidPackBalance`] if `balance` is out of
/// bounds or unconserved, and [`DraftBoundsError::PackEmpty`] if zero cards
/// remain.
pub const fn record_pick_pure(
    balance: DraftPackBalance,
) -> Result<DraftPackBalance, DraftBoundsError> {
    if !balance.is_conserved() {
        return Err(DraftBoundsError::InvalidPackBalance);
    }
    if balance.remaining == 0 {
        return Err(DraftBoundsError::PackEmpty);
    }
    Ok(DraftPackBalance {
        pack_size: balance.pack_size,
        picked: balance.picked + 1,
        remaining: balance.remaining - 1,
    })
}

/// Resolves a deterministic, in-bounds autopick index in
/// `0..remaining_cards`.
///
/// Prefers `reserved_index` when present and in range; otherwise wraps
/// `fallback_index` deterministically into `0..remaining_cards`.
///
/// # Errors
///
/// Returns [`DraftBoundsError::NoCardsAvailable`] when `remaining_cards == 0`.
pub const fn resolve_autopick_index_pure(
    remaining_cards: usize,
    reserved_index: Option<usize>,
    fallback_index: usize,
) -> Result<usize, DraftBoundsError> {
    if remaining_cards == 0 {
        return Err(DraftBoundsError::NoCardsAvailable);
    }
    if let Some(reserved) = reserved_index
        && reserved < remaining_cards
    {
        return Ok(reserved);
    }
    Ok(fallback_index % remaining_cards)
}

/// Computes the next pass target seat, reusing [`pass_target_seat`] while
/// guaranteeing a bounded index for any `seat_count`.
#[must_use]
pub const fn next_pass_seat_bounded_pure(
    seat: usize,
    seat_count: usize,
    direction: PassDirection,
) -> usize {
    if seat_count == 0 {
        return 0;
    }
    pass_target_seat(seat % seat_count, seat_count, direction)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_pick_countdown_monotonic_and_bounded() {
        let pick_window_ms: u32 = kani::any();
        let remaining_ms: u32 = kani::any();
        let elapsed_ms: u32 = kani::any();

        let eff_window = clamp_pick_window_ms_pure(pick_window_ms);
        assert!(eff_window >= MIN_PICK_WINDOW_MS);
        assert!(eff_window <= MAX_PICK_WINDOW_MS);

        let eff_remaining = clamp_remaining_ms_pure(pick_window_ms, remaining_ms);
        assert!(eff_remaining <= eff_window);

        let (next_remaining, timed_out) =
            tick_pick_countdown_pure(pick_window_ms, remaining_ms, elapsed_ms);
        assert!(next_remaining <= eff_remaining);
        assert!(next_remaining <= eff_window);
        assert_eq!(timed_out, next_remaining == 0);
        if elapsed_ms <= eff_remaining {
            assert_eq!(next_remaining + elapsed_ms, eff_remaining);
        } else {
            assert_eq!(next_remaining, 0);
        }
    }

    #[kani::proof]
    fn kani_pack_conservation_and_autopick_bounds() {
        let pack_size: u16 = kani::any();
        let picked: u16 = kani::any();
        let remaining: u16 = kani::any();
        let balance = DraftPackBalance {
            pack_size,
            picked,
            remaining,
        };

        match record_pick_pure(balance) {
            Ok(next) => {
                assert!(balance.is_conserved());
                assert!(balance.remaining > 0);
                assert!(next.is_conserved());
                assert_eq!(next.pack_size, balance.pack_size);
                assert_eq!(next.picked, balance.picked + 1);
                assert_eq!(next.remaining + 1, balance.remaining);
            }
            Err(DraftBoundsError::InvalidPackBalance) => {
                assert!(!balance.is_conserved());
            }
            Err(DraftBoundsError::PackEmpty) => {
                assert!(balance.is_conserved());
                assert_eq!(balance.remaining, 0);
            }
            Err(DraftBoundsError::NoCardsAvailable) => unreachable!(),
        }

        let remaining_cards: usize = kani::any();
        let has_reserved: bool = kani::any();
        let reserved_val: usize = kani::any();
        let fallback_index: usize = kani::any();
        let reserved = if has_reserved {
            Some(reserved_val)
        } else {
            None
        };

        match resolve_autopick_index_pure(remaining_cards, reserved, fallback_index) {
            Ok(idx) => {
                assert!(remaining_cards > 0);
                assert!(idx < remaining_cards);
                if has_reserved && reserved_val < remaining_cards {
                    assert_eq!(idx, reserved_val);
                } else {
                    assert_eq!(idx, fallback_index % remaining_cards);
                }
            }
            Err(DraftBoundsError::NoCardsAvailable) => {
                assert_eq!(remaining_cards, 0);
            }
            Err(DraftBoundsError::InvalidPackBalance | DraftBoundsError::PackEmpty) => {
                unreachable!()
            }
        }
    }
}
