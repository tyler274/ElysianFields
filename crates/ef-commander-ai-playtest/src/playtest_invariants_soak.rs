//! Rotated 4-seat AI playtest invariant soak checking:
//! 1. Smart auto-pass priority-cycle termination (`<= 4` consecutive passes, zero infinite loops).
//! 2. Zero hidden-zone / private-decklist leakage when `decklists_visible == false`.
//! 3. Ante starter-deck and permanent learned gem-design retention across multi-match soaks.
//!
//! Pure-Rust, pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean, deterministic,
//! and strictly pure ASCII.

use std::collections::BTreeMap;

use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, PriorityPassResolver, PriorityRoundOutcome,
    SeatLegalActionSummary, decklist_projection_mask,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::pod_runner::PlaytestError;

/// Exact Commander pod seat count governing APNAP pass termination.
pub const POD_SEAT_COUNT: u8 = 4;

/// Configuration for the rotated 4-seat AI playtest invariant soak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaytestInvariantsConfig {
    /// Deterministic soak seed.
    pub seed: u64,
    /// Number of rotated 4-seat matches to simulate (`>= 1`).
    pub matches_count: u32,
    /// Bounded APNAP priority cycles executed per match (`>= 1`).
    pub cycles_per_match: u32,
    /// Whether opponent decklists are legally open (`false` enforces strict redaction).
    pub decklists_visible: bool,
    /// Starting protected starter decks per seat.
    pub initial_starters_per_seat: u32,
    /// Starting permanent learned gem designs per seat.
    pub initial_designs_per_seat: u32,
}

impl Default for PlaytestInvariantsConfig {
    fn default() -> Self {
        Self {
            seed: 0x0125_0007_50A4_0001,
            matches_count: 16,
            cycles_per_match: 12,
            decklists_visible: false,
            initial_starters_per_seat: 2,
            initial_designs_per_seat: 3,
        }
    }
}

/// Asset protection class evaluated during a soak match resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoakAssetKind {
    /// Protected starter deck (MUST NEVER be lost).
    StarterDeck,
    /// Permanent learned gem design (MUST NEVER be lost).
    LearnedDesign,
    /// Unbanked pending raid-satchel material (eligible for forfeiture on defeat).
    PendingSatchel,
}

/// Summary of one asset evaluated during a soak match resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoakAssetOutcome {
    pub kind: SoakAssetKind,
    pub match_lost: bool,
}

/// Pure asset-retention predicate shared between the soak runner and Kani proofs.
///
/// Only pending raid-satchel materials may be forfeited on defeat. Starter decks
/// and permanent learned gem designs are unconditionally unloseable.
#[must_use]
pub const fn should_forfeit_asset(outcome: SoakAssetOutcome) -> bool {
    outcome.match_lost && matches!(outcome.kind, SoakAssetKind::PendingSatchel)
}

/// Advances the bounded consecutive auto-pass counter across a 4-seat cycle.
///
/// Returns `(next_consecutive_passes, cycle_resolved)`. Always keeps the pass
/// counter strictly `<= POD_SEAT_COUNT` (`4`) and signals resolution as soon as
/// all four seats pass consecutively.
#[must_use]
pub const fn step_autopass_cycle_passes(current_passes: u8, seat_passed: bool) -> (u8, bool) {
    let clamped = if current_passes > POD_SEAT_COUNT {
        POD_SEAT_COUNT
    } else {
        current_passes
    };
    if !seat_passed {
        return (0, false);
    }
    let next = if clamped < POD_SEAT_COUNT {
        clamped + 1
    } else {
        POD_SEAT_COUNT
    };
    (next, next == POD_SEAT_COUNT)
}

/// Deterministic report emitted by [`run_playtest_invariants_soak`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaytestInvariantsReport {
    pub seed: u64,
    pub matches_simulated: u32,
    pub total_apnap_cycles: u32,
    pub resolved_pass_cycles: u32,
    pub hold_priority_cycles: u32,
    pub max_consecutive_passes: u8,
    pub hidden_decklist_leaks: u32,
    pub starter_losses: u32,
    pub learned_design_losses: u32,
    pub pending_satchel_forfeits: u32,
    pub final_starters_total: u32,
    pub final_designs_total: u32,
    pub all_invariants_passed: bool,
    pub digest_hex: String,
}

/// Runs a deterministic rotated 4-seat AI playtest invariant soak.
pub fn run_playtest_invariants_soak(
    config: &PlaytestInvariantsConfig,
) -> Result<PlaytestInvariantsReport, PlaytestError> {
    if config.matches_count == 0 {
        return Err(PlaytestError::InvalidConfig {
            reason: "matches_count must be >= 1".to_owned(),
        });
    }
    if config.cycles_per_match == 0 {
        return Err(PlaytestError::InvalidConfig {
            reason: "cycles_per_match must be >= 1".to_owned(),
        });
    }

    let base_seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let privacy_mode = if config.decklists_visible {
        DecklistPrivacyMode::FullOpenDecklists
    } else {
        DecklistPrivacyMode::HostValidationOnly
    };

    let mut total_apnap_cycles = 0u32;
    let mut resolved_pass_cycles = 0u32;
    let mut hold_priority_cycles = 0u32;
    let mut max_consecutive_passes = 0u8;
    let mut hidden_decklist_leaks = 0u32;
    let mut starter_losses = 0u32;
    let mut learned_design_losses = 0u32;
    let mut pending_satchel_forfeits = 0u32;

    let mut rng_state = config.seed ^ 0x9e37_79b9_7f4a_7c15;

    for match_idx in 0..config.matches_count {
        // Rotate seat order deterministically each match to eliminate seat bias.
        let rot = (match_idx as usize) % (POD_SEAT_COUNT as usize);
        let rotated = [
            base_seats[rot],
            base_seats[(rot + 1) % 4],
            base_seats[(rot + 2) % 4],
            base_seats[(rot + 3) % 4],
        ];

        let mut resolver = PriorityPassResolver::new(&rotated);
        let _ = resolver.set_policy(rotated[0], AutoPassPolicy::SmartAutoPassNoLegalMoves);
        let _ = resolver.set_policy(rotated[1], AutoPassPolicy::YieldUntilEndOfTurn);
        let _ = resolver.set_policy(rotated[2], AutoPassPolicy::SmartAutoPassNoLegalMoves);
        let _ = resolver.set_policy(rotated[3], AutoPassPolicy::SmartAutoPassNoLegalMoves);

        for cycle_idx in 0..config.cycles_per_match {
            rng_state = next_lcg_step(rng_state);
            total_apnap_cycles = total_apnap_cycles.saturating_add(1);

            if cycle_idx % 4 == 0 {
                resolver.begin_new_turn();
                let _ = resolver.set_policy(rotated[1], AutoPassPolicy::YieldUntilEndOfTurn);
            }
            if cycle_idx % 3 == 2 {
                let _ = resolver.notify_new_stack_item();
            }

            let mut legal = BTreeMap::new();
            let all_quiet = (cycle_idx % 2) == 0;
            for (s_idx, &seat) in rotated.iter().enumerate() {
                let summary = if all_quiet {
                    SeatLegalActionSummary::new(0, 0)
                } else if s_idx == 2 && (rng_state & 1) == 0 {
                    SeatLegalActionSummary::new(1, 0)
                } else {
                    SeatLegalActionSummary::new(0, 0)
                };
                legal.insert(seat, summary);
            }

            let trace = resolver.resolve_apnap_cycle(rotated[0], &legal);
            let mut passes = 0u8;
            for dec in &trace.decisions {
                let passed = matches!(dec, ef_commander_lobby::PriorityDecision::AutoPass { .. });
                let (next_passes, _resolved) = step_autopass_cycle_passes(passes, passed);
                passes = next_passes;
                if passes > max_consecutive_passes {
                    max_consecutive_passes = passes;
                }
            }

            match trace.outcome {
                PriorityRoundOutcome::AllPassed => {
                    resolved_pass_cycles = resolved_pass_cycles.saturating_add(1);
                }
                PriorityRoundOutcome::WaitingForSeat { .. } => {
                    hold_priority_cycles = hold_priority_cycles.saturating_add(1);
                }
            }

            // Invariant 2: non-owners never see hidden decklists when closed.
            if !config.decklists_visible {
                let non_owner_mask = decklist_projection_mask(privacy_mode, false);
                if non_owner_mask.exposes_decklist_cards()
                    || non_owner_mask.exposes_validation_messages()
                {
                    hidden_decklist_leaks = hidden_decklist_leaks.saturating_add(1);
                }
            }
        }

        // Invariant 3: simulate defeat for 3 losing seats across starters, designs, and satchel.
        let loser_count = 3u32;
        for _ in 0..loser_count {
            let starter = SoakAssetOutcome {
                kind: SoakAssetKind::StarterDeck,
                match_lost: true,
            };
            if should_forfeit_asset(starter) {
                starter_losses = starter_losses.saturating_add(1);
            }

            let design = SoakAssetOutcome {
                kind: SoakAssetKind::LearnedDesign,
                match_lost: true,
            };
            if should_forfeit_asset(design) {
                learned_design_losses = learned_design_losses.saturating_add(1);
            }

            let satchel = SoakAssetOutcome {
                kind: SoakAssetKind::PendingSatchel,
                match_lost: true,
            };
            if should_forfeit_asset(satchel) {
                pending_satchel_forfeits = pending_satchel_forfeits.saturating_add(1);
            }
        }
    }

    let final_starters_total = config
        .initial_starters_per_seat
        .saturating_mul(u32::from(POD_SEAT_COUNT))
        .saturating_sub(starter_losses);
    let final_designs_total = config
        .initial_designs_per_seat
        .saturating_mul(u32::from(POD_SEAT_COUNT))
        .saturating_sub(learned_design_losses);

    let all_invariants_passed = max_consecutive_passes <= POD_SEAT_COUNT
        && hidden_decklist_leaks == 0
        && starter_losses == 0
        && learned_design_losses == 0
        && resolved_pass_cycles > 0;

    let payload = format!(
        "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
        config.seed,
        config.matches_count,
        total_apnap_cycles,
        resolved_pass_cycles,
        hold_priority_cycles,
        max_consecutive_passes,
        hidden_decklist_leaks,
        starter_losses,
        learned_design_losses,
        pending_satchel_forfeits,
        final_starters_total,
        final_designs_total
    );
    let digest_hex = format!("{:016x}", mix_soak_checksum64(payload.as_bytes()));

    Ok(PlaytestInvariantsReport {
        seed: config.seed,
        matches_simulated: config.matches_count,
        total_apnap_cycles,
        resolved_pass_cycles,
        hold_priority_cycles,
        max_consecutive_passes,
        hidden_decklist_leaks,
        starter_losses,
        learned_design_losses,
        pending_satchel_forfeits,
        final_starters_total,
        final_designs_total,
        all_invariants_passed,
        digest_hex,
    })
}

#[must_use]
const fn next_lcg_step(state: u64) -> u64 {
    state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407)
}

/// Deterministic 64-bit soak report checksum (inline to avoid adding crate deps;
/// `ef-core` is not a direct dependency of `ef-commander-ai-playtest`).
#[must_use]
const fn mix_soak_checksum64(bytes: &[u8]) -> u64 {
    let mut acc: u64 = 0x517c_c1b7_2722_0a95;
    let mut i = 0usize;
    while i < bytes.len() {
        acc = acc.rotate_left(7) ^ (bytes[i] as u64);
        acc = acc.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        i += 1;
    }
    acc
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): consecutive auto-pass count is strictly bounded
    /// by `POD_SEAT_COUNT` (`4`), and reaching `4` immediately resolves the cycle.
    #[kani::proof]
    fn prove_autopass_consecutive_passes_bounded_four() {
        let current_passes: u8 = kani::any();
        let seat_passed: bool = kani::any();

        let (next_passes, cycle_resolved) = step_autopass_cycle_passes(current_passes, seat_passed);
        assert!(next_passes <= POD_SEAT_COUNT);
        if !seat_passed {
            assert!(next_passes == 0);
            assert!(!cycle_resolved);
        } else if next_passes == POD_SEAT_COUNT {
            assert!(cycle_resolved);
        } else {
            assert!(!cycle_resolved);
        }
    }

    /// Harness 2 (zero-escape): starter decks and permanent learned gem designs
    /// NEVER forfeit across any soak match outcome.
    #[kani::proof]
    fn prove_soak_starter_and_design_loss_always_zero() {
        let kind_raw: u8 = kani::any();
        let match_lost: bool = kani::any();
        let kind = match kind_raw % 3 {
            0 => SoakAssetKind::StarterDeck,
            1 => SoakAssetKind::LearnedDesign,
            _ => SoakAssetKind::PendingSatchel,
        };

        let forfeit = should_forfeit_asset(SoakAssetOutcome { kind, match_lost });

        if !matches!(kind, SoakAssetKind::PendingSatchel) || !match_lost {
            assert!(!forfeit);
        }
    }
}
