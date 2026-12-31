//! Wave S clean-room MTG/Commander mechanics kernel (`g174_replacement_copy_mana_multiplayer`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **Replacement & Prevention Effects Ordering / Self-Replacement / Damage Doublers
//!    & Prevention Shields** (CR 614, 615, 616) reusing [`PreventionShieldLedger`],
//!    [`ShieldTarget`], and [`DamagePreventionOutcome`].
//! 2. **Copy Effects & Layer 1 Copiable Values / Clone / Mutate-on-Clone / Transform-Copy /
//!    Legend-Bypass Clones** (CR 707.2, 707.9, 712.14) reusing [`CopiableObject`],
//!    [`CopyException`], [`CopiedPermanentOutcome`], [`copy_permanent_via_layer1`], and
//!    [`MergedPermanent`].
//! 3. **Mana Abilities, Mana-Spent Tracking, Convoke/Delve/Improvise on Additional Costs,
//!    Phyrexian/Hybrid/Snow & Restricted Mana Pools** (CR 605, 106.6, 107.4) reusing
//!    [`ExtendedManaPool`], [`ManaPersistence`], [`ManaSpendRestriction`], [`ManaUnit`],
//!    [`Color`], and [`SpellCategory`].
//! 4. **Multiplayer Turn / Priority / Attack-Left-Right / Extra-Turns LIFO /
//!    Control-Change-on-Player-Leave & Phased-Out Protection** (CR 800.4a, 500.7, 801)
//!    reusing [`ExtraTurnScheduler`].

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::combat::KeywordAbility;
use crate::g159_mutate_copy_mana_combat::{
    CopiableObject, CopiedPermanentOutcome, CopyException, MergedPermanent,
    copy_permanent_via_layer1,
};
use crate::g161_planeswalkers_triggers_mana_crew::{
    ExtendedManaPool, ManaBucketKey, ManaPersistence, ManaSpendRestriction, SpellCategory,
};
use crate::g162_battles_storm_evasion_turns::{
    DamagePreventionOutcome, PreventionShieldLedger, ShieldTarget,
};
use crate::ids::{ObjectId, PlayerId};
use crate::mana::{Color, ColorIdentity, ManaCost, ManaError, ManaSymbol, ManaUnit};

// ============================================================================
// 1. Replacement & Prevention Effects Ordering (CR 614, 615, 616)
// ============================================================================

/// Kind of damage replacement or prevention modification (CR 614, 615).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DamageModifierKind {
    /// Additive replacement effect (e.g. Torbran +2).
    FlatAdd(u32),
    /// Multiplicative replacement effect (e.g. Furnace of Rath x2).
    Multiply(u32),
    /// Replaces damage with a fixed floor/override value.
    SetTo(u32),
    /// Prevents up to `n` damage (CR 615.1).
    PreventUpTo(u32),
    /// Prevents all damage (e.g. Fog).
    PreventAll,
}

/// Single replacement or prevention effect applicable to a damage event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamageModifierEffect {
    /// Unique identifier for this effect on the event.
    pub id: u64,
    /// Modification applied if chosen/eligible.
    pub kind: DamageModifierKind,
    /// True for self-replacement effects that must apply before all others (CR 614.15).
    pub is_self_replacement: bool,
    /// Human-readable label for diagnostics.
    pub label: String,
}

/// Errors emitted when validating a CR 616 replacement ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DamageModifierError {
    /// Duplicate effect ID supplied in effect list or ordering permutation.
    #[error("duplicate damage modifier id {id}")]
    DuplicateModifierId {
        /// Duplicated ID.
        id: u64,
    },
    /// Ordering list referenced an ID not present in the effect set.
    #[error("unknown damage modifier id {id} in ordering")]
    MissingModifierId {
        /// Missing ID.
        id: u64,
    },
    /// Self-replacement effect was placed after a non-self replacement effect (CR 614.15).
    #[error("self-replacement modifier {id} must apply before non-self effects")]
    SelfReplacementOutOfOrder {
        /// Misplaced self-replacement effect ID.
        id: u64,
    },
}

/// Result of resolving ordered damage replacement and prevention effects (CR 614-616).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedDamageOutcome {
    /// Initial damage before replacement/prevention effects.
    pub initial_damage: u32,
    /// Final damage after applying eligible effects in order.
    pub final_damage: u32,
    /// Total damage prevented by prevention effects (0 when unpreventable).
    pub prevented_damage: u32,
    /// Exact ordered sequence of effect IDs applied (each at most once per CR 614.5).
    pub applied_order: Vec<u64>,
    /// True when the damage could not be prevented.
    pub unpreventable: bool,
}

/// Resolves damage replacement and prevention effects according to CR 614.5, CR 614.15, and CR 616.1.
///
/// Self-replacement effects must precede all non-self effects when an explicit
/// `affected_player_order` is provided. If `affected_player_order` is empty, effects are
/// ordered canonically with self-replacements first in input order, then non-self
/// replacements in input order. Each effect applies at most once.
pub fn resolve_damage_replacements_cr616(
    initial_damage: u32,
    unpreventable: bool,
    effects: &[DamageModifierEffect],
    affected_player_order: &[u64],
) -> Result<OrderedDamageOutcome, DamageModifierError> {
    let mut by_id: BTreeMap<u64, &DamageModifierEffect> = BTreeMap::new();
    for eff in effects {
        if by_id.insert(eff.id, eff).is_some() {
            return Err(DamageModifierError::DuplicateModifierId { id: eff.id });
        }
    }

    let ordered_ids: Vec<u64> = if affected_player_order.is_empty() {
        let mut self_ids = Vec::new();
        let mut other_ids = Vec::new();
        for eff in effects {
            if eff.is_self_replacement {
                self_ids.push(eff.id);
            } else {
                other_ids.push(eff.id);
            }
        }
        self_ids.extend(other_ids);
        self_ids
    } else {
        let mut seen = BTreeSet::new();
        let mut saw_non_self = false;
        for &id in affected_player_order {
            if !seen.insert(id) {
                return Err(DamageModifierError::DuplicateModifierId { id });
            }
            let eff = by_id
                .get(&id)
                .ok_or(DamageModifierError::MissingModifierId { id })?;
            if eff.is_self_replacement && saw_non_self {
                return Err(DamageModifierError::SelfReplacementOutOfOrder { id });
            }
            if !eff.is_self_replacement {
                saw_non_self = true;
            }
        }
        affected_player_order.to_vec()
    };

    let mut damage = initial_damage;
    let mut prevented_damage = 0_u32;
    let mut applied_order = Vec::new();

    for id in ordered_ids {
        if damage == 0 {
            // CR 614.6: once damage is reduced to 0, further replacements still track
            // skip/zero cleanly without creating phantom damage from non-add effects.
            let eff = by_id[&id];
            if matches!(
                eff.kind,
                DamageModifierKind::Multiply(_)
                    | DamageModifierKind::PreventUpTo(_)
                    | DamageModifierKind::PreventAll
            ) {
                continue;
            }
        }
        let eff = by_id[&id];
        match eff.kind {
            DamageModifierKind::FlatAdd(n) => {
                damage = damage.saturating_add(n);
                applied_order.push(id);
            }
            DamageModifierKind::Multiply(factor) => {
                damage = damage.saturating_mul(factor);
                applied_order.push(id);
            }
            DamageModifierKind::SetTo(v) => {
                damage = v;
                applied_order.push(id);
            }
            DamageModifierKind::PreventUpTo(n) => {
                if !unpreventable {
                    let blocked = damage.min(n);
                    damage = damage.saturating_sub(blocked);
                    prevented_damage = prevented_damage.saturating_add(blocked);
                    applied_order.push(id);
                }
            }
            DamageModifierKind::PreventAll => {
                if !unpreventable {
                    prevented_damage = prevented_damage.saturating_add(damage);
                    damage = 0;
                    applied_order.push(id);
                }
            }
        }
    }

    Ok(OrderedDamageOutcome {
        initial_damage,
        final_damage: damage,
        prevented_damage,
        applied_order,
        unpreventable,
    })
}

/// Applies CR 616 ordered damage replacements followed by active CR 615 prevention shields.
pub fn apply_shielded_replaced_damage(
    initial_damage: u32,
    unpreventable: bool,
    effects: &[DamageModifierEffect],
    affected_player_order: &[u64],
    ledger: &mut PreventionShieldLedger,
    target: ShieldTarget,
) -> Result<(OrderedDamageOutcome, Option<DamagePreventionOutcome>), DamageModifierError> {
    let replaced = resolve_damage_replacements_cr616(
        initial_damage,
        unpreventable,
        effects,
        affected_player_order,
    )?;
    if unpreventable || replaced.final_damage == 0 {
        return Ok((replaced, None));
    }
    let shield_outcome = ledger.apply_damage(target, replaced.final_damage);
    Ok((replaced, Some(shield_outcome)))
}

// ============================================================================
// 2. Copy Effects & Layer 1 Copiable Values (CR 707.2, 707.9, 712.14)
// ============================================================================

/// Result of copying a transforming double-faced permanent (CR 707.2, 712.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformCopyOutcome {
    /// True when the copied face is the back face.
    pub copied_back_face: bool,
    /// Copiable characteristics taken from the active face.
    pub characteristics: CopiableObject,
    /// True only when the copy itself is a transforming token/DFC capable of transforming.
    pub can_transform: bool,
}

/// Verdict for legend-rule interaction between a Clone and the source permanent (CR 704.5j).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneLegendVerdict {
    /// Both permanents survive (non-legendary, different controllers, or legend-bypass clone).
    BothSurvive,
    /// Legend rule applies under the same controller; controller must keep one.
    LegendRuleApplies {
        /// Always true when the same controller controls two legendary permanents with one name.
        owner_keeps_one: bool,
    },
}

/// Copies a mutated/merged permanent via Layer 1 (CR 707.2a, 727.2).
///
/// Copies the top component's name/power/toughness and combines subtypes/abilities
/// from all components in the merged stack.
#[must_use]
pub fn copy_merged_permanent(
    clone_id: ObjectId,
    controller: PlayerId,
    merged: &MergedPermanent,
    colors: ColorIdentity,
    base_types: &[String],
    is_legendary: bool,
    exception: &CopyException,
) -> CopiedPermanentOutcome {
    let top = merged.top();
    let mut types = base_types.to_vec();
    for st in &top.subtypes {
        if !types.contains(st) {
            types.push(st.clone());
        }
    }
    let mut keywords = BTreeSet::new();
    for comp in &merged.components {
        for ability in &comp.abilities {
            match ability.to_ascii_lowercase().as_str() {
                "flying" => {
                    keywords.insert(KeywordAbility::Flying);
                }
                "trample" => {
                    keywords.insert(KeywordAbility::Trample);
                }
                "haste" => {
                    keywords.insert(KeywordAbility::Haste);
                }
                "vigilance" => {
                    keywords.insert(KeywordAbility::Vigilance);
                }
                "deathtouch" => {
                    keywords.insert(KeywordAbility::Deathtouch);
                }
                "lifelink" => {
                    keywords.insert(KeywordAbility::Lifelink);
                }
                "reach" => {
                    keywords.insert(KeywordAbility::Reach);
                }
                "first strike" => {
                    keywords.insert(KeywordAbility::FirstStrike);
                }
                "defender" => {
                    keywords.insert(KeywordAbility::Defender);
                }
                "menace" => {
                    keywords.insert(KeywordAbility::Menace);
                }
                _ => {}
            }
        }
    }
    let source = CopiableObject {
        name: top.name.clone(),
        types,
        colors,
        keywords,
        power: top.power,
        toughness: top.toughness,
        is_legendary,
        is_token: false,
    };
    copy_permanent_via_layer1(clone_id, controller, &source, exception)
}

/// Copies a transforming double-faced card based on whichever face is currently up (CR 707.2, 712.14).
#[must_use]
pub fn copy_transforming_dfc(
    front_face: &CopiableObject,
    back_face: &CopiableObject,
    source_transformed: bool,
    copy_is_dfc_token: bool,
) -> TransformCopyOutcome {
    let active = if source_transformed {
        back_face.clone()
    } else {
        front_face.clone()
    };
    TransformCopyOutcome {
        copied_back_face: source_transformed,
        characteristics: active,
        can_transform: copy_is_dfc_token,
    }
}

/// Evaluates whether a Clone triggers the legend rule with its source permanent (CR 704.5j, 707.9).
#[must_use]
pub fn evaluate_clone_legend_rule(
    source: &CopiableObject,
    exception: &CopyException,
    same_controller: bool,
) -> CloneLegendVerdict {
    if !same_controller || !source.is_legendary || exception.not_legendary {
        return CloneLegendVerdict::BothSurvive;
    }
    if let Some(ref renamed) = exception.override_name
        && renamed != &source.name
    {
        return CloneLegendVerdict::BothSurvive;
    }
    CloneLegendVerdict::LegendRuleApplies {
        owner_keeps_one: true,
    }
}

/// Copies a permanent that is itself a Clone, preserving the first Clone's modified copiable values.
#[must_use]
pub fn clone_of_clone_preserves_chain(
    first_clone_id: ObjectId,
    second_clone_id: ObjectId,
    controller: PlayerId,
    base_source: &CopiableObject,
    first_exception: &CopyException,
    second_exception: &CopyException,
) -> CopiedPermanentOutcome {
    let first = copy_permanent_via_layer1(first_clone_id, controller, base_source, first_exception);
    let first_copiable = CopiableObject {
        name: first.characteristics.name,
        types: first.characteristics.types,
        colors: first.characteristics.colors,
        keywords: first.characteristics.keywords,
        power: first.characteristics.power,
        toughness: first.characteristics.toughness,
        is_legendary: first.is_legendary,
        is_token: false,
    };
    copy_permanent_via_layer1(
        second_clone_id,
        controller,
        &first_copiable,
        second_exception,
    )
}

// ============================================================================
// 3. Mana Abilities, Mana-Spent Tracking & Extended Payment (CR 605, 106.6, 107.4)
// ============================================================================

/// Timing outcome for an ability activated while split second is on the stack (CR 702.61b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaAbilityTimingVerdict {
    /// Resolves immediately without using the stack (CR 605.3b).
    ResolvesImmediately,
    /// Blocked because split second disallows non-mana activated abilities.
    BlockedBySplitSecond,
}

/// Kind of ability checked against CR 605.1a mana ability criteria.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaAbilityCandidateKind {
    /// Activated ability.
    Activated,
    /// Triggered ability.
    Triggered,
    /// Static or non-activated ability.
    Static,
}

/// Returns `true` when an ability meets CR 605.1a criteria for an activated mana ability.
#[must_use]
pub const fn check_mana_ability_cr605(
    kind: ManaAbilityCandidateKind,
    has_target: bool,
    is_loyalty_ability: bool,
    could_add_mana: bool,
) -> bool {
    matches!(kind, ManaAbilityCandidateKind::Activated)
        && !has_target
        && !is_loyalty_ability
        && could_add_mana
}

/// Determines whether an activated ability may be activated under split second (CR 702.61b).
#[must_use]
pub const fn resolve_mana_ability_under_split_second(
    is_mana_ability: bool,
    split_second_active: bool,
) -> ManaAbilityTimingVerdict {
    if !split_second_active || is_mana_ability {
        ManaAbilityTimingVerdict::ResolvesImmediately
    } else {
        ManaAbilityTimingVerdict::BlockedBySplitSecond
    }
}

/// Alternative and additional cost reductions supplied when paying a spell.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlternateCostPayment {
    /// Colored mana satisfied by tapping creatures with Convoke (CR 702.51).
    pub convoke_colors: Vec<Color>,
    /// Generic mana satisfied by tapping creatures with Convoke.
    pub convoke_generic: u32,
    /// Generic mana satisfied by exiling cards with Delve (CR 702.66).
    pub delve_exiled: u32,
    /// Generic mana satisfied by tapping artifacts with Improvise (CR 702.126).
    pub improvise_artifacts: u32,
    /// Number of Phyrexian mana symbols paid with 2 life each (CR 107.4f).
    pub phyrexian_life_paid: u32,
    /// Number of Snow mana requirements explicitly paid using snow mana (CR 107.4h).
    pub snow_mana_paid: u32,
}

/// Summary of exact mana spent to cast a spell (supports Converge, Sunburst, Snow tracking).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaSpendRecord {
    /// Distinct colors of mana actually spent.
    pub colors_spent: BTreeSet<Color>,
    /// Total colorless mana units spent.
    pub colorless_spent: u32,
    /// Total snow mana units spent.
    pub snow_spent: u32,
    /// Total mana units spent from restricted buckets.
    pub restricted_spent: u32,
    /// Total mana units deducted from the pool (excluding life/delve/improvise reductions).
    pub total_mana_spent: u32,
    /// Total generic reduction supplied via Convoke/Delve/Improvise.
    pub alt_generic_reduction: u32,
}

/// Errors emitted when paying a spell with tracking and alternative reductions.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WaveSManaPaymentError {
    /// Insufficient life to pay Phyrexian symbols (must be at least `2 * count`).
    #[error("insufficient life {available} to pay {required}")]
    InsufficientLife {
        /// Required life payment.
        required: i32,
        /// Current life total.
        available: i32,
    },
    /// Snow mana required exceeds available snow mana units in the pool.
    #[error("insufficient snow mana: required {required}, available {available}")]
    InsufficientSnow {
        /// Required snow mana.
        required: u32,
        /// Available snow mana.
        available: u32,
    },
    /// Pool could not satisfy the remaining cost under spell restrictions.
    #[error("mana pool payment failed: {0}")]
    PoolError(#[from] ManaError),
    /// Alternative reductions exceeded the total generic cost.
    #[error("alternative generic reduction {reduction} exceeds generic cost {generic_required}")]
    ExcessAlternativeReduction {
        /// Sum of Convoke/Delve/Improvise generic reductions.
        reduction: u32,
        /// Generic cost required before reduction.
        generic_required: u32,
    },
}

/// Spell cost specification passed to [`TrackedManaPool::pay_spell_with_tracking`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackedSpellCost<'a> {
    /// Spell categories checked against restricted mana buckets.
    pub spell_categories: &'a [SpellCategory],
    /// Generic mana required before alternative reductions.
    pub generic_required: u32,
    /// Colored or colorless mana symbols required.
    pub colored_required: &'a [ManaUnit],
    /// Snow mana units required (CR 107.4h).
    pub snow_required: u32,
    /// Chosen concrete mana units for hybrid symbols.
    pub hybrid_choices: &'a [ManaUnit],
}

/// Pool wrapper around [`ExtendedManaPool`] adding snow and restricted spend tracking.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedManaPool {
    /// Underlying restricted/persistent pool.
    pub inner: ExtendedManaPool,
    snow_units: BTreeMap<u8, u32>,
    restricted_total: u32,
}

impl TrackedManaPool {
    /// Creates an empty tracked mana pool.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    const fn unit_rank(unit: ManaUnit) -> u8 {
        ManaBucketKey::new(
            unit,
            ManaSpendRestriction::Unrestricted,
            ManaPersistence::EmptiesAtStepEnd,
        )
        .unit_rank
    }

    /// Adds mana units to the pool with optional snow provenance and spend restrictions.
    pub fn add_tracked(
        &mut self,
        unit: ManaUnit,
        amount: u32,
        is_snow: bool,
        restriction: ManaSpendRestriction,
        persistence: ManaPersistence,
    ) {
        if amount == 0 {
            return;
        }
        self.inner.add(unit, amount, restriction, persistence);
        if is_snow {
            let entry = self.snow_units.entry(Self::unit_rank(unit)).or_insert(0);
            *entry = entry.saturating_add(amount);
        }
        if restriction != ManaSpendRestriction::Unrestricted {
            self.restricted_total = self.restricted_total.saturating_add(amount);
        }
    }

    /// Total snow mana units currently available across all colors/colorless.
    #[must_use]
    pub fn total_snow(&self) -> u32 {
        self.snow_units
            .values()
            .fold(0_u32, |acc, &n| acc.saturating_add(n))
    }

    /// Total restricted mana units currently tracked.
    #[must_use]
    pub const fn total_restricted(&self) -> u32 {
        self.restricted_total
    }

    /// Pays a spell cost with alternative reductions, snow checking, and spend tracking.
    pub fn pay_spell_with_tracking(
        &mut self,
        spell_cost: &TrackedSpellCost<'_>,
        alt: &AlternateCostPayment,
        life_total: i32,
    ) -> Result<(ManaSpendRecord, i32), WaveSManaPaymentError> {
        let spell_categories = spell_cost.spell_categories;
        let generic_required = spell_cost.generic_required;
        let colored_required = spell_cost.colored_required;
        let snow_required = spell_cost.snow_required;
        let hybrid_choices = spell_cost.hybrid_choices;
        let life_cost =
            i32::try_from(alt.phyrexian_life_paid.saturating_mul(2)).unwrap_or(i32::MAX);
        if life_total < life_cost {
            return Err(WaveSManaPaymentError::InsufficientLife {
                required: life_cost,
                available: life_total,
            });
        }

        let total_alt_generic = alt
            .convoke_generic
            .saturating_add(alt.delve_exiled)
            .saturating_add(alt.improvise_artifacts);
        if total_alt_generic > generic_required {
            return Err(WaveSManaPaymentError::ExcessAlternativeReduction {
                reduction: total_alt_generic,
                generic_required,
            });
        }

        if self.total_snow() < snow_required {
            return Err(WaveSManaPaymentError::InsufficientSnow {
                required: snow_required,
                available: self.total_snow(),
            });
        }

        let mut remaining_colored: Vec<ManaUnit> = colored_required.to_vec();
        remaining_colored.extend(hybrid_choices.iter().copied());
        for &convoke_c in &alt.convoke_colors {
            if let Some(pos) = remaining_colored
                .iter()
                .position(|u| *u == ManaUnit::Colored(convoke_c))
            {
                let _ = remaining_colored.remove(pos);
            }
        }

        let remaining_generic = generic_required.saturating_sub(total_alt_generic);
        let mut symbols = Vec::new();
        if remaining_generic > 0 {
            symbols.push(ManaSymbol::Generic(remaining_generic));
        }
        for unit in &remaining_colored {
            match unit {
                ManaUnit::Colored(c) => symbols.push(ManaSymbol::Colored(*c)),
                ManaUnit::Colorless => symbols.push(ManaSymbol::Colorless),
            }
        }

        let mut working_pool = self.inner.clone();
        let before_total = working_pool.total();
        let cost = ManaCost { symbols };
        working_pool.spend_for_spell(&cost, spell_categories)?;
        let after_total = working_pool.total();

        let mut colors_spent = BTreeSet::new();
        let mut colorless_spent = 0_u32;
        for color in [
            Color::White,
            Color::Blue,
            Color::Black,
            Color::Red,
            Color::Green,
        ] {
            let before = self.inner.amount_of(ManaUnit::Colored(color));
            let after = working_pool.amount_of(ManaUnit::Colored(color));
            if before > after {
                colors_spent.insert(color);
            }
        }
        let c_before = self.inner.amount_of(ManaUnit::Colorless);
        let c_after = working_pool.amount_of(ManaUnit::Colorless);
        if c_before > c_after {
            colorless_spent = c_before - c_after;
        }

        let total_mana_spent = before_total.saturating_sub(after_total);
        let mut snow_to_deduct = snow_required.max(alt.snow_mana_paid);
        let snow_spent = snow_to_deduct.min(self.total_snow());
        for snow_count in self.snow_units.values_mut() {
            if snow_to_deduct == 0 {
                break;
            }
            let take = (*snow_count).min(snow_to_deduct);
            *snow_count -= take;
            snow_to_deduct -= take;
        }

        let restricted_spent = self.restricted_total.min(total_mana_spent);
        self.restricted_total = self.restricted_total.saturating_sub(restricted_spent);
        self.inner = working_pool;

        let record = ManaSpendRecord {
            colors_spent,
            colorless_spent,
            snow_spent,
            restricted_spent,
            total_mana_spent,
            alt_generic_reduction: total_alt_generic,
        };
        Ok((record, life_total - life_cost))
    }
}

// ============================================================================
// 4. Multiplayer Range, Player-Leave Cleanup & Phasing (CR 800.4a, 500.7, 801)
// ============================================================================

/// Multiplayer attack range direction (CR 801.2, 802.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RangeDirection {
    /// Active player may attack any other active player.
    FreeForAll,
    /// Active player may only attack the next active player to the left (index + 1).
    AttackLeft,
    /// Active player may only attack the next active player to the right (index - 1).
    AttackRight,
}

/// Computes strictly legal attack defenders for `active_seat` over living `seats`.
#[must_use]
pub fn legal_attack_defenders(
    active_seat: PlayerId,
    seats: &[PlayerId],
    direction: RangeDirection,
) -> Vec<PlayerId> {
    let Some(pos) = seats.iter().position(|&p| p == active_seat) else {
        return Vec::new();
    };
    if seats.len() <= 1 {
        return Vec::new();
    }
    match direction {
        RangeDirection::FreeForAll => seats
            .iter()
            .copied()
            .filter(|&p| p != active_seat)
            .collect(),
        RangeDirection::AttackLeft => vec![seats[(pos + 1) % seats.len()]],
        RangeDirection::AttackRight => vec![seats[(pos + seats.len() - 1) % seats.len()]],
    }
}

/// Permanent ownership and layered control-change record for CR 800.4a cleanup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermanentControlRecord {
    /// Permanent object ID.
    pub object_id: ObjectId,
    /// Permanent's owner.
    pub owner: PlayerId,
    /// Current controller.
    pub controller: PlayerId,
    /// Active control-change effects `(effect_id, granted_to_player)` in timestamp order.
    pub control_effects: Vec<(u64, PlayerId)>,
    /// True when the permanent entered the battlefield under a non-owner's control
    /// (e.g., Bribery, Reanimate from opponent's graveyard).
    pub entered_via_stolen_cast: bool,
    /// True when currently phased out (CR 702.26).
    pub phased_out: bool,
}

/// Outcome of executing CR 800.4a when a player leaves a multiplayer game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerLeaveCleanupOutcome {
    /// Objects owned by the departing player that left the game (including phased-out ones).
    pub exiled_owned: Vec<ObjectId>,
    /// Objects whose control reverted to another player `(object_id, new_controller)`.
    pub reverted_control: Vec<(ObjectId, PlayerId)>,
    /// Non-owned objects exiled because no fallback control effect or owner entry existed.
    pub exiled_unrevertable: Vec<ObjectId>,
    /// True when the departing player was removed from `seats`.
    pub removed_from_turn_order: bool,
    /// Remaining living seat order after departure.
    pub remaining_seats: Vec<PlayerId>,
}

/// Performs CR 800.4a player-leave cleanup across turn order, extra-turn queue, and permanents.
pub fn cleanup_player_leave_cr800_4a(
    departing: PlayerId,
    seats: &[PlayerId],
    scheduler: &mut crate::g162_battles_storm_evasion_turns::ExtraTurnScheduler,
    permanents: &mut Vec<PermanentControlRecord>,
) -> PlayerLeaveCleanupOutcome {
    let mut remaining_seats = seats.to_vec();
    let before_len = remaining_seats.len();
    remaining_seats.retain(|&p| p != departing);
    let removed_from_turn_order = remaining_seats.len() < before_len;
    scheduler.remove_player(departing);

    let mut exiled_owned = Vec::new();
    let mut reverted_control = Vec::new();
    let mut exiled_unrevertable = Vec::new();
    let mut survivors = Vec::new();

    for mut perm in permanents.drain(..) {
        if perm.owner == departing {
            // CR 800.4a + CR 702.26: owned objects leave the game even while phased out.
            exiled_owned.push(perm.object_id);
            continue;
        }
        perm.control_effects.retain(|&(_, p)| p != departing);
        if perm.controller == departing {
            if let Some(&(_, fallback_controller)) = perm.control_effects.last() {
                perm.controller = fallback_controller;
                reverted_control.push((perm.object_id, fallback_controller));
                survivors.push(perm);
            } else if perm.entered_via_stolen_cast {
                exiled_unrevertable.push(perm.object_id);
            } else {
                perm.controller = perm.owner;
                reverted_control.push((perm.object_id, perm.owner));
                survivors.push(perm);
            }
        } else {
            survivors.push(perm);
        }
    }

    *permanents = survivors;

    PlayerLeaveCleanupOutcome {
        exiled_owned,
        reverted_control,
        exiled_unrevertable,
        removed_from_turn_order,
        remaining_seats,
    }
}

/// Returns `true` when phasing protects a permanent from the given action (CR 702.26b).
///
/// Phased-out permanents are immune to targeting, combat, and board sweeps,
/// except when their owner leaves the game (CR 800.4a).
#[must_use]
pub const fn phased_out_blocks_action(
    phased_out: bool,
    _is_sweep_effect: bool,
    is_owner_leaving_game: bool,
) -> bool {
    phased_out && !is_owner_leaving_game
}
