//! Clean-room CR 613 seven-layer continuous-effect evaluation engine.
//!
//! Evaluates effects strictly in `(Layer, timestamp, id)` order across Layers 1-6
//! and Layer 7 sublayers (`7a` characteristic-defining, `7b` set base P/T,
//! `7c` modify P/T, counters, and `7d` switch P/T).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::combat::KeywordAbility;
use crate::ids::{ObjectId, PlayerId};
use crate::mana::{Color, ColorIdentity};
use crate::state::CounterKind;

/// Sublayers inside Layer 7 (Power and Toughness, CR 613.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PtSublayer {
    /// Layer 7a: characteristic-defining abilities that define power/toughness.
    CharacteristicDefining,
    /// Layer 7b: effects that set base power and/or toughness to specific numbers.
    SetBasePt,
    /// Layer 7c: effects and counters that modify power and/or toughness.
    ModifyPt,
    /// Layer 7d: effects that switch a creature's power and toughness.
    SwitchPt,
}

/// Ordered continuous-effect layers per CR 613.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// Layer 1: copy effects.
    Copy,
    /// Layer 2: control-changing effects.
    Control,
    /// Layer 3: text-changing effects.
    Text,
    /// Layer 4: type-changing effects.
    Type,
    /// Layer 5: color-changing effects.
    Color,
    /// Layer 6: ability-adding and ability-removing effects.
    Ability,
    /// Layer 7: power- and toughness-changing effects.
    PowerToughness(PtSublayer),
}

/// Specific characteristic transformation carried by a [`ContinuousEffect`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectModification {
    /// Overwrites copiable characteristics (Layer 1).
    CopyFrom {
        /// Copied display name.
        name: String,
        /// Copied type line entries.
        types: Vec<String>,
        /// Copied color identity.
        colors: ColorIdentity,
        /// Copied keyword abilities.
        keywords: BTreeSet<KeywordAbility>,
        /// Copied base power.
        power: i32,
        /// Copied base toughness.
        toughness: i32,
    },
    /// Changes the permanent's controller (Layer 2).
    ChangeController(PlayerId),
    /// Adds a text modification marker tag (Layer 3).
    AddTextTag(String),
    /// Adds a card type or subtype (Layer 4).
    AddType(String),
    /// Removes a card type or subtype (Layer 4).
    RemoveType(String),
    /// Replaces all types with the supplied list (Layer 4).
    SetTypes(Vec<String>),
    /// Adds a color bit (Layer 5).
    AddColor(Color),
    /// Replaces colors with the supplied mask (Layer 5).
    SetColors(ColorIdentity),
    /// Grants a keyword ability (Layer 6).
    GrantKeyword(KeywordAbility),
    /// Removes a single keyword ability (Layer 6).
    RemoveKeyword(KeywordAbility),
    /// Removes all keyword abilities (Layer 6).
    RemoveAllKeywords,
    /// Defines base P/T via a characteristic-defining ability (Layer 7a).
    SetCharacteristicDefiningPt {
        /// Defined power.
        power: i32,
        /// Defined toughness.
        toughness: i32,
    },
    /// Sets base P/T to fixed values (Layer 7b).
    SetBasePt {
        /// New base power.
        power: i32,
        /// New base toughness.
        toughness: i32,
    },
    /// Adds deltas to power and toughness (Layer 7c).
    ModifyPt {
        /// Power modifier.
        power_delta: i32,
        /// Toughness modifier.
        toughness_delta: i32,
    },
    /// Switches power and toughness (Layer 7d).
    SwitchPt,
}

/// Active continuous effect targeting a specific permanent (CR 613).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContinuousEffect {
    /// Deterministic effect identifier for tie-breaking.
    pub id: u64,
    /// Source permanent or spell that generated this effect.
    pub source: ObjectId,
    /// Monotonic CR 613.7 timestamp assigned when the effect began.
    pub timestamp: u64,
    /// Layer (and optional P/T sublayer) in which the effect applies.
    pub layer: Layer,
    /// Permanent object targeted by this effect.
    pub target: ObjectId,
    /// Transformation to apply.
    pub effect: EffectModification,
}

/// Base characteristics of an object prior to applying continuous effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseCharacteristics {
    /// Object identifier.
    pub object_id: ObjectId,
    /// Printed or initial display name.
    pub name: String,
    /// Default controller.
    pub controller: PlayerId,
    /// Base type line entries (for example, `["Creature", "Knight"]`).
    pub types: Vec<String>,
    /// Base color mask.
    pub colors: ColorIdentity,
    /// Base keyword abilities.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Printed base power.
    pub power: i32,
    /// Printed base toughness.
    pub toughness: i32,
    /// Counters on this permanent (`+1/+1` and `-1/-1` modify P/T).
    pub counters: BTreeMap<CounterKind, u32>,
    /// Text tags representing rules text changes.
    pub text_tags: Vec<String>,
}

/// Computed characteristics after evaluating all applicable CR 613 layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveCharacteristics {
    /// Object identifier.
    pub object_id: ObjectId,
    /// Final name.
    pub name: String,
    /// Final controller.
    pub controller: PlayerId,
    /// Final types.
    pub types: Vec<String>,
    /// Final colors.
    pub colors: ColorIdentity,
    /// Final keyword abilities.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Final power.
    pub power: i32,
    /// Final toughness.
    pub toughness: i32,
    /// Final text tags.
    pub text_tags: Vec<String>,
    /// IDs of applied continuous effects in exact evaluation order.
    pub applied_effect_ids: Vec<u64>,
}

/// Evaluates continuous effects targeting `base.object_id` in strict `(Layer, timestamp, id)` order.
///
/// `+1/+1` and `-1/-1` counters are applied after `ModifyPt` (7c) and before `SwitchPt` (7d)
/// so base-setting effects (7b) never wipe counter bonuses and switching flips the final stats.
#[must_use]
pub fn evaluate_layers(
    base: &BaseCharacteristics,
    effects: &[ContinuousEffect],
) -> EffectiveCharacteristics {
    let mut name = base.name.clone();
    let mut controller = base.controller;
    let mut types = base.types.clone();
    let mut colors = base.colors;
    let mut keywords = base.keywords.clone();
    let mut power = base.power;
    let mut toughness = base.toughness;
    let mut text_tags = base.text_tags.clone();
    let mut applied_effect_ids = Vec::new();

    let mut relevant: Vec<&ContinuousEffect> = effects
        .iter()
        .filter(|eff| eff.target == base.object_id)
        .collect();
    relevant.sort_by_key(|eff| (eff.layer, eff.timestamp, eff.id));

    let mut counters_applied = false;
    let counter_delta = stat_counter_delta(&base.counters);

    for eff in relevant {
        if !counters_applied && eff.layer >= Layer::PowerToughness(PtSublayer::SwitchPt) {
            power = power.saturating_add(counter_delta);
            toughness = toughness.saturating_add(counter_delta);
            counters_applied = true;
        }

        match &eff.effect {
            EffectModification::CopyFrom {
                name: copy_name,
                types: copy_types,
                colors: copy_colors,
                keywords: copy_keywords,
                power: copy_power,
                toughness: copy_toughness,
            } => {
                name.clone_from(copy_name);
                types.clone_from(copy_types);
                colors = *copy_colors;
                keywords.clone_from(copy_keywords);
                power = *copy_power;
                toughness = *copy_toughness;
            }
            EffectModification::ChangeController(new_controller) => {
                controller = *new_controller;
            }
            EffectModification::AddTextTag(tag) => {
                text_tags.push(tag.clone());
            }
            EffectModification::AddType(ty) => {
                if !types.contains(ty) {
                    types.push(ty.clone());
                }
            }
            EffectModification::RemoveType(ty) => {
                types.retain(|existing| existing != ty);
            }
            EffectModification::SetTypes(new_types) => {
                types.clone_from(new_types);
            }
            EffectModification::AddColor(color) => {
                colors = colors.union(ColorIdentity::from_color(*color));
            }
            EffectModification::SetColors(new_colors) => {
                colors = *new_colors;
            }
            EffectModification::GrantKeyword(kw) => {
                let _ = keywords.insert(*kw);
            }
            EffectModification::RemoveKeyword(kw) => {
                let _ = keywords.remove(kw);
            }
            EffectModification::RemoveAllKeywords => {
                keywords.clear();
            }
            EffectModification::SetCharacteristicDefiningPt {
                power: new_power,
                toughness: new_toughness,
            }
            | EffectModification::SetBasePt {
                power: new_power,
                toughness: new_toughness,
            } => {
                power = *new_power;
                toughness = *new_toughness;
            }
            EffectModification::ModifyPt {
                power_delta,
                toughness_delta,
            } => {
                power = power.saturating_add(*power_delta);
                toughness = toughness.saturating_add(*toughness_delta);
            }
            EffectModification::SwitchPt => {
                std::mem::swap(&mut power, &mut toughness);
            }
        }

        applied_effect_ids.push(eff.id);
    }

    if !counters_applied {
        power = power.saturating_add(counter_delta);
        toughness = toughness.saturating_add(counter_delta);
    }

    EffectiveCharacteristics {
        object_id: base.object_id,
        name,
        controller,
        types,
        colors,
        keywords,
        power,
        toughness,
        text_tags,
        applied_effect_ids,
    }
}

fn stat_counter_delta(counters: &BTreeMap<CounterKind, u32>) -> i32 {
    let plus = counters
        .get(&CounterKind::PlusOnePlusOne)
        .copied()
        .unwrap_or(0);
    let minus = counters
        .get(&CounterKind::MinusOneMinusOne)
        .copied()
        .unwrap_or(0);
    let plus_i32 = i32::try_from(plus).unwrap_or(i32::MAX);
    let minus_i32 = i32::try_from(minus).unwrap_or(i32::MAX);
    plus_i32.saturating_sub(minus_i32)
}

// ---------------------------------------------------------------------------
// CR 613.8 Dependency Graph Topological Sort & Cycle-Fallback Timestamp Order
// ---------------------------------------------------------------------------

/// Directed CR 613.8 dependency edge stating that `dependent_id` depends on `dependency_id`.
///
/// When both effects apply in the same layer (or Layer 7 sublayer), `dependency_id` must be
/// applied before `dependent_id` regardless of their timestamps, unless they form a cycle
/// (CR 613.8b), in which case timestamp ordering breaks the cycle deterministically.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LayerDependencyEdge {
    /// Effect ID that waits on `dependency_id`.
    pub dependent_id: u64,
    /// Effect ID that must apply first.
    pub dependency_id: u64,
    /// Short CR 613.8 rationale string (pure ASCII).
    pub reason: String,
}

/// Record of a CR 613.8b dependency cycle resolved via timestamp fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerCycleBreak {
    /// Layer (and optional P/T sublayer) where the cycle occurred.
    pub layer: Layer,
    /// Sorted IDs participating in the unresolved cycle.
    pub cycle_effect_ids: Vec<u64>,
    /// Oldest `(timestamp, id)` effect chosen to break the cycle.
    pub chosen_first_id: u64,
}

/// Complete deterministic ordering plan produced by [`sort_layer_effects_with_dependencies`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerOrderPlan {
    /// Effect IDs in final CR 613 evaluation order.
    pub ordered_effect_ids: Vec<u64>,
    /// Detected and explicit CR 613.8 dependency edges used during ordering.
    pub dependency_edges: Vec<LayerDependencyEdge>,
    /// Dependency cycles broken by CR 613.8b timestamp fallback.
    pub cycle_breaks: Vec<LayerCycleBreak>,
    /// Effect IDs skipped because their source lost its ability or type before applying.
    pub skipped_effect_ids: Vec<u64>,
}

/// Detects structural CR 613.8 dependencies within the same layer/sublayer for `effects`.
///
/// Covers classic Magic dependency patterns:
/// - **Layer 4 type overwrite vs type add/remove**: `AddType` / `RemoveType` depends on
///   `SetTypes` on the same target so additive subtype effects (e.g., granting a land
///   subtype) apply after full type rewrites (e.g., turning nonbasic lands into Mountains).
/// - **Layer 4 cross-source type rewrite**: when effect `A`'s source is also the target of
///   a `SetTypes` effect `B` from a different source, `A` depends on `B` (capturing the
///   *Blood Moon* / *Urborg* relationship when combined with source suppression).
/// - **Layer 6 ability removal vs keyword grant/remove**: `GrantKeyword` / `RemoveKeyword`
///   depends on `RemoveAllKeywords` on the same target or when `B` strips `A`'s source.
/// - **Layer 7b P/T setting vs source-ability removal**: explicit edges or `RemoveAllKeywords`
///   handled across Layer 6 -> Layer 7b ordering naturally.
#[must_use]
pub fn detect_layer_dependencies(effects: &[ContinuousEffect]) -> Vec<LayerDependencyEdge> {
    let mut edges = BTreeSet::new();

    for (i, eff_a) in effects.iter().enumerate() {
        for (j, eff_b) in effects.iter().enumerate() {
            if i == j || eff_a.layer != eff_b.layer {
                continue;
            }
            match eff_a.layer {
                Layer::Type => {
                    let a_is_mod = matches!(
                        eff_a.effect,
                        EffectModification::AddType(_) | EffectModification::RemoveType(_)
                    );
                    let b_is_set = matches!(eff_b.effect, EffectModification::SetTypes(_));
                    if a_is_mod && b_is_set && eff_a.target == eff_b.target {
                        let _ = edges.insert(LayerDependencyEdge {
                            dependent_id: eff_a.id,
                            dependency_id: eff_b.id,
                            reason:
                                "CR 613.8a: type modification depends on SetTypes on same target"
                                    .to_owned(),
                        });
                    } else if a_is_mod
                        && b_is_set
                        && eff_a.source == eff_b.target
                        && eff_a.source != eff_b.source
                    {
                        let _ = edges.insert(LayerDependencyEdge {
                            dependent_id: eff_a.id,
                            dependency_id: eff_b.id,
                            reason:
                                "CR 613.8a: source of type-granting effect rewritten by SetTypes"
                                    .to_owned(),
                        });
                    }
                }
                Layer::Ability => {
                    let a_is_kw = matches!(
                        eff_a.effect,
                        EffectModification::GrantKeyword(_) | EffectModification::RemoveKeyword(_)
                    );
                    let b_is_wipe = matches!(eff_b.effect, EffectModification::RemoveAllKeywords);
                    if a_is_kw && b_is_wipe && eff_a.target == eff_b.target {
                        let _ = edges.insert(LayerDependencyEdge {
                            dependent_id: eff_a.id,
                            dependency_id: eff_b.id,
                            reason:
                                "CR 613.8a: keyword edit depends on RemoveAllKeywords on same target"
                                    .to_owned(),
                        });
                    } else if a_is_kw
                        && b_is_wipe
                        && eff_a.source == eff_b.target
                        && eff_a.source != eff_b.source
                    {
                        let _ = edges.insert(LayerDependencyEdge {
                            dependent_id: eff_a.id,
                            dependency_id: eff_b.id,
                            reason:
                                "CR 613.8a: source of keyword effect stripped by RemoveAllKeywords"
                                    .to_owned(),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    edges.into_iter().collect()
}

/// Topologically sorts `effects` layer-by-layer using CR 613.8 dependency edges with
/// deterministic CR 613.8b cycle-fallback timestamp ordering `(timestamp, id)`.
#[must_use]
pub fn sort_layer_effects_with_dependencies(
    effects: &[ContinuousEffect],
    explicit_edges: &[LayerDependencyEdge],
) -> LayerOrderPlan {
    let mut all_edges: BTreeSet<LayerDependencyEdge> =
        detect_layer_dependencies(effects).into_iter().collect();
    for edge in explicit_edges {
        let _ = all_edges.insert(edge.clone());
    }
    let dependency_edges: Vec<LayerDependencyEdge> = all_edges.into_iter().collect();

    // Group effects by Layer in strict CR 613.1 order.
    let mut by_layer: BTreeMap<Layer, Vec<&ContinuousEffect>> = BTreeMap::new();
    for eff in effects {
        by_layer.entry(eff.layer).or_default().push(eff);
    }

    let mut ordered_effect_ids = Vec::with_capacity(effects.len());
    let mut cycle_breaks = Vec::new();

    for (layer, mut group) in by_layer {
        group.sort_by_key(|e| (e.timestamp, e.id));
        let group_ids: BTreeSet<u64> = group.iter().map(|e| e.id).collect();
        let meta: BTreeMap<u64, (u64, u64)> =
            group.iter().map(|e| (e.id, (e.timestamp, e.id))).collect();

        // Build intra-layer adjacency: dep_id -> set of dependent_ids.
        let mut remaining: BTreeSet<u64> = group_ids.clone();
        let mut waiting_on: BTreeMap<u64, BTreeSet<u64>> =
            group_ids.iter().map(|&id| (id, BTreeSet::new())).collect();
        for edge in &dependency_edges {
            if edge.dependent_id != edge.dependency_id
                && group_ids.contains(&edge.dependent_id)
                && group_ids.contains(&edge.dependency_id)
            {
                let _ = waiting_on
                    .entry(edge.dependent_id)
                    .or_default()
                    .insert(edge.dependency_id);
            }
        }

        while !remaining.is_empty() {
            // Pick the oldest (timestamp, id) effect with zero remaining unsatisfied dependencies.
            let next_ready = remaining
                .iter()
                .copied()
                .filter(|id| {
                    waiting_on
                        .get(id)
                        .is_none_or(|deps| deps.is_disjoint(&remaining))
                })
                .min_by_key(|id| meta[id]);

            let chosen = if let Some(id) = next_ready {
                id
            } else {
                // CR 613.8b: cycle detected; break deterministically using oldest (timestamp, id).
                let cycle_ids: Vec<u64> = remaining.iter().copied().collect();
                let fallback = cycle_ids
                    .iter()
                    .copied()
                    .min_by_key(|id| meta[id])
                    .expect("remaining is non-empty");
                cycle_breaks.push(LayerCycleBreak {
                    layer,
                    cycle_effect_ids: cycle_ids,
                    chosen_first_id: fallback,
                });
                fallback
            };

            let _ = remaining.remove(&chosen);
            ordered_effect_ids.push(chosen);
        }
    }

    LayerOrderPlan {
        ordered_effect_ids,
        dependency_edges,
        cycle_breaks,
        skipped_effect_ids: Vec::new(),
    }
}

/// Evaluates CR 613 continuous effects targeting `base.object_id` using the CR 613.8
/// dependency graph and deterministic CR 613.8b cycle-fallback timestamp ordering.
///
/// When `skip_if_source_stripped` is `true`, any effect whose `source` object matches the
/// target of an earlier `SetTypes` (Layer 4) or `RemoveAllKeywords` (Layer 6) effect from a
/// different source is recorded in `plan.skipped_effect_ids` and not applied (modeling the
/// classic *Blood Moon* turning off *Urborg* or *Humility* stripping static abilities).
#[must_use]
pub fn evaluate_layers_with_dependencies(
    base: &BaseCharacteristics,
    effects: &[ContinuousEffect],
    explicit_edges: &[LayerDependencyEdge],
    skip_if_source_stripped: bool,
) -> (EffectiveCharacteristics, LayerOrderPlan) {
    let mut plan = sort_layer_effects_with_dependencies(effects, explicit_edges);
    let eff_by_id: BTreeMap<u64, &ContinuousEffect> = effects.iter().map(|e| (e.id, e)).collect();

    let mut name = base.name.clone();
    let mut controller = base.controller;
    let mut types = base.types.clone();
    let mut colors = base.colors;
    let mut keywords = base.keywords.clone();
    let mut power = base.power;
    let mut toughness = base.toughness;
    let mut text_tags = base.text_tags.clone();
    let mut applied_effect_ids = Vec::new();

    let mut stripped_sources: BTreeSet<ObjectId> = BTreeSet::new();
    let mut counters_applied = false;
    let counter_delta = stat_counter_delta(&base.counters);

    for &eff_id in &plan.ordered_effect_ids {
        let Some(eff) = eff_by_id.get(&eff_id).copied() else {
            continue;
        };

        if skip_if_source_stripped && stripped_sources.contains(&eff.source) {
            plan.skipped_effect_ids.push(eff.id);
            continue;
        }

        // Track stripped sources across the full effect list (even when targeting another object).
        if skip_if_source_stripped {
            match eff.effect {
                EffectModification::SetTypes(_)
                    if eff.layer == Layer::Type && eff.target != eff.source =>
                {
                    let _ = stripped_sources.insert(eff.target);
                }
                EffectModification::RemoveAllKeywords
                    if eff.layer == Layer::Ability && eff.target != eff.source =>
                {
                    let _ = stripped_sources.insert(eff.target);
                }
                _ => {}
            }
        }

        if eff.target != base.object_id {
            continue;
        }

        if !counters_applied && eff.layer >= Layer::PowerToughness(PtSublayer::SwitchPt) {
            power = power.saturating_add(counter_delta);
            toughness = toughness.saturating_add(counter_delta);
            counters_applied = true;
        }

        apply_effect_modification(
            eff,
            &mut name,
            &mut controller,
            &mut types,
            &mut colors,
            &mut keywords,
            &mut power,
            &mut toughness,
            &mut text_tags,
        );
        applied_effect_ids.push(eff.id);
    }

    if !counters_applied {
        power = power.saturating_add(counter_delta);
        toughness = toughness.saturating_add(counter_delta);
    }

    (
        EffectiveCharacteristics {
            object_id: base.object_id,
            name,
            controller,
            types,
            colors,
            keywords,
            power,
            toughness,
            text_tags,
            applied_effect_ids,
        },
        plan,
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_effect_modification(
    eff: &ContinuousEffect,
    name: &mut String,
    controller: &mut PlayerId,
    types: &mut Vec<String>,
    colors: &mut ColorIdentity,
    keywords: &mut BTreeSet<KeywordAbility>,
    power: &mut i32,
    toughness: &mut i32,
    text_tags: &mut Vec<String>,
) {
    match &eff.effect {
        EffectModification::CopyFrom {
            name: copy_name,
            types: copy_types,
            colors: copy_colors,
            keywords: copy_keywords,
            power: copy_power,
            toughness: copy_toughness,
        } => {
            name.clone_from(copy_name);
            types.clone_from(copy_types);
            *colors = *copy_colors;
            keywords.clone_from(copy_keywords);
            *power = *copy_power;
            *toughness = *copy_toughness;
        }
        EffectModification::ChangeController(new_controller) => {
            *controller = *new_controller;
        }
        EffectModification::AddTextTag(tag) => {
            text_tags.push(tag.clone());
        }
        EffectModification::AddType(ty) => {
            if !types.contains(ty) {
                types.push(ty.clone());
            }
        }
        EffectModification::RemoveType(ty) => {
            types.retain(|existing| existing != ty);
        }
        EffectModification::SetTypes(new_types) => {
            types.clone_from(new_types);
        }
        EffectModification::AddColor(color) => {
            *colors = colors.union(ColorIdentity::from_color(*color));
        }
        EffectModification::SetColors(new_colors) => {
            *colors = *new_colors;
        }
        EffectModification::GrantKeyword(kw) => {
            let _ = keywords.insert(*kw);
        }
        EffectModification::RemoveKeyword(kw) => {
            let _ = keywords.remove(kw);
        }
        EffectModification::RemoveAllKeywords => {
            keywords.clear();
        }
        EffectModification::SetCharacteristicDefiningPt {
            power: new_power,
            toughness: new_toughness,
        }
        | EffectModification::SetBasePt {
            power: new_power,
            toughness: new_toughness,
        } => {
            *power = *new_power;
            *toughness = *new_toughness;
        }
        EffectModification::ModifyPt {
            power_delta,
            toughness_delta,
        } => {
            *power = power.saturating_add(*power_delta);
            *toughness = toughness.saturating_add(*toughness_delta);
        }
        EffectModification::SwitchPt => {
            std::mem::swap(power, toughness);
        }
    }
}

// ---------------------------------------------------------------------------
// CR 614-616 Replacement Effect Ordering & CR 903.9a/b Commander Redirects
// ---------------------------------------------------------------------------

/// Hard upper bound on replacement-effect chain iterations per event.
pub const MAX_REPLACEMENT_CHAIN_STEPS: usize = 64;

/// CR 614.15 / CR 616.1 priority tier for replacement effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementCategory {
    /// CR 614.15: self-replacement effects apply before all other replacement effects.
    SelfReplacement,
    /// Effects modifying control or copy characteristics of an entering permanent.
    ControlOrCopy,
    /// CR 903.9a/b: Commander zone-change replacement redirecting to the command zone.
    CommanderZoneChange,
    /// All other standard CR 614 replacement effects ordered by affected-player choice.
    Standard,
}

/// Destination state tracked through a CR 614-616 replacement chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementDestination {
    /// Permanent enters or stays on the battlefield.
    Battlefield,
    /// Card moves to the graveyard.
    Graveyard,
    /// Card moves to exile.
    Exile,
    /// Card moves to its owner's hand.
    Hand,
    /// Card moves to its owner's library.
    Library,
    /// Commander redirects to the command zone (CR 903.9a/b).
    CommandZone,
    /// Numeric damage amount modified by replacement/prevention effects.
    Damage(i32),
}

/// Candidate CR 614 replacement effect submitted to [`resolve_replacement_chain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedReplacementEntry {
    /// Stable replacement effect identifier (used for CR 614.5 once-per-event guard).
    pub effect_id: u64,
    /// Source object creating this replacement effect.
    pub source: ObjectId,
    /// Controller of the replacement effect.
    pub controller: PlayerId,
    /// CR 614.15 / CR 616.1 ordering category.
    pub category: ReplacementCategory,
    /// Destination filter that must match the current event (or `None` to match any).
    pub applies_to: Option<ReplacementDestination>,
    /// Replacement destination produced if chosen (or `None` to preserve current).
    pub replace_with: Option<ReplacementDestination>,
    /// Optional additive damage delta applied when current destination is `Damage(n)`.
    pub damage_delta: Option<i32>,
    /// Optional damage doubling flag applied when current destination is `Damage(n)`.
    pub double_damage: bool,
    /// CR rule citation string.
    pub cr_rule_ref: String,
    /// Human-readable description.
    pub label: String,
}

/// Single step recorded during [`resolve_replacement_chain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementChoiceStep {
    /// Zero-based index inside the replacement chain.
    pub step_index: usize,
    /// Affected player who chose among the tied candidates.
    pub affected_player: PlayerId,
    /// Candidate effect IDs eligible at the winning priority tier.
    pub candidate_ids: Vec<u64>,
    /// Effect ID actually applied in this step.
    pub chosen_id: u64,
    /// Priority tier of the chosen effect.
    pub category: ReplacementCategory,
    /// Destination state immediately after applying this effect.
    pub resulting_destination: ReplacementDestination,
    /// CR citation for this step.
    pub cr_rule_ref: String,
}

/// Final outcome emitted by [`resolve_replacement_chain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementChainOutcome {
    /// Initial event destination prior to replacement.
    pub initial_destination: ReplacementDestination,
    /// Final event destination after all eligible replacements ran.
    pub final_destination: ReplacementDestination,
    /// Set of applied effect IDs guaranteeing CR 614.5 once-per-event semantics.
    pub applied_effect_ids: BTreeSet<u64>,
    /// Ordered trace of each applied replacement decision.
    pub steps: Vec<ReplacementChoiceStep>,
    /// True if [`MAX_REPLACEMENT_CHAIN_STEPS`] stopped further evaluation.
    pub step_bound_tripped: bool,
}

/// Decision produced by [`commander_zone_change_replacement`] (CR 903.9a/b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderReplacementDecision {
    /// Owner of the commander.
    pub commander_owner: PlayerId,
    /// Original destination of the zone change.
    pub original_destination: ReplacementDestination,
    /// Final destination after applying owner's CR 903.9a/b choice.
    pub final_destination: ReplacementDestination,
    /// Whether the event redirected into the command zone.
    pub redirected_to_command_zone: bool,
    /// Exact Comprehensive Rules citation (`CR 903.9a`, `CR 903.9b`, or `none`).
    pub cr_rule_ref: String,
}

/// Evaluates CR 903.9a/b Commander zone-change replacement choice.
#[must_use]
pub fn commander_zone_change_replacement(
    commander_owner: PlayerId,
    original_destination: ReplacementDestination,
    owner_chooses_command_zone: bool,
) -> CommanderReplacementDecision {
    let (eligible, cr_ref) = match original_destination {
        ReplacementDestination::Graveyard | ReplacementDestination::Exile => (true, "CR 903.9a"),
        ReplacementDestination::Hand | ReplacementDestination::Library => (true, "CR 903.9b"),
        _ => (false, "none"),
    };
    let redirected = eligible && owner_chooses_command_zone;
    let final_destination = if redirected {
        ReplacementDestination::CommandZone
    } else {
        original_destination
    };
    CommanderReplacementDecision {
        commander_owner,
        original_destination,
        final_destination,
        redirected_to_command_zone: redirected,
        cr_rule_ref: cr_ref.to_owned(),
    }
}

/// Resolves CR 614-616 replacement effects for a single event deterministically.
///
/// Enforces:
/// - **CR 614.5**: each `effect_id` may apply at most once to the same event.
/// - **CR 614.15**: `SelfReplacement` effects apply before `ControlOrCopy`, which apply
///   before `CommanderZoneChange`, which apply before `Standard` effects.
/// - **CR 616.1**: when multiple eligible effects share the winning priority tier, the
///   first matching ID in `player_choice_queue` is chosen; otherwise the lowest `effect_id`
///   is selected deterministically.
/// - **Step bound**: capped at [`MAX_REPLACEMENT_CHAIN_STEPS`] iterations.
#[must_use]
pub fn resolve_replacement_chain(
    affected_player: PlayerId,
    initial_destination: ReplacementDestination,
    candidates: &[OrderedReplacementEntry],
    player_choice_queue: &[u64],
    already_applied: &BTreeSet<u64>,
) -> ReplacementChainOutcome {
    let mut current = initial_destination;
    let mut applied = already_applied.clone();
    let mut steps = Vec::new();
    let mut step_bound_tripped = false;

    for step_index in 0..MAX_REPLACEMENT_CHAIN_STEPS {
        // Filter candidates eligible under CR 614.5 and current event destination.
        let mut eligible: Vec<&OrderedReplacementEntry> = candidates
            .iter()
            .filter(|c| !applied.contains(&c.effect_id))
            .filter(|c| c.applies_to.is_none_or(|want| want == current))
            .collect();
        if eligible.is_empty() {
            break;
        }

        // CR 614.15 / CR 616.1: restrict strictly to the highest-priority category present.
        let best_category = eligible
            .iter()
            .map(|c| c.category)
            .min()
            .expect("eligible is non-empty");
        eligible.retain(|c| c.category == best_category);
        eligible.sort_by_key(|c| c.effect_id);

        let candidate_ids: Vec<u64> = eligible.iter().map(|c| c.effect_id).collect();
        let chosen = player_choice_queue
            .iter()
            .find_map(|wanted| eligible.iter().copied().find(|c| c.effect_id == *wanted))
            .unwrap_or(eligible[0]);

        let _ = applied.insert(chosen.effect_id);

        current = match current {
            ReplacementDestination::Damage(dmg) => {
                let mut next = dmg;
                if let Some(delta) = chosen.damage_delta {
                    next = next.saturating_add(delta);
                }
                if chosen.double_damage {
                    next = next.saturating_mul(2);
                }
                chosen
                    .replace_with
                    .unwrap_or(ReplacementDestination::Damage(next.max(0)))
            }
            _ => chosen.replace_with.unwrap_or(current),
        };

        steps.push(ReplacementChoiceStep {
            step_index,
            affected_player,
            candidate_ids,
            chosen_id: chosen.effect_id,
            category: chosen.category,
            resulting_destination: current,
            cr_rule_ref: chosen.cr_rule_ref.clone(),
        });

        if step_index + 1 == MAX_REPLACEMENT_CHAIN_STEPS {
            let still_has_eligible = candidates.iter().any(|c| {
                !applied.contains(&c.effect_id) && c.applies_to.is_none_or(|w| w == current)
            });
            if still_has_eligible {
                step_bound_tripped = true;
            }
        }
    }

    ReplacementChainOutcome {
        initial_destination,
        final_destination: current,
        applied_effect_ids: applied,
        steps,
        step_bound_tripped,
    }
}
