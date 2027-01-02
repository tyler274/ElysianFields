//! Wave Z clean-room MTG/Commander mechanics kernel
//! (`g181_factories_combos_state_lifecycle`).
//!
//! Covers 4 CR-cited mechanic pillars:
//! 1. **Custom Card/Permanent Factories, Deck Loading & Setup State (CR 100, 103, 110)**.
//! 2. **Token/Card Image Numbers, Error-Ability Guarding & State/Result Verification
//!    (CR 111, 704, 104)**.
//! 3. **Pain/Shock Life-Damage Sequences & Multi-Step Tribal/Combo Triggers
//!    (CR 118, 120, 603)**.
//! 4. **Parameterized Scenario Lifecycle & Batch Execution Contracts (CR 601, 608)**.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ObjectId, PlayerId};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Custom Card/Permanent Factories, Deck Loading & Setup State (CR 100, 103, 110)
// ============================================================================

/// Specification for a constructed test card or permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomCardSpec {
    /// Card display name.
    pub name: String,
    /// Mana value.
    pub mana_value: u32,
    /// Base power (0 for non-creatures).
    pub power: i32,
    /// Base toughness (0 for non-creatures).
    pub toughness: i32,
    /// True when the card has the Creature type.
    pub is_creature: bool,
    /// Initial zone placement.
    pub zone: ZoneKind,
}

/// Loaded deck metadata record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadedDeckConfig {
    /// Owning player seat.
    pub player: PlayerId,
    /// Deck identifier/name.
    pub deck_name: String,
    /// Total card count loaded.
    pub card_count: usize,
}

/// Mutable factory and setup state container for constructed scenarios (CR 100, 103, 110).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorySetupState {
    /// True once initialization ran.
    pub initialized: bool,
    /// Optional Player A deck configuration.
    pub deck_a: Option<LoadedDeckConfig>,
    /// Per-player ordered library card lists.
    pub libraries: BTreeMap<u32, Vec<String>>,
    /// Prepared custom cards and permanents.
    pub cards: Vec<CustomCardSpec>,
}

impl FactorySetupState {
    /// Creates an uninitialized factory state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks the game/scenario initialized.
    pub const fn init_game(&mut self) {
        self.initialized = true;
    }

    /// Records Player A's deck name and card count.
    pub fn set_deck_player_a(&mut self, deck_name: &str, card_count: usize) {
        self.deck_a = Some(LoadedDeckConfig {
            player: PlayerId(1),
            deck_name: deck_name.to_owned(),
            card_count,
        });
    }

    /// Stages a custom non-creature card in hand.
    pub fn prepare_custom_card_in_hand(&mut self, name: &str, mana_value: u32) {
        self.cards.push(CustomCardSpec {
            name: name.to_owned(),
            mana_value,
            power: 0,
            toughness: 0,
            is_creature: false,
            zone: ZoneKind::Hand,
        });
    }

    /// Stages a custom permanent (or creature) on the battlefield.
    pub fn prepare_custom_permanent(
        &mut self,
        name: &str,
        mana_value: u32,
        power: i32,
        toughness: i32,
        is_creature: bool,
    ) {
        self.cards.push(CustomCardSpec {
            name: name.to_owned(),
            mana_value,
            power,
            toughness,
            is_creature,
            zone: ZoneKind::Battlefield,
        });
    }

    /// Sets ordered library contents for `player`.
    pub fn set_library(&mut self, player: PlayerId, cards: &[&str]) {
        let list = cards.iter().map(|s| (*s).to_owned()).collect();
        self.libraries.insert(player.0, list);
    }

    /// Counts staged creatures on the battlefield.
    #[must_use]
    pub fn battlefield_creature_count(&self) -> usize {
        self.cards
            .iter()
            .filter(|c| c.zone == ZoneKind::Battlefield && c.is_creature)
            .count()
    }
}

// ============================================================================
// 2. Token/Card Image Numbers, Error-Ability Guard & State Verification (CR 111, 704)
// ============================================================================

/// Print metadata identifying a card or token artwork entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageNumberRecord {
    /// Card or token name.
    pub card_name: String,
    /// Set code (case-insensitive check).
    pub set_code: String,
    /// Collector/image number.
    pub collector_number: u32,
    /// True for token prints.
    pub is_token: bool,
}

/// Returns `true` when `record` matches expected set code and collector number.
#[must_use]
pub fn verify_image_number(
    record: &ImageNumberRecord,
    expected_set: &str,
    expected_number: u32,
) -> bool {
    record.set_code.eq_ignore_ascii_case(expected_set) && record.collector_number == expected_number
}

/// Verdict returned by error-ability guard checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorAbilityVerdict {
    /// Ability was registered as invalid/erroring and properly rejected.
    RejectedAsExpected,
    /// Ability was not registered as an error ability.
    NotFlagged,
}

/// Tracks abilities flagged to verify fail-closed rejection handling.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorAbilityGuard {
    flagged: BTreeSet<String>,
}

impl ErrorAbilityGuard {
    /// Creates an empty guard set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Flags an ability label as expected to error/reject.
    pub fn flag_error_ability(&mut self, label: &str) {
        self.flagged.insert(label.to_ascii_lowercase());
    }

    /// Checks whether `label` is flagged as rejected.
    #[must_use]
    pub fn check_ability(&self, label: &str) -> ErrorAbilityVerdict {
        if self.flagged.contains(&label.to_ascii_lowercase()) {
            ErrorAbilityVerdict::RejectedAsExpected
        } else {
            ErrorAbilityVerdict::NotFlagged
        }
    }
}

/// Lightweight game state snapshot for result verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateCheckSnapshot {
    /// Player A life total.
    pub life_a: i32,
    /// Player B life total.
    pub life_b: i32,
    /// Turn number.
    pub turn: u32,
    /// Total permanents on battlefield.
    pub battlefield_count: usize,
}

/// Verifies exact equality between expected and actual state snapshots.
#[must_use]
pub const fn verify_state_snapshot(
    expected: StateCheckSnapshot,
    actual: StateCheckSnapshot,
) -> bool {
    expected.life_a == actual.life_a
        && expected.life_b == actual.life_b
        && expected.turn == actual.turn
        && expected.battlefield_count == actual.battlefield_count
}

/// Computes `(spillover_damage, blocker_destroyed)` for a blocked attacker (CR 510.1, 702.19).
#[must_use]
pub const fn evaluate_ruffian_smasher_combat(
    power: i32,
    has_trample: bool,
    blocker_toughness: i32,
) -> (i32, bool) {
    let lethal = power >= blocker_toughness && blocker_toughness > 0;
    let spillover = if has_trample && power > 0 && power > blocker_toughness {
        let clamp_t = if blocker_toughness > 0 {
            blocker_toughness
        } else {
            0
        };
        power - clamp_t
    } else {
        0
    };
    (spillover, lethal)
}

// ============================================================================
// 3. Pain/Shock Life-Damage & Multi-Step Tribal/Combo Triggers (CR 118, 120, 603)
// ============================================================================

/// Applies sequential pain-land then shock-land life loss (CR 118, CR 120).
#[must_use]
pub const fn resolve_pain_then_shock(
    starting_life: i32,
    pain_damage: u32,
    shock_damage: u32,
) -> i32 {
    let p = if pain_damage > i32::MAX as u32 {
        i32::MAX
    } else {
        pain_damage as i32
    };
    let s = if shock_damage > i32::MAX as u32 {
        i32::MAX
    } else {
        shock_damage as i32
    };
    starting_life.saturating_sub(p).saturating_sub(s)
}

/// Evaluates whether a Triplets-style lock stops an opponent from casting spells on controller's turn.
#[must_use]
pub const fn resolve_triplets_lock(
    is_controllers_turn: bool,
    target_opponent_has_spells: bool,
) -> bool {
    is_controllers_turn && target_opponent_has_spells
}

/// Counts combined Dragon tribal triggers from hand reveal and battlefield presence.
#[must_use]
pub const fn resolve_dragon_tribal_count(dragons_in_hand: u32, dragons_on_bf: u32) -> u32 {
    dragons_in_hand.saturating_add(dragons_on_bf)
}

/// Computes Goblin combo token/damage output scaled by multiplier.
#[must_use]
pub const fn resolve_goblin_combo_count(goblins_on_bf: u32, multiplier: u32) -> u32 {
    goblins_on_bf.saturating_mul(multiplier)
}

/// Resolves Daxos-plus-Vampire life gain and experience counter growth per enchantment cast.
#[must_use]
pub const fn resolve_daxos_and_vampire_gain(
    starting_life: i32,
    enchantment_casts: u32,
) -> (i32, u32) {
    let gained = if enchantment_casts > i32::MAX as u32 {
        i32::MAX
    } else {
        enchantment_casts as i32
    };
    (starting_life.saturating_add(gained), enchantment_casts)
}

/// Returns ordered graveyard target IDs eligible for witness-style recursion (deduped).
#[must_use]
pub fn resolve_witness_recursion(graveyard_targets: &[ObjectId]) -> Vec<ObjectId> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &id in graveyard_targets {
        if seen.insert(id) {
            out.push(id);
        }
    }
    out
}

// ============================================================================
// 4. Parameterized Scenario Lifecycle & Batch Execution Contracts (CR 601, 608)
// ============================================================================

/// Execution phase of a parameterized scenario harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecyclePhase {
    /// Newly constructed harness awaiting preparation.
    Created,
    /// Prepared with cards, libraries, and preconditions.
    Prepared,
    /// Executed once with recorded run count.
    Executed,
    /// Finalized and verified clean.
    Finished,
}

/// Errors emitted on invalid scenario lifecycle transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LifecycleError {
    /// Empty case name rejected.
    #[error("scenario case name must not be empty")]
    MissingCaseName,
    /// Transition requested out of sequence.
    #[error("invalid lifecycle transition from {from:?} to {to:?}")]
    InvalidTransition {
        /// Current phase.
        from: LifecyclePhase,
        /// Requested target phase.
        to: LifecyclePhase,
    },
}

/// Fail-closed state machine for scenario preparation, execution, and completion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioLifecycleHarness {
    /// Scenario identifier.
    pub case_name: String,
    /// Current phase.
    pub phase: LifecyclePhase,
    /// Execution counter.
    pub runs: u32,
}

impl ScenarioLifecycleHarness {
    /// Creates a new harness in [`LifecyclePhase::Created`].
    pub fn make_tester(case_name: &str) -> Result<Self, LifecycleError> {
        if case_name.trim().is_empty() {
            return Err(LifecycleError::MissingCaseName);
        }
        Ok(Self {
            case_name: case_name.to_owned(),
            phase: LifecyclePhase::Created,
            runs: 0,
        })
    }

    /// Transitions `Created -> Prepared`.
    pub fn prepare(&mut self) -> Result<(), LifecycleError> {
        if self.phase != LifecyclePhase::Created {
            return Err(LifecycleError::InvalidTransition {
                from: self.phase,
                to: LifecyclePhase::Prepared,
            });
        }
        self.phase = LifecyclePhase::Prepared;
        Ok(())
    }

    /// Transitions `Prepared -> Executed` (or re-executes when already `Executed`).
    pub fn execute_single(&mut self) -> Result<u32, LifecycleError> {
        if !matches!(
            self.phase,
            LifecyclePhase::Prepared | LifecyclePhase::Executed
        ) {
            return Err(LifecycleError::InvalidTransition {
                from: self.phase,
                to: LifecyclePhase::Executed,
            });
        }
        self.phase = LifecyclePhase::Executed;
        self.runs = self.runs.saturating_add(1);
        Ok(self.runs)
    }

    /// Transitions `Executed -> Finished`.
    pub fn finish(&mut self) -> Result<LifecyclePhase, LifecycleError> {
        if self.phase != LifecyclePhase::Executed {
            return Err(LifecycleError::InvalidTransition {
                from: self.phase,
                to: LifecyclePhase::Finished,
            });
        }
        self.phase = LifecyclePhase::Finished;
        Ok(self.phase)
    }
}

/// Runs a full `make_tester -> prepare -> execute_single -> finish` lifecycle batch.
pub fn run_lifecycle_batch(case_names: &[&str]) -> Result<usize, LifecycleError> {
    let mut completed = 0_usize;
    for &name in case_names {
        let mut h = ScenarioLifecycleHarness::make_tester(name)?;
        h.prepare()?;
        let _ = h.execute_single()?;
        let _ = h.finish()?;
        completed += 1;
    }
    Ok(completed)
}
