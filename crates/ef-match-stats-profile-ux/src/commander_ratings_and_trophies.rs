//! Deterministic 4-player Commander pod Elo ratings (zero-sum bounded delta, floor >= 100),
//! per-commander and archetype win-rate + average-turn analytics, and strictly monotonic
//! Lapidary trophy case with weather/storm victory counters.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, floating-point-free, and strictly ASCII.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{expected_fair_win_rate_bps, rate_bps};

/// Default starting rating for a Commander pod player.
pub const DEFAULT_POD_RATING: u32 = 1_200;

/// Hard minimum rating floor (`>= 100`).
pub const MIN_POD_RATING: u32 = 100;

/// Hard maximum rating ceiling (`<= 4_000`).
pub const MAX_POD_RATING: u32 = 4_000;

/// Default maximum rating K-factor per 4-player pod.
pub const DEFAULT_POD_K_FACTOR: u16 = 32;

/// Hard ceiling on configurable K-factor so single-pod swings stay strictly bounded.
pub const MAX_POD_K_FACTOR: u16 = 64;

/// Maximum basis-point optical score (`10_000` = `100.00%`).
pub const TROPHY_BPS_FULL: u16 = 10_000;

/// Clamps any rating strictly into `[MIN_POD_RATING, MAX_POD_RATING]`.
#[must_use]
pub const fn clamp_pod_rating(rating: u32) -> u32 {
    if rating < MIN_POD_RATING {
        MIN_POD_RATING
    } else if rating > MAX_POD_RATING {
        MAX_POD_RATING
    } else {
        rating
    }
}

/// Exact antisymmetric integer pairwise expected-score estimate in BPS (`0..=10_000`).
///
/// Guarantees `pairwise_expected_bps(a, b) + pairwise_expected_bps(b, a) == 10_000`
/// for all inputs `(a, b)`, ensuring zero-sum rating updates with zero floating-point drift.
#[must_use]
pub const fn pairwise_expected_bps(rating_a: u32, rating_b: u32) -> u32 {
    let a = clamp_pod_rating(rating_a) as i64;
    let b = clamp_pod_rating(rating_b) as i64;
    let raw_diff = a - b;
    let diff = if raw_diff > 800 {
        800
    } else if raw_diff < -800 {
        -800
    } else {
        raw_diff
    };
    // Maps [-800, +800] linearly to [1_000, 9_000] BPS around 5_000 midpoint.
    // Because diff -> -diff flips sign exactly, E(a,b) + E(b,a) == 10_000 unconditionally.
    let expected = 5_000i64 + (diff * 5);
    expected as u32
}

/// Result of one deterministic 4-player Commander pod rating update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodRatingUpdate {
    /// Clamped ratings before the pod.
    pub old_ratings: [u32; 4],
    /// Exact zero-sum raw integer deltas (`raw_deltas.iter().sum::<i32>() == 0`).
    pub raw_deltas: [i32; 4],
    /// Clamped ratings after the pod (every entry in `[MIN_POD_RATING, MAX_POD_RATING]`).
    pub new_ratings: [u32; 4],
    /// Effective K-factor applied (`0..=MAX_POD_K_FACTOR`).
    pub k_factor: u16,
}

/// Applies a deterministic zero-sum 4-player Commander Elo update across seats `0..4`.
///
/// `placements[i]` is seat `i`'s finishing place (`1` = winner, `4` = last; ties allowed).
/// Pairwise scores (`10_000` for beating a lower-placed seat, `5_000` for tie, `0` for loss)
/// are compared against [`pairwise_expected_bps`] across all 6 unordered seat pairs so the
/// exact integer delta sum equals `0`.
#[must_use]
pub fn apply_pod_rating_update(
    ratings: [u32; 4],
    placements: [u8; 4],
    k_factor: u16,
) -> PodRatingUpdate {
    let old_ratings = [
        clamp_pod_rating(ratings[0]),
        clamp_pod_rating(ratings[1]),
        clamp_pod_rating(ratings[2]),
        clamp_pod_rating(ratings[3]),
    ];
    let eff_k = if k_factor > MAX_POD_K_FACTOR {
        MAX_POD_K_FACTOR
    } else {
        k_factor
    };
    let k_i64 = i64::from(eff_k);

    let mut raw_deltas = [0i32; 4];
    let mut i = 0usize;
    while i < 4 {
        let mut score_sum = 0i64;
        let mut expected_sum = 0i64;
        let mut j = 0usize;
        while j < 4 {
            if i != j {
                let actual = if placements[i] < placements[j] {
                    10_000i64
                } else if placements[i] == placements[j] {
                    5_000i64
                } else {
                    0i64
                };
                let expected = i64::from(pairwise_expected_bps(old_ratings[i], old_ratings[j]));
                score_sum += actual;
                expected_sum += expected;
            }
            j += 1;
        }
        // Divide by 3 opponents * 10_000 BPS = 30_000.
        let delta = ((score_sum - expected_sum) * k_i64) / 30_000i64;
        raw_deltas[i] = delta as i32;
        i += 1;
    }

    // Conserve any integer-truncation remainder deterministically onto the best-placed seat
    // (tie-breaking on lowest seat index) so raw_deltas always sums to EXACTLY 0.
    let mut sum = raw_deltas[0] + raw_deltas[1] + raw_deltas[2] + raw_deltas[3];
    if sum != 0 {
        let mut target_seat = 0usize;
        let mut s = 1usize;
        while s < 4 {
            if placements[s] < placements[target_seat] {
                target_seat = s;
            }
            s += 1;
        }
        raw_deltas[target_seat] -= sum;
        sum = 0;
    }
    let _ = sum;

    let mut new_ratings = [0u32; 4];
    let mut s = 0usize;
    while s < 4 {
        let updated = i64::from(old_ratings[s]) + i64::from(raw_deltas[s]);
        let clamped_i64 = if updated < i64::from(MIN_POD_RATING) {
            i64::from(MIN_POD_RATING)
        } else if updated > i64::from(MAX_POD_RATING) {
            i64::from(MAX_POD_RATING)
        } else {
            updated
        };
        new_ratings[s] = clamped_i64 as u32;
        s += 1;
    }

    PodRatingUpdate {
        old_ratings,
        raw_deltas,
        new_ratings,
        k_factor: eff_k,
    }
}

/// High-level Commander deck archetype classification for analytics breakdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderArchetype {
    Aggro,
    Control,
    Combo,
    Midrange,
    Voltron,
    Stax,
    Tokens,
    Ramp,
    Graveyard,
    Spellslinger,
    Politics,
    Tribal,
}

impl CommanderArchetype {
    /// Stable lowercase slug identifier.
    #[must_use]
    pub const fn as_tag(self) -> &'static str {
        match self {
            Self::Aggro => "aggro",
            Self::Control => "control",
            Self::Combo => "combo",
            Self::Midrange => "midrange",
            Self::Voltron => "voltron",
            Self::Stax => "stax",
            Self::Tokens => "tokens",
            Self::Ramp => "ramp",
            Self::Graveyard => "graveyard",
            Self::Spellslinger => "spellslinger",
            Self::Politics => "politics",
            Self::Tribal => "tribal",
        }
    }
}

/// Lightweight match entry carrying archetype tagging for pod analytics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeMatchEntry {
    /// Commander display name.
    pub commander_name: String,
    /// Primary deck archetype.
    pub archetype: CommanderArchetype,
    /// Number of seats in the pod (`>= 2`).
    pub pod_size: u8,
    /// Finishing placement (`1` = win).
    pub placement: u8,
    /// True when this seat won the pod.
    pub won: bool,
    /// Turn number on which the match ended.
    pub turn_ended: u32,
}

/// Aggregated win-rate and average-turn metrics for one [`CommanderArchetype`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeAnalyticsRow {
    pub archetype: CommanderArchetype,
    pub matches: u32,
    pub wins: u32,
    pub win_rate_bps: u32,
    pub expected_fair_win_rate_bps: u32,
    pub delta_vs_fair_bps: i32,
    pub avg_turn_x100: u32,
}

/// Aggregated win-rate and average-turn metrics for one commander + primary archetype.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderArchetypeRow {
    pub commander_name: String,
    pub primary_archetype: CommanderArchetype,
    pub matches: u32,
    pub wins: u32,
    pub win_rate_bps: u32,
    pub expected_fair_win_rate_bps: u32,
    pub delta_vs_fair_bps: i32,
    pub avg_turn_x100: u32,
}

/// Computes deterministic per-archetype win-rate and average-turn analytics.
#[must_use]
pub fn compute_archetype_analytics(entries: &[ArchetypeMatchEntry]) -> Vec<ArchetypeAnalyticsRow> {
    let mut groups: BTreeMap<CommanderArchetype, (u32, u32, u64, u64)> = BTreeMap::new();
    for entry in entries {
        let acc = groups.entry(entry.archetype).or_insert((0, 0, 0, 0));
        acc.0 = acc.0.saturating_add(1);
        if entry.won {
            acc.1 = acc.1.saturating_add(1);
        }
        acc.2 = acc
            .2
            .saturating_add(u64::from(expected_fair_win_rate_bps(entry.pod_size)));
        acc.3 = acc.3.saturating_add(u64::from(entry.turn_ended));
    }

    let mut rows: Vec<ArchetypeAnalyticsRow> = groups
        .into_iter()
        .map(|(archetype, (matches, wins, expected_sum, turns_sum))| {
            let win_rate_bps = rate_bps(wins, matches);
            let expected = if matches == 0 {
                0
            } else {
                u32::try_from(expected_sum / u64::from(matches)).unwrap_or(u32::MAX)
            };
            let avg_turn_x100 = if matches == 0 {
                0
            } else {
                u32::try_from(turns_sum.saturating_mul(100) / u64::from(matches))
                    .unwrap_or(u32::MAX)
            };
            ArchetypeAnalyticsRow {
                archetype,
                matches,
                wins,
                win_rate_bps,
                expected_fair_win_rate_bps: expected,
                delta_vs_fair_bps: (win_rate_bps as i32) - (expected as i32),
                avg_turn_x100,
            }
        })
        .collect();

    rows.sort_by(|a, b| {
        b.win_rate_bps
            .cmp(&a.win_rate_bps)
            .then_with(|| b.matches.cmp(&a.matches))
            .then_with(|| a.archetype.cmp(&b.archetype))
    });
    rows
}

#[derive(Default)]
struct CommanderGroupAcc {
    matches: u32,
    wins: u32,
    expected_sum: u64,
    turns_sum: u64,
    arch_counts: BTreeMap<CommanderArchetype, u32>,
}

/// Computes deterministic per-commander analytics including primary (most frequent) archetype.
#[must_use]
pub fn compute_commander_archetype_rows(
    entries: &[ArchetypeMatchEntry],
) -> Vec<CommanderArchetypeRow> {
    let mut groups: BTreeMap<&str, CommanderGroupAcc> = BTreeMap::new();
    for entry in entries {
        let acc = groups.entry(entry.commander_name.as_str()).or_default();
        acc.matches = acc.matches.saturating_add(1);
        if entry.won {
            acc.wins = acc.wins.saturating_add(1);
        }
        acc.expected_sum = acc
            .expected_sum
            .saturating_add(u64::from(expected_fair_win_rate_bps(entry.pod_size)));
        acc.turns_sum = acc.turns_sum.saturating_add(u64::from(entry.turn_ended));
        let count = acc.arch_counts.entry(entry.archetype).or_insert(0);
        *count = count.saturating_add(1);
    }

    let mut rows: Vec<CommanderArchetypeRow> = groups
        .into_iter()
        .map(|(commander_name, acc)| {
            let primary_archetype = acc
                .arch_counts
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map_or(CommanderArchetype::Midrange, |(arch, _)| arch);
            let win_rate_bps = rate_bps(acc.wins, acc.matches);
            let expected = if acc.matches == 0 {
                0
            } else {
                u32::try_from(acc.expected_sum / u64::from(acc.matches)).unwrap_or(u32::MAX)
            };
            let avg_turn_x100 = if acc.matches == 0 {
                0
            } else {
                u32::try_from(acc.turns_sum.saturating_mul(100) / u64::from(acc.matches))
                    .unwrap_or(u32::MAX)
            };
            CommanderArchetypeRow {
                commander_name: commander_name.to_owned(),
                primary_archetype,
                matches: acc.matches,
                wins: acc.wins,
                win_rate_bps,
                expected_fair_win_rate_bps: expected,
                delta_vs_fair_bps: (win_rate_bps as i32) - (expected as i32),
                avg_turn_x100,
            }
        })
        .collect();

    rows.sort_by(|a, b| {
        b.win_rate_bps
            .cmp(&a.win_rate_bps)
            .then_with(|| b.matches.cmp(&a.matches))
            .then_with(|| a.commander_name.cmp(&b.commander_name))
    });
    rows
}

/// Strictly monotonic trophy-case update events (never decrement any counter).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "trophy", rename_all = "snake_case")]
pub enum TrophyEvent {
    /// Permanently learns a lapidary cut or carving schematic.
    LearnDesign { design_id: String },
    /// Forges a Front Signet intaglio carving.
    ForgeFrontSignet,
    /// Forges a Reverse Pavilion intaglio carving.
    ForgeReversePavilion,
    /// Forges a peak Essex Crystal Masterwork cut with measured optical score (BPS).
    ForgeEssexMasterwork { optical_score_bps: u16 },
    /// Records a victory during an active storm.
    StormVictory,
    /// Records a victory during severe rainfall (`>= 7_500` BPS).
    SevereRainVictory,
    /// Records a lethal Commander `343 m/s` thunder finisher.
    ThunderFinisher,
}

impl TrophyEvent {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub fn from_u8_mod(value: u8, score_bps: u16) -> Self {
        match value % 7 {
            0 => Self::LearnDesign {
                design_id: "design-sample".to_owned(),
            },
            1 => Self::ForgeFrontSignet,
            2 => Self::ForgeReversePavilion,
            3 => Self::ForgeEssexMasterwork {
                optical_score_bps: score_bps,
            },
            4 => Self::StormVictory,
            5 => Self::SevereRainVictory,
            _ => Self::ThunderFinisher,
        }
    }
}

/// Strictly append-only / monotonically increasing Lapidary & weather trophy showcase.
///
/// Provides no removal, reset, or decrement APIs so learned designs, peak Essex Crystal
/// scores, and storm victory milestones can never decrease.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryTrophyCase {
    /// Append-only permanently learned lapidary design IDs.
    pub learned_designs: BTreeSet<String>,
    /// Highest optical score achieved on an Essex Crystal cut (`0..=10_000` BPS).
    pub peak_essex_cut_score_bps: u16,
    /// Total Essex Crystal Masterwork cuts forged.
    pub essex_masterworks_forged: u32,
    /// Total Reverse Pavilion carvings forged.
    pub reverse_pavilion_carvings: u32,
    /// Total Front Signet carvings forged.
    pub front_signet_carvings: u32,
    /// Total victories achieved during storm weather.
    pub storm_victories: u32,
    /// Total victories achieved during severe rainfall.
    pub severe_rain_victories: u32,
    /// Total lethal Commander lightning + `343 m/s` thunder finishers.
    pub thunder_finishers: u32,
}

impl LapidaryTrophyCase {
    /// Applies a [`TrophyEvent`] monotonically without ever decreasing any peak or counter.
    pub fn apply_event(&mut self, event: &TrophyEvent) {
        match event {
            TrophyEvent::LearnDesign { design_id } => {
                if !design_id.trim().is_empty() {
                    let _ = self.learned_designs.insert(design_id.clone());
                }
            }
            TrophyEvent::ForgeFrontSignet => {
                self.front_signet_carvings = self.front_signet_carvings.saturating_add(1);
            }
            TrophyEvent::ForgeReversePavilion => {
                self.reverse_pavilion_carvings = self.reverse_pavilion_carvings.saturating_add(1);
            }
            TrophyEvent::ForgeEssexMasterwork { optical_score_bps } => {
                let clamped = if *optical_score_bps > TROPHY_BPS_FULL {
                    TROPHY_BPS_FULL
                } else {
                    *optical_score_bps
                };
                self.essex_masterworks_forged = self.essex_masterworks_forged.saturating_add(1);
                if clamped > self.peak_essex_cut_score_bps {
                    self.peak_essex_cut_score_bps = clamped;
                }
            }
            TrophyEvent::StormVictory => {
                self.storm_victories = self.storm_victories.saturating_add(1);
            }
            TrophyEvent::SevereRainVictory => {
                self.severe_rain_victories = self.severe_rain_victories.saturating_add(1);
            }
            TrophyEvent::ThunderFinisher => {
                self.thunder_finishers = self.thunder_finishers.saturating_add(1);
            }
        }
    }

    /// Monotonically merges two trophy cases (design union + elementwise `max`).
    #[must_use]
    pub fn merge_monotonic(&self, other: &Self) -> Self {
        let mut learned_designs = self.learned_designs.clone();
        learned_designs.extend(other.learned_designs.iter().cloned());

        let peak_a = self.peak_essex_cut_score_bps.min(TROPHY_BPS_FULL);
        let peak_b = other.peak_essex_cut_score_bps.min(TROPHY_BPS_FULL);

        Self {
            learned_designs,
            peak_essex_cut_score_bps: peak_a.max(peak_b),
            essex_masterworks_forged: self
                .essex_masterworks_forged
                .max(other.essex_masterworks_forged),
            reverse_pavilion_carvings: self
                .reverse_pavilion_carvings
                .max(other.reverse_pavilion_carvings),
            front_signet_carvings: self.front_signet_carvings.max(other.front_signet_carvings),
            storm_victories: self.storm_victories.max(other.storm_victories),
            severe_rain_victories: self.severe_rain_victories.max(other.severe_rain_victories),
            thunder_finishers: self.thunder_finishers.max(other.thunder_finishers),
        }
    }

    /// Total count of permanent learned designs held in the trophy case.
    #[must_use]
    pub fn learned_design_count(&self) -> usize {
        self.learned_designs.len()
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn placement_permutation(idx: u8) -> [u8; 4] {
        match idx % 4 {
            0 => [1, 2, 3, 4],
            1 => [4, 1, 2, 3],
            2 => [2, 4, 1, 3],
            _ => [1, 2, 2, 4],
        }
    }

    #[kani::proof]
    fn verify_pod_rating_zero_sum_and_floor_ceiling() {
        let ratings = [
            u32::from(kani::any::<u16>()),
            u32::from(kani::any::<u16>()),
            u32::from(kani::any::<u16>()),
            u32::from(kani::any::<u16>()),
        ];
        let placements = placement_permutation(kani::any::<u8>());
        let k_factor = u16::from(kani::any::<u8>());

        let update = apply_pod_rating_update(ratings, placements, k_factor);
        let delta_sum = update.raw_deltas[0]
            + update.raw_deltas[1]
            + update.raw_deltas[2]
            + update.raw_deltas[3];
        assert_eq!(delta_sum, 0);

        let mut i = 0usize;
        while i < 4 {
            assert!(update.new_ratings[i] >= MIN_POD_RATING);
            assert!(update.new_ratings[i] <= MAX_POD_RATING);
            assert!(update.raw_deltas[i].unsigned_abs() <= u32::from(update.k_factor) + 3);
            i += 1;
        }
    }

    #[kani::proof]
    fn verify_trophy_case_strictly_monotonic() {
        let mut case = LapidaryTrophyCase {
            learned_designs: BTreeSet::new(),
            peak_essex_cut_score_bps: kani::any::<u16>().min(TROPHY_BPS_FULL),
            essex_masterworks_forged: kani::any::<u32>(),
            reverse_pavilion_carvings: kani::any::<u32>(),
            front_signet_carvings: kani::any::<u32>(),
            storm_victories: kani::any::<u32>(),
            severe_rain_victories: kani::any::<u32>(),
            thunder_finishers: kani::any::<u32>(),
        };
        let before = case.clone();
        let event = TrophyEvent::from_u8_mod(kani::any::<u8>(), kani::any::<u16>());
        case.apply_event(&event);

        assert!(case.peak_essex_cut_score_bps >= before.peak_essex_cut_score_bps);
        assert!(case.peak_essex_cut_score_bps <= TROPHY_BPS_FULL);
        assert!(case.essex_masterworks_forged >= before.essex_masterworks_forged);
        assert!(case.reverse_pavilion_carvings >= before.reverse_pavilion_carvings);
        assert!(case.front_signet_carvings >= before.front_signet_carvings);
        assert!(case.storm_victories >= before.storm_victories);
        assert!(case.severe_rain_victories >= before.severe_rain_victories);
        assert!(case.thunder_finishers >= before.thunder_finishers);
    }
}
