#![forbid(unsafe_code)]
//! E2E tests for CR 601.2f ordered total-cost pipeline and "as though" casting permissions.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::actions::{
    AbilityEffectKind, ActionLegality, AsThoughCastPermission, CardKind, CastCostOverrides,
    ExtendedCastRequest, GameAction, GameEngine, IllegalityReason, ObjectMetadata, SpellTiming,
    TargetRequirement,
};
use ef_mtg_rules::combat::{CommanderStatus, SummoningSickness};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::mana::{
    Color, ColorIdentity, CostPaymentChoices, CostPipelineSpec, ManaCost, ManaPool,
    ManaSpendFilter, ManaSymbol, ManaUnit, TRINISPHERE_MINIMUM_MANA, compute_total_cost_cr601_2f,
};
use ef_mtg_rules::stack::{
    AsThoughCastMetadata, SpellResolutionDestination, Stack, StackItem, StackItemKind,
};
use ef_mtg_rules::state::FormatRules;
use ef_mtg_rules::turn::Phase;
use ef_mtg_rules::zones::ZoneKind;

fn make_spell(
    object_id: u64,
    owner: PlayerId,
    name: &str,
    kind: CardKind,
    timing: SpellTiming,
    mana_cost: ManaCost,
    effect: Option<AbilityEffectKind>,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("card_{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing,
        mana_cost,
        mana_production: Vec::new(),
        power_toughness: if kind == CardKind::Creature {
            Some((2, 2))
        } else {
            None
        },
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: effect,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec![format!("{kind:?}")],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn setup_two_player_engine() -> (GameEngine, PlayerId, PlayerId) {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("engine init");
    engine.state.game.phase = Phase::PrecombatMain;
    engine.state.game.priority.grant_to_active(p1);
    (engine, p1, p2)
}

#[test]
fn cr601_2f_ordering_increaser_reducer_then_trinisphere_floor() {
    // Base {R}, +1 tax, -2 generic reducer => {R} (mv 1), then Trinisphere floor raises to {2}{R} (mv 3).
    let spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
        cost_increasers: vec![1],
        cost_reducers_generic: vec![2],
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        ..CostPipelineSpec::default()
    };
    let computed = compute_total_cost_cr601_2f(&spec, &CostPaymentChoices::default());
    assert_eq!(computed.total_increases, 1);
    assert_eq!(computed.total_reductions_generic, 2);
    assert_eq!(computed.minimum_floor_added, 2);
    assert_eq!(computed.mana_value_locked, 3);
    assert_eq!(
        computed.pre_payment_cost.symbols,
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Red)]
    );
    assert_eq!(computed.total_mana_cost, computed.pre_payment_cost);
}

#[test]
fn cr601_2f_alternative_kicker_commander_tax_and_colored_reduction() {
    // Base {5}{U}{U} replaced by alternative {1}{U}, kicked 2x ({1}{R} each),
    // commander cast 2 previous times (+4 generic), red reducer removes 1 R pip (clamped),
    // generic reducer removes 2 generic => {5}{U}{R} (mv 7).
    let mut colored_reducers = BTreeMap::new();
    let _ = colored_reducers.insert(Color::Red, 1);
    let _ = colored_reducers.insert(Color::Green, 5);

    let spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![
            ManaSymbol::Generic(5),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ]),
        alternative_cost: Some(ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
        ])),
        additional_costs: vec![ManaCost::new(vec![ManaSymbol::Generic(1)])],
        kicker_cost: Some(ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Red),
        ])),
        previous_commander_casts: 2,
        cost_increasers: vec![1],
        cost_reducers_generic: vec![2],
        cost_reducers_colored: colored_reducers,
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        spend_filter: ManaSpendFilter::Strict,
    };
    let choices = CostPaymentChoices {
        kicker_count: 2,
        ..CostPaymentChoices::default()
    };
    let computed = compute_total_cost_cr601_2f(&spec, &choices);
    // Generic: 1 (alt) + 1 (add) + 2 (kicker) + 4 (tax) + 1 (inc) - 2 (red) = 7.
    // Colored: U, R, R - 1 R = U, R.
    assert_eq!(computed.commander_tax, 4);
    assert_eq!(computed.total_reductions_colored, 1);
    assert_eq!(computed.minimum_floor_added, 0);
    assert_eq!(computed.mana_value_locked, 9);
    assert_eq!(
        computed.total_mana_cost.symbols,
        vec![
            ManaSymbol::Generic(7),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Red),
        ]
    );
}

#[test]
fn cr601_2f_affinity_before_floor_convoke_delve_phyrexian_after_floor() {
    // {X}{G}{W}{P/B}{P/U} with X=2 => {2}{G}{W}{P/B}{P/U}.
    // Affinity=4 drops generic 2 -> 0 (mv 4). No floor added (4 >= 3).
    // Payment-time: 1 Phyrexian paid with 2 life, 1 green Convoke creature,
    // 1 generic Convoke creature (no generic left -> unused).
    let spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![
            ManaSymbol::VariableX,
            ManaSymbol::Colored(Color::Green),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Phyrexian(Color::Black),
            ManaSymbol::Phyrexian(Color::Blue),
        ]),
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        ..CostPipelineSpec::default()
    };
    let choices = CostPaymentChoices {
        x_value: 2,
        affinity_count: 4,
        phyrexian_life_payments: 1,
        convoke_colors: vec![Color::Green],
        convoke_generic: 2,
        delve_count: 2,
        ..CostPaymentChoices::default()
    };
    let computed = compute_total_cost_cr601_2f(&spec, &choices);
    assert_eq!(computed.affinity_reduction, 2);
    assert_eq!(computed.mana_value_locked, 4);
    assert_eq!(computed.phyrexian_life_paid, 1);
    assert_eq!(computed.life_payment_required, 2);
    assert_eq!(computed.convoke_applied, 1);
    assert_eq!(computed.delve_applied, 0);
    assert_eq!(
        computed.total_mana_cost.symbols,
        vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Phyrexian(Color::Blue)
        ]
    );

    // Trinisphere vs Delve: {4} with affinity 4 -> {0} -> Trinisphere raises to {3},
    // then Delve pays all 3 generic mana (leaving {0} mana to spend from pool!).
    let delve_spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![ManaSymbol::Generic(4)]),
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        ..CostPipelineSpec::default()
    };
    let delve_choices = CostPaymentChoices {
        affinity_count: 4,
        delve_count: 5,
        ..CostPaymentChoices::default()
    };
    let delve_computed = compute_total_cost_cr601_2f(&delve_spec, &delve_choices);
    assert_eq!(delve_computed.affinity_reduction, 4);
    assert_eq!(delve_computed.minimum_floor_added, 3);
    assert_eq!(delve_computed.mana_value_locked, 3);
    assert_eq!(delve_computed.delve_applied, 3);
    assert!(delve_computed.total_mana_cost.symbols.is_empty());
}

#[test]
fn cr601_2f_strict_saturating_arithmetic_no_overflow_or_underflow() {
    let spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![ManaSymbol::Generic(u32::MAX), ManaSymbol::VariableX]),
        kicker_cost: Some(ManaCost::new(vec![
            ManaSymbol::Generic(u32::MAX),
            ManaSymbol::Colored(Color::Black),
        ])),
        previous_commander_casts: u32::MAX,
        cost_increasers: vec![u32::MAX, u32::MAX],
        cost_reducers_generic: vec![0],
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        spend_filter: ManaSpendFilter::Strict,
        ..CostPipelineSpec::default()
    };
    let choices = CostPaymentChoices {
        x_value: u32::MAX,
        kicker_count: u32::MAX,
        phyrexian_life_payments: u32::MAX,
        ..CostPaymentChoices::default()
    };
    let computed = compute_total_cost_cr601_2f(&spec, &choices);
    assert_eq!(computed.commander_tax, u32::MAX);
    assert_eq!(computed.total_increases, u32::MAX);
    assert_eq!(computed.mana_value_locked, u32::MAX);
    assert_eq!(computed.phyrexian_life_paid, 0);
    assert_eq!(computed.life_payment_required, 0);

    // Massive generic reduction clamps at 0 then Trinisphere restores 3.
    let underflow_spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        cost_reducers_generic: vec![u32::MAX, u32::MAX],
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        ..CostPipelineSpec::default()
    };
    let underflow_computed =
        compute_total_cost_cr601_2f(&underflow_spec, &CostPaymentChoices::default());
    assert_eq!(underflow_computed.minimum_floor_added, 3);
    assert_eq!(underflow_computed.mana_value_locked, 3);
    assert_eq!(
        underflow_computed.total_mana_cost.symbols,
        vec![ManaSymbol::Generic(3)]
    );
}

#[test]
fn any_color_mana_filter_pays_colored_but_respects_colorless_pip() {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Green), 3);

    let colored_cost = ManaCost::new(vec![
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Hybrid(Color::White, Color::Black),
        ManaSymbol::Phyrexian(Color::Red),
    ]);
    assert!(
        pool.spend_cost_with_filter(&colored_cost, ManaSpendFilter::Strict)
            .is_err()
    );
    assert_eq!(pool.total(), 3);

    let mut strict_copy = pool;
    assert!(
        strict_copy
            .spend_cost_with_filter(&colored_cost, ManaSpendFilter::AnyColor)
            .is_ok()
    );
    assert!(strict_copy.is_empty());

    // Strictly colorless {C} still requires actual colorless mana even under AnyColor.
    let colorless_cost = ManaCost::new(vec![
        ManaSymbol::Colorless,
        ManaSymbol::Colored(Color::Blue),
    ]);
    assert!(
        pool.spend_cost_with_filter(&colorless_cost, ManaSpendFilter::AnyColor)
            .is_err()
    );
    assert_eq!(pool.total(), 3);

    pool.add(ManaUnit::Colorless, 1);
    assert!(
        pool.spend_cost_with_filter(&colorless_cost, ManaSpendFilter::AnyColor)
            .is_ok()
    );
    assert_eq!(pool.green, 2);
    assert_eq!(pool.colorless, 0);
}

#[test]
fn flashback_graveyard_cast_uses_alt_cost_and_exiles_on_resolution() {
    let (mut engine, p1, _p2) = setup_two_player_engine();
    let spell = make_spell(
        101,
        p1,
        "Spark Bolt",
        CardKind::Sorcery,
        SpellTiming::Sorcery,
        ManaCost::new(vec![
            ManaSymbol::Generic(3),
            ManaSymbol::Colored(Color::Red),
        ]),
        Some(AbilityEffectKind::GainLife(3)),
    );
    engine.register_card_in_zone(spell, ZoneKind::Graveyard, Some(p1));

    // Without Flashback permission, casting from graveyard is illegal.
    let req = ExtendedCastRequest {
        object_id: ObjectId(101),
        targets: Vec::new(),
        from_zone: ZoneKind::Graveyard,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices::default(),
    };
    assert_eq!(
        engine.explain_extended_cast_legality(p1, &req),
        ActionLegality::Illegal(IllegalityReason::ObjectNotInZone)
    );

    // Grant Flashback cost {1}{R} with exile replacement flag.
    engine.add_as_though_permission(AsThoughCastPermission::flashback(
        p1,
        ObjectId(101),
        ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Red),
        ]),
    ));
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::Red), 2);

    let (_res, computed) = engine
        .apply_extended_cast(p1, req)
        .expect("flashback cast legal");
    assert_eq!(computed.mana_value_locked, 2);
    let top = engine.state.game.stack.peek().expect("stack item");
    assert!(engine.state.game.stack.exile_instead_of_graveyard(top.id));

    // Resolve spell -> goes to Exile instead of Graveyard.
    let _ = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve");
    assert_eq!(engine.state.game.players[&p1].life, 23);
    let in_graveyard = engine
        .state
        .game
        .zones
        .values()
        .any(|z| z.kind() == ZoneKind::Graveyard && z.contains(ObjectId(101)));
    let in_exile = engine
        .state
        .game
        .zones
        .values()
        .any(|z| z.kind() == ZoneKind::Exile && z.contains(ObjectId(101)));
    assert!(!in_graveyard);
    assert!(in_exile);
}

#[test]
fn top_of_library_flash_override_and_any_color_cast_end_to_end() {
    let (mut engine, p1, p2) = setup_two_player_engine();

    // Put buried card first, then top card on p1's library.
    let buried = make_spell(
        201,
        p1,
        "Buried Tome",
        CardKind::Sorcery,
        SpellTiming::Sorcery,
        ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        Some(AbilityEffectKind::GainLife(1)),
    );
    let top_card = make_spell(
        202,
        p1,
        "Top Oracle",
        CardKind::Sorcery,
        SpellTiming::Sorcery,
        ManaCost::new(vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::White),
        ]),
        Some(AbilityEffectKind::GainLife(2)),
    );
    engine.register_card_in_zone(buried, ZoneKind::Library, Some(p1));
    engine.register_card_in_zone(top_card, ZoneKind::Library, Some(p1));

    // Grant cast-from-top + Flash override + spend mana as any color.
    engine.add_as_though_permission(AsThoughCastPermission::cast_from_top_of_library(p1, None));
    engine.add_as_though_permission(AsThoughCastPermission::instant_speed_override(p1, None));
    engine.add_as_though_permission(AsThoughCastPermission::spend_mana_as_any_color(p1, None));

    // Move to opponent's priority window (non-main phase) and give p1 priority.
    engine.state.game.phase = Phase::Beginning(ef_mtg_rules::turn::BeginningStep::Upkeep);
    engine.state.game.priority.grant_to_active(p1);
    let _ = p2;

    // Buried card cannot be cast from library.
    let buried_req = ExtendedCastRequest {
        object_id: ObjectId(201),
        targets: Vec::new(),
        from_zone: ZoneKind::Library,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices::default(),
    };
    assert_eq!(
        engine.explain_extended_cast_legality(p1, &buried_req),
        ActionLegality::Illegal(IllegalityReason::ObjectNotInZone)
    );

    // Top card is castable during Upkeep using only red mana!
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::Red), 2);
    let top_req = ExtendedCastRequest {
        object_id: ObjectId(202),
        targets: Vec::new(),
        from_zone: ZoneKind::Library,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices::default(),
    };
    let (_res, computed) = engine
        .apply_extended_cast(p1, top_req)
        .expect("top of library flash any-color cast");
    assert_eq!(computed.spend_filter, ManaSpendFilter::AnyColor);
    assert!(engine.state.game.players[&p1].mana_pool.is_empty());

    let top = engine.state.game.stack.peek().expect("stack item");
    let meta = engine
        .state
        .game
        .stack
        .item_metadata(top.id)
        .expect("stack meta");
    assert_eq!(meta.source_zone, Some(ZoneKind::Library));
    assert!(meta.used_flash_override);
    assert!(meta.used_any_color_mana);
    assert_eq!(
        meta.resolution_destination(),
        SpellResolutionDestination::Default
    );

    // Resolve -> normal spell goes to graveyard (not exile).
    let _ = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve");
    assert_eq!(engine.state.game.players[&p1].life, 22);
    let in_graveyard = engine
        .state
        .game
        .zones
        .values()
        .any(|z| z.kind() == ZoneKind::Graveyard && z.contains(ObjectId(202)));
    assert!(in_graveyard);
}

#[test]
fn extended_cast_phyrexian_life_payment_and_stack_metadata_cleanup() {
    let (mut engine, p1, _p2) = setup_two_player_engine();
    let spell = make_spell(
        301,
        p1,
        "Phyrexian Surge",
        CardKind::Instant,
        SpellTiming::Instant,
        ManaCost::new(vec![
            ManaSymbol::Phyrexian(Color::Black),
            ManaSymbol::Phyrexian(Color::Red),
        ]),
        Some(AbilityEffectKind::GainLife(1)),
    );
    engine.register_card_in_zone(spell, ZoneKind::Hand, Some(p1));

    // Pay both Phyrexian pips with life (4 life total), zero mana in pool.
    let req = ExtendedCastRequest {
        object_id: ObjectId(301),
        targets: Vec::new(),
        from_zone: ZoneKind::Hand,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices {
            phyrexian_life_payments: 2,
            ..CostPaymentChoices::default()
        },
    };
    let (_res, computed) = engine
        .apply_extended_cast(p1, req)
        .expect("phyrexian life cast");
    assert_eq!(computed.life_payment_required, 4);
    assert_eq!(engine.state.game.players[&p1].life, 16);

    // Direct Stack metadata cleanup verification.
    let mut stack = Stack::new();
    let item = StackItem {
        id: ObjectId(999),
        kind: StackItemKind::Spell {
            object_id: ObjectId(301),
            controller: p1,
            card_def_id: CardDefId::new("c301"),
        },
    };
    stack.push_with_metadata(
        item,
        AsThoughCastMetadata {
            source_zone: Some(ZoneKind::Graveyard),
            exile_instead_of_graveyard: true,
            used_flash_override: false,
            used_any_color_mana: false,
        },
    );
    assert!(stack.exile_instead_of_graveyard(ObjectId(999)));
    let _ = stack.pop();
    assert!(!stack.exile_instead_of_graveyard(ObjectId(999)));
    assert!(stack.item_metadata(ObjectId(999)).is_none());
}

#[test]
fn game_action_cast_spell_respects_flash_and_any_color_permissions() {
    let (mut engine, p1, _p2) = setup_two_player_engine();
    let sorcery = make_spell(
        401,
        p1,
        "Orrery Relic",
        CardKind::Sorcery,
        SpellTiming::Sorcery,
        ManaCost::new(vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Green),
        ]),
        Some(AbilityEffectKind::GainLife(2)),
    );
    engine.register_card_in_zone(sorcery, ZoneKind::Hand, Some(p1));
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::Black), 2);
    engine.state.game.phase = Phase::Ending(ef_mtg_rules::turn::EndingStep::End);
    engine.state.game.priority.grant_to_active(p1);

    let action = GameAction::CastSpell {
        object_id: ObjectId(401),
        targets: Vec::new(),
        from_command_zone: false,
    };
    assert_eq!(
        engine.explain_action_legality(p1, &action),
        ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed)
    );

    engine.add_as_though_permission(AsThoughCastPermission::instant_speed_override(
        p1,
        Some(ObjectId(401)),
    ));
    engine.add_as_though_permission(AsThoughCastPermission::spend_mana_as_any_color(
        p1,
        Some(ObjectId(401)),
    ));
    assert_eq!(
        engine.explain_action_legality(p1, &action),
        ActionLegality::Legal
    );
    let _ = engine.apply_action(p1, action).expect("cast succeeds");
    let top = engine.state.game.stack.peek().expect("stack item");
    let meta = engine
        .state
        .game
        .stack
        .item_metadata(top.id)
        .expect("metadata");
    assert!(meta.used_flash_override);
    assert!(meta.used_any_color_mana);
    assert!(engine.state.game.players[&p1].mana_pool.is_empty());
}
