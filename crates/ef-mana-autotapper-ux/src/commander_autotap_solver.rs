//! Smart Commander autotapper with multi-color starvation avoidance,
//! instant-speed hold-up reservation, hybrid/2-brid/Phyrexian/Treasure/pain
//! cost-warning preview ranking, and manual source pin/lock overrides.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! zero floating-point arithmetic, and strictly ASCII.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::AutoTapError;
use crate::planner::{
    LOW_LIFE_THRESHOLD, PENALTY_ACTIVATED_ABILITY, PENALTY_BASIC, PENALTY_CREATURE,
    PENALTY_DUAL_MULTI, PENALTY_EXTRA_COLOR, PENALTY_LIFE_PER_POINT, PENALTY_NON_BASIC_SINGLE,
    PENALTY_SACRIFICE, PENALTY_UTILITY, PHYREXIAN_LIFE_COST,
};
use crate::types::{ManaColor, ManaPool, ManaSource, ManaSymbol};

/// Maximum number of nodes explored by the bounded backtracking pip solver.
pub const MAX_SOLVER_NODES: usize = 2_048;

/// Extra penalty per color that becomes completely unavailable (starved) after tapping.
pub const PENALTY_STARVED_COLOR: i64 = 1_500;

/// Extra penalty for paying a 2-brid `{2/C}` symbol with 2 generic mana instead of 1 colored.
pub const PENALTY_TWOBRID_GENERIC_OVERPAY: i64 = 450;

/// Penalty applied per missing pip unit of an unpreserved hold-up reservation.
pub const PENALTY_BROKEN_HOLD_UP_BASE: i64 = 4_000;

/// Cost atom supported by the Commander autotap solver, extending [`ManaSymbol`]
/// with 2-brid (`{2/C}`) symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderManaAtom {
    /// Standard mana symbol (`W/U/B/R/G/C`, generic, hybrid, Phyrexian, or X).
    Standard(ManaSymbol),
    /// 2-brid symbol `{2/C}`: payable with 1 mana of `color` OR 2 generic mana.
    Twobrid(ManaColor),
}

impl From<ManaSymbol> for CommanderManaAtom {
    fn from(symbol: ManaSymbol) -> Self {
        Self::Standard(symbol)
    }
}

/// Complete Commander mana cost supporting standard symbols plus 2-brid `{2/C}`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CommanderManaCost {
    pub atoms: Vec<CommanderManaAtom>,
}

impl CommanderManaCost {
    /// Creates a new cost from atoms.
    #[must_use]
    pub const fn new(atoms: Vec<CommanderManaAtom>) -> Self {
        Self { atoms }
    }

    /// Creates a cost from standard [`ManaSymbol`] entries.
    #[must_use]
    pub fn from_symbols(symbols: impl IntoIterator<Item = ManaSymbol>) -> Self {
        Self {
            atoms: symbols
                .into_iter()
                .map(CommanderManaAtom::Standard)
                .collect(),
        }
    }
}

/// Declared instant-speed interaction whose mana cost should be held open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldUpReservation {
    /// Short display label (e.g. `"Counterspell (UU)"`).
    pub label: String,
    /// Mana cost to keep available after paying the primary spell.
    pub cost: CommanderManaCost,
    /// Higher priority reservations are preserved first when mana is tight.
    pub priority: u16,
}

impl HoldUpReservation {
    /// Constructs a new hold-up reservation.
    #[must_use]
    pub fn new(label: impl Into<String>, cost: CommanderManaCost, priority: u16) -> Self {
        Self {
            label: label.into(),
            cost,
            priority,
        }
    }
}

/// Manual pin/lock override for a specific mana source ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceLockMode {
    /// Source MUST be tapped as part of the payment plan (fails closed if ineligible).
    ForceTap,
    /// Source MUST remain untapped (never tapped by the solver).
    ForceHold,
}

/// Input specification for [`solve_commander_autotap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderAutotapRequest {
    /// Active spell or ability cost to pay.
    pub primary_cost: CommanderManaCost,
    /// Chosen value for `{X}` symbols in the primary cost.
    pub x_value: u32,
    /// Mana already floating in the pool.
    pub floating: ManaPool,
    /// Candidate mana sources on the battlefield.
    pub sources: Vec<ManaSource>,
    /// Instant-speed hold-up interactions to preserve when feasible.
    pub hold_up_reservations: Vec<HoldUpReservation>,
    /// Source IDs manually pinned to be tapped first.
    pub force_tap_ids: BTreeSet<String>,
    /// Source IDs manually locked untapped.
    pub force_hold_ids: BTreeSet<String>,
    /// Current player life total.
    pub available_life: u32,
    /// Whether Phyrexian symbols may be paid with 2 life.
    pub allow_phyrexian_life: bool,
    /// Maximum ranked alternative previews to return (`>= 1`).
    pub max_alternatives: usize,
}

impl CommanderAutotapRequest {
    /// Constructs a request with default empty reservations and overrides.
    #[must_use]
    pub fn new(primary_cost: CommanderManaCost, sources: Vec<ManaSource>) -> Self {
        Self {
            primary_cost,
            x_value: 0,
            floating: ManaPool::empty(),
            sources,
            hold_up_reservations: Vec::new(),
            force_tap_ids: BTreeSet::new(),
            force_hold_ids: BTreeSet::new(),
            available_life: 40,
            allow_phyrexian_life: true,
            max_alternatives: 3,
        }
    }
}

/// Severity level for cost-warning badges on a payment preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewWarningSeverity {
    Info,
    Caution,
    Warning,
    Critical,
}

/// Machine-readable cost warning surfaced in ranked payment previews.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewWarningKind {
    TreasureSacrificed { source_id: String },
    PainLandLifeCost { source_id: String, life_cost: u32 },
    PhyrexianLifeCost { color: ManaColor, life_cost: u32 },
    TwobridGenericOverpay { color: ManaColor },
    HybridBranchUsed { chosen: ManaColor, other: ManaColor },
    HoldUpBroken { label: String },
    ManaTypeStarved { color: ManaColor },
    LowLifeAlert { remaining_life: u32 },
    ManualLockConflict { source_id: String },
    ForceTapUnused { source_id: String },
}

/// Ranked preview warning badge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedWarningBadge {
    pub severity: PreviewWarningSeverity,
    pub kind: PreviewWarningKind,
    pub message: String,
}

/// Overall solver status for a [`CommanderAutotapPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderAutotapStatus {
    /// Primary cost and all declared hold-up reservations satisfied cleanly.
    OptimalWithHoldUps,
    /// Primary cost satisfied, but one or more hold-up reservations were broken.
    PaidWithBrokenHoldUps,
    /// Manual `ForceTap` / `ForceHold` constraints conflicted or targeted an ineligible source.
    LockConflict,
    /// Available mana (and permitted life payment) cannot cover the primary cost.
    Unpayable,
}

/// Single tap assignment emitted by the Commander autotapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignedTap {
    pub source_index: usize,
    pub source_id: String,
    pub source_name: String,
    pub produced: ManaColor,
    pub life_cost: u32,
    pub sacrifice: bool,
    pub forced: bool,
    pub penalty_score: i64,
}

/// Ranked alternative payment preview returned by [`solve_commander_autotap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedPaymentOption {
    pub rank: u16,
    pub status: CommanderAutotapStatus,
    pub assigned_taps: Vec<AssignedTap>,
    pub floating_spent: ManaPool,
    pub floating_remainder: ManaPool,
    pub total_life_cost: u32,
    pub phyrexian_life_paid: u32,
    pub treasure_sacrifices: u32,
    pub preserved_hold_ups: Vec<String>,
    pub broken_hold_ups: Vec<String>,
    pub colors_left_open: Vec<ManaColor>,
    pub starved_colors: Vec<ManaColor>,
    pub warnings: Vec<RankedWarningBadge>,
    pub total_penalty_score: i64,
    pub option_digest: u64,
}

/// Complete deterministic result from [`solve_commander_autotap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderAutotapPlan {
    pub status: CommanderAutotapStatus,
    pub primary: RankedPaymentOption,
    pub alternatives: Vec<RankedPaymentOption>,
    pub digest_fnv1a64: u64,
}

impl CommanderAutotapPlan {
    /// Computes the canonical FNV-1a 64-bit digest with `digest_fnv1a64` zeroed.
    pub fn compute_digest(&self) -> Result<u64, AutoTapError> {
        let mut copy = self.clone();
        copy.digest_fnv1a64 = 0;
        Ok(json_digest(&copy)?)
    }

    /// Seals `digest_fnv1a64` in place.
    pub fn seal_digest(&mut self) -> Result<(), AutoTapError> {
        self.digest_fnv1a64 = self.compute_digest()?;
        Ok(())
    }
}

/// Atomic single-source bitmask claim helper (used by the formal Kani proofs).
///
/// Returns `None` if `source_idx % 8` is already claimed in `claimed_mask`;
/// otherwise returns the updated mask with that bit set.
#[must_use]
pub const fn try_claim_source_bitmask(claimed_mask: u8, source_idx: u8) -> Option<u8> {
    let bit = 1u8 << (source_idx % 8);
    if (claimed_mask & bit) != 0 {
        None
    } else {
        Some(claimed_mask | bit)
    }
}

/// Checks whether tapping `count` sources stays within `available`.
#[must_use]
pub const fn within_available_mana(tapped_count: u8, available: u8) -> bool {
    tapped_count <= available
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaymentRequirement {
    Colorless,
    Colored(ManaColor),
    Phyrexian(ManaColor),
    Hybrid(ManaColor, ManaColor),
    Twobrid(ManaColor),
    Generic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TapChoice {
    Source {
        source_index: usize,
        produced: ManaColor,
    },
    Floating(ManaColor),
    PhyrexianLife(ManaColor),
}

#[derive(Debug, Clone)]
struct CandidateSolution {
    choices: Vec<TapChoice>,
    twobrid_generic_overpays: Vec<ManaColor>,
    hybrid_branches: Vec<(ManaColor, ManaColor)>,
}

/// Solves a Commander autotap request with multi-color starvation avoidance,
/// hold-up interaction reservation, manual pin/lock overrides, and ranked
/// cost-warning preview alternatives.
#[must_use]
pub fn solve_commander_autotap(request: &CommanderAutotapRequest) -> CommanderAutotapPlan {
    // 1. Validate manual lock conflicts and ineligible forced taps up front.
    let mut lock_warnings = Vec::new();
    let mut forced_indices = BTreeSet::new();

    for id in &request.force_tap_ids {
        if request.force_hold_ids.contains(id) {
            lock_warnings.push(RankedWarningBadge {
                severity: PreviewWarningSeverity::Critical,
                kind: PreviewWarningKind::ManualLockConflict {
                    source_id: id.clone(),
                },
                message: format!("source '{id}' is both ForceTap and ForceHold"),
            });
            continue;
        }
        match request.sources.iter().position(|s| s.id == *id) {
            Some(idx) if request.sources[idx].is_eligible() => {
                forced_indices.insert(idx);
            }
            Some(_) => {
                lock_warnings.push(RankedWarningBadge {
                    severity: PreviewWarningSeverity::Critical,
                    kind: PreviewWarningKind::ManualLockConflict {
                        source_id: id.clone(),
                    },
                    message: format!("ForceTap source '{id}' is tapped or ineligible"),
                });
            }
            None => {
                lock_warnings.push(RankedWarningBadge {
                    severity: PreviewWarningSeverity::Critical,
                    kind: PreviewWarningKind::ManualLockConflict {
                        source_id: id.clone(),
                    },
                    message: format!("ForceTap source '{id}' does not exist on battlefield"),
                });
            }
        }
    }

    if !lock_warnings.is_empty() {
        let primary = RankedPaymentOption {
            rank: 1,
            status: CommanderAutotapStatus::LockConflict,
            assigned_taps: Vec::new(),
            floating_spent: ManaPool::empty(),
            floating_remainder: request.floating,
            total_life_cost: 0,
            phyrexian_life_paid: 0,
            treasure_sacrifices: 0,
            preserved_hold_ups: Vec::new(),
            broken_hold_ups: request
                .hold_up_reservations
                .iter()
                .map(|r| r.label.clone())
                .collect(),
            colors_left_open: available_colors(
                &request.sources,
                &request.force_hold_ids,
                &[],
                &request.floating,
            ),
            starved_colors: Vec::new(),
            warnings: lock_warnings,
            total_penalty_score: i64::MAX / 4,
            option_digest: 0,
        };
        let mut plan = CommanderAutotapPlan {
            status: CommanderAutotapStatus::LockConflict,
            primary,
            alternatives: Vec::new(),
            digest_fnv1a64: 0,
        };
        let _ = plan.seal_digest();
        return plan;
    }

    // 2. Determine colors available BEFORE tapping for starvation tracking.
    let pre_open_colors = available_colors(
        &request.sources,
        &request.force_hold_ids,
        &vec![false; request.sources.len()],
        &request.floating,
    );

    // 3. Build eligible indices (excluding ForceHold and ineligible sources).
    let eligible_indices: Vec<usize> = request
        .sources
        .iter()
        .enumerate()
        .filter(|(_, src)| src.is_eligible() && !request.force_hold_ids.contains(&src.id))
        .map(|(idx, _)| idx)
        .collect();

    // Sort hold-up reservations by descending priority then label for determinism.
    let mut ordered_hold_ups = request.hold_up_reservations.clone();
    ordered_hold_ups.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| a.label.cmp(&b.label))
    });

    // 4. Expand primary cost into atomic requirements with strict upper bound.
    let Some(base_requirements) = try_expand_cost(&request.primary_cost, request.x_value) else {
        return unpayable_plan(
            request,
            pre_open_colors,
            &ordered_hold_ups,
            "cost expansion exceeds solver limit",
        );
    };

    // 5. Enumerate distinct candidate payment solutions across:
    //    - 2-brid branches (try colored first, then generic overpay)
    //    - hybrid branches (try both colors)
    //    - source assignments honoring forced_indices
    //    - hold-up preservation scoring
    let mut ranked_options: Vec<RankedPaymentOption> = Vec::new();
    let mut seen_digests: BTreeSet<u64> = BTreeSet::new();

    let max_variants = request.max_alternatives.clamp(1, 8);
    let mut candidates = Vec::new();

    // Try with all twobrid as colored first, then explore generic fallback branches.
    let mut budget = MAX_SOLVER_NODES;
    collect_solutions(
        request,
        &eligible_indices,
        &forced_indices,
        &base_requirements,
        0,
        max_variants.saturating_mul(6).min(24),
        &mut budget,
        &mut candidates,
    );

    for candidate in candidates {
        if let Some(option) = evaluate_candidate(
            request,
            &eligible_indices,
            &forced_indices,
            &pre_open_colors,
            &ordered_hold_ups,
            &candidate,
        ) && seen_digests.insert(option.option_digest)
        {
            ranked_options.push(option);
        }
    }

    if ranked_options.is_empty() {
        return unpayable_plan(
            request,
            pre_open_colors,
            &ordered_hold_ups,
            "insufficient eligible mana (respecting ForceHold/ForceTap) to pay cost",
        );
    }

    // Rank: status best -> most hold-ups preserved -> lowest life -> fewest treasures ->
    //       fewest starved colors -> lowest penalty -> deterministic digest.
    ranked_options.sort_by(|a, b| {
        status_rank(a.status)
            .cmp(&status_rank(b.status))
            .then_with(|| b.preserved_hold_ups.len().cmp(&a.preserved_hold_ups.len()))
            .then_with(|| a.total_life_cost.cmp(&b.total_life_cost))
            .then_with(|| a.treasure_sacrifices.cmp(&b.treasure_sacrifices))
            .then_with(|| a.starved_colors.len().cmp(&b.starved_colors.len()))
            .then_with(|| a.total_penalty_score.cmp(&b.total_penalty_score))
            .then_with(|| a.option_digest.cmp(&b.option_digest))
    });

    ranked_options.truncate(max_variants);
    for (idx, opt) in ranked_options.iter_mut().enumerate() {
        opt.rank = (idx as u16).saturating_add(1);
    }

    let primary = ranked_options.remove(0);
    let mut plan = CommanderAutotapPlan {
        status: primary.status,
        primary,
        alternatives: ranked_options,
        digest_fnv1a64: 0,
    };
    let _ = plan.seal_digest();
    plan
}

const fn status_rank(status: CommanderAutotapStatus) -> u8 {
    match status {
        CommanderAutotapStatus::OptimalWithHoldUps => 0,
        CommanderAutotapStatus::PaidWithBrokenHoldUps => 1,
        CommanderAutotapStatus::LockConflict => 2,
        CommanderAutotapStatus::Unpayable => 3,
    }
}

/// Maximum number of atomic payment requirements expanded from a single cost
/// to prevent OOM panics on adversarial `Generic(u32::MAX)` or `X` values.
const MAX_EXPANDED_REQUIREMENTS: usize = 256;

fn unpayable_plan(
    request: &CommanderAutotapRequest,
    pre_open_colors: Vec<ManaColor>,
    ordered_hold_ups: &[HoldUpReservation],
    message: &str,
) -> CommanderAutotapPlan {
    let primary = RankedPaymentOption {
        rank: 1,
        status: CommanderAutotapStatus::Unpayable,
        assigned_taps: Vec::new(),
        floating_spent: ManaPool::empty(),
        floating_remainder: request.floating,
        total_life_cost: 0,
        phyrexian_life_paid: 0,
        treasure_sacrifices: 0,
        preserved_hold_ups: Vec::new(),
        broken_hold_ups: ordered_hold_ups.iter().map(|r| r.label.clone()).collect(),
        colors_left_open: pre_open_colors,
        starved_colors: Vec::new(),
        warnings: vec![RankedWarningBadge {
            severity: PreviewWarningSeverity::Critical,
            kind: PreviewWarningKind::HoldUpBroken {
                label: "primary_cost_unpayable".to_string(),
            },
            message: message.to_string(),
        }],
        total_penalty_score: i64::MAX / 4,
        option_digest: 0,
    };
    let mut plan = CommanderAutotapPlan {
        status: CommanderAutotapStatus::Unpayable,
        primary,
        alternatives: Vec::new(),
        digest_fnv1a64: 0,
    };
    let _ = plan.seal_digest();
    plan
}

fn try_expand_cost(cost: &CommanderManaCost, x_value: u32) -> Option<Vec<PaymentRequirement>> {
    let mut out = Vec::new();
    for atom in &cost.atoms {
        match *atom {
            CommanderManaAtom::Standard(ManaSymbol::Colorless(n)) => {
                let add = usize::try_from(n).ok()?;
                if out.len().checked_add(add)? > MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                for _ in 0..add {
                    out.push(PaymentRequirement::Colorless);
                }
            }
            CommanderManaAtom::Standard(ManaSymbol::Colored(ManaColor::C)) => {
                if out.len() >= MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                out.push(PaymentRequirement::Colorless);
            }
            CommanderManaAtom::Standard(ManaSymbol::Colored(c)) => {
                if out.len() >= MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                out.push(PaymentRequirement::Colored(c));
            }
            CommanderManaAtom::Standard(ManaSymbol::Phyrexian(c)) => {
                if out.len() >= MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                out.push(PaymentRequirement::Phyrexian(c));
            }
            CommanderManaAtom::Standard(ManaSymbol::Hybrid(a, b)) => {
                if out.len() >= MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                out.push(PaymentRequirement::Hybrid(a, b));
            }
            CommanderManaAtom::Standard(ManaSymbol::Generic(n)) => {
                let add = usize::try_from(n).ok()?;
                if out.len().checked_add(add)? > MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                for _ in 0..add {
                    out.push(PaymentRequirement::Generic);
                }
            }
            CommanderManaAtom::Standard(ManaSymbol::X(count)) => {
                let total_x = count.checked_mul(x_value)?;
                let add = usize::try_from(total_x).ok()?;
                if out.len().checked_add(add)? > MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                for _ in 0..add {
                    out.push(PaymentRequirement::Generic);
                }
            }
            CommanderManaAtom::Twobrid(c) => {
                if out.len() >= MAX_EXPANDED_REQUIREMENTS {
                    return None;
                }
                out.push(PaymentRequirement::Twobrid(c));
            }
        }
    }

    // Order most-constrained symbols first to minimize starvation and search branching.
    out.sort_by_key(|req| match req {
        PaymentRequirement::Colorless => 0,
        PaymentRequirement::Colored(_) => 1,
        PaymentRequirement::Phyrexian(_) => 2,
        PaymentRequirement::Twobrid(_) => 3,
        PaymentRequirement::Hybrid(_, _) => 4,
        PaymentRequirement::Generic => 5,
    });
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn collect_solutions(
    request: &CommanderAutotapRequest,
    eligible_indices: &[usize],
    forced_indices: &BTreeSet<usize>,
    reqs: &[PaymentRequirement],
    idx: usize,
    target_solutions: usize,
    budget: &mut usize,
    out: &mut Vec<CandidateSolution>,
) {
    let mut used = vec![false; request.sources.len()];
    let mut choices = Vec::with_capacity(reqs.len() + forced_indices.len());
    let mut twobrid_overpays = Vec::new();
    let mut hybrid_branches = Vec::new();
    let mut floating = request.floating;

    search_recursive(
        request,
        eligible_indices,
        forced_indices,
        reqs,
        idx,
        request.available_life,
        &mut floating,
        &mut used,
        &mut choices,
        &mut twobrid_overpays,
        &mut hybrid_branches,
        target_solutions,
        budget,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn search_recursive(
    request: &CommanderAutotapRequest,
    eligible_indices: &[usize],
    forced_indices: &BTreeSet<usize>,
    reqs: &[PaymentRequirement],
    req_idx: usize,
    life_remaining: u32,
    floating: &mut ManaPool,
    used: &mut [bool],
    choices: &mut Vec<TapChoice>,
    twobrid_overpays: &mut Vec<ManaColor>,
    hybrid_branches: &mut Vec<(ManaColor, ManaColor)>,
    target_solutions: usize,
    budget: &mut usize,
    out: &mut Vec<CandidateSolution>,
) {
    if out.len() >= target_solutions || *budget == 0 {
        return;
    }
    *budget -= 1;

    if req_idx >= reqs.len() {
        // Ensure all ForceTap sources were included in the solution.
        if forced_indices.iter().any(|&fidx| !used[fidx]) {
            return;
        }
        out.push(CandidateSolution {
            choices: choices.clone(),
            twobrid_generic_overpays: twobrid_overpays.clone(),
            hybrid_branches: hybrid_branches.clone(),
        });
        return;
    }

    let req = reqs[req_idx];
    let forced_remaining = forced_indices.iter().filter(|&&f| !used[f]).count();
    let reqs_remaining = reqs.len() - req_idx;
    if forced_remaining > reqs_remaining {
        return;
    }

    match req {
        PaymentRequirement::Colorless => {
            try_color_options(
                ManaColor::C,
                request,
                eligible_indices,
                forced_indices,
                reqs,
                req_idx,
                life_remaining,
                floating,
                used,
                choices,
                twobrid_overpays,
                hybrid_branches,
                target_solutions,
                budget,
                out,
            );
        }
        PaymentRequirement::Colored(color) => {
            try_color_options(
                color,
                request,
                eligible_indices,
                forced_indices,
                reqs,
                req_idx,
                life_remaining,
                floating,
                used,
                choices,
                twobrid_overpays,
                hybrid_branches,
                target_solutions,
                budget,
                out,
            );
        }
        PaymentRequirement::Phyrexian(color) => {
            // Try mana first, then 2 life if allowed.
            try_color_options(
                color,
                request,
                eligible_indices,
                forced_indices,
                reqs,
                req_idx,
                life_remaining,
                floating,
                used,
                choices,
                twobrid_overpays,
                hybrid_branches,
                target_solutions,
                budget,
                out,
            );
            if request.allow_phyrexian_life && life_remaining >= PHYREXIAN_LIFE_COST {
                choices.push(TapChoice::PhyrexianLife(color));
                search_recursive(
                    request,
                    eligible_indices,
                    forced_indices,
                    reqs,
                    req_idx + 1,
                    life_remaining - PHYREXIAN_LIFE_COST,
                    floating,
                    used,
                    choices,
                    twobrid_overpays,
                    hybrid_branches,
                    target_solutions,
                    budget,
                    out,
                );
                choices.pop();
            }
        }
        PaymentRequirement::Hybrid(a, b) => {
            let pairs = if a == b {
                vec![(a, b)]
            } else {
                vec![(a, b), (b, a)]
            };
            for (chosen, other) in pairs {
                hybrid_branches.push((chosen, other));
                try_color_options(
                    chosen,
                    request,
                    eligible_indices,
                    forced_indices,
                    reqs,
                    req_idx,
                    life_remaining,
                    floating,
                    used,
                    choices,
                    twobrid_overpays,
                    hybrid_branches,
                    target_solutions,
                    budget,
                    out,
                );
                hybrid_branches.pop();
            }
        }
        PaymentRequirement::Twobrid(color) => {
            // Branch 1: pay with 1 mana of `color`.
            try_color_options(
                color,
                request,
                eligible_indices,
                forced_indices,
                reqs,
                req_idx,
                life_remaining,
                floating,
                used,
                choices,
                twobrid_overpays,
                hybrid_branches,
                target_solutions,
                budget,
                out,
            );
            // Branch 2: pay with 2 generic mana.
            let mut expanded: Vec<PaymentRequirement> = Vec::with_capacity(reqs.len() + 1);
            expanded.extend_from_slice(&reqs[..req_idx]);
            expanded.push(PaymentRequirement::Generic);
            expanded.push(PaymentRequirement::Generic);
            expanded.extend_from_slice(&reqs[req_idx + 1..]);
            twobrid_overpays.push(color);
            search_recursive(
                request,
                eligible_indices,
                forced_indices,
                &expanded,
                req_idx,
                life_remaining,
                floating,
                used,
                choices,
                twobrid_overpays,
                hybrid_branches,
                target_solutions,
                budget,
                out,
            );
            twobrid_overpays.pop();
        }
        PaymentRequirement::Generic => {
            // Floating colorless or lowest-flexibility color first.
            for color in [
                ManaColor::C,
                ManaColor::W,
                ManaColor::U,
                ManaColor::B,
                ManaColor::R,
                ManaColor::G,
            ] {
                if floating.try_spend(color, 1) {
                    choices.push(TapChoice::Floating(color));
                    search_recursive(
                        request,
                        eligible_indices,
                        forced_indices,
                        reqs,
                        req_idx + 1,
                        life_remaining,
                        floating,
                        used,
                        choices,
                        twobrid_overpays,
                        hybrid_branches,
                        target_solutions,
                        budget,
                        out,
                    );
                    choices.pop();
                    floating.add(color, 1);
                }
            }

            // Rank candidate sources (ForceTap first, then lowest base penalty).
            let mut candidates: Vec<(i64, usize, ManaColor)> = Vec::new();
            for &sidx in eligible_indices {
                if used[sidx] {
                    continue;
                }
                let src = &request.sources[sidx];
                let Some(&produced) = src.produces.first() else {
                    continue;
                };
                let forced_bonus = if forced_indices.contains(&sidx) {
                    -100_000_i64
                } else {
                    0
                };
                candidates.push((
                    base_source_penalty(src).saturating_add(forced_bonus),
                    sidx,
                    produced,
                ));
            }
            candidates.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| request.sources[a.1].id.cmp(&request.sources[b.1].id))
            });

            // Explore up to top 4 generic candidates to keep branching bounded.
            for (_, sidx, produced) in candidates.into_iter().take(4) {
                let src = &request.sources[sidx];
                if src.life_cost > life_remaining && src.life_cost > 0 {
                    continue;
                }
                used[sidx] = true;
                choices.push(TapChoice::Source {
                    source_index: sidx,
                    produced,
                });
                search_recursive(
                    request,
                    eligible_indices,
                    forced_indices,
                    reqs,
                    req_idx + 1,
                    life_remaining.saturating_sub(src.life_cost),
                    floating,
                    used,
                    choices,
                    twobrid_overpays,
                    hybrid_branches,
                    target_solutions,
                    budget,
                    out,
                );
                choices.pop();
                used[sidx] = false;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn try_color_options(
    color: ManaColor,
    request: &CommanderAutotapRequest,
    eligible_indices: &[usize],
    forced_indices: &BTreeSet<usize>,
    reqs: &[PaymentRequirement],
    req_idx: usize,
    life_remaining: u32,
    floating: &mut ManaPool,
    used: &mut [bool],
    choices: &mut Vec<TapChoice>,
    twobrid_overpays: &mut Vec<ManaColor>,
    hybrid_branches: &mut Vec<(ManaColor, ManaColor)>,
    target_solutions: usize,
    budget: &mut usize,
    out: &mut Vec<CandidateSolution>,
) {
    if floating.try_spend(color, 1) {
        choices.push(TapChoice::Floating(color));
        search_recursive(
            request,
            eligible_indices,
            forced_indices,
            reqs,
            req_idx + 1,
            life_remaining,
            floating,
            used,
            choices,
            twobrid_overpays,
            hybrid_branches,
            target_solutions,
            budget,
            out,
        );
        choices.pop();
        floating.add(color, 1);
    }

    let mut candidates: Vec<(i64, usize)> = Vec::new();
    for &sidx in eligible_indices {
        if used[sidx] {
            continue;
        }
        let src = &request.sources[sidx];
        if !src.can_produce(color) {
            continue;
        }
        let forced_bonus = if forced_indices.contains(&sidx) {
            -100_000_i64
        } else {
            0
        };
        candidates.push((base_source_penalty(src).saturating_add(forced_bonus), sidx));
    }
    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| request.sources[a.1].id.cmp(&request.sources[b.1].id))
    });

    for (_, sidx) in candidates.into_iter().take(4) {
        let src = &request.sources[sidx];
        if src.life_cost > life_remaining && src.life_cost > 0 {
            continue;
        }
        used[sidx] = true;
        choices.push(TapChoice::Source {
            source_index: sidx,
            produced: color,
        });
        search_recursive(
            request,
            eligible_indices,
            forced_indices,
            reqs,
            req_idx + 1,
            life_remaining.saturating_sub(src.life_cost),
            floating,
            used,
            choices,
            twobrid_overpays,
            hybrid_branches,
            target_solutions,
            budget,
            out,
        );
        choices.pop();
        used[sidx] = false;
    }
}

fn base_source_penalty(source: &ManaSource) -> i64 {
    let mut penalty = if source.is_basic() && !source.is_dual_or_multi() {
        PENALTY_BASIC
    } else if source.is_dual_or_multi() {
        PENALTY_DUAL_MULTI
    } else {
        PENALTY_NON_BASIC_SINGLE
    };
    if source.produces.len() > 1 {
        penalty = penalty.saturating_add(
            ((source.produces.len() - 1) as i64).saturating_mul(PENALTY_EXTRA_COLOR),
        );
    }
    if source.is_utility() {
        penalty = penalty.saturating_add(PENALTY_UTILITY);
    }
    if source.has_activated_ability() {
        penalty = penalty.saturating_add(PENALTY_ACTIVATED_ABILITY);
    }
    if source.is_creature() {
        penalty = penalty.saturating_add(PENALTY_CREATURE);
    }
    if source.life_cost > 0 {
        penalty = penalty
            .saturating_add(i64::from(source.life_cost).saturating_mul(PENALTY_LIFE_PER_POINT));
    }
    if source.requires_sacrifice() {
        penalty = penalty.saturating_add(PENALTY_SACRIFICE);
    }
    penalty.saturating_sub(i64::from(source.priority_override).saturating_mul(1_000))
}

fn evaluate_candidate(
    request: &CommanderAutotapRequest,
    eligible_indices: &[usize],
    forced_indices: &BTreeSet<usize>,
    pre_open_colors: &[ManaColor],
    ordered_hold_ups: &[HoldUpReservation],
    candidate: &CandidateSolution,
) -> Option<RankedPaymentOption> {
    let mut used = vec![false; request.sources.len()];
    let mut floating_spent = ManaPool::empty();
    let mut floating_remainder = request.floating;
    let mut assigned_taps = Vec::new();
    let mut total_life_cost: u32 = 0;
    let mut phyrexian_life_paid: u32 = 0;
    let mut treasure_sacrifices: u32 = 0;
    let mut total_penalty_score: i64 = 0;
    let mut warnings = Vec::new();

    for choice in &candidate.choices {
        match *choice {
            TapChoice::Floating(color) => {
                if !floating_remainder.try_spend(color, 1) {
                    return None;
                }
                floating_spent.add(color, 1);
            }
            TapChoice::PhyrexianLife(color) => {
                phyrexian_life_paid = phyrexian_life_paid.saturating_add(PHYREXIAN_LIFE_COST);
                total_life_cost = total_life_cost.saturating_add(PHYREXIAN_LIFE_COST);
                total_penalty_score = total_penalty_score
                    .saturating_add(i64::from(PHYREXIAN_LIFE_COST) * PENALTY_LIFE_PER_POINT);
                warnings.push(RankedWarningBadge {
                    severity: PreviewWarningSeverity::Warning,
                    kind: PreviewWarningKind::PhyrexianLifeCost {
                        color,
                        life_cost: PHYREXIAN_LIFE_COST,
                    },
                    message: format!("paying {{{color}/P}} with {PHYREXIAN_LIFE_COST} life"),
                });
            }
            TapChoice::Source {
                source_index,
                produced,
            } => {
                if used[source_index] {
                    return None; // Defensive guard: never double-tap a source.
                }
                used[source_index] = true;
                let src = &request.sources[source_index];
                let penalty = base_source_penalty(src);
                total_penalty_score = total_penalty_score.saturating_add(penalty);
                total_life_cost = total_life_cost.saturating_add(src.life_cost);
                if src.requires_sacrifice() {
                    treasure_sacrifices = treasure_sacrifices.saturating_add(1);
                    warnings.push(RankedWarningBadge {
                        severity: PreviewWarningSeverity::Warning,
                        kind: PreviewWarningKind::TreasureSacrificed {
                            source_id: src.id.clone(),
                        },
                        message: format!("sacrifices '{}' for {produced} mana", src.name),
                    });
                }
                if src.life_cost > 0 {
                    warnings.push(RankedWarningBadge {
                        severity: PreviewWarningSeverity::Warning,
                        kind: PreviewWarningKind::PainLandLifeCost {
                            source_id: src.id.clone(),
                            life_cost: src.life_cost,
                        },
                        message: format!("pays {} life via '{}'", src.life_cost, src.name),
                    });
                }
                assigned_taps.push(AssignedTap {
                    source_index,
                    source_id: src.id.clone(),
                    source_name: src.name.clone(),
                    produced,
                    life_cost: src.life_cost,
                    sacrifice: src.requires_sacrifice(),
                    forced: forced_indices.contains(&source_index),
                    penalty_score: penalty,
                });
            }
        }
    }

    // Deterministic tap display order by source_id.
    assigned_taps.sort_by(|a, b| a.source_id.cmp(&b.source_id));

    for &color in &candidate.twobrid_generic_overpays {
        total_penalty_score = total_penalty_score.saturating_add(PENALTY_TWOBRID_GENERIC_OVERPAY);
        warnings.push(RankedWarningBadge {
            severity: PreviewWarningSeverity::Caution,
            kind: PreviewWarningKind::TwobridGenericOverpay { color },
            message: format!("paid {{2/{color}}} with 2 generic mana instead of {{{color}}}"),
        });
    }

    for &(chosen, other) in &candidate.hybrid_branches {
        warnings.push(RankedWarningBadge {
            severity: PreviewWarningSeverity::Info,
            kind: PreviewWarningKind::HybridBranchUsed { chosen, other },
            message: format!("paid {{{chosen}/{other}}} using {{{chosen}}}"),
        });
    }

    // Evaluate colors left open and starvation.
    let colors_left_open = available_colors(
        &request.sources,
        &request.force_hold_ids,
        &used,
        &floating_remainder,
    );
    let mut starved_colors = Vec::new();
    for &color in pre_open_colors {
        if !colors_left_open.contains(&color) {
            starved_colors.push(color);
            total_penalty_score = total_penalty_score.saturating_add(PENALTY_STARVED_COLOR);
            warnings.push(RankedWarningBadge {
                severity: PreviewWarningSeverity::Caution,
                kind: PreviewWarningKind::ManaTypeStarved { color },
                message: format!("no {color} mana sources remain open after this cast"),
            });
        }
    }

    // Evaluate hold-up reservation feasibility using remaining untapped sources, floating mana, and life.
    let mut hold_used = used.clone();
    let mut hold_floating = floating_remainder;
    let mut hold_life_remaining = request.available_life.saturating_sub(total_life_cost);
    let mut preserved_hold_ups = Vec::new();
    let mut broken_hold_ups = Vec::new();

    for res in ordered_hold_ups {
        let can_hold = try_expand_cost(&res.cost, 0).is_some_and(|reqs| {
            can_reserve_hold_up(
                request,
                eligible_indices,
                &reqs,
                &mut hold_floating,
                &mut hold_used,
                &mut hold_life_remaining,
            )
        });
        if can_hold {
            preserved_hold_ups.push(res.label.clone());
        } else {
            broken_hold_ups.push(res.label.clone());
            total_penalty_score = total_penalty_score
                .saturating_add(PENALTY_BROKEN_HOLD_UP_BASE + i64::from(res.priority) * 10);
            warnings.push(RankedWarningBadge {
                severity: PreviewWarningSeverity::Warning,
                kind: PreviewWarningKind::HoldUpBroken {
                    label: res.label.clone(),
                },
                message: format!("breaks hold-up reservation '{}'", res.label),
            });
        }
    }

    let remaining_life = request.available_life.saturating_sub(total_life_cost);
    if total_life_cost > 0 && remaining_life <= LOW_LIFE_THRESHOLD {
        warnings.push(RankedWarningBadge {
            severity: PreviewWarningSeverity::Critical,
            kind: PreviewWarningKind::LowLifeAlert { remaining_life },
            message: format!("life drops to {remaining_life} after paying costs"),
        });
    }

    let status = if broken_hold_ups.is_empty() {
        CommanderAutotapStatus::OptimalWithHoldUps
    } else {
        CommanderAutotapStatus::PaidWithBrokenHoldUps
    };

    let mut opt = RankedPaymentOption {
        rank: 0,
        status,
        assigned_taps,
        floating_spent,
        floating_remainder,
        total_life_cost,
        phyrexian_life_paid,
        treasure_sacrifices,
        preserved_hold_ups,
        broken_hold_ups,
        colors_left_open,
        starved_colors,
        warnings,
        total_penalty_score,
        option_digest: 0,
    };
    let digest = json_digest(&opt).unwrap_or(0);
    opt.option_digest = digest;
    Some(opt)
}

fn can_reserve_hold_up(
    request: &CommanderAutotapRequest,
    eligible_indices: &[usize],
    reqs: &[PaymentRequirement],
    floating: &mut ManaPool,
    used: &mut [bool],
    life_remaining: &mut u32,
) -> bool {
    let mut trial_used = used.to_vec();
    let mut trial_floating = *floating;
    let mut budget = 128usize;
    if let Some(next_life) = hold_up_dfs(
        request,
        eligible_indices,
        reqs,
        0,
        *life_remaining,
        &mut trial_floating,
        &mut trial_used,
        &mut budget,
    ) {
        used.copy_from_slice(&trial_used);
        *floating = trial_floating;
        *life_remaining = next_life;
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn hold_up_dfs(
    request: &CommanderAutotapRequest,
    eligible_indices: &[usize],
    reqs: &[PaymentRequirement],
    idx: usize,
    life_remaining: u32,
    floating: &mut ManaPool,
    used: &mut [bool],
    budget: &mut usize,
) -> Option<u32> {
    if idx >= reqs.len() {
        return Some(life_remaining);
    }
    if *budget == 0 {
        return None;
    }
    *budget -= 1;

    match reqs[idx] {
        PaymentRequirement::Colorless => hold_up_try_color(
            ManaColor::C,
            request,
            eligible_indices,
            reqs,
            idx,
            life_remaining,
            floating,
            used,
            budget,
        ),
        PaymentRequirement::Colored(c) => hold_up_try_color(
            c,
            request,
            eligible_indices,
            reqs,
            idx,
            life_remaining,
            floating,
            used,
            budget,
        ),
        PaymentRequirement::Phyrexian(c) => {
            if let Some(rem) = hold_up_try_color(
                c,
                request,
                eligible_indices,
                reqs,
                idx,
                life_remaining,
                floating,
                used,
                budget,
            ) {
                return Some(rem);
            }
            if request.allow_phyrexian_life && life_remaining >= PHYREXIAN_LIFE_COST {
                hold_up_dfs(
                    request,
                    eligible_indices,
                    reqs,
                    idx + 1,
                    life_remaining - PHYREXIAN_LIFE_COST,
                    floating,
                    used,
                    budget,
                )
            } else {
                None
            }
        }
        PaymentRequirement::Hybrid(a, b) => hold_up_try_color(
            a,
            request,
            eligible_indices,
            reqs,
            idx,
            life_remaining,
            floating,
            used,
            budget,
        )
        .or_else(|| {
            hold_up_try_color(
                b,
                request,
                eligible_indices,
                reqs,
                idx,
                life_remaining,
                floating,
                used,
                budget,
            )
        }),
        PaymentRequirement::Twobrid(c) => {
            if let Some(rem) = hold_up_try_color(
                c,
                request,
                eligible_indices,
                reqs,
                idx,
                life_remaining,
                floating,
                used,
                budget,
            ) {
                return Some(rem);
            }
            let mut expanded = Vec::with_capacity(reqs.len() + 1);
            expanded.extend_from_slice(&reqs[..idx]);
            expanded.push(PaymentRequirement::Generic);
            expanded.push(PaymentRequirement::Generic);
            expanded.extend_from_slice(&reqs[idx + 1..]);
            hold_up_dfs(
                request,
                eligible_indices,
                &expanded,
                idx,
                life_remaining,
                floating,
                used,
                budget,
            )
        }
        PaymentRequirement::Generic => {
            for color in ManaColor::ALL {
                if floating.try_spend(color, 1) {
                    if let Some(rem) = hold_up_dfs(
                        request,
                        eligible_indices,
                        reqs,
                        idx + 1,
                        life_remaining,
                        floating,
                        used,
                        budget,
                    ) {
                        return Some(rem);
                    }
                    floating.add(color, 1);
                }
            }
            for &sidx in eligible_indices {
                let src = &request.sources[sidx];
                if used[sidx] || (src.life_cost > 0 && src.life_cost > life_remaining) {
                    continue;
                }
                used[sidx] = true;
                if let Some(rem) = hold_up_dfs(
                    request,
                    eligible_indices,
                    reqs,
                    idx + 1,
                    life_remaining.saturating_sub(src.life_cost),
                    floating,
                    used,
                    budget,
                ) {
                    return Some(rem);
                }
                used[sidx] = false;
            }
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn hold_up_try_color(
    color: ManaColor,
    request: &CommanderAutotapRequest,
    eligible_indices: &[usize],
    reqs: &[PaymentRequirement],
    idx: usize,
    life_remaining: u32,
    floating: &mut ManaPool,
    used: &mut [bool],
    budget: &mut usize,
) -> Option<u32> {
    if floating.try_spend(color, 1) {
        if let Some(rem) = hold_up_dfs(
            request,
            eligible_indices,
            reqs,
            idx + 1,
            life_remaining,
            floating,
            used,
            budget,
        ) {
            return Some(rem);
        }
        floating.add(color, 1);
    }
    for &sidx in eligible_indices {
        let src = &request.sources[sidx];
        if used[sidx]
            || !src.can_produce(color)
            || (src.life_cost > 0 && src.life_cost > life_remaining)
        {
            continue;
        }
        used[sidx] = true;
        if let Some(rem) = hold_up_dfs(
            request,
            eligible_indices,
            reqs,
            idx + 1,
            life_remaining.saturating_sub(src.life_cost),
            floating,
            used,
            budget,
        ) {
            return Some(rem);
        }
        used[sidx] = false;
    }
    None
}

fn available_colors(
    sources: &[ManaSource],
    force_hold_ids: &BTreeSet<String>,
    used: &[bool],
    floating: &ManaPool,
) -> Vec<ManaColor> {
    let mut open = [false; 6];
    for color in ManaColor::ALL {
        if floating.get(color) > 0 {
            open[color.index()] = true;
        }
    }
    for (idx, src) in sources.iter().enumerate() {
        if used.get(idx).copied().unwrap_or(false)
            || !src.is_eligible()
            || force_hold_ids.contains(&src.id)
        {
            continue;
        }
        for &c in &src.produces {
            open[c.index()] = true;
        }
    }
    ManaColor::ALL
        .into_iter()
        .filter(|&c| open[c.index()])
        .collect()
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): claiming a source bitmask NEVER double-taps an
    /// already-claimed source and monotonically increases claimed count by 1.
    #[kani::proof]
    fn kani_never_double_tap_source() {
        let claimed_mask: u8 = kani::any();
        let source_idx: u8 = kani::any();
        let bit = 1u8 << (source_idx % 8);
        let result = try_claim_source_bitmask(claimed_mask, source_idx);

        if (claimed_mask & bit) != 0 {
            assert!(result.is_none());
        } else {
            let next = result.expect("unclaimed bit must succeed");
            assert_eq!(next & claimed_mask, claimed_mask);
            assert_eq!(next & bit, bit);
            assert_eq!(next.count_ones(), claimed_mask.count_ones() + 1);
        }
    }

    /// Harness 2 (zero-escape): sequential source claims bounded by available
    /// mana NEVER exceed `available` (and reject once saturated).
    #[kani::proof]
    fn kani_never_exceed_available_mana() {
        let available: u8 = kani::any::<u8>() % 9; // 0..=8
        let mut tapped_mask: u8 = 0;
        let mut tapped_count: u8 = 0;

        for _ in 0..4 {
            let req: u8 = kani::any();
            if tapped_count < available {
                if let Some(next_mask) = try_claim_source_bitmask(tapped_mask, req) {
                    tapped_mask = next_mask;
                    tapped_count = tapped_count.saturating_add(1);
                }
            }
            assert!(within_available_mana(tapped_count, available));
        }

        assert!(tapped_count <= available);
    }
}
