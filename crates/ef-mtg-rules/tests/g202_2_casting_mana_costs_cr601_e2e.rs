//! Wave G202.2 clean-room casting, mana, cost-payment, modal, and CR 118/601/602/605/700.2/701 audit suite.
//!
//! Exercises 32 deterministic scenarios across 4 clusters:
//! 1. CR 118 & CR 601.2f cost lock-in: Trinisphere floor, alternative/additional costs, X & free-cast,
//!    Phyrexian life/mana, Convoke, Delve, Affinity, Improvise, Emerge, Undaunted, and Assist.
//! 2. CR 601.2a-i engine casting & mana pool: strictly colorless `{C}` shortage reporting fix,
//!    Flashback/top-of-library/any-color permissions, hybrid backtracking, Manual policy,
//!    step-end emptying (CR 500.4), illegal-action rollback, and rewind checkpoints.
//! 3. CR 602 activated abilities & CR 605 mana abilities: `{T}`/`{Q}` summoning sickness (CR 302.6),
//!    per-turn activation caps (CR 602.5b), mana-ability timing exemptions, Split Second (CR 702.61),
//!    and snow/restricted mana provenance tracking.
//! 4. CR 700.2 modal spells & CR 701/702 casting actions: Entwine/Escalate (incl. double-charge
//!    rejection fix), Spree/Buyback/Squad, Splice, Plot/Foretell, MDFC, Cycling/Transmute,
//!    Escape/Disturb/Flashback exit routing, and Devotion/Domain/Converge.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::actions::{
    AbilityEffectKind, AbilityPlayableBlocker, AbilityTimingKind, ActionLegality,
    ActivatedAbilityRequirements, AsThoughCastPermission, CardKind, CastCostOverrides,
    ExtendedCastRequest, GameAction, GameEngine, IllegalityReason, ModalChoiceError,
    ModalChoiceSelection, ModalSpellSpec, ObjectMetadata, PlayableAbilityContext,
    SourceControlStatus, SpellModeDef, SpellTiming, TapCostKind, TargetRequirement,
    evaluate_playable_ability, validate_and_execute_modal_choice,
};
use ef_mtg_rules::combat::{CommanderStatus, SummoningSickness};
use ef_mtg_rules::g157_layers_flashback_sagas::{
    GraveyardCastExitReason, GraveyardCastKind, cast_from_graveyard,
    graveyard_cast_exit_destination,
};
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::{
    ExiledPlanCard, ExiledPlanError, MdfcCardSpec, MdfcChoice, MdfcError, cast_or_play_mdfc,
};
use ef_mtg_rules::g161_planeswalkers_triggers_mana_crew::{
    ManaPersistence, ManaSpendRestriction, SpellCategory,
};
use ef_mtg_rules::g163_monarch_emblems_companion_kicker::{
    AdditionalCostChoice, AdditionalCostError, AdditionalCostSpec, resolve_additional_costs,
};
use ef_mtg_rules::g166_banding_splice_delirium_counters::{SpliceError, splice_onto_spell};
use ef_mtg_rules::g167_devotion_dredge_cycling_regen::{
    BasicLandType, activate_cycling, activate_transmute, affinity_generic_cost,
    converge_colors_spent, devotion_to, domain_count,
};
use ef_mtg_rules::g168_mutate_daynight_dungeons_costs::{
    AssistError, ImproviseError, PhyrexianChoice, PhyrexianPaymentError, SplitSecondActionKind,
    check_action_under_split_second, compute_emerge_cost, compute_improvise_cost,
    compute_undaunted_cost, pay_cost_with_phyrexian, resolve_assist_cost,
};
use ef_mtg_rules::g173_triggers_copies_casting_sba::{
    CastTimingKind, CastingRuleError, compute_cr601_2f_total_generic, resolve_free_cast_x,
    validate_alternative_cost_count, validate_cast_timing,
};
use ef_mtg_rules::g174_replacement_copy_mana_multiplayer::{
    AlternateCostPayment, ManaAbilityCandidateKind, ManaAbilityTimingVerdict, TrackedManaPool,
    TrackedSpellCost, check_mana_ability_cr605, resolve_mana_ability_under_split_second,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::mana::{
    Color, ColorIdentity, CostPaymentChoices, CostPipelineSpec, ManaAutoPaymentPolicy, ManaCost,
    ManaError, ManaPool, ManaSpendFilter, ManaSymbol, ManaUnit, TRINISPHERE_MINIMUM_MANA,
    compute_total_cost_cr601_2f,
};
use ef_mtg_rules::state::{FormatRules, TapState};
use ef_mtg_rules::turn::{BeginningStep, Phase};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn cost(symbols: Vec<ManaSymbol>) -> ManaCost {
    ManaCost::new(symbols)
}

fn pool_of(units: &[(ManaUnit, u32)]) -> ManaPool {
    let mut pool = ManaPool::new();
    for &(unit, amt) in units {
        pool.add(unit, amt);
    }
    pool
}

fn card_meta(
    id: u64,
    owner: u32,
    name: &str,
    kind: CardKind,
    timing: SpellTiming,
    mana_cost: ManaCost,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(name),
        name: name.to_owned(),
        owner: PlayerId(owner),
        controller: PlayerId(owner),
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
        spell_effect: if kind == CardKind::Instant || kind == CardKind::Sorcery {
            Some(AbilityEffectKind::GainLife(1))
        } else {
            None
        },
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec![format!("{kind:?}")],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn modal_mode(idx: usize, label: &str) -> SpellModeDef {
    SpellModeDef {
        index: idx,
        label: label.to_owned(),
        target_requirement: TargetRequirement::None,
        effect: AbilityEffectKind::GainLife(1),
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: CR 118 & CR 601.2f Costs, Trinisphere & Payment Substitutions
// ---------------------------------------------------------------------------

fn cm01_cr601_2f_pipeline_order_alt_kicker_tax_inc_red_floor() -> String {
    let spec = CostPipelineSpec {
        base_cost: cost(vec![
            ManaSymbol::Generic(4),
            ManaSymbol::Colored(Color::Blue),
        ]),
        alternative_cost: Some(cost(vec![
            ManaSymbol::VariableX,
            ManaSymbol::Colored(Color::Blue),
        ])),
        additional_costs: vec![cost(vec![ManaSymbol::Generic(1)])],
        kicker_cost: Some(cost(vec![ManaSymbol::Colored(Color::Red)])),
        previous_commander_casts: 1,
        cost_increasers: vec![1],
        cost_reducers_generic: vec![2],
        cost_reducers_colored: BTreeMap::from([(Color::Blue, 1)]),
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        spend_filter: ManaSpendFilter::Strict,
    };
    let choices = CostPaymentChoices {
        x_value: 2,
        kicker_count: 1,
        affinity_count: 3,
        ..CostPaymentChoices::default()
    };
    // alt: X(2)+U, +add(1), +kicker(R), +tax(2), +inc(1) => {6}{U}{R}
    // -red_colored(U), -red_generic(2), -affinity(3) => {1}{R} (mv 2)
    // trinisphere floor(3) => adds {1} => {2}{R} (mv 3)
    let out = compute_total_cost_cr601_2f(&spec, &choices);
    assert_eq!(out.commander_tax, 2);
    assert_eq!(out.total_increases, 1);
    assert_eq!(out.total_reductions_colored, 1);
    assert_eq!(out.total_reductions_generic, 2);
    assert_eq!(out.affinity_reduction, 3);
    assert_eq!(out.minimum_floor_added, 1);
    assert_eq!(out.mana_value_locked, 3);
    assert_eq!(
        out.total_mana_cost,
        cost(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Red)
        ])
    );
    "c601:pipeline_3".to_owned()
}

fn cm02_trinisphere_floor_helper_and_free_cast_x() -> String {
    assert_eq!(compute_cr601_2f_total_generic(1, 0, 5, 1, true), 2);
    assert_eq!(compute_cr601_2f_total_generic(3, 1, 0, 1, true), 4);
    assert_eq!(compute_cr601_2f_total_generic(1, 0, 5, 0, false), 0);
    assert_eq!(resolve_free_cast_x(true, 7), 0);
    assert_eq!(resolve_free_cast_x(false, 7), 7);
    assert_eq!(
        validate_alternative_cost_count(2),
        Err(CastingRuleError::MultipleAlternativeCosts { count: 2 })
    );
    assert!(validate_alternative_cost_count(1).is_ok());
    "c601:floor_x".to_owned()
}

fn cm03_cast_timing_and_prohibition_checks() -> String {
    assert!(validate_cast_timing(CastTimingKind::Instant, false, false, false).is_ok());
    assert_eq!(
        validate_cast_timing(CastTimingKind::Sorcery, false, false, false),
        Err(CastingRuleError::RequiresSorcerySpeed)
    );
    assert!(validate_cast_timing(CastTimingKind::Sorcery, false, true, false).is_ok());
    assert_eq!(
        validate_cast_timing(CastTimingKind::Instant, true, true, true),
        Err(CastingRuleError::CastingProhibited)
    );
    "c601:timing".to_owned()
}

fn cm04_phyrexian_convoke_delve_payment_order() -> String {
    let spec = CostPipelineSpec {
        base_cost: cost(vec![
            ManaSymbol::Generic(4),
            ManaSymbol::Colorless,
            ManaSymbol::Colored(Color::Green),
            ManaSymbol::Hybrid(Color::White, Color::Blue),
            ManaSymbol::Phyrexian(Color::Black),
            ManaSymbol::Phyrexian(Color::Red),
        ]),
        ..CostPipelineSpec::default()
    };
    let choices = CostPaymentChoices {
        phyrexian_life_payments: 1,
        convoke_colors: vec![Color::Green, Color::White],
        convoke_generic: 1,
        delve_count: 5,
        ..CostPaymentChoices::default()
    };
    let out = compute_total_cost_cr601_2f(&spec, &choices);
    // 1 phyrexian(B) paid as 2 life; convoke pays G and W/U hybrid plus 1 generic; delve caps at 3 generic.
    // Strictly colorless {C} and remaining Phyrexian(R) stay in final mana cost.
    assert_eq!(out.phyrexian_life_paid, 1);
    assert_eq!(out.life_payment_required, 2);
    assert_eq!(out.convoke_applied, 3);
    assert_eq!(out.delve_applied, 3);
    assert_eq!(
        out.total_mana_cost,
        cost(vec![
            ManaSymbol::Colorless,
            ManaSymbol::Phyrexian(Color::Red)
        ])
    );
    "c601:phy_cvk_dlv".to_owned()
}

fn cm05_phyrexian_atomic_life_boundary_cr119_4() -> String {
    let spell_cost = cost(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Phyrexian(Color::Red),
    ]);
    let mut low_life = 1;
    let mut pool = pool_of(&[(ManaUnit::Colorless, 1)]);
    assert_eq!(
        pay_cost_with_phyrexian(
            &mut pool,
            &mut low_life,
            &spell_cost,
            &[PhyrexianChoice::PayTwoLife],
        ),
        Err(PhyrexianPaymentError::InsufficientLife { available: 1 })
    );
    assert_eq!(pool.total(), 1);
    assert_eq!(low_life, 1);

    let mut exact_life = 2;
    let outcome = pay_cost_with_phyrexian(
        &mut pool,
        &mut exact_life,
        &spell_cost,
        &[PhyrexianChoice::PayTwoLife],
    )
    .expect("exact 2 life allowed by CR 119.4");
    assert_eq!(outcome.remaining_life, 0);
    assert_eq!(outcome.life_paid, 2);
    assert_eq!(pool.total(), 0);

    let mut mismatch_pool = pool_of(&[(ManaUnit::Colored(Color::Red), 2)]);
    let mut life = 20;
    assert!(matches!(
        pay_cost_with_phyrexian(&mut mismatch_pool, &mut life, &spell_cost, &[]),
        Err(PhyrexianPaymentError::ChoiceCountMismatch {
            expected: 1,
            provided: 0
        })
    ));
    "c119:phy_exact".to_owned()
}

fn cm06_improvise_emerge_undaunted_cost_reductions() -> String {
    assert_eq!(
        compute_improvise_cost(3, &[Color::Blue], &[ObjectId(1), ObjectId(1)]),
        Err(ImproviseError::DuplicateArtifact {
            object_id: ObjectId(1)
        })
    );
    assert_eq!(
        compute_improvise_cost(1, &[Color::Blue], &[ObjectId(1), ObjectId(2)]),
        Err(ImproviseError::ExcessArtifactsTapped {
            generic_cost: 1,
            tapped: 2
        })
    );
    let imp = compute_improvise_cost(3, &[Color::Blue], &[ObjectId(1), ObjectId(2)]).unwrap();
    assert_eq!(imp.remaining_generic, 1);
    assert_eq!(imp.preserved_colored, vec![Color::Blue]);

    let em = compute_emerge_cost(6, &[Color::Blue, Color::Blue], 8);
    assert_eq!(em.remaining_generic, 0);
    assert_eq!(em.reduction_applied, 6);
    assert_eq!(compute_undaunted_cost(5, 3), 2);
    assert_eq!(compute_undaunted_cost(2, 5), 0);
    "c702:imp_em_und".to_owned()
}

fn cm07_assist_atomic_split_and_failure_guards() -> String {
    let mut caster = pool_of(&[(ManaUnit::Colorless, 2)]);
    let mut assistant = pool_of(&[(ManaUnit::Colorless, 3)]);
    assert_eq!(
        resolve_assist_cost(4, 5, &mut assistant, &mut caster),
        Err(AssistError::ExceedsGenericCost {
            total_generic: 4,
            requested: 5
        })
    );
    assert_eq!(
        resolve_assist_cost(4, 4, &mut assistant, &mut caster),
        Err(AssistError::InsufficientAssistantMana {
            requested: 4,
            available: 3
        })
    );
    assert_eq!(
        resolve_assist_cost(4, 1, &mut assistant, &mut caster),
        Err(AssistError::InsufficientCasterMana {
            required: 3,
            available: 2
        })
    );
    assert_eq!(caster.total(), 2);
    assert_eq!(assistant.total(), 3);

    let ok = resolve_assist_cost(4, 2, &mut assistant, &mut caster).unwrap();
    assert_eq!(ok.caster_paid, 2);
    assert_eq!(ok.assistant_paid, 2);
    assert_eq!(caster.total(), 0);
    assert_eq!(assistant.total(), 1);
    "c702:assist_ok".to_owned()
}

fn cm08_hybrid_backtracking_and_overflow_atomic() -> String {
    // Pool {W:1, U:1} vs {W/U}{W/B}: naive greedy picks W then fails; backtracking solves via U then W.
    let mut pool = pool_of(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colored(Color::Blue), 1),
    ]);
    let hybrid_cost = cost(vec![
        ManaSymbol::Hybrid(Color::White, Color::Blue),
        ManaSymbol::Hybrid(Color::White, Color::Black),
    ]);
    pool.spend_cost(&hybrid_cost).expect("backtrack succeeds");
    assert!(pool.is_empty());

    let mut ovf = pool_of(&[(ManaUnit::Colorless, 5)]);
    let huge = cost(vec![ManaSymbol::Generic(u32::MAX), ManaSymbol::Generic(1)]);
    assert_eq!(ovf.spend_cost(&huge), Err(ManaError::Overflow));
    assert_eq!(ovf.colorless, 5);
    "c601:hyb_ovf".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: CR 601.2 Engine Casting, `{C}` Fix, As-Though & Rollback
// ---------------------------------------------------------------------------

fn cm09_colorless_pip_shortage_reports_missing_one_fix() -> String {
    let mut engine = GameEngine::new(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("engine init");
    let spell = card_meta(
        100,
        1,
        "Colorless Relic",
        CardKind::Artifact,
        SpellTiming::Sorcery,
        cost(vec![ManaSymbol::Colorless]),
    );
    engine.register_card_in_zone(spell, ZoneKind::Hand, Some(PlayerId(1)));
    engine
        .state
        .game
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana_pool
        .add(ManaUnit::Colored(Color::Blue), 1);
    engine.state.game.phase = Phase::PrecombatMain;

    let req = ExtendedCastRequest {
        object_id: ObjectId(100),
        targets: Vec::new(),
        from_zone: ZoneKind::Hand,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices::default(),
    };
    let legality = engine.explain_extended_cast_legality(PlayerId(1), &req);
    assert_eq!(
        legality,
        ActionLegality::Illegal(IllegalityReason::InsufficientMana {
            missing_generic: 1,
            missing_colored: BTreeMap::new(),
        })
    );
    // Also verify `{2}{C}` with `{U}{U}` reports missing 1, not 0.
    let spell2 = card_meta(
        101,
        1,
        "Eldrazi Drone",
        CardKind::Creature,
        SpellTiming::Sorcery,
        cost(vec![ManaSymbol::Generic(2), ManaSymbol::Colorless]),
    );
    engine.register_card_in_zone(spell2, ZoneKind::Hand, Some(PlayerId(1)));
    engine
        .state
        .game
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana_pool
        .add(ManaUnit::Colored(Color::Blue), 1);
    let req2 = ExtendedCastRequest {
        object_id: ObjectId(101),
        targets: Vec::new(),
        from_zone: ZoneKind::Hand,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices::default(),
    };
    assert_eq!(
        engine.explain_extended_cast_legality(PlayerId(1), &req2),
        ActionLegality::Illegal(IllegalityReason::InsufficientMana {
            missing_generic: 1,
            missing_colored: BTreeMap::new(),
        })
    );
    "fix:colorless_1".to_owned()
}

fn cm10_colorless_pip_succeeds_only_with_actual_colorless() -> String {
    let mut engine = GameEngine::new(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("engine init");
    let spell = card_meta(
        110,
        1,
        "Thought-Knot",
        CardKind::Creature,
        SpellTiming::Sorcery,
        cost(vec![ManaSymbol::Generic(2), ManaSymbol::Colorless]),
    );
    engine.register_card_in_zone(spell, ZoneKind::Hand, Some(PlayerId(1)));
    engine.state.game.phase = Phase::PrecombatMain;
    let pool = &mut engine
        .state
        .game
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana_pool;
    pool.add(ManaUnit::Colorless, 1);
    pool.add(ManaUnit::Colored(Color::Blue), 2);

    let req = ExtendedCastRequest {
        object_id: ObjectId(110),
        targets: Vec::new(),
        from_zone: ZoneKind::Hand,
        cost_overrides: CastCostOverrides {
            mana_spend_filter: Some(ManaSpendFilter::AnyColor),
            ..CastCostOverrides::default()
        },
        payment_choices: CostPaymentChoices::default(),
    };
    let (_, computed) = engine
        .apply_extended_cast(PlayerId(1), req)
        .expect("cast succeeds with {C}+{U}{U}");
    assert_eq!(computed.mana_value_locked, 3);
    assert!(engine.state.game.players[&PlayerId(1)].mana_pool.is_empty());
    "c601:c_paid".to_owned()
}

fn cm11_flashback_exile_flag_does_not_leak_to_hand_cast() -> String {
    let mut engine = GameEngine::new(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("engine init");
    let card = card_meta(
        120,
        1,
        "Faithless Bolt",
        CardKind::Sorcery,
        SpellTiming::Sorcery,
        cost(vec![ManaSymbol::Colored(Color::Red)]),
    );
    engine.register_card_in_zone(card, ZoneKind::Hand, Some(PlayerId(1)));
    engine
        .state
        .as_though_permissions
        .push(AsThoughCastPermission::flashback(
            PlayerId(1),
            ObjectId(120),
            cost(vec![
                ManaSymbol::Generic(2),
                ManaSymbol::Colored(Color::Red),
            ]),
        ));
    let hand_eff = engine.effective_as_though_for_cast(PlayerId(1), ObjectId(120), ZoneKind::Hand);
    assert!(!hand_eff.exile_instead_of_graveyard());
    assert!(hand_eff.alternative_cost.is_none());

    let gy_eff =
        engine.effective_as_though_for_cast(PlayerId(1), ObjectId(120), ZoneKind::Graveyard);
    assert!(gy_eff.exile_instead_of_graveyard());
    assert_eq!(
        gy_eff.alternative_cost,
        Some(cost(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Red)
        ]))
    );
    "c702:fb_scoped".to_owned()
}

fn cm12_top_of_library_and_flash_override_cast() -> String {
    let mut engine = GameEngine::new(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("engine init");
    let card = card_meta(
        130,
        1,
        "Future Creature",
        CardKind::Creature,
        SpellTiming::Sorcery,
        cost(vec![ManaSymbol::Colored(Color::Green)]),
    );
    engine.register_card_in_zone(card, ZoneKind::Library, Some(PlayerId(1)));
    engine.state.game.phase = Phase::Beginning(BeginningStep::Upkeep);
    engine
        .state
        .as_though_permissions
        .push(AsThoughCastPermission::cast_from_top_of_library(
            PlayerId(1),
            None,
        ));
    engine
        .state
        .as_though_permissions
        .push(AsThoughCastPermission::instant_speed_override(
            PlayerId(1),
            Some(ObjectId(130)),
        ));
    engine
        .state
        .game
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana_pool
        .add(ManaUnit::Colored(Color::Green), 1);
    let req = ExtendedCastRequest {
        object_id: ObjectId(130),
        targets: Vec::new(),
        from_zone: ZoneKind::Library,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices::default(),
    };
    let (_, computed) = engine
        .apply_extended_cast(PlayerId(1), req)
        .expect("library flash cast");
    assert_eq!(computed.mana_value_locked, 1);
    assert_eq!(engine.state.game.stack.len(), 1);
    "c601:lib_flash".to_owned()
}

fn cm13_manual_mana_policy_blocks_auto_generic_drain_and_hybrid() -> String {
    let mut pool = pool_of(&[(ManaUnit::Colored(Color::Blue), 2)]);
    let generic_spell = cost(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Blue),
    ]);
    assert_eq!(
        pool.spend_cost_with_policy(
            &generic_spell,
            ManaAutoPaymentPolicy::Manual,
            ManaSpendFilter::Strict,
        ),
        Err(ManaError::ManualPaymentRequired)
    );
    assert_eq!(pool.blue, 2);

    let hybrid = cost(vec![ManaSymbol::Hybrid(Color::Blue, Color::Black)]);
    assert_eq!(
        pool.spend_cost_with_policy(
            &hybrid,
            ManaAutoPaymentPolicy::Manual,
            ManaSpendFilter::Strict,
        ),
        Err(ManaError::ManualPaymentRequired)
    );
    assert_eq!(pool.blue, 2);

    // Exact colored + strictly colorless succeeds in Manual mode.
    let mut exact_pool = pool_of(&[
        (ManaUnit::Colored(Color::Blue), 1),
        (ManaUnit::Colorless, 1),
    ]);
    assert!(
        exact_pool
            .spend_cost_with_policy(
                &generic_spell,
                ManaAutoPaymentPolicy::Manual,
                ManaSpendFilter::Strict,
            )
            .is_ok()
    );
    assert!(exact_pool.is_empty());
    "c601:manual_pol".to_owned()
}

fn cm14_mana_pool_empties_at_step_end_cr500_4() -> String {
    let mut pool = pool_of(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colored(Color::Black), 2),
        (ManaUnit::Colorless, 3),
    ]);
    assert_eq!(pool.total(), 6);
    pool.empty_on_step_end();
    assert!(pool.is_empty());
    "c500:empty_pool".to_owned()
}

fn cm15_illegal_extended_cast_leaves_pool_life_and_zone_unchanged() -> String {
    let mut engine = GameEngine::new(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("engine init");
    let card = card_meta(
        140,
        1,
        "Phyrexian Spell",
        CardKind::Instant,
        SpellTiming::Instant,
        cost(vec![ManaSymbol::Phyrexian(Color::Red)]),
    );
    engine.register_card_in_zone(card, ZoneKind::Hand, Some(PlayerId(1)));
    let p1 = engine.state.game.players.get_mut(&PlayerId(1)).unwrap();
    p1.life = 1;
    p1.mana_pool.add(ManaUnit::Colored(Color::Green), 1);

    let req = ExtendedCastRequest {
        object_id: ObjectId(140),
        targets: Vec::new(),
        from_zone: ZoneKind::Hand,
        cost_overrides: CastCostOverrides::default(),
        payment_choices: CostPaymentChoices {
            phyrexian_life_payments: 1,
            ..CostPaymentChoices::default()
        },
    };
    let err = engine.apply_extended_cast(PlayerId(1), req).unwrap_err();
    assert!(matches!(err, IllegalityReason::InsufficientMana { .. }));
    assert_eq!(engine.state.game.players[&PlayerId(1)].life, 1);
    assert_eq!(engine.state.game.players[&PlayerId(1)].mana_pool.green, 1);
    assert_eq!(engine.state.game.stack.len(), 0);
    "c601:rollback".to_owned()
}

fn cm16_engine_checkpoint_rewind_restores_pre_cast_state() -> String {
    let mut engine = GameEngine::new(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("engine init");
    let card = card_meta(
        150,
        1,
        "Rewind Test",
        CardKind::Instant,
        SpellTiming::Instant,
        cost(vec![ManaSymbol::Colored(Color::Blue)]),
    );
    engine.register_card_in_zone(card, ZoneKind::Hand, Some(PlayerId(1)));
    engine
        .state
        .game
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana_pool
        .add(ManaUnit::Colored(Color::Blue), 1);
    engine.push_checkpoint();
    let _ = engine
        .apply_action(
            PlayerId(1),
            GameAction::CastSpell {
                object_id: ObjectId(150),
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .expect("legal cast");
    assert_eq!(engine.state.game.stack.len(), 1);
    assert!(engine.rewind_to_last_checkpoint());
    assert_eq!(engine.state.game.stack.len(), 0);
    assert_eq!(engine.state.game.players[&PlayerId(1)].mana_pool.blue, 1);
    "c601:checkpoint".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: CR 602 Activated Abilities & CR 605 Mana Abilities
// ---------------------------------------------------------------------------

fn cm17_cr605_mana_ability_classification() -> String {
    assert!(check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        false,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        true,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        false,
        true,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Triggered,
        false,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Static,
        false,
        false,
        true
    ));
    "c605:classify".to_owned()
}

fn cm18_split_second_allows_mana_special_triggered_blocks_others() -> String {
    assert_eq!(
        resolve_mana_ability_under_split_second(true, true),
        ManaAbilityTimingVerdict::ResolvesImmediately
    );
    assert_eq!(
        resolve_mana_ability_under_split_second(false, true),
        ManaAbilityTimingVerdict::BlockedBySplitSecond
    );
    assert!(check_action_under_split_second(true, SplitSecondActionKind::CastSpell).is_err());
    assert!(
        check_action_under_split_second(true, SplitSecondActionKind::ActivatedAbility).is_err()
    );
    assert!(check_action_under_split_second(true, SplitSecondActionKind::ManaAbility).is_ok());
    assert!(check_action_under_split_second(true, SplitSecondActionKind::SpecialAction).is_ok());
    assert!(check_action_under_split_second(true, SplitSecondActionKind::TriggeredAbility).is_ok());
    "c702:split_sec".to_owned()
}

fn cm19_playable_ability_tap_and_untap_summoning_sickness() -> String {
    let ctx = PlayableAbilityContext {
        game_over: false,
        source_status: SourceControlStatus::ControlledOnBattlefield,
        ability_exists: true,
        timing_window: SpellTiming::Instant,
        targets_valid: true,
        mana_pool: ManaPool::new(),
        spend_filter: ManaSpendFilter::Strict,
    };
    let req_tap = ActivatedAbilityRequirements {
        timing: AbilityTimingKind::ManaAbility,
        tap_cost: TapCostKind::Tap,
        mana_cost: ManaCost::default(),
        target_requirement: TargetRequirement::None,
        activations_used_this_turn: 0,
        activation_limit_per_turn: None,
        is_creature: true,
        tap_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Sick,
        has_haste: false,
    };
    let r1 = evaluate_playable_ability(&ctx, &req_tap);
    assert!(!r1.playable);
    assert_eq!(r1.blockers, vec![AbilityPlayableBlocker::SummoningSickness]);

    let mut req_untap = req_tap.clone();
    req_untap.tap_cost = TapCostKind::Untap;
    req_untap.tap_state = TapState::Tapped;
    let r2 = evaluate_playable_ability(&ctx, &req_untap);
    assert_eq!(r2.blockers, vec![AbilityPlayableBlocker::SummoningSickness]);

    req_untap.has_haste = true;
    assert!(evaluate_playable_ability(&ctx, &req_untap).playable);
    "c602:sick_tq".to_owned()
}

fn cm20_playable_ability_mana_exemption_and_activation_limit() -> String {
    let ctx = PlayableAbilityContext {
        game_over: false,
        source_status: SourceControlStatus::ControlledOnBattlefield,
        ability_exists: true,
        timing_window: SpellTiming::Instant,
        targets_valid: true,
        mana_pool: pool_of(&[(ManaUnit::Colored(Color::Blue), 1)]),
        spend_filter: ManaSpendFilter::Strict,
    };
    let req = ActivatedAbilityRequirements {
        timing: AbilityTimingKind::Sorcery,
        tap_cost: TapCostKind::Tap,
        mana_cost: cost(vec![ManaSymbol::Colorless]),
        target_requirement: TargetRequirement::None,
        activations_used_this_turn: 1,
        activation_limit_per_turn: Some(1),
        is_creature: false,
        tap_state: TapState::Tapped,
        summoning_sickness: SummoningSickness::Ready,
        has_haste: false,
    };
    let rep = evaluate_playable_ability(&ctx, &req);
    assert!(!rep.playable);
    assert_eq!(
        rep.blockers,
        vec![
            AbilityPlayableBlocker::WrongTimingForSorcerySpeed,
            AbilityPlayableBlocker::AlreadyTapped,
            AbilityPlayableBlocker::ActivationLimitReached { used: 1, limit: 1 },
            AbilityPlayableBlocker::InsufficientMana {
                missing_generic: 1,
                missing_colored: BTreeMap::new(),
            },
        ]
    );
    "c602:multi_blk".to_owned()
}

fn cm21_playable_ability_opponent_control_and_missing_ability() -> String {
    let ctx = PlayableAbilityContext {
        game_over: false,
        source_status: SourceControlStatus::OpponentControlled,
        ability_exists: false,
        timing_window: SpellTiming::Sorcery,
        targets_valid: true,
        mana_pool: ManaPool::new(),
        spend_filter: ManaSpendFilter::Strict,
    };
    let req = ActivatedAbilityRequirements {
        timing: AbilityTimingKind::Instant,
        tap_cost: TapCostKind::None,
        mana_cost: ManaCost::default(),
        target_requirement: TargetRequirement::None,
        activations_used_this_turn: 0,
        activation_limit_per_turn: None,
        is_creature: false,
        tap_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        has_haste: false,
    };
    let rep = evaluate_playable_ability(&ctx, &req);
    assert_eq!(
        rep.blockers,
        vec![
            AbilityPlayableBlocker::NotController,
            AbilityPlayableBlocker::UnknownAbility,
        ]
    );
    "c602:ctrl_unk".to_owned()
}

fn cm22_engine_tap_creature_mana_respects_summoning_sickness() -> String {
    let mut engine = GameEngine::new(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("engine init");
    let mut dork = card_meta(
        160,
        1,
        "Mana Elf",
        CardKind::Creature,
        SpellTiming::Sorcery,
        cost(vec![ManaSymbol::Colored(Color::Green)]),
    );
    dork.mana_production = vec![Color::Green];
    dork.summoning_sickness = SummoningSickness::Sick;
    engine.register_card_in_zone(dork, ZoneKind::Battlefield, None);

    assert_eq!(
        engine.explain_action_legality(
            PlayerId(1),
            &GameAction::TapForMana {
                object_id: ObjectId(160),
                color: Color::Green,
            },
        ),
        ActionLegality::Illegal(IllegalityReason::SummoningSickness)
    );
    "c605:dork_sick".to_owned()
}

fn cm23_tracked_mana_pool_snow_and_restricted_spending() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Green),
        1,
        true,
        ManaSpendRestriction::CreaturesOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    pool.add_tracked(
        ManaUnit::Colored(Color::Red),
        1,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::PersistsAcrossSteps,
    );
    assert_eq!(pool.total_snow(), 1);
    assert_eq!(pool.total_restricted(), 1);

    let bad = pool.pay_spell_with_tracking(
        &TrackedSpellCost {
            spell_categories: &[SpellCategory::InstantOrSorcery],
            generic_required: 0,
            colored_required: &[ManaUnit::Colored(Color::Green)],
            snow_required: 1,
            hybrid_choices: &[],
        },
        &AlternateCostPayment::default(),
        20,
    );
    assert!(bad.is_err());
    assert_eq!(pool.total_snow(), 1);

    let (rec, life) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Creature],
                generic_required: 1,
                colored_required: &[ManaUnit::Colored(Color::Green)],
                snow_required: 1,
                hybrid_choices: &[],
            },
            &AlternateCostPayment::default(),
            20,
        )
        .expect("creature cast succeeds with snow restricted mana");
    assert_eq!(life, 20);
    assert_eq!(rec.snow_spent, 1);
    assert_eq!(rec.restricted_spent, 1);
    assert_eq!(rec.total_mana_spent, 2);
    assert_eq!(pool.total_snow(), 0);
    "c107:snow_restr".to_owned()
}

fn cm24_tracked_mana_pool_excess_alt_reduction_fails_atomically() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colorless,
        3,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let err = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Artifact],
                generic_required: 2,
                colored_required: &[],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &AlternateCostPayment {
                convoke_generic: 1,
                delve_exiled: 1,
                improvise_artifacts: 1,
                ..AlternateCostPayment::default()
            },
            20,
        )
        .unwrap_err();
    assert!(format!("{err}").contains("exceeds"));
    assert_eq!(pool.inner.total(), 3);
    "c601:excess_alt".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: CR 700.2 Modal Spells & CR 701/702 Casting Actions
// ---------------------------------------------------------------------------

fn cm25_modal_entwine_rejects_simultaneous_escalate_double_charge_fix() -> String {
    let spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: Some(cost(vec![ManaSymbol::Generic(2)])),
        escalate_per_extra_mode: Some(cost(vec![ManaSymbol::Generic(1)])),
        modes: vec![modal_mode(0, "M0"), modal_mode(1, "M1")],
    };
    let sel = ModalChoiceSelection {
        chosen_indices: vec![1, 0],
        entwine_paid: true,
        escalate_count: 1,
        available_mana: pool_of(&[(ManaUnit::Colorless, 5)]),
        spend_filter: ManaSpendFilter::Strict,
    };
    assert_eq!(
        validate_and_execute_modal_choice(&spec, &sel),
        Err(ModalChoiceError::EscalateMismatch {
            paid: 1,
            extra_modes: 0
        })
    );

    // Valid Entwine resolves modes in canonical printed ascending order (CR 608.2c).
    let ok_sel = ModalChoiceSelection {
        chosen_indices: vec![1, 0],
        entwine_paid: true,
        escalate_count: 0,
        available_mana: pool_of(&[(ManaUnit::Colorless, 2)]),
        spend_filter: ManaSpendFilter::Strict,
    };
    let ok = validate_and_execute_modal_choice(&spec, &ok_sel).expect("entwine valid");
    assert_eq!(ok.selected_modes[0].index, 0);
    assert_eq!(ok.selected_modes[1].index, 1);
    assert!(ok.remaining_mana.is_empty());
    "fix:modal_no_dbl".to_owned()
}

fn cm26_modal_escalate_and_colorless_shortage_error() -> String {
    let spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: None,
        escalate_per_extra_mode: Some(cost(vec![ManaSymbol::Colorless])),
        modes: vec![modal_mode(0, "A"), modal_mode(1, "B"), modal_mode(2, "C")],
    };
    let sel = ModalChoiceSelection {
        chosen_indices: vec![2, 0],
        entwine_paid: false,
        escalate_count: 1,
        available_mana: pool_of(&[(ManaUnit::Colored(Color::Red), 1)]),
        spend_filter: ManaSpendFilter::Strict,
    };
    assert_eq!(
        validate_and_execute_modal_choice(&spec, &sel),
        Err(ModalChoiceError::InsufficientExtraModeMana {
            missing_generic: 1,
            missing_colored: BTreeMap::new(),
        })
    );
    "c700:esc_c_err".to_owned()
}

fn cm27_additional_costs_spree_buyback_squad_and_guards() -> String {
    let spec = AdditionalCostSpec {
        base_cost: cost(vec![ManaSymbol::Colored(Color::Red)]),
        kicker_cost: Some(cost(vec![ManaSymbol::Generic(1)])),
        multikicker_cost: None,
        entwine_cost: None,
        escalate_cost: None,
        spree_mode_costs: vec![
            cost(vec![ManaSymbol::Generic(1)]),
            cost(vec![ManaSymbol::Colored(Color::Red)]),
        ],
        buyback_cost: Some(cost(vec![ManaSymbol::Generic(2)])),
        squad_cost: Some(cost(vec![ManaSymbol::Generic(1)])),
    };
    let mut pool = pool_of(&[(ManaUnit::Colored(Color::Red), 2), (ManaUnit::Colorless, 4)]);
    let dup = resolve_additional_costs(
        &spec,
        &AdditionalCostChoice {
            kicked: false,
            multikicker_count: 0,
            entwined: false,
            escalate_modes_chosen: 0,
            spree_modes_chosen: vec![0, 0],
            buyback_paid: false,
            squad_count: 0,
        },
        &mut pool,
    );
    assert_eq!(
        dup,
        Err(AdditionalCostError::DuplicateSpreeMode { index: 0 })
    );

    let ok = resolve_additional_costs(
        &spec,
        &AdditionalCostChoice {
            kicked: true,
            multikicker_count: 0,
            entwined: false,
            escalate_modes_chosen: 0,
            spree_modes_chosen: vec![0, 1],
            buyback_paid: true,
            squad_count: 0,
        },
        &mut pool,
    )
    .expect("kicker + spree + buyback");
    assert!(ok.is_kicked);
    assert_eq!(ok.resolution_destination, ZoneKind::Hand);
    assert_eq!(ok.total_mana_value, 6);
    assert!(pool.is_empty());
    "c702:spree_bb".to_owned()
}

fn cm28_splice_onto_matching_subtype_keeps_card_in_hand() -> String {
    let mut pool = pool_of(&[(ManaUnit::Colored(Color::Red), 1), (ManaUnit::Colorless, 2)]);
    assert_eq!(
        splice_onto_spell(
            &cost(vec![ManaSymbol::Colored(Color::Red)]),
            &["Instant"],
            "Arcane",
            &cost(vec![ManaSymbol::Generic(2)]),
            ObjectId(7),
            &mut pool,
        ),
        Err(SpliceError::SubtypeMismatch {
            required: "Arcane".to_owned()
        })
    );
    let ok = splice_onto_spell(
        &cost(vec![ManaSymbol::Colored(Color::Red)]),
        &["Arcane"],
        "Arcane",
        &cost(vec![ManaSymbol::Generic(2)]),
        ObjectId(7),
        &mut pool,
    )
    .expect("splice succeeds");
    assert!(ok.card_remained_in_hand);
    assert_eq!(ok.total_mana_value, 3);
    assert!(pool.is_empty());
    "c702:splice".to_owned()
}

fn cm29_plot_and_foretell_timing_and_turn_rules() -> String {
    let mut plotted = ExiledPlanCard::plot(ObjectId(1), PlayerId(1), 2);
    assert_eq!(
        plotted.cast_from_exile(PlayerId(1), 2, true),
        Err(ExiledPlanError::SameTurnForbidden {
            current_turn: 2,
            exiled_on_turn: 2
        })
    );
    assert_eq!(
        plotted.cast_from_exile(PlayerId(1), 3, false),
        Err(ExiledPlanError::PlotRequiresSorcerySpeed {
            object_id: ObjectId(1)
        })
    );
    assert_eq!(plotted.cast_from_exile(PlayerId(1), 3, true), Ok(0));

    let mut foretold = ExiledPlanCard::foretell(ObjectId(2), PlayerId(1), 2, 1);
    assert_eq!(foretold.cast_from_exile(PlayerId(1), 3, false), Ok(1));
    assert_eq!(
        foretold.cast_from_exile(PlayerId(1), 4, true),
        Err(ExiledPlanError::AlreadyCast {
            object_id: ObjectId(2)
        })
    );
    "c702:plot_ft".to_owned()
}

fn cm30_mdfc_land_vs_spell_selection_cr712_11() -> String {
    let land_mdfc = MdfcCardSpec {
        front_name: "Bolt".to_owned(),
        back_name: "Mountain".to_owned(),
        front_mv: 2,
        back_mv: 0,
        back_is_land: true,
    };
    assert_eq!(
        cast_or_play_mdfc(&land_mdfc, MdfcChoice::BackSpell),
        Err(MdfcError::BackFaceIsLand)
    );
    assert_eq!(
        cast_or_play_mdfc(&land_mdfc, MdfcChoice::BackLand),
        Ok(("Mountain".to_owned(), 0, ZoneKind::Battlefield))
    );
    assert_eq!(
        cast_or_play_mdfc(&land_mdfc, MdfcChoice::FrontSpell),
        Ok(("Bolt".to_owned(), 2, ZoneKind::Stack))
    );
    "c712:mdfc".to_owned()
}

fn cm31_cycling_transmute_and_graveyard_cast_exits() -> String {
    let mut pool = pool_of(&[(ManaUnit::Colorless, 3)]);
    let cyc = activate_cycling(
        ObjectId(1),
        &cost(vec![ManaSymbol::Generic(1)]),
        None,
        &mut pool,
    )
    .expect("cycling");
    assert!(cyc.draws_card);
    assert!(
        activate_transmute(
            ObjectId(2),
            2,
            ObjectId(3),
            3,
            &cost(vec![ManaSymbol::Generic(2)]),
            true,
            &mut pool,
        )
        .is_err()
    );
    let tr = activate_transmute(
        ObjectId(2),
        2,
        ObjectId(3),
        2,
        &cost(vec![ManaSymbol::Generic(2)]),
        true,
        &mut pool,
    )
    .expect("transmute");
    assert_eq!(tr.mana_value, 2);

    let fb = cast_from_graveyard(
        ObjectId(9),
        PlayerId(1),
        CardDefId::new("fb"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .unwrap();
    assert_eq!(
        graveyard_cast_exit_destination(&fb, GraveyardCastExitReason::BouncedToHand, false),
        ZoneKind::Exile
    );
    let dist = cast_from_graveyard(
        ObjectId(10),
        PlayerId(1),
        CardDefId::new("dist"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Disturb {
            back_face_def: CardDefId::new("dist_back"),
        },
    )
    .unwrap();
    assert_eq!(
        graveyard_cast_exit_destination(&dist, GraveyardCastExitReason::PutIntoGraveyard, true),
        ZoneKind::Exile
    );
    assert_eq!(
        graveyard_cast_exit_destination(&dist, GraveyardCastExitReason::BouncedToHand, true),
        ZoneKind::Hand
    );
    "c702:cyc_gy".to_owned()
}

fn cm32_devotion_domain_affinity_converge_metrics() -> String {
    let permanents = vec![
        cost(vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Hybrid(Color::Blue, Color::Black),
            ManaSymbol::Phyrexian(Color::Black),
        ]),
        cost(vec![ManaSymbol::Generic(2), ManaSymbol::Colorless]),
    ];
    // Hybrid(U, B) counts exactly once toward devotion to U+B (CR 700.5).
    assert_eq!(devotion_to(&permanents, &[Color::Blue, Color::Black]), 3);
    assert_eq!(
        domain_count(&[
            BasicLandType::Island,
            BasicLandType::Island,
            BasicLandType::Swamp,
            BasicLandType::Forest,
        ]),
        3
    );
    assert_eq!(affinity_generic_cost(5, 7), 0);
    assert_eq!(
        converge_colors_spent(&[Color::White, Color::Blue, Color::White, Color::Red]),
        3
    );
    "c700:dev_dom_cv".to_owned()
}

#[test]
fn wave_g202_2_casting_mana_costs_cr601_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        (
            "cm01",
            cm01_cr601_2f_pipeline_order_alt_kicker_tax_inc_red_floor,
        ),
        ("cm02", cm02_trinisphere_floor_helper_and_free_cast_x),
        ("cm03", cm03_cast_timing_and_prohibition_checks),
        ("cm04", cm04_phyrexian_convoke_delve_payment_order),
        ("cm05", cm05_phyrexian_atomic_life_boundary_cr119_4),
        ("cm06", cm06_improvise_emerge_undaunted_cost_reductions),
        ("cm07", cm07_assist_atomic_split_and_failure_guards),
        ("cm08", cm08_hybrid_backtracking_and_overflow_atomic),
        ("cm09", cm09_colorless_pip_shortage_reports_missing_one_fix),
        (
            "cm10",
            cm10_colorless_pip_succeeds_only_with_actual_colorless,
        ),
        ("cm11", cm11_flashback_exile_flag_does_not_leak_to_hand_cast),
        ("cm12", cm12_top_of_library_and_flash_override_cast),
        (
            "cm13",
            cm13_manual_mana_policy_blocks_auto_generic_drain_and_hybrid,
        ),
        ("cm14", cm14_mana_pool_empties_at_step_end_cr500_4),
        (
            "cm15",
            cm15_illegal_extended_cast_leaves_pool_life_and_zone_unchanged,
        ),
        (
            "cm16",
            cm16_engine_checkpoint_rewind_restores_pre_cast_state,
        ),
        ("cm17", cm17_cr605_mana_ability_classification),
        (
            "cm18",
            cm18_split_second_allows_mana_special_triggered_blocks_others,
        ),
        (
            "cm19",
            cm19_playable_ability_tap_and_untap_summoning_sickness,
        ),
        (
            "cm20",
            cm20_playable_ability_mana_exemption_and_activation_limit,
        ),
        (
            "cm21",
            cm21_playable_ability_opponent_control_and_missing_ability,
        ),
        (
            "cm22",
            cm22_engine_tap_creature_mana_respects_summoning_sickness,
        ),
        ("cm23", cm23_tracked_mana_pool_snow_and_restricted_spending),
        (
            "cm24",
            cm24_tracked_mana_pool_excess_alt_reduction_fails_atomically,
        ),
        (
            "cm25",
            cm25_modal_entwine_rejects_simultaneous_escalate_double_charge_fix,
        ),
        ("cm26", cm26_modal_escalate_and_colorless_shortage_error),
        ("cm27", cm27_additional_costs_spree_buyback_squad_and_guards),
        ("cm28", cm28_splice_onto_matching_subtype_keeps_card_in_hand),
        ("cm29", cm29_plot_and_foretell_timing_and_turn_rules),
        ("cm30", cm30_mdfc_land_vs_spell_selection_cr712_11),
        ("cm31", cm31_cycling_transmute_and_graveyard_cast_exits),
        ("cm32", cm32_devotion_domain_affinity_converge_metrics),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut digest = FNV_OFFSET;
    for &(label, run) in scenarios {
        let token = run();
        assert!(!token.is_empty(), "empty token for {label}");
        fold(&mut digest, label.as_bytes());
        fold(&mut digest, b":");
        fold(&mut digest, token.as_bytes());
        fold(&mut digest, b";");
    }
    assert_eq!(scenarios.len(), 32);
    assert_ne!(digest, FNV_OFFSET);
}
