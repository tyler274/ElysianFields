//! Wave W clean-room MTG/Commander mechanics kernel
//! (`g178_incubate_offspring_clash_duel`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **Incubate, Offspring & Mutate Exile/Library LTB (CR 701.53, 702.175, 727.3c)**:
//!    Incubator token creation and `{2}` transform, Offspring additional cost + 1/1 token
//!    copy, Nightmare Shepherd exile-and-copy on mutated stack, God-Eternal tuck 3rd from
//!    top, reusing [`MutateComponentRecord`].
//! 2. **Clash, Top-Card Reveal, Exiled Subtype & Hand/Deck Ordering (CR 701.23, 401.4, 406)**:
//!    Clash reveal/MV comparison/top-or-bottom placement/tiebreak, top-card visibility,
//!    exiled card subtype query, deterministic hand sorting.
//! 3. **Bello Layer-4/6/7 Animation, Control Change, Supertypes & Multi-Instance Abilities
//!    (CR 613, 205.4, 113.2c)**: Bello non-Equipment/non-Aura MV >= 4 animation on
//!    controller's turn only, ownership vs control tracking, supertype check, cumulative
//!    multi-instance ability triggers.
//! 4. **Duel Commander Rules, Random Mode Selection, Rainbow Mana & Life-Loss/Land Hints
//!    (CR 903, 700.2, 106.5)**: Duel Commander 20-life configuration, deterministic seeded
//!    single-random-mode selection, rainbow/aura mana production, life-loss hint, and
//!    curve-based suggested lands calculator.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::g177_ring_counterspell_mutate_freeze::MutateComponentRecord;
use crate::ids::{ObjectId, PlayerId};
use crate::mana::Color;

// ============================================================================
// 1. Incubate, Offspring & Mutate Exile/Library LTB (CR 701.53, 702.175, 727.3c)
// ============================================================================

/// Errors raised when transforming an Incubator token (CR 701.53).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum IncubateError {
    /// Incubator transform requires `{2}` generic mana.
    #[error("incubator transform requires 2 generic mana, got {available}")]
    InsufficientMana {
        /// Generic mana available.
        available: u32,
    },
    /// Incubator is already transformed.
    #[error("incubator token {object_id} is already transformed")]
    AlreadyTransformed {
        /// Token object ID.
        object_id: ObjectId,
    },
}

/// Runtime state of an Incubator artifact token (CR 701.53).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncubatorTokenState {
    /// Token object ID.
    pub object_id: ObjectId,
    /// `+1/+1` counters placed when incubated.
    pub plus_one_counters: u32,
    /// True after paying `{2}` to transform into a 0/0 Phyrexian artifact creature.
    pub transformed: bool,
    /// True when transformed and acting as a creature.
    pub is_creature: bool,
}

impl IncubatorTokenState {
    /// Creates an untransformed Incubator token with `counter_count` `+1/+1` counters.
    #[must_use]
    pub const fn incubate(object_id: ObjectId, counter_count: u32) -> Self {
        Self {
            object_id,
            plus_one_counters: counter_count,
            transformed: false,
            is_creature: false,
        }
    }

    /// Pays `{2}` to transform into a 0/0 Phyrexian artifact creature, returning effective `(P, T)`.
    pub fn transform(&mut self, available_generic: u32) -> Result<(i32, i32), IncubateError> {
        if self.transformed {
            return Err(IncubateError::AlreadyTransformed {
                object_id: self.object_id,
            });
        }
        if available_generic < 2 {
            return Err(IncubateError::InsufficientMana {
                available: available_generic,
            });
        }
        self.transformed = true;
        self.is_creature = true;
        let pt = i32::try_from(self.plus_one_counters).unwrap_or(i32::MAX);
        Ok((pt, pt))
    }
}

/// Errors raised when casting a spell with an optional Offspring cost (CR 702.175).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OffspringError {
    /// Available mana was below the base cost plus optional Offspring cost.
    #[error("offspring cast requires {required} generic mana, got {available}")]
    InsufficientMana {
        /// Total generic mana required.
        required: u32,
        /// Generic mana available.
        available: u32,
    },
}

/// Outcome of casting a creature spell with optional Offspring (CR 702.175).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffspringOutcome {
    /// True when the Offspring additional cost was paid.
    pub paid_offspring: bool,
    /// Total generic mana spent.
    pub total_generic_cost: u32,
    /// True when the 1/1 token copy ETB triggers.
    pub token_created: bool,
    /// Power/toughness of the Offspring token copy (`Some((1, 1))` when paid).
    pub token_pt: Option<(i32, i32)>,
}

/// Validates and resolves an optional Offspring additional cost cast (CR 702.175).
pub fn resolve_offspring_cast(
    base_generic: u32,
    offspring_cost: u32,
    pay_offspring: bool,
    available_generic: u32,
) -> Result<OffspringOutcome, OffspringError> {
    let required = if pay_offspring {
        base_generic.saturating_add(offspring_cost)
    } else {
        base_generic
    };
    if available_generic < required {
        return Err(OffspringError::InsufficientMana {
            required,
            available: available_generic,
        });
    }
    Ok(OffspringOutcome {
        paid_offspring: pay_offspring,
        total_generic_cost: required,
        token_created: pay_offspring,
        token_pt: pay_offspring.then_some((1, 1)),
    })
}

/// Outcome of Nightmare Shepherd exiling a dying mutated stack (CR 727.3c).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateNightmareShepherdOutcome {
    /// Non-token component cards exiled from the graveyard.
    pub exiled_cards: Vec<ObjectId>,
    /// 1/1 Nightmare token copy IDs created (`Some` when at least one non-token died).
    pub token_copies_created: Vec<ObjectId>,
    /// Base P/T of the created Nightmare token copy.
    pub token_pt: (i32, i32),
}

/// Resolves Nightmare Shepherd on a dying mutated permanent stack (CR 727.3c).
#[must_use]
pub fn resolve_mutate_nightmare_shepherd(
    components: &[MutateComponentRecord],
    next_token_id: ObjectId,
) -> MutateNightmareShepherdOutcome {
    let exiled_cards: Vec<ObjectId> = components
        .iter()
        .filter(|c| !c.is_token)
        .map(|c| c.object_id)
        .collect();
    let token_copies_created = if exiled_cards.is_empty() {
        Vec::new()
    } else {
        vec![next_token_id]
    };
    MutateNightmareShepherdOutcome {
        exiled_cards,
        token_copies_created,
        token_pt: (1, 1),
    }
}

/// Resolves God-Eternal tuck returning non-token mutated components 3rd from top (CR 727.3c).
#[must_use]
pub fn resolve_mutate_god_eternal_tuck(
    components: &[MutateComponentRecord],
    library_top_first: &[ObjectId],
) -> Vec<ObjectId> {
    let mut lib = library_top_first.to_vec();
    let nontokens: Vec<ObjectId> = components
        .iter()
        .filter(|c| !c.is_token)
        .map(|c| c.object_id)
        .collect();
    let insert_idx = 2.min(lib.len());
    for (offset, id) in nontokens.into_iter().enumerate() {
        let pos = (insert_idx + offset).min(lib.len());
        lib.insert(pos, id);
    }
    lib
}

// ============================================================================
// 2. Clash, Top-Card Reveal, Exiled Subtype & Hand/Deck Ordering (CR 701.23)
// ============================================================================

/// Player decision after revealing the top card during a Clash (CR 701.23a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClashChoice {
    /// Leave the revealed card on top of the library.
    KeepOnTop,
    /// Move the revealed card to the bottom of the library.
    PutOnBottom,
}

/// Per-player input for resolving a two-player Clash (CR 701.23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClashPlayerInput<'a> {
    /// Participating player ID.
    pub player: PlayerId,
    /// Mana value of the revealed top card (`None` if library is empty).
    pub revealed_mv: Option<u32>,
    /// Player's top-or-bottom choice for the revealed card.
    pub choice: ClashChoice,
    /// Library card IDs ordered top-first.
    pub library_top_first: &'a [ObjectId],
}

/// Outcome of resolving a two-player Clash (CR 701.23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClashOutcome {
    /// Winning player (`None` on tie).
    pub winner: Option<PlayerId>,
    /// Player A's library order after applying top/bottom choice.
    pub library_after_a: Vec<ObjectId>,
    /// Player B's library order after applying top/bottom choice.
    pub library_after_b: Vec<ObjectId>,
}

fn apply_clash_choice(library_top_first: &[ObjectId], choice: ClashChoice) -> Vec<ObjectId> {
    let mut lib = library_top_first.to_vec();
    if matches!(choice, ClashChoice::PutOnBottom) && !lib.is_empty() {
        let top = lib.remove(0);
        lib.push(top);
    }
    lib
}

/// Resolves a CR 701.23 Clash between two players.
#[must_use]
pub fn resolve_clash_cr701_23(a: &ClashPlayerInput<'_>, b: &ClashPlayerInput<'_>) -> ClashOutcome {
    let winner = match (a.revealed_mv, b.revealed_mv) {
        (None, None) => None,
        (Some(_), None) => Some(a.player),
        (None, Some(_)) => Some(b.player),
        (Some(mv_a), Some(mv_b)) if mv_a > mv_b => Some(a.player),
        (Some(mv_a), Some(mv_b)) if mv_b > mv_a => Some(b.player),
        (Some(_), Some(_)) => None,
    };
    ClashOutcome {
        winner,
        library_after_a: apply_clash_choice(a.library_top_first, a.choice),
        library_after_b: apply_clash_choice(b.library_top_first, b.choice),
    }
}

/// Visibility state of the top card of a player's library (CR 401.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopCardVisibility {
    /// Hidden from all players.
    Hidden,
    /// Revealed to all players (e.g. Courser of Kruphix).
    RevealedToAll,
    /// Visible only to the controller (e.g. Future Sight / Mystic Forge style).
    LookedByController,
}

/// Checks effective visibility of the top library card (`None` when library is empty).
#[must_use]
pub const fn check_top_card_revealed(
    visibility: TopCardVisibility,
    library_len: usize,
) -> Option<TopCardVisibility> {
    if library_len == 0 {
        None
    } else {
        Some(visibility)
    }
}

/// Returns `true` if an exiled card carries `target_subtype` (case-insensitive, CR 406).
#[must_use]
pub fn check_exiled_card_subtype(subtypes: &[&str], target_subtype: &str) -> bool {
    subtypes
        .iter()
        .any(|s| s.eq_ignore_ascii_case(target_subtype))
}

/// Returns a deterministically sorted copy of card names in a player's hand.
#[must_use]
pub fn sort_hand_deterministic(cards: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = cards.iter().map(|s| (*s).to_owned()).collect();
    out.sort();
    out
}

// ============================================================================
// 3. Bello Animation, Control Change, Supertypes & Multi-Instance (CR 613)
// ============================================================================

/// Permanent attributes inspected by Bello, Bard of the Brambles (CR 613).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BelloPermanentSpec {
    /// Permanent object ID.
    pub object_id: ObjectId,
    /// True if permanent is an artifact or enchantment.
    pub is_artifact_or_enchantment: bool,
    /// True if permanent is an Equipment or Aura (excluded by Bello).
    pub is_equipment_or_aura: bool,
    /// Mana value of the permanent.
    pub mana_value: u32,
    /// True when it is currently the controller's turn.
    pub is_controllers_turn: bool,
}

/// Result of evaluating Bello's continuous animation effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BelloAnimationOutcome {
    /// True when animated into a 4/4 Elemental creature.
    pub is_animated: bool,
    /// Effective power when animated (`0` otherwise).
    pub power: i32,
    /// Effective toughness when animated (`0` otherwise).
    pub toughness: i32,
    /// True when granted indestructible and haste.
    pub has_indestructible_and_haste: bool,
    /// True when granted draw-on-combat-damage-to-player trigger.
    pub draws_on_combat_damage: bool,
    /// Added subtype (`Some("Elemental")` when animated).
    pub added_subtype: Option<&'static str>,
}

/// Evaluates Bello, Bard of the Brambles continuous Layer 4/6/7 effect.
#[must_use]
pub const fn evaluate_bello_effect(spec: BelloPermanentSpec) -> BelloAnimationOutcome {
    let active = spec.is_controllers_turn
        && spec.is_artifact_or_enchantment
        && !spec.is_equipment_or_aura
        && spec.mana_value >= 4;
    if active {
        BelloAnimationOutcome {
            is_animated: true,
            power: 4,
            toughness: 4,
            has_indestructible_and_haste: true,
            draws_on_combat_damage: true,
            added_subtype: Some("Elemental"),
        }
    } else {
        BelloAnimationOutcome {
            is_animated: false,
            power: 0,
            toughness: 0,
            has_indestructible_and_haste: false,
            draws_on_combat_damage: false,
            added_subtype: None,
        }
    }
}

/// Ownership vs controller record for control-change verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlRecord {
    /// Permanent object ID.
    pub object_id: ObjectId,
    /// Permanent owner.
    pub owner: PlayerId,
    /// Current controller.
    pub controller: PlayerId,
}

/// Returns `true` when `player` currently controls `rec`.
#[must_use]
pub const fn is_under_control(rec: ControlRecord, player: PlayerId) -> bool {
    rec.controller.0 == player.0
}

/// Transfers control of `rec` to `new_controller` while preserving `owner`.
pub const fn transfer_control(rec: &mut ControlRecord, new_controller: PlayerId) {
    rec.controller = new_controller;
}

/// Returns `true` if `supertypes` contains `query` (case-insensitive, CR 205.4).
#[must_use]
pub fn has_supertype(supertypes: &[&str], query: &str) -> bool {
    supertypes.iter().any(|s| s.eq_ignore_ascii_case(query))
}

/// Returns cumulative triggers queued for `instance_count` copies of an ability (CR 113.2c).
#[must_use]
pub const fn count_ability_instances_triggered(instance_count: u32, trigger_events: u32) -> u32 {
    instance_count.saturating_mul(trigger_events)
}

// ============================================================================
// 4. Duel Commander, Random Mode, Rainbow Mana & Hints (CR 903, 700.2, 106.5)
// ============================================================================

/// Core Duel Commander format ruleset parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuelCommanderConfig {
    /// Starting life total (20 in Duel Commander).
    pub starting_life: i32,
    /// Lethal commander combat damage threshold (21).
    pub commander_damage_lethal: u32,
    /// Exact deck size including commander(s).
    pub deck_size: usize,
    /// True when the first mulligan is free.
    pub free_first_mulligan: bool,
}

/// Returns the canonical Duel Commander configuration.
#[must_use]
pub const fn duel_commander_config() -> DuelCommanderConfig {
    DuelCommanderConfig {
        starting_life: 20,
        commander_damage_lethal: 21,
        deck_size: 100,
        free_first_mulligan: true,
    }
}

/// Deterministically selects one random mode index in `0..mode_count` from `seed` (CR 700.2).
#[must_use]
pub fn select_one_random_mode(mode_count: usize, seed: u64) -> Option<usize> {
    if mode_count == 0 {
        return None;
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for b in seed.to_le_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    usize::try_from(hash % (mode_count as u64)).ok()
}

/// Land mana capability state supporting Rainbow lands and Aura-granted any-color mana (CR 106.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RainbowLandState {
    /// Colors natively produced by the land.
    pub base_colors: Vec<Color>,
    /// True when an Aura (e.g. Gift of Paradise) grants tapping for any color.
    pub aura_any_color: bool,
}

impl RainbowLandState {
    /// Returns `true` when this land can produce `color`.
    #[must_use]
    pub fn can_produce_color(&self, color: Color) -> bool {
        self.aura_any_color || self.base_colors.contains(&color)
    }
}

/// Computed life-loss tracker hint summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeLossHint {
    /// Total life lost this turn across all events.
    pub total_lost_this_turn: u32,
    /// True when total life lost meets or exceeds the queried threshold.
    pub meets_threshold: bool,
}

/// Computes total life lost and whether `threshold` is met.
#[must_use]
pub fn compute_life_loss_hint(events: &[u32], threshold: u32) -> LifeLossHint {
    let total = events.iter().copied().fold(0_u32, u32::saturating_add);
    LifeLossHint {
        total_lost_this_turn: total,
        meets_threshold: total >= threshold,
    }
}

/// Suggests a deterministic land count scaled by average mana value (in tenths) and deck size.
#[must_use]
pub fn suggest_land_count(avg_mana_value_tenths: u32, deck_size: usize) -> usize {
    if deck_size == 0 {
        return 0;
    }
    // Scale baseline ~35% lands for low curves up to ~43% for high curves.
    let pct = 35_u32
        .saturating_add(avg_mana_value_tenths.saturating_sub(20) / 5)
        .clamp(33, 45);
    let raw = (deck_size as u64).saturating_mul(u64::from(pct)) / 100;
    usize::try_from(raw).unwrap_or(deck_size)
}
