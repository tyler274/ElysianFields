//! Real reference-style conformance execution harness wiring parsed scenario traces
//! into `ef_mtg_rules::GameState` and `ef_mtg_oracle::execute_card_effect_ir`.
//!
//! Verifies real life totals, zone counts, permanent presence, tapped state,
//! exile counts, and effective P/T assertions end-to-end with deterministic
//! digest reporting.

use std::collections::BTreeMap;

use ef_core::digest::fnv1a_64;
use ef_mtg_oracle::{
    IrExecutionContext, IrExecutionEvent, IrTargetRef, apply_ir_receipt_to_game_state,
    execute_oracle_text_ir,
};
use ef_mtg_rules::{
    CardDefId, CounterKind, FormatRules, GameState, ObjectId, PermanentState, PlayerId, TapState,
    ZoneContents, ZoneId, ZoneKind,
};
use serde::{Deserialize, Serialize};

/// Single executable operation or assertion inside a [`ConformanceScenario`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConformanceStep {
    /// Places a card directly into `zone` for `player` (mirrors `addCard`).
    AddCard {
        player: PlayerId,
        zone: ZoneKind,
        name: String,
        is_creature: bool,
        power_toughness: Option<(i32, i32)>,
        oracle_text: String,
        tapped: bool,
    },
    /// Compiles and executes Oracle text through `execute_card_effect_ir` and
    /// applies the resulting life, zone, token, buff, and counter updates to `GameState`.
    CastSpellWithIr {
        controller: PlayerId,
        target_player: Option<PlayerId>,
        target_permanent_name: Option<String>,
        oracle_text: String,
    },
    /// Taps the first matching permanent controlled by `player`.
    TapPermanent { player: PlayerId, name: String },
    /// Untaps the first matching permanent controlled by `player`.
    UntapPermanent { player: PlayerId, name: String },
    /// Applies unblocked combat damage from `attacker_name` to `defender`.
    AttackPlayer {
        attacker_controller: PlayerId,
        attacker_name: String,
        defender: PlayerId,
    },
    /// Asserts exact life total for `player`.
    AssertLife { player: PlayerId, expected: i32 },
    /// Asserts exact card count in `zone` owned by `player`.
    AssertZoneCount {
        player: PlayerId,
        zone: ZoneKind,
        expected: usize,
    },
    /// Asserts whether a permanent named `name` is present on the battlefield for `player`.
    AssertPermanentPresent {
        player: PlayerId,
        name: String,
        expected_present: bool,
    },
    /// Asserts tapped state of the matching battlefield permanent.
    AssertPermanentTapped {
        player: PlayerId,
        name: String,
        expected_tapped: bool,
    },
    /// Asserts effective power and toughness (including counters) of a permanent.
    AssertPowerToughness {
        player: PlayerId,
        name: String,
        expected_power: i32,
        expected_toughness: i32,
    },
    /// Asserts total objects residing in the shared Exile zone.
    AssertExileCount { expected: usize },
    /// Discards up to `count` cards from `player`'s hand into their graveyard.
    DiscardCard { player: PlayerId, count: usize },
    /// Pushes an Oracle-text spell onto the harness LIFO execution stack.
    PushStackSpell {
        controller: PlayerId,
        target_player: Option<PlayerId>,
        target_permanent_name: Option<String>,
        oracle_text: String,
    },
    /// Pops and executes the top spell on the harness LIFO execution stack.
    ResolveTopOfStack,
    /// Asserts the current depth of the harness LIFO execution stack.
    AssertStackCount { expected: usize },
    /// Asserts exact `+1/+1` counter count on the matching permanent.
    AssertPlusOneCounters {
        player: PlayerId,
        name: String,
        expected: u32,
    },
}

/// Complete executable conformance scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConformanceScenario {
    pub id: String,
    pub name: String,
    pub format: FormatRules,
    pub players: Vec<PlayerId>,
    pub steps: Vec<ConformanceStep>,
}

/// Structured assertion failure captured during scenario execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConformanceAssertionFailure {
    pub scenario_id: String,
    pub step_index: usize,
    pub kind: String,
    pub expected: String,
    pub actual: String,
}

/// Execution result for a single [`ConformanceScenario`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConformanceScenarioResult {
    pub scenario_id: String,
    pub name: String,
    pub passed: bool,
    pub steps_executed: usize,
    pub assertions_checked: usize,
    pub ir_effects_executed: usize,
    pub failures: Vec<ConformanceAssertionFailure>,
    pub final_life_by_player: BTreeMap<u64, i32>,
    pub receipt_digest: u64,
}

/// Aggregate execution summary for a suite of [`ConformanceScenario`] runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConformanceSuiteSummary {
    pub total_scenarios: usize,
    pub passed_scenarios: usize,
    pub failed_scenarios: usize,
    pub total_steps: usize,
    pub total_assertions: usize,
    pub total_ir_effects: usize,
    pub suite_digest: u64,
    pub results: Vec<ConformanceScenarioResult>,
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

fn find_permanent_by_name(state: &GameState, player: PlayerId, name: &str) -> Option<ObjectId> {
    state
        .permanents
        .values()
        .find(|perm| perm.controller == player && perm.card_def_id.as_str() == name)
        .map(|perm| perm.object_id)
}

fn move_permanent_to_zone(
    state: &mut GameState,
    obj_id: ObjectId,
    dest_kind: ZoneKind,
    dest_owner: Option<PlayerId>,
) {
    if let Some(perm) = state.permanents.remove(&obj_id) {
        let bf_id = zone_key(ZoneKind::Battlefield, Some(perm.controller));
        if let Some(bf_zone) = state.zones.get_mut(&bf_id) {
            let _ = bf_zone.remove(obj_id);
        }
        let target_owner = if dest_kind == ZoneKind::Exile {
            None
        } else {
            dest_owner.or(Some(perm.owner))
        };
        ensure_zone(state, dest_kind, target_owner).push_top(obj_id);
    }
}

/// Executes a single [`ConformanceScenario`] against a real `GameState` and
/// `execute_card_effect_ir` interpreter.
#[must_use]
pub fn run_conformance_scenario(scenario: &ConformanceScenario) -> ConformanceScenarioResult {
    let mut state = match GameState::new_game(scenario.format, scenario.players.clone()) {
        Ok(s) => s,
        Err(err) => {
            return ConformanceScenarioResult {
                scenario_id: scenario.id.clone(),
                name: scenario.name.clone(),
                passed: false,
                steps_executed: 0,
                assertions_checked: 0,
                ir_effects_executed: 0,
                failures: vec![ConformanceAssertionFailure {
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

    let mut next_obj_id = 1u64;
    let mut steps_executed = 0usize;
    let mut assertions_checked = 0usize;
    let mut ir_effects_executed = 0usize;
    let mut failures = Vec::new();
    let mut ir_ctx = IrExecutionContext::default();
    let mut pending_stack: Vec<(PlayerId, Option<PlayerId>, Option<String>, String)> = Vec::new();

    for (step_idx, step) in scenario.steps.iter().enumerate() {
        steps_executed += 1;
        match step {
            ConformanceStep::AddCard {
                player,
                zone,
                name,
                is_creature,
                power_toughness,
                oracle_text: _,
                tapped,
            } => {
                let obj_id = ObjectId(next_obj_id);
                next_obj_id = next_obj_id.saturating_add(1);
                let owner_opt = if *zone == ZoneKind::Exile {
                    None
                } else {
                    Some(*player)
                };
                ensure_zone(&mut state, *zone, owner_opt).push_top(obj_id);
                if *zone == ZoneKind::Battlefield {
                    let (power, toughness) = power_toughness.unwrap_or((0, 0));
                    let _ = state.permanents.insert(
                        obj_id,
                        PermanentState {
                            object_id: obj_id,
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
                }
            }
            ConformanceStep::CastSpellWithIr {
                controller,
                target_player,
                target_permanent_name,
                oracle_text,
            } => {
                let default_opp = scenario
                    .players
                    .iter()
                    .copied()
                    .find(|&p| p != *controller)
                    .unwrap_or(*controller);
                let opp = target_player.unwrap_or(default_opp);
                let target_perm = target_permanent_name.as_deref().and_then(|nm| {
                    find_permanent_by_name(&state, opp, nm)
                        .or_else(|| find_permanent_by_name(&state, *controller, nm))
                });
                let ir_target = target_perm.map_or_else(
                    || IrTargetRef::Player(u8::try_from(opp.0).unwrap_or(0)),
                    |oid| IrTargetRef::Permanent(oid.0),
                );
                let (_report, receipt) =
                    execute_oracle_text_ir(oracle_text, &mut ir_ctx, ir_target);
                ir_effects_executed = ir_effects_executed.saturating_add(receipt.effects_executed);
                apply_ir_receipt_to_game_state(&receipt, &mut state, *controller, opp);

                for ev in &receipt.events {
                    match ev {
                        IrExecutionEvent::Destroyed { all: false, .. } => {
                            if let Some(oid) = target_perm {
                                move_permanent_to_zone(&mut state, oid, ZoneKind::Graveyard, None);
                            }
                        }
                        IrExecutionEvent::Exiled { all: false, .. } => {
                            if let Some(oid) = target_perm {
                                move_permanent_to_zone(&mut state, oid, ZoneKind::Exile, None);
                            }
                        }
                        IrExecutionEvent::Bounced {
                            overload_all: false,
                            ..
                        } => {
                            if let Some(oid) = target_perm {
                                move_permanent_to_zone(&mut state, oid, ZoneKind::Hand, None);
                            }
                        }
                        IrExecutionEvent::DrewCards { count } => {
                            for _ in 0..*count {
                                let lib_id = zone_key(ZoneKind::Library, Some(*controller));
                                let drawn =
                                    state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top);
                                if let Some(oid) = drawn {
                                    ensure_zone(&mut state, ZoneKind::Hand, Some(*controller))
                                        .push_top(oid);
                                }
                            }
                        }
                        IrExecutionEvent::CreatedToken { name, count } => {
                            let bounded = (*count).min(32);
                            for _ in 0..bounded {
                                let oid = ObjectId(next_obj_id);
                                next_obj_id = next_obj_id.saturating_add(1);
                                ensure_zone(&mut state, ZoneKind::Battlefield, Some(*controller))
                                    .push_top(oid);
                                let _ = state.permanents.insert(
                                    oid,
                                    PermanentState {
                                        object_id: oid,
                                        card_def_id: CardDefId::new(name),
                                        controller: *controller,
                                        owner: *controller,
                                        tapped_state: TapState::Untapped,
                                        counters: BTreeMap::new(),
                                        power: 1,
                                        toughness: 1,
                                        marked_damage: 0,
                                        is_creature: name != "Treasure" && name != "Clue",
                                    },
                                );
                            }
                        }
                        IrExecutionEvent::AddedCounters { label, count } => {
                            if label == "+1/+1"
                                && let Some(oid) = target_perm
                                && let Some(perm) = state.permanents.get_mut(&oid)
                            {
                                let entry = perm
                                    .counters
                                    .entry(CounterKind::PlusOnePlusOne)
                                    .or_insert(0);
                                *entry = entry.saturating_add(*count);
                            }
                        }
                        IrExecutionEvent::ModifiedPt {
                            power_delta,
                            toughness_delta,
                            anthem,
                        } => {
                            if *anthem {
                                for perm in state.permanents.values_mut() {
                                    if perm.controller == *controller && perm.is_creature {
                                        perm.power = perm.power.saturating_add(*power_delta);
                                        perm.toughness =
                                            perm.toughness.saturating_add(*toughness_delta);
                                    }
                                }
                            } else if let Some(oid) = target_perm
                                && let Some(perm) = state.permanents.get_mut(&oid)
                            {
                                perm.power = perm.power.saturating_add(*power_delta);
                                perm.toughness = perm.toughness.saturating_add(*toughness_delta);
                            }
                        }
                        IrExecutionEvent::Destroyed { all: true, .. } => {
                            let victims: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| p.is_creature)
                                .map(|p| p.object_id)
                                .collect();
                            for oid in victims {
                                move_permanent_to_zone(&mut state, oid, ZoneKind::Graveyard, None);
                            }
                        }
                        IrExecutionEvent::Exiled { all: true, .. } => {
                            let victims: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| p.is_creature)
                                .map(|p| p.object_id)
                                .collect();
                            for oid in victims {
                                move_permanent_to_zone(&mut state, oid, ZoneKind::Exile, None);
                            }
                        }
                        IrExecutionEvent::Bounced {
                            overload_all: true, ..
                        } => {
                            let victims: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| p.is_creature && p.controller != *controller)
                                .map(|p| p.object_id)
                                .collect();
                            for oid in victims {
                                move_permanent_to_zone(&mut state, oid, ZoneKind::Hand, None);
                            }
                        }
                        IrExecutionEvent::Milled { count } => {
                            for _ in 0..*count {
                                let lib_id = zone_key(ZoneKind::Library, Some(opp));
                                let milled =
                                    state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top);
                                if let Some(oid) = milled {
                                    ensure_zone(&mut state, ZoneKind::Graveyard, Some(opp))
                                        .push_top(oid);
                                }
                            }
                        }
                        IrExecutionEvent::RampedLand { count, tapped, .. } => {
                            let bounded = usize::from((*count).min(8));
                            for _ in 0..bounded {
                                let oid = ObjectId(next_obj_id);
                                next_obj_id = next_obj_id.saturating_add(1);
                                ensure_zone(&mut state, ZoneKind::Battlefield, Some(*controller))
                                    .push_top(oid);
                                let _ = state.permanents.insert(
                                    oid,
                                    PermanentState {
                                        object_id: oid,
                                        card_def_id: CardDefId::new("Basic Land"),
                                        controller: *controller,
                                        owner: *controller,
                                        tapped_state: if *tapped {
                                            TapState::Tapped
                                        } else {
                                            TapState::Untapped
                                        },
                                        counters: BTreeMap::new(),
                                        power: 0,
                                        toughness: 0,
                                        marked_damage: 0,
                                        is_creature: false,
                                    },
                                );
                            }
                        }
                        IrExecutionEvent::ReturnedFromGraveyard { .. } => {
                            let gy_id = zone_key(ZoneKind::Graveyard, Some(*controller));
                            let card = state.zones.get_mut(&gy_id).and_then(ZoneContents::pop_top);
                            if let Some(oid) = card {
                                ensure_zone(&mut state, ZoneKind::Hand, Some(*controller))
                                    .push_top(oid);
                            }
                        }
                        IrExecutionEvent::TappedPermanent => {
                            if let Some(oid) = target_perm
                                && let Some(perm) = state.permanents.get_mut(&oid)
                            {
                                perm.tapped_state = TapState::Tapped;
                            }
                        }
                        IrExecutionEvent::UntappedPermanent => {
                            if let Some(oid) = target_perm
                                && let Some(perm) = state.permanents.get_mut(&oid)
                            {
                                perm.tapped_state = TapState::Untapped;
                            }
                        }
                        _ => {}
                    }
                }
            }
            ConformanceStep::TapPermanent { player, name } => {
                if let Some(oid) = find_permanent_by_name(&state, *player, name)
                    && let Some(perm) = state.permanents.get_mut(&oid)
                {
                    perm.tapped_state = TapState::Tapped;
                }
            }
            ConformanceStep::UntapPermanent { player, name } => {
                if let Some(oid) = find_permanent_by_name(&state, *player, name)
                    && let Some(perm) = state.permanents.get_mut(&oid)
                {
                    perm.tapped_state = TapState::Untapped;
                }
            }
            ConformanceStep::AttackPlayer {
                attacker_controller,
                attacker_name,
                defender,
            } => {
                if let Some(oid) =
                    find_permanent_by_name(&state, *attacker_controller, attacker_name)
                {
                    let dmg = if let Some(perm) = state.permanents.get_mut(&oid) {
                        perm.tapped_state = TapState::Tapped;
                        perm.effective_power().max(0)
                    } else {
                        0
                    };
                    if let Some(def_state) = state.players.get_mut(defender) {
                        def_state.life = def_state.life.saturating_sub(dmg);
                    }
                }
            }
            ConformanceStep::AssertLife { player, expected } => {
                assertions_checked += 1;
                let actual = state.players.get(player).map_or(0, |p| p.life);
                if actual != *expected {
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "life".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            ConformanceStep::AssertZoneCount {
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
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("zone_count:{zone:?}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            ConformanceStep::AssertPermanentPresent {
                player,
                name,
                expected_present,
            } => {
                assertions_checked += 1;
                let actual = find_permanent_by_name(&state, *player, name).is_some();
                if actual != *expected_present {
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("permanent_present:{name}"),
                        expected: expected_present.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            ConformanceStep::AssertPermanentTapped {
                player,
                name,
                expected_tapped,
            } => {
                assertions_checked += 1;
                let actual = find_permanent_by_name(&state, *player, name)
                    .and_then(|oid| state.permanents.get(&oid))
                    .is_some_and(|p| p.tapped_state == TapState::Tapped);
                if actual != *expected_tapped {
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("permanent_tapped:{name}"),
                        expected: expected_tapped.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            ConformanceStep::AssertPowerToughness {
                player,
                name,
                expected_power,
                expected_toughness,
            } => {
                assertions_checked += 1;
                let actual = find_permanent_by_name(&state, *player, name)
                    .and_then(|oid| state.permanents.get(&oid))
                    .map(|p| (p.effective_power(), p.effective_toughness()));
                if actual != Some((*expected_power, *expected_toughness)) {
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("power_toughness:{name}"),
                        expected: format!("{expected_power}/{expected_toughness}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            ConformanceStep::AssertExileCount { expected } => {
                assertions_checked += 1;
                let zid = zone_key(ZoneKind::Exile, None);
                let actual = state.zones.get(&zid).map_or(0, ZoneContents::len);
                if actual != *expected {
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "exile_count".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            ConformanceStep::DiscardCard { player, count } => {
                for _ in 0..*count {
                    let hand_id = zone_key(ZoneKind::Hand, Some(*player));
                    let discarded = state
                        .zones
                        .get_mut(&hand_id)
                        .and_then(ZoneContents::pop_top);
                    if let Some(oid) = discarded {
                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(*player)).push_top(oid);
                    }
                }
            }
            ConformanceStep::PushStackSpell {
                controller,
                target_player,
                target_permanent_name,
                oracle_text,
            } => {
                pending_stack.push((
                    *controller,
                    *target_player,
                    target_permanent_name.clone(),
                    oracle_text.clone(),
                ));
            }
            ConformanceStep::ResolveTopOfStack => {
                if let Some((controller, target_player, target_permanent_name, oracle_text)) =
                    pending_stack.pop()
                {
                    let default_opp = scenario
                        .players
                        .iter()
                        .copied()
                        .find(|&p| p != controller)
                        .unwrap_or(controller);
                    let opp = target_player.unwrap_or(default_opp);
                    let target_perm = target_permanent_name.as_deref().and_then(|nm| {
                        find_permanent_by_name(&state, opp, nm)
                            .or_else(|| find_permanent_by_name(&state, controller, nm))
                    });
                    let ir_target = target_perm.map_or_else(
                        || IrTargetRef::Player(u8::try_from(opp.0).unwrap_or(0)),
                        |oid| IrTargetRef::Permanent(oid.0),
                    );
                    let (_report, receipt) =
                        execute_oracle_text_ir(&oracle_text, &mut ir_ctx, ir_target);
                    ir_effects_executed =
                        ir_effects_executed.saturating_add(receipt.effects_executed);
                    apply_ir_receipt_to_game_state(&receipt, &mut state, controller, opp);
                    for ev in &receipt.events {
                        match ev {
                            IrExecutionEvent::Destroyed { all: false, .. } => {
                                if let Some(oid) = target_perm {
                                    move_permanent_to_zone(
                                        &mut state,
                                        oid,
                                        ZoneKind::Graveyard,
                                        None,
                                    );
                                }
                            }
                            IrExecutionEvent::Exiled { all: false, .. } => {
                                if let Some(oid) = target_perm {
                                    move_permanent_to_zone(&mut state, oid, ZoneKind::Exile, None);
                                }
                            }
                            IrExecutionEvent::Bounced {
                                overload_all: false,
                                ..
                            } => {
                                if let Some(oid) = target_perm {
                                    move_permanent_to_zone(&mut state, oid, ZoneKind::Hand, None);
                                }
                            }
                            IrExecutionEvent::Bounced {
                                overload_all: true, ..
                            } => {
                                let victims: Vec<ObjectId> = state
                                    .permanents
                                    .values()
                                    .filter(|p| p.is_creature && p.controller != controller)
                                    .map(|p| p.object_id)
                                    .collect();
                                for oid in victims {
                                    move_permanent_to_zone(&mut state, oid, ZoneKind::Hand, None);
                                }
                            }
                            IrExecutionEvent::DrewCards { count } => {
                                for _ in 0..*count {
                                    let lib_id = zone_key(ZoneKind::Library, Some(controller));
                                    let drawn = state
                                        .zones
                                        .get_mut(&lib_id)
                                        .and_then(ZoneContents::pop_top);
                                    if let Some(oid) = drawn {
                                        ensure_zone(&mut state, ZoneKind::Hand, Some(controller))
                                            .push_top(oid);
                                    }
                                }
                            }
                            IrExecutionEvent::Milled { count } => {
                                for _ in 0..*count {
                                    let lib_id = zone_key(ZoneKind::Library, Some(opp));
                                    let milled = state
                                        .zones
                                        .get_mut(&lib_id)
                                        .and_then(ZoneContents::pop_top);
                                    if let Some(oid) = milled {
                                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(opp))
                                            .push_top(oid);
                                    }
                                }
                            }
                            IrExecutionEvent::AddedCounters { label, count } => {
                                if label == "+1/+1"
                                    && let Some(oid) = target_perm
                                    && let Some(perm) = state.permanents.get_mut(&oid)
                                {
                                    let entry = perm
                                        .counters
                                        .entry(CounterKind::PlusOnePlusOne)
                                        .or_insert(0);
                                    *entry = entry.saturating_add(*count);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            ConformanceStep::AssertStackCount { expected } => {
                assertions_checked += 1;
                let actual = pending_stack.len();
                if actual != *expected {
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: "stack_count".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            ConformanceStep::AssertPlusOneCounters {
                player,
                name,
                expected,
            } => {
                assertions_checked += 1;
                let actual = find_permanent_by_name(&state, *player, name)
                    .and_then(|oid| state.permanents.get(&oid))
                    .and_then(|p| p.counters.get(&CounterKind::PlusOnePlusOne))
                    .copied()
                    .unwrap_or(0);
                if actual != *expected {
                    failures.push(ConformanceAssertionFailure {
                        scenario_id: scenario.id.clone(),
                        step_index: step_idx,
                        kind: format!("plus_one_counters:{name}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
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
    digest_bytes.extend_from_slice(&(steps_executed as u64).to_le_bytes());
    digest_bytes.extend_from_slice(&(assertions_checked as u64).to_le_bytes());
    digest_bytes.extend_from_slice(&(ir_effects_executed as u64).to_le_bytes());
    for (&pid, &life) in &final_life_by_player {
        digest_bytes.extend_from_slice(&pid.to_le_bytes());
        digest_bytes.extend_from_slice(&life.to_le_bytes());
    }
    let receipt_digest = fnv1a_64(&digest_bytes);

    ConformanceScenarioResult {
        scenario_id: scenario.id.clone(),
        name: scenario.name.clone(),
        passed,
        steps_executed,
        assertions_checked,
        ir_effects_executed,
        failures,
        final_life_by_player,
        receipt_digest,
    }
}

/// Runs a suite of [`ConformanceScenario`] definitions and emits a deterministic summary.
#[must_use]
pub fn run_conformance_suite(scenarios: &[ConformanceScenario]) -> ConformanceSuiteSummary {
    let mut results = Vec::with_capacity(scenarios.len());
    let mut passed_scenarios = 0usize;
    let mut failed_scenarios = 0usize;
    let mut total_steps = 0usize;
    let mut total_assertions = 0usize;
    let mut total_ir_effects = 0usize;
    let mut suite_bytes = Vec::new();

    for sc in scenarios {
        let res = run_conformance_scenario(sc);
        if res.passed {
            passed_scenarios += 1;
        } else {
            failed_scenarios += 1;
        }
        total_steps = total_steps.saturating_add(res.steps_executed);
        total_assertions = total_assertions.saturating_add(res.assertions_checked);
        total_ir_effects = total_ir_effects.saturating_add(res.ir_effects_executed);
        suite_bytes.extend_from_slice(&res.receipt_digest.to_le_bytes());
        results.push(res);
    }

    ConformanceSuiteSummary {
        total_scenarios: scenarios.len(),
        passed_scenarios,
        failed_scenarios,
        total_steps,
        total_assertions,
        total_ir_effects,
        suite_digest: fnv1a_64(&suite_bytes),
        results,
    }
}
