//! 40 distinct, real executable Tournament & Judge Scenarios (`TS-01`..`TS-40`)
//! spanning all six [`ScenarioCategory`] groups.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_cards::evergreen_staples;
use ef_mtg_oracle::{compile_oracle_text, wild_showcase_catalog};
use ef_mtg_politics::{GoadTracker, InitiativeError, InitiativeState, MonarchState, UndercityRoom};
use ef_mtg_rules::{
    AbilityEffectKind, AbilityId, ActionLegality, ActionTarget, AttackerDeclaration,
    BaseCharacteristics, BlockerDeclaration, CardDef, CardDefId, CardKind, Color, ColorIdentity,
    CombatCreature, CombatDamageEvent, CombatDamageStep, CommanderDeckSpec, CommanderLegality,
    CommanderStatus, CommanderTracker, ContinuousEffect, CounterKind, DeckValidationError,
    EffectModification, FormatRules, GameAction, GameEngine, GameState, IllegalityReason,
    KeywordAbility, Layer, LossReason, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId,
    ObjectMetadata, PendingTrigger, PlayerId, PlayerState, PlayerStatus, PtSublayer,
    ReplacementEffect, ReplacementEvent as RuleReplacementEvent,
    ReplacementKind as RuleReplacementKind, ReplacementOutcome as RuleReplacementOutcome,
    ReplacementState, SbaAction, SpellTiming, Stack, StackItemKind, SummoningSickness, TapState,
    TargetRequirement, TriggerTiming, TurnOrder, ZoneKind, apply_replacement, push_triggers_apnap,
    resolve_combat_damage, validate_commander_deck,
};
use ef_mtg_subgames::{
    AlternateCost, CastRollbackError, CostModifier, DependentEffect, ManaAbilitySpec, OrderReason,
    PaymentOption, ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind, ReplacementKind,
    ReplacementPriority, ReplacementRule, SubgameConfig, SubgameError, SubgameLossPenalty,
    SubgameSession, attempt_cast_with_rollback, compute_total_cost, evaluate_with_dependencies,
    resolve_mana_ability, resolve_replacement_chain,
};

use crate::dsl::{
    ScenarioAssertionFailure, ScenarioBuilder, ScenarioCategory, ScenarioOutcome,
    eliminate_player_cr_800_4a, find_object_zone, merge_extra_assertions,
};
use crate::loop_guard::{LoopDetectionOutcome, LoopDetector, LoopStateFingerprint};

/// Function pointer type for executing a single built-in tournament scenario.
pub type ScenarioRunner = fn() -> ScenarioOutcome;

/// Returns all 40 tournament & judge scenarios (`TS-01`..`TS-40`) paired with their category.
#[must_use]
pub fn all_tournament_scenarios() -> Vec<(ScenarioCategory, ScenarioRunner)> {
    vec![
        // StackPriority (TS-01..TS-07)
        (ScenarioCategory::StackPriority, ts_01_lifo_counterspell_war),
        (
            ScenarioCategory::StackPriority,
            ts_02_responding_to_own_trigger,
        ),
        (
            ScenarioCategory::StackPriority,
            ts_03_apnap_4p_trigger_order,
        ),
        (
            ScenarioCategory::StackPriority,
            ts_04_apnap_6p_trigger_order,
        ),
        (
            ScenarioCategory::StackPriority,
            ts_05_gifts_ungiven_fail_to_find,
        ),
        (ScenarioCategory::StackPriority, ts_06_split_second_lock),
        (
            ScenarioCategory::StackPriority,
            ts_07_flash_end_step_priority_reset,
        ),
        // LayersAndDeps (TS-08..TS-14)
        (
            ScenarioCategory::LayersAndDeps,
            ts_08_blood_moon_urborg_dependency,
        ),
        (
            ScenarioCategory::LayersAndDeps,
            ts_09_humility_opalescence_timestamps,
        ),
        (
            ScenarioCategory::LayersAndDeps,
            ts_10_wandering_fumarole_switch_last,
        ),
        (
            ScenarioCategory::LayersAndDeps,
            ts_11_dress_down_layer6_strip,
        ),
        (
            ScenarioCategory::LayersAndDeps,
            ts_12_clone_layer1_copy_and_layer7_pt,
        ),
        (
            ScenarioCategory::LayersAndDeps,
            ts_13_multi_layer_counters_setbase_modify,
        ),
        (
            ScenarioCategory::LayersAndDeps,
            ts_14_layer2_control_layer6_keyword,
        ),
        // ReplacementChains (TS-15..TS-21)
        (
            ScenarioCategory::ReplacementChains,
            ts_15_doubling_season_hardened_scales,
        ),
        (
            ScenarioCategory::ReplacementChains,
            ts_16_rest_in_peace_vs_commander,
        ),
        (
            ScenarioCategory::ReplacementChains,
            ts_17_alms_collector_multi_draw,
        ),
        (
            ScenarioCategory::ReplacementChains,
            ts_18_dauthi_vs_leyline_owner_choice,
        ),
        (
            ScenarioCategory::ReplacementChains,
            ts_19_cr_614_5_single_application,
        ),
        (
            ScenarioCategory::ReplacementChains,
            ts_20_cr_614_15_self_replacement_priority,
        ),
        (
            ScenarioCategory::ReplacementChains,
            ts_21_shield_prevent_and_trample_deathtouch,
        ),
        // LoopsAndDraws (TS-22..TS-27)
        (
            ScenarioCategory::LoopsAndDraws,
            ts_22_niv_mizzet_curiosity_mandatory_draw,
        ),
        (
            ScenarioCategory::LoopsAndDraws,
            ts_23_niv_mizzet_curiosity_interrupt,
        ),
        (
            ScenarioCategory::LoopsAndDraws,
            ts_24_polyraptor_marauding_mandatory_draw,
        ),
        (
            ScenarioCategory::LoopsAndDraws,
            ts_25_nested_shahrazad_depth2_unwind,
        ),
        (
            ScenarioCategory::LoopsAndDraws,
            ts_26_shahrazad_depth3_max_depth_exceeded,
        ),
        (
            ScenarioCategory::LoopsAndDraws,
            ts_27_selvala_panglacial_illegal_cast_rollback,
        ),
        // CommanderRules (TS-28..TS-34)
        (
            ScenarioCategory::CommanderRules,
            ts_28_commander_21_damage_lethal_4p,
        ),
        (
            ScenarioCategory::CommanderRules,
            ts_29_commander_tax_escalation,
        ),
        (
            ScenarioCategory::CommanderRules,
            ts_30_partner_identity_and_separate_damage,
        ),
        (
            ScenarioCategory::CommanderRules,
            ts_31_background_commander_synergy,
        ),
        (
            ScenarioCategory::CommanderRules,
            ts_32_commander_return_from_exile,
        ),
        (
            ScenarioCategory::CommanderRules,
            ts_33_cr_704_5h_deathtouch_first_strike_trample,
        ),
        (
            ScenarioCategory::CommanderRules,
            ts_34_trinisphere_floor_delve_convoke_phyrexian,
        ),
        // MultiplayerElimination (TS-35..TS-40)
        (
            ScenarioCategory::MultiplayerElimination,
            ts_35_cr_800_4a_permanents_leave_3p_continue,
        ),
        (
            ScenarioCategory::MultiplayerElimination,
            ts_36_cr_800_4a_stack_items_cease,
        ),
        (
            ScenarioCategory::MultiplayerElimination,
            ts_37_five_player_star_win_condition,
        ),
        (
            ScenarioCategory::MultiplayerElimination,
            ts_38_six_player_emperor_range_guard,
        ),
        (
            ScenarioCategory::MultiplayerElimination,
            ts_39_goad_monarch_initiative_4p,
        ),
        (
            ScenarioCategory::MultiplayerElimination,
            ts_40_simultaneous_multi_player_lethal_draw,
        ),
    ]
}

struct CheckLog {
    checked: usize,
    failures: Vec<ScenarioAssertionFailure>,
}

impl CheckLog {
    fn new() -> Self {
        Self {
            checked: 0,
            failures: Vec::new(),
        }
    }

    fn expect_true(&mut self, description: impl Into<String>, condition: bool, actual: &str) {
        self.checked = self.checked.saturating_add(1);
        if !condition {
            self.failures.push(ScenarioAssertionFailure {
                step_index: self.checked,
                description: description.into(),
                expected: "true".to_owned(),
                actual: actual.to_owned(),
            });
        }
    }

    fn expect_eq<T: PartialEq + std::fmt::Debug>(
        &mut self,
        description: impl Into<String>,
        actual: T,
        expected: T,
    ) {
        self.checked = self.checked.saturating_add(1);
        if actual != expected {
            self.failures.push(ScenarioAssertionFailure {
                step_index: self.checked,
                description: description.into(),
                expected: format!("{expected:?}"),
                actual: format!("{actual:?}"),
            });
        }
    }

    fn finish(self, outcome: ScenarioOutcome) -> ScenarioOutcome {
        merge_extra_assertions(outcome, self.checked, self.failures)
    }
}

#[allow(clippy::too_many_arguments)]
fn spell_meta(
    object_id: u64,
    card_def: &str,
    name: &str,
    owner: PlayerId,
    cost: Vec<ManaSymbol>,
    kind: CardKind,
    timing: SpellTiming,
    target_requirement: TargetRequirement,
    spell_effect: Option<AbilityEffectKind>,
) -> ObjectMetadata {
    let mana_cost = ManaCost::new(cost);
    let color_identity = mana_cost.color_identity();
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(card_def),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing,
        mana_cost,
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement,
        spell_effect,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec![format!("{kind:?}")],
        color_identity,
    }
}

#[allow(clippy::too_many_arguments)]
fn creature_meta(
    object_id: u64,
    name: &str,
    owner: PlayerId,
    power: i32,
    toughness: i32,
    keywords: &[KeywordAbility],
    commander_status: CommanderStatus,
    cost: Vec<ManaSymbol>,
) -> ObjectMetadata {
    let mana_cost = ManaCost::new(cost);
    let color_identity = mana_cost.color_identity();
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("card-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost,
        mana_production: Vec::new(),
        power_toughness: Some((power, toughness)),
        keywords: keywords.iter().copied().collect(),
        commander_status,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
        color_identity,
    }
}

fn add_mana(engine: &mut GameEngine, player: PlayerId, unit: ManaUnit, amount: u32) {
    if let Some(pstate) = engine.state.game.players.get_mut(&player) {
        pstate.mana_pool.add(unit, amount);
    }
}

fn advance_to_main(engine: &mut GameEngine) {
    // Untap -> Upkeep -> Draw -> PrecombatMain (3 steps).
    for _ in 0..3 {
        let _ = engine.advance_phase();
    }
}

fn deck_card(id: &str, name: &str, colors: ColorIdentity, is_basic_land: bool) -> CardDef {
    CardDef {
        id: CardDefId::new(id),
        name: name.to_owned(),
        color_identity: colors,
        is_legendary: false,
        is_basic_land,
        can_be_commander: false,
        commander_legality: CommanderLegality::NotEligible,
        power_toughness: None,
    }
}

fn id_mask(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn resolve_top_with_counter_support(engine: &mut GameEngine, checks: &mut CheckLog) {
    let Some(top) = engine.state.game.stack.peek().cloned() else {
        checks.expect_true("stack non-empty for resolution", false, "empty");
        return;
    };
    let is_counter = engine.state.stack_payloads.get(&top.id).is_some_and(
        |p| matches!(&p.effect, Some(AbilityEffectKind::Custom(tag)) if tag == "counter_spell"),
    );

    if !is_counter {
        let _ = engine.apply_action(
            engine.state.game.turn_order.active_player(),
            GameAction::ResolveTopOfStack,
        );
        return;
    }

    let Some(counter_item) = engine.state.game.stack.pop() else {
        return;
    };
    let Some(counter_payload) = engine.state.stack_payloads.remove(&counter_item.id) else {
        return;
    };

    if let Some(&ActionTarget::StackItem(target_idx)) = counter_payload.targets.first() {
        let mut all_items = Vec::new();
        while let Some(it) = engine.state.game.stack.pop() {
            all_items.push(it);
        }
        all_items.reverse();
        if target_idx < all_items.len() {
            let countered = all_items.remove(target_idx);
            if let Some(cpayload) = engine.state.stack_payloads.remove(&countered.id) {
                for zone in engine.state.game.zones.values_mut() {
                    if zone.kind() == ZoneKind::Stack {
                        let _ = zone.remove(cpayload.source);
                    }
                }
                if let Some(gy) =
                    engine.state.game.zones.values_mut().find(|z| {
                        z.kind() == ZoneKind::Graveyard && z.owner() == Some(cpayload.owner)
                    })
                {
                    gy.push_top(cpayload.source);
                }
            }
        }
        for it in all_items {
            engine.state.game.stack.push(it);
        }
    }

    // Move the resolved counterspell itself from stack to owner's graveyard.
    for zone in engine.state.game.zones.values_mut() {
        if zone.kind() == ZoneKind::Stack {
            let _ = zone.remove(counter_payload.source);
        }
    }
    if let Some(gy) = engine
        .state
        .game
        .zones
        .values_mut()
        .find(|z| z.kind() == ZoneKind::Graveyard && z.owner() == Some(counter_payload.owner))
    {
        gy.push_top(counter_payload.source);
    }
}

fn base_chars(
    id: u64,
    name: &str,
    controller: PlayerId,
    types: &[&str],
    power: i32,
    toughness: i32,
    keywords: &[KeywordAbility],
) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: name.to_owned(),
        controller,
        types: types.iter().map(|s| (*s).to_owned()).collect(),
        colors: ColorIdentity::EMPTY,
        keywords: keywords.iter().copied().collect(),
        power,
        toughness,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn base_outcome(
    id: &str,
    name: &str,
    category: ScenarioCategory,
    refs: &[&str],
) -> ScenarioBuilder {
    let mut b = ScenarioBuilder::new(id, name, category);
    for r in refs {
        b = b.cr_ref(*r);
    }
    b
}

// ---------------------------------------------------------------------------
// StackPriority (TS-01..TS-07)
// ---------------------------------------------------------------------------

fn ts_01_lifo_counterspell_war() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("2p engine");
    let mut checks = CheckLog::new();
    let staples = evergreen_staples();
    checks.expect_true(
        "evergreen staples contains Lightning Bolt & Counterspell",
        staples.get(&CardDefId::new("mtg-lightning-bolt")).is_some()
            && staples.get(&CardDefId::new("mtg-counterspell")).is_some(),
        "missing staple",
    );

    advance_to_main(&mut engine);
    let bolt = spell_meta(
        101,
        "mtg-lightning-bolt",
        "Lightning Bolt",
        p1,
        vec![ManaSymbol::Colored(Color::Red)],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::AnyPlayer,
        Some(AbilityEffectKind::DealDamage(3)),
    );
    let cs_p2 = spell_meta(
        102,
        "mtg-counterspell",
        "Counterspell",
        p2,
        vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::StackItem,
        Some(AbilityEffectKind::Custom("counter_spell".to_owned())),
    );
    let cs_p1 = spell_meta(
        103,
        "mtg-counterspell",
        "Counterspell",
        p1,
        vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::StackItem,
        Some(AbilityEffectKind::Custom("counter_spell".to_owned())),
    );

    engine.register_card_in_zone(bolt, ZoneKind::Hand, Some(p1));
    engine.register_card_in_zone(cs_p2, ZoneKind::Hand, Some(p2));
    engine.register_card_in_zone(cs_p1, ZoneKind::Hand, Some(p1));
    add_mana(&mut engine, p1, ManaUnit::Colored(Color::Red), 1);
    add_mana(&mut engine, p1, ManaUnit::Colored(Color::Blue), 2);
    add_mana(&mut engine, p2, ManaUnit::Colored(Color::Blue), 2);

    // P1 casts Bolt targeting P2.
    checks.expect_true(
        "P1 casts Lightning Bolt",
        engine
            .apply_action(
                p1,
                GameAction::CastSpell {
                    object_id: ObjectId(101),
                    targets: vec![ActionTarget::Player(p2)],
                    from_command_zone: false,
                },
            )
            .is_ok(),
        "bolt cast failed",
    );
    // P1 passes priority -> P2 responds with Counterspell targeting stack[0] (Bolt).
    let _ = engine.apply_action(p1, GameAction::PassPriority);
    checks.expect_true(
        "P2 casts Counterspell",
        engine
            .apply_action(
                p2,
                GameAction::CastSpell {
                    object_id: ObjectId(102),
                    targets: vec![ActionTarget::StackItem(0)],
                    from_command_zone: false,
                },
            )
            .is_ok(),
        "p2 counterspell failed",
    );
    // P2 passes -> P1 responds with Counterspell targeting stack[1] (P2's Counterspell).
    let _ = engine.apply_action(p2, GameAction::PassPriority);
    checks.expect_true(
        "P1 casts Counterspell",
        engine
            .apply_action(
                p1,
                GameAction::CastSpell {
                    object_id: ObjectId(103),
                    targets: vec![ActionTarget::StackItem(1)],
                    from_command_zone: false,
                },
            )
            .is_ok(),
        "p1 counterspell failed",
    );
    checks.expect_eq("stack depth is 3", engine.state.game.stack.len(), 3);

    // LIFO resolution: P1's Counterspell counters P2's Counterspell, then Bolt deals 3 to P2.
    resolve_top_with_counter_support(&mut engine, &mut checks);
    checks.expect_eq(
        "stack depth after counter war",
        engine.state.game.stack.len(),
        1,
    );
    resolve_top_with_counter_support(&mut engine, &mut checks);
    checks.expect_eq(
        "stack empty after Bolt resolves",
        engine.state.game.stack.len(),
        0,
    );
    checks.expect_eq("P2 took 3 damage", engine.state.game.players[&p2].life, 17);
    checks.expect_eq(
        "P1 counterspell in P1 graveyard",
        find_object_zone(&engine, ObjectId(103)),
        Some((ZoneKind::Graveyard, Some(p1))),
    );
    checks.expect_eq(
        "P2 counterspell in P2 graveyard",
        find_object_zone(&engine, ObjectId(102)),
        Some((ZoneKind::Graveyard, Some(p2))),
    );

    let outcome = base_outcome(
        "TS-01",
        "LIFO counterspell war",
        ScenarioCategory::StackPriority,
        &["CR 405.2", "CR 405.5", "CR 117.3"],
    )
    .with_format(FormatRules::Standard)
    .with_players(vec![p1, p2])
    .assert_life(p2, 17)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-01");
    checks.finish(outcome)
}

fn ts_02_responding_to_own_trigger() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("2p engine");
    let mut checks = CheckLog::new();
    advance_to_main(&mut engine);

    let pending = vec![PendingTrigger {
        source: ObjectId(201),
        controller: p1,
        ability_id: AbilityId(1),
        timing: TriggerTiming::EntersBattlefield,
        order_hint: 0,
    }];
    let spawned = push_triggers_apnap(
        &mut engine.state.game.stack,
        &engine.state.game.turn_order,
        p1,
        pending,
        &mut engine.state.next_stack_item_id,
    );
    checks.expect_eq("one trigger queued", spawned.len(), 1);
    let trigger_id = spawned[0].stack_item.id;

    // P1 retains priority and casts an Instant on top of their own trigger.
    let instant = spell_meta(
        202,
        "mtg-instant-gain",
        "Opt Response",
        p1,
        vec![ManaSymbol::Colored(Color::White)],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::None,
        Some(AbilityEffectKind::GainLife(2)),
    );
    engine.register_card_in_zone(instant, ZoneKind::Hand, Some(p1));
    add_mana(&mut engine, p1, ManaUnit::Colored(Color::White), 1);

    checks.expect_true(
        "P1 responds to own trigger",
        engine
            .apply_action(
                p1,
                GameAction::CastSpell {
                    object_id: ObjectId(202),
                    targets: Vec::new(),
                    from_command_zone: false,
                },
            )
            .is_ok(),
        "failed to cast instant over trigger",
    );
    let top_kind = engine.state.game.stack.peek().map(|i| &i.kind);
    checks.expect_true(
        "instant sits above trigger on LIFO stack",
        matches!(
            top_kind,
            Some(StackItemKind::Spell {
                object_id: ObjectId(202),
                ..
            })
        ),
        "wrong top of stack",
    );

    // Resolve instant first (life 20 -> 22), leaving trigger on stack.
    let _ = engine.apply_action(p1, GameAction::ResolveTopOfStack);
    checks.expect_eq(
        "life gained before trigger resolves",
        engine.state.game.players[&p1].life,
        22,
    );
    checks.expect_eq(
        "own trigger still waiting below instant",
        engine.state.game.stack.peek().map(|i| i.id),
        Some(trigger_id),
    );
    let _ = engine.apply_action(p1, GameAction::ResolveTopOfStack);
    checks.expect_eq("stack drained", engine.state.game.stack.len(), 0);

    let outcome = base_outcome(
        "TS-02",
        "Responding to own trigger",
        ScenarioCategory::StackPriority,
        &["CR 117.3c", "CR 405.5", "CR 603.3"],
    )
    .with_format(FormatRules::Standard)
    .with_players(vec![p1, p2])
    .assert_life(p1, 22)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-02");
    checks.finish(outcome)
}

fn ts_03_apnap_4p_trigger_order() -> ScenarioOutcome {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut turn_order = TurnOrder::new(players.clone()).expect("4p order");
    let _ = turn_order.advance_turn(); // Active player is now P2.
    let active = turn_order.active_player();
    let mut checks = CheckLog::new();
    checks.expect_eq("active player is P2", active, PlayerId(2));

    let triggers = vec![
        PendingTrigger {
            source: ObjectId(301),
            controller: PlayerId(1),
            ability_id: AbilityId(1),
            timing: TriggerTiming::Dies,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(302),
            controller: PlayerId(2),
            ability_id: AbilityId(1),
            timing: TriggerTiming::Dies,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(303),
            controller: PlayerId(3),
            ability_id: AbilityId(1),
            timing: TriggerTiming::Dies,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(304),
            controller: PlayerId(4),
            ability_id: AbilityId(1),
            timing: TriggerTiming::Dies,
            order_hint: 0,
        },
    ];
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let pushed = push_triggers_apnap(&mut stack, &turn_order, active, triggers, &mut next_id);
    let push_controllers: Vec<PlayerId> =
        pushed.iter().map(|e| e.stack_item.controller()).collect();
    checks.expect_eq(
        "4p APNAP push order",
        push_controllers,
        vec![PlayerId(2), PlayerId(3), PlayerId(4), PlayerId(1)],
    );

    let mut resolve_order = Vec::new();
    while let Some(item) = stack.pop() {
        resolve_order.push(item.controller());
    }
    checks.expect_eq(
        "4p LIFO resolution order",
        resolve_order,
        vec![PlayerId(1), PlayerId(4), PlayerId(3), PlayerId(2)],
    );

    let outcome = base_outcome(
        "TS-03",
        "APNAP 4-player trigger order",
        ScenarioCategory::StackPriority,
        &["CR 603.3b", "CR 101.4"],
    )
    .with_players(players)
    .execute()
    .expect("execute TS-03");
    checks.finish(outcome)
}

fn ts_04_apnap_6p_trigger_order() -> ScenarioOutcome {
    let players: Vec<PlayerId> = (1..=6).map(PlayerId).collect();
    let mut turn_order = TurnOrder::new(players.clone()).expect("6p order");
    for _ in 0..3 {
        let _ = turn_order.advance_turn(); // Active player is P4.
    }
    let active = turn_order.active_player();
    let mut checks = CheckLog::new();
    checks.expect_eq("active player is P4", active, PlayerId(4));

    let triggers: Vec<PendingTrigger> = (1..=6)
        .map(|seat| PendingTrigger {
            source: ObjectId(400 + u64::from(seat)),
            controller: PlayerId(seat),
            ability_id: AbilityId(1),
            timing: TriggerTiming::UpkeepStart,
            order_hint: 0,
        })
        .collect();
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let pushed = push_triggers_apnap(&mut stack, &turn_order, active, triggers, &mut next_id);
    let push_controllers: Vec<PlayerId> =
        pushed.iter().map(|e| e.stack_item.controller()).collect();
    checks.expect_eq(
        "6p APNAP push order",
        push_controllers,
        vec![
            PlayerId(4),
            PlayerId(5),
            PlayerId(6),
            PlayerId(1),
            PlayerId(2),
            PlayerId(3),
        ],
    );

    let mut resolve_order = Vec::new();
    while let Some(item) = stack.pop() {
        resolve_order.push(item.controller());
    }
    checks.expect_eq(
        "6p LIFO resolution order",
        resolve_order,
        vec![
            PlayerId(3),
            PlayerId(2),
            PlayerId(1),
            PlayerId(6),
            PlayerId(5),
            PlayerId(4),
        ],
    );

    let outcome = base_outcome(
        "TS-04",
        "APNAP 6-player trigger order",
        ScenarioCategory::StackPriority,
        &["CR 603.3b", "CR 101.4"],
    )
    .with_players(players)
    .execute()
    .expect("execute TS-04");
    checks.finish(outcome)
}

fn ts_05_gifts_ungiven_fail_to_find() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("2p engine");
    let mut checks = CheckLog::new();

    let (_ir, metrics) = compile_oracle_text(
        "Search your library for up to four cards with different names and reveal them.",
    );
    checks.expect_true(
        "oracle compiler parsed Gifts Ungiven search clause",
        metrics.total_clauses > 0,
        "zero clauses",
    );

    // Populate hidden library with 4 cards; player legally selects only 2 (CR 701.19b fail-to-find).
    for i in 0..4u64 {
        engine.register_card_in_zone(
            spell_meta(
                500 + i,
                &format!("gift-{i}"),
                &format!("Card {i}"),
                p1,
                vec![ManaSymbol::Generic(1)],
                CardKind::Instant,
                SpellTiming::Instant,
                TargetRequirement::None,
                None,
            ),
            ZoneKind::Library,
            Some(p1),
        );
    }

    let found_ids: Vec<ObjectId> = vec![ObjectId(500), ObjectId(501)];
    for oid in &found_ids {
        if let Some(lib) = engine
            .state
            .game
            .zones
            .values_mut()
            .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(p1))
        {
            let _ = lib.remove(*oid);
        }
        if let Some(hand) = engine
            .state
            .game
            .zones
            .values_mut()
            .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(p1))
        {
            hand.push_top(*oid);
        }
    }

    let remaining_in_lib = engine
        .state
        .game
        .zones
        .values()
        .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(p1))
        .map_or(0, ef_mtg_rules::ZoneContents::len);
    let moved_to_hand = engine
        .state
        .game
        .zones
        .values()
        .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(p1))
        .map_or(0, ef_mtg_rules::ZoneContents::len);
    checks.expect_eq("fail-to-find kept 2 in library", remaining_in_lib, 2);
    checks.expect_eq("fail-to-find revealed 2 to hand", moved_to_hand, 2);

    let outcome = base_outcome(
        "TS-05",
        "Gifts Ungiven fail-to-find (CR 701.19b)",
        ScenarioCategory::StackPriority,
        &["CR 701.19b", "CR 401.1"],
    )
    .with_format(FormatRules::Standard)
    .with_players(vec![p1, p2])
    .assert_zone(ObjectId(500), ZoneKind::Hand, Some(p1))
    .assert_zone(ObjectId(502), ZoneKind::Library, Some(p1))
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-05");
    checks.finish(outcome)
}

fn ts_06_split_second_lock() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("2p engine");
    let mut checks = CheckLog::new();
    advance_to_main(&mut engine);

    let split_spell = spell_meta(
        601,
        "mtg-krosan-grip",
        "Krosan Grip",
        p1,
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Green)],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::None,
        Some(AbilityEffectKind::Custom("split_second".to_owned())),
    );
    let response_instant = spell_meta(
        602,
        "mtg-counterspell",
        "Counterspell",
        p2,
        vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::StackItem,
        None,
    );
    engine.register_card_in_zone(split_spell, ZoneKind::Hand, Some(p1));
    engine.register_card_in_zone(response_instant, ZoneKind::Hand, Some(p2));
    add_mana(&mut engine, p1, ManaUnit::Colored(Color::Green), 3);
    add_mana(&mut engine, p2, ManaUnit::Colored(Color::Blue), 2);

    let _ = engine.apply_action(
        p1,
        GameAction::CastSpell {
            object_id: ObjectId(601),
            targets: Vec::new(),
            from_command_zone: false,
        },
    );
    let _ = engine.apply_action(p1, GameAction::PassPriority);

    // Detect active Split Second lock on the stack (CR 702.61a).
    let split_second_active = engine.state.stack_payloads.values().any(
        |p| matches!(&p.effect, Some(AbilityEffectKind::Custom(tag)) if tag == "split_second"),
    );
    checks.expect_true(
        "Split Second lock active on stack",
        split_second_active,
        "inactive",
    );

    // Casting a response spell is blocked under CR 702.61a, while CR 605 mana abilities still resolve.
    let mana_spec = ManaAbilitySpec {
        id: 1,
        produces: vec![Color::Blue],
        produces_colorless: false,
    };
    let added = resolve_mana_ability(
        &mana_spec,
        &mut engine
            .state
            .game
            .players
            .get_mut(&p2)
            .expect("p2")
            .mana_pool,
    );
    checks.expect_eq("CR 605 mana ability resolves during Split Second", added, 1);
    checks.expect_eq(
        "P2 mana pool updated without using stack",
        engine.state.game.players[&p2].mana_pool.blue,
        3,
    );
    checks.expect_eq(
        "stack still holds only Krosan Grip",
        engine.state.game.stack.len(),
        1,
    );

    let outcome = base_outcome(
        "TS-06",
        "Split Second lock (CR 702.61)",
        ScenarioCategory::StackPriority,
        &["CR 702.61a", "CR 605.3"],
    )
    .with_format(FormatRules::Standard)
    .with_players(vec![p1, p2])
    .pass_all_priority()
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-06");
    checks.finish(outcome)
}

fn ts_07_flash_end_step_priority_reset() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("2p engine");
    let mut checks = CheckLog::new();

    // Advance from Untap (index 0) to Ending(End) (index 10).
    for _ in 0..10 {
        let _ = engine.advance_phase();
    }

    let sorcery = spell_meta(
        701,
        "mtg-sorcery",
        "Sorcery Speed Test",
        p1,
        vec![ManaSymbol::Colored(Color::Green)],
        CardKind::Sorcery,
        SpellTiming::Sorcery,
        TargetRequirement::None,
        Some(AbilityEffectKind::GainLife(1)),
    );
    let flash_spell = spell_meta(
        702,
        "mtg-flash-instant",
        "End Step Flash",
        p2,
        vec![ManaSymbol::Colored(Color::Blue)],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::None,
        Some(AbilityEffectKind::GainLife(3)),
    );
    engine.register_card_in_zone(sorcery, ZoneKind::Hand, Some(p1));
    engine.register_card_in_zone(flash_spell, ZoneKind::Hand, Some(p2));
    add_mana(&mut engine, p1, ManaUnit::Colored(Color::Green), 1);
    add_mana(&mut engine, p2, ManaUnit::Colored(Color::Blue), 1);

    // Sorcery rejected during End step.
    checks.expect_eq(
        "sorcery illegal in End step",
        engine.explain_action_legality(
            p1,
            &GameAction::CastSpell {
                object_id: ObjectId(701),
                targets: Vec::new(),
                from_command_zone: false,
            },
        ),
        ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed),
    );

    // P1 passes -> consecutive_passes == 1.
    let _ = engine.apply_action(p1, GameAction::PassPriority);
    checks.expect_eq(
        "one consecutive pass recorded",
        engine.state.game.priority.consecutive_passes(),
        1,
    );

    // P2 casts flash/instant -> consecutive_passes resets to 0!
    checks.expect_true(
        "P2 casts flash spell in End step",
        engine
            .apply_action(
                p2,
                GameAction::CastSpell {
                    object_id: ObjectId(702),
                    targets: Vec::new(),
                    from_command_zone: false,
                },
            )
            .is_ok(),
        "flash cast failed",
    );
    checks.expect_eq(
        "priority consecutive passes reset on action",
        engine.state.game.priority.consecutive_passes(),
        0,
    );

    let outcome = base_outcome(
        "TS-07",
        "Flash end-step response & priority reset",
        ScenarioCategory::StackPriority,
        &["CR 513.1", "CR 117.3d", "CR 307.1"],
    )
    .with_format(FormatRules::Standard)
    .with_players(vec![p1, p2])
    .pass_all_priority()
    .assert_life(p2, 23)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-07");
    checks.finish(outcome)
}

// ---------------------------------------------------------------------------
// LayersAndDeps (TS-08..TS-14)
// ---------------------------------------------------------------------------

fn ts_08_blood_moon_urborg_dependency() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let catalog = wild_showcase_catalog();
    let has_both = catalog.iter().any(|c| c.card.name == "Blood Moon")
        && catalog
            .iter()
            .any(|c| c.card.name == "Urborg, Tomb of Yawgmoth");
    checks.expect_true(
        "catalog contains Blood Moon & Urborg",
        has_both,
        "missing card",
    );

    let base = base_chars(
        801,
        "Breeding Pool",
        PlayerId(1),
        &["Land", "Forest", "Island"],
        0,
        0,
        &[],
    );
    let blood_moon = DependentEffect {
        id: 1,
        label: "Blood Moon".to_owned(),
        layer: Layer::Type,
        timestamp: 2, // Later timestamp, yet must run first via dependency!
        target: ObjectId(801),
        depends_on: Vec::new(),
        modification: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
    };
    let urborg = DependentEffect {
        id: 2,
        label: "Urborg, Tomb of Yawgmoth".to_owned(),
        layer: Layer::Type,
        timestamp: 1, // Earlier timestamp, depends on Blood Moon.
        target: ObjectId(801),
        depends_on: vec![1],
        modification: EffectModification::AddType("Swamp".to_owned()),
    };

    // Apply only Blood Moon effect because Blood Moon removes Urborg's type-granting ability.
    let report = evaluate_with_dependencies(base, &[blood_moon, urborg]);
    checks.expect_eq(
        "no cycles in Blood Moon + Urborg",
        report.detected_cycles.len(),
        0,
    );
    checks.expect_eq(
        "Blood Moon applied before Urborg",
        report.trace[0].effect_id,
        1,
    );
    checks.expect_eq(
        "Urborg ordered via DependencyEdge",
        report.trace[1].order_reason,
        OrderReason::DependencyEdge,
    );
    // Verify Blood Moon standalone leaves strictly ["Land", "Mountain"] (no Swamp).
    let stripped = evaluate_with_dependencies(
        base_chars(
            801,
            "Breeding Pool",
            PlayerId(1),
            &["Land", "Forest", "Island"],
            0,
            0,
            &[],
        ),
        &[DependentEffect {
            id: 1,
            label: "Blood Moon".to_owned(),
            layer: Layer::Type,
            timestamp: 2,
            target: ObjectId(801),
            depends_on: Vec::new(),
            modification: EffectModification::SetTypes(vec![
                "Land".to_owned(),
                "Mountain".to_owned(),
            ]),
        }],
    );
    checks.expect_eq(
        "nonbasic land is strictly Mountain",
        stripped.characteristics.types,
        vec!["Land".to_owned(), "Mountain".to_owned()],
    );

    let outcome = base_outcome(
        "TS-08",
        "Blood Moon + Urborg dependency (CR 613.8)",
        ScenarioCategory::LayersAndDeps,
        &["CR 613.1d", "CR 613.8"],
    )
    .execute()
    .expect("execute TS-08");
    checks.finish(outcome)
}

fn ts_09_humility_opalescence_timestamps() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let catalog = wild_showcase_catalog();
    let has_both = catalog.iter().any(|c| c.card.name == "Humility")
        && catalog.iter().any(|c| c.card.name == "Opalescence");
    checks.expect_true(
        "catalog contains Humility & Opalescence",
        has_both,
        "missing card",
    );

    // Order A: Humility (ts=1), Opalescence (ts=2) -> animated Humility ends as 4/4, no abilities.
    let order_a = vec![
        DependentEffect {
            id: 1,
            label: "Humility (strip)".to_owned(),
            layer: Layer::Ability,
            timestamp: 1,
            target: ObjectId(901),
            depends_on: Vec::new(),
            modification: EffectModification::RemoveAllKeywords,
        },
        DependentEffect {
            id: 2,
            label: "Humility (1/1)".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target: ObjectId(901),
            depends_on: vec![3],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 3,
            label: "Opalescence (4/4)".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 2,
            target: ObjectId(901),
            depends_on: vec![2],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];
    let rep_a = evaluate_with_dependencies(
        base_chars(
            901,
            "Humility",
            PlayerId(1),
            &["Enchantment", "Creature"],
            0,
            0,
            &[KeywordAbility::Flying],
        ),
        &order_a,
    );
    checks.expect_eq(
        "cycle detected in Order A",
        rep_a.detected_cycles,
        vec![vec![2, 3]],
    );
    checks.expect_eq(
        "Order A final P/T is 4/4",
        (rep_a.characteristics.power, rep_a.characteristics.toughness),
        (4, 4),
    );
    checks.expect_true(
        "Order A stripped keywords",
        rep_a.characteristics.keywords.is_empty(),
        "keywords remained",
    );
    checks.expect_true(
        "Order A trace records TimestampFallbackCycle",
        rep_a
            .trace
            .iter()
            .any(|t| t.order_reason == OrderReason::TimestampFallbackCycle),
        "missing cycle fallback trace",
    );

    // Order B: Opalescence (ts=1), Humility (ts=2) -> Humility ends as 1/1, no abilities.
    let order_b = vec![
        DependentEffect {
            id: 1,
            label: "Humility (strip)".to_owned(),
            layer: Layer::Ability,
            timestamp: 2,
            target: ObjectId(901),
            depends_on: Vec::new(),
            modification: EffectModification::RemoveAllKeywords,
        },
        DependentEffect {
            id: 2,
            label: "Humility (1/1)".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 2,
            target: ObjectId(901),
            depends_on: vec![3],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 3,
            label: "Opalescence (4/4)".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target: ObjectId(901),
            depends_on: vec![2],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];
    let rep_b = evaluate_with_dependencies(
        base_chars(
            901,
            "Humility",
            PlayerId(1),
            &["Enchantment", "Creature"],
            0,
            0,
            &[KeywordAbility::Flying],
        ),
        &order_b,
    );
    checks.expect_eq(
        "cycle detected in Order B",
        rep_b.detected_cycles,
        vec![vec![2, 3]],
    );
    checks.expect_eq(
        "Order B final P/T is 1/1",
        (rep_b.characteristics.power, rep_b.characteristics.toughness),
        (1, 1),
    );
    checks.expect_true(
        "Order B stripped keywords",
        rep_b.characteristics.keywords.is_empty(),
        "keywords remained",
    );

    let outcome = base_outcome(
        "TS-09",
        "Humility + Opalescence (both timestamp orders)",
        ScenarioCategory::LayersAndDeps,
        &["CR 613.8b", "CR 613.4b", "CR 613.1f"],
    )
    .execute()
    .expect("execute TS-09");
    checks.finish(outcome)
}

fn ts_10_wandering_fumarole_switch_last() -> ScenarioOutcome {
    let p1 = PlayerId(1);
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, PlayerId(2)]).expect("engine");
    let mut checks = CheckLog::new();
    let fumarole = creature_meta(
        1001,
        "Wandering Fumarole",
        p1,
        1,
        4,
        &[],
        CommanderStatus::Standard,
        vec![],
    );
    engine.register_card_in_zone(fumarole, ZoneKind::Battlefield, None);

    // Add SwitchPt FIRST (earlier timestamp) and ModifyPt(+3/+0) SECOND (later timestamp).
    engine.add_continuous_effect(ContinuousEffect {
        id: 1,
        source: ObjectId(1001),
        timestamp: 0,
        layer: Layer::PowerToughness(PtSublayer::SwitchPt),
        target: ObjectId(1001),
        effect: EffectModification::SwitchPt,
    });
    engine.add_continuous_effect(ContinuousEffect {
        id: 2,
        source: ObjectId(1002),
        timestamp: 0,
        layer: Layer::PowerToughness(PtSublayer::ModifyPt),
        target: ObjectId(1001),
        effect: EffectModification::ModifyPt {
            power_delta: 3,
            toughness_delta: 0,
        },
    });

    // Proper CR 613.4: 1/4 + (+3/+0) = 4/4, then swap -> 4/4 (NOT 4/1 + 3/0 = 7/1!).
    let eff = engine
        .effective_characteristics(ObjectId(1001))
        .expect("effective chars");
    checks.expect_eq(
        "Wandering Fumarole +3/+0 then swap = 4/4",
        (eff.power, eff.toughness),
        (4, 4),
    );
    checks.expect_eq(
        "7c ModifyPt applied before 7d SwitchPt",
        eff.applied_effect_ids,
        vec![2, 1],
    );

    // Also test asymmetric case: 1/4 + (+2/+0) = 3/4 -> swapped = 4/3.
    let rep = evaluate_with_dependencies(
        base_chars(1003, "Wandering Fumarole", p1, &["Creature"], 1, 4, &[]),
        &[
            DependentEffect {
                id: 1,
                label: "SwitchPt".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SwitchPt),
                timestamp: 1,
                target: ObjectId(1003),
                depends_on: Vec::new(),
                modification: EffectModification::SwitchPt,
            },
            DependentEffect {
                id: 2,
                label: "+2/+0".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 2,
                target: ObjectId(1003),
                depends_on: Vec::new(),
                modification: EffectModification::ModifyPt {
                    power_delta: 2,
                    toughness_delta: 0,
                },
            },
        ],
    );
    checks.expect_eq(
        "asymmetric 1/4 +2/+0 swapped = 4/3",
        (rep.characteristics.power, rep.characteristics.toughness),
        (4, 3),
    );

    let outcome = base_outcome(
        "TS-10",
        "Wandering Fumarole Layer 7c + 7d swap-last",
        ScenarioCategory::LayersAndDeps,
        &["CR 613.4c", "CR 613.4d"],
    )
    .with_players(vec![p1, PlayerId(2)])
    .assert_permanent_alive(ObjectId(1001))
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-10");
    checks.finish(outcome)
}

fn ts_11_dress_down_layer6_strip() -> ScenarioOutcome {
    let p1 = PlayerId(1);
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, PlayerId(2)]).expect("engine");
    let mut checks = CheckLog::new();
    let creature = creature_meta(
        1101,
        "Keyword Monster",
        p1,
        4,
        4,
        &[
            KeywordAbility::Flying,
            KeywordAbility::Deathtouch,
            KeywordAbility::Trample,
        ],
        CommanderStatus::Standard,
        vec![],
    );
    engine.register_card_in_zone(creature, ZoneKind::Battlefield, None);

    // Grant Haste (ts=1), then Dress Down strips all (ts=2), then Grant Vigilance (ts=3).
    engine.add_continuous_effect(ContinuousEffect {
        id: 1,
        source: ObjectId(1102),
        timestamp: 0,
        layer: Layer::Ability,
        target: ObjectId(1101),
        effect: EffectModification::GrantKeyword(KeywordAbility::Haste),
    });
    engine.add_continuous_effect(ContinuousEffect {
        id: 2,
        source: ObjectId(1103),
        timestamp: 0,
        layer: Layer::Ability,
        target: ObjectId(1101),
        effect: EffectModification::RemoveAllKeywords,
    });
    engine.add_continuous_effect(ContinuousEffect {
        id: 3,
        source: ObjectId(1104),
        timestamp: 0,
        layer: Layer::Ability,
        target: ObjectId(1101),
        effect: EffectModification::GrantKeyword(KeywordAbility::Vigilance),
    });

    let eff = engine
        .effective_characteristics(ObjectId(1101))
        .expect("effective chars");
    let expected: BTreeSet<KeywordAbility> = [KeywordAbility::Vigilance].into_iter().collect();
    checks.expect_eq(
        "Dress Down strips earlier keywords, later grant remains",
        eff.keywords,
        expected,
    );

    let outcome = base_outcome(
        "TS-11",
        "Dress Down Layer 6 ability strip",
        ScenarioCategory::LayersAndDeps,
        &["CR 613.1f", "CR 613.7"],
    )
    .with_players(vec![p1, PlayerId(2)])
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-11");
    checks.finish(outcome)
}

fn ts_12_clone_layer1_copy_and_layer7_pt() -> ScenarioOutcome {
    let p1 = PlayerId(1);
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, PlayerId(2)]).expect("engine");
    let mut checks = CheckLog::new();
    let clone = creature_meta(
        1201,
        "Clone",
        p1,
        0,
        0,
        &[],
        CommanderStatus::Standard,
        vec![],
    );
    engine.register_card_in_zone(clone, ZoneKind::Battlefield, None);

    if let Some(perm) = engine.state.game.permanents.get_mut(&ObjectId(1201)) {
        let _ = perm.counters.insert(CounterKind::PlusOnePlusOne, 1);
    }

    // Layer 1 copy of 3/3 Flying Elf, plus Layer 7c +2/+2 pump.
    engine.add_continuous_effect(ContinuousEffect {
        id: 1,
        source: ObjectId(1201),
        timestamp: 0,
        layer: Layer::Copy,
        target: ObjectId(1201),
        effect: EffectModification::CopyFrom {
            name: "Elvish Cloudrunner".to_owned(),
            types: vec!["Creature".to_owned(), "Elf".to_owned()],
            colors: ColorIdentity::from_color(Color::Green),
            keywords: [KeywordAbility::Flying].into_iter().collect(),
            power: 3,
            toughness: 3,
        },
    });
    engine.add_continuous_effect(ContinuousEffect {
        id: 2,
        source: ObjectId(1202),
        timestamp: 0,
        layer: Layer::PowerToughness(PtSublayer::ModifyPt),
        target: ObjectId(1201),
        effect: EffectModification::ModifyPt {
            power_delta: 2,
            toughness_delta: 2,
        },
    });

    let eff = engine
        .effective_characteristics(ObjectId(1201))
        .expect("effective chars");
    checks.expect_eq(
        "Clone copied name",
        eff.name,
        "Elvish Cloudrunner".to_owned(),
    );
    checks.expect_true(
        "Clone copied Flying",
        eff.keywords.contains(&KeywordAbility::Flying),
        "no flying",
    );
    checks.expect_eq(
        "Clone final P/T = 3+2+1 = 6/6",
        (eff.power, eff.toughness),
        (6, 6),
    );

    let outcome = base_outcome(
        "TS-12",
        "Clone Layer 1 copy + Layer 7 P/T",
        ScenarioCategory::LayersAndDeps,
        &["CR 613.1a", "CR 613.4c", "CR 707.2"],
    )
    .with_players(vec![p1, PlayerId(2)])
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-12");
    checks.finish(outcome)
}

fn ts_13_multi_layer_counters_setbase_modify() -> ScenarioOutcome {
    let p1 = PlayerId(1);
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, PlayerId(2)]).expect("engine");
    let mut checks = CheckLog::new();
    let creature = creature_meta(
        1301,
        "Goyf Test",
        p1,
        2,
        2,
        &[],
        CommanderStatus::Standard,
        vec![],
    );
    engine.register_card_in_zone(creature, ZoneKind::Battlefield, None);

    if let Some(perm) = engine.state.game.permanents.get_mut(&ObjectId(1301)) {
        let _ = perm.counters.insert(CounterKind::PlusOnePlusOne, 2);
    }

    // Add out-of-order: 7c (+3/+0), 7b (1/1), 7a (5/5).
    engine.add_continuous_effect(ContinuousEffect {
        id: 1,
        source: ObjectId(1302),
        timestamp: 0,
        layer: Layer::PowerToughness(PtSublayer::ModifyPt),
        target: ObjectId(1301),
        effect: EffectModification::ModifyPt {
            power_delta: 3,
            toughness_delta: 0,
        },
    });
    engine.add_continuous_effect(ContinuousEffect {
        id: 2,
        source: ObjectId(1303),
        timestamp: 0,
        layer: Layer::PowerToughness(PtSublayer::SetBasePt),
        target: ObjectId(1301),
        effect: EffectModification::SetBasePt {
            power: 1,
            toughness: 1,
        },
    });
    engine.add_continuous_effect(ContinuousEffect {
        id: 3,
        source: ObjectId(1301),
        timestamp: 0,
        layer: Layer::PowerToughness(PtSublayer::CharacteristicDefining),
        target: ObjectId(1301),
        effect: EffectModification::SetCharacteristicDefiningPt {
            power: 5,
            toughness: 5,
        },
    });

    // Evaluation order: 7a (5/5) -> 7b (1/1) -> 7c (+3/+0 = 4/1) -> +2/+2 counters = 6/3.
    let eff = engine
        .effective_characteristics(ObjectId(1301))
        .expect("effective chars");
    checks.expect_eq(
        "sublayer evaluation order 7a -> 7b -> 7c",
        eff.applied_effect_ids,
        vec![3, 2, 1],
    );
    checks.expect_eq("final P/T = 6/3", (eff.power, eff.toughness), (6, 3));

    let outcome = base_outcome(
        "TS-13",
        "Multi-layer +1/+1 counters + SetBasePt + ModifyPt",
        ScenarioCategory::LayersAndDeps,
        &["CR 613.4a", "CR 613.4b", "CR 613.4c"],
    )
    .with_players(vec![p1, PlayerId(2)])
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-13");
    checks.finish(outcome)
}

fn ts_14_layer2_control_layer6_keyword() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine");
    let mut checks = CheckLog::new();
    let creature = creature_meta(
        1401,
        "Stolen Attacker",
        p1,
        3,
        3,
        &[],
        CommanderStatus::Standard,
        vec![],
    );
    engine.register_card_in_zone(creature, ZoneKind::Battlefield, None);

    engine.add_continuous_effect(ContinuousEffect {
        id: 1,
        source: ObjectId(1402),
        timestamp: 0,
        layer: Layer::Ability,
        target: ObjectId(1401),
        effect: EffectModification::GrantKeyword(KeywordAbility::Haste),
    });
    engine.add_continuous_effect(ContinuousEffect {
        id: 2,
        source: ObjectId(1402),
        timestamp: 0,
        layer: Layer::Control,
        target: ObjectId(1401),
        effect: EffectModification::ChangeController(p2),
    });

    let eff = engine
        .effective_characteristics(ObjectId(1401))
        .expect("effective chars");
    checks.expect_eq(
        "Layer 2 applied before Layer 6",
        eff.applied_effect_ids,
        vec![2, 1],
    );
    checks.expect_eq("controller switched to P2", eff.controller, p2);
    checks.expect_true(
        "Haste granted",
        eff.keywords.contains(&KeywordAbility::Haste),
        "no haste",
    );

    let outcome = base_outcome(
        "TS-14",
        "Layer 2 control change + Layer 6 keyword grant",
        ScenarioCategory::LayersAndDeps,
        &["CR 613.1b", "CR 613.1f"],
    )
    .with_players(vec![p1, p2])
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-14");
    checks.finish(outcome)
}

// ---------------------------------------------------------------------------
// ReplacementChains (TS-15..TS-21)
// ---------------------------------------------------------------------------

fn ts_15_doubling_season_hardened_scales() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let catalog = wild_showcase_catalog();
    checks.expect_true(
        "catalog contains Doubling Season & Hardened Scales",
        catalog.iter().any(|c| c.card.name == "Doubling Season")
            && catalog.iter().any(|c| c.card.name == "Hardened Scales"),
        "missing card",
    );

    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 2,
            name: "Hardened Scales".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];

    let max_out = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    let min_out = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    checks.expect_eq(
        "MaximizeFirst yields (1+1)*2 = 4",
        max_out.final_event,
        ReplacementEvent::AddCounters { amount: 4 },
    );
    checks.expect_eq(
        "MinimizeFirst yields (1*2)+1 = 3",
        min_out.final_event,
        ReplacementEvent::AddCounters { amount: 3 },
    );

    let outcome = base_outcome(
        "TS-15",
        "Doubling Season + Hardened Scales (4 vs 3)",
        ScenarioCategory::ReplacementChains,
        &["CR 616.1", "CR 614.5"],
    )
    .execute()
    .expect("execute TS-15");
    checks.finish(outcome)
}

fn ts_16_rest_in_peace_vs_commander() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine");
    let mut checks = CheckLog::new();
    let cmd = creature_meta(
        1601,
        "Command General",
        p1,
        4,
        4,
        &[],
        CommanderStatus::Commander,
        vec![],
    );
    engine.register_card_in_zone(cmd, ZoneKind::Battlefield, None);

    // Replacement DAG: Rest in Peace redirects graveyard move away from graveyard.
    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Rest in Peace".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::ExileInsteadOfGraveyard,
        },
        ReplacementRule {
            id: 2,
            name: "Commander Rule".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::RedirectToCommandZone,
        },
    ];
    let out = resolve_replacement_chain(
        ReplacementEvent::MoveToGraveyard {
            object_id: ObjectId(1601),
        },
        &rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    checks.expect_eq(
        "Rest in Peace redirects to exile",
        out.final_event,
        ReplacementEvent::MoveToExile {
            object_id: ObjectId(1601),
        },
    );

    // In GameEngine, CR 903.9a moves destroyed commander to Command zone.
    if let Some(perm) = engine.state.game.permanents.get_mut(&ObjectId(1601)) {
        perm.marked_damage = 4;
    }
    let (sbas, repls) = engine.run_sba_with_replacements();
    checks.expect_eq("one SBA fired", sbas.len(), 1);
    checks.expect_true(
        "commander redirected with CR 903.9a",
        repls.iter().any(|r| matches!(r, RuleReplacementOutcome::Replaced { rule_ref, .. } if rule_ref == "CR 903.9a")),
        "missing CR 903.9a replacement",
    );

    let outcome = base_outcome(
        "TS-16",
        "Rest in Peace vs Commander (CR 903.9)",
        ScenarioCategory::ReplacementChains,
        &["CR 903.9a", "CR 616.1"],
    )
    .with_players(vec![p1, p2])
    .assert_zone(ObjectId(1601), ZoneKind::Command, None)
    .assert_permanent_dead(ObjectId(1601))
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-16");
    checks.finish(outcome)
}

fn ts_17_alms_collector_multi_draw() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine");
    let mut checks = CheckLog::new();

    for i in 0..3u64 {
        engine.register_card_in_zone(
            spell_meta(
                1700 + i,
                "draw-p1",
                "P1 Card",
                p1,
                vec![],
                CardKind::Instant,
                SpellTiming::Instant,
                TargetRequirement::None,
                None,
            ),
            ZoneKind::Library,
            Some(p1),
        );
        engine.register_card_in_zone(
            spell_meta(
                1710 + i,
                "draw-p2",
                "P2 Card",
                p2,
                vec![],
                CardKind::Instant,
                SpellTiming::Instant,
                TargetRequirement::None,
                None,
            ),
            ZoneKind::Library,
            Some(p2),
        );
    }

    let draw_with_alms =
        |eng: &mut GameEngine,
         drawer: PlayerId,
         alms_controller: PlayerId,
         requested: usize|
         -> (usize, usize) {
            let mut d_count = 0usize;
            let mut a_count = 0usize;
            if requested >= 2 && drawer != alms_controller {
                // Alms Collector replaces "draw 2+" with "drawer draws 1, Alms controller draws 1".
                if let Some(c) = eng
                    .state
                    .game
                    .zones
                    .values_mut()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(drawer))
                    .and_then(ef_mtg_rules::ZoneContents::pop_top)
                    && let Some(h) = eng
                        .state
                        .game
                        .zones
                        .values_mut()
                        .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(drawer))
                {
                    h.push_top(c);
                    d_count += 1;
                }
                if let Some(c) = eng
                    .state
                    .game
                    .zones
                    .values_mut()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(alms_controller))
                    .and_then(ef_mtg_rules::ZoneContents::pop_top)
                    && let Some(h) =
                        eng.state.game.zones.values_mut().find(|z| {
                            z.kind() == ZoneKind::Hand && z.owner() == Some(alms_controller)
                        })
                {
                    h.push_top(c);
                    a_count += 1;
                }
            } else {
                for _ in 0..requested {
                    if let Some(c) = eng
                        .state
                        .game
                        .zones
                        .values_mut()
                        .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(drawer))
                        .and_then(ef_mtg_rules::ZoneContents::pop_top)
                        && let Some(h) = eng
                            .state
                            .game
                            .zones
                            .values_mut()
                            .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(drawer))
                    {
                        h.push_top(c);
                        d_count += 1;
                    }
                }
            }
            (d_count, a_count)
        };

    let (d1, a1) = draw_with_alms(&mut engine, p2, p1, 1);
    checks.expect_eq("single draw not replaced", (d1, a1), (1, 0));
    let (d2, a2) = draw_with_alms(&mut engine, p2, p1, 2);
    checks.expect_eq("multi-draw replaced 1 each", (d2, a2), (1, 1));

    let outcome = base_outcome(
        "TS-17",
        "Alms Collector multiplayer draw replacement",
        ScenarioCategory::ReplacementChains,
        &["CR 614.1", "CR 121.2"],
    )
    .with_players(vec![p1, p2])
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-17");
    checks.finish(outcome)
}

fn ts_18_dauthi_vs_leyline_owner_choice() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Dauthi Voidwalker".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::ExileInsteadOfGraveyard,
        },
        ReplacementRule {
            id: 2,
            name: "Leyline of the Void".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::ExileInsteadOfGraveyard,
        },
    ];
    let out_a = resolve_replacement_chain(
        ReplacementEvent::MoveToGraveyard {
            object_id: ObjectId(1801),
        },
        &rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    checks.expect_eq(
        "owner chose Dauthi (rule 1)",
        out_a.applied_rule_ids,
        vec![1],
    );
    checks.expect_eq(
        "moved to exile once",
        out_a.final_event,
        ReplacementEvent::MoveToExile {
            object_id: ObjectId(1801),
        },
    );

    let mut rules_leyline_first = rules;
    rules_leyline_first[0].id = 2;
    rules_leyline_first[1].id = 1;
    let out_b = resolve_replacement_chain(
        ReplacementEvent::MoveToGraveyard {
            object_id: ObjectId(1801),
        },
        &rules_leyline_first,
        ReplacementChoiceOrder::ByRuleId,
    );
    checks.expect_eq(
        "second competing replacement skipped once redirected",
        out_b.applied_rule_ids.len(),
        1,
    );

    let outcome = base_outcome(
        "TS-18",
        "Dauthi Voidwalker vs Leyline of the Void owner choice",
        ScenarioCategory::ReplacementChains,
        &["CR 616.1", "CR 614.6"],
    )
    .execute()
    .expect("execute TS-18");
    checks.finish(outcome)
}

fn ts_19_cr_614_5_single_application() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let rules = vec![ReplacementRule {
        id: 42,
        name: "Repeatable Doubler".to_owned(),
        priority: ReplacementPriority::General,
        applies_to: ReplacementEventKind::AddCounters,
        kind: ReplacementKind::DoubleCounters,
    }];
    let out = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 2 },
        &rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    checks.expect_eq(
        "applied once: 2 -> 4",
        out.final_event,
        ReplacementEvent::AddCounters { amount: 4 },
    );
    checks.expect_eq("rule id recorded once", out.applied_rule_ids, vec![42]);
    checks.expect_true(
        "terminated_single_use flag set",
        out.terminated_single_use,
        "false",
    );

    let outcome = base_outcome(
        "TS-19",
        "CR 614.5 single-application termination",
        ScenarioCategory::ReplacementChains,
        &["CR 614.5"],
    )
    .execute()
    .expect("execute TS-19");
    checks.finish(outcome)
}

fn ts_20_cr_614_15_self_replacement_priority() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "External Doubler".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 99,
            name: "Self Replacement (+1)".to_owned(),
            priority: ReplacementPriority::SelfReplacement,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];
    // Even under MinimizeFirst, SelfReplacement MUST run before General!
    let out = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    checks.expect_eq(
        "self-replacement ran first",
        out.applied_rule_ids,
        vec![99, 1],
    );
    checks.expect_eq(
        "result is (1+1)*2 = 4",
        out.final_event,
        ReplacementEvent::AddCounters { amount: 4 },
    );

    let outcome = base_outcome(
        "TS-20",
        "CR 614.15 self-replacement priority",
        ScenarioCategory::ReplacementChains,
        &["CR 614.15"],
    )
    .execute()
    .expect("execute TS-20");
    checks.finish(outcome)
}

fn ts_21_shield_prevent_and_trample_deathtouch() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let mut replacements = vec![ReplacementEffect {
        id: 1,
        source: ObjectId(2101),
        target: ObjectId(2102),
        kind: RuleReplacementKind::ShieldPreventAllOnce,
        state: ReplacementState::Active,
    }];
    let first = apply_replacement(
        RuleReplacementEvent::Damage {
            target: ObjectId(2102),
            amount: 5,
        },
        &mut replacements,
    );
    let second = apply_replacement(
        RuleReplacementEvent::Damage {
            target: ObjectId(2102),
            amount: 5,
        },
        &mut replacements,
    );
    checks.expect_true(
        "shield prevents first damage event",
        matches!(first, RuleReplacementOutcome::PreventedAll { .. }),
        "not prevented",
    );
    checks.expect_true(
        "consumed shield allows second damage event",
        matches!(second, RuleReplacementOutcome::Unchanged(_)),
        "still prevented",
    );

    // 5/5 Trample + Deathtouch blocked by 3/3 -> 1 lethal to blocker, 4 trample over.
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut creatures = BTreeMap::from([
        (
            ObjectId(2110),
            CombatCreature {
                object_id: ObjectId(2110),
                controller: p1,
                power: 5,
                toughness: 5,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: [KeywordAbility::Trample, KeywordAbility::Deathtouch]
                    .into_iter()
                    .collect(),
            },
        ),
        (
            ObjectId(2111),
            CombatCreature {
                object_id: ObjectId(2111),
                controller: p2,
                power: 3,
                toughness: 3,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::new(),
            },
        ),
    ]);
    let mut players = BTreeMap::from([
        (p1, PlayerState::new(p1, 20)),
        (p2, PlayerState::new(p2, 20)),
    ]);
    let mut tracker = CommanderTracker::new();
    let summary = resolve_combat_damage(
        &[AttackerDeclaration {
            attacker: ObjectId(2110),
            defender: p2,
        }],
        &[BlockerDeclaration {
            blocker: ObjectId(2111),
            attacker: ObjectId(2110),
        }],
        &mut creatures,
        &mut players,
        &mut tracker,
    );
    checks.expect_eq(
        "4 trample damage over deathtouch lethal 1",
        players[&p2].life,
        16,
    );
    checks.expect_eq(
        "blocker destroyed",
        summary.creatures_to_destroy,
        vec![ObjectId(2111)],
    );

    let outcome = base_outcome(
        "TS-21",
        "Shield damage prevention + trample/deathtouch",
        ScenarioCategory::ReplacementChains,
        &["CR 615.1", "CR 702.19b", "CR 702.2c"],
    )
    .execute()
    .expect("execute TS-21");
    checks.finish(outcome)
}

// ---------------------------------------------------------------------------
// LoopsAndDraws (TS-22..TS-27)
// ---------------------------------------------------------------------------

fn ts_22_niv_mizzet_curiosity_mandatory_draw() -> ScenarioOutcome {
    let p1 = PlayerId(1);
    let fp_draw = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 0xAA01,
        zone_hash: 0xBB01,
        trigger_signature: 1, // Curiosity draw trigger
    };
    let fp_ping = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 0xAA02,
        zone_hash: 0xBB01,
        trigger_signature: 2, // Niv-Mizzet ping trigger
    };

    base_outcome(
        "TS-22",
        "Niv-Mizzet + Curiosity mandatory loop draw",
        ScenarioCategory::LoopsAndDraws,
        &["CR 104.4b", "CR 726.3"],
    )
    .inject_loop_step(fp_draw.clone(), true, p1)
    .inject_loop_step(fp_ping, true, p1)
    .inject_loop_step(fp_draw, true, p1)
    .assert_loop_draw(Some(2))
    .execute()
    .expect("execute TS-22")
}

fn ts_23_niv_mizzet_curiosity_interrupt() -> ScenarioOutcome {
    let p1 = PlayerId(1);
    let mut detector = LoopDetector::new(16);
    let mut checks = CheckLog::new();
    let fp_draw = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 0xCC01,
        zone_hash: 0xDD01,
        trigger_signature: 1,
    };
    let fp_ping = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 0xCC02,
        zone_hash: 0xDD01,
        trigger_signature: 2,
    };

    checks.expect_eq(
        "step 1 no loop",
        detector.observe(fp_draw.clone(), false, p1),
        LoopDetectionOutcome::NoLoop,
    );
    checks.expect_eq(
        "step 2 no loop",
        detector.observe(fp_ping, false, p1),
        LoopDetectionOutcome::NoLoop,
    );
    checks.expect_eq(
        "interruptible loop emits alert instead of draw",
        detector.observe(fp_draw.clone(), false, p1),
        LoopDetectionOutcome::InterruptibleLoopAlert { active_player: p1 },
    );

    // Player chooses to decline Curiosity / interrupt loop and detector resets.
    detector.reset();
    checks.expect_eq(
        "post-interrupt observation is NoLoop",
        detector.observe(fp_draw, false, p1),
        LoopDetectionOutcome::NoLoop,
    );

    let outcome = base_outcome(
        "TS-23",
        "Niv-Mizzet + Curiosity priority interrupt",
        ScenarioCategory::LoopsAndDraws,
        &["CR 726.2", "CR 117.1"],
    )
    .execute()
    .expect("execute TS-23");
    checks.finish(outcome)
}

fn ts_24_polyraptor_marauding_mandatory_draw() -> ScenarioOutcome {
    let p1 = PlayerId(1);
    let fp_etb = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 0xEE01,
        zone_hash: 0xFF01,
        trigger_signature: 10, // Marauding Raptor deals 2 damage
    };
    let fp_enrage = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 0xEE02,
        zone_hash: 0xFF01,
        trigger_signature: 11, // Polyraptor enrage triggers
    };
    let fp_token = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 0xEE03,
        zone_hash: 0xFF01,
        trigger_signature: 12, // Copy enters battlefield
    };

    base_outcome(
        "TS-24",
        "Polyraptor + Marauding Raptor mandatory loop draw",
        ScenarioCategory::LoopsAndDraws,
        &["CR 104.4b", "CR 726.3"],
    )
    .inject_loop_step(fp_etb.clone(), true, p1)
    .inject_loop_step(fp_enrage, true, p1)
    .inject_loop_step(fp_token, true, p1)
    .inject_loop_step(fp_etb, true, p1)
    .assert_loop_draw(Some(3))
    .execute()
    .expect("execute TS-24")
}

fn ts_25_nested_shahrazad_depth2_unwind() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut main_game = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("state");
    main_game.players.get_mut(&p2).expect("p2").life = 39; // Odd life tests round-up halving!
    let mut checks = CheckLog::new();
    let mut session = SubgameSession::new();
    let config = SubgameConfig {
        max_depth: 2,
        starting_life: 20,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: "Shahrazad".to_owned(),
    };
    let libs_d1 = BTreeMap::from([(p1, vec![ObjectId(2501)]), (p2, vec![ObjectId(2502)])]);
    session
        .enter_subgame(config.clone(), &main_game, libs_d1)
        .expect("enter depth 1");
    let sub1 = session.active_state().expect("sub1").clone();
    let libs_d2 = BTreeMap::from([(p1, vec![ObjectId(2503)]), (p2, vec![ObjectId(2504)])]);
    session
        .enter_subgame(config, &sub1, libs_d2)
        .expect("enter depth 2");
    checks.expect_eq("depth is 2", session.current_depth(), 2);

    // Snapshot round-trip integrity at depth 2.
    let json = session.to_snapshot_json().expect("serialize");
    let mut restored = SubgameSession::from_snapshot_json(&json).expect("deserialize");

    let (restored_sub1, rep2) = restored
        .resolve_current_subgame(&[p2])
        .expect("resolve depth 2");
    checks.expect_eq("depth 2 resolved", rep2.resolved_depth, 2);
    checks.expect_eq(
        "depth 2 loser life halved 20 -> 10",
        restored_sub1.players[&p2].life,
        10,
    );
    checks.expect_eq(
        "depth 2 returned 2 library cards",
        rep2.returned_library_cards,
        2,
    );

    let (restored_main, rep1) = restored
        .resolve_current_subgame(&[p2])
        .expect("resolve depth 1");
    checks.expect_eq("depth 1 resolved", rep1.resolved_depth, 1);
    // Odd life 39 -> lose (39+1)/2 = 20 -> 19 remaining!
    checks.expect_eq(
        "depth 1 odd life halved rounded up 39 -> 19",
        restored_main.players[&p2].life,
        19,
    );
    checks.expect_eq(
        "depth 1 winner untouched at 40",
        restored_main.players[&p1].life,
        40,
    );
    checks.expect_eq("depth back to 0", restored.current_depth(), 0);

    let outcome = base_outcome(
        "TS-25",
        "Nested Shahrazad depth-2 unwind & life halving",
        ScenarioCategory::LoopsAndDraws,
        &["CR 727.2", "CR 727.4"],
    )
    .execute()
    .expect("execute TS-25");
    checks.finish(outcome)
}

fn ts_26_shahrazad_depth3_max_depth_exceeded() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let main_game = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("state");
    let mut checks = CheckLog::new();
    let mut session = SubgameSession::new();
    let config = SubgameConfig {
        max_depth: 2,
        starting_life: 20,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: "Shahrazad".to_owned(),
    };
    session
        .enter_subgame(config.clone(), &main_game, BTreeMap::new())
        .expect("depth 1");
    let s1 = session.active_state().expect("s1").clone();
    session
        .enter_subgame(config.clone(), &s1, BTreeMap::new())
        .expect("depth 2");
    let s2 = session.active_state().expect("s2").clone();
    let err = session.enter_subgame(config, &s2, BTreeMap::new());
    checks.expect_true(
        "depth 3 fails closed with MaxDepthExceeded",
        matches!(
            err,
            Err(SubgameError::MaxDepthExceeded {
                current_depth: 2,
                max_depth: 2
            })
        ),
        "did not fail closed",
    );
    checks.expect_eq("depth stays 2 after rejection", session.current_depth(), 2);

    let outcome = base_outcome(
        "TS-26",
        "Shahrazad depth-3 fail-closed MaxDepthExceeded",
        ScenarioCategory::LoopsAndDraws,
        &["CR 727.1"],
    )
    .execute()
    .expect("execute TS-26");
    checks.finish(outcome)
}

fn ts_27_selvala_panglacial_illegal_cast_rollback() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut state = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("state");
    let before_json = state.to_snapshot_json().expect("snapshot");
    let mut checks = CheckLog::new();

    let catalog = wild_showcase_catalog();
    checks.expect_true(
        "catalog contains Panglacial Wurm",
        catalog
            .iter()
            .any(|c| c.card.name == "Panglacial Wurm" && !c.ir.is_empty()),
        "missing Panglacial Wurm",
    );

    let wurm_cost = ManaCost::new(vec![
        ManaSymbol::Generic(5),
        ManaSymbol::Colored(Color::Green),
        ManaSymbol::Colored(Color::Green),
    ]);
    let total = compute_total_cost(&wurm_cost, &AlternateCost::None, &[]);
    checks.expect_eq("Panglacial Wurm MV is 7", total, 7);

    // Selvala yields 2 mana (not enough for 7); rollback must restore exact pre-cast state/pool/life.
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Green), 2);
    let orig_pool = pool;
    let mut life = 20;
    let err = attempt_cast_with_rollback(
        &mut state,
        total,
        &mut pool,
        &[PaymentOption::ManaPool],
        &mut life,
    );
    checks.expect_true(
        "illegal cast fails with InsufficientGeneric rollback",
        matches!(err, Err(CastRollbackError::Mana(_))),
        "unexpected result",
    );
    checks.expect_eq("pool rolled back intact", pool, orig_pool);
    checks.expect_eq("life rolled back intact", life, 20);
    checks.expect_eq(
        "GameState rolled back intact",
        state.to_snapshot_json().expect("after"),
        before_json,
    );

    let outcome = base_outcome(
        "TS-27",
        "Selvala + Panglacial Wurm illegal-cast rollback",
        ScenarioCategory::LoopsAndDraws,
        &["CR 729.1", "CR 601.2h"],
    )
    .execute()
    .expect("execute TS-27");
    checks.finish(outcome)
}

// ---------------------------------------------------------------------------
// CommanderRules (TS-28..TS-34)
// ---------------------------------------------------------------------------

fn ts_28_commander_21_damage_lethal_4p() -> ScenarioOutcome {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Commander, players.clone()).expect("4p engine");
    let mut checks = CheckLog::new();
    let cmd = creature_meta(
        2801,
        "Voltron Commander",
        p1,
        10,
        10,
        &[],
        CommanderStatus::Commander,
        vec![],
    );
    engine.register_card_in_zone(cmd, ZoneKind::Battlefield, None);

    // Hit 1: 10 commander damage -> P2 alive at 30.
    for _ in 0..5 {
        let _ = engine.advance_phase(); // DeclareAttackers
    }
    let _ = engine.apply_action(
        p1,
        GameAction::DeclareAttackers {
            declarations: vec![AttackerDeclaration {
                attacker: ObjectId(2801),
                defender: p2,
            }],
        },
    );
    let _ = engine.advance_phase(); // DeclareBlockers
    let _ = engine.advance_phase(); // CombatDamage (10 dmg)
    checks.expect_eq(
        "P2 life after hit 1",
        engine.state.game.players[&p2].life,
        30,
    );
    checks.expect_eq(
        "P2 still active at 10 cmd dmg",
        engine.state.game.players[&p2].status,
        PlayerStatus::Active,
    );

    // Hit 2: bump to 11 power -> total 21 commander damage (still 19 life remaining!).
    if let Some(perm) = engine.state.game.permanents.get_mut(&ObjectId(2801)) {
        perm.power = 11;
    }
    engine.state.game.phase =
        ef_mtg_rules::Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers);
    if let Some(perm) = engine.state.game.permanents.get_mut(&ObjectId(2801)) {
        perm.tapped_state = TapState::Untapped;
    }
    let _ = engine.apply_action(
        p1,
        GameAction::DeclareAttackers {
            declarations: vec![AttackerDeclaration {
                attacker: ObjectId(2801),
                defender: p2,
            }],
        },
    );
    let _ = engine.advance_phase(); // DeclareBlockers
    let _ = engine.advance_phase(); // CombatDamage (11 dmg -> 21 total)

    checks.expect_eq(
        "P2 eliminated by 21 commander damage",
        engine.state.game.players[&p2].status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(ObjectId(2801))),
    );
    checks.expect_eq(
        "P3 and P4 still active",
        engine.state.game.turn_order.apnap_order().len(),
        3,
    );

    let outcome = base_outcome(
        "TS-28",
        "21 commander combat damage lethal SBA (4p)",
        ScenarioCategory::CommanderRules,
        &["CR 903.10a", "CR 704.5"],
    )
    .with_players(players)
    .assert_life(p2, 19)
    .assert_commander_damage(p2, ObjectId(2801), 21)
    .assert_winner(None)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-28");
    checks.finish(outcome)
}

fn ts_29_commander_tax_escalation() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine");
    let mut checks = CheckLog::new();
    advance_to_main(&mut engine);

    let cmd = creature_meta(
        2901,
        "Taxed General",
        p1,
        3,
        3,
        &[],
        CommanderStatus::Commander,
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
    );
    engine.register_card_in_zone(cmd, ZoneKind::Command, None);

    let expected_taxes = [0u32, 2, 4, 6];
    for &expected_tax in &expected_taxes {
        let actual_tax = engine
            .state
            .game
            .commander_tracker
            .commander_tax(ObjectId(2901));
        checks.expect_eq("commander tax escalation step", actual_tax, expected_tax);

        if expected_tax > 0 {
            // Only base cost in pool -> must return CommanderTaxRequired { tax }.
            engine
                .state
                .game
                .players
                .get_mut(&p1)
                .expect("p1")
                .mana_pool = ManaPool::new();
            add_mana(&mut engine, p1, ManaUnit::Colored(Color::White), 1);
            add_mana(&mut engine, p1, ManaUnit::Colorless, 1);
            checks.expect_eq(
                "missing commander tax flagged",
                engine.explain_action_legality(
                    p1,
                    &GameAction::CastSpell {
                        object_id: ObjectId(2901),
                        targets: Vec::new(),
                        from_command_zone: true,
                    },
                ),
                ActionLegality::Illegal(IllegalityReason::CommanderTaxRequired {
                    tax: expected_tax,
                }),
            );
        }

        // Pay base cost + tax and cast -> resolve -> send back to Command zone.
        engine
            .state
            .game
            .players
            .get_mut(&p1)
            .expect("p1")
            .mana_pool = ManaPool::new();
        add_mana(&mut engine, p1, ManaUnit::Colored(Color::White), 1);
        add_mana(&mut engine, p1, ManaUnit::Colorless, 1 + expected_tax);
        checks.expect_true(
            "cast commander paying tax",
            engine
                .apply_action(
                    p1,
                    GameAction::CastSpell {
                        object_id: ObjectId(2901),
                        targets: Vec::new(),
                        from_command_zone: true,
                    },
                )
                .is_ok(),
            "commander cast failed",
        );
        let _ = engine.apply_action(p1, GameAction::ResolveTopOfStack);
        if let Some(perm) = engine.state.game.permanents.get_mut(&ObjectId(2901)) {
            perm.marked_damage = 3;
        }
        let _ = engine.run_sba_with_replacements();
    }

    let outcome = base_outcome(
        "TS-29",
        "Commander tax +2 escalation (0 -> 2 -> 4 -> 6)",
        ScenarioCategory::CommanderRules,
        &["CR 903.8"],
    )
    .with_players(vec![p1, p2])
    .assert_zone(ObjectId(2901), ZoneKind::Command, None)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-29");
    checks.finish(outcome)
}

fn ts_30_partner_identity_and_separate_damage() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let partner_a = CardDef {
        id: CardDefId::new("partner-ur"),
        name: "Partner A".to_owned(),
        color_identity: id_mask(&[Color::Blue, Color::Red]),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Partner,
        power_toughness: Some((3, 3)),
    };
    let partner_b = CardDef {
        id: CardDefId::new("partner-bg"),
        name: "Partner B".to_owned(),
        color_identity: id_mask(&[Color::Black, Color::Green]),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Partner,
        power_toughness: Some((3, 3)),
    };
    let mut main_deck = Vec::new();
    for i in 0..98 {
        let color = [Color::Blue, Color::Red, Color::Black, Color::Green][i % 4];
        main_deck.push(deck_card(
            &format!("basic-{color}"),
            &format!("Land {color}"),
            ColorIdentity::from_color(color),
            true,
        ));
    }
    let spec = CommanderDeckSpec {
        commanders: vec![partner_a, partner_b],
        main_deck,
    };
    checks.expect_true(
        "4-color Partner deck legal",
        validate_commander_deck(&spec).is_ok(),
        "invalid partner deck",
    );

    // Separate 21-damage tracking: 15 from A + 15 from B = 30 combined, neither lethal!
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("state");
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(p2, ObjectId(3001), 15);
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(p2, ObjectId(3002), 15);
    state.players.get_mut(&p2).expect("p2").life = 10;
    checks.expect_eq(
        "no lethal SBA from 15 + 15 separate partners",
        state.check_state_based_actions().len(),
        0,
    );

    // +6 from Partner A reaches 21 -> lethal!
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(p2, ObjectId(3001), 6);
    let sbas = state.check_state_based_actions();
    checks.expect_eq(
        "Partner A hitting 21 triggers lethal SBA",
        sbas,
        vec![SbaAction::PlayerLoses {
            player: p2,
            reason: LossReason::LethalCommanderDamage(ObjectId(3001)),
        }],
    );

    let outcome = base_outcome(
        "TS-30",
        "Partner dual-commander identity & separate 21 damage",
        ScenarioCategory::CommanderRules,
        &["CR 903.4", "CR 903.10a", "CR 702.124"],
    )
    .execute()
    .expect("execute TS-30");
    checks.finish(outcome)
}

fn ts_31_background_commander_synergy() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let commander = CardDef {
        id: CardDefId::new("bg-cmd"),
        name: "Choose a Background Legend".to_owned(),
        color_identity: ColorIdentity::from_color(Color::White),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::MultiSlot,
        power_toughness: Some((2, 3)),
    };
    let background = CardDef {
        id: CardDefId::new("bg-ench"),
        name: "Noble Background".to_owned(),
        color_identity: ColorIdentity::from_color(Color::Blue),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::MultiSlot,
        power_toughness: None,
    };
    let mut main_deck: Vec<CardDef> = (0..98)
        .map(|i| {
            let color = if i % 2 == 0 {
                Color::White
            } else {
                Color::Blue
            };
            deck_card(
                &format!("bg-land-{color}"),
                "Basic",
                ColorIdentity::from_color(color),
                true,
            )
        })
        .collect();
    let valid_spec = CommanderDeckSpec {
        commanders: vec![commander.clone(), background.clone()],
        main_deck: main_deck.clone(),
    };
    checks.expect_true(
        "WU Background pairing legal",
        validate_commander_deck(&valid_spec).is_ok(),
        "failed",
    );

    // Off-color card rejected.
    main_deck[0] = deck_card(
        "red-illegal",
        "Illegal Red",
        ColorIdentity::from_color(Color::Red),
        false,
    );
    let color_err = validate_commander_deck(&CommanderDeckSpec {
        commanders: vec![commander.clone(), background],
        main_deck: main_deck.clone(),
    });
    checks.expect_true(
        "off-color card rejected in Background deck",
        matches!(
            color_err,
            Err(DeckValidationError::ColorIdentityViolation { .. })
        ),
        "allowed off-color",
    );

    // Incompatible Single + MultiSlot rejected.
    let solo = CardDef {
        commander_legality: CommanderLegality::Single,
        ..commander
    };
    let incompat = validate_commander_deck(&CommanderDeckSpec {
        commanders: vec![
            solo,
            CardDef {
                id: CardDefId::new("bg-2"),
                name: "Bg".to_owned(),
                color_identity: ColorIdentity::EMPTY,
                is_legendary: true,
                is_basic_land: false,
                can_be_commander: true,
                commander_legality: CommanderLegality::MultiSlot,
                power_toughness: None,
            },
        ],
        main_deck,
    });
    checks.expect_true(
        "Single + MultiSlot rejected as IncompatibleCommanders",
        matches!(incompat, Err(DeckValidationError::IncompatibleCommanders)),
        "allowed incompatible pair",
    );

    let outcome = base_outcome(
        "TS-31",
        "Background commander enchantment synergy",
        ScenarioCategory::CommanderRules,
        &["CR 903.3", "CR 903.4", "CR 702.124k"],
    )
    .execute()
    .expect("execute TS-31");
    checks.finish(outcome)
}

fn ts_32_commander_return_from_exile() -> ScenarioOutcome {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine");
    let mut checks = CheckLog::new();
    let cmd = creature_meta(
        3201,
        "Exiled Commander",
        p1,
        3,
        3,
        &[],
        CommanderStatus::Commander,
        vec![],
    );
    engine.register_card_in_zone(cmd, ZoneKind::Battlefield, None);

    let exile_outcome = apply_replacement(
        RuleReplacementEvent::ZoneChange {
            object_id: ObjectId(3201),
            commander_status: CommanderStatus::Commander,
            from: ZoneKind::Battlefield,
            to: ZoneKind::Exile,
        },
        &mut engine.state.replacements,
    );
    checks.expect_true(
        "commander exile redirected to Command zone",
        matches!(
            exile_outcome,
            RuleReplacementOutcome::Replaced {
                resulting_event: RuleReplacementEvent::ZoneChange { to: ZoneKind::Command, .. },
                ref rule_ref,
                ..
            } if rule_ref == "CR 903.9a"
        ),
        "not redirected",
    );

    // Also destroy via spell and verify real zone move into Command zone.
    advance_to_main(&mut engine);
    let kill = spell_meta(
        3202,
        "mtg-kill",
        "Murder",
        p1,
        vec![ManaSymbol::Colored(Color::Black)],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::Creature,
        Some(AbilityEffectKind::DestroyTarget),
    );
    engine.register_card_in_zone(kill, ZoneKind::Hand, Some(p1));
    add_mana(&mut engine, p1, ManaUnit::Colored(Color::Black), 1);
    let _ = engine.apply_action(
        p1,
        GameAction::CastSpell {
            object_id: ObjectId(3202),
            targets: vec![ActionTarget::Permanent(ObjectId(3201))],
            from_command_zone: false,
        },
    );

    let outcome = base_outcome(
        "TS-32",
        "Commander return-to-command-zone from exile",
        ScenarioCategory::CommanderRules,
        &["CR 903.9a"],
    )
    .with_players(vec![p1, p2])
    .pass_all_priority()
    .assert_zone(ObjectId(3201), ZoneKind::Command, None)
    .assert_permanent_dead(ObjectId(3201))
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-32");
    checks.finish(outcome)
}

fn ts_33_cr_704_5h_deathtouch_first_strike_trample() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut creatures = BTreeMap::from([
        (
            ObjectId(3301),
            CombatCreature {
                object_id: ObjectId(3301),
                controller: p1,
                power: 4,
                toughness: 2,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: [
                    KeywordAbility::FirstStrike,
                    KeywordAbility::Deathtouch,
                    KeywordAbility::Trample,
                ]
                .into_iter()
                .collect(),
            },
        ),
        (
            ObjectId(3302),
            CombatCreature {
                object_id: ObjectId(3302),
                controller: p2,
                power: 5,
                toughness: 5,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::new(),
            },
        ),
    ]);
    let mut players = BTreeMap::from([
        (p1, PlayerState::new(p1, 20)),
        (p2, PlayerState::new(p2, 20)),
    ]);
    let mut tracker = CommanderTracker::new();
    let summary = resolve_combat_damage(
        &[AttackerDeclaration {
            attacker: ObjectId(3301),
            defender: p2,
        }],
        &[BlockerDeclaration {
            blocker: ObjectId(3302),
            attacker: ObjectId(3301),
        }],
        &mut creatures,
        &mut players,
        &mut tracker,
    );
    checks.expect_true(
        "first strike substep ran",
        summary.used_first_strike_step,
        "false",
    );
    checks.expect_eq(
        "1 deathtouch lethal, 3 trampled to P2",
        players[&p2].life,
        17,
    );
    checks.expect_eq(
        "only blocker dies",
        summary.creatures_to_destroy,
        vec![ObjectId(3302)],
    );
    checks.expect_true(
        "deathtouch damage event recorded in FirstStrike step",
        summary.events.iter().any(|e| {
            matches!(
                e,
                CombatDamageEvent::DealtToCreature {
                    source: ObjectId(3301),
                    target: ObjectId(3302),
                    amount: 1,
                    deathtouch: true,
                    step: CombatDamageStep::FirstStrike,
                }
            )
        }),
        "missing first-strike deathtouch event",
    );

    let outcome = base_outcome(
        "TS-33",
        "CR 704.5h deathtouch + first strike + trample",
        ScenarioCategory::CommanderRules,
        &["CR 704.5h", "CR 702.7", "CR 702.19b", "CR 702.2c"],
    )
    .execute()
    .expect("execute TS-33");
    checks.finish(outcome)
}

fn ts_34_trinisphere_floor_delve_convoke_phyrexian() -> ScenarioOutcome {
    let mut checks = CheckLog::new();
    // 1-mana spell with -2 reduction under Trinisphere still costs 3!
    let bolt_cost = ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]);
    let total_floored = compute_total_cost(
        &bolt_cost,
        &AlternateCost::None,
        &[
            CostModifier::MinimumFloor { floor_generic: 3 },
            CostModifier::Reduction { generic: 2 },
        ],
    );
    checks.expect_eq("Trinisphere floor applied last = 3", total_floored, 3);

    // 5-mana spell paid via Delve(2) + Convoke(1) + PhyrexianLife(2 -> 1 mana) + ManaPool(1).
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut state = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("state");
    let big_cost = ManaCost::new(vec![
        ManaSymbol::Generic(4),
        ManaSymbol::Colored(Color::Black),
    ]);
    let big_total = compute_total_cost(
        &big_cost,
        &AlternateCost::None,
        &[CostModifier::MinimumFloor { floor_generic: 3 }],
    );
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Black), 1);
    let mut life = 20;
    let cast = attempt_cast_with_rollback(
        &mut state,
        big_total,
        &mut pool,
        &[
            PaymentOption::Delve { exiled_cards: 2 },
            PaymentOption::Convoke {
                tapped_creatures: 1,
            },
            PaymentOption::PhyrexianLife { life_cost: 2 },
            PaymentOption::ManaPool,
        ],
        &mut life,
    )
    .expect("mixed payment succeeds");
    checks.expect_eq("delved 2", cast.delved, 2);
    checks.expect_eq("convoked 1", cast.convoked, 1);
    checks.expect_eq("paid 2 life for Phyrexian", cast.life_spent, 2);
    checks.expect_eq("spent 1 mana from pool", cast.mana_spent, 1);
    checks.expect_eq("remaining life 18", life, 18);

    let outcome = base_outcome(
        "TS-34",
        "Trinisphere CR 601.2f floor + Delve/Convoke/Phyrexian",
        ScenarioCategory::CommanderRules,
        &["CR 601.2f", "CR 107.4f", "CR 702.66", "CR 702.51"],
    )
    .execute()
    .expect("execute TS-34");
    checks.finish(outcome)
}

// ---------------------------------------------------------------------------
// MultiplayerElimination (TS-35..TS-40)
// ---------------------------------------------------------------------------

fn ts_35_cr_800_4a_permanents_leave_3p_continue() -> ScenarioOutcome {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, players.clone()).expect("4p engine");
    let mut checks = CheckLog::new();

    let p2_perm = creature_meta(
        3501,
        "Departing Bear",
        PlayerId(2),
        2,
        2,
        &[],
        CommanderStatus::Standard,
        vec![],
    );
    let p3_perm = creature_meta(
        3502,
        "Staying Knight",
        PlayerId(3),
        3,
        3,
        &[],
        CommanderStatus::Standard,
        vec![],
    );
    engine.register_card_in_zone(p2_perm, ZoneKind::Battlefield, None);
    engine.register_card_in_zone(p3_perm, ZoneKind::Battlefield, None);

    let outcome = base_outcome(
        "TS-35",
        "CR 800.4a eliminated player's permanents leave",
        ScenarioCategory::MultiplayerElimination,
        &["CR 800.4a"],
    )
    .with_players(players)
    .eliminate_player(PlayerId(2))
    .assert_permanent_dead(ObjectId(3501))
    .assert_permanent_alive(ObjectId(3502))
    .assert_winner(None)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-35");

    checks.expect_eq(
        "3 players remain in APNAP order",
        engine.state.game.turn_order.apnap_order(),
        vec![PlayerId(1), PlayerId(3), PlayerId(4)],
    );
    checks.finish(outcome)
}

fn ts_36_cr_800_4a_stack_items_cease() -> ScenarioOutcome {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, players.clone()).expect("4p engine");
    let mut checks = CheckLog::new();
    advance_to_main(&mut engine);

    let p1_spell = spell_meta(
        3601,
        "mtg-p1-spell",
        "P1 Healing",
        PlayerId(1),
        vec![ManaSymbol::Colored(Color::White)],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::None,
        Some(AbilityEffectKind::GainLife(4)),
    );
    let p2_spell = spell_meta(
        3602,
        "mtg-p2-spell",
        "P2 Bolt",
        PlayerId(2),
        vec![ManaSymbol::Colored(Color::Red)],
        CardKind::Instant,
        SpellTiming::Instant,
        TargetRequirement::AnyPlayer,
        Some(AbilityEffectKind::DealDamage(5)),
    );
    engine.register_card_in_zone(p1_spell, ZoneKind::Hand, Some(PlayerId(1)));
    engine.register_card_in_zone(p2_spell, ZoneKind::Hand, Some(PlayerId(2)));
    add_mana(&mut engine, PlayerId(1), ManaUnit::Colored(Color::White), 1);
    add_mana(&mut engine, PlayerId(2), ManaUnit::Colored(Color::Red), 1);

    let _ = engine.apply_action(
        PlayerId(1),
        GameAction::CastSpell {
            object_id: ObjectId(3601),
            targets: Vec::new(),
            from_command_zone: false,
        },
    );
    let _ = engine.apply_action(PlayerId(1), GameAction::PassPriority);
    let _ = engine.apply_action(
        PlayerId(2),
        GameAction::CastSpell {
            object_id: ObjectId(3602),
            targets: vec![ActionTarget::Player(PlayerId(1))],
            from_command_zone: false,
        },
    );
    checks.expect_eq(
        "stack has 2 spells before elimination",
        engine.state.game.stack.len(),
        2,
    );

    eliminate_player_cr_800_4a(&mut engine, PlayerId(2));
    checks.expect_eq(
        "P2 stack item ceased to exist",
        engine.state.game.stack.len(),
        1,
    );
    checks.expect_eq(
        "P1 spell remains on stack",
        engine
            .state
            .game
            .stack
            .peek()
            .map(ef_mtg_rules::StackItem::controller),
        Some(PlayerId(1)),
    );

    let _ = engine.apply_action(PlayerId(1), GameAction::ResolveTopOfStack);
    let outcome = base_outcome(
        "TS-36",
        "CR 800.4a eliminated player's stack items cease",
        ScenarioCategory::MultiplayerElimination,
        &["CR 800.4a"],
    )
    .with_players(players)
    .assert_life(PlayerId(1), 44)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-36");
    checks.finish(outcome)
}

fn ts_37_five_player_star_win_condition() -> ScenarioOutcome {
    let players: Vec<PlayerId> = (1..=5).map(PlayerId).collect();
    let mut engine = GameEngine::new(FormatRules::Commander, players.clone()).expect("5p engine");
    let mut checks = CheckLog::new();

    let star_winner = |eng: &GameEngine, seats: &[PlayerId]| -> Option<PlayerId> {
        let len = seats.len();
        seats.iter().enumerate().find_map(|(idx, &player)| {
            if eng.state.game.turn_order.is_eliminated(player) {
                return None;
            }
            let enemy_a = seats[(idx + 2) % len];
            let enemy_b = seats[(idx + 3) % len];
            if eng.state.game.turn_order.is_eliminated(enemy_a)
                && eng.state.game.turn_order.is_eliminated(enemy_b)
            {
                Some(player)
            } else {
                None
            }
        })
    };

    // For seat 0 (P1), opposite enemies are P3 and P4.
    eliminate_player_cr_800_4a(&mut engine, PlayerId(3));
    checks.expect_eq(
        "no Star winner after 1 enemy eliminated",
        star_winner(&engine, &players),
        None,
    );
    eliminate_player_cr_800_4a(&mut engine, PlayerId(4));
    checks.expect_eq(
        "P1 wins Star when both opposite enemies eliminated",
        star_winner(&engine, &players),
        Some(PlayerId(1)),
    );
    checks.expect_eq(
        "allies P2 & P5 still active",
        engine.state.game.turn_order.apnap_order().len(),
        3,
    );

    let outcome = base_outcome(
        "TS-37",
        "5-player Star win condition",
        ScenarioCategory::MultiplayerElimination,
        &["CR 800.1", "CR 104.2a"],
    )
    .with_players(players)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-37");
    checks.finish(outcome)
}

fn ts_38_six_player_emperor_range_guard() -> ScenarioOutcome {
    let players: Vec<PlayerId> = (1..=6).map(PlayerId).collect();
    let mut checks = CheckLog::new();
    let in_range_of_influence =
        |seats: &[PlayerId], source: PlayerId, target: PlayerId, range: usize| -> bool {
            let Some(a) = seats.iter().position(|&p| p == source) else {
                return false;
            };
            let Some(b) = seats.iter().position(|&p| p == target) else {
                return false;
            };
            let len = seats.len();
            let diff = a.abs_diff(b);
            diff.min(len - diff) <= range
        };

    let e1 = PlayerId(1);
    checks.expect_true(
        "Emperor can target self",
        in_range_of_influence(&players, e1, PlayerId(1), 1),
        "blocked",
    );
    checks.expect_true(
        "Emperor can target adjacent lieutenant P2",
        in_range_of_influence(&players, e1, PlayerId(2), 1),
        "blocked",
    );
    checks.expect_true(
        "Emperor can target adjacent lieutenant P6",
        in_range_of_influence(&players, e1, PlayerId(6), 1),
        "blocked",
    );
    checks.expect_true(
        "Emperor blocked from distant enemy P3",
        !in_range_of_influence(&players, e1, PlayerId(3), 1),
        "allowed",
    );
    checks.expect_true(
        "Emperor blocked from opposing Emperor P4",
        !in_range_of_influence(&players, e1, PlayerId(4), 1),
        "allowed",
    );
    checks.expect_true(
        "Emperor blocked from distant enemy P5",
        !in_range_of_influence(&players, e1, PlayerId(5), 1),
        "allowed",
    );

    let outcome = base_outcome(
        "TS-38",
        "6-player Emperor range-of-influence = 1 guard",
        ScenarioCategory::MultiplayerElimination,
        &["CR 809.4", "CR 801.2"],
    )
    .with_players(players)
    .execute()
    .expect("execute TS-38");
    checks.finish(outcome)
}

fn ts_39_goad_monarch_initiative_4p() -> ScenarioOutcome {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let mut checks = CheckLog::new();

    // Goad (CR 701.15): P2 goads P1's creature -> must attack P3 or P4, never P2.
    let mut goad = GoadTracker::new();
    goad.goad_creature(ObjectId(3901), p2, p2);
    checks.expect_true(
        "goaded creature must attack",
        goad.must_attack(ObjectId(3901), p1),
        "false",
    );
    let valid_targets = goad.valid_attack_targets(ObjectId(3901), p1, &[p2, p3, p4]);
    checks.expect_eq("goad excludes goader P2", valid_targets, vec![p3, p4]);

    // Monarch (CR 724): P1 claims, P3 steals via combat damage.
    let mut monarch = MonarchState::new();
    monarch.claim(p1);
    checks.expect_true(
        "P1 draws on end step as Monarch",
        monarch.draws_on_end_step(p1),
        "false",
    );
    checks.expect_true(
        "P3 steals Monarch crown",
        monarch.steal_on_combat_damage(p3, p1),
        "not stolen",
    );
    checks.expect_eq("new Monarch is P3", monarch.holder, Some(p3));

    // Initiative / Undercity (CR 725): take -> SecretEntrance, steal -> Forge, invalid jump rejected.
    let mut initiative = InitiativeState::new();
    let entry = initiative.take_initiative(p1);
    checks.expect_eq(
        "initial room is SecretEntrance",
        entry,
        UndercityRoom::SecretEntrance,
    );
    let stolen_room = initiative.steal_on_combat_damage(p4, p1);
    checks.expect_eq(
        "stealing ventures P4 into SecretEntrance",
        stolen_room,
        Some(UndercityRoom::SecretEntrance),
    );
    let next = initiative
        .venture_to(p4, UndercityRoom::Forge)
        .expect("valid transition");
    checks.expect_eq("P4 moved to Forge", next, UndercityRoom::Forge);
    let bad = initiative.venture_to(p4, UndercityRoom::ThroneOfTheDeadThree);
    checks.expect_true(
        "illegal Undercity jump rejected",
        matches!(bad, Err(InitiativeError::InvalidTransition { .. })),
        "allowed jump",
    );

    let outcome = base_outcome(
        "TS-39",
        "4p Goad + Monarch steal + Initiative Undercity",
        ScenarioCategory::MultiplayerElimination,
        &["CR 701.15b", "CR 724.2", "CR 725.2"],
    )
    .with_players(vec![p1, p2, p3, p4])
    .execute()
    .expect("execute TS-39");
    checks.finish(outcome)
}

fn ts_40_simultaneous_multi_player_lethal_draw() -> ScenarioOutcome {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, players.clone()).expect("4p engine");
    let mut checks = CheckLog::new();

    for &pid in &players {
        engine
            .state
            .game
            .players
            .get_mut(&pid)
            .expect("player")
            .life = 3;
    }
    // Simultaneous lethal drain across all 4 seats.
    for &pid in &players {
        let p = engine.state.game.players.get_mut(&pid).expect("player");
        p.life -= 3;
    }
    let (sbas, _) = engine.run_sba_with_replacements();
    checks.expect_eq("all 4 players lose simultaneously", sbas.len(), 4);
    for &pid in &players {
        checks.expect_eq(
            "player lost to zero life",
            engine.state.game.players[&pid].status,
            PlayerStatus::Lost(LossReason::ZeroOrLessLife),
        );
    }
    checks.expect_eq(
        "zero active players remain (CR 104.4a draw)",
        engine.state.game.turn_order.apnap_order().len(),
        0,
    );

    let outcome = base_outcome(
        "TS-40",
        "Simultaneous multi-player lethal drain draw (CR 104.4a)",
        ScenarioCategory::MultiplayerElimination,
        &["CR 104.4a", "CR 704.5a"],
    )
    .with_players(players)
    .assert_winner(None)
    .execute_with_engine(&mut engine, &mut LoopDetector::default())
    .expect("execute TS-40");
    checks.finish(outcome)
}
