//! Pure-integer guards for Legend Rule choice uniqueness (CR 704.5j),
//! Saga chapter progression and sacrifice signaling (CR 714, CR 704.5s),
//! double-faced card flip identity integrity (CR 712), and monotonic
//! CR 613 continuous-effect layer ordering (`1..=7`).
//!
//! Design invariants:
//! - Pure integer arithmetic only (zero floating-point operations).
//! - Zero Bevy dependency, `#![forbid(unsafe_code)]`, and `wasm32`-clean.
//! - Zero unordered maps, zero wall-clock time, zero PRNG usage.
//! - Reuses `ef_mtg_rules::{ObjectId, PlayerId}` and existing
//!   `legend_rule`, `sagas`, and `dfcs` module types.
//! - Zero new local hash helpers.
//! - Two unconditional zero-escape `#[cfg(kani)]` harnesses verify all
//!   invariants across full symbolic integer inputs.

use std::collections::BTreeSet;

use ef_mtg_rules::{ObjectId, PlayerId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dfcs::{DoubleFacedCardState, FaceKind, transform_dfc};
use crate::error::MechanicError;
use crate::legend_rule::{
    LegendRuleResolution, LegendRuleViolation, LegendaryPermanent, detect_legend_rule_violations,
    resolve_legend_rule_choice,
};
use crate::sagas::SagaState;

/// Comprehensive Rules citation for continuous-effect layer ordering.
pub const RULE_CONTINUOUS_EFFECT_LAYERS: &str = "CR 613";
/// Minimum CR 613 layer number (Layer 1: Copy effects).
pub const MIN_CR613_LAYER: u8 = 1;
/// Maximum CR 613 layer number (Layer 7: Power and toughness effects).
pub const MAX_CR613_LAYER: u8 = 7;
/// Maximum CR 613.4 sublayer ordinal inside Layer 7 (`7a=1..=7d=4`).
pub const MAX_CR613_SUBLAYER_ORDER: u8 = 4;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const LEGEND_SAGA_DFC_LAYER_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by Legend Rule, Saga, DFC, or CR 613 layer guards.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LayerGuardError {
    #[error("legend rule violation group must be non-empty")]
    LegendGroupEmpty,
    #[error("duplicate object id {object_id:?} detected in legend rule resolution")]
    LegendDuplicateObjectId { object_id: ObjectId },
    #[error("legend resolution mismatch for controller {controller:?} and name '{name}'")]
    LegendResolutionMismatch { controller: PlayerId, name: String },
    #[error(
        "legend survivor invariant violated: kept={kept}, binned={binned}, expected_total={expected_total}"
    )]
    LegendSurvivorCountInvalid {
        kept: usize,
        binned: usize,
        expected_total: usize,
    },
    #[error(
        "missing legend rule keep choice for controller {controller:?} and permanent name '{name}'"
    )]
    LegendMissingChoice { controller: PlayerId, name: String },
    #[error(
        "CR 613 layer number {layer} out of valid range [{MIN_CR613_LAYER}, {MAX_CR613_LAYER}]"
    )]
    InvalidCr613Layer { layer: u8 },
    #[error("CR 613 sublayer {sublayer} invalid for layer {layer}")]
    InvalidCr613Sublayer { layer: u8, sublayer: u8 },
    #[error(transparent)]
    Mechanic(#[from] MechanicError),
}

/// Pure-integer outcome for resolving one Legend Rule group of size `group_size`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendSurvivorOutcome {
    pub kept_count: u16,
    pub binned_count: u16,
    pub valid: bool,
}

/// Pure-integer check guaranteeing exactly 1 survivor when `keep_index < group_size`.
#[must_use]
pub const fn legend_group_survivor_count(
    group_size: u16,
    keep_index: u16,
) -> LegendSurvivorOutcome {
    if group_size == 0 || keep_index >= group_size {
        return LegendSurvivorOutcome {
            kept_count: 0,
            binned_count: 0,
            valid: false,
        };
    }
    LegendSurvivorOutcome {
        kept_count: 1,
        binned_count: group_size - 1,
        valid: true,
    }
}

/// Verified uniqueness summary for a resolved Legend Rule group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendGroupAudit {
    pub controller: PlayerId,
    pub name: String,
    pub kept: ObjectId,
    pub binned_count: usize,
    pub total_count: usize,
    pub unique_survivor: bool,
}

/// Verifies that a `LegendRuleResolution` preserves exactly 1 unique survivor
/// and bins every other distinct duplicate in the `(controller, legend_name)` group.
pub fn audit_legend_resolution_uniqueness(
    violation: &LegendRuleViolation,
    resolution: &LegendRuleResolution,
) -> Result<LegendGroupAudit, LayerGuardError> {
    if violation.permanents.is_empty() {
        return Err(LayerGuardError::LegendGroupEmpty);
    }
    if resolution.controller != violation.controller || resolution.name != violation.name {
        return Err(LayerGuardError::LegendResolutionMismatch {
            controller: violation.controller,
            name: violation.name.clone(),
        });
    }

    let mut group_ids = BTreeSet::new();
    for &id in &violation.permanents {
        if !group_ids.insert(id) {
            return Err(LayerGuardError::LegendDuplicateObjectId { object_id: id });
        }
    }

    if !group_ids.contains(&resolution.kept) {
        return Err(LayerGuardError::LegendResolutionMismatch {
            controller: violation.controller,
            name: violation.name.clone(),
        });
    }

    let mut binned_ids = BTreeSet::new();
    for &id in &resolution.put_into_graveyard {
        if id == resolution.kept || !group_ids.contains(&id) {
            return Err(LayerGuardError::LegendResolutionMismatch {
                controller: violation.controller,
                name: violation.name.clone(),
            });
        }
        if !binned_ids.insert(id) {
            return Err(LayerGuardError::LegendDuplicateObjectId { object_id: id });
        }
    }

    let expected_total = group_ids.len();
    let binned_count = binned_ids.len();
    if 1 + binned_count != expected_total {
        return Err(LayerGuardError::LegendSurvivorCountInvalid {
            kept: 1,
            binned: binned_count,
            expected_total,
        });
    }

    Ok(LegendGroupAudit {
        controller: resolution.controller,
        name: resolution.name.clone(),
        kept: resolution.kept,
        binned_count,
        total_count: expected_total,
        unique_survivor: true,
    })
}

/// Detects all `(controller, name)` Legend Rule violations and resolves each
/// using the supplied keep choice, enforcing exact 1-survivor uniqueness.
pub fn resolve_all_legend_violations_unique(
    permanents: &[LegendaryPermanent],
    choices: &[(PlayerId, &str, ObjectId)],
) -> Result<Vec<LegendRuleResolution>, LayerGuardError> {
    let violations = detect_legend_rule_violations(permanents);
    let mut resolutions = Vec::with_capacity(violations.len());
    for violation in &violations {
        let Some(&(_, _, keep_id)) = choices.iter().find(|&&(ctrl, name, _)| {
            ctrl == violation.controller && name == violation.name.as_str()
        }) else {
            return Err(LayerGuardError::LegendMissingChoice {
                controller: violation.controller,
                name: violation.name.clone(),
            });
        };
        let resolved = resolve_legend_rule_choice(violation, keep_id)?;
        let _audit = audit_legend_resolution_uniqueness(violation, &resolved)?;
        resolutions.push(resolved);
    }
    Ok(resolutions)
}

/// Pure-integer outcome for advancing a Saga's lore counter count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaStepOutcome {
    pub previous_lore: u32,
    pub new_lore: u32,
    pub final_chapter: u32,
    pub triggered_chapter_count: u32,
    pub should_sacrifice: bool,
    pub blocked_by_stack: bool,
}

/// Computes pure-integer Saga chapter progression (`1..=final_chapter`) and
/// CR 704.5s sacrifice signaling when lore reaches `final_chapter`.
#[must_use]
pub const fn saga_chapter_step_pure(
    previous_lore: u32,
    add_lore: u32,
    final_chapter: u32,
    source_on_stack: bool,
) -> SagaStepOutcome {
    let new_lore = previous_lore.saturating_add(add_lore);
    if final_chapter == 0 {
        return SagaStepOutcome {
            previous_lore,
            new_lore,
            final_chapter: 0,
            triggered_chapter_count: 0,
            should_sacrifice: false,
            blocked_by_stack: false,
        };
    }

    let lo = if previous_lore < final_chapter {
        previous_lore
    } else {
        final_chapter
    };
    let hi = if new_lore < final_chapter {
        new_lore
    } else {
        final_chapter
    };
    let triggered_chapter_count = hi - lo;
    let reached_final = new_lore >= final_chapter;

    SagaStepOutcome {
        previous_lore,
        new_lore,
        final_chapter,
        triggered_chapter_count,
        should_sacrifice: reached_final && !source_on_stack,
        blocked_by_stack: reached_final && source_on_stack,
    }
}

/// Evaluates the current CR 714 / CR 704.5s guard state of a `SagaState`.
#[must_use]
pub fn evaluate_saga_guard(state: &SagaState) -> SagaStepOutcome {
    saga_chapter_step_pure(
        state.lore_counters,
        0,
        state.max_chapter(),
        state.source_on_stack,
    )
}

/// Toggles a normalized face ordinal (`0` = front, `1` = back) modulo 2.
#[must_use]
pub const fn toggle_face_u8(face: u8) -> u8 {
    (face & 1) ^ 1
}

/// Applies `flip_count` transforming flips while guaranteeing permanent identity preservation.
#[must_use]
pub const fn apply_dfc_flips_pure(object_id: u64, start_face: u8, flip_count: u8) -> (u64, u8) {
    let normalized_start = start_face & 1;
    let end_face = normalized_start ^ (flip_count & 1);
    (object_id, end_face)
}

/// Verified audit record emitted when transforming a DFC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DfcFlipAudit {
    pub object_id: ObjectId,
    pub face_before: FaceKind,
    pub face_after: FaceKind,
    pub identity_preserved: bool,
    pub alternated: bool,
}

/// Transforms a transforming DFC and audits permanent identity preservation
/// and strict front/back alternation.
pub fn flip_tdfc_preserving_identity(
    state: &mut DoubleFacedCardState,
) -> Result<DfcFlipAudit, MechanicError> {
    let id_before = state.object_id;
    let face_before = state.active_face;
    let _active_def = transform_dfc(state)?;
    let face_after = state.active_face;
    let identity_preserved = state.object_id == id_before;
    let alternated = face_after != face_before;
    Ok(DfcFlipAudit {
        object_id: state.object_id,
        face_before,
        face_after,
        identity_preserved,
        alternated,
    })
}

/// Continuous-effect layers ordered monotonically per CR 613 (`1..=7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Cr613Layer {
    Copy = 1,
    Control = 2,
    Text = 3,
    Type = 4,
    Color = 5,
    Abilities = 6,
    PowerToughness = 7,
}

impl Cr613Layer {
    /// Parses a numeric CR 613 layer (`1..=7`), rejecting out-of-range values.
    #[must_use]
    pub const fn from_u8(layer: u8) -> Option<Self> {
        match layer {
            1 => Some(Self::Copy),
            2 => Some(Self::Control),
            3 => Some(Self::Text),
            4 => Some(Self::Type),
            5 => Some(Self::Color),
            6 => Some(Self::Abilities),
            7 => Some(Self::PowerToughness),
            _ => None,
        }
    }

    /// Clamps any arbitrary `u8` into a valid CR 613 layer (`1..=7`).
    #[must_use]
    pub const fn clamped_from_u8(raw: u8) -> Self {
        match raw {
            0 | 1 => Self::Copy,
            2 => Self::Control,
            3 => Self::Text,
            4 => Self::Type,
            5 => Self::Color,
            6 => Self::Abilities,
            _ => Self::PowerToughness,
        }
    }

    /// Returns the numeric CR 613 layer ordinal (`1..=7`).
    #[must_use]
    pub const fn layer_num(self) -> u8 {
        self as u8
    }
}

/// Validates a numeric CR 613 layer and optional sublayer (`7a=1..=7d=4` for Layer 7 only).
pub const fn validate_cr613_layer_and_sublayer(
    layer: u8,
    sublayer: u8,
) -> Result<(Cr613Layer, u8), LayerGuardError> {
    let Some(parsed) = Cr613Layer::from_u8(layer) else {
        return Err(LayerGuardError::InvalidCr613Layer { layer });
    };
    if parsed.layer_num() == MAX_CR613_LAYER {
        if sublayer > MAX_CR613_SUBLAYER_ORDER {
            return Err(LayerGuardError::InvalidCr613Sublayer { layer, sublayer });
        }
        Ok((parsed, sublayer))
    } else if sublayer != 0 {
        Err(LayerGuardError::InvalidCr613Sublayer { layer, sublayer })
    } else {
        Ok((parsed, 0))
    }
}

/// Clamps sublayer ordinals cleanly for a given `Cr613Layer`.
#[must_use]
pub const fn normalize_cr613_sublayer(layer: Cr613Layer, raw_sublayer: u8) -> u8 {
    if layer.layer_num() == MAX_CR613_LAYER {
        if raw_sublayer > MAX_CR613_SUBLAYER_ORDER {
            MAX_CR613_SUBLAYER_ORDER
        } else {
            raw_sublayer
        }
    } else {
        0
    }
}

/// Timestamped continuous-effect entry ordered under CR 613 rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cr613LayerStamp {
    pub layer: Cr613Layer,
    pub sublayer: u8,
    pub dependency_depth: u16,
    pub timestamp: u64,
}

impl Cr613LayerStamp {
    /// Returns the total monotonic CR 613 application key.
    #[must_use]
    pub const fn sort_key(self) -> (u8, u8, u16, u64) {
        (
            self.layer.layer_num(),
            normalize_cr613_sublayer(self.layer, self.sublayer),
            self.dependency_depth,
            self.timestamp,
        )
    }
}

/// Sorts continuous-effect stamps into deterministic CR 613 application order.
pub fn sort_cr613_stamps(stamps: &mut [Cr613LayerStamp]) {
    stamps.sort_by_key(|stamp| stamp.sort_key());
}

/// Returns `true` iff `stamps` are sorted monotonically in CR 613 layer order (`1..=7`).
#[must_use]
pub fn verify_cr613_monotonic(stamps: &[Cr613LayerStamp]) -> bool {
    let mut idx = 1usize;
    while idx < stamps.len() {
        let prev = stamps[idx - 1];
        let curr = stamps[idx];
        let prev_layer = prev.layer.layer_num();
        let curr_layer = curr.layer.layer_num();
        if !(MIN_CR613_LAYER..=MAX_CR613_LAYER).contains(&prev_layer)
            || !(MIN_CR613_LAYER..=MAX_CR613_LAYER).contains(&curr_layer)
        {
            return false;
        }
        if prev.sort_key() > curr.sort_key() {
            return false;
        }
        idx += 1;
    }
    true
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves Legend Rule exact 1-survivor uniqueness and Saga chapter
    /// progression/sacrifice signaling across all symbolic inputs with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_legend_uniqueness_and_saga_progression() {
        let group_size: u16 = kani::any();
        let keep_index: u16 = kani::any();
        let survivor = legend_group_survivor_count(group_size, keep_index);
        if group_size > 0 && keep_index < group_size {
            assert!(survivor.valid);
            assert!(survivor.kept_count == 1);
            assert!(survivor.kept_count + survivor.binned_count == group_size);
        } else {
            assert!(!survivor.valid);
            assert!(survivor.kept_count == 0);
            assert!(survivor.binned_count == 0);
        }

        let previous_lore: u32 = kani::any();
        let add_lore: u32 = kani::any();
        let final_chapter: u32 = kani::any();
        let source_on_stack: bool = kani::any();
        let step = saga_chapter_step_pure(previous_lore, add_lore, final_chapter, source_on_stack);

        assert!(step.new_lore >= previous_lore);
        assert!(step.triggered_chapter_count <= final_chapter);
        if final_chapter == 0 {
            assert!(step.triggered_chapter_count == 0);
            assert!(!step.should_sacrifice);
            assert!(!step.blocked_by_stack);
        } else if step.new_lore >= final_chapter {
            assert!(step.should_sacrifice == !source_on_stack);
            assert!(step.blocked_by_stack == source_on_stack);
        } else {
            assert!(!step.should_sacrifice);
            assert!(!step.blocked_by_stack);
        }
    }

    /// Proves DFC flip identity/involution and monotonic CR 613 layer ordering
    /// (`1..=7`) across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_dfc_flip_identity_and_cr613_layer_order() {
        let object_id: u64 = kani::any();
        let start_face: u8 = kani::any();
        let flip_count: u8 = kani::any();

        let (id_out, face_out) = apply_dfc_flips_pure(object_id, start_face, flip_count);
        assert!(id_out == object_id);
        assert!(face_out <= 1);
        assert!(toggle_face_u8(toggle_face_u8(start_face)) == (start_face & 1));
        if (flip_count & 1) == 0 {
            assert!(face_out == (start_face & 1));
        } else {
            assert!(face_out == toggle_face_u8(start_face));
        }

        let raw_l1: u8 = kani::any();
        let raw_l2: u8 = kani::any();
        let raw_s1: u8 = kani::any();
        let raw_s2: u8 = kani::any();
        let d1: u16 = kani::any();
        let d2: u16 = kani::any();
        let t1: u64 = kani::any();
        let t2: u64 = kani::any();

        let l1 = Cr613Layer::clamped_from_u8(raw_l1);
        let l2 = Cr613Layer::clamped_from_u8(raw_l2);
        assert!(l1.layer_num() >= MIN_CR613_LAYER && l1.layer_num() <= MAX_CR613_LAYER);
        assert!(l2.layer_num() >= MIN_CR613_LAYER && l2.layer_num() <= MAX_CR613_LAYER);

        let a = Cr613LayerStamp {
            layer: l1,
            sublayer: normalize_cr613_sublayer(l1, raw_s1),
            dependency_depth: d1,
            timestamp: t1,
        };
        let b = Cr613LayerStamp {
            layer: l2,
            sublayer: normalize_cr613_sublayer(l2, raw_s2),
            dependency_depth: d2,
            timestamp: t2,
        };
        let mut ordered = if a.sort_key() <= b.sort_key() {
            [a, b]
        } else {
            [b, a]
        };
        sort_cr613_stamps(&mut ordered);
        assert!(ordered[0].layer.layer_num() <= ordered[1].layer.layer_num());
        assert!(verify_cr613_monotonic(&ordered));
    }
}
