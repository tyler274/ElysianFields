//! Clean-room custom fixture steps, rollback checkpoints, and state assertions
//! for reference-style conformance scenarios running against `ef_mtg_rules::GameState`.
//!
//! Covers: `CustomTargetDestroy`, `CustomTargetDamage`, `CustomCardWithAbility`,
//! `SetChoiceAmount`, `DisableManaAutoPayment`, `SetDieRollResult`, `RollbackTurns`
//! (wired directly to `ef_mtg_rules::RollbackJournal`), `AssertMonarch`, `AssertDayNight`,
//! `AssertEmblemCount`, `AssertWonTheGame`, `AssertAttacking`, and `AssertDungeonRoom`.
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, pure ASCII, standalone on `b2a921cd`.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64;
use ef_mtg_rules::commander::{RulesInitiativeState, RulesMonarchState, RulesUndercityRoom};
use ef_mtg_rules::planeswalker::{EmblemDescriptor, EmblemRegistry};
use ef_mtg_rules::state::RollbackJournal;
use ef_mtg_rules::{
    CardDefId, FormatRules, GameState, ObjectId, PermanentState, PlayerId, TapState, ZoneContents,
    ZoneId, ZoneKind,
};
use serde::{Deserialize, Serialize};

/// Day/Night designation state tracked by the fixture harness (CR 730).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureDayNight {
    /// Neither Day nor Night has been established.
    #[default]
    Neither,
    /// It is currently Day.
    Day,
    /// It is currently Night.
    Night,
}

impl FixtureDayNight {
    /// Stable lowercase ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Neither => "neither",
            Self::Day => "day",
            Self::Night => "night",
        }
    }

    const fn code(self) -> u8 {
        match self {
            Self::Neither => 0,
            Self::Day => 1,
            Self::Night => 2,
        }
    }
}

/// Single executable fixture step or assertion inside a [`FixtureScenario`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureStep {
    /// Destroys the first matching battlefield permanent controlled by `target_player`,
    /// moving it into their graveyard (mirrors `addCustomEffect_TargetDestroy`).
    CustomTargetDestroy {
        controller: PlayerId,
        target_player: PlayerId,
        target_name: String,
    },
    /// Deals `amount` damage directly to `target_player` (mirrors `addCustomEffect_TargetDamage`).
    CustomTargetDamage {
        controller: PlayerId,
        target_player: PlayerId,
        amount: i32,
    },
    /// Materializes a custom card permanent on `player`'s battlefield with arbitrary
    /// clean-room ability text (mirrors `addCustomCardWithAbility`).
    CustomCardWithAbility {
        player: PlayerId,
        name: String,
        is_creature: bool,
        power_toughness: Option<(i32, i32)>,
        ability_text: String,
    },
    /// Queues a deterministic integer choice amount (mirrors `setChoiceAmount`).
    SetChoiceAmount { player: PlayerId, amount: u32 },
    /// Toggles manual vs auto mana payment policy for `player`
    /// (mirrors `disableManaAutoPayment`).
    DisableManaAutoPayment { player: PlayerId, disabled: bool },
    /// Queues a deterministic die-roll result for `player` (mirrors `setDieRollResult`).
    SetDieRollResult { player: PlayerId, result: u32 },
    /// Rolls a die with `sides` faces, consuming the queued override first or falling back
    /// to a seeded deterministic SplitMix step, and checks `[min_val, max_val]`.
    RollDie {
        player: PlayerId,
        sides: u32,
        expected_min: u32,
        expected_max: u32,
    },
    /// Designates `player` as the Monarch (CR 724).
    SetMonarch { player: PlayerId },
    /// Transfers Monarch designation when `attacker` deals combat damage to `damaged`.
    CombatTransferMonarch {
        attacker: PlayerId,
        damaged: PlayerId,
    },
    /// Updates the Day/Night game state (CR 730).
    SetDayNight { state: FixtureDayNight },
    /// Creates a command-zone emblem controlled by `controller` (CR 114).
    AddEmblem {
        controller: PlayerId,
        source_card: String,
        effect_summary: String,
    },
    /// Grants the Initiative to `player` (CR 725).
    TakeInitiative { player: PlayerId },
    /// Advances `player` one room deeper into the Undercity dungeon.
    AdvanceDungeonRoom { player: PlayerId },
    /// Marks the named battlefield permanent controlled by `player` as attacking.
    DeclareAttacker { player: PlayerId, name: String },
    /// Marks `player` as having won the game (CR 104.2).
    MarkPlayerWon { player: PlayerId },
    /// Pushes a real `ef_mtg_rules::RollbackCheckpoint` plus fixture side-state snapshot.
    CheckpointTurn,
    /// Rolls back `count` checkpoints via `RollbackJournal::rollback_last` (mirrors `rollbackTurns`).
    RollbackTurns { count: usize },
    /// Asserts current Monarch seat (`None` if no Monarch).
    AssertMonarch { expected: Option<PlayerId> },
    /// Asserts current Day/Night state.
    AssertDayNight { expected: FixtureDayNight },
    /// Asserts exact command-zone emblem count controlled by `player`.
    AssertEmblemCount { player: PlayerId, expected: usize },
    /// Asserts whether `player` has won the game.
    AssertWonTheGame { player: PlayerId, expected: bool },
    /// Asserts whether `player`'s named battlefield permanent is currently attacking.
    AssertAttacking {
        player: PlayerId,
        name: String,
        expected: bool,
    },
    /// Asserts `player`'s current Undercity dungeon room.
    AssertDungeonRoom {
        player: PlayerId,
        expected: Option<RulesUndercityRoom>,
    },
    /// Asserts exact life total for `player`.
    AssertLife { player: PlayerId, expected: i32 },
    /// Asserts whether `player` controls a permanent named `name` on the battlefield.
    AssertPermanentPresent {
        player: PlayerId,
        name: String,
        expected_present: bool,
    },
    /// Asserts exact object count in `zone` for `player`.
    AssertZoneCount {
        player: PlayerId,
        zone: ZoneKind,
        expected: usize,
    },
    /// Asserts whether `player`'s mana auto-payment is disabled.
    AssertManaAutoPaymentDisabled { player: PlayerId, expected: bool },
    /// Asserts `player`'s queued choice amount.
    AssertChoiceAmount {
        player: PlayerId,
        expected: Option<u32>,
    },
    /// Blinks the named permanent controlled by `target_player` (CR 701.15):
    /// exiles it and returns it under its owner's control as a new object with
    /// fresh `ObjectId`, reset counters, untapped state, and cleared combat/blitz flags.
    CustomTargetBlink {
        controller: PlayerId,
        target_player: PlayerId,
        target_name: String,
    },
    /// Initializes `player`'s ordered library from top (`index 0`) to bottom.
    InitLibrary {
        player: PlayerId,
        cards_top_to_bottom: Vec<String>,
    },
    /// Asserts `player`'s exact ordered library from top (`index 0`) to bottom.
    AssertLibrary {
        player: PlayerId,
        expected_top_to_bottom: Vec<String>,
    },
    /// Marks the named permanent controlled by `player` as cast for its Blitz cost (CR 702.152).
    MarkBlitzed { player: PlayerId, name: String },
    /// Asserts whether the named permanent controlled by `player` is marked Blitzed.
    AssertBlitzed {
        player: PlayerId,
        name: String,
        expected: bool,
    },
    /// Places a Battle card on `controller`'s battlefield with `protector` and `defense` counters (CR 310).
    AddBattle {
        controller: PlayerId,
        protector: PlayerId,
        name: String,
        defense: u32,
    },
    /// Removes `amount` defense counters from the named Battle card (saturating at 0).
    DamageBattle {
        controller: PlayerId,
        name: String,
        amount: u32,
    },
    /// Asserts a Battle card's defense counter count and protector.
    AssertBattle {
        controller: PlayerId,
        name: String,
        expected_defense: Option<u32>,
        expected_protector: Option<PlayerId>,
    },
    /// Places counters of `counter_label` on a named exiled card owned by `player` (CR 702.126).
    AddCounterOnExiledCard {
        player: PlayerId,
        card_name: String,
        counter_label: String,
        amount: u32,
    },
    /// Asserts the counter count of `counter_label` on a named exiled card owned by `player`.
    AssertCounterOnExiledCardCount {
        player: PlayerId,
        card_name: String,
        counter_label: String,
        expected: u32,
    },
    /// Opens a rollback-after-actions bracket using `ef_mtg_rules::RollbackJournal`.
    RollbackAfterActionsStart,
    /// Rolls back all state changes since the matching `RollbackAfterActionsStart`.
    RollbackAfterActionsEnd,
    /// Sets the active Planechase plane card controlled by `controller`.
    AddPlane { controller: PlayerId, name: String },
    /// Asserts the currently active Planechase plane name.
    AssertActivePlane { expected: Option<String> },
    /// Records a deterministic player choice made on ability activation.
    PlayerChooseOnActivate { player: PlayerId, choice: String },
    /// Records a deterministic player choice made on ability resolution.
    PlayerChooseOnResolve { player: PlayerId, choice: String },
    /// Asserts the last recorded activation/resolution choice for `player`.
    AssertRecordedChoice {
        player: PlayerId,
        on_resolve: bool,
        expected: Option<String>,
    },
}

/// Complete executable custom-fixture conformance scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureScenario {
    /// Stable scenario identifier.
    pub id: String,
    /// Pure-ASCII display name.
    pub name: String,
    /// Rules format governing starting life and player seating.
    pub format: FormatRules,
    /// Participating player IDs.
    pub players: Vec<PlayerId>,
    /// Deterministic seed used for die-roll fallback when no override is queued.
    pub seed: u64,
    /// Ordered sequence of steps and assertions.
    pub steps: Vec<FixtureStep>,
}

/// Structured assertion or rollback failure captured during fixture execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureAssertionFailure {
    /// Identifier of the failing scenario.
    pub scenario_id: String,
    /// Zero-based index of the failing step.
    pub step_index: usize,
    /// Machine-readable assertion category.
    pub kind: String,
    /// Expected value formatted as pure ASCII.
    pub expected: String,
    /// Actual observed value formatted as pure ASCII.
    pub actual: String,
}

/// Result produced by executing one [`FixtureScenario`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureScenarioResult {
    /// Matching scenario identifier.
    pub scenario_id: String,
    /// Matching scenario display name.
    pub name: String,
    /// `true` iff zero failures occurred.
    pub passed: bool,
    /// Total steps executed.
    pub steps_executed: usize,
    /// Total assertions evaluated.
    pub assertions_checked: usize,
    /// Total rollbacks executed successfully.
    pub rollbacks_executed: usize,
    /// Structured failures captured (empty on pass).
    pub failures: Vec<FixtureAssertionFailure>,
    /// Final life totals keyed by numeric player ID.
    pub final_life_by_player: BTreeMap<u64, i32>,
    /// Deterministic FNV-1a 64-bit execution digest.
    pub receipt_digest: u64,
}

/// Aggregate summary returned by [`run_fixture_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureSuiteSummary {
    /// Total scenarios executed.
    pub total_scenarios: usize,
    /// Count of passing scenarios.
    pub passed_scenarios: usize,
    /// Count of failing scenarios.
    pub failed_scenarios: usize,
    /// Sum of executed steps across all scenarios.
    pub total_steps: usize,
    /// Sum of assertions checked across all scenarios.
    pub total_assertions: usize,
    /// Sum of successful rollbacks across all scenarios.
    pub total_rollbacks: usize,
    /// Deterministic FNV-1a 64-bit suite digest.
    pub suite_digest: u64,
    /// Per-scenario execution results in order.
    pub results: Vec<FixtureScenarioResult>,
}

#[derive(Debug, Clone)]
struct FixtureSideState {
    monarch: RulesMonarchState,
    initiative: RulesInitiativeState,
    emblems: EmblemRegistry,
    day_night: FixtureDayNight,
    choice_amounts: BTreeMap<PlayerId, u32>,
    mana_auto_payment_disabled: BTreeMap<PlayerId, bool>,
    die_roll_queue: BTreeMap<PlayerId, Vec<u32>>,
    attacking_ids: BTreeSet<ObjectId>,
    won_players: BTreeSet<PlayerId>,
    custom_ability_text: BTreeMap<ObjectId, String>,
    object_names: BTreeMap<ObjectId, String>,
    libraries: BTreeMap<PlayerId, Vec<(ObjectId, String)>>,
    blitzed_ids: BTreeSet<ObjectId>,
    battles: BTreeMap<(PlayerId, String), (u32, PlayerId)>,
    exiled_counters: BTreeMap<(PlayerId, String, String), u32>,
    active_plane: Option<String>,
    activate_choices: BTreeMap<PlayerId, String>,
    resolve_choices: BTreeMap<PlayerId, String>,
}

impl FixtureSideState {
    fn new() -> Self {
        Self {
            monarch: RulesMonarchState::new(),
            initiative: RulesInitiativeState::new(),
            emblems: EmblemRegistry::new(),
            day_night: FixtureDayNight::Neither,
            choice_amounts: BTreeMap::new(),
            mana_auto_payment_disabled: BTreeMap::new(),
            die_roll_queue: BTreeMap::new(),
            attacking_ids: BTreeSet::new(),
            won_players: BTreeSet::new(),
            custom_ability_text: BTreeMap::new(),
            object_names: BTreeMap::new(),
            libraries: BTreeMap::new(),
            blitzed_ids: BTreeSet::new(),
            battles: BTreeMap::new(),
            exiled_counters: BTreeMap::new(),
            active_plane: None,
            activate_choices: BTreeMap::new(),
            resolve_choices: BTreeMap::new(),
        }
    }
}

/// Executes a single [`FixtureScenario`] against real `GameState` + `RollbackJournal`
/// and returns a deterministic [`FixtureScenarioResult`].
#[must_use]
pub fn run_fixture_scenario(scenario: &FixtureScenario) -> FixtureScenarioResult {
    let mut state = match GameState::new_game(scenario.format, scenario.players.clone()) {
        Ok(s) => s,
        Err(err) => {
            return FixtureScenarioResult {
                scenario_id: scenario.id.clone(),
                name: scenario.name.clone(),
                passed: false,
                steps_executed: 0,
                assertions_checked: 0,
                rollbacks_executed: 0,
                failures: vec![FixtureAssertionFailure {
                    scenario_id: scenario.id.clone(),
                    step_index: 0,
                    kind: "init".to_owned(),
                    expected: "valid GameState".to_owned(),
                    actual: err.to_string(),
                }],
                final_life_by_player: BTreeMap::new(),
                receipt_digest: 0,
            };
        }
    };
    for &p in &scenario.players {
        for kind in [
            ZoneKind::Library,
            ZoneKind::Hand,
            ZoneKind::Battlefield,
            ZoneKind::Graveyard,
            ZoneKind::Command,
        ] {
            let _ = ensure_zone(&mut state, kind, Some(p));
        }
    }
    let _ = ensure_zone(&mut state, ZoneKind::Exile, None);
    let _ = ensure_zone(&mut state, ZoneKind::Stack, None);
    let mut journal = RollbackJournal::new();
    let mut side_snapshots: Vec<FixtureSideState> = Vec::new();
    let mut side = FixtureSideState::new();
    let mut rng_state = scenario.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut next_object_id: u64 = 1;

    let mut steps_executed = 0usize;
    let mut assertions_checked = 0usize;
    let mut rollbacks_executed = 0usize;
    let mut failures: Vec<FixtureAssertionFailure> = Vec::new();

    for (step_idx, step) in scenario.steps.iter().enumerate() {
        steps_executed = steps_executed.saturating_add(1);
        match step {
            FixtureStep::CustomCardWithAbility {
                player,
                name,
                is_creature,
                power_toughness,
                ability_text,
            } => {
                let oid = ObjectId(next_object_id);
                next_object_id = next_object_id.saturating_add(1);
                let bf_zone = zone_key(ZoneKind::Battlefield, Some(*player));
                insert_object_in_zone(
                    &mut state,
                    bf_zone,
                    ZoneKind::Battlefield,
                    Some(*player),
                    oid,
                );
                let (power, toughness) = power_toughness.unwrap_or((0, 0));
                let perm = PermanentState {
                    object_id: oid,
                    card_def_id: CardDefId::new(format!("fixture_{}", oid.0)),
                    controller: *player,
                    owner: *player,
                    tapped_state: TapState::Untapped,
                    counters: BTreeMap::new(),
                    power,
                    toughness,
                    marked_damage: 0,
                    is_creature: *is_creature,
                };
                state.permanents.insert(oid, perm);
                side.object_names.insert(oid, name.clone());
                side.custom_ability_text.insert(oid, ability_text.clone());
            }
            FixtureStep::CustomTargetDestroy {
                controller: _,
                target_player,
                target_name,
            } => {
                if let Some(oid) =
                    find_permanent_by_name(&state, &side, *target_player, target_name)
                {
                    let bf_zone = zone_key(ZoneKind::Battlefield, Some(*target_player));
                    let gy_zone = zone_key(ZoneKind::Graveyard, Some(*target_player));
                    remove_object_from_zone(&mut state, bf_zone, oid);
                    insert_object_in_zone(
                        &mut state,
                        gy_zone,
                        ZoneKind::Graveyard,
                        Some(*target_player),
                        oid,
                    );
                    state.permanents.remove(&oid);
                    side.attacking_ids.remove(&oid);
                }
            }
            FixtureStep::CustomTargetDamage {
                controller: _,
                target_player,
                amount,
            } => {
                if let Some(ps) = state.players.get_mut(target_player) {
                    ps.life = ps.life.saturating_sub((*amount).max(0));
                }
            }
            FixtureStep::SetChoiceAmount { player, amount } => {
                side.choice_amounts.insert(*player, *amount);
            }
            FixtureStep::DisableManaAutoPayment { player, disabled } => {
                side.mana_auto_payment_disabled.insert(*player, *disabled);
            }
            FixtureStep::SetDieRollResult { player, result } => {
                side.die_roll_queue
                    .entry(*player)
                    .or_default()
                    .push(*result);
            }
            FixtureStep::RollDie {
                player,
                sides,
                expected_min,
                expected_max,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let safe_sides = (*sides).max(1);
                let value = if let Some(q) = side.die_roll_queue.get_mut(player)
                    && !q.is_empty()
                {
                    q.remove(0)
                } else {
                    rng_state = splitmix64_next(rng_state);
                    ((rng_state % u64::from(safe_sides)) + 1) as u32
                };
                if value < *expected_min || value > *expected_max {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "die_roll_range".to_owned(),
                        expected: format!("[{expected_min}, {expected_max}]"),
                        actual: value.to_string(),
                    });
                }
            }
            FixtureStep::SetMonarch { player } => {
                side.monarch.become_monarch(*player);
            }
            FixtureStep::CombatTransferMonarch { attacker, damaged } => {
                let _ = side.monarch.transfer_on_combat_damage(*attacker, *damaged);
            }
            FixtureStep::SetDayNight { state: dn } => {
                side.day_night = *dn;
            }
            FixtureStep::AddEmblem {
                controller,
                source_card,
                effect_summary,
            } => {
                let oid = ObjectId(next_object_id);
                next_object_id = next_object_id.saturating_add(1);
                let desc = EmblemDescriptor::new_command_zone(
                    oid,
                    *controller,
                    source_card.clone(),
                    effect_summary.clone(),
                );
                let _ = side.emblems.push(desc);
            }
            FixtureStep::TakeInitiative { player } => {
                let _ = side.initiative.take_initiative(*player);
            }
            FixtureStep::AdvanceDungeonRoom { player } => {
                let _ = side.initiative.advance_room(*player);
            }
            FixtureStep::DeclareAttacker { player, name } => {
                if let Some(oid) = find_permanent_by_name(&state, &side, *player, name) {
                    if let Some(perm) = state.permanents.get_mut(&oid) {
                        perm.tapped_state = TapState::Tapped;
                    }
                    side.attacking_ids.insert(oid);
                }
            }
            FixtureStep::MarkPlayerWon { player } => {
                side.won_players.insert(*player);
            }
            FixtureStep::CheckpointTurn => {
                let _ = journal.begin(&state, rng_state, next_object_id);
                if side_snapshots.len() >= RollbackJournal::MAX_DEPTH {
                    let _ = side_snapshots.remove(0);
                }
                side_snapshots.push(side.clone());
            }
            FixtureStep::RollbackTurns { count } => {
                for _ in 0..*count {
                    match journal.rollback_last(&mut state) {
                        Ok((restored_rng, restored_next_id)) => {
                            rng_state = restored_rng;
                            next_object_id = restored_next_id;
                            if let Some(snap) = side_snapshots.pop() {
                                side = snap;
                            }
                            rollbacks_executed = rollbacks_executed.saturating_add(1);
                        }
                        Err(err) => {
                            failures.push(FixtureAssertionFailure {
                                scenario_id: scenario.id.clone(),
                                step_index: step_idx,
                                kind: "rollback_turns".to_owned(),
                                expected: "checkpoint_available".to_owned(),
                                actual: format!("{err:?}"),
                            });
                            break;
                        }
                    }
                }
            }
            FixtureStep::AssertMonarch { expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = side.monarch.current();
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_monarch".to_owned(),
                        expected: format!("{expected:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            FixtureStep::AssertDayNight { expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                if side.day_night != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_day_night".to_owned(),
                        expected: expected.as_str().to_owned(),
                        actual: side.day_night.as_str().to_owned(),
                    });
                }
            }
            FixtureStep::AssertEmblemCount { player, expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = side.emblems.for_controller(*player).len();
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_emblem_count".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AssertWonTheGame { player, expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = side.won_players.contains(player);
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_won_the_game".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AssertAttacking {
                player,
                name,
                expected,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = find_permanent_by_name(&state, &side, *player, name)
                    .is_some_and(|oid| side.attacking_ids.contains(&oid));
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("assert_attacking:{name}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AssertDungeonRoom { player, expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = side.initiative.current_room(*player);
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_dungeon_room".to_owned(),
                        expected: format!("{expected:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            FixtureStep::AssertLife { player, expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = state.players.get(player).map_or(0, |p| p.life);
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_life".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AssertPermanentPresent {
                player,
                name,
                expected_present,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = find_permanent_by_name(&state, &side, *player, name).is_some();
                if actual != *expected_present {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("assert_permanent_present:{name}"),
                        expected: expected_present.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AssertZoneCount {
                player,
                zone,
                expected,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let owner_opt = if *zone == ZoneKind::Exile || *zone == ZoneKind::Stack {
                    None
                } else {
                    Some(*player)
                };
                let zid = zone_key(*zone, owner_opt);
                let actual = state.zones.get(&zid).map_or(0, ZoneContents::len);
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("assert_zone_count:{zone:?}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AssertManaAutoPaymentDisabled { player, expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = side
                    .mana_auto_payment_disabled
                    .get(player)
                    .copied()
                    .unwrap_or(false);
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_mana_auto_payment_disabled".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AssertChoiceAmount { player, expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = side.choice_amounts.get(player).copied();
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_choice_amount".to_owned(),
                        expected: format!("{expected:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            FixtureStep::CustomTargetBlink {
                controller: _,
                target_player,
                target_name,
            } => {
                if let Some(old_oid) =
                    find_permanent_by_name(&state, &side, *target_player, target_name)
                {
                    let bf_zone = zone_key(ZoneKind::Battlefield, Some(*target_player));
                    let exile_zone = zone_key(ZoneKind::Exile, None);
                    let prev_perm = state.permanents.remove(&old_oid);
                    remove_object_from_zone(&mut state, bf_zone, old_oid);
                    insert_object_in_zone(&mut state, exile_zone, ZoneKind::Exile, None, old_oid);
                    side.attacking_ids.remove(&old_oid);
                    side.blitzed_ids.remove(&old_oid);
                    let prev_ability = side.custom_ability_text.remove(&old_oid);

                    // Return immediately with a fresh ObjectId, reset counters, and untapped state.
                    remove_object_from_zone(&mut state, exile_zone, old_oid);
                    let new_oid = ObjectId(next_object_id);
                    next_object_id = next_object_id.saturating_add(1);
                    let owner = prev_perm.as_ref().map_or(*target_player, |p| p.owner);
                    let owner_bf = zone_key(ZoneKind::Battlefield, Some(owner));
                    insert_object_in_zone(
                        &mut state,
                        owner_bf,
                        ZoneKind::Battlefield,
                        Some(owner),
                        new_oid,
                    );
                    let (is_creature, power, toughness) = prev_perm
                        .as_ref()
                        .map_or((false, 0, 0), |p| (p.is_creature, p.power, p.toughness));
                    state.permanents.insert(
                        new_oid,
                        PermanentState {
                            object_id: new_oid,
                            card_def_id: CardDefId::new(format!("fixture_{}", new_oid.0)),
                            controller: owner,
                            owner,
                            tapped_state: TapState::Untapped,
                            counters: BTreeMap::new(),
                            power,
                            toughness,
                            marked_damage: 0,
                            is_creature,
                        },
                    );
                    side.object_names.insert(new_oid, target_name.clone());
                    if let Some(ab) = prev_ability {
                        side.custom_ability_text.insert(new_oid, ab);
                    }
                }
            }
            FixtureStep::InitLibrary {
                player,
                cards_top_to_bottom,
            } => {
                let lib_zone = zone_key(ZoneKind::Library, Some(*player));
                if let Some(contents) = state.zones.get_mut(&lib_zone) {
                    let existing: Vec<ObjectId> = contents.objects().to_vec();
                    for oid in existing {
                        let _ = contents.remove(oid);
                    }
                }
                let mut entries = Vec::with_capacity(cards_top_to_bottom.len());
                // Push bottom-to-top so index 0 is top of library.
                for name in cards_top_to_bottom.iter().rev() {
                    let oid = ObjectId(next_object_id);
                    next_object_id = next_object_id.saturating_add(1);
                    insert_object_in_zone(
                        &mut state,
                        lib_zone,
                        ZoneKind::Library,
                        Some(*player),
                        oid,
                    );
                    side.object_names.insert(oid, name.clone());
                    entries.push((oid, name.clone()));
                }
                entries.reverse();
                side.libraries.insert(*player, entries);
            }
            FixtureStep::AssertLibrary {
                player,
                expected_top_to_bottom,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual: Vec<String> = side
                    .libraries
                    .get(player)
                    .map(|v| v.iter().map(|(_, n)| n.clone()).collect())
                    .unwrap_or_default();
                if actual != *expected_top_to_bottom {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_library".to_owned(),
                        expected: format!("{expected_top_to_bottom:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            FixtureStep::MarkBlitzed { player, name } => {
                if let Some(oid) = find_permanent_by_name(&state, &side, *player, name) {
                    side.blitzed_ids.insert(oid);
                }
            }
            FixtureStep::AssertBlitzed {
                player,
                name,
                expected,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = find_permanent_by_name(&state, &side, *player, name)
                    .is_some_and(|oid| side.blitzed_ids.contains(&oid));
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("assert_blitzed:{name}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::AddBattle {
                controller,
                protector,
                name,
                defense,
            } => {
                let oid = ObjectId(next_object_id);
                next_object_id = next_object_id.saturating_add(1);
                let bf_zone = zone_key(ZoneKind::Battlefield, Some(*controller));
                insert_object_in_zone(
                    &mut state,
                    bf_zone,
                    ZoneKind::Battlefield,
                    Some(*controller),
                    oid,
                );
                state.permanents.insert(
                    oid,
                    PermanentState {
                        object_id: oid,
                        card_def_id: CardDefId::new(format!("battle_{}", oid.0)),
                        controller: *controller,
                        owner: *controller,
                        tapped_state: TapState::Untapped,
                        counters: BTreeMap::new(),
                        power: 0,
                        toughness: 0,
                        marked_damage: 0,
                        is_creature: false,
                    },
                );
                side.object_names.insert(oid, name.clone());
                side.battles
                    .insert((*controller, name.clone()), (*defense, *protector));
            }
            FixtureStep::DamageBattle {
                controller,
                name,
                amount,
            } => {
                if let Some((def, _)) = side.battles.get_mut(&(*controller, name.clone())) {
                    *def = def.saturating_sub(*amount);
                }
            }
            FixtureStep::AssertBattle {
                controller,
                name,
                expected_defense,
                expected_protector,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let entry = side.battles.get(&(*controller, name.clone())).copied();
                let actual_def = entry.map(|(d, _)| d);
                let actual_prot = entry.map(|(_, p)| p);
                if actual_def != *expected_defense || actual_prot != *expected_protector {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("assert_battle:{name}"),
                        expected: format!("def={expected_defense:?},prot={expected_protector:?}"),
                        actual: format!("def={actual_def:?},prot={actual_prot:?}"),
                    });
                }
            }
            FixtureStep::AddCounterOnExiledCard {
                player,
                card_name,
                counter_label,
                amount,
            } => {
                let key = (*player, card_name.clone(), counter_label.clone());
                let cur = side.exiled_counters.entry(key).or_insert(0);
                *cur = cur.saturating_add(*amount);
            }
            FixtureStep::AssertCounterOnExiledCardCount {
                player,
                card_name,
                counter_label,
                expected,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let key = (*player, card_name.clone(), counter_label.clone());
                let actual = side.exiled_counters.get(&key).copied().unwrap_or(0);
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("assert_exiled_counter:{card_name}:{counter_label}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            FixtureStep::RollbackAfterActionsStart => {
                let _ = journal.begin(&state, rng_state, next_object_id);
                if side_snapshots.len() >= RollbackJournal::MAX_DEPTH {
                    let _ = side_snapshots.remove(0);
                }
                side_snapshots.push(side.clone());
            }
            FixtureStep::RollbackAfterActionsEnd => match journal.rollback_last(&mut state) {
                Ok((restored_rng, restored_next_id)) => {
                    rng_state = restored_rng;
                    next_object_id = restored_next_id;
                    if let Some(snap) = side_snapshots.pop() {
                        side = snap;
                    }
                    rollbacks_executed = rollbacks_executed.saturating_add(1);
                }
                Err(err) => {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "rollback_after_actions_end".to_owned(),
                        expected: "checkpoint_available".to_owned(),
                        actual: format!("{err:?}"),
                    });
                }
            },
            FixtureStep::AddPlane {
                controller: _,
                name,
            } => {
                side.active_plane = Some(name.clone());
            }
            FixtureStep::AssertActivePlane { expected } => {
                assertions_checked = assertions_checked.saturating_add(1);
                if side.active_plane != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "assert_active_plane".to_owned(),
                        expected: format!("{expected:?}"),
                        actual: format!("{:?}", side.active_plane),
                    });
                }
            }
            FixtureStep::PlayerChooseOnActivate { player, choice } => {
                side.activate_choices.insert(*player, choice.clone());
            }
            FixtureStep::PlayerChooseOnResolve { player, choice } => {
                side.resolve_choices.insert(*player, choice.clone());
            }
            FixtureStep::AssertRecordedChoice {
                player,
                on_resolve,
                expected,
            } => {
                assertions_checked = assertions_checked.saturating_add(1);
                let actual = if *on_resolve {
                    side.resolve_choices.get(player).cloned()
                } else {
                    side.activate_choices.get(player).cloned()
                };
                if actual != *expected {
                    failures.push(FixtureAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: if *on_resolve {
                            "assert_choice_on_resolve".to_owned()
                        } else {
                            "assert_choice_on_activate".to_owned()
                        },
                        expected: format!("{expected:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
        }
    }

    let final_life_by_player: BTreeMap<u64, i32> = state
        .players
        .iter()
        .map(|(&pid, ps)| (u64::from(pid.0), ps.life))
        .collect();
    let passed = failures.is_empty();

    let mut digest_bytes = Vec::new();
    digest_bytes.extend_from_slice(scenario.id.as_bytes());
    digest_bytes.push(u8::from(passed));
    digest_bytes.push(side.day_night.code());
    digest_bytes.extend_from_slice(&(steps_executed as u64).to_le_bytes());
    digest_bytes.extend_from_slice(&(assertions_checked as u64).to_le_bytes());
    digest_bytes.extend_from_slice(&(rollbacks_executed as u64).to_le_bytes());
    digest_bytes.extend_from_slice(&(side.emblems.len() as u64).to_le_bytes());
    for (&pid, &life) in &final_life_by_player {
        digest_bytes.extend_from_slice(&pid.to_le_bytes());
        digest_bytes.extend_from_slice(&life.to_le_bytes());
    }
    let receipt_digest = fnv1a_64(&digest_bytes);

    FixtureScenarioResult {
        scenario_id: scenario.id.clone(),
        name: scenario.name.clone(),
        passed,
        steps_executed,
        assertions_checked,
        rollbacks_executed,
        failures,
        final_life_by_player,
        receipt_digest,
    }
}

/// Runs a suite of [`FixtureScenario`] definitions and returns a deterministic summary.
#[must_use]
pub fn run_fixture_suite(scenarios: &[FixtureScenario]) -> FixtureSuiteSummary {
    let mut results = Vec::with_capacity(scenarios.len());
    let mut passed_scenarios = 0usize;
    let mut failed_scenarios = 0usize;
    let mut total_steps = 0usize;
    let mut total_assertions = 0usize;
    let mut total_rollbacks = 0usize;
    let mut suite_bytes = Vec::new();

    for sc in scenarios {
        let res = run_fixture_scenario(sc);
        if res.passed {
            passed_scenarios = passed_scenarios.saturating_add(1);
        } else {
            failed_scenarios = failed_scenarios.saturating_add(1);
        }
        total_steps = total_steps.saturating_add(res.steps_executed);
        total_assertions = total_assertions.saturating_add(res.assertions_checked);
        total_rollbacks = total_rollbacks.saturating_add(res.rollbacks_executed);
        suite_bytes.extend_from_slice(&res.receipt_digest.to_le_bytes());
        results.push(res);
    }

    FixtureSuiteSummary {
        total_scenarios: scenarios.len(),
        passed_scenarios,
        failed_scenarios,
        total_steps,
        total_assertions,
        total_rollbacks,
        suite_digest: fnv1a_64(&suite_bytes),
        results,
    }
}

fn find_permanent_by_name(
    state: &GameState,
    side: &FixtureSideState,
    controller: PlayerId,
    name: &str,
) -> Option<ObjectId> {
    state
        .permanents
        .iter()
        .find(|(oid, perm)| {
            perm.controller == controller
                && side
                    .object_names
                    .get(oid)
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .map(|(&oid, _)| oid)
}

fn zone_key(kind: ZoneKind, owner: Option<PlayerId>) -> ZoneId {
    let kind_code = match kind {
        ZoneKind::Library => 1u64,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Stack => 5,
        ZoneKind::Exile => 6,
        ZoneKind::Command => 7,
    };
    let owner_code = match owner {
        Some(p) => u64::from(p.0).saturating_add(1),
        None => 0,
    };
    ZoneId((owner_code << 8) | kind_code)
}

fn ensure_zone(
    state: &mut GameState,
    kind: ZoneKind,
    owner: Option<PlayerId>,
) -> &mut ZoneContents {
    let zid = zone_key(kind, owner);
    state
        .zones
        .entry(zid)
        .or_insert_with(|| ZoneContents::new(zid, kind, owner))
}

fn insert_object_in_zone(
    state: &mut GameState,
    zone: ZoneId,
    kind: ZoneKind,
    owner: Option<PlayerId>,
    oid: ObjectId,
) {
    let contents = state
        .zones
        .entry(zone)
        .or_insert_with(|| ZoneContents::new(zone, kind, owner));
    contents.push_top(oid);
}

fn remove_object_from_zone(state: &mut GameState, zone: ZoneId, oid: ObjectId) {
    if let Some(contents) = state.zones.get_mut(&zone) {
        let _ = contents.remove(oid);
    }
}

const fn splitmix64_next(mut state: u64) -> u64 {
    state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
