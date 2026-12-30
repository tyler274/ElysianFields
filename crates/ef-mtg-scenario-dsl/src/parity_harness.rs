//! Clean-room rules-engine parity execution harness bridging `ef-mtg-rules`
//! subsystems (LKI, SBA, Legend Rule, multi-blocker combat keywords, Commander tax
//! and replacement, turn modification, London/multiplayer mulligan, and CR 728
//! rollback/illegal-cast rewind) into deterministic executable conformance scenarios.
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, pure ASCII, zero external
//! filesystem or network dependencies.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64;
use ef_mtg_rules::combat::{
    CombatDefenderTarget, CommanderStatus, ExtendedCombatKeywords, ExtendedCombatOutcome,
    ExtendedCombatProfile, OrderedMultiBlockAssignment, SummoningSickness,
    resolve_multi_blocker_combat_cr509_510,
};
use ef_mtg_rules::state::{LkiRegistry, RollbackJournal};
use ef_mtg_rules::triggers::apply_commander_hand_or_library_replacement;
use ef_mtg_rules::turn::{ExtraTurnQueue, TurnControlStack};
use ef_mtg_rules::zones::{apply_counter_annihilation, select_legend_rule_survivor};
use ef_mtg_rules::{
    CardDefId, CombatCreature, CounterKind, FormatRules, GameState, KeywordAbility, LossReason,
    ObjectId, PermanentState, PlayerId, PlayerStatus, ReplacementEvent, ReplacementOutcome,
    SbaAction, TapState, ZoneContents, ZoneId, ZoneKind,
};
use serde::{Deserialize, Serialize};

/// Hard bound on simultaneously queued CR 614.10a skipped-step rules.
pub const MAX_SKIPPED_STEPS: usize = 64;

/// Single CR 614.10a skipped-step or skipped-phase replacement entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkipStepRule {
    /// Player whose step or phase is skipped.
    pub player: PlayerId,
    /// Specific phase or step to skip.
    pub phase: ef_mtg_rules::Phase,
    /// `Some(n)` for finite skips (e.g., `Some(1)` for "skip your next draw step"),
    /// or `None` for continuous skips ("skip your combat phase").
    pub remaining_uses: Option<u8>,
}

/// Deterministic CR 614.10a skipped-step and skipped-phase scheduler.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedStepQueue {
    rules: Vec<SkipStepRule>,
}

impl SkippedStepQueue {
    /// Creates an empty skipped-step queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of active skip entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Returns `true` when no skip rules are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Schedules a CR 614.10a skip rule. Returns `false` if at [`MAX_SKIPPED_STEPS`].
    pub fn schedule_skip(
        &mut self,
        player: PlayerId,
        phase: ef_mtg_rules::Phase,
        remaining_uses: Option<u8>,
    ) -> bool {
        if self.rules.len() >= MAX_SKIPPED_STEPS {
            return false;
        }
        if matches!(remaining_uses, Some(0)) {
            return false;
        }
        self.rules.push(SkipStepRule {
            player,
            phase,
            remaining_uses,
        });
        true
    }

    /// Checks whether `(player, phase)` should be skipped, consuming one use on finite rules.
    pub fn should_skip_step(&mut self, player: PlayerId, phase: ef_mtg_rules::Phase) -> bool {
        if let Some(idx) = self
            .rules
            .iter()
            .position(|r| r.player == player && r.phase == phase)
        {
            match self.rules[idx].remaining_uses {
                Some(1) => {
                    let _ = self.rules.remove(idx);
                }
                Some(n) => {
                    self.rules[idx].remaining_uses = Some(n.saturating_sub(1));
                }
                None => {}
            }
            true
        } else {
            false
        }
    }

    /// Advances from `current` to the next unskipped phase/step for `player`.
    /// Bounded strictly to 12 phase steps to guarantee termination.
    pub fn advance_to_next_unskipped(
        &mut self,
        current: ef_mtg_rules::Phase,
        player: PlayerId,
    ) -> (ef_mtg_rules::Phase, bool, Vec<ef_mtg_rules::Phase>) {
        let mut cursor = current;
        let mut wrapped_turn = false;
        let mut skipped = Vec::new();
        for _ in 0..12 {
            let (next, rolled) = cursor.next_step();
            if rolled {
                wrapped_turn = true;
            }
            if self.should_skip_step(player, next) {
                skipped.push(next);
                cursor = next;
                continue;
            }
            return (next, wrapped_turn, skipped);
        }
        (cursor, wrapped_turn, skipped)
    }
}

/// Pure deterministic CR 103.5 / CR 103.5c London and multiplayer free mulligan harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LondonMulliganHarness {
    library: Vec<String>,
    hand: Vec<String>,
    rng_state: u64,
    free_first_mulligan: bool,
    mulligans_taken: u32,
    bottom_required: usize,
    kept: bool,
}

impl LondonMulliganHarness {
    /// Creates a new mulligan session, shuffles deterministically, and draws up to 7 cards.
    #[must_use]
    pub fn new(deck: Vec<String>, seed: u64, free_first_mulligan: bool) -> Self {
        let mut harness = Self {
            library: deck,
            hand: Vec::new(),
            rng_state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
            free_first_mulligan,
            mulligans_taken: 0,
            bottom_required: 0,
            kept: false,
        };
        harness.shuffle_library();
        harness.draw_up_to(7);
        harness
    }

    fn next_u64(&mut self) -> u64 {
        self.rng_state = self.rng_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn shuffle_library(&mut self) {
        let len = self.library.len();
        if len < 2 {
            return;
        }
        for i in (1..len).rev() {
            let j = usize::try_from(self.next_u64() % (i as u64 + 1)).unwrap_or(0);
            self.library.swap(i, j);
        }
    }

    fn draw_up_to(&mut self, count: usize) {
        for _ in 0..count {
            if let Some(card) = self.library.pop() {
                self.hand.push(card);
            } else {
                break;
            }
        }
    }

    /// Takes a London mulligan, returning `Err` if already kept or beyond zero cards.
    pub fn take_mulligan(&mut self) -> Result<(), String> {
        if self.kept {
            return Err("cannot mulligan after keeping".to_owned());
        }
        let next_mulls = self.mulligans_taken.saturating_add(1);
        let next_bottom = if self.free_first_mulligan {
            usize::try_from(next_mulls.saturating_sub(1)).unwrap_or(usize::MAX)
        } else {
            usize::try_from(next_mulls).unwrap_or(usize::MAX)
        };
        let total_cards = self.hand.len().saturating_add(self.library.len());
        if next_bottom > total_cards.min(7) {
            return Err("cannot mulligan past zero cards".to_owned());
        }
        self.library.append(&mut self.hand);
        self.shuffle_library();
        self.draw_up_to(7);
        self.mulligans_taken = next_mulls;
        self.bottom_required = next_bottom;
        Ok(())
    }

    /// Keeps the current hand and places `bottom_count` cards onto the bottom of the library.
    pub fn keep_and_bottom(&mut self, bottom_count: usize) -> Result<(), String> {
        if self.kept {
            return Err("hand already kept".to_owned());
        }
        if bottom_count != self.bottom_required {
            return Err(format!(
                "expected to bottom {} cards, got {bottom_count}",
                self.bottom_required
            ));
        }
        if bottom_count > self.hand.len() {
            return Err("cannot bottom more cards than in hand".to_owned());
        }
        for _ in 0..bottom_count {
            if let Some(card) = self.hand.pop() {
                self.library.insert(0, card);
            }
        }
        self.bottom_required = 0;
        self.kept = true;
        Ok(())
    }

    /// Current hand cards.
    #[must_use]
    pub fn hand(&self) -> &[String] {
        &self.hand
    }

    /// Current library cards.
    #[must_use]
    pub fn library(&self) -> &[String] {
        &self.library
    }

    /// Total mulligans taken so far.
    #[must_use]
    pub const fn mulligans_taken(&self) -> u32 {
        self.mulligans_taken
    }

    /// Cards that must be placed on the bottom when keeping.
    #[must_use]
    pub const fn bottom_required(&self) -> usize {
        self.bottom_required
    }
}

/// Combat assignment entry referencing permanents by player and card name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParityCombatAssignment {
    /// Controller of the attacking creature.
    pub attacker_controller: PlayerId,
    /// Card name of the attacking creature.
    pub attacker_name: String,
    /// Defending player.
    pub defender: PlayerId,
    /// Ordered blockers controlled by `defender` (by card name).
    pub ordered_blocker_names: Vec<String>,
}

/// Extended creature metadata tracked by the parity harness.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ParityCreatureMeta {
    keywords: BTreeSet<KeywordAbility>,
    extra: ExtendedCombatKeywords,
    is_commander: bool,
    is_legendary: bool,
}

/// Single executable operation or assertion inside a [`ParityScenario`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParityStep {
    /// Places a card into `zone` for `player`.
    AddCard {
        player: PlayerId,
        zone: ZoneKind,
        name: String,
        is_creature: bool,
        power_toughness: Option<(i32, i32)>,
        tapped: bool,
        is_legendary: bool,
    },
    /// Places a creature onto `player`'s battlefield with explicit keywords and flags.
    AddCreatureWithKeywords {
        player: PlayerId,
        name: String,
        power: i32,
        toughness: i32,
        keywords: Vec<KeywordAbility>,
        double_strike: bool,
        indestructible: bool,
        protection_from_attacker: bool,
        is_commander: bool,
        is_legendary: bool,
        tapped: bool,
    },
    /// Moves a named battlefield permanent to `destination`, capturing CR 608.2h LKI first.
    MovePermanentWithLki {
        player: PlayerId,
        name: String,
        destination: ZoneKind,
    },
    /// Marks damage on a named permanent controlled by `player`.
    MarkDamage {
        player: PlayerId,
        name: String,
        damage: u32,
    },
    /// Adds `count` counters of `kind` to a named permanent controlled by `player`.
    AddCounters {
        player: PlayerId,
        name: String,
        kind: CounterKind,
        count: u32,
    },
    /// Applies CR 704.5q `+1/+1` and `-1/-1` counter annihilation on a named permanent.
    ApplyCounterAnnihilation { player: PlayerId, name: String },
    /// Sets `player`'s life total directly (e.g., to test CR 704.5a SBAs).
    SetLife { player: PlayerId, life: i32 },
    /// Sets `player`'s poison counter count directly (e.g., to test CR 704.5c SBAs).
    SetPoison { player: PlayerId, counters: u32 },
    /// Runs `GameState::check_state_based_actions`, captures LKI for destroyed creatures,
    /// and applies SBAs via `GameState::apply_sba`.
    RunSbas,
    /// Resolves CR 704.5j legend rule on all battlefield duplicates named `name` for `player`.
    RunLegendRule {
        player: PlayerId,
        name: String,
        keep_last: bool,
    },
    /// Resolves CR 509-510 multi-blocker combat using `ef_mtg_rules::combat`.
    ResolveCombat {
        assignments: Vec<ParityCombatAssignment>,
    },
    /// Asserts that an illegal combat blocking assignment returns the expected error substring.
    AssertCombatRejected {
        assignment: ParityCombatAssignment,
        expected_error_contains: String,
    },
    /// Registers a commander in `zone` (Battlefield or Command) for `player`.
    RegisterCommander {
        player: PlayerId,
        name: String,
        power: i32,
        toughness: i32,
        on_battlefield: bool,
    },
    /// Casts a commander from the command zone, paying `base_mana_cost + commander_tax`.
    CastCommanderFromCommandZone {
        player: PlayerId,
        name: String,
        base_mana_cost: u32,
    },
    /// Moves a commander attempting to go to `attempted_dest`, optionally replacing with
    /// the command zone (CR 903.9a / CR 903.9b).
    MoveCommanderWithReplacement {
        player: PlayerId,
        name: String,
        attempted_dest: ZoneKind,
        choose_command_zone: bool,
    },
    /// Schedules a LIFO extra turn for `player` (CR 500.7).
    ScheduleExtraTurn { player: PlayerId },
    /// Advances to the next turn, honoring `ExtraTurnQueue` before normal seat order.
    AdvanceTurn,
    /// Schedules a CR 614.10a skipped step/phase for `player`.
    ScheduleSkipStep {
        player: PlayerId,
        phase: ef_mtg_rules::Phase,
        single_use: bool,
    },
    /// Advances one unskipped step/phase from `start_phase` for `player`.
    AdvancePhaseFrom {
        player: PlayerId,
        start_phase: ef_mtg_rules::Phase,
    },
    /// Pushes a CR 718 turn-control override onto `TurnControlStack`.
    PushTurnController {
        target: PlayerId,
        controller: PlayerId,
    },
    /// Runs EOT cleanup for CR 718 turn-control overrides targeting `target`.
    EndTurnControlCleanup { target: PlayerId },
    /// Starts a London mulligan session for `player`.
    StartMulligan {
        player: PlayerId,
        deck_size: usize,
        seed: u64,
        free_first: bool,
    },
    /// Takes a mulligan for `player`.
    TakeMulligan { player: PlayerId },
    /// Keeps the current hand and bottoms `bottom_count` cards.
    KeepMulligan {
        player: PlayerId,
        bottom_count: usize,
    },
    /// Opens a CR 728 rollback checkpoint in `RollbackJournal`.
    BeginRollbackCheckpoint,
    /// Commits the newest CR 728 rollback checkpoint.
    CommitRollbackCheckpoint,
    /// Rolls back `GameState` to the newest CR 728 rollback checkpoint.
    RollbackLastCheckpoint,
    /// Tentatively casts a card from hand, deducts mana, hits illegality if `available_mana < required_mana`,
    /// and rewinds cleanly via `RollbackJournal::rollback_last`.
    AttemptIllegalCastAndRewind {
        controller: PlayerId,
        name: String,
        available_mana: u32,
        required_mana: u32,
    },
    /// Asserts LKI record for `name` captured on zone exit.
    AssertLkiCaptured {
        name: String,
        expected_power: i32,
        expected_toughness: i32,
        expected_plus_one_counters: u32,
        expected_destination: ZoneKind,
    },
    /// Asserts exact life total for `player`.
    AssertLife { player: PlayerId, expected: i32 },
    /// Asserts exact card count in `zone` owned by `player`.
    AssertZoneCount {
        player: PlayerId,
        zone: ZoneKind,
        expected: usize,
    },
    /// Asserts whether a named permanent is currently on `player`'s battlefield.
    AssertPermanentPresent {
        player: PlayerId,
        name: String,
        expected_present: bool,
    },
    /// Asserts effective P/T on a named permanent controlled by `player`.
    AssertPowerToughness {
        player: PlayerId,
        name: String,
        expected_power: i32,
        expected_toughness: i32,
    },
    /// Asserts whether a named permanent is tapped.
    AssertPermanentTapped {
        player: PlayerId,
        name: String,
        expected_tapped: bool,
    },
    /// Asserts `player`'s active/lost status.
    AssertPlayerLost {
        player: PlayerId,
        expected_lost: bool,
    },
    /// Asserts exact counts from the most recent `RunSbas` step.
    AssertLastSbaCounts {
        expected_destroyed: usize,
        expected_losses: usize,
    },
    /// Asserts key outcomes from the most recent `ResolveCombat` step.
    AssertLastCombat {
        expected_first_strike_ran: bool,
        expected_regular_ran: bool,
        expected_trample_excess: u32,
        expected_dead_names: Vec<String>,
        expected_indestructible_survivors: Vec<String>,
    },
    /// Asserts commander tax and cast count for `player`'s named commander.
    AssertCommanderTax {
        player: PlayerId,
        name: String,
        expected_tax: u32,
        expected_casts: u32,
    },
    /// Asserts cumulative commander combat damage dealt to `defender`.
    AssertCommanderDamage {
        defender: PlayerId,
        attacker_owner: PlayerId,
        commander_name: String,
        expected_damage: u32,
    },
    /// Asserts current active player.
    AssertActivePlayer { expected: PlayerId },
    /// Asserts current 1-based turn number.
    AssertTurnNumber { expected: u32 },
    /// Asserts phase and skipped count from the last `AdvancePhaseFrom` step.
    AssertLastPhaseAdvance {
        expected_phase: ef_mtg_rules::Phase,
        expected_skipped_count: usize,
    },
    /// Asserts effective CR 718 turn controller for `target`.
    AssertTurnController {
        target: PlayerId,
        expected: PlayerId,
    },
    /// Asserts mulligan hand, library, count, and pending bottom requirement.
    AssertMulliganState {
        player: PlayerId,
        expected_hand: usize,
        expected_library: usize,
        expected_mulligans: u32,
        expected_bottom_required: usize,
    },
    /// Asserts last cast mana paid for `player`.
    AssertLastManaPaid { player: PlayerId, expected: u32 },
    /// Asserts rollback journal depth.
    AssertRollbackDepth { expected: usize },
}

/// Complete executable parity scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParityScenario {
    pub id: String,
    pub category: String,
    pub name: String,
    pub format: FormatRules,
    pub players: Vec<PlayerId>,
    pub steps: Vec<ParityStep>,
}

/// Structured failure captured during a [`ParityScenario`] run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParityAssertionFailure {
    pub scenario_id: String,
    pub step_index: usize,
    pub kind: String,
    pub expected: String,
    pub actual: String,
}

/// Execution result for a single [`ParityScenario`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParityScenarioResult {
    pub scenario_id: String,
    pub category: String,
    pub name: String,
    pub passed: bool,
    pub steps_executed: usize,
    pub assertions_checked: usize,
    pub failures: Vec<ParityAssertionFailure>,
    pub receipt_digest: u64,
}

/// Aggregate execution summary across a suite of [`ParityScenario`] runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParitySuiteSummary {
    pub total_scenarios: usize,
    pub passed_scenarios: usize,
    pub failed_scenarios: usize,
    pub total_steps: usize,
    pub total_assertions: usize,
    pub counts_by_category: BTreeMap<String, usize>,
    pub suite_digest: u64,
    pub results: Vec<ParityScenarioResult>,
}

fn zone_key(kind: ZoneKind, owner: Option<PlayerId>) -> ZoneId {
    let kind_code = match kind {
        ZoneKind::Library => 1u64,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Exile => 5,
        ZoneKind::Command => 6,
        ZoneKind::Stack => 7,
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

fn find_perm_id(state: &GameState, player: PlayerId, name: &str) -> Option<ObjectId> {
    state
        .permanents
        .values()
        .find(|p| p.controller == player && p.card_def_id.as_str() == name)
        .map(|p| p.object_id)
}

fn find_all_perm_ids(state: &GameState, player: PlayerId, name: &str) -> Vec<ObjectId> {
    state
        .permanents
        .values()
        .filter(|p| p.controller == player && p.card_def_id.as_str() == name)
        .map(|p| p.object_id)
        .collect()
}

fn move_perm_with_lki(
    state: &mut GameState,
    lki: &mut LkiRegistry,
    obj_id: ObjectId,
    dest: ZoneKind,
    dest_owner: Option<PlayerId>,
) {
    if let Some(perm) = state.permanents.get(&obj_id) {
        let _ = lki.capture_departure(perm, dest, state.turn_order.turn_number());
    }
    if let Some(perm) = state.permanents.remove(&obj_id) {
        let bf_id = zone_key(ZoneKind::Battlefield, Some(perm.controller));
        if let Some(bf) = state.zones.get_mut(&bf_id) {
            let _ = bf.remove(obj_id);
        }
        let target_owner = if dest == ZoneKind::Exile {
            None
        } else {
            dest_owner.or(Some(perm.owner))
        };
        ensure_zone(state, dest, target_owner).push_top(obj_id);
    }
}

fn push_failure(
    failures: &mut Vec<ParityAssertionFailure>,
    scenario_id: &str,
    step_index: usize,
    kind: impl Into<String>,
    expected: impl Into<String>,
    actual: impl Into<String>,
) {
    failures.push(ParityAssertionFailure {
        scenario_id: scenario_id.to_owned(),
        step_index,
        kind: kind.into(),
        expected: expected.into(),
        actual: actual.into(),
    });
}

fn build_combat_profiles(
    state: &GameState,
    meta: &BTreeMap<ObjectId, ParityCreatureMeta>,
    assignments: &[ParityCombatAssignment],
) -> Result<
    (
        Vec<OrderedMultiBlockAssignment>,
        BTreeMap<ObjectId, ExtendedCombatProfile>,
    ),
    String,
> {
    let mut built = Vec::with_capacity(assignments.len());
    let mut profiles = BTreeMap::new();

    for a in assignments {
        let attacker_id = find_perm_id(state, a.attacker_controller, &a.attacker_name)
            .ok_or_else(|| format!("missing attacker {}", a.attacker_name))?;
        let mut blocker_ids = Vec::with_capacity(a.ordered_blocker_names.len());
        for bname in &a.ordered_blocker_names {
            let bid = find_perm_id(state, a.defender, bname)
                .ok_or_else(|| format!("missing blocker {bname}"))?;
            blocker_ids.push(bid);
        }
        let mut participant_ids = Vec::with_capacity(1 + blocker_ids.len());
        participant_ids.push(attacker_id);
        participant_ids.extend_from_slice(&blocker_ids);

        for pid in participant_ids {
            if let Some(perm) = state.permanents.get(&pid) {
                let m = meta.get(&pid).cloned().unwrap_or_default();
                let creature = CombatCreature {
                    object_id: pid,
                    controller: perm.controller,
                    power: perm.effective_power(),
                    toughness: perm.effective_toughness(),
                    marked_damage: perm.marked_damage,
                    tapped_state: perm.tapped_state,
                    summoning_sickness: SummoningSickness::Ready,
                    commander_status: if m.is_commander {
                        CommanderStatus::Commander
                    } else {
                        CommanderStatus::Standard
                    },
                    keywords: m.keywords,
                };
                let _ = profiles.insert(pid, ExtendedCombatProfile::new(creature, m.extra));
            }
        }

        built.push(OrderedMultiBlockAssignment {
            attacker: attacker_id,
            target: CombatDefenderTarget::Player(a.defender),
            ordered_blockers: blocker_ids,
        });
    }

    Ok((built, profiles))
}

/// Executes a single [`ParityScenario`] against real `ef-mtg-rules` subsystems.
#[must_use]
pub fn run_parity_scenario(scenario: &ParityScenario) -> ParityScenarioResult {
    let mut state = match GameState::new_game(scenario.format, scenario.players.clone()) {
        Ok(s) => s,
        Err(err) => {
            return ParityScenarioResult {
                scenario_id: scenario.id.clone(),
                category: scenario.category.clone(),
                name: scenario.name.clone(),
                passed: false,
                steps_executed: 0,
                assertions_checked: 0,
                failures: vec![ParityAssertionFailure {
                    scenario_id: scenario.id.clone(),
                    step_index: 0,
                    kind: "init".to_owned(),
                    expected: "valid GameState".to_owned(),
                    actual: err.to_string(),
                }],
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

    let mut next_obj_id = 1u64;
    let mut rng_state = 0x517c_c1b7_2722_0a95u64;
    let mut lki = LkiRegistry::new();
    let mut lki_by_name: BTreeMap<String, ObjectId> = BTreeMap::new();
    let mut creature_meta: BTreeMap<ObjectId, ParityCreatureMeta> = BTreeMap::new();
    let mut commanders: BTreeMap<(PlayerId, String), ObjectId> = BTreeMap::new();
    let mut extra_turns = ExtraTurnQueue::new();
    let mut active_player_override: Option<PlayerId> = None;
    let mut turn_counter: u32 = state.turn_order.turn_number();
    let mut skipped_steps = SkippedStepQueue::new();
    let mut turn_control = TurnControlStack::new();
    let mut mulligans: BTreeMap<PlayerId, LondonMulliganHarness> = BTreeMap::new();
    let mut rollback_journal = RollbackJournal::new();
    let mut last_sba_counts: (usize, usize) = (0, 0);
    let mut last_combat_outcome: Option<ExtendedCombatOutcome> = None;
    let mut last_phase_advance: Option<(ef_mtg_rules::Phase, usize)> = None;
    let mut last_mana_paid: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut steps_executed = 0usize;
    let mut assertions_checked = 0usize;
    let mut failures = Vec::new();

    for (step_idx, step) in scenario.steps.iter().enumerate() {
        steps_executed += 1;
        match step {
            ParityStep::AddCard {
                player,
                zone,
                name,
                is_creature,
                power_toughness,
                tapped,
                is_legendary,
            } => {
                let oid = ObjectId(next_obj_id);
                next_obj_id = next_obj_id.saturating_add(1);
                let owner_opt = if *zone == ZoneKind::Exile {
                    None
                } else {
                    Some(*player)
                };
                ensure_zone(&mut state, *zone, owner_opt).push_top(oid);
                if *zone == ZoneKind::Battlefield {
                    let (power, toughness) = power_toughness.unwrap_or((0, 0));
                    let _ = state.permanents.insert(
                        oid,
                        PermanentState {
                            object_id: oid,
                            card_def_id: CardDefId::new(name),
                            controller: *player,
                            owner: *player,
                            tapped_state: if *tapped {
                                TapState::Tapped
                            } else {
                                TapState::Untapped
                            },
                            counters: BTreeMap::new(),
                            power,
                            toughness,
                            marked_damage: 0,
                            is_creature: *is_creature,
                        },
                    );
                    let _ = creature_meta.insert(
                        oid,
                        ParityCreatureMeta {
                            is_legendary: *is_legendary,
                            ..ParityCreatureMeta::default()
                        },
                    );
                }
            }
            ParityStep::AddCreatureWithKeywords {
                player,
                name,
                power,
                toughness,
                keywords,
                double_strike,
                indestructible,
                protection_from_attacker,
                is_commander,
                is_legendary,
                tapped,
            } => {
                let oid = ObjectId(next_obj_id);
                next_obj_id = next_obj_id.saturating_add(1);
                ensure_zone(&mut state, ZoneKind::Battlefield, Some(*player)).push_top(oid);
                let _ = state.permanents.insert(
                    oid,
                    PermanentState {
                        object_id: oid,
                        card_def_id: CardDefId::new(name),
                        controller: *player,
                        owner: *player,
                        tapped_state: if *tapped {
                            TapState::Tapped
                        } else {
                            TapState::Untapped
                        },
                        counters: BTreeMap::new(),
                        power: *power,
                        toughness: *toughness,
                        marked_damage: 0,
                        is_creature: true,
                    },
                );
                let mut extra = ExtendedCombatKeywords::NONE;
                if *double_strike {
                    extra = extra.union(ExtendedCombatKeywords::DOUBLE_STRIKE);
                }
                if *indestructible {
                    extra = extra.union(ExtendedCombatKeywords::INDESTRUCTIBLE);
                }
                if *protection_from_attacker {
                    extra = extra.union(ExtendedCombatKeywords::PROTECTION_FROM_ATTACKER);
                }
                let _ = creature_meta.insert(
                    oid,
                    ParityCreatureMeta {
                        keywords: keywords.iter().copied().collect(),
                        extra,
                        is_commander: *is_commander,
                        is_legendary: *is_legendary,
                    },
                );
                if *is_commander {
                    let _ = commanders.insert((*player, name.clone()), oid);
                }
            }
            ParityStep::MovePermanentWithLki {
                player,
                name,
                destination,
            } => {
                if let Some(oid) = find_perm_id(&state, *player, name) {
                    move_perm_with_lki(&mut state, &mut lki, oid, *destination, None);
                    let _ = lki_by_name.insert(name.clone(), oid);
                } else {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("missing_permanent:{name}"),
                        "present on battlefield",
                        "absent",
                    );
                }
            }
            ParityStep::MarkDamage {
                player,
                name,
                damage,
            } => {
                if let Some(oid) = find_perm_id(&state, *player, name)
                    && let Some(perm) = state.permanents.get_mut(&oid)
                {
                    perm.marked_damage = perm.marked_damage.saturating_add(*damage);
                }
            }
            ParityStep::AddCounters {
                player,
                name,
                kind,
                count,
            } => {
                if let Some(oid) = find_perm_id(&state, *player, name)
                    && let Some(perm) = state.permanents.get_mut(&oid)
                {
                    let entry = perm.counters.entry(*kind).or_insert(0);
                    *entry = entry.saturating_add(*count);
                }
            }
            ParityStep::ApplyCounterAnnihilation { player, name } => {
                if let Some(oid) = find_perm_id(&state, *player, name)
                    && let Some(perm) = state.permanents.get_mut(&oid)
                {
                    let _ = apply_counter_annihilation(&mut perm.counters);
                }
            }
            ParityStep::SetLife { player, life } => {
                if let Some(ps) = state.players.get_mut(player) {
                    ps.life = *life;
                }
            }
            ParityStep::SetPoison { player, counters } => {
                if let Some(ps) = state.players.get_mut(player) {
                    ps.poison_counters = *counters;
                }
            }
            ParityStep::RunSbas => {
                let actions = state.check_state_based_actions();
                let mut destroyed = 0usize;
                let mut losses = 0usize;
                for act in &actions {
                    match act {
                        SbaAction::DestroyPermanent { object_id, .. } => {
                            destroyed += 1;
                            if let Some(perm) = state.permanents.get(object_id) {
                                let name = perm.card_def_id.as_str().to_owned();
                                let _ = lki.capture_departure(
                                    perm,
                                    ZoneKind::Graveyard,
                                    state.turn_order.turn_number(),
                                );
                                let _ = lki_by_name.insert(name, *object_id);
                            }
                        }
                        SbaAction::PlayerLoses { .. } => {
                            losses += 1;
                        }
                    }
                }
                state.apply_sba(&actions);
                last_sba_counts = (destroyed, losses);
            }
            ParityStep::RunLegendRule {
                player,
                name,
                keep_last,
            } => {
                let dups: Vec<ObjectId> = find_all_perm_ids(&state, *player, name)
                    .into_iter()
                    .filter(|oid| creature_meta.get(oid).is_some_and(|m| m.is_legendary))
                    .collect();
                if dups.len() > 1 {
                    let mut sorted = dups;
                    sorted.sort();
                    let chosen = if *keep_last {
                        sorted[sorted.len() - 1]
                    } else {
                        sorted[0]
                    };
                    if let Ok(outcome) =
                        select_legend_rule_survivor(*player, name.as_str(), &sorted, chosen)
                    {
                        for oid in outcome.sent_to_graveyard {
                            move_perm_with_lki(
                                &mut state,
                                &mut lki,
                                oid,
                                ZoneKind::Graveyard,
                                None,
                            );
                            let _ = lki_by_name.insert(name.clone(), oid);
                        }
                    }
                }
            }
            ParityStep::ResolveCombat { assignments } => {
                match build_combat_profiles(&state, &creature_meta, assignments) {
                    Ok((built, mut profiles)) => {
                        match resolve_multi_blocker_combat_cr509_510(
                            &built,
                            &mut profiles,
                            &mut state.players,
                            &mut state.commander_tracker,
                        ) {
                            Ok(outcome) => {
                                for &oid in &outcome.summary.attacker_tapped_ids {
                                    if let Some(perm) = state.permanents.get_mut(&oid) {
                                        perm.tapped_state = TapState::Tapped;
                                    }
                                }
                                for (&oid, prof) in &profiles {
                                    if let Some(perm) = state.permanents.get_mut(&oid) {
                                        perm.marked_damage = prof.creature.marked_damage;
                                    }
                                }
                                for &dead_id in &outcome.summary.creatures_to_destroy {
                                    if let Some(perm) = state.permanents.get(&dead_id) {
                                        let name = perm.card_def_id.as_str().to_owned();
                                        let _ = lki_by_name.insert(name, dead_id);
                                    }
                                    move_perm_with_lki(
                                        &mut state,
                                        &mut lki,
                                        dead_id,
                                        ZoneKind::Graveyard,
                                        None,
                                    );
                                }
                                last_combat_outcome = Some(outcome);
                            }
                            Err(err) => {
                                push_failure(
                                    &mut failures,
                                    &scenario.id,
                                    step_idx,
                                    "combat_error",
                                    "valid combat resolution",
                                    err.to_string(),
                                );
                            }
                        }
                    }
                    Err(err) => {
                        push_failure(
                            &mut failures,
                            &scenario.id,
                            step_idx,
                            "combat_setup",
                            "valid combat participants",
                            err,
                        );
                    }
                }
            }
            ParityStep::AssertCombatRejected {
                assignment,
                expected_error_contains,
            } => {
                assertions_checked += 1;
                match build_combat_profiles(
                    &state,
                    &creature_meta,
                    std::slice::from_ref(assignment),
                ) {
                    Ok((built, mut profiles)) => {
                        match resolve_multi_blocker_combat_cr509_510(
                            &built,
                            &mut profiles,
                            &mut state.players,
                            &mut state.commander_tracker,
                        ) {
                            Ok(_) => {
                                push_failure(
                                    &mut failures,
                                    &scenario.id,
                                    step_idx,
                                    "combat_rejected",
                                    expected_error_contains.clone(),
                                    "Ok(combat resolved)",
                                );
                            }
                            Err(err) => {
                                let msg = err.to_string();
                                if !msg
                                    .to_ascii_lowercase()
                                    .contains(&expected_error_contains.to_ascii_lowercase())
                                {
                                    push_failure(
                                        &mut failures,
                                        &scenario.id,
                                        step_idx,
                                        "combat_rejected",
                                        expected_error_contains.clone(),
                                        msg,
                                    );
                                }
                            }
                        }
                    }
                    Err(err) => {
                        push_failure(
                            &mut failures,
                            &scenario.id,
                            step_idx,
                            "combat_setup",
                            expected_error_contains.clone(),
                            err,
                        );
                    }
                }
            }
            ParityStep::RegisterCommander {
                player,
                name,
                power,
                toughness,
                on_battlefield,
            } => {
                let oid = ObjectId(next_obj_id);
                next_obj_id = next_obj_id.saturating_add(1);
                let zone = if *on_battlefield {
                    ZoneKind::Battlefield
                } else {
                    ZoneKind::Command
                };
                ensure_zone(&mut state, zone, Some(*player)).push_top(oid);
                if *on_battlefield {
                    let _ = state.permanents.insert(
                        oid,
                        PermanentState {
                            object_id: oid,
                            card_def_id: CardDefId::new(name),
                            controller: *player,
                            owner: *player,
                            tapped_state: TapState::Untapped,
                            counters: BTreeMap::new(),
                            power: *power,
                            toughness: *toughness,
                            marked_damage: 0,
                            is_creature: true,
                        },
                    );
                }
                let _ = creature_meta.insert(
                    oid,
                    ParityCreatureMeta {
                        is_commander: true,
                        is_legendary: true,
                        ..ParityCreatureMeta::default()
                    },
                );
                let _ = commanders.insert((*player, name.clone()), oid);
            }
            ParityStep::CastCommanderFromCommandZone {
                player,
                name,
                base_mana_cost,
            } => {
                if let Some(&oid) = commanders.get(&(*player, name.clone())) {
                    let cmd_id = zone_key(ZoneKind::Command, Some(*player));
                    let in_cmd = state
                        .zones
                        .get_mut(&cmd_id)
                        .and_then(|z| z.remove(oid))
                        .is_some();
                    if in_cmd {
                        let tax = state.commander_tracker.commander_tax(oid);
                        let paid = base_mana_cost.saturating_add(tax);
                        let _ = last_mana_paid.insert(*player, paid);
                        let _ = state.commander_tracker.record_cast_from_command_zone(oid);
                        ensure_zone(&mut state, ZoneKind::Battlefield, Some(*player)).push_top(oid);
                        let _ = state.permanents.insert(
                            oid,
                            PermanentState {
                                object_id: oid,
                                card_def_id: CardDefId::new(name),
                                controller: *player,
                                owner: *player,
                                tapped_state: TapState::Untapped,
                                counters: BTreeMap::new(),
                                power: 4,
                                toughness: 4,
                                marked_damage: 0,
                                is_creature: true,
                            },
                        );
                    } else {
                        push_failure(
                            &mut failures,
                            &scenario.id,
                            step_idx,
                            format!("commander_not_in_command_zone:{name}"),
                            "in Command zone",
                            "absent",
                        );
                    }
                }
            }
            ParityStep::MoveCommanderWithReplacement {
                player,
                name,
                attempted_dest,
                choose_command_zone,
            } => {
                if let Some(&oid) = commanders.get(&(*player, name.clone())) {
                    let actual_dest = match *attempted_dest {
                        ZoneKind::Hand | ZoneKind::Library => {
                            let ev = ReplacementEvent::ZoneChange {
                                object_id: oid,
                                commander_status: CommanderStatus::Commander,
                                from: ZoneKind::Battlefield,
                                to: *attempted_dest,
                            };
                            match apply_commander_hand_or_library_replacement(
                                ev,
                                *choose_command_zone,
                                1,
                            ) {
                                ReplacementOutcome::Replaced { .. } => ZoneKind::Command,
                                ReplacementOutcome::Unchanged(_)
                                | ReplacementOutcome::PreventedAll { .. } => *attempted_dest,
                            }
                        }
                        ZoneKind::Graveyard | ZoneKind::Exile if *choose_command_zone => {
                            ZoneKind::Command
                        }
                        other => other,
                    };
                    move_perm_with_lki(&mut state, &mut lki, oid, actual_dest, Some(*player));
                    let _ = lki_by_name.insert(name.clone(), oid);
                }
            }
            ParityStep::ScheduleExtraTurn { player } => {
                let _ = extra_turns.schedule_extra_turn(*player);
            }
            ParityStep::AdvanceTurn => {
                let normal_next = state
                    .turn_order
                    .apnap_order()
                    .get(1)
                    .copied()
                    .unwrap_or_else(|| state.turn_order.active_player());
                if extra_turns.pending_count() > 0 {
                    // CR 500.7: take the LIFO extra turn without disturbing the underlying
                    // normal seat rotation cursor, so normal play resumes after extra turns end.
                    let next_p = extra_turns.next_turn_player(normal_next);
                    active_player_override = Some(next_p);
                } else {
                    active_player_override = None;
                    let _ = state.turn_order.advance_turn();
                }
                turn_counter = turn_counter.saturating_add(1);
            }
            ParityStep::ScheduleSkipStep {
                player,
                phase,
                single_use,
            } => {
                let uses = if *single_use { Some(1) } else { None };
                let _ = skipped_steps.schedule_skip(*player, *phase, uses);
            }
            ParityStep::AdvancePhaseFrom {
                player,
                start_phase,
            } => {
                let (landed, _wrapped, skipped) =
                    skipped_steps.advance_to_next_unskipped(*start_phase, *player);
                last_phase_advance = Some((landed, skipped.len()));
            }
            ParityStep::PushTurnController { target, controller } => {
                let _ = turn_control.push_turn_controller(*target, *controller);
            }
            ParityStep::EndTurnControlCleanup { target } => {
                turn_control.end_turn_cleanup(*target);
            }
            ParityStep::StartMulligan {
                player,
                deck_size,
                seed,
                free_first,
            } => {
                let deck: Vec<String> = (0..*deck_size).map(|i| format!("Card {i}")).collect();
                let _ = mulligans.insert(
                    *player,
                    LondonMulliganHarness::new(deck, *seed, *free_first),
                );
            }
            ParityStep::TakeMulligan { player } => {
                if let Some(m) = mulligans.get_mut(player)
                    && let Err(err) = m.take_mulligan()
                {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "mulligan_error",
                        "valid mulligan",
                        err,
                    );
                }
            }
            ParityStep::KeepMulligan {
                player,
                bottom_count,
            } => {
                if let Some(m) = mulligans.get_mut(player)
                    && let Err(err) = m.keep_and_bottom(*bottom_count)
                {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "mulligan_keep_error",
                        "valid keep",
                        err,
                    );
                }
            }
            ParityStep::BeginRollbackCheckpoint => {
                let _ = rollback_journal.begin(&state, rng_state, next_obj_id);
            }
            ParityStep::CommitRollbackCheckpoint => {
                let _ = rollback_journal.commit();
            }
            ParityStep::RollbackLastCheckpoint => {
                match rollback_journal.rollback_last(&mut state) {
                    Ok((restored_rng, restored_oid)) => {
                        rng_state = restored_rng;
                        next_obj_id = restored_oid;
                    }
                    Err(err) => {
                        push_failure(
                            &mut failures,
                            &scenario.id,
                            step_idx,
                            "rollback_error",
                            "valid rollback checkpoint",
                            err.to_string(),
                        );
                    }
                }
            }
            ParityStep::AttemptIllegalCastAndRewind {
                controller,
                name,
                available_mana,
                required_mana,
            } => {
                let _ = rollback_journal.begin(&state, rng_state, next_obj_id);
                // Tentative move from hand -> stack + mana deduction.
                let hand_id = zone_key(ZoneKind::Hand, Some(*controller));
                if let Some(oid) = state
                    .zones
                    .get_mut(&hand_id)
                    .and_then(ZoneContents::pop_top)
                {
                    ensure_zone(&mut state, ZoneKind::Stack, Some(*controller)).push_top(oid);
                }
                let _ = last_mana_paid.insert(*controller, *required_mana);
                if available_mana < required_mana {
                    if let Ok((restored_rng, restored_oid)) =
                        rollback_journal.rollback_last(&mut state)
                    {
                        rng_state = restored_rng;
                        next_obj_id = restored_oid;
                    }
                    let _ = last_mana_paid.insert(*controller, 0);
                } else {
                    let _ = rollback_journal.commit();
                    let oid = ObjectId(next_obj_id);
                    next_obj_id = next_obj_id.saturating_add(1);
                    let stack_id = zone_key(ZoneKind::Stack, Some(*controller));
                    let _ = state
                        .zones
                        .get_mut(&stack_id)
                        .and_then(ZoneContents::pop_top);
                    ensure_zone(&mut state, ZoneKind::Battlefield, Some(*controller)).push_top(oid);
                    let _ = state.permanents.insert(
                        oid,
                        PermanentState {
                            object_id: oid,
                            card_def_id: CardDefId::new(name),
                            controller: *controller,
                            owner: *controller,
                            tapped_state: TapState::Untapped,
                            counters: BTreeMap::new(),
                            power: 2,
                            toughness: 2,
                            marked_damage: 0,
                            is_creature: true,
                        },
                    );
                }
            }
            ParityStep::AssertLkiCaptured {
                name,
                expected_power,
                expected_toughness,
                expected_plus_one_counters,
                expected_destination,
            } => {
                assertions_checked += 1;
                let info = lki_by_name.get(name).and_then(|oid| lki.lookup(*oid));
                match info {
                    Some(rec) => {
                        let plus_one = rec
                            .counters
                            .get(&CounterKind::PlusOnePlusOne)
                            .copied()
                            .unwrap_or(0);
                        if rec.effective_power != *expected_power
                            || rec.effective_toughness != *expected_toughness
                            || plus_one != *expected_plus_one_counters
                            || rec.destination_zone != *expected_destination
                        {
                            push_failure(
                                &mut failures,
                                &scenario.id,
                                step_idx,
                                format!("lki:{name}"),
                                format!(
                                    "{expected_power}/{expected_toughness} +{expected_plus_one_counters} -> {expected_destination:?}"
                                ),
                                format!(
                                    "{}/{} +{plus_one} -> {:?}",
                                    rec.effective_power,
                                    rec.effective_toughness,
                                    rec.destination_zone
                                ),
                            );
                        }
                    }
                    None => push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("lki:{name}"),
                        "captured LKI record",
                        "None",
                    ),
                }
            }
            ParityStep::AssertLife { player, expected } => {
                assertions_checked += 1;
                let actual = state.players.get(player).map_or(0, |p| p.life);
                if actual != *expected {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "life",
                        expected.to_string(),
                        actual.to_string(),
                    );
                }
            }
            ParityStep::AssertZoneCount {
                player,
                zone,
                expected,
            } => {
                assertions_checked += 1;
                let owner_opt = if *zone == ZoneKind::Exile {
                    None
                } else {
                    Some(*player)
                };
                let zid = zone_key(*zone, owner_opt);
                let actual = state.zones.get(&zid).map_or(0, ZoneContents::len);
                if actual != *expected {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("zone_count:{zone:?}"),
                        expected.to_string(),
                        actual.to_string(),
                    );
                }
            }
            ParityStep::AssertPermanentPresent {
                player,
                name,
                expected_present,
            } => {
                assertions_checked += 1;
                let actual = find_perm_id(&state, *player, name).is_some();
                if actual != *expected_present {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("permanent_present:{name}"),
                        expected_present.to_string(),
                        actual.to_string(),
                    );
                }
            }
            ParityStep::AssertPowerToughness {
                player,
                name,
                expected_power,
                expected_toughness,
            } => {
                assertions_checked += 1;
                let actual = find_perm_id(&state, *player, name)
                    .and_then(|oid| state.permanents.get(&oid))
                    .map(|p| (p.effective_power(), p.effective_toughness()));
                if actual != Some((*expected_power, *expected_toughness)) {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("power_toughness:{name}"),
                        format!("{expected_power}/{expected_toughness}"),
                        format!("{actual:?}"),
                    );
                }
            }
            ParityStep::AssertPermanentTapped {
                player,
                name,
                expected_tapped,
            } => {
                assertions_checked += 1;
                let actual = find_perm_id(&state, *player, name)
                    .and_then(|oid| state.permanents.get(&oid))
                    .is_some_and(|p| p.tapped_state == TapState::Tapped);
                if actual != *expected_tapped {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("permanent_tapped:{name}"),
                        expected_tapped.to_string(),
                        actual.to_string(),
                    );
                }
            }
            ParityStep::AssertPlayerLost {
                player,
                expected_lost,
            } => {
                assertions_checked += 1;
                let actual = state
                    .players
                    .get(player)
                    .is_some_and(|p| matches!(p.status, PlayerStatus::Lost(_)));
                if actual != *expected_lost {
                    let detail = state.players.get(player).map(|p| p.status);
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "player_lost",
                        expected_lost.to_string(),
                        format!("{actual} ({detail:?})"),
                    );
                }
            }
            ParityStep::AssertLastSbaCounts {
                expected_destroyed,
                expected_losses,
            } => {
                assertions_checked += 1;
                if last_sba_counts != (*expected_destroyed, *expected_losses) {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "sba_counts",
                        format!("({expected_destroyed}, {expected_losses})"),
                        format!("{last_sba_counts:?}"),
                    );
                }
            }
            ParityStep::AssertLastCombat {
                expected_first_strike_ran,
                expected_regular_ran,
                expected_trample_excess,
                expected_dead_names,
                expected_indestructible_survivors,
            } => {
                assertions_checked += 1;
                match &last_combat_outcome {
                    Some(out) => {
                        let actual_trample: u32 = out
                            .excess_trample_to_target
                            .iter()
                            .map(|(_, _, amt)| *amt)
                            .sum();
                        let mut dead_names: Vec<String> = out
                            .summary
                            .creatures_to_destroy
                            .iter()
                            .filter_map(|oid| {
                                lki.lookup(*oid).map(|r| r.card_def_id.as_str().to_owned())
                            })
                            .collect();
                        dead_names.sort();
                        let mut exp_dead = expected_dead_names.clone();
                        exp_dead.sort();
                        let mut surv_names: Vec<String> = out
                            .survivors_with_indestructible
                            .iter()
                            .filter_map(|oid| {
                                state
                                    .permanents
                                    .get(oid)
                                    .map(|p| p.card_def_id.as_str().to_owned())
                            })
                            .collect();
                        surv_names.sort();
                        let mut exp_surv = expected_indestructible_survivors.clone();
                        exp_surv.sort();

                        if out.first_strike_step_ran != *expected_first_strike_ran
                            || out.regular_step_ran != *expected_regular_ran
                            || actual_trample != *expected_trample_excess
                            || dead_names != exp_dead
                            || surv_names != exp_surv
                        {
                            push_failure(
                                &mut failures,
                                &scenario.id,
                                step_idx,
                                "combat_outcome",
                                format!(
                                    "fs={expected_first_strike_ran} reg={expected_regular_ran} trample={expected_trample_excess} dead={exp_dead:?} surv={exp_surv:?}"
                                ),
                                format!(
                                    "fs={} reg={} trample={actual_trample} dead={dead_names:?} surv={surv_names:?}",
                                    out.first_strike_step_ran, out.regular_step_ran
                                ),
                            );
                        }
                    }
                    None => push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "combat_outcome",
                        "recorded combat outcome",
                        "None",
                    ),
                }
            }
            ParityStep::AssertCommanderTax {
                player,
                name,
                expected_tax,
                expected_casts,
            } => {
                assertions_checked += 1;
                let oid = commanders.get(&(*player, name.clone())).copied();
                let (actual_tax, actual_casts) = oid.map_or((u32::MAX, u32::MAX), |id| {
                    (
                        state.commander_tracker.commander_tax(id),
                        state.commander_tracker.casts_from_command_zone(id),
                    )
                });
                if actual_tax != *expected_tax || actual_casts != *expected_casts {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("commander_tax:{name}"),
                        format!("tax={expected_tax} casts={expected_casts}"),
                        format!("tax={actual_tax} casts={actual_casts}"),
                    );
                }
            }
            ParityStep::AssertCommanderDamage {
                defender,
                attacker_owner,
                commander_name,
                expected_damage,
            } => {
                assertions_checked += 1;
                let actual = commanders
                    .get(&(*attacker_owner, commander_name.clone()))
                    .map_or(u32::MAX, |oid| {
                        state.commander_tracker.combat_damage_dealt(*defender, *oid)
                    });
                if actual != *expected_damage {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        format!("commander_damage:{commander_name}"),
                        expected_damage.to_string(),
                        actual.to_string(),
                    );
                }
            }
            ParityStep::AssertActivePlayer { expected } => {
                assertions_checked += 1;
                let actual =
                    active_player_override.unwrap_or_else(|| state.turn_order.active_player());
                if actual != *expected {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "active_player",
                        expected.0.to_string(),
                        actual.0.to_string(),
                    );
                }
            }
            ParityStep::AssertTurnNumber { expected } => {
                assertions_checked += 1;
                let actual = turn_counter;
                if actual != *expected {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "turn_number",
                        expected.to_string(),
                        actual.to_string(),
                    );
                }
            }
            ParityStep::AssertLastPhaseAdvance {
                expected_phase,
                expected_skipped_count,
            } => {
                assertions_checked += 1;
                if last_phase_advance != Some((*expected_phase, *expected_skipped_count)) {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "phase_advance",
                        format!("({expected_phase:?}, {expected_skipped_count})"),
                        format!("{last_phase_advance:?}"),
                    );
                }
            }
            ParityStep::AssertTurnController { target, expected } => {
                assertions_checked += 1;
                let actual = turn_control.effective_controller(*target);
                if actual != *expected {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "turn_controller",
                        expected.0.to_string(),
                        actual.0.to_string(),
                    );
                }
            }
            ParityStep::AssertMulliganState {
                player,
                expected_hand,
                expected_library,
                expected_mulligans,
                expected_bottom_required,
            } => {
                assertions_checked += 1;
                match mulligans.get(player) {
                    Some(m) => {
                        let actual = (
                            m.hand().len(),
                            m.library().len(),
                            m.mulligans_taken(),
                            m.bottom_required(),
                        );
                        let expected = (
                            *expected_hand,
                            *expected_library,
                            *expected_mulligans,
                            *expected_bottom_required,
                        );
                        if actual != expected {
                            push_failure(
                                &mut failures,
                                &scenario.id,
                                step_idx,
                                "mulligan_state",
                                format!("{expected:?}"),
                                format!("{actual:?}"),
                            );
                        }
                    }
                    None => push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "mulligan_state",
                        "active mulligan session",
                        "None",
                    ),
                }
            }
            ParityStep::AssertLastManaPaid { player, expected } => {
                assertions_checked += 1;
                let actual = last_mana_paid.get(player).copied().unwrap_or(0);
                if actual != *expected {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "mana_paid",
                        expected.to_string(),
                        actual.to_string(),
                    );
                }
            }
            ParityStep::AssertRollbackDepth { expected } => {
                assertions_checked += 1;
                let actual = rollback_journal.depth();
                if actual != *expected {
                    push_failure(
                        &mut failures,
                        &scenario.id,
                        step_idx,
                        "rollback_depth",
                        expected.to_string(),
                        actual.to_string(),
                    );
                }
            }
        }
    }

    // Touch LossReason import cleanly via diagnostic check helper when needed.
    let _ = LossReason::ZeroOrLessLife;

    let passed = failures.is_empty();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(scenario.id.as_bytes());
    bytes.extend_from_slice(scenario.category.as_bytes());
    bytes.push(u8::from(passed));
    bytes.extend_from_slice(&(steps_executed as u64).to_le_bytes());
    bytes.extend_from_slice(&(assertions_checked as u64).to_le_bytes());
    for (&pid, ps) in &state.players {
        bytes.extend_from_slice(&u64::from(pid.0).to_le_bytes());
        bytes.extend_from_slice(&ps.life.to_le_bytes());
    }
    let receipt_digest = fnv1a_64(&bytes);

    ParityScenarioResult {
        scenario_id: scenario.id.clone(),
        category: scenario.category.clone(),
        name: scenario.name.clone(),
        passed,
        steps_executed,
        assertions_checked,
        failures,
        receipt_digest,
    }
}

/// Runs a suite of [`ParityScenario`] definitions and returns a deterministic summary.
#[must_use]
pub fn run_parity_suite(scenarios: &[ParityScenario]) -> ParitySuiteSummary {
    let mut results = Vec::with_capacity(scenarios.len());
    let mut passed_scenarios = 0usize;
    let mut failed_scenarios = 0usize;
    let mut total_steps = 0usize;
    let mut total_assertions = 0usize;
    let mut counts_by_category: BTreeMap<String, usize> = BTreeMap::new();
    let mut digest_bytes = Vec::new();

    for sc in scenarios {
        let res = run_parity_scenario(sc);
        if res.passed {
            passed_scenarios += 1;
        } else {
            failed_scenarios += 1;
        }
        total_steps = total_steps.saturating_add(res.steps_executed);
        total_assertions = total_assertions.saturating_add(res.assertions_checked);
        *counts_by_category.entry(sc.category.clone()).or_insert(0) += 1;
        digest_bytes.extend_from_slice(&res.receipt_digest.to_le_bytes());
        results.push(res);
    }

    ParitySuiteSummary {
        total_scenarios: scenarios.len(),
        passed_scenarios,
        failed_scenarios,
        total_steps,
        total_assertions,
        counts_by_category,
        suite_digest: fnv1a_64(&digest_bytes),
        results,
    }
}
