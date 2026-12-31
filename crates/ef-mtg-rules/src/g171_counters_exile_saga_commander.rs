//! Wave P clean-room MTG/Commander mechanics kernel (`g171_counters_exile_saga_commander`).
//!
//! Covers 4 CR-cited mechanic clusters while reusing existing `ef-mtg-rules` types:
//! 1. **Monstrosity / Adapt / Renown / Bolster / Support / Outlast**
//!    (CR 701.31, 701.43, 702.112, 701.32, 701.35, 702.107).
//! 2. **Hideaway / Discover / Impulsive-Draw-Exile / Adventure-Exile-to-Cast**
//!    (CR 702.75, 701.55, 715) reusing [`SplitCardKind`], [`SplitCastChoice`], and
//!    [`cast_split_card`].
//! 3. **Level Up / Prototype / Saga Read-Ahead & Final-Chapter SBA / Battle Redirection**
//!    (CR 702.87, 702.160, 714.3, 310.10) reusing [`LevelUpPermanent`], [`SagaState`], and
//!    [`SagaError`].
//! 4. **Commander Edge Cases** (CR 903.3, 903.4, 903.9, 903.10) reusing [`CardDef`],
//!    [`CommanderPairingKind`], [`CommanderTracker`], [`combined_commander_identity`], and
//!    [`validate_commander_pair_rule`].

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander::{
    CardDef, CommanderPairingKind, CommanderTracker, DeckValidationError, LETHAL_COMMANDER_DAMAGE,
    combined_commander_identity, validate_commander_pair_rule,
};
use crate::g158_morph_mutate_classes_split::{
    LevelError, LevelUpPermanent, SplitCardKind, SplitCastChoice, SplitCastError, SplitCastOutcome,
    cast_split_card,
};
use crate::ids::{ObjectId, PlayerId};
use crate::mana::{Color, ColorIdentity};
use crate::saga::{SagaChapterTrigger, SagaError, SagaState};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Monstrosity / Adapt / Renown / Bolster / Support / Outlast
//    (CR 701.31, 701.43, 702.112, 701.32, 701.35, 702.107)
// ============================================================================

/// Permanent state flags set by `+1/+1` counter keyword actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterStatusFlag {
    /// Permanent has become monstrous (CR 701.31).
    Monstrous,
    /// Permanent has become renowned (CR 702.112).
    Renowned,
    /// Permanent is currently tapped (e.g., after Outlast, CR 702.107).
    Tapped,
}

/// Creature state supporting Monstrosity, Adapt, Renown, Bolster, Support, and Outlast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterCreatureState {
    /// Creature object ID.
    pub object_id: ObjectId,
    /// Controlling player.
    pub controller: PlayerId,
    /// Base power.
    pub base_power: i32,
    /// Base toughness.
    pub base_toughness: i32,
    /// Current `+1/+1` counters on this creature.
    pub plus_one_counters: u32,
    /// Status flags (`Monstrous`, `Renowned`, `Tapped`).
    pub flags: BTreeSet<CounterStatusFlag>,
}

impl CounterCreatureState {
    /// Creates an untapped creature with zero `+1/+1` counters and no flags.
    #[must_use]
    pub fn new(object_id: ObjectId, controller: PlayerId, power: i32, toughness: i32) -> Self {
        Self {
            object_id,
            controller,
            base_power: power,
            base_toughness: toughness,
            plus_one_counters: 0,
            flags: BTreeSet::new(),
        }
    }

    /// Effective `(power, toughness)` including `+1/+1` counters.
    #[must_use]
    pub fn effective_pt(&self) -> (i32, i32) {
        let bonus = i32::try_from(self.plus_one_counters).unwrap_or(i32::MAX);
        (
            self.base_power.saturating_add(bonus),
            self.base_toughness.saturating_add(bonus),
        )
    }

    /// Returns `true` if `flag` is set.
    #[must_use]
    pub fn has_flag(&self, flag: CounterStatusFlag) -> bool {
        self.flags.contains(&flag)
    }
}

/// Executes Monstrosity N (CR 701.31). Returns `true` iff it transitioned to monstrous.
pub fn activate_monstrosity(creature: &mut CounterCreatureState, amount: u32) -> bool {
    if creature.has_flag(CounterStatusFlag::Monstrous) {
        return false;
    }
    let _ = creature.flags.insert(CounterStatusFlag::Monstrous);
    creature.plus_one_counters = creature.plus_one_counters.saturating_add(amount);
    true
}

/// Executes Adapt N (CR 701.43). Returns `true` iff creature had zero `+1/+1` counters.
pub fn activate_adapt(creature: &mut CounterCreatureState, amount: u32) -> bool {
    if creature.plus_one_counters > 0 {
        return false;
    }
    creature.plus_one_counters = creature.plus_one_counters.saturating_add(amount);
    true
}

/// Resolves Renown N after combat damage (CR 702.112). Returns `true` iff newly renowned.
pub fn trigger_renown(
    creature: &mut CounterCreatureState,
    amount: u32,
    dealt_combat_damage_to_player: bool,
) -> bool {
    if !dealt_combat_damage_to_player || creature.has_flag(CounterStatusFlag::Renowned) {
        return false;
    }
    let _ = creature.flags.insert(CounterStatusFlag::Renowned);
    creature.plus_one_counters = creature.plus_one_counters.saturating_add(amount);
    true
}

/// Executes Bolster N (CR 701.32) on the least-toughness controlled creature (lowest ID tie-break).
pub fn apply_bolster(
    creatures: &mut [CounterCreatureState],
    controller: PlayerId,
    amount: u32,
) -> Option<ObjectId> {
    let target_idx = creatures
        .iter()
        .enumerate()
        .filter(|(_, c)| c.controller == controller)
        .min_by_key(|(_, c)| (c.effective_pt().1, c.object_id))
        .map(|(idx, _)| idx)?;
    let target = &mut creatures[target_idx];
    target.plus_one_counters = target.plus_one_counters.saturating_add(amount);
    Some(target.object_id)
}

/// Errors produced by Support target validation (CR 701.35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SupportError {
    /// Support cannot target the source creature itself.
    #[error("support source {source_id} cannot target itself")]
    SelfTarget {
        /// Source creature ID.
        source_id: ObjectId,
    },
    /// Support cannot target the same creature twice.
    #[error("duplicate support target {target_id}")]
    DuplicateTarget {
        /// Duplicated target ID.
        target_id: ObjectId,
    },
    /// More targets provided than Support N permits.
    #[error("support {limit} allows at most {limit} targets, got {provided}")]
    TooManyTargets {
        /// Maximum target count.
        limit: usize,
        /// Provided target count.
        provided: usize,
    },
}

/// Executes Support N (CR 701.35), putting one `+1/+1` counter on each distinct non-self target.
pub fn apply_support(
    creatures: &mut [CounterCreatureState],
    source_id: ObjectId,
    limit: usize,
    target_ids: &[ObjectId],
) -> Result<usize, SupportError> {
    if target_ids.len() > limit {
        return Err(SupportError::TooManyTargets {
            limit,
            provided: target_ids.len(),
        });
    }
    let mut seen = BTreeSet::new();
    for &tid in target_ids {
        if tid == source_id {
            return Err(SupportError::SelfTarget { source_id });
        }
        if !seen.insert(tid) {
            return Err(SupportError::DuplicateTarget { target_id: tid });
        }
    }
    let mut updated = 0usize;
    for c in creatures.iter_mut() {
        if seen.contains(&c.object_id) {
            c.plus_one_counters = c.plus_one_counters.saturating_add(1);
            updated += 1;
        }
    }
    Ok(updated)
}

/// Errors produced by Outlast activation (CR 702.107).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OutlastError {
    /// Outlast may only be activated as a sorcery (CR 702.107a).
    #[error("outlast may only be activated at sorcery speed")]
    NotSorcerySpeed,
    /// Outlast requires tapping an untapped creature.
    #[error("outlast creature {object_id} is already tapped")]
    AlreadyTapped {
        /// Tapped creature ID.
        object_id: ObjectId,
    },
}

/// Activates Outlast (CR 702.107): sorcery speed only, taps creature, adds one `+1/+1` counter.
pub fn activate_outlast(
    creature: &mut CounterCreatureState,
    sorcery_speed: bool,
) -> Result<u32, OutlastError> {
    if !sorcery_speed {
        return Err(OutlastError::NotSorcerySpeed);
    }
    if creature.has_flag(CounterStatusFlag::Tapped) {
        return Err(OutlastError::AlreadyTapped {
            object_id: creature.object_id,
        });
    }
    let _ = creature.flags.insert(CounterStatusFlag::Tapped);
    creature.plus_one_counters = creature.plus_one_counters.saturating_add(1);
    Ok(creature.plus_one_counters)
}

// ============================================================================
// 2. Hideaway / Discover / Impulsive-Draw-Exile / Adventure-Exile-to-Cast
//    (CR 702.75, 701.55, 715)
// ============================================================================

/// Errors produced when casting a card from Hideaway or impulsive exile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ExileCastGateError {
    /// Only the owner may cast this exiled card.
    #[error("actor {actor} does not own exiled card owned by {owner}")]
    NotOwner {
        /// Acting player.
        actor: PlayerId,
        /// Card owner.
        owner: PlayerId,
    },
    /// Card was already cast or played from exile.
    #[error("exiled card {object_id} has already been consumed")]
    AlreadyConsumed {
        /// Consumed card ID.
        object_id: ObjectId,
    },
    /// Hideaway condition was not met (CR 702.75).
    #[error("hideaway condition is not yet met")]
    ConditionUnmet,
    /// Impulsive-draw exile window expired.
    #[error("exile permission expired on turn {expires_on_turn} (current turn {current_turn})")]
    Expired {
        /// Last legal turn.
        expires_on_turn: u32,
        /// Current turn.
        current_turn: u32,
    },
}

/// Runtime state for a card exiled face down under Hideaway (CR 702.75).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HideawayState {
    /// Object ID of the face-down exiled card.
    pub exiled_card: ObjectId,
    /// Owner permitted to cast it once the condition is met.
    pub owner: PlayerId,
    /// Whether the card has already been cast.
    pub consumed: bool,
}

impl HideawayState {
    /// Creates a new Hideaway link.
    #[must_use]
    pub const fn new(exiled_card: ObjectId, owner: PlayerId) -> Self {
        Self {
            exiled_card,
            owner,
            consumed: false,
        }
    }

    /// Casts the hidden card without paying its mana cost when `condition_met` is `true`.
    pub fn cast_free(
        &mut self,
        actor: PlayerId,
        condition_met: bool,
    ) -> Result<ObjectId, ExileCastGateError> {
        if actor != self.owner {
            return Err(ExileCastGateError::NotOwner {
                actor,
                owner: self.owner,
            });
        }
        if self.consumed {
            return Err(ExileCastGateError::AlreadyConsumed {
                object_id: self.exiled_card,
            });
        }
        if !condition_met {
            return Err(ExileCastGateError::ConditionUnmet);
        }
        self.consumed = true;
        Ok(self.exiled_card)
    }
}

/// Card record examined during Discover (CR 701.55).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverCardSpec {
    /// Card object ID.
    pub object_id: ObjectId,
    /// Printed mana value (`0` for lands).
    pub mana_value: u32,
    /// Whether this card is a land (lands are skipped during Discover).
    pub is_land: bool,
}

/// Result of resolving Discover N (CR 701.55).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverOutcome {
    /// Hit card with `mana_value <= value` and `!is_land`, if any.
    pub hit: Option<ObjectId>,
    /// Destination zone for `hit` (`Stack` if cast free, `Hand` if declined).
    pub hit_destination: Option<ZoneKind>,
    /// Cards skipped and returned to the bottom of the library.
    pub bottomed_cards: Vec<ObjectId>,
}

/// Resolves Discover N across `library_top_first` (CR 701.55).
#[must_use]
pub fn resolve_discover(
    value: u32,
    library_top_first: &[DiscoverCardSpec],
    cast_for_free: bool,
) -> DiscoverOutcome {
    let mut bottomed_cards = Vec::new();
    for card in library_top_first {
        if !card.is_land && card.mana_value <= value {
            return DiscoverOutcome {
                hit: Some(card.object_id),
                hit_destination: Some(if cast_for_free {
                    ZoneKind::Stack
                } else {
                    ZoneKind::Hand
                }),
                bottomed_cards,
            };
        }
        bottomed_cards.push(card.object_id);
    }
    DiscoverOutcome {
        hit: None,
        hit_destination: None,
        bottomed_cards,
    }
}

/// Runtime permission for an impulsive-draw exiled card ("you may play until end of turn").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpulsiveExileCard {
    /// Object ID of the exiled card.
    pub object_id: ObjectId,
    /// Owning player granted permission.
    pub owner: PlayerId,
    /// Inclusive last turn on which the card may be played/cast.
    pub expires_on_turn: u32,
    /// Whether the card has already been played/cast.
    pub consumed: bool,
}

impl ImpulsiveExileCard {
    /// Creates an impulsive-draw permission valid through `expires_on_turn`.
    #[must_use]
    pub const fn new(object_id: ObjectId, owner: PlayerId, expires_on_turn: u32) -> Self {
        Self {
            object_id,
            owner,
            expires_on_turn,
            consumed: false,
        }
    }

    /// Consumes the exile permission on `current_turn`.
    pub fn play_or_cast(
        &mut self,
        actor: PlayerId,
        current_turn: u32,
    ) -> Result<ObjectId, ExileCastGateError> {
        if actor != self.owner {
            return Err(ExileCastGateError::NotOwner {
                actor,
                owner: self.owner,
            });
        }
        if self.consumed {
            return Err(ExileCastGateError::AlreadyConsumed {
                object_id: self.object_id,
            });
        }
        if current_turn > self.expires_on_turn {
            return Err(ExileCastGateError::Expired {
                expires_on_turn: self.expires_on_turn,
                current_turn,
            });
        }
        self.consumed = true;
        Ok(self.object_id)
    }
}

/// Helper verifying Adventure -> Exile -> Creature cast lifecycle via [`cast_split_card`] (CR 715).
pub fn cast_adventure_step(
    card: &SplitCardKind,
    source_zone: ZoneKind,
    choice: SplitCastChoice,
) -> Result<SplitCastOutcome, SplitCastError> {
    cast_split_card(card, source_zone, choice)
}

// ============================================================================
// 3. Level Up / Prototype / Saga Read-Ahead & Final-Chapter SBA / Battle Redirection
//    (CR 702.87, 702.160, 714.3, 310.10)
// ============================================================================

/// Mode chosen when casting a card with Prototype (CR 702.160).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrototypeCastMode {
    /// Cast using full printed characteristics.
    Normal,
    /// Cast using alternate prototype MV, P/T, and colors (CR 702.160a).
    Prototyped,
}

/// Printed normal and prototype characteristics for a Prototype artifact creature (CR 702.160).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrototypeSpec {
    /// Normal mana value.
    pub normal_mv: u32,
    /// Normal `(power, toughness)`.
    pub normal_pt: (i32, i32),
    /// Prototype mana value.
    pub proto_mv: u32,
    /// Prototype `(power, toughness)`.
    pub proto_pt: (i32, i32),
    /// Prototype color identity.
    pub proto_colors: ColorIdentity,
}

/// Resulting characteristics on stack/battlefield for a Prototype cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrototypeOutcome {
    /// Active mana value on stack and battlefield.
    pub mana_value: u32,
    /// Active `(power, toughness)` on battlefield.
    pub pt: (i32, i32),
    /// Active color identity on stack and battlefield.
    pub colors: ColorIdentity,
    /// Whether the permanent is currently prototyped.
    pub is_prototyped: bool,
}

/// Resolves Prototype characteristics (CR 702.160a). Off-battlefield uses normal stats.
#[must_use]
pub const fn resolve_prototype_cast(
    spec: PrototypeSpec,
    mode: PrototypeCastMode,
) -> PrototypeOutcome {
    match mode {
        PrototypeCastMode::Normal => PrototypeOutcome {
            mana_value: spec.normal_mv,
            pt: spec.normal_pt,
            colors: ColorIdentity::EMPTY,
            is_prototyped: false,
        },
        PrototypeCastMode::Prototyped => PrototypeOutcome {
            mana_value: spec.proto_mv,
            pt: spec.proto_pt,
            colors: spec.proto_colors,
            is_prototyped: true,
        },
    }
}

/// Off-battlefield/off-stack mana value of a Prototype card (always normal MV, CR 702.160b).
#[must_use]
pub const fn prototype_off_battlefield_mv(spec: PrototypeSpec) -> u32 {
    spec.normal_mv
}

/// Combat status when a Battle leaves or switches protector mid-combat (CR 310.10 / CR 506.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleCombatOutcome {
    /// Attacker continues attacking the Battle normally.
    ContinuesAttackingBattle,
    /// Battle left combat; attacker is removed from combat (does not redirect to protector).
    RemovedFromCombat,
}

/// Evaluates whether an attacker targeting a Battle remains in combat (CR 310.10 / CR 506.4).
#[must_use]
pub const fn evaluate_battle_combat_status(
    battle_still_on_battlefield: bool,
    protector_changed: bool,
) -> BattleCombatOutcome {
    if !battle_still_on_battlefield || protector_changed {
        BattleCombatOutcome::RemovedFromCombat
    } else {
        BattleCombatOutcome::ContinuesAttackingBattle
    }
}

/// Convenience helper advancing a [`LevelUpPermanent`] and returning its active band tag.
pub fn advance_level_up_and_tag(
    perm: &mut LevelUpPermanent,
    sorcery_speed: bool,
    active_is_controller: bool,
) -> Result<(u32, String), LevelError> {
    let level = perm.activate_level_up(sorcery_speed, active_is_controller)?;
    let tag = perm
        .current_band()
        .map_or_else(String::new, |b| b.ability_tag.clone());
    Ok((level, tag))
}

/// Enters a [`SagaState`] with Read Ahead and reports whether final-chapter SBA must wait.
pub fn enter_saga_read_ahead(
    saga: &mut SagaState,
    object_id: ObjectId,
    controller: PlayerId,
    initial_chapter: u32,
) -> Result<(SagaChapterTrigger, Vec<u32>, bool), SagaError> {
    let out = saga.enter_with_read_ahead(object_id, controller, initial_chapter)?;
    Ok((
        out.triggered,
        out.skipped_chapters,
        saga.final_chapter_on_stack,
    ))
}

// ============================================================================
// 4. Commander Edge Cases (CR 903.3, 903.4, 903.9, 903.10)
// ============================================================================

/// Event moving a commander away from the battlefield (CR 903.9a/b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderMoveKind {
    /// Commander died (graveyard -> optional SBA return to command zone, CR 903.9a).
    Dies,
    /// Commander was exiled (exile -> optional SBA return to command zone, CR 903.9a).
    Exiled,
    /// Commander would be put into hand (replacement to command zone, CR 903.9b).
    BouncedToHand,
    /// Commander would be put into library (replacement to command zone, CR 903.9b).
    TuckedToLibrary,
    /// Immediate exile-and-return blink in one resolution (no SBA window, stays on battlefield).
    FlickerImmediate,
}

/// Resulting destination of a commander zone move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderMoveOutcome {
    /// Commander ended in the specified destination zone.
    MovedTo(ZoneKind),
}

/// Resolves CR 903.9a/b commander redirection choice.
#[must_use]
pub const fn resolve_commander_move(
    kind: CommanderMoveKind,
    owner_chooses_command_zone: bool,
) -> CommanderMoveOutcome {
    let dest = match kind {
        CommanderMoveKind::FlickerImmediate => ZoneKind::Battlefield,
        CommanderMoveKind::Dies => {
            if owner_chooses_command_zone {
                ZoneKind::Command
            } else {
                ZoneKind::Graveyard
            }
        }
        CommanderMoveKind::Exiled => {
            if owner_chooses_command_zone {
                ZoneKind::Command
            } else {
                ZoneKind::Exile
            }
        }
        CommanderMoveKind::BouncedToHand => {
            if owner_chooses_command_zone {
                ZoneKind::Command
            } else {
                ZoneKind::Hand
            }
        }
        CommanderMoveKind::TuckedToLibrary => {
            if owner_chooses_command_zone {
                ZoneKind::Command
            } else {
                ZoneKind::Library
            }
        }
    };
    CommanderMoveOutcome::MovedTo(dest)
}

/// Validates a two-commander pairing and returns its combined CR 903.4 color identity.
pub fn validate_pair_and_identity(
    first: &CardDef,
    first_kind: &CommanderPairingKind,
    second: &CardDef,
    second_kind: &CommanderPairingKind,
) -> Result<ColorIdentity, DeckValidationError> {
    validate_commander_pair_rule(&first.name, first_kind, &second.name, second_kind)?;
    Ok(combined_commander_identity(&[
        first.clone(),
        second.clone(),
    ]))
}

/// Records combat damage from one commander and checks CR 903.10a lethality (21 per commander).
pub fn record_single_commander_hit(
    tracker: &mut CommanderTracker,
    defender: PlayerId,
    commander_id: ObjectId,
    amount: u32,
) -> (u32, bool) {
    let total = tracker.record_commander_combat_damage(defender, commander_id, amount);
    (total, total >= LETHAL_COMMANDER_DAMAGE)
}

/// Builds a compact color identity from a slice of [`Color`] values.
#[must_use]
pub fn identity_from_colors(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}
