use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::digest::Fnv1a64;
use crate::types::{CardRole, Color, VaultDeck};

/// Deterministic `SplitMix64` pseudorandom number generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Initializes a generator from a 64-bit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Emits the next pseudorandom 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Returns a uniformly distributed index in `0..upper` (0 if `upper <= 1`).
    pub fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        let u = upper as u64;
        // Rejection sampling to avoid modulo bias.
        let threshold = u.wrapping_neg() % u;
        loop {
            let r = self.next_u64();
            if r >= threshold {
                return (r % u) as usize;
            }
        }
    }
}

/// Deterministic in-place Fisher-Yates shuffle driven by [`SplitMix64`].
pub fn fisher_yates_shuffle<T>(items: &mut [T], rng: &mut SplitMix64) {
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = rng.gen_range(i + 1);
        items.swap(i, j);
    }
}

/// Policy controlling when a simulated London mulligan hand is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganPolicy {
    pub min_lands: u8,
    pub max_lands: u8,
    pub max_mulligans: u8,
    pub require_playable_color: bool,
}

impl Default for MulliganPolicy {
    fn default() -> Self {
        Self {
            min_lands: 2,
            max_lands: 5,
            max_mulligans: 3,
            require_playable_color: false,
        }
    }
}

/// Single simulated opening hand under London mulligan rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldfishHand {
    pub opening_drawn: Vec<String>,
    pub kept_hand: Vec<String>,
    pub bottomed: Vec<String>,
    pub mulligans_taken: u8,
    pub land_count: u8,
    pub colors_available: BTreeSet<Color>,
    pub color_screw: bool,
    /// Playability flags for turns 1 through 4 (`[T1, T2, T3, T4]`).
    pub playable_turns: [bool; 4],
}

impl GoldfishHand {
    /// Whether a non-land spell is castable by turn 1.
    #[must_use]
    pub const fn playable_t1(&self) -> bool {
        self.playable_turns[0]
    }

    /// Whether a non-land spell is castable by turn 2.
    #[must_use]
    pub const fn playable_t2(&self) -> bool {
        self.playable_turns[1]
    }

    /// Whether a non-land spell is castable by turn 3.
    #[must_use]
    pub const fn playable_t3(&self) -> bool {
        self.playable_turns[2]
    }

    /// Whether a non-land spell is castable by turn 4.
    #[must_use]
    pub const fn playable_t4(&self) -> bool {
        self.playable_turns[3]
    }
}

/// Aggregate simulation metrics across `iterations` seeded goldfish hands.
/// All percentage rates are expressed in integer basis points (`0..=10_000`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldfishStats {
    pub seed: u64,
    pub iterations: u32,
    pub avg_mulligans_x100: u32,
    pub keep_at_7_bps: u32,
    pub keep_at_6_bps: u32,
    pub keep_at_5_bps: u32,
    pub keep_at_4_or_less_bps: u32,
    pub avg_lands_x100: u32,
    pub land_screw_bps: u32,
    pub land_flood_bps: u32,
    pub color_screw_bps: u32,
    pub t1_play_bps: u32,
    pub t2_play_bps: u32,
    pub t3_play_bps: u32,
    pub t4_play_bps: u32,
    pub digest: u64,
}

#[derive(Debug, Clone)]
struct SimCard {
    name: String,
    mana_value: u8,
    is_land: bool,
    is_fast_mana: bool,
    colors: BTreeSet<Color>,
    produced_colors: BTreeSet<Color>,
}

fn expand_library(deck: &VaultDeck) -> Vec<SimCard> {
    let mut lib = Vec::new();
    for card in &deck.mainboard {
        let is_land = card.is_land();
        let is_fast_mana = card.roles.contains(&CardRole::FastMana)
            || (!is_land
                && card.mana_value <= 1
                && matches!(
                    card.normalized_name().as_str(),
                    "sol ring"
                        | "mana crypt"
                        | "mana vault"
                        | "chrome mox"
                        | "mox diamond"
                        | "lotus petal"
                ));
        for _ in 0..card.quantity {
            lib.push(SimCard {
                name: card.name.clone(),
                mana_value: card.mana_value,
                is_land,
                is_fast_mana,
                colors: card.colors.clone(),
                produced_colors: card.produced_colors.clone(),
            });
        }
    }
    lib
}

fn evaluate_bottom_indices(hand: &[SimCard], to_bottom: usize) -> Vec<usize> {
    if to_bottom == 0 || hand.is_empty() {
        return Vec::new();
    }
    let land_count = hand.iter().filter(|c| c.is_land).count();
    let mut excess_lands = land_count.saturating_sub(3);
    let mut candidates: Vec<(usize, u8, u8)> = hand
        .iter()
        .enumerate()
        .map(|(idx, card)| {
            if card.is_land {
                // Bottom lands only if above target keep threshold.
                let group = if excess_lands > 0 {
                    excess_lands -= 1;
                    0u8
                } else {
                    2u8
                };
                (idx, group, 0)
            } else {
                // Prefer bottoming high mana-value spells first.
                (idx, 1u8, u8::MAX.saturating_sub(card.mana_value))
            }
        })
        .collect();
    candidates.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.0.cmp(&b.0))
    });
    candidates
        .into_iter()
        .take(to_bottom.min(hand.len()))
        .map(|(idx, _, _)| idx)
        .collect()
}

fn available_colors(cards: &[&SimCard]) -> BTreeSet<Color> {
    let mut out = BTreeSet::new();
    for card in cards {
        if card.is_land || card.is_fast_mana {
            out.extend(card.produced_colors.iter().copied());
        }
    }
    out
}

fn is_spell_castable(spell: &SimCard, mana: u8, colors: &BTreeSet<Color>) -> bool {
    if spell.is_land || spell.mana_value > mana {
        return false;
    }
    spell.colors.iter().all(|c| colors.contains(c))
}

fn can_play_on_turn(kept: &[SimCard], rest: &[SimCard], turn: usize) -> bool {
    let extra_draws = turn.saturating_sub(1).min(rest.len());
    let mut seen: Vec<&SimCard> = kept.iter().collect();
    seen.extend(rest.iter().take(extra_draws));

    let lands_seen = seen.iter().filter(|c| c.is_land).count();
    let base_mana = lands_seen.min(turn) as u8;
    let fast_bonus = seen
        .iter()
        .filter(|c| c.is_fast_mana && c.mana_value <= base_mana)
        .count() as u8;
    let available_mana = base_mana.saturating_add(fast_bonus.min(3));
    let colors = available_colors(&seen);

    seen.iter()
        .any(|card| is_spell_castable(card, available_mana, &colors))
}

fn detect_color_screw(kept: &[SimCard]) -> bool {
    let colors_available = available_colors(&kept.iter().collect::<Vec<_>>());
    let nonlands: Vec<&SimCard> = kept
        .iter()
        .filter(|c| !c.is_land && !c.colors.is_empty())
        .collect();
    if nonlands.is_empty() {
        return false;
    }
    // Color screw when none of the colored spells in the kept hand can be color-paid.
    nonlands
        .iter()
        .all(|spell| !spell.colors.iter().all(|c| colors_available.contains(c)))
}

fn build_hand(
    library: &[SimCard],
    rng: &mut SplitMix64,
    mulligan_count: u8,
) -> (GoldfishHand, Vec<SimCard>) {
    let mut deck = library.to_vec();
    fisher_yates_shuffle(&mut deck, rng);

    let draw_n = 7usize.min(deck.len());
    let opening: Vec<SimCard> = deck.drain(..draw_n).collect();
    let to_bottom = usize::from(mulligan_count).min(opening.len());
    let bottom_set: BTreeSet<usize> = evaluate_bottom_indices(&opening, to_bottom)
        .into_iter()
        .collect();

    let mut kept = Vec::new();
    let mut bottomed = Vec::new();
    for (idx, card) in opening.iter().enumerate() {
        if bottom_set.contains(&idx) {
            bottomed.push(card.clone());
        } else {
            kept.push(card.clone());
        }
    }

    let land_count = kept.iter().filter(|c| c.is_land).count() as u8;
    let colors = available_colors(&kept.iter().collect::<Vec<_>>());
    let color_screw = detect_color_screw(&kept);
    let playable_turns = [
        can_play_on_turn(&kept, &deck, 1),
        can_play_on_turn(&kept, &deck, 2),
        can_play_on_turn(&kept, &deck, 3),
        can_play_on_turn(&kept, &deck, 4),
    ];

    let hand = GoldfishHand {
        opening_drawn: opening.into_iter().map(|c| c.name).collect(),
        kept_hand: kept.iter().map(|c| c.name.clone()).collect(),
        bottomed: bottomed.into_iter().map(|c| c.name).collect(),
        mulligans_taken: mulligan_count,
        land_count,
        colors_available: colors,
        color_screw,
        playable_turns,
    };
    (hand, deck)
}

/// Deals and evaluates a single deterministic London mulligan opening hand.
#[must_use]
pub fn goldfish_opening_hand(deck: &VaultDeck, seed: u64, mulligan_count: u8) -> GoldfishHand {
    let library = expand_library(deck);
    let mut rng = SplitMix64::new(seed);
    let (hand, _) = build_hand(&library, &mut rng, mulligan_count);
    hand
}

fn to_bps(hits: u32, total: u32) -> u32 {
    if total == 0 {
        return 0;
    }
    ((u64::from(hits) * 10_000) / u64::from(total)) as u32
}

/// Runs a seeded Monte Carlo London mulligan simulation over `iterations` hands.
/// All probability metrics are reported in integer basis points (`0..=10_000`).
#[must_use]
pub fn simulate_mulligans(
    deck: &VaultDeck,
    seed: u64,
    iterations: u32,
    policy: &MulliganPolicy,
) -> GoldfishStats {
    let library = expand_library(deck);
    let mut rng = SplitMix64::new(seed);

    let mut total_mulligans = 0u64;
    let mut total_lands = 0u64;
    let mut keep_at_7 = 0u32;
    let mut keep_at_6 = 0u32;
    let mut keep_at_5 = 0u32;
    let mut keep_at_4_or_less = 0u32;
    let mut land_screw = 0u32;
    let mut land_flood = 0u32;
    let mut color_screw = 0u32;
    let mut t1_play = 0u32;
    let mut t2_play = 0u32;
    let mut t3_play = 0u32;
    let mut t4_play = 0u32;

    for _ in 0..iterations {
        let mut taken = 0u8;
        let final_hand = loop {
            let (hand, _rest) = build_hand(&library, &mut rng, taken);
            let lands_ok =
                hand.land_count >= policy.min_lands && hand.land_count <= policy.max_lands;
            let color_ok = !policy.require_playable_color || !hand.color_screw;
            if (lands_ok && color_ok) || taken >= policy.max_mulligans {
                break hand;
            }
            taken = taken.saturating_add(1);
        };

        total_mulligans += u64::from(final_hand.mulligans_taken);
        total_lands += u64::from(final_hand.land_count);

        match final_hand.mulligans_taken {
            0 => keep_at_7 += 1,
            1 => keep_at_6 += 1,
            2 => keep_at_5 += 1,
            _ => keep_at_4_or_less += 1,
        }

        if final_hand.land_count <= 1 {
            land_screw += 1;
        }
        if final_hand.land_count >= 5
            || (!final_hand.kept_hand.is_empty()
                && usize::from(final_hand.land_count) == final_hand.kept_hand.len())
        {
            land_flood += 1;
        }
        if final_hand.color_screw {
            color_screw += 1;
        }
        if final_hand.playable_t1() {
            t1_play += 1;
        }
        if final_hand.playable_t2() {
            t2_play += 1;
        }
        if final_hand.playable_t3() {
            t3_play += 1;
        }
        if final_hand.playable_t4() {
            t4_play += 1;
        }
    }

    let avg_mulligans_x100 = if iterations == 0 {
        0
    } else {
        ((total_mulligans * 100) / u64::from(iterations)) as u32
    };
    let avg_lands_x100 = if iterations == 0 {
        0
    } else {
        ((total_lands * 100) / u64::from(iterations)) as u32
    };

    let keep_at_7_bps = to_bps(keep_at_7, iterations);
    let keep_at_6_bps = to_bps(keep_at_6, iterations);
    let keep_at_5_bps = to_bps(keep_at_5, iterations);
    let keep_at_4_or_less_bps = to_bps(keep_at_4_or_less, iterations);
    let land_screw_bps = to_bps(land_screw, iterations);
    let land_flood_bps = to_bps(land_flood, iterations);
    let color_screw_bps = to_bps(color_screw, iterations);
    let t1_play_bps = to_bps(t1_play, iterations);
    let t2_play_bps = to_bps(t2_play, iterations);
    let t3_play_bps = to_bps(t3_play, iterations);
    let t4_play_bps = to_bps(t4_play, iterations);

    let mut h = Fnv1a64::new();
    h.write_str("ef-goldfish-v1");
    h.write_u64(seed);
    h.write_u32(iterations);
    h.write_u32(avg_mulligans_x100);
    h.write_u32(keep_at_7_bps);
    h.write_u32(keep_at_6_bps);
    h.write_u32(keep_at_5_bps);
    h.write_u32(keep_at_4_or_less_bps);
    h.write_u32(avg_lands_x100);
    h.write_u32(land_screw_bps);
    h.write_u32(land_flood_bps);
    h.write_u32(color_screw_bps);
    h.write_u32(t1_play_bps);
    h.write_u32(t2_play_bps);
    h.write_u32(t3_play_bps);
    h.write_u32(t4_play_bps);

    GoldfishStats {
        seed,
        iterations,
        avg_mulligans_x100,
        keep_at_7_bps,
        keep_at_6_bps,
        keep_at_5_bps,
        keep_at_4_or_less_bps,
        avg_lands_x100,
        land_screw_bps,
        land_flood_bps,
        color_screw_bps,
        t1_play_bps,
        t2_play_bps,
        t3_play_bps,
        t4_play_bps,
        digest: h.finish(),
    }
}
