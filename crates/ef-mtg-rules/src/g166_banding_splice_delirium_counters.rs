//! Wave L clean-room MTG/Commander mechanics kernel (`g166_banding_splice_delirium_counters`).
//!
//! Covers 4 CR-cited subsystems while reusing existing `ef-mtg-rules` types:
//! 1. **Banding, Rampage, Provoke & Lure Combat Assignment** (CR 702.22, CR 702.23, CR 702.39).
//! 2. **Splice onto Arcane/Instant, Cipher, Soulbond & Conspire** (CR 702.47, 702.78, 702.95, 702.99)
//!    reusing [`ManaCost`], [`ManaPool`], [`ColorIdentity`], and [`KeywordAbility`].
//! 3. **Delirium, Threshold, Descend 4/8 & Metalcraft Zone-Counting Predicates** (CR 207.2c).
//! 4. **Energy, Experience, Rad, Stun & Oil Counters + Proliferate/Toxic/Corrupted**
//!    (CR 122.1, CR 701.27, CR 702.164) reusing [`CounterKind`] and [`LETHAL_POISON_COUNTERS`].

#![forbid(unsafe_code)]

use crate::combat::KeywordAbility;
use crate::ids::{ObjectId, PlayerId};
use crate::mana::{ColorIdentity, ManaCost, ManaPool};
use crate::state::{CounterKind, LETHAL_POISON_COUNTERS, TapState};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// Corrupted poison counter threshold (CR 702.164 / Phyrexia: All Will Be One).
pub const CORRUPTED_POISON_THRESHOLD: u32 = 3;

/// Delirium distinct card-type threshold in a graveyard.
pub const DELIRIUM_TYPE_THRESHOLD: usize = 4;

/// Threshold card count in a graveyard.
pub const THRESHOLD_CARD_COUNT: usize = 7;

/// Descend 4 permanent-card threshold in a graveyard.
pub const DESCEND_4_THRESHOLD: usize = 4;

/// Descend 8 permanent-card threshold in a graveyard.
pub const DESCEND_8_THRESHOLD: usize = 8;

/// Metalcraft controlled artifact threshold.
pub const METALCRAFT_ARTIFACT_THRESHOLD: usize = 3;

// ============================================================================
// 1. Banding, Rampage, Provoke & Lure (CR 702.22, CR 702.23, CR 702.39)
// ============================================================================

/// Combat creature metadata used for Wave L Banding/Rampage/Provoke/Lure checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveLCombatCreature {
    /// Creature object identifier.
    pub object_id: ObjectId,
    /// Controlling player.
    pub controller: PlayerId,
    /// Current power.
    pub power: i32,
    /// Current toughness.
    pub toughness: i32,
    /// Whether the creature has Banding (CR 702.22).
    pub banding: bool,
    /// Rampage N magnitude (0 if absent, CR 702.23).
    pub rampage: u32,
    /// Whether the creature has Provoke (CR 702.39).
    pub provoke: bool,
    /// Whether the creature has a Lure ("all able must block") effect.
    pub lure: bool,
    /// Current tap state reusing [`TapState`].
    pub tap_state: TapState,
    /// Whether the creature is forced to block the provoking attacker if able.
    pub must_block_target: Option<ObjectId>,
}

/// Errors raised when validating Banding or damage distribution rules.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BandingError {
    /// Band cannot be empty.
    #[error("band cannot be empty")]
    EmptyBand,
    /// CR 702.22c: an attacking band may include at most one creature without Banding.
    #[error("attacking band contains {non_banding_count} non-banding creatures (max 1)")]
    TooManyNonBandingAttackers { non_banding_count: usize },
    /// Damage assignment total does not match incoming combat damage.
    #[error("assigned damage {assigned} does not match incoming damage {expected}")]
    DamageSumMismatch { expected: u32, assigned: u32 },
    /// Damage assigned to a creature not belonging to the band.
    #[error("creature {object_id} is not a member of the band")]
    NonMemberTarget { object_id: ObjectId },
    /// Attacker attempted to override damage division when defender has Banding control.
    #[error("defender controls damage distribution via banding override")]
    DefenderControlsDistribution,
}

/// Validates an attacking band per CR 702.22c (any number of Banding creatures + at most one non-Banding).
pub fn validate_attacking_band(members: &[WaveLCombatCreature]) -> Result<(), BandingError> {
    if members.is_empty() {
        return Err(BandingError::EmptyBand);
    }
    if members.len() == 1 {
        return Ok(());
    }
    let non_banding_count = members.iter().filter(|m| !m.banding).count();
    if non_banding_count > 1 {
        return Err(BandingError::TooManyNonBandingAttackers { non_banding_count });
    }
    Ok(())
}

/// Evaluates whether a blocking group includes a Banding creature (CR 702.22j),
/// granting the defending player control over incoming combat damage division.
pub fn validate_blocking_band(blockers: &[WaveLCombatCreature]) -> Result<bool, BandingError> {
    if blockers.is_empty() {
        return Err(BandingError::EmptyBand);
    }
    Ok(blockers.iter().any(|b| b.banding))
}

/// Distributes incoming combat damage across a band, verifying exact sum and membership.
/// When `defender_override` is `true`, the defender's chosen assignments govern distribution.
pub fn distribute_band_damage(
    total_damage: u32,
    members: &[WaveLCombatCreature],
    defender_override: bool,
    requested_by_defender: bool,
    chosen_assignments: &[(ObjectId, u32)],
) -> Result<BTreeMap<ObjectId, u32>, BandingError> {
    if members.is_empty() {
        return Err(BandingError::EmptyBand);
    }
    if defender_override && !requested_by_defender {
        return Err(BandingError::DefenderControlsDistribution);
    }
    let valid_ids: BTreeSet<ObjectId> = members.iter().map(|m| m.object_id).collect();
    let mut out: BTreeMap<ObjectId, u32> = BTreeMap::new();
    let mut sum = 0u32;
    for &(id, dmg) in chosen_assignments {
        if !valid_ids.contains(&id) {
            return Err(BandingError::NonMemberTarget { object_id: id });
        }
        let entry = out.entry(id).or_insert(0);
        *entry = entry.saturating_add(dmg);
        sum = sum.saturating_add(dmg);
    }
    if sum != total_damage {
        return Err(BandingError::DamageSumMismatch {
            expected: total_damage,
            assigned: sum,
        });
    }
    Ok(out)
}

/// Computes Rampage N bonus (`+N/+N` for each creature blocking beyond the first, CR 702.23).
#[must_use]
pub fn evaluate_rampage_bonus(rampage: u32, blocker_count: usize) -> (i32, i32) {
    if rampage == 0 || blocker_count <= 1 {
        return (0, 0);
    }
    let extra = u32::try_from(blocker_count - 1).unwrap_or(u32::MAX);
    let bonus = i32::try_from(rampage.saturating_mul(extra)).unwrap_or(i32::MAX);
    (bonus, bonus)
}

/// Triggers Provoke (CR 702.39): untaps `target` if tapped and marks it required to block `attacker_id`.
pub fn apply_provoke(attacker_id: ObjectId, target: &mut WaveLCombatCreature) -> bool {
    let was_tapped = target.tap_state == TapState::Tapped;
    target.tap_state = TapState::Untapped;
    target.must_block_target = Some(attacker_id);
    was_tapped
}

/// Errors raised when validating Lure or Provoke mandatory-block assignments.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LureError {
    /// An able blocker failed to block the Lure/Provoke attacker.
    #[error("blocker {blocker_id} must block attacker {attacker_id} if able")]
    RequiredBlockerMissing {
        blocker_id: ObjectId,
        attacker_id: ObjectId,
    },
}

/// Validates that every creature in `able_blockers` blocks `lure_attacker_id` when `lure_active`
/// is `true` (CR 509.1c).
pub fn validate_lure_blocks(
    lure_attacker_id: ObjectId,
    lure_active: bool,
    able_blockers: &[ObjectId],
    declared_blocks: &[(ObjectId, ObjectId)],
) -> Result<(), LureError> {
    if !lure_active {
        return Ok(());
    }
    let blocking_lure: BTreeSet<ObjectId> = declared_blocks
        .iter()
        .filter_map(|&(blocker, attacker)| (attacker == lure_attacker_id).then_some(blocker))
        .collect();
    for &blocker_id in able_blockers {
        if !blocking_lure.contains(&blocker_id) {
            return Err(LureError::RequiredBlockerMissing {
                blocker_id,
                attacker_id: lure_attacker_id,
            });
        }
    }
    Ok(())
}

// ============================================================================
// 2. Splice, Cipher, Soulbond & Conspire (CR 702.47, 702.78, 702.95, 702.99)
// ============================================================================

/// Outcome of splicing a card from hand onto a spell on the stack (CR 702.47).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpliceOutcome {
    /// Card spliced onto the host spell (remains in owner's hand).
    pub spliced_card_id: ObjectId,
    /// Combined total mana cost paid atomically.
    pub total_cost: ManaCost,
    /// Combined mana value paid.
    pub total_mana_value: u32,
    /// Whether the spliced card stayed in hand (always `true` per CR 702.47a).
    pub card_remained_in_hand: bool,
}

/// Errors raised during Splice onto Arcane/Instant validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SpliceError {
    /// Base spell does not share the required subtype (e.g. `Arcane` or `Instant`).
    #[error("base spell lacks required splice subtype '{required}'")]
    SubtypeMismatch { required: String },
    /// Player cannot pay the combined base + splice mana cost.
    #[error("insufficient mana to pay combined splice cost of mana value {total_mana_value}")]
    InsufficientMana { total_mana_value: u32 },
}

/// Validates and atomically pays a Splice cost onto a matching spell while keeping the
/// spliced card in hand (CR 702.47a).
pub fn splice_onto_spell(
    base_cost: &ManaCost,
    base_subtypes: &[&str],
    required_subtype: &str,
    splice_cost: &ManaCost,
    splice_card_id: ObjectId,
    pool: &mut ManaPool,
) -> Result<SpliceOutcome, SpliceError> {
    let matches_subtype = base_subtypes
        .iter()
        .any(|s| s.eq_ignore_ascii_case(required_subtype));
    if !matches_subtype {
        return Err(SpliceError::SubtypeMismatch {
            required: required_subtype.to_owned(),
        });
    }
    let mut symbols = base_cost.symbols.clone();
    symbols.extend(splice_cost.symbols.iter().cloned());
    let total_cost = ManaCost::new(symbols);
    let total_mana_value = total_cost.mana_value();

    let mut working = *pool;
    if working.spend_cost(&total_cost).is_err() {
        return Err(SpliceError::InsufficientMana { total_mana_value });
    }
    *pool = working;

    Ok(SpliceOutcome {
        spliced_card_id: splice_card_id,
        total_cost,
        total_mana_value,
        card_remained_in_hand: true,
    })
}

/// Cipher encoded-spell state (CR 702.99).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CipherEncodedSpell {
    /// Exiled Cipher card object ID.
    pub spell_id: ObjectId,
    /// Creature currently encoded with this card, if any.
    pub encoded_on: Option<ObjectId>,
    /// Number of free copies triggered via combat damage.
    pub copies_cast: u32,
}

impl CipherEncodedSpell {
    /// Creates an exiled Cipher spell awaiting encoding onto a creature.
    #[must_use]
    pub const fn new_exiled(spell_id: ObjectId) -> Self {
        Self {
            spell_id,
            encoded_on: None,
            copies_cast: 0,
        }
    }

    /// Encodes the exiled Cipher card onto `creature_id`.
    pub const fn encode_on(&mut self, creature_id: ObjectId) {
        self.encoded_on = Some(creature_id);
    }

    /// Fires a free Cipher copy when `attacker_id` deals combat damage to a player.
    pub fn on_combat_damage_to_player(&mut self, attacker_id: ObjectId) -> bool {
        if self.encoded_on == Some(attacker_id) {
            self.copies_cast = self.copies_cast.saturating_add(1);
            true
        } else {
            false
        }
    }

    /// Clears the encoding if the encoded creature leaves the battlefield.
    pub fn on_host_left_battlefield(&mut self, left_id: ObjectId) -> bool {
        if self.encoded_on == Some(left_id) {
            self.encoded_on = None;
            true
        } else {
            false
        }
    }
}

/// Active Soulbond pairing sharing bonuses and keywords while both creatures remain (CR 702.95).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoulbondPair {
    /// First paired creature.
    pub first: ObjectId,
    /// Second paired creature.
    pub second: ObjectId,
    /// Whether the pairing is currently active.
    pub active: bool,
    /// Shared power bonus while paired.
    pub shared_power_bonus: i32,
    /// Shared toughness bonus while paired.
    pub shared_toughness_bonus: i32,
    /// Shared keywords granted to both paired creatures.
    pub shared_keywords: Vec<KeywordAbility>,
}

impl SoulbondPair {
    /// Pairs two distinct creatures if neither is already paired.
    pub fn try_pair(
        first: ObjectId,
        second: ObjectId,
        first_already_paired: bool,
        second_already_paired: bool,
        shared_power_bonus: i32,
        shared_toughness_bonus: i32,
        shared_keywords: Vec<KeywordAbility>,
    ) -> Option<Self> {
        if first == second || first_already_paired || second_already_paired {
            return None;
        }
        Some(Self {
            first,
            second,
            active: true,
            shared_power_bonus,
            shared_toughness_bonus,
            shared_keywords,
        })
    }

    /// Unpairs cleanly when either creature leaves the battlefield or changes controller.
    pub fn on_member_departed(&mut self, departed: ObjectId) -> bool {
        if self.active && (self.first == departed || self.second == departed) {
            self.active = false;
            true
        } else {
            false
        }
    }

    /// Effective `(power_bonus, toughness_bonus)` currently active for `creature`.
    #[must_use]
    pub fn active_stat_bonus(&self, creature: ObjectId) -> (i32, i32) {
        if self.active && (self.first == creature || self.second == creature) {
            (self.shared_power_bonus, self.shared_toughness_bonus)
        } else {
            (0, 0)
        }
    }
}

/// Errors raised when validating Conspire (CR 702.78).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConspireError {
    /// Conspire requires exactly two distinct untapped creatures sharing a color with the spell.
    #[error("conspire requires 2 distinct untapped creatures sharing a color (got {valid})")]
    InsufficientCreatures { valid: usize },
}

/// Outcome of successfully paying Conspire (CR 702.78).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConspireOutcome {
    /// Original spell copied.
    pub original_spell_id: ObjectId,
    /// Two creatures tapped to pay Conspire.
    pub tapped_creatures: [ObjectId; 2],
    /// Number of copies put onto the stack (1 per Conspire instance).
    pub stack_copies_created: u32,
}

/// Validates and records paying Conspire by tapping two distinct untapped creatures
/// that each share a color with `spell_colors` (CR 702.78a).
pub fn resolve_conspire(
    original_spell_id: ObjectId,
    spell_colors: ColorIdentity,
    candidates: &[(ObjectId, ColorIdentity, bool)],
) -> Result<ConspireOutcome, ConspireError> {
    let mut picked: Vec<ObjectId> = Vec::with_capacity(2);
    for &(id, colors, is_tapped) in candidates {
        if is_tapped || picked.contains(&id) {
            continue;
        }
        let shares_color = crate::mana::Color::ALL
            .into_iter()
            .any(|c| spell_colors.contains(c) && colors.contains(c));
        if shares_color {
            picked.push(id);
            if picked.len() == 2 {
                break;
            }
        }
    }
    if picked.len() < 2 {
        return Err(ConspireError::InsufficientCreatures {
            valid: picked.len(),
        });
    }
    Ok(ConspireOutcome {
        original_spell_id,
        tapped_creatures: [picked[0], picked[1]],
        stack_copies_created: 1,
    })
}

// ============================================================================
// 3. Delirium, Threshold, Descend 4/8 & Metalcraft (CR 207.2c)
// ============================================================================

/// Canonical card types counted for Delirium and Descend predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardTypeKind {
    Artifact,
    Battle,
    Creature,
    Enchantment,
    Instant,
    Kindred,
    Land,
    Planeswalker,
    Sorcery,
}

impl CardTypeKind {
    /// Returns `true` for permanent card types counted by Descend 4/8.
    #[must_use]
    pub const fn is_permanent_type(self) -> bool {
        matches!(
            self,
            Self::Artifact
                | Self::Battle
                | Self::Creature
                | Self::Enchantment
                | Self::Land
                | Self::Planeswalker
        )
    }
}

/// Minimal graveyard card snapshot for zone-counting predicate checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraveyardCardRecord {
    /// Card object ID.
    pub object_id: ObjectId,
    /// Printed card types (multi-type cards like Artifact Creature count all types).
    pub types: Vec<CardTypeKind>,
}

/// Zone-counting predicate kinds evaluated by [`evaluate_zone_predicates`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZonePredicateKind {
    /// Delirium active (`>= 4` distinct card types in graveyard).
    Delirium,
    /// Threshold active (`>= 7` cards in graveyard).
    Threshold,
    /// Descend 4 active (`>= 4` permanent cards in graveyard).
    Descend4,
    /// Descend 8 active (`>= 8` permanent cards in graveyard).
    Descend8,
    /// Metalcraft active (`>= 3` artifacts controlled).
    Metalcraft,
}

/// Evaluated zone-counting predicates for Delirium, Threshold, Descend 4/8, and Metalcraft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZonePredicateReport {
    /// Total cards in the graveyard.
    pub graveyard_count: usize,
    /// Distinct card types across all cards in the graveyard.
    pub distinct_card_types: usize,
    /// Number of permanent cards in the graveyard.
    pub permanent_card_count: usize,
    /// Number of artifacts currently controlled on the battlefield.
    pub controlled_artifacts: usize,
    /// Set of active predicates.
    pub active_predicates: BTreeSet<ZonePredicateKind>,
}

impl ZonePredicateReport {
    /// Returns `true` when Delirium (`>= 4` distinct card types) is active.
    #[must_use]
    pub fn delirium(&self) -> bool {
        self.active_predicates
            .contains(&ZonePredicateKind::Delirium)
    }

    /// Returns `true` when Threshold (`>= 7` graveyard cards) is active.
    #[must_use]
    pub fn threshold(&self) -> bool {
        self.active_predicates
            .contains(&ZonePredicateKind::Threshold)
    }

    /// Returns `true` when Descend 4 (`>= 4` permanent cards) is active.
    #[must_use]
    pub fn descend_4(&self) -> bool {
        self.active_predicates
            .contains(&ZonePredicateKind::Descend4)
    }

    /// Returns `true` when Descend 8 (`>= 8` permanent cards) is active.
    #[must_use]
    pub fn descend_8(&self) -> bool {
        self.active_predicates
            .contains(&ZonePredicateKind::Descend8)
    }

    /// Returns `true` when Metalcraft (`>= 3` artifacts) is active.
    #[must_use]
    pub fn metalcraft(&self) -> bool {
        self.active_predicates
            .contains(&ZonePredicateKind::Metalcraft)
    }
}

/// Evaluates Delirium, Threshold, Descend 4/8, and Metalcraft deterministically.
#[must_use]
pub fn evaluate_zone_predicates(
    graveyard: &[GraveyardCardRecord],
    controlled_artifacts: usize,
) -> ZonePredicateReport {
    let mut distinct_types: BTreeSet<CardTypeKind> = BTreeSet::new();
    let mut permanent_card_count = 0usize;
    for card in graveyard {
        let mut is_perm = false;
        for &ty in &card.types {
            let _ = distinct_types.insert(ty);
            if ty.is_permanent_type() {
                is_perm = true;
            }
        }
        if is_perm {
            permanent_card_count += 1;
        }
    }
    let graveyard_count = graveyard.len();
    let distinct_card_types = distinct_types.len();
    let mut active_predicates = BTreeSet::new();
    if distinct_card_types >= DELIRIUM_TYPE_THRESHOLD {
        let _ = active_predicates.insert(ZonePredicateKind::Delirium);
    }
    if graveyard_count >= THRESHOLD_CARD_COUNT {
        let _ = active_predicates.insert(ZonePredicateKind::Threshold);
    }
    if permanent_card_count >= DESCEND_4_THRESHOLD {
        let _ = active_predicates.insert(ZonePredicateKind::Descend4);
    }
    if permanent_card_count >= DESCEND_8_THRESHOLD {
        let _ = active_predicates.insert(ZonePredicateKind::Descend8);
    }
    if controlled_artifacts >= METALCRAFT_ARTIFACT_THRESHOLD {
        let _ = active_predicates.insert(ZonePredicateKind::Metalcraft);
    }
    ZonePredicateReport {
        graveyard_count,
        distinct_card_types,
        permanent_card_count,
        controlled_artifacts,
        active_predicates,
    }
}

// ============================================================================
// 4. Energy, Experience, Rad, Stun, Oil + Proliferate/Toxic/Corrupted
//    (CR 122.1, CR 701.27, CR 702.164)
// ============================================================================

/// Errors raised by player counter spending operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CounterLedgerError {
    /// Player lacks enough Energy counters to spend.
    #[error("insufficient energy: required {required}, available {available}")]
    InsufficientEnergy { required: u32, available: u32 },
    /// Permanent lacks enough Oil counters to remove.
    #[error("insufficient oil counters: required {required}, available {available}")]
    InsufficientOil { required: u32, available: u32 },
}

/// Summary of resolving Rad counter upkeep trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadUpkeepOutcome {
    /// Number of cards milled (capped by current Rad counters).
    pub cards_milled: u32,
    /// Life lost (1 per nonland card milled).
    pub life_lost: u32,
    /// Rad counters removed (1 per nonland card milled).
    pub rad_removed: u32,
    /// Remaining Rad counters after decay.
    pub rad_remaining: u32,
}

/// Player-owned counter ledger tracking Energy, Experience, Rad, and Poison counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlayerCounterLedger {
    /// Energy counters (`{E}`).
    pub energy: u32,
    /// Experience counters.
    pub experience: u32,
    /// Rad counters.
    pub rad: u32,
    /// Poison counters (lethal at [`LETHAL_POISON_COUNTERS`], Corrupted at [`CORRUPTED_POISON_THRESHOLD`]).
    pub poison: u32,
}

impl PlayerCounterLedger {
    /// Creates an empty player counter ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            energy: 0,
            experience: 0,
            rad: 0,
            poison: 0,
        }
    }

    /// Gains `amount` Energy counters.
    pub const fn gain_energy(&mut self, amount: u32) {
        self.energy = self.energy.saturating_add(amount);
    }

    /// Atomically spends `amount` Energy counters, failing without mutation if short.
    pub fn spend_energy(&mut self, amount: u32) -> Result<(), CounterLedgerError> {
        if self.energy < amount {
            return Err(CounterLedgerError::InsufficientEnergy {
                required: amount,
                available: self.energy,
            });
        }
        self.energy -= amount;
        Ok(())
    }

    /// Gains `amount` Experience counters.
    pub const fn gain_experience(&mut self, amount: u32) {
        self.experience = self.experience.saturating_add(amount);
    }

    /// Adds `amount` Rad counters.
    pub const fn add_rad(&mut self, amount: u32) {
        self.rad = self.rad.saturating_add(amount);
    }

    /// Resolves Rad upkeep decay: mills up to `rad` cards, losing 1 life and removing 1 rad
    /// counter for each nonland card milled.
    pub fn resolve_rad_upkeep(&mut self, nonland_milled: u32) -> RadUpkeepOutcome {
        let cards_milled = self.rad;
        let actual_nonlands = nonland_milled.min(cards_milled);
        self.rad = self.rad.saturating_sub(actual_nonlands);
        RadUpkeepOutcome {
            cards_milled,
            life_lost: actual_nonlands,
            rad_removed: actual_nonlands,
            rad_remaining: self.rad,
        }
    }

    /// Returns `true` when Corrupted is active (`>= 3` poison counters).
    #[must_use]
    pub const fn is_corrupted(&self) -> bool {
        self.poison >= CORRUPTED_POISON_THRESHOLD
    }

    /// Returns `true` when the player has lethal poison (`>= 10` poison counters, CR 704.5c).
    #[must_use]
    pub const fn has_lethal_poison(&self) -> bool {
        self.poison >= LETHAL_POISON_COUNTERS
    }

    /// Adds `+1` of every counter kind already present (`> 0`) for Proliferate (CR 701.27).
    pub const fn proliferate(&mut self) -> u32 {
        let mut added = 0u32;
        if self.energy > 0 {
            self.energy = self.energy.saturating_add(1);
            added += 1;
        }
        if self.experience > 0 {
            self.experience = self.experience.saturating_add(1);
            added += 1;
        }
        if self.rad > 0 {
            self.rad = self.rad.saturating_add(1);
            added += 1;
        }
        if self.poison > 0 {
            self.poison = self.poison.saturating_add(1);
            added += 1;
        }
        added
    }
}

/// Outcome of attempting to untap a permanent with potential Stun counters (CR 122.1d).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StunUntapOutcome {
    /// Whether the permanent stayed tapped because a Stun counter replaced untapping.
    pub replaced_by_stun: bool,
    /// Remaining Stun counters after the untap step.
    pub stun_remaining: u32,
    /// Whether the permanent is now tapped.
    pub tapped: bool,
}

/// Permanent counter state reusing [`CounterKind`] plus Oil counter tracking.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PermanentCounterLedger {
    /// Whether the permanent is currently tapped.
    pub tapped: bool,
    /// Standard CR 122.1 counters keyed by [`CounterKind`].
    pub counters: BTreeMap<CounterKind, u32>,
    /// Oil counters (Phyrexia: All Will Be One).
    pub oil: u32,
}

impl PermanentCounterLedger {
    /// Creates an empty permanent counter ledger.
    #[must_use]
    pub const fn new(tapped: bool) -> Self {
        Self {
            tapped,
            counters: BTreeMap::new(),
            oil: 0,
        }
    }

    /// Adds `amount` counters of `kind`.
    pub fn add_counter(&mut self, kind: CounterKind, amount: u32) {
        if amount == 0 {
            return;
        }
        let entry = self.counters.entry(kind).or_insert(0);
        *entry = entry.saturating_add(amount);
    }

    /// Reads the count of `kind`.
    #[must_use]
    pub fn count(&self, kind: CounterKind) -> u32 {
        self.counters.get(&kind).copied().unwrap_or(0)
    }

    /// Adds `amount` Oil counters.
    pub const fn add_oil(&mut self, amount: u32) {
        self.oil = self.oil.saturating_add(amount);
    }

    /// Atomically removes `amount` Oil counters, failing without mutation if short.
    pub fn remove_oil(&mut self, amount: u32) -> Result<(), CounterLedgerError> {
        if self.oil < amount {
            return Err(CounterLedgerError::InsufficientOil {
                required: amount,
                available: self.oil,
            });
        }
        self.oil -= amount;
        Ok(())
    }

    /// Resolves untap step with CR 122.1d Stun counter replacement.
    pub fn apply_untap_with_stun(&mut self) -> StunUntapOutcome {
        let stun = self.count(CounterKind::Stun);
        if self.tapped && stun > 0 {
            let remaining = stun - 1;
            if remaining == 0 {
                let _ = self.counters.remove(&CounterKind::Stun);
            } else {
                let _ = self.counters.insert(CounterKind::Stun, remaining);
            }
            return StunUntapOutcome {
                replaced_by_stun: true,
                stun_remaining: remaining,
                tapped: true,
            };
        }
        self.tapped = false;
        StunUntapOutcome {
            replaced_by_stun: false,
            stun_remaining: stun,
            tapped: false,
        }
    }

    /// Adds `+1` of every counter kind already present (`> 0`) for Proliferate (CR 701.27).
    pub fn proliferate(&mut self) -> u32 {
        let mut added = 0u32;
        for val in self.counters.values_mut() {
            if *val > 0 {
                *val = val.saturating_add(1);
                added += 1;
            }
        }
        if self.oil > 0 {
            self.oil = self.oil.saturating_add(1);
            added += 1;
        }
        added
    }
}

/// Summary of executing Proliferate across a chosen subset of players and permanents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProliferateOutcome {
    /// Total counters added across chosen players.
    pub player_counters_added: u32,
    /// Total counters added across chosen permanents.
    pub permanent_counters_added: u32,
}

/// Executes CR 701.27 Proliferate across only the explicitly chosen subsets.
pub fn proliferate_subset(
    players: &mut BTreeMap<PlayerId, PlayerCounterLedger>,
    chosen_players: &[PlayerId],
    permanents: &mut BTreeMap<ObjectId, PermanentCounterLedger>,
    chosen_permanents: &[ObjectId],
) -> ProliferateOutcome {
    let mut player_counters_added = 0u32;
    let mut seen_players: BTreeSet<PlayerId> = BTreeSet::new();
    for &pid in chosen_players {
        if seen_players.insert(pid)
            && let Some(ledger) = players.get_mut(&pid)
        {
            player_counters_added = player_counters_added.saturating_add(ledger.proliferate());
        }
    }

    let mut permanent_counters_added = 0u32;
    let mut seen_perms: BTreeSet<ObjectId> = BTreeSet::new();
    for &oid in chosen_permanents {
        if seen_perms.insert(oid)
            && let Some(ledger) = permanents.get_mut(&oid)
        {
            permanent_counters_added =
                permanent_counters_added.saturating_add(ledger.proliferate());
        }
    }

    ProliferateOutcome {
        player_counters_added,
        permanent_counters_added,
    }
}

/// Applies additive Toxic combat-damage poison counters independently of power (CR 702.164).
pub fn apply_toxic_combat_damage(ledger: &mut PlayerCounterLedger, toxic_values: &[u32]) -> u32 {
    let total_poison: u32 = toxic_values.iter().copied().fold(0u32, u32::saturating_add);
    ledger.poison = ledger.poison.saturating_add(total_poison);
    total_poison
}
