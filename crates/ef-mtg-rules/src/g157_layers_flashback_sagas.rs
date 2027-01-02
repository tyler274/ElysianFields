//! Wave G157.2 clean-room rules parity module covering:
//! - Layers 1-7b timestamp and dependency ordering (CR 613), reusing
//!   [`crate::layers::evaluate_layers`] with explicit dependency edge sorting (e.g.
//!   Urborg/Blood Moon dependency and Humility/Opalescence timestamp tie-breaking).
//! - Flashback, Escape, and Disturb graveyard-cast alternate costs and mandatory exile
//!   replacement on leaving the stack or battlefield (CR 702.34 / CR 702.138 / CR 702.146).
//! - Saga chapter progression, Read Ahead initial-chapter entry, and CR 704.5s / CR 714.4
//!   sacrifice timing (only after the final chapter leaves the stack), reusing
//!   [`crate::saga::SagaState`].
//! - Competing replacement-effect ordering (self-replacement first, affected player choice,
//!   at-most-once application per event) and one-shot delayed triggers (CR 614 / CR 616).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::layers::{
    BaseCharacteristics, ContinuousEffect, EffectiveCharacteristics, Layer, PtSublayer,
    evaluate_layers,
};
use crate::saga::{
    ReadAheadEntryOutcome, SagaChapterTrigger, SagaError, SagaSacrificeSba, SagaState,
    check_saga_sacrifice_sbas,
};
use crate::zones::ZoneKind;

// ---------------------------------------------------------------------------
// 1. Layers 1-7b Timestamp & Dependency Ordering (CR 613)
// ---------------------------------------------------------------------------

/// Directed CR 613.8 dependency relation: `dependent_id` depends on `prerequisite_id`,
/// so `prerequisite_id` must be applied before `dependent_id` within the same layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LayerDependencyEdge {
    /// Effect ID that must apply first.
    pub prerequisite_id: u64,
    /// Effect ID whose existence/what-it-applies-to depends on `prerequisite_id`.
    pub dependent_id: u64,
}

/// Result of resolving layer evaluation with optional CR 613.8 dependency edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyLayerResult {
    /// Final characteristics after applying layers 1 through 7d.
    pub characteristics: EffectiveCharacteristics,
    /// Whether a dependency cycle was detected (falling back to strict timestamp order per CR 613.8b).
    pub cycle_detected_fallback_timestamp: bool,
}

/// Evaluates continuous effects in CR 613 `(Layer, dependency, timestamp, id)` order,
/// delegating final characteristic computation to [`evaluate_layers`].
///
/// Within each layer, prerequisite effects always precede dependent effects. When a
/// dependency cycle exists (CR 613.8b), falls back deterministically to timestamp order.
#[must_use]
pub fn evaluate_layers_with_dependencies(
    base: &BaseCharacteristics,
    effects: &[ContinuousEffect],
    dependencies: &[LayerDependencyEdge],
) -> DependencyLayerResult {
    let mut ordered = effects.to_vec();
    ordered.sort_by_key(|e| (e.layer, e.timestamp, e.id));

    let id_set: BTreeSet<u64> = ordered.iter().map(|e| e.id).collect();
    let layer_by_id: BTreeMap<u64, Layer> = ordered.iter().map(|e| (e.id, e.layer)).collect();

    // Group edges strictly within the same layer (CR 613.8a only orders intra-layer effects).
    let mut indegree: BTreeMap<u64, usize> = ordered.iter().map(|e| (e.id, 0)).collect();
    let mut adj: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut seen_edges = BTreeSet::new();

    for edge in dependencies {
        if edge.prerequisite_id == edge.dependent_id
            || !id_set.contains(&edge.prerequisite_id)
            || !id_set.contains(&edge.dependent_id)
        {
            continue;
        }
        if layer_by_id.get(&edge.prerequisite_id) != layer_by_id.get(&edge.dependent_id) {
            continue;
        }
        if seen_edges.insert(*edge) {
            adj.entry(edge.prerequisite_id)
                .or_default()
                .push(edge.dependent_id);
            if let Some(deg) = indegree.get_mut(&edge.dependent_id) {
                *deg += 1;
            }
        }
    }

    // Per-layer Kahn topological sort breaking ties (and CR 613.8b cycles) by (timestamp, id)
    // so a dependency loop in one layer never discards valid dependencies in another layer.
    let eff_by_id: BTreeMap<u64, &ContinuousEffect> = ordered.iter().map(|e| (e.id, e)).collect();
    let mut by_layer: BTreeMap<Layer, Vec<&ContinuousEffect>> = BTreeMap::new();
    for eff in &ordered {
        by_layer.entry(eff.layer).or_default().push(eff);
    }

    let mut cycle_detected_fallback_timestamp = false;
    let mut final_effects = Vec::with_capacity(ordered.len());
    let mut next_ts = 0u64;
    for (_layer, group) in by_layer {
        let mut remaining: BTreeSet<u64> = group.iter().map(|e| e.id).collect();
        while !remaining.is_empty() {
            let next_ready = group
                .iter()
                .find(|e| {
                    remaining.contains(&e.id) && indegree.get(&e.id).copied().unwrap_or(0) == 0
                })
                .map(|e| e.id);
            let chosen = if let Some(id) = next_ready {
                id
            } else {
                // CR 613.8b: break only the loop in this layer by oldest (timestamp, id).
                cycle_detected_fallback_timestamp = true;
                group
                    .iter()
                    .find(|e| remaining.contains(&e.id))
                    .map(|e| e.id)
                    .expect("remaining is non-empty")
            };
            let _ = remaining.remove(&chosen);
            if let Some(eff) = eff_by_id.get(&chosen) {
                let mut cloned = (*eff).clone();
                cloned.timestamp = next_ts;
                next_ts = next_ts.saturating_add(1);
                final_effects.push(cloned);
            }
            if let Some(deps) = adj.get(&chosen) {
                for &next_id in deps {
                    if let Some(deg) = indegree.get_mut(&next_id) {
                        *deg = deg.saturating_sub(1);
                    }
                }
            }
        }
    }

    let characteristics = evaluate_layers(base, &final_effects);
    DependencyLayerResult {
        characteristics,
        cycle_detected_fallback_timestamp,
    }
}

/// Convenience helper checking whether `effect` modifies Layer 7b base P/T.
#[must_use]
pub const fn is_layer_7b_set_pt(layer: Layer) -> bool {
    matches!(layer, Layer::PowerToughness(PtSublayer::SetBasePt))
}

// ---------------------------------------------------------------------------
// 2. Flashback / Escape / Disturb Graveyard-Cast Exile Replacement
// ---------------------------------------------------------------------------

/// Graveyard-cast keyword mechanic (CR 702.34 / CR 702.138 / CR 702.146).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraveyardCastKind {
    /// Flashback (CR 702.34): instant/sorcery exiled instead of moving anywhere else.
    Flashback,
    /// Escape (CR 702.138): requires exiling `exile_count` other cards from graveyard.
    Escape {
        /// Number of other graveyard cards that must be exiled as part of the cost.
        exile_count: usize,
    },
    /// Disturb (CR 702.146): casts transformed back face; exiled if it would go to graveyard.
    Disturb {
        /// Transformed back-face card definition.
        back_face_def: CardDefId,
    },
}

/// Origin zone event when a graveyard-cast object leaves the stack or battlefield.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraveyardCastExitReason {
    /// Spell resolved normally.
    Resolved,
    /// Spell was countered on the stack.
    Countered,
    /// Spell or permanent was bounced to hand.
    BouncedToHand,
    /// Spell or permanent was returned to library.
    ReturnedToLibrary,
    /// Permanent died or was sacrificed to graveyard.
    PutIntoGraveyard,
    /// Spell or permanent was directly exiled.
    ExiledDirectly,
}

/// Tracking record for a spell or permanent cast from the graveyard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraveyardCastRecord {
    /// Object ID of the cast spell or resulting permanent.
    pub object_id: ObjectId,
    /// Owner of the card.
    pub owner: PlayerId,
    /// Active card definition (back face for Disturb).
    pub active_card_def: CardDefId,
    /// Graveyard-cast keyword governing cost & exit replacement.
    pub kind: GraveyardCastKind,
    /// Whether the card is currently transformed onto its back face (Disturb).
    pub transformed_back_face: bool,
}

/// Errors returned when validating a graveyard cast.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GraveyardCastError {
    /// Card is not currently in the player's graveyard.
    #[error("card {object_id} is in {actual_zone:?}, not Graveyard")]
    NotInGraveyard {
        object_id: ObjectId,
        actual_zone: ZoneKind,
    },
    /// Escape exile requirement could not be paid (excluding the card itself).
    #[error("escape requires {required} other graveyard cards, only {available} available")]
    InsufficientEscapeFuel { required: usize, available: usize },
}

/// Validates and initiates casting `object_id` from `owner`'s graveyard under `kind`.
pub fn cast_from_graveyard(
    object_id: ObjectId,
    owner: PlayerId,
    front_face_def: CardDefId,
    source_zone: ZoneKind,
    other_graveyard_cards: usize,
    kind: GraveyardCastKind,
) -> Result<GraveyardCastRecord, GraveyardCastError> {
    if source_zone != ZoneKind::Graveyard {
        return Err(GraveyardCastError::NotInGraveyard {
            object_id,
            actual_zone: source_zone,
        });
    }
    let (active_card_def, transformed_back_face) = match &kind {
        GraveyardCastKind::Flashback => (front_face_def, false),
        GraveyardCastKind::Escape { exile_count } => {
            if other_graveyard_cards < *exile_count {
                return Err(GraveyardCastError::InsufficientEscapeFuel {
                    required: *exile_count,
                    available: other_graveyard_cards,
                });
            }
            (front_face_def, false)
        }
        GraveyardCastKind::Disturb { back_face_def } => (back_face_def.clone(), true),
    };
    Ok(GraveyardCastRecord {
        object_id,
        owner,
        active_card_def,
        kind,
        transformed_back_face,
    })
}

/// Computes the final destination zone when a graveyard-cast object exits the stack or
/// battlefield (CR 702.34a / CR 702.138a / CR 702.146a):
/// - **Flashback**: ALWAYS redirects to `ZoneKind::Exile` regardless of exit reason
///   (resolution, counterspell, bounce, library, graveyard, or direct exile).
/// - **Disturb**: redirects to `ZoneKind::Exile` whenever it would be put into a graveyard.
/// - **Escape**: enters normally (`Battlefield` for permanents or `Graveyard` on exit).
#[must_use]
pub fn graveyard_cast_exit_destination(
    record: &GraveyardCastRecord,
    reason: GraveyardCastExitReason,
    is_permanent: bool,
) -> ZoneKind {
    match record.kind {
        GraveyardCastKind::Flashback => ZoneKind::Exile,
        GraveyardCastKind::Disturb { .. } => match reason {
            GraveyardCastExitReason::Resolved if is_permanent => ZoneKind::Battlefield,
            GraveyardCastExitReason::Resolved
            | GraveyardCastExitReason::Countered
            | GraveyardCastExitReason::PutIntoGraveyard
            | GraveyardCastExitReason::ExiledDirectly => ZoneKind::Exile,
            GraveyardCastExitReason::BouncedToHand => ZoneKind::Hand,
            GraveyardCastExitReason::ReturnedToLibrary => ZoneKind::Library,
        },
        GraveyardCastKind::Escape { .. } => match reason {
            GraveyardCastExitReason::Resolved if is_permanent => ZoneKind::Battlefield,
            GraveyardCastExitReason::Resolved
            | GraveyardCastExitReason::Countered
            | GraveyardCastExitReason::PutIntoGraveyard => ZoneKind::Graveyard,
            GraveyardCastExitReason::BouncedToHand => ZoneKind::Hand,
            GraveyardCastExitReason::ReturnedToLibrary => ZoneKind::Library,
            GraveyardCastExitReason::ExiledDirectly => ZoneKind::Exile,
        },
    }
}

// ---------------------------------------------------------------------------
// 3. Saga Chapters, Read Ahead & Final-Chapter Lore SBA (CR 714)
// ---------------------------------------------------------------------------

/// Wrapper tracking a Saga's lifecycle from ETB / Read Ahead through final-chapter SBA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaLifecycle {
    /// Saga permanent object ID.
    pub object_id: ObjectId,
    /// Controller of the Saga.
    pub controller: PlayerId,
    /// Inner authoritative [`SagaState`].
    pub state: SagaState,
}

impl SagaLifecycle {
    /// Creates a new Saga lifecycle with `chapter_count` chapters.
    #[must_use]
    pub fn new(object_id: ObjectId, controller: PlayerId, chapter_count: u32) -> Self {
        Self {
            object_id,
            controller,
            state: SagaState::with_chapters(chapter_count),
        }
    }

    /// Standard ETB placing 1 lore counter and triggering Chapter I (CR 714.3a).
    pub fn enter_normal(&mut self) -> Vec<SagaChapterTrigger> {
        self.state.advance_on_etb(self.object_id, self.controller)
    }

    /// Read Ahead ETB placing `initial_chapter` lore counters (CR 714.3 / CR 702.155).
    pub fn enter_read_ahead(
        &mut self,
        initial_chapter: u32,
    ) -> Result<ReadAheadEntryOutcome, SagaError> {
        self.state
            .enter_with_read_ahead(self.object_id, self.controller, initial_chapter)
    }

    /// Advances lore counters on precombat main phase (CR 714.3b).
    pub fn advance_precombat_main(&mut self, phase: crate::turn::Phase) -> Vec<SagaChapterTrigger> {
        self.state
            .advance_on_precombat_main(self.object_id, self.controller, phase)
    }

    /// Marks the final chapter ability as having left the stack so CR 704.5s can trigger.
    pub const fn resolve_final_chapter(&mut self) {
        self.state.mark_final_chapter_resolved();
    }

    /// Evaluates CR 704.5s / CR 714.4 sacrifice readiness using [`check_saga_sacrifice_sbas`].
    #[must_use]
    pub fn check_sacrifice_sba(&self) -> Option<SagaSacrificeSba> {
        check_saga_sacrifice_sbas([(self.object_id, self.controller, &self.state)])
            .into_iter()
            .next()
    }
}

// ---------------------------------------------------------------------------
// 4. Competing Replacement-Effect Ordering & Delayed Triggers (CR 614 / 616)
// ---------------------------------------------------------------------------

/// Event domain targeted by a competing replacement effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementTransformKind {
    /// Adds a flat integer bonus (e.g., `+1` damage or `+1` counter).
    Add(i32),
    /// Multiplies the event value by a factor (e.g., `x2` damage or `x2` counters).
    Multiply(i32),
    /// Replaces the value with a fixed integer.
    Set(i32),
}

/// Candidate replacement effect participating in CR 616.1 ordering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedReplacement {
    /// Stable replacement identifier.
    pub id: u64,
    /// Player-facing label.
    pub label: String,
    /// Whether this is a self-replacement effect (CR 616.1a: always applies first).
    pub is_self_replacement: bool,
    /// Transformation applied to the numeric event quantity.
    pub transform: ReplacementTransformKind,
}

/// Result of applying competing replacement effects to a numeric event quantity (CR 616.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedReplacementOutcome {
    /// Initial quantity before any replacements.
    pub initial_value: i32,
    /// Final quantity after applying each eligible replacement at most once.
    pub final_value: i32,
    /// Exact order of replacement IDs applied.
    pub applied_order: Vec<u64>,
}

/// Errors emitted when an affected-player replacement ordering choice is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReplacementOrderError {
    /// Scripted ordering referenced an unknown replacement ID.
    #[error("unknown replacement id {id}")]
    UnknownReplacementId { id: u64 },
    /// Scripted ordering repeated a replacement ID (violates CR 614.5 at-most-once rule).
    #[error("duplicate replacement id {id} violates CR 614.5")]
    DuplicateReplacementId { id: u64 },
    /// Non-self replacement tried to precede a self-replacement effect (CR 616.1a).
    #[error("self-replacement {self_id} must apply before non-self replacement {other_id}")]
    SelfReplacementOrderViolation { self_id: u64, other_id: u64 },
}

/// Applies competing replacement effects to `initial_value` per CR 616.1:
/// - Self-replacement effects always apply first (CR 616.1a).
/// - If `chosen_order` is supplied, validates no duplicates, no unknowns, and self-first.
/// - Otherwise applies self-replacements then remaining replacements in ascending `id` order.
/// - Every replacement applies strictly at most once per event (CR 614.5).
pub fn apply_competing_replacements(
    initial_value: i32,
    effects: &[OrderedReplacement],
    chosen_order: Option<&[u64]>,
) -> Result<OrderedReplacementOutcome, ReplacementOrderError> {
    let by_id: BTreeMap<u64, &OrderedReplacement> = effects.iter().map(|e| (e.id, e)).collect();

    let sequence: Vec<&OrderedReplacement> = if let Some(order) = chosen_order {
        let mut seen = BTreeSet::new();
        let mut non_self_seen: Option<u64> = None;
        let mut seq = Vec::with_capacity(order.len());
        for &id in order {
            let eff = by_id
                .get(&id)
                .copied()
                .ok_or(ReplacementOrderError::UnknownReplacementId { id })?;
            if !seen.insert(id) {
                return Err(ReplacementOrderError::DuplicateReplacementId { id });
            }
            if eff.is_self_replacement {
                if let Some(other_id) = non_self_seen {
                    return Err(ReplacementOrderError::SelfReplacementOrderViolation {
                        self_id: id,
                        other_id,
                    });
                }
            } else if non_self_seen.is_none() {
                non_self_seen = Some(id);
            }
            seq.push(eff);
        }
        seq
    } else {
        let mut self_effs: Vec<&OrderedReplacement> =
            effects.iter().filter(|e| e.is_self_replacement).collect();
        let mut other_effs: Vec<&OrderedReplacement> =
            effects.iter().filter(|e| !e.is_self_replacement).collect();
        self_effs.sort_by_key(|e| e.id);
        other_effs.sort_by_key(|e| e.id);
        self_effs.extend(other_effs);
        self_effs
    };

    let mut value = initial_value;
    let mut applied_order = Vec::with_capacity(sequence.len());
    for eff in sequence {
        value = match eff.transform {
            ReplacementTransformKind::Add(delta) => value.saturating_add(delta),
            ReplacementTransformKind::Multiply(factor) => value.saturating_mul(factor),
            ReplacementTransformKind::Set(fixed) => fixed,
        };
        applied_order.push(eff.id);
    }

    Ok(OrderedReplacementOutcome {
        initial_value,
        final_value: value,
        applied_order,
    })
}

/// Phase/step event key that fires a one-shot delayed trigger (CR 603.7).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelayedTriggerCondition {
    /// Beginning of `player`'s next end step.
    NextEndStepOf(PlayerId),
    /// Beginning of `player`'s next upkeep.
    NextUpkeepOf(PlayerId),
    /// Next time `object_id` leaves the battlefield.
    LeavesBattlefield(ObjectId),
}

/// One-shot delayed triggered ability waiting to fire once and expire (CR 603.7b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedTrigger {
    /// Unique identifier for this delayed trigger.
    pub id: u64,
    /// Controller of the delayed trigger.
    pub controller: PlayerId,
    /// Firing condition.
    pub condition: DelayedTriggerCondition,
    /// Label describing the delayed effect.
    pub label: String,
    /// `true` until fired once; set to `false` on firing (one-shot expiry).
    pub armed: bool,
}

/// Registry storing one-shot delayed triggers (CR 603.7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedTriggerQueue {
    triggers: Vec<DelayedTrigger>,
}

impl DelayedTriggerQueue {
    /// Creates an empty delayed trigger queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new armed delayed trigger.
    pub fn register(&mut self, mut trigger: DelayedTrigger) {
        trigger.armed = true;
        self.triggers.push(trigger);
    }

    /// Number of still-armed delayed triggers.
    #[must_use]
    pub fn armed_len(&self) -> usize {
        self.triggers.iter().filter(|t| t.armed).count()
    }

    /// Fires and disarms every armed delayed trigger matching `condition` (CR 603.7b).
    pub fn fire_matching(&mut self, condition: &DelayedTriggerCondition) -> Vec<DelayedTrigger> {
        let mut fired = Vec::new();
        for trig in &mut self.triggers {
            if trig.armed && &trig.condition == condition {
                trig.armed = false;
                fired.push(trig.clone());
            }
        }
        fired
    }
}
