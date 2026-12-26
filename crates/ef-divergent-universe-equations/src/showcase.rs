//! Typed deterministic showcase entrypoint for downstream wiring and verification.

use serde::{Deserialize, Serialize};

use crate::ascension::{AscensionLevel, AscensionModifiers};
use crate::curios::{Curio, CurioBreakPenalty, CurioId, CurioPolarity};
use crate::engine::{DivergentRunState, ReplayCommand, RunSnapshot, RunStatus};
use crate::equations::{
    Blessing, BlessingId, BlessingRarity, EquationActivation, EquationTier,
    starter_equation_catalog,
};
use crate::error::DivergentError;
use crate::occurrences::{OccurrenceId, starter_occurrence_catalog};
use crate::paths::{PathId, SpoilerTier};

/// Fixed showcase seed producing reproducible equation, curio, and occurrence traces.
pub const SHOWCASE_SEED: u64 = 0x0044_555F_4551_2026;

/// Summary of the `A0` vs `A20` Ascension comparison included in the showcase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AscensionComparison {
    /// Baseline `A0` modifiers.
    pub a0: AscensionModifiers,
    /// Apex `A20` modifiers.
    pub a20: AscensionModifiers,
}

/// Typed showcase payload demonstrating all core Divergent Universe mechanics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentUniverseShowcase {
    /// Number of canonical Path resonances evaluated (`12`).
    pub path_count: usize,
    /// Early-book spoiler-safe labels for all twelve paths.
    pub early_book_path_labels: Vec<String>,
    /// Number of starter equations spanning `Tier1` (`2/1`), `Tier2` (`4/2`), and `Tier3` (`6/3`).
    pub equation_catalog_count: usize,
    /// Snapshot captured at peak activation before blessing removal.
    pub peak_snapshot: RunSnapshot,
    /// Final snapshot captured after fragile curio checks, occurrence branching, and completion.
    pub final_snapshot: RunSnapshot,
    /// Count of equations active or expanded at peak snapshot.
    pub peak_active_equations: usize,
    /// Count of equations expanded at peak snapshot.
    pub peak_expanded_equations: usize,
    /// Number of broken curios recorded at run end.
    pub final_broken_curios: usize,
    /// Ascension `A0` vs `A20` scaling summary.
    pub ascension_comparison: AscensionComparison,
    /// Digest hex from the primary run.
    pub primary_digest_hex: String,
    /// Digest hex from an independent replay run with identical seed and commands.
    pub replay_digest_hex: String,
    /// True when both independent runs produced byte-identical replay digests.
    pub replay_parity_verified: bool,
}

fn showcase_commands() -> Vec<ReplayCommand> {
    vec![
        ReplayCommand::AcquireBlessing(Blessing::new(
            "sc-pres-1",
            "Amber Bastion Shell",
            PathId::Preservation,
            BlessingRarity::OneStar,
            "Opening shield barrier.",
        )),
        ReplayCommand::AcquireBlessing(Blessing::new(
            "sc-pres-2",
            "Quake Lattice Core",
            PathId::Preservation,
            BlessingRarity::TwoStar,
            "Reflect barrier damage.",
        )),
        ReplayCommand::AcquireBlessing(Blessing::new(
            "sc-abu-1",
            "Dewdrop Basin",
            PathId::Abundance,
            BlessingRarity::OneStar,
            "Store overflow healing.",
        )),
        ReplayCommand::EnhanceBlessing(BlessingId::new("sc-pres-1")),
        ReplayCommand::EnhanceBlessing(BlessingId::new("sc-abu-1")),
        ReplayCommand::AcquireCurio(Curio::new(
            "sc-curio-compass",
            "Astral Trail Compass",
            CurioPolarity::Weighted {
                target_path: PathId::Trailblaze,
                offer_weight_bps: 2_500,
                path_count_bonus: 1,
            },
            "Weighted Trailblaze curio.",
        )),
        ReplayCommand::AcquireCurio(Curio::new(
            "sc-curio-die",
            "Crackling Laurel Die",
            CurioPolarity::Fragile {
                remaining_uses: 1,
                damage_bonus_bps: 1_200,
                break_chance_bps: 2_000,
                break_penalty: CurioBreakPenalty::LoseFragments(15),
            },
            "Single-use fragile damage relic.",
        )),
        ReplayCommand::ResolveOccurrence {
            occurrence_id: OccurrenceId::new("occ-mirror-bazaar"),
            choice_index: 0,
        },
        ReplayCommand::AdvanceFloor,
        ReplayCommand::TriggerCurio(CurioId::new("sc-curio-die")),
        ReplayCommand::AdvanceFloor,
        ReplayCommand::CompleteRun(RunStatus::Victory),
    ]
}

/// Executes a deterministic end-to-end showcase across all twelve Paths,
/// 3-tier Equations, Curios, branching Occurrences, Ascension `A0`–`A20`,
/// and SplitMix64 replay parity.
#[must_use]
pub fn run_divergent_universe_showcase() -> DivergentUniverseShowcase {
    let equations = starter_equation_catalog();
    let occurrences = starter_occurrence_catalog();
    let commands = showcase_commands();
    let ascension = AscensionLevel::new(10).unwrap_or(AscensionLevel::ZERO);

    let peak_commands = &commands[..7];
    let peak_state = DivergentRunState::replay_commands(
        SHOWCASE_SEED,
        ascension,
        SpoilerTier::EarlyBook,
        equations.clone(),
        &occurrences,
        peak_commands,
    )
    .expect("showcase peak commands must succeed");
    let peak_snapshot = peak_state.snapshot();

    let primary_state = DivergentRunState::replay_commands(
        SHOWCASE_SEED,
        ascension,
        SpoilerTier::EarlyBook,
        equations.clone(),
        &occurrences,
        &commands,
    )
    .expect("showcase primary run must succeed");
    let replay_state = DivergentRunState::replay_commands(
        SHOWCASE_SEED,
        ascension,
        SpoilerTier::EarlyBook,
        equations.clone(),
        &occurrences,
        &commands,
    )
    .expect("showcase replay run must succeed");

    let final_snapshot = primary_state.snapshot();
    let primary_digest = primary_state.replay_digest();
    let replay_digest = replay_state.replay_digest();

    let peak_active_equations = peak_snapshot
        .equations
        .iter()
        .filter(|eq| eq.activation.is_active())
        .count();
    let peak_expanded_equations = peak_snapshot
        .equations
        .iter()
        .filter(|eq| matches!(eq.activation, EquationActivation::Expanded { .. }))
        .count();

    let early_book_path_labels = PathId::ALL
        .into_iter()
        .map(|path| path.display_name(SpoilerTier::EarlyBook).to_owned())
        .collect();

    let _tier_thresholds = (
        EquationTier::Tier1.default_thresholds(),
        EquationTier::Tier2.default_thresholds(),
        EquationTier::Tier3.default_thresholds(),
    );

    DivergentUniverseShowcase {
        path_count: PathId::COUNT,
        early_book_path_labels,
        equation_catalog_count: equations.len(),
        peak_snapshot,
        final_broken_curios: final_snapshot.modifiers.curios.broken_count,
        final_snapshot,
        peak_active_equations,
        peak_expanded_equations,
        ascension_comparison: AscensionComparison {
            a0: AscensionLevel::ZERO.modifiers(),
            a20: AscensionLevel::MAX.modifiers(),
        },
        primary_digest_hex: primary_digest.to_hex(),
        replay_digest_hex: replay_digest.to_hex(),
        replay_parity_verified: primary_digest == replay_digest,
    }
}

/// Runs [`run_divergent_universe_showcase`] and serializes it as pretty JSON.
pub fn run_divergent_universe_showcase_json() -> Result<String, DivergentError> {
    let showcase = run_divergent_universe_showcase();
    Ok(serde_json::to_string_pretty(&showcase)?)
}
