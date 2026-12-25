//! Clean-room CR 613 seven-layer continuous-effect evaluation engine.
//!
//! Evaluates effects strictly in `(Layer, timestamp, id)` order across Layers 1–6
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
