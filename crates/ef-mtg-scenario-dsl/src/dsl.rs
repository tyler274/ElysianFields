//! Declarative fluent DSL for deterministic MTG rules scenarios and assertions.

use std::fmt;

use ef_mtg_rules::{
    ActionLegality, FormatRules, GameAction, GameEngine, IllegalityReason, LossReason, ObjectId,
    ObjectMetadata, PlayerId, PlayerStatus, ZoneKind,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::loop_guard::{
    LoopDetectionOutcome, LoopDetector, LoopStateFingerprint, verify_zone_conservation,
};

/// Logical rules category classifying a tournament or judge scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioCategory {
    /// LIFO stack ordering, APNAP triggers, Split Second, and priority passing.
    StackPriority,
    /// CR 613 layers 1-7d, dependency graphs, and cycle fallback.
    LayersAndDeps,
    /// CR 614/616 replacement effect ordering, self-replacement, and prevention shields.
    ReplacementChains,
    /// CR 104.4b loops, CR 727 recursive subgames, and CR 729 cast rollback.
    LoopsAndDraws,
    /// CR 903 Commander damage, tax, Partners, Backgrounds, and combat keywords.
    CommanderRules,
    /// CR 800.4a elimination cleanup, Star/Emperor formats, politics, and CR 104.4a draws.
    MultiplayerElimination,
}

impl ScenarioCategory {
    /// All six scenario categories in canonical order.
    pub const ALL: [Self; 6] = [
        Self::StackPriority,
        Self::LayersAndDeps,
        Self::ReplacementChains,
        Self::LoopsAndDraws,
        Self::CommanderRules,
        Self::MultiplayerElimination,
    ];

    /// Stable snake_case identifier for reporting and hashing.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StackPriority => "stack_priority",
            Self::LayersAndDeps => "layers_and_deps",
            Self::ReplacementChains => "replacement_chains",
            Self::LoopsAndDraws => "loops_and_draws",
            Self::CommanderRules => "commander_rules",
            Self::MultiplayerElimination => "multiplayer_elimination",
        }
    }
}

impl fmt::Display for ScenarioCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Typed errors emitted by the scenario DSL and suite runner.
#[derive(Debug, Error)]
pub enum ScenarioDslError {
    /// Failed to initialize the underlying rules engine turn order.
    #[error("turn order initialization error: {0}")]
    TurnOrder(#[from] ef_mtg_rules::TurnOrderError),
    /// Subgame session error during scenario execution.
    #[error("subgame error: {0}")]
    Subgame(#[from] ef_mtg_subgames::SubgameError),
    /// Commander deck validation error.
    #[error("commander deck validation error: {0}")]
    DeckValidation(#[from] ef_mtg_rules::DeckValidationError),
    /// Politics Undercity initiative error.
    #[error("initiative error: {0}")]
    Initiative(#[from] ef_mtg_politics::InitiativeError),
    /// Submitted action was rejected as illegal by the rules engine.
    #[error("illegal action by {player}: {reason:?}")]
    ActionIllegal {
        /// Acting player.
        player: PlayerId,
        /// Structured illegality reason.
        reason: IllegalityReason,
    },
}

/// Single declarative mutation or assertion executed within a scenario script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioStep {
    /// Sets a player's life total directly for scenario setup.
    SetLife {
        /// Target player.
        player: PlayerId,
        /// New life total.
        life: i32,
    },
    /// Places a card object into a specific zone (and registers metadata/battlefield state).
    RegisterCard {
        /// Card simulation metadata.
        meta: ObjectMetadata,
        /// Destination zone.
        zone: ZoneKind,
        /// Owning player for per-player zones (`None` for shared zones).
        owner: Option<PlayerId>,
    },
    /// Advances the turn step/phase `steps` times.
    AdvancePhase {
        /// Number of step transitions to execute.
        steps: usize,
    },
    /// Executes a legal [`GameAction`] on behalf of `player`.
    ApplyAction {
        /// Acting player.
        player: PlayerId,
        /// Action payload to submit to [`GameEngine::apply_action`].
        action: GameAction,
    },
    /// Passes priority for every active player in sequence until stack resolves or phase advances.
    PassAllPriority,
    /// Eliminates `player` and applies CR 800.4a permanent and stack-item cleanup.
    EliminatePlayer {
        /// Eliminated player.
        player: PlayerId,
    },
    /// Injects a state fingerprint into the scenario's [`LoopDetector`].
    InjectLoopStep {
        /// Canonical state fingerprint observed at this step.
        fingerprint: LoopStateFingerprint,
        /// Whether the cycle step is mandatory (`true`) or interruptible (`false`).
        is_mandatory: bool,
        /// Player holding priority at this step.
        active_player: PlayerId,
    },
    /// Asserts a player's exact life total.
    AssertLife {
        /// Checked player.
        player: PlayerId,
        /// Expected life total.
        expected: i32,
    },
    /// Asserts that `object_id` currently resides in the expected zone.
    AssertZone {
        /// Checked object ID.
        object_id: ObjectId,
        /// Expected zone kind.
        expected_zone: ZoneKind,
        /// Expected zone owner (`None` for shared zones).
        expected_owner: Option<PlayerId>,
    },
    /// Asserts that `object_id` is currently a live permanent on the battlefield.
    AssertPermanentAlive {
        /// Checked permanent ID.
        object_id: ObjectId,
    },
    /// Asserts that `object_id` is no longer present on the battlefield.
    AssertPermanentDead {
        /// Checked permanent ID.
        object_id: ObjectId,
    },
    /// Asserts cumulative combat damage dealt to `player` by `commander`.
    AssertCommanderDamage {
        /// Damaged player.
        player: PlayerId,
        /// Source commander object ID.
        commander: ObjectId,
        /// Expected cumulative combat damage.
        expected: u32,
    },
    /// Asserts the current match winner (`None` when ongoing or drawn).
    AssertWinner {
        /// Expected winner option.
        expected: Option<PlayerId>,
    },
    /// Asserts that the loop guard detected a CR 104.4b mandatory infinite draw.
    AssertLoopDraw {
        /// Optionally verifies the exact detected cycle length.
        expected_cycle_len: Option<usize>,
    },
}

/// Structured mismatch captured when a scenario assertion fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioAssertionFailure {
    /// Zero-based index of the failing step in the scenario script.
    pub step_index: usize,
    /// Human-readable assertion label.
    pub description: String,
    /// Expected value string.
    pub expected: String,
    /// Observed actual value string.
    pub actual: String,
}

/// Full execution result for a single scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioOutcome {
    /// Stable scenario identifier (e.g., `"TS-01"`).
    pub id: String,
    /// Concise scenario title.
    pub name: String,
    /// Logical scenario category.
    pub category: ScenarioCategory,
    /// Comprehensive Rules references exercised.
    pub cr_refs: Vec<String>,
    /// `true` when zero assertions or conservation checks failed.
    pub passed: bool,
    /// Total number of assertions (including automatic conservation check) evaluated.
    pub assertions_checked: usize,
    /// Ordered list of failures, empty when `passed` is `true`.
    pub failures: Vec<ScenarioAssertionFailure>,
    /// Deterministic FNV-1a 64-bit digest of outcome and final state.
    pub digest: u64,
}

/// Fluent builder for constructing, serializing, and executing a [`ScenarioOutcome`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioBuilder {
    /// Scenario identifier.
    pub id: String,
    /// Scenario display name.
    pub name: String,
    /// Scenario category.
    pub category: ScenarioCategory,
    /// Cited Comprehensive Rules entries.
    pub cr_refs: Vec<String>,
    /// Game format rules.
    pub format: FormatRules,
    /// Seated players in turn order.
    pub players: Vec<PlayerId>,
    /// Ordered scenario script steps.
    pub steps: Vec<ScenarioStep>,
}

impl ScenarioBuilder {
    /// Creates a new scenario builder defaulting to 4-player Commander.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, category: ScenarioCategory) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            category,
            cr_refs: Vec::new(),
            format: FormatRules::Commander,
            players: vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
            steps: Vec::new(),
        }
    }

    /// Overrides the format rules.
    #[must_use]
    pub const fn with_format(mut self, format: FormatRules) -> Self {
        self.format = format;
        self
    }

    /// Overrides the seated players in turn order.
    #[must_use]
    pub fn with_players(mut self, players: Vec<PlayerId>) -> Self {
        self.players = players;
        self
    }

    /// Appends a Comprehensive Rules reference string.
    #[must_use]
    pub fn cr_ref(mut self, rule: impl Into<String>) -> Self {
        self.cr_refs.push(rule.into());
        self
    }

    /// Appends a raw [`ScenarioStep`].
    #[must_use]
    pub fn step(mut self, step: ScenarioStep) -> Self {
        self.steps.push(step);
        self
    }

    /// Sets a player's life total.
    #[must_use]
    pub fn set_life(self, player: PlayerId, life: i32) -> Self {
        self.step(ScenarioStep::SetLife { player, life })
    }

    /// Registers a card object in a zone.
    #[must_use]
    pub fn register_card(
        self,
        meta: ObjectMetadata,
        zone: ZoneKind,
        owner: Option<PlayerId>,
    ) -> Self {
        self.step(ScenarioStep::RegisterCard { meta, zone, owner })
    }

    /// Advances the turn step/phase `steps` times.
    #[must_use]
    pub fn advance_phase(self, steps: usize) -> Self {
        self.step(ScenarioStep::AdvancePhase { steps })
    }

    /// Applies a legal [`GameAction`] on behalf of `player`.
    #[must_use]
    pub fn apply_action(self, player: PlayerId, action: GameAction) -> Self {
        self.step(ScenarioStep::ApplyAction { player, action })
    }

    /// Passes priority across all remaining active players.
    #[must_use]
    pub fn pass_all_priority(self) -> Self {
        self.step(ScenarioStep::PassAllPriority)
    }

    /// Eliminates a player with full CR 800.4a cleanup.
    #[must_use]
    pub fn eliminate_player(self, player: PlayerId) -> Self {
        self.step(ScenarioStep::EliminatePlayer { player })
    }

    /// Injects a state fingerprint into the loop detector.
    #[must_use]
    pub fn inject_loop_step(
        self,
        fingerprint: LoopStateFingerprint,
        is_mandatory: bool,
        active_player: PlayerId,
    ) -> Self {
        self.step(ScenarioStep::InjectLoopStep {
            fingerprint,
            is_mandatory,
            active_player,
        })
    }

    /// Asserts a player's exact life total.
    #[must_use]
    pub fn assert_life(self, player: PlayerId, expected: i32) -> Self {
        self.step(ScenarioStep::AssertLife { player, expected })
    }

    /// Asserts that `object_id` resides in the specified zone.
    #[must_use]
    pub fn assert_zone(
        self,
        object_id: ObjectId,
        expected_zone: ZoneKind,
        expected_owner: Option<PlayerId>,
    ) -> Self {
        self.step(ScenarioStep::AssertZone {
            object_id,
            expected_zone,
            expected_owner,
        })
    }

    /// Asserts that `object_id` is alive on the battlefield.
    #[must_use]
    pub fn assert_permanent_alive(self, object_id: ObjectId) -> Self {
        self.step(ScenarioStep::AssertPermanentAlive { object_id })
    }

    /// Asserts that `object_id` is no longer on the battlefield.
    #[must_use]
    pub fn assert_permanent_dead(self, object_id: ObjectId) -> Self {
        self.step(ScenarioStep::AssertPermanentDead { object_id })
    }

    /// Asserts cumulative commander combat damage.
    #[must_use]
    pub fn assert_commander_damage(
        self,
        player: PlayerId,
        commander: ObjectId,
        expected: u32,
    ) -> Self {
        self.step(ScenarioStep::AssertCommanderDamage {
            player,
            commander,
            expected,
        })
    }

    /// Asserts the expected match winner (`None` when ongoing or drawn).
    #[must_use]
    pub fn assert_winner(self, expected: Option<PlayerId>) -> Self {
        self.step(ScenarioStep::AssertWinner { expected })
    }

    /// Asserts that a CR 104.4b mandatory loop draw was detected.
    #[must_use]
    pub fn assert_loop_draw(self, expected_cycle_len: Option<usize>) -> Self {
        self.step(ScenarioStep::AssertLoopDraw { expected_cycle_len })
    }

    /// Executes the scenario against a fresh [`GameEngine`] and [`LoopDetector`].
    pub fn execute(&self) -> Result<ScenarioOutcome, ScenarioDslError> {
        let mut engine = GameEngine::new(self.format, self.players.clone())?;
        let mut detector = LoopDetector::default();
        self.execute_with_engine(&mut engine, &mut detector)
    }

    /// Executes this scenario against a caller-supplied [`GameEngine`] and [`LoopDetector`].
    pub fn execute_with_engine(
        &self,
        engine: &mut GameEngine,
        detector: &mut LoopDetector,
    ) -> Result<ScenarioOutcome, ScenarioDslError> {
        let mut failures = Vec::new();
        let mut assertions_checked = 0usize;
        let mut last_loop_outcome = LoopDetectionOutcome::NoLoop;

        let max_steps = crate::scenario_step_and_assertion_bounds::MAX_SCENARIO_STEPS as usize;
        for (step_index, step) in self.steps.iter().enumerate() {
            if step_index >= max_steps {
                assertions_checked = assertions_checked.saturating_add(1);
                failures.push(ScenarioAssertionFailure {
                    step_index,
                    description: "scenario step cap".to_owned(),
                    expected: format!("<= {max_steps} steps"),
                    actual: format!("{} steps", self.steps.len()),
                });
                break;
            }
            match step {
                ScenarioStep::SetLife { player, life } => {
                    if let Some(pstate) = engine.state.game.players.get_mut(player) {
                        pstate.life = *life;
                    }
                }
                ScenarioStep::RegisterCard { meta, zone, owner } => {
                    engine.register_card_in_zone(meta.clone(), *zone, *owner);
                }
                ScenarioStep::AdvancePhase { steps } => {
                    if *steps > max_steps {
                        assertions_checked = assertions_checked.saturating_add(1);
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: "advance phase step cap".to_owned(),
                            expected: format!("<= {max_steps} phase transitions"),
                            actual: format!("{steps} phase transitions"),
                        });
                    } else {
                        for _ in 0..*steps {
                            let _ = engine.advance_phase();
                        }
                    }
                }
                ScenarioStep::ApplyAction { player, action } => {
                    if let ActionLegality::Illegal(reason) =
                        engine.explain_action_legality(*player, action)
                    {
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: format!("action legal for {player}"),
                            expected: "Legal".to_owned(),
                            actual: format!("Illegal({reason:?})"),
                        });
                        assertions_checked = assertions_checked.saturating_add(1);
                        continue;
                    }
                    let _ = engine
                        .apply_action(*player, action.clone())
                        .map_err(|reason| ScenarioDslError::ActionIllegal {
                            player: *player,
                            reason,
                        })?;
                }
                ScenarioStep::PassAllPriority => {
                    let active_count = engine.state.game.turn_order.apnap_order().len();
                    for _ in 0..active_count {
                        let Some(holder) = engine.state.game.priority.holder() else {
                            break;
                        };
                        if engine.winner().is_some() {
                            break;
                        }
                        let _ = engine
                            .apply_action(holder, GameAction::PassPriority)
                            .map_err(|reason| ScenarioDslError::ActionIllegal {
                                player: holder,
                                reason,
                            })?;
                    }
                }
                ScenarioStep::EliminatePlayer { player } => {
                    eliminate_player_cr_800_4a(engine, *player);
                }
                ScenarioStep::InjectLoopStep {
                    fingerprint,
                    is_mandatory,
                    active_player,
                } => {
                    last_loop_outcome =
                        detector.observe(fingerprint.clone(), *is_mandatory, *active_player);
                }
                ScenarioStep::AssertLife { player, expected } => {
                    assertions_checked = assertions_checked.saturating_add(1);
                    let actual = engine.state.game.players.get(player).map(|p| p.life);
                    if actual != Some(*expected) {
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: format!("life total for {player}"),
                            expected: expected.to_string(),
                            actual: format!("{actual:?}"),
                        });
                    }
                }
                ScenarioStep::AssertZone {
                    object_id,
                    expected_zone,
                    expected_owner,
                } => {
                    assertions_checked = assertions_checked.saturating_add(1);
                    let actual = find_object_zone(engine, *object_id);
                    if actual != Some((*expected_zone, *expected_owner)) {
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: format!("zone of {object_id}"),
                            expected: format!("{expected_zone:?} (owner {expected_owner:?})"),
                            actual: format!("{actual:?}"),
                        });
                    }
                }
                ScenarioStep::AssertPermanentAlive { object_id } => {
                    assertions_checked = assertions_checked.saturating_add(1);
                    let on_board = engine.state.game.permanents.contains_key(object_id);
                    if !on_board {
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: format!("permanent {object_id} alive"),
                            expected: "present on battlefield".to_owned(),
                            actual: "absent from battlefield".to_owned(),
                        });
                    }
                }
                ScenarioStep::AssertPermanentDead { object_id } => {
                    assertions_checked = assertions_checked.saturating_add(1);
                    let on_board = engine.state.game.permanents.contains_key(object_id);
                    if on_board {
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: format!("permanent {object_id} dead"),
                            expected: "absent from battlefield".to_owned(),
                            actual: "still on battlefield".to_owned(),
                        });
                    }
                }
                ScenarioStep::AssertCommanderDamage {
                    player,
                    commander,
                    expected,
                } => {
                    assertions_checked = assertions_checked.saturating_add(1);
                    let actual = engine
                        .state
                        .game
                        .commander_tracker
                        .combat_damage_dealt(*player, *commander);
                    if actual != *expected {
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: format!("commander damage {commander} -> {player}"),
                            expected: expected.to_string(),
                            actual: actual.to_string(),
                        });
                    }
                }
                ScenarioStep::AssertWinner { expected } => {
                    assertions_checked = assertions_checked.saturating_add(1);
                    let actual = engine.winner();
                    if actual != *expected {
                        failures.push(ScenarioAssertionFailure {
                            step_index,
                            description: "match winner".to_owned(),
                            expected: format!("{expected:?}"),
                            actual: format!("{actual:?}"),
                        });
                    }
                }
                ScenarioStep::AssertLoopDraw { expected_cycle_len } => {
                    assertions_checked = assertions_checked.saturating_add(1);
                    match (last_loop_outcome, *expected_cycle_len) {
                        (
                            LoopDetectionOutcome::MandatoryInfiniteDraw {
                                cycle_len,
                                rule_ref: "CR 104.4b",
                            },
                            Some(exp),
                        ) if cycle_len == exp => {}
                        (
                            LoopDetectionOutcome::MandatoryInfiniteDraw {
                                rule_ref: "CR 104.4b",
                                ..
                            },
                            None,
                        ) => {}
                        (other, exp) => {
                            failures.push(ScenarioAssertionFailure {
                                step_index,
                                description: "mandatory loop draw detection".to_owned(),
                                expected: format!(
                                    "MandatoryInfiniteDraw {{ cycle_len: {exp:?}, rule_ref: \"CR 104.4b\" }}"
                                ),
                                actual: format!("{other:?}"),
                            });
                        }
                    }
                }
            }
        }

        // Enforce single-zone ObjectId conservation at the end of every scenario.
        assertions_checked = assertions_checked.saturating_add(1);
        let conservation_violations = verify_zone_conservation(engine);
        if !conservation_violations.is_empty() {
            failures.push(ScenarioAssertionFailure {
                step_index: self.steps.len(),
                description: "ObjectId single-zone conservation".to_owned(),
                expected: "zero duplicate ObjectIds across zones".to_owned(),
                actual: conservation_violations.join("; "),
            });
        }

        let passed = failures.is_empty();
        let digest = compute_outcome_digest(
            &self.id,
            &self.name,
            self.category,
            &self.cr_refs,
            passed,
            assertions_checked,
            &failures,
            engine,
        );

        Ok(ScenarioOutcome {
            id: self.id.clone(),
            name: self.name.clone(),
            category: self.category,
            cr_refs: self.cr_refs.clone(),
            passed,
            assertions_checked,
            failures,
            digest,
        })
    }
}

/// Applies CR 800.4a cleanup when a player leaves a multiplayer game:
/// marks the player eliminated, removes permanents they own/control from the
/// battlefield and zones, and removes spells/abilities they control from the stack.
pub fn eliminate_player_cr_800_4a(engine: &mut GameEngine, player: PlayerId) {
    if let Some(pstate) = engine.state.game.players.get_mut(&player) {
        pstate.status = PlayerStatus::Lost(LossReason::Conceded);
    }
    engine.state.game.turn_order.mark_eliminated(player);

    // Collect permanents owned or controlled by the departing player (CR 800.4a).
    let leaving_permanents: Vec<ObjectId> = engine
        .state
        .game
        .permanents
        .iter()
        .filter(|(_, perm)| perm.owner == player || perm.controller == player)
        .map(|(&id, _)| id)
        .collect();

    for obj_id in leaving_permanents {
        let _ = engine.state.game.permanents.remove(&obj_id);
        for zone in engine.state.game.zones.values_mut() {
            let _ = zone.remove(obj_id);
        }
    }

    // Remove stack items controlled by or sourced from spells owned by the departing player.
    let mut kept_items = Vec::new();
    let mut removed_stack_ids = Vec::new();
    let mut removed_spell_sources = Vec::new();
    while let Some((item, meta)) = engine.state.game.stack.pop_with_metadata() {
        let owned_by_leaver = engine
            .state
            .stack_payloads
            .get(&item.id)
            .is_some_and(|p| p.controller == player || p.owner == player);
        if item.controller() == player || owned_by_leaver {
            removed_stack_ids.push(item.id);
            if let Some(payload) = engine.state.stack_payloads.remove(&item.id) {
                removed_spell_sources.push(payload.source);
            }
        } else {
            kept_items.push((item, meta));
        }
    }
    for (item, meta) in kept_items.into_iter().rev() {
        if let Some(m) = meta {
            engine.state.game.stack.push_with_metadata(item, m);
        } else {
            engine.state.game.stack.push(item);
        }
    }
    for src_id in removed_spell_sources {
        for zone in engine.state.game.zones.values_mut() {
            if zone.kind() == ZoneKind::Stack {
                let _ = zone.remove(src_id);
            }
        }
    }
    let _ = removed_stack_ids;

    // Remove remaining continuous effects or replacements sourced from departing permanents?
    // Keep priority valid if the eliminated player was holding priority.
    if engine.state.game.priority.holder() == Some(player) {
        let apnap = engine.state.game.turn_order.apnap_order();
        if let Some(&next) = apnap.first() {
            engine.state.game.priority.grant_to_active(next);
        } else {
            let _ = engine.state.game.priority.pass_priority(&[]);
        }
    }
}

/// Finds the zone containing `object_id`, returning `(ZoneKind, owner)` if present.
#[must_use]
pub fn find_object_zone(
    engine: &GameEngine,
    object_id: ObjectId,
) -> Option<(ZoneKind, Option<PlayerId>)> {
    engine
        .state
        .game
        .zones
        .values()
        .find(|z| z.contains(object_id))
        .map(|z| (z.kind(), z.owner()))
}

/// Canonical 64-bit FNV-1a byte-stream updater re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64_update as fnv1a_update;

/// Canonical FNV-1a 64-bit offset basis.
pub const FNV1A_OFFSET_BASIS: u64 = ef_core::digest::FNV1A_OFFSET_BASIS_64;

/// Merges additional domain assertions (from subgames, layers, replacement DAG, or politics)
/// into a [`ScenarioOutcome`] and recomputes its `passed` flag and `digest`.
#[must_use]
pub fn merge_extra_assertions(
    mut outcome: ScenarioOutcome,
    extra_assertions: usize,
    mut extra_failures: Vec<ScenarioAssertionFailure>,
) -> ScenarioOutcome {
    outcome.assertions_checked = outcome.assertions_checked.saturating_add(extra_assertions);
    outcome.failures.append(&mut extra_failures);
    outcome.passed = outcome.failures.is_empty();
    let mut h = FNV1A_OFFSET_BASIS;
    h = fnv1a_update(h, &outcome.digest.to_le_bytes());
    h = fnv1a_update(h, &outcome.assertions_checked.to_le_bytes());
    h = fnv1a_update(h, &[u8::from(outcome.passed)]);
    for fail in &outcome.failures {
        h = fnv1a_update(h, &fail.step_index.to_le_bytes());
        h = write_len_prefixed_field(h, &fail.description);
        h = write_len_prefixed_field(h, &fail.expected);
        h = write_len_prefixed_field(h, &fail.actual);
    }
    outcome.digest = h;
    outcome
}

fn write_len_prefixed_field(h: u64, s: &str) -> u64 {
    let h = fnv1a_update(h, &(s.len() as u64).to_le_bytes());
    fnv1a_update(h, s.as_bytes())
}

#[allow(clippy::too_many_arguments)]
fn compute_outcome_digest(
    id: &str,
    name: &str,
    category: ScenarioCategory,
    cr_refs: &[String],
    passed: bool,
    assertions_checked: usize,
    failures: &[ScenarioAssertionFailure],
    engine: &GameEngine,
) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    h = write_len_prefixed_field(h, id);
    h = write_len_prefixed_field(h, name);
    h = write_len_prefixed_field(h, category.as_str());
    h = fnv1a_update(h, &(cr_refs.len() as u64).to_le_bytes());
    for cr in cr_refs {
        h = write_len_prefixed_field(h, cr);
    }
    h = fnv1a_update(h, &[u8::from(passed)]);
    h = fnv1a_update(h, &assertions_checked.to_le_bytes());
    h = fnv1a_update(h, &(failures.len() as u64).to_le_bytes());
    for fail in failures {
        h = fnv1a_update(h, &fail.step_index.to_le_bytes());
        h = write_len_prefixed_field(h, &fail.description);
        h = write_len_prefixed_field(h, &fail.expected);
        h = write_len_prefixed_field(h, &fail.actual);
    }
    for (&pid, pstate) in &engine.state.game.players {
        h = fnv1a_update(h, &pid.0.to_le_bytes());
        h = fnv1a_update(h, &pstate.life.to_le_bytes());
    }
    h = fnv1a_update(h, &engine.state.game.stack.len().to_le_bytes());
    h = fnv1a_update(h, &engine.state.game.permanents.len().to_le_bytes());
    if let Some(winner) = engine.winner() {
        h = fnv1a_update(h, b"W");
        h = fnv1a_update(h, &winner.0.to_le_bytes());
    } else {
        h = fnv1a_update(h, b"N");
    }
    for (&zid, zone) in &engine.state.game.zones {
        h = fnv1a_update(h, &zid.0.to_le_bytes());
        h = fnv1a_update(h, &zone.len().to_le_bytes());
    }
    h
}
