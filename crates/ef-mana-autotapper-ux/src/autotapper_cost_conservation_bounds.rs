//! Exact mana cost satisfaction, minimal-tap priority solver (basic/colorless
//! before dual/pain/utility lands), non-double-tap bitmask enforcement, and
//! Commander tax (`{2} * prior_casts`) conservation bounds.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `crate::digest::fnv1a_64`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::digest::fnv1a_64;

/// Additional generic mana tax per previous Commander cast (`CR 903.8`).
pub const COMMANDER_TAX_PER_CAST: u16 = 2;

/// Bounded maximum prior Commander casts modeled by pure tax helpers.
pub const MAX_COMMANDER_CASTS: u8 = 32;

/// Maximum mana sources tracked by the `u32` non-double-tap bitmask solver.
pub const MAX_SOLVER_SOURCES: usize = 32;

/// Bitmask constants for WUBRG + explicit colorless (`C`) mana production.
pub const COLOR_BIT_W: u8 = 1 << 0;
pub const COLOR_BIT_U: u8 = 1 << 1;
pub const COLOR_BIT_B: u8 = 1 << 2;
pub const COLOR_BIT_R: u8 = 1 << 3;
pub const COLOR_BIT_G: u8 = 1 << 4;
pub const COLOR_BIT_C: u8 = 1 << 5;

/// Land/source tap preference rank (lower rank is tapped first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourcePriorityKind {
    /// Basic lands and pure colorless mana rocks/lands (preferred first).
    BasicOrColorless = 10,
    /// Single-color non-basic lands.
    SingleNonBasic = 20,
    /// Multi-color dual/tri lands (preserved when basics suffice).
    DualLand = 40,
    /// Pain/life-cost lands.
    PainLand = 60,
    /// Utility lands with activated abilities (preserved longest).
    UtilityLand = 80,
}

impl SourcePriorityKind {
    /// Numeric priority penalty used to choose minimal-impact tap plans.
    #[must_use]
    pub const fn penalty(self) -> u32 {
        self as u32
    }
}

/// Compact deterministic mana source descriptor producing 1 mana when tapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactManaSource {
    pub source_id: u32,
    pub kind: SourcePriorityKind,
    pub color_mask: u8,
    pub tapped: bool,
}

/// Validation and solver failures for [`solve_minimal_autotap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum AutotapBoundsError {
    #[error("source count {count} exceeds bitmask cap {MAX_SOLVER_SOURCES}")]
    TooManySources { count: usize },
    #[error("duplicate source_id {source_id}")]
    DuplicateSourceId { source_id: u32 },
    #[error("insufficient mana to satisfy cost and Commander tax")]
    InsufficientMana,
}

/// Computes exact Commander tax `{2} * min(prior_casts, 32)` with zero overflow.
#[must_use]
pub const fn commander_tax_pure(prior_casts: u8) -> u16 {
    let capped = if prior_casts > MAX_COMMANDER_CASTS {
        MAX_COMMANDER_CASTS
    } else {
        prior_casts
    };
    (capped as u16) * COMMANDER_TAX_PER_CAST
}

/// Computes total mana required including explicit colorless, WUBRG pips,
/// base generic mana, and Commander tax (`{2} * prior_casts`).
#[must_use]
pub const fn total_cost_with_commander_tax_pure(
    base_generic: u16,
    colored_sum: u16,
    explicit_colorless: u16,
    prior_casts: u8,
) -> u16 {
    base_generic
        .saturating_add(colored_sum)
        .saturating_add(explicit_colorless)
        .saturating_add(commander_tax_pure(prior_casts))
}

/// Exact payment check: strictly rejects both under-payment and over-tapping.
#[must_use]
pub const fn is_exact_payment_pure(
    mana_paid: u16,
    base_generic: u16,
    colored_sum: u16,
    explicit_colorless: u16,
    prior_casts: u8,
) -> bool {
    mana_paid
        == total_cost_with_commander_tax_pure(
            base_generic,
            colored_sum,
            explicit_colorless,
            prior_casts,
        )
}

/// Claims a unique source slot bit (`0..32`), failing closed on out-of-bounds
/// or duplicate (double-tap) claims.
#[must_use]
pub const fn try_claim_source_slot_pure(claimed_mask: u32, slot: u8) -> Option<u32> {
    if slot >= (MAX_SOLVER_SOURCES as u8) {
        return None;
    }
    let bit = 1_u32 << slot;
    if (claimed_mask & bit) != 0 {
        return None;
    }
    Some(claimed_mask | bit)
}

/// Cost request solved by [`solve_minimal_autotap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimalAutotapRequest {
    /// Required colored pips `[W, U, B, R, G]`.
    pub color_req: [u16; 5],
    /// Required explicit colorless (`{C}`) mana.
    pub explicit_colorless: u16,
    /// Base generic mana cost (excluding Commander tax).
    pub base_generic: u16,
    /// Prior times this Commander was cast from the command zone.
    pub prior_commander_casts: u8,
}

/// Verified minimal-tap payment plan with exact conservation invariants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimalAutotapResult {
    pub tapped_source_ids: Vec<u32>,
    pub claimed_mask: u32,
    pub total_required: u16,
    pub commander_tax: u16,
    pub total_penalty: u32,
    pub digest_u64: u64,
}

fn color_sum(color_req: [u16; 5]) -> u16 {
    color_req[0]
        .saturating_add(color_req[1])
        .saturating_add(color_req[2])
        .saturating_add(color_req[3])
        .saturating_add(color_req[4])
}

/// Expands colored/explicit-colorless requirements into ordered pip bitmasks.
fn build_colored_pip_list(req: MinimalAutotapRequest) -> Vec<u8> {
    let mut pips = Vec::new();
    for (idx, &count) in req.color_req.iter().enumerate() {
        let bit = 1_u8 << (idx as u8);
        for _ in 0..count {
            pips.push(bit);
        }
    }
    pips.extend(core::iter::repeat_n(
        COLOR_BIT_C,
        usize::from(req.explicit_colorless),
    ));
    pips
}

/// Maximum recursive search nodes explored by [`find_best_colored_assignment`]
/// to prevent exponential backtracking hangs on dense multicolor manabases.
const MAX_MINIMAL_SOLVER_NODES: usize = 4_096;

/// Backtracking matcher that assigns distinct untapped sources to exact colored pips,
/// preferring lowest-penalty sources (`BasicOrColorless` < `SingleNonBasic` < `DualLand`
/// < `PainLand` < `UtilityLand`).
#[allow(clippy::too_many_arguments)]
fn find_best_colored_assignment(
    ordered: &[(usize, CompactManaSource)],
    pips: &[u8],
    pip_idx: usize,
    claimed_mask: u32,
    current_penalty: u32,
    current_slots: &mut Vec<usize>,
    remaining_nodes: &mut usize,
    best: &mut Option<(u32, u32, Vec<usize>)>,
) {
    if *remaining_nodes == 0 {
        return;
    }
    *remaining_nodes -= 1;

    if let Some((best_pen, _, _)) = best
        && current_penalty >= *best_pen
    {
        return;
    }
    if pip_idx == pips.len() {
        *best = Some((current_penalty, claimed_mask, current_slots.clone()));
        return;
    }
    let need_bit = pips[pip_idx];
    for &(slot_idx, src) in ordered {
        if (src.color_mask & need_bit) == 0 {
            continue;
        }
        let Some(next_mask) = try_claim_source_slot_pure(claimed_mask, slot_idx as u8) else {
            continue;
        };
        current_slots.push(slot_idx);
        find_best_colored_assignment(
            ordered,
            pips,
            pip_idx + 1,
            next_mask,
            current_penalty.saturating_add(src.kind.penalty()),
            current_slots,
            remaining_nodes,
            best,
        );
        let _ = current_slots.pop();
    }
}

/// Solves an exact, minimal-penalty, zero-over-tap, zero-double-tap mana payment.
///
/// # Errors
///
/// Fails closed if source count exceeds `32`, duplicate `source_id`s exist, or
/// available untapped mana cannot satisfy colored, colorless, generic, and tax costs.
pub fn solve_minimal_autotap(
    sources: &[CompactManaSource],
    req: MinimalAutotapRequest,
) -> Result<MinimalAutotapResult, AutotapBoundsError> {
    if sources.len() > MAX_SOLVER_SOURCES {
        return Err(AutotapBoundsError::TooManySources {
            count: sources.len(),
        });
    }
    let mut seen_ids = BTreeSet::new();
    let mut ordered: Vec<(usize, CompactManaSource)> = Vec::with_capacity(sources.len());
    for (idx, &src) in sources.iter().enumerate() {
        if !seen_ids.insert(src.source_id) {
            return Err(AutotapBoundsError::DuplicateSourceId {
                source_id: src.source_id,
            });
        }
        if !src.tapped && src.color_mask != 0 {
            ordered.push((idx, src));
        }
    }
    ordered.sort_by_key(|&(_, s)| (s.kind.penalty(), s.source_id));

    let colored_sum = color_sum(req.color_req);
    let commander_tax = commander_tax_pure(req.prior_commander_casts);
    let total_required = total_cost_with_commander_tax_pure(
        req.base_generic,
        colored_sum,
        req.explicit_colorless,
        req.prior_commander_casts,
    );
    let generic_required = req.base_generic.saturating_add(commander_tax);

    if ordered.len() < usize::from(total_required) {
        return Err(AutotapBoundsError::InsufficientMana);
    }

    let pips = build_colored_pip_list(req);
    let mut scratch = Vec::with_capacity(pips.len());
    let mut remaining_nodes = MAX_MINIMAL_SOLVER_NODES;
    let mut best: Option<(u32, u32, Vec<usize>)> = None;
    find_best_colored_assignment(
        &ordered,
        &pips,
        0,
        0,
        0,
        &mut scratch,
        &mut remaining_nodes,
        &mut best,
    );

    let Some((mut total_penalty, mut claimed_mask, mut chosen_slots)) = best else {
        return Err(AutotapBoundsError::InsufficientMana);
    };

    // Satisfy generic + Commander tax strictly using lowest-penalty unclaimed untapped sources.
    let mut remaining_generic = generic_required;
    for &(slot_idx, src) in &ordered {
        if remaining_generic == 0 {
            break;
        }
        let Some(next_mask) = try_claim_source_slot_pure(claimed_mask, slot_idx as u8) else {
            continue;
        };
        claimed_mask = next_mask;
        chosen_slots.push(slot_idx);
        total_penalty = total_penalty.saturating_add(src.kind.penalty());
        remaining_generic -= 1;
    }

    if remaining_generic > 0
        || !is_exact_payment_pure(
            chosen_slots.len() as u16,
            req.base_generic,
            colored_sum,
            req.explicit_colorless,
            req.prior_commander_casts,
        )
        || claimed_mask.count_ones() as usize != chosen_slots.len()
    {
        return Err(AutotapBoundsError::InsufficientMana);
    }

    let mut tapped_source_ids: Vec<u32> = chosen_slots
        .iter()
        .map(|&idx| sources[idx].source_id)
        .collect();
    tapped_source_ids.sort_unstable();

    let mut bytes = Vec::with_capacity(tapped_source_ids.len() * 4 + 8);
    bytes.extend_from_slice(&total_required.to_le_bytes());
    bytes.extend_from_slice(&commander_tax.to_le_bytes());
    bytes.extend_from_slice(&total_penalty.to_le_bytes());
    for id in &tapped_source_ids {
        bytes.extend_from_slice(&id.to_le_bytes());
    }

    Ok(MinimalAutotapResult {
        tapped_source_ids,
        claimed_mask,
        total_required,
        commander_tax,
        total_penalty,
        digest_u64: fnv1a_64(&bytes),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_no_double_tap_and_mask_conservation() {
        let mask: u32 = kani::any();
        let slot: u8 = kani::any();
        let res = try_claim_source_slot_pure(mask, slot);
        if slot >= (MAX_SOLVER_SOURCES as u8) {
            assert!(res.is_none());
        } else if (mask & (1_u32 << slot)) != 0 {
            assert!(res.is_none());
        } else {
            let Some(next) = res else {
                panic!("unclaimed valid slot must succeed");
            };
            assert_eq!(next.count_ones(), mask.count_ones() + 1);
            assert!(try_claim_source_slot_pure(next, slot).is_none());
        }
    }

    #[kani::proof]
    fn kani_commander_tax_and_exact_payment_sound() {
        let base: u16 = kani::any::<u16>() % 100;
        let colored: u16 = kani::any::<u16>() % 20;
        let explicit_c: u16 = kani::any::<u16>() % 20;
        let casts: u8 = kani::any();
        let paid: u16 = kani::any();

        let tax = commander_tax_pure(casts);
        let expected_casts = if casts > MAX_COMMANDER_CASTS {
            MAX_COMMANDER_CASTS as u16
        } else {
            casts as u16
        };
        assert_eq!(tax, expected_casts * COMMANDER_TAX_PER_CAST);

        let total = total_cost_with_commander_tax_pure(base, colored, explicit_c, casts);
        assert_eq!(total, base + colored + explicit_c + tax);
        assert_eq!(
            is_exact_payment_pure(paid, base, colored, explicit_c, casts),
            paid == total
        );
    }
}
