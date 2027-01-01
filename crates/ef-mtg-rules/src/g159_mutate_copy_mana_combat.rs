//! Wave G159.2 clean-room rules parity module covering:
//! - Mutate and merged permanents (CR 727).
//! - Copy effects, Clone exceptions, and stack spell copying via Layer 1 (CR 707).
//! - Cost reduction, Affinity, Convoke, Delve, Evoke, Overload, and die-roll queue
//!   re-export (CR 601.2f / CR 702.41 / 51 / 66 / 74 / 96).
//! - Advanced combat keywords (Trample+Deathtouch, First/Double Strike, Lifelink,
//!   Menace, Indestructible, Infect/Wither) and defender-ordered damage replacement
//!   (CR 702.19 / 22 / 73 / 90 / 111, CR 616.1).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::combat::KeywordAbility;
use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, EffectiveCharacteristics, Layer,
    evaluate_layers,
};
use crate::mana::{Color, ColorIdentity};
use crate::zones::ZoneKind;

// Re-export the existing deterministic die-roll queue for Wave G callers.
pub use crate::random_and_choices::DieRollQueue as WaveGDieRollQueue;

// ---------------------------------------------------------------------------
// 1. Mutate & Merged Permanents (CR 727)
// ---------------------------------------------------------------------------

/// Placement chosen when a mutating creature spell merges onto a target (CR 727.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutatePlacement {
    /// Placed on top; sets name, types, colors, and P/T of the merged permanent.
    Over,
    /// Placed underneath; existing top card retains name, types, colors, and P/T.
    Under,
}

/// Single component card inside a merged permanent stack (CR 727.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateComponent {
    /// Component card object ID.
    pub object_id: ObjectId,
    /// Printed name.
    pub name: String,
    /// Printed power.
    pub power: i32,
    /// Printed toughness.
    pub toughness: i32,
    /// Subtypes (checked for `"Human"` restriction on mutate target).
    pub subtypes: Vec<String>,
    /// Rules abilities contributed to the merged permanent.
    pub abilities: Vec<String>,
}

/// Outcome of resolving a mutating creature spell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutateResolution {
    /// Spell merged onto the existing permanent stack.
    Merged,
    /// Target was missing at resolution; spell entered separately as a normal creature (CR 702.140b).
    ResolvedSeparatelyAsCreature(MutateComponent),
}

/// Errors returned when validating a mutate target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MutateError {
    /// Mutate may only target a non-Human creature (CR 702.140a).
    #[error("cannot mutate onto Human creature {object_id}")]
    TargetIsHuman { object_id: ObjectId },
}

/// Merged permanent representing one or more cards combined via Mutate (CR 727).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedPermanent {
    /// Component cards ordered top-to-bottom (`components[0]` is the topmost card).
    pub components: Vec<MutateComponent>,
}

impl MergedPermanent {
    /// Creates a single-card permanent ready to be mutated onto.
    #[must_use]
    pub fn new(base: MutateComponent) -> Self {
        Self {
            components: vec![base],
        }
    }

    /// Returns the topmost card defining the merged permanent's characteristics (CR 727.2a).
    #[must_use]
    pub fn top(&self) -> &MutateComponent {
        &self.components[0]
    }

    /// Returns `true` when the topmost card has the `Human` subtype.
    #[must_use]
    pub fn top_is_human(&self) -> bool {
        self.top()
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("human"))
    }

    /// Resolves a mutating creature spell onto this permanent.
    pub fn resolve_mutate(
        &mut self,
        incoming: MutateComponent,
        placement: MutatePlacement,
        target_present: bool,
    ) -> Result<MutateResolution, MutateError> {
        if !target_present {
            return Ok(MutateResolution::ResolvedSeparatelyAsCreature(incoming));
        }
        if self.top_is_human() {
            return Err(MutateError::TargetIsHuman {
                object_id: self.top().object_id,
            });
        }
        match placement {
            MutatePlacement::Over => self.components.insert(0, incoming),
            MutatePlacement::Under => self.components.push(incoming),
        }
        Ok(MutateResolution::Merged)
    }

    /// Combined abilities contributed by every card in the merged stack (CR 727.2b).
    #[must_use]
    pub fn merged_abilities(&self) -> Vec<String> {
        let mut out = Vec::new();
        for comp in &self.components {
            out.extend(comp.abilities.iter().cloned());
        }
        out
    }

    /// Splits a merged permanent leaving the battlefield into individual cards,
    /// all routed to `destination` (CR 727.3).
    #[must_use]
    pub fn leave_battlefield(&self, destination: ZoneKind) -> Vec<(ObjectId, ZoneKind)> {
        self.components
            .iter()
            .map(|c| (c.object_id, destination))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// 2. Copy Effects, Clone Exceptions & Stack Spell Copies (CR 707)
// ---------------------------------------------------------------------------

/// Copiable values of a permanent or token (CR 707.2).
/// Excludes non-copiable state such as counters, marked damage, and attachments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiableObject {
    /// Copiable name.
    pub name: String,
    /// Copiable types/subtypes.
    pub types: Vec<String>,
    /// Copiable color mask.
    pub colors: ColorIdentity,
    /// Copiable keyword abilities.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Copiable base power.
    pub power: i32,
    /// Copiable base toughness.
    pub toughness: i32,
    /// Whether the source object is legendary.
    pub is_legendary: bool,
    /// Whether the source object is a token.
    pub is_token: bool,
}

/// Modifications applied by `"except ..."` clauses on copy effects (CR 707.9).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyException {
    /// Optional replacement name (e.g., Spark Double / Sakashima).
    pub override_name: Option<String>,
    /// Additional types appended (e.g., Phyrexian Metamorph adds `"Artifact"`).
    pub add_types: Vec<String>,
    /// Removes the Legendary supertype when `true`.
    pub not_legendary: bool,
    /// Additional keywords granted (e.g., haste or flying).
    pub add_keywords: BTreeSet<KeywordAbility>,
}

/// Result of applying a Layer 1 copy effect via [`evaluate_layers`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedPermanentOutcome {
    /// Effective characteristics after Layer 1 copy + exception overrides.
    pub characteristics: EffectiveCharacteristics,
    /// Effective legendary status after `not_legendary` exception.
    pub is_legendary: bool,
    /// Always `0`: counters are never copiable (CR 707.2).
    pub copied_counters: u32,
    /// Always `0`: marked damage is never copiable (CR 707.2).
    pub copied_damage: u32,
    /// Always `0`: attachments are never copiable (CR 707.2).
    pub copied_attachments: u32,
}

/// Applies a CR 707 Layer 1 copy effect with `"except ..."` overrides, delegating
/// evaluation to [`evaluate_layers`].
#[must_use]
pub fn copy_permanent_via_layer1(
    clone_id: ObjectId,
    controller: PlayerId,
    source: &CopiableObject,
    exception: &CopyException,
) -> CopiedPermanentOutcome {
    let base = BaseCharacteristics {
        object_id: clone_id,
        name: "Clone".to_owned(),
        controller,
        types: vec!["Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::Blue),
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };

    let mut copied_types = source.types.clone();
    if exception.not_legendary {
        // CR 707.9b: "except it isn't legendary" removes the Legendary supertype
        // from copied types so characteristics stay consistent with `is_legendary`.
        copied_types.retain(|t| !t.eq_ignore_ascii_case("legendary"));
    }
    for extra in &exception.add_types {
        if !copied_types.contains(extra) {
            copied_types.push(extra.clone());
        }
    }
    let mut copied_keywords = source.keywords.clone();
    copied_keywords.extend(exception.add_keywords.iter().copied());
    let copied_name = exception
        .override_name
        .clone()
        .unwrap_or_else(|| source.name.clone());

    let effect = ContinuousEffect {
        id: 1,
        source: clone_id,
        timestamp: 1,
        layer: Layer::Copy,
        target: clone_id,
        effect: EffectModification::CopyFrom {
            name: copied_name,
            types: copied_types,
            colors: source.colors,
            keywords: copied_keywords,
            power: source.power,
            toughness: source.toughness,
        },
    };

    let characteristics = evaluate_layers(&base, &[effect]);
    let is_legendary = source.is_legendary && !exception.not_legendary;

    CopiedPermanentOutcome {
        characteristics,
        is_legendary,
        copied_counters: 0,
        copied_damage: 0,
        copied_attachments: 0,
    }
}

/// Spell on the stack eligible to be copied (Storm / Fork / Reverberate, CR 707.10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackSpellToCopy {
    /// Original spell object ID.
    pub original_id: ObjectId,
    /// Card definition ID.
    pub card_def_id: CardDefId,
    /// Chosen value of `X` (preserved verbatim on copies, CR 707.10).
    pub x_value: u32,
    /// Chosen targets on the original spell.
    pub targets: Vec<ObjectId>,
}

/// Copy created on the stack (CR 707.10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedStackSpell {
    /// Fresh object ID for the stack copy.
    pub copy_id: ObjectId,
    /// Copied card definition ID.
    pub card_def_id: CardDefId,
    /// Preserved `X` value.
    pub x_value: u32,
    /// Selected targets (new targets if supplied, else original targets).
    pub targets: Vec<ObjectId>,
    /// Always `false`: copying a spell does NOT trigger `"when you cast"` abilities (CR 707.10).
    pub triggered_on_cast: bool,
    /// Always `true`: stack copies are not represented by cards.
    pub is_copy: bool,
}

/// Creates a copy of a spell on the stack, preserving `X` and optionally retargeting.
#[must_use]
pub fn copy_spell_on_stack(
    original: &StackSpellToCopy,
    copy_id: ObjectId,
    new_targets: Option<Vec<ObjectId>>,
) -> CopiedStackSpell {
    CopiedStackSpell {
        copy_id,
        card_def_id: original.card_def_id.clone(),
        x_value: original.x_value,
        targets: new_targets.unwrap_or_else(|| original.targets.clone()),
        triggered_on_cast: false,
        is_copy: true,
    }
}

// ---------------------------------------------------------------------------
// 3. Affinity, Convoke, Delve, Evoke, Overload (CR 601.2f / 702.41/51/66/74/96)
// ---------------------------------------------------------------------------

/// Input specification for advanced spell cost payments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvancedSpellCostSpec {
    /// Base generic mana component.
    pub generic: u32,
    /// Base colored mana pips.
    pub colored: BTreeMap<Color, u32>,
    /// Optional Evoke alternate cost `(generic, colored)` replacing base cost.
    pub evoke_cost: Option<(u32, BTreeMap<Color, u32>)>,
    /// Affinity generic reduction count (e.g. number of artifacts controlled).
    pub affinity_count: u32,
    /// Additional flat generic cost reductions.
    pub flat_generic_reduction: u32,
    /// Number of graveyard cards exiled via Delve (generic only, CR 702.66a).
    pub delve_exile_count: u32,
    /// Creatures tapped via Convoke (`Some(c)` pays color `c` or generic; `None` pays generic).
    pub convoke_taps: Vec<Option<Color>>,
    /// Whether Overload alternate cost is active (CR 702.96a).
    pub overload_active: bool,
}

/// Calculated remaining mana payment after reductions, Delve, and Convoke.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvancedSpellCostResult {
    /// Remaining generic mana to pay (floored at `0`).
    pub remaining_generic: u32,
    /// Remaining colored mana pips to pay.
    pub remaining_colored: BTreeMap<Color, u32>,
    /// `true` when Evoke was used and an ETB sacrifice trigger must fire (CR 702.74a).
    pub evoke_triggers_sacrifice: bool,
    /// `true` when Overload replaces `"target"` with `"each"` (CR 702.96a).
    pub overload_active: bool,
}

/// Computes remaining mana after Affinity, flat reduction, Delve, Convoke, and Evoke.
#[must_use]
pub fn compute_advanced_spell_cost(spec: &AdvancedSpellCostSpec) -> AdvancedSpellCostResult {
    let (mut generic, mut colored, evoke_triggers_sacrifice) = match &spec.evoke_cost {
        Some((g, c)) => (*g, c.clone(), true),
        None => (spec.generic, spec.colored.clone(), false),
    };

    // Generic-only reductions never touch colored pips (CR 601.2f).
    generic = generic
        .saturating_sub(spec.affinity_count)
        .saturating_sub(spec.flat_generic_reduction)
        .saturating_sub(spec.delve_exile_count);

    // Convoke taps pay a matching colored pip first, otherwise reduce generic by 1 (CR 702.51a).
    for tap in &spec.convoke_taps {
        match tap {
            Some(color) => {
                let entry = colored.get(color).copied().unwrap_or(0);
                if entry > 0 {
                    if entry == 1 {
                        let _ = colored.remove(color);
                    } else {
                        let _ = colored.insert(*color, entry - 1);
                    }
                } else {
                    generic = generic.saturating_sub(1);
                }
            }
            None => {
                generic = generic.saturating_sub(1);
            }
        }
    }

    colored.retain(|_, v| *v > 0);
    AdvancedSpellCostResult {
        remaining_generic: generic,
        remaining_colored: colored,
        evoke_triggers_sacrifice,
        overload_active: spec.overload_active,
    }
}

/// Rewrites whole-word `"target"` -> `"each"` when Overload is active (CR 702.96a).
#[must_use]
pub fn overload_rewrite_text(rules_text: &str, overloaded: bool) -> String {
    if !overloaded {
        return rules_text.to_owned();
    }
    let mut out = String::with_capacity(rules_text.len());
    let mut rest = rules_text;
    while !rest.is_empty() {
        let lower = rest.to_ascii_lowercase();
        let Some(idx) = lower.find("target") else {
            out.push_str(rest);
            break;
        };
        let before_ok = rest[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_idx = idx + 6;
        let after_ok = rest[after_idx..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        out.push_str(&rest[..idx]);
        if before_ok && after_ok {
            let first = rest[idx..].chars().next().unwrap_or('t');
            if first.is_ascii_uppercase() {
                out.push_str("Each");
            } else {
                out.push_str("each");
            }
        } else {
            out.push_str(&rest[idx..after_idx]);
        }
        rest = &rest[after_idx..];
    }
    out
}

// ---------------------------------------------------------------------------
// 4. Advanced Combat Keywords & Damage Replacement (CR 702.19/22/73/90/111)
// ---------------------------------------------------------------------------

/// Mode describing how a source deals damage (normal, Wither, or Infect).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DamageSourceKind {
    /// Normal marked damage to creatures and life loss to players.
    #[default]
    Normal,
    /// Wither (CR 702.80): deals damage to creatures as `-1/-1` counters.
    Wither,
    /// Infect (CR 702.90): `-1/-1` counters to creatures and poison counters to players.
    Infect,
}

/// Attacker descriptor for Wave G combat strike resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveGAttacker {
    /// Effective power.
    pub power: i32,
    /// Active keywords (reusing `combat::KeywordAbility`).
    pub keywords: BTreeSet<KeywordAbility>,
    /// Whether attacker has double strike (CR 702.4).
    pub double_strike: bool,
    /// Damage source kind (`Normal`, `Wither`, or `Infect`).
    pub damage_kind: DamageSourceKind,
}

/// Blocker descriptor for Wave G combat strike resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveGBlocker {
    /// Base effective toughness before newly assigned `-1/-1` counters.
    pub toughness: i32,
    /// Damage already marked on this blocker.
    pub marked_damage: u32,
    /// Whether this blocker has indestructible (CR 702.12).
    pub indestructible: bool,
}

/// Summary of a single combat damage sub-step for one attacker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatStrikeSummary {
    /// Marked damage dealt to each blocker (for `Normal` damage).
    pub blocker_marked_damage: Vec<u32>,
    /// `-1/-1` counters placed on each blocker (for `Wither` / `Infect`).
    pub blocker_minus_counters: Vec<u32>,
    /// Whether each blocker is destroyed by SBAs after this strike.
    pub blockers_destroyed: Vec<bool>,
    /// Normal combat damage spilled through to defending player.
    pub player_damage: u32,
    /// Poison counters dealt to defending player (for `Infect`).
    pub poison_counters: u32,
    /// Life gained by attacker's controller (for `Lifelink`).
    pub controller_life_gain: u32,
    /// Whether the block count satisfies Menace (CR 702.111).
    pub menace_legal: bool,
}

/// Evaluates whether an attacker participates in the given combat damage step.
#[must_use]
pub fn attacker_strikes_in_step(attacker: &WaveGAttacker, first_strike_step: bool) -> bool {
    let has_fs = attacker.keywords.contains(&KeywordAbility::FirstStrike);
    if first_strike_step {
        has_fs || attacker.double_strike
    } else {
        !has_fs || attacker.double_strike
    }
}

/// Resolves one combat damage sub-step for `attacker` against `blockers` (CR 510 / CR 702).
#[must_use]
pub fn resolve_wave_g_strike(
    attacker: &WaveGAttacker,
    blockers: &[WaveGBlocker],
    first_strike_step: bool,
) -> CombatStrikeSummary {
    let has_menace = attacker.keywords.contains(&KeywordAbility::Menace);
    let menace_legal = !has_menace || blockers.is_empty() || blockers.len() >= 2;
    let count = blockers.len();

    if !attacker_strikes_in_step(attacker, first_strike_step) || attacker.power <= 0 {
        return CombatStrikeSummary {
            blocker_marked_damage: vec![0; count],
            blocker_minus_counters: vec![0; count],
            blockers_destroyed: vec![false; count],
            player_damage: 0,
            poison_counters: 0,
            controller_life_gain: 0,
            menace_legal,
        };
    }

    let has_deathtouch = attacker.keywords.contains(&KeywordAbility::Deathtouch);
    let has_trample = attacker.keywords.contains(&KeywordAbility::Trample);
    let has_lifelink = attacker.keywords.contains(&KeywordAbility::Lifelink);

    let mut remaining = u32::try_from(attacker.power).unwrap_or(0);
    let mut blocker_marked_damage = vec![0u32; count];
    let mut blocker_minus_counters = vec![0u32; count];
    let mut blockers_destroyed = vec![false; count];
    let mut total_dealt = 0u32;

    for (idx, blocker) in blockers.iter().enumerate() {
        if remaining == 0 {
            break;
        }
        let eff_t = u32::try_from(blocker.toughness.max(0)).unwrap_or(0);
        let lethal = if has_deathtouch {
            1
        } else {
            eff_t.saturating_sub(blocker.marked_damage)
        };
        let assign = if idx + 1 == count && !has_trample {
            remaining
        } else {
            remaining.min(lethal)
        };
        remaining = remaining.saturating_sub(assign);
        total_dealt = total_dealt.saturating_add(assign);

        match attacker.damage_kind {
            DamageSourceKind::Normal => {
                blocker_marked_damage[idx] = assign;
                let total_marked = blocker.marked_damage.saturating_add(assign);
                let lethal_hit =
                    (assign > 0 && has_deathtouch) || (eff_t > 0 && total_marked >= eff_t);
                blockers_destroyed[idx] = lethal_hit && !blocker.indestructible;
            }
            DamageSourceKind::Wither | DamageSourceKind::Infect => {
                blocker_minus_counters[idx] = assign;
                let new_toughness = blocker
                    .toughness
                    .saturating_sub(i32::try_from(assign).unwrap_or(i32::MAX));
                let lethal_deathtouch = assign > 0 && has_deathtouch && !blocker.indestructible;
                // CR 704.5f: zero or less toughness kills even indestructible creatures.
                // CR 704.5h: nonzero damage from a deathtouch source kills non-indestructible creatures.
                blockers_destroyed[idx] = new_toughness <= 0 || lethal_deathtouch;
            }
        }
    }

    let overflow_to_player = if blockers.is_empty() || has_trample {
        remaining
    } else {
        0
    };
    total_dealt = total_dealt.saturating_add(overflow_to_player);

    let (player_damage, poison_counters) = if attacker.damage_kind == DamageSourceKind::Infect {
        (0, overflow_to_player)
    } else {
        (overflow_to_player, 0)
    };
    let controller_life_gain = if has_lifelink { total_dealt } else { 0 };

    CombatStrikeSummary {
        blocker_marked_damage,
        blocker_minus_counters,
        blockers_destroyed,
        player_damage,
        poison_counters,
        controller_life_gain,
        menace_legal,
    }
}

/// Reason a permanent would be destroyed or removed when testing indestructible (CR 702.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestructionEventKind {
    /// Lethal marked damage (CR 704.5g).
    LethalDamage,
    /// Effect explicitly saying "destroy" (CR 701.7).
    DestroyEffect,
    /// Effective toughness reduced to 0 or less via `-X/-X` or `-1/-1` counters (CR 704.5f).
    ZeroToughness,
    /// Sacrifice (CR 701.17).
    Sacrifice,
}

/// Evaluates whether a permanent with optional `indestructible` survives `event` (CR 702.12).
#[must_use]
pub const fn indestructible_survives(indestructible: bool, event: DestructionEventKind) -> bool {
    match event {
        DestructionEventKind::LethalDamage | DestructionEventKind::DestroyEffect => indestructible,
        DestructionEventKind::ZeroToughness | DestructionEventKind::Sacrifice => false,
    }
}

/// Defender-ordered damage replacement effect (CR 616.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefenderDamageReplacement {
    /// Doubles incoming damage.
    Double,
    /// Prevents up to `u32` damage (floored at `0`).
    Prevent(u32),
    /// Adds flat bonus damage.
    Add(u32),
}

/// Applies defender-chosen damage replacement effects in exact order (CR 616.1).
#[must_use]
pub fn apply_defender_damage_replacements(
    initial_damage: u32,
    order: &[DefenderDamageReplacement],
) -> u32 {
    let mut dmg = initial_damage;
    for step in order {
        dmg = match step {
            DefenderDamageReplacement::Double => dmg.saturating_mul(2),
            DefenderDamageReplacement::Prevent(n) => dmg.saturating_sub(*n),
            DefenderDamageReplacement::Add(n) => dmg.saturating_add(*n),
        };
    }
    dmg
}
