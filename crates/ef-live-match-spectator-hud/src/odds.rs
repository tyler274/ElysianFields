//! Hypergeometric pure-integer top-deck odds ticker for remaining library outs.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Basis-point denominator (`10_000 == 100.00%`).
pub const ODDS_SCALE_BPS: u16 = 10_000;

/// Broadcast category tracked in the top-deck odds ticker and decklist sidebar.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckCardCategory {
    /// Mana-producing land cards.
    Land,
    /// Single-target removal spells or permanents.
    Removal,
    /// Mass removal / board wipe effects.
    BoardWipe,
    /// Primary win-condition finishers or combo pieces.
    Wincon,
    /// Specifically tracked named out card.
    NamedOut(String),
    /// General utility / ramp / protection / other deck cards.
    Other,
}

impl DeckCardCategory {
    /// Concise broadcast label for display in the ticker or sidebar.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Land => "Lands",
            Self::Removal => "Removal",
            Self::BoardWipe => "Board Wipes",
            Self::Wincon => "Wincons",
            Self::NamedOut(name) => name.as_str(),
            Self::Other => "Other",
        }
    }
}

/// Single registered decklist line item for a seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecklistEntry {
    /// Exact card name.
    pub card_name: String,
    /// Category used for ticker and sidebar grouping.
    pub category: DeckCardCategory,
    /// Total copies registered in the starting decklist.
    pub registered_count: u32,
}

/// Per-card known zone counts used to compute remaining library counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatZoneState {
    /// Copies currently visible in public zones (battlefield, graveyard, face-up exile, stack, command).
    pub public_revealed: BTreeMap<String, u32>,
    /// Copies currently in this seat's private hand (only exposed to authorized casters/replay).
    pub private_hand: BTreeMap<String, u32>,
    /// Total private hand count (always visible even when hand contents are redacted).
    pub hand_count: u32,
}

impl SeatZoneState {
    /// Total revealed copies of `card_name`, optionally including private hand knowledge.
    #[must_use]
    pub fn revealed_count(&self, card_name: &str, include_private_hand: bool) -> u32 {
        let public = self.public_revealed.get(card_name).copied().unwrap_or(0);
        if include_private_hand {
            let hand = self.private_hand.get(card_name).copied().unwrap_or(0);
            public.saturating_add(hand)
        } else {
            public
        }
    }

    /// Total revealed card count across all cards in public zones.
    #[must_use]
    pub fn total_public_revealed(&self) -> u32 {
        self.public_revealed
            .values()
            .copied()
            .fold(0u32, u32::saturating_add)
    }
}

/// Single row inside the top-deck odds ticker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopDeckOdd {
    /// Category or named out being tracked.
    pub category: DeckCardCategory,
    /// Number of matching copies estimated remaining in the unseen pool.
    pub remaining_copies: u32,
    /// Total unseen library (or library + hidden hand when redacted) size.
    pub unseen_pool_size: u32,
    /// Number of upcoming draws evaluated.
    pub draw_count: u32,
    /// Exact rounded probability in basis points (`0..=10_000`) of drawing at least one match.
    pub probability_bps: u16,
}

/// Complete top-deck odds ticker payload for a single seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopDeckOddsTicker {
    /// Seat identifier this ticker belongs to.
    pub seat_id: u8,
    /// Unseen card pool denominator (`library` in caster mode, `library + hidden hand` in public mode).
    pub unseen_pool_size: u32,
    /// Number of draws evaluated for each row.
    pub draw_count: u32,
    /// `true` when private hand cards were subtracted from the unseen pool.
    pub includes_private_hand: bool,
    /// Category odds sorted deterministically.
    pub entries: Vec<TopDeckOdd>,
}

/// Computes the exact integer probability in basis points (`0..=10_000`) of drawing at least
/// `1` success in `draws` draws without replacement from a population of size `population`
/// containing `successes` target cards.
///
/// Uses the complement formula `1 - C(N - K, d) / C(N, d)` evaluated step-by-step in integer
/// arithmetic with `u128` to avoid overflow for standard deck sizes while remaining deterministic
/// across all platforms including `wasm32-unknown-unknown`.
#[must_use]
pub fn hypergeometric_at_least_one_bps(population: u32, successes: u32, draws: u32) -> u16 {
    if population == 0 || successes == 0 || draws == 0 {
        return 0;
    }
    let k = successes.min(population);
    let d = draws.min(population);
    let failures = population - k;
    if d > failures {
        // Pigeonhole principle: impossible to draw only failures.
        return ODDS_SCALE_BPS;
    }

    // Compute miss probability P(0 hits) = prod_{i=0}^{d-1} (failures - i) / (population - i)
    // scaled by 1_000_000_000 (10^9) for high integer precision before rounding to bps.
    const PRECISION: u128 = 1_000_000_000;
    let mut miss_scaled: u128 = PRECISION;
    for i in 0..d {
        let num = u128::from(failures - i);
        let den = u128::from(population - i);
        // Round to nearest at each step to minimize bias without overflow.
        miss_scaled = (miss_scaled * num + den / 2) / den;
        if miss_scaled == 0 {
            break;
        }
    }

    let hit_scaled = PRECISION.saturating_sub(miss_scaled);
    // Convert from 10^9 scale to 10^4 (bps) with round-half-up.
    let step = PRECISION / u128::from(ODDS_SCALE_BPS);
    let bps = (hit_scaled + step / 2) / step;
    bps.min(u128::from(ODDS_SCALE_BPS)) as u16
}

/// Computes a deterministic [`TopDeckOddsTicker`] for a seat given its registered decklist,
/// current zone revelations, requested draw horizon, and whether private hand data may be used.
#[must_use]
pub fn compute_top_deck_odds(
    seat_id: u8,
    decklist: &[DecklistEntry],
    zones: &SeatZoneState,
    draw_count: u32,
    named_outs: &[String],
    include_private_hand: bool,
) -> TopDeckOddsTicker {
    let mut remaining_by_cat: BTreeMap<DeckCardCategory, u32> = BTreeMap::new();
    let mut remaining_by_name: BTreeMap<String, u32> = BTreeMap::new();
    let mut total_remaining: u32 = 0;

    // Ensure the core tracked categories always appear in the ticker.
    for core in [
        DeckCardCategory::Land,
        DeckCardCategory::Removal,
        DeckCardCategory::BoardWipe,
        DeckCardCategory::Wincon,
    ] {
        remaining_by_cat.insert(core, 0);
    }

    for entry in decklist {
        let revealed = zones.revealed_count(&entry.card_name, include_private_hand);
        let rem = entry.registered_count.saturating_sub(revealed);
        total_remaining = total_remaining.saturating_add(rem);
        let name_total = remaining_by_name
            .entry(entry.card_name.clone())
            .or_insert(0);
        *name_total = name_total.saturating_add(rem);
        if !matches!(entry.category, DeckCardCategory::Other) {
            let cat_total = remaining_by_cat.entry(entry.category.clone()).or_insert(0);
            *cat_total = cat_total.saturating_add(rem);
        }
    }

    // Add explicit named-out rows in deterministic sorted order.
    let mut sorted_named: Vec<String> = named_outs.to_vec();
    sorted_named.sort();
    sorted_named.dedup();
    for out_name in sorted_named {
        let rem = remaining_by_name.get(&out_name).copied().unwrap_or(0);
        remaining_by_cat.insert(DeckCardCategory::NamedOut(out_name), rem);
    }

    let entries = remaining_by_cat
        .into_iter()
        .map(|(category, remaining_copies)| TopDeckOdd {
            category,
            remaining_copies,
            unseen_pool_size: total_remaining,
            draw_count,
            probability_bps: hypergeometric_at_least_one_bps(
                total_remaining,
                remaining_copies,
                draw_count,
            ),
        })
        .collect();

    TopDeckOddsTicker {
        seat_id,
        unseen_pool_size: total_remaining,
        draw_count,
        includes_private_hand: include_private_hand,
        entries,
    }
}
