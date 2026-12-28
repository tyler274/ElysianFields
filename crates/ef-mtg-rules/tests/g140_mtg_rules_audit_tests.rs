#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, CardDefId, CardKind, Color, ColorIdentity, CommanderStatus,
    FormatRules, GameAction, GameEngine, ManaCost, ManaError, ManaPool, ManaSymbol, ManaUnit,
    ObjectId, ObjectMetadata, Phase, PlayerId, SpellTiming, SummoningSickness, TargetRequirement,
    ZoneKind,
};

fn test_meta(
    id: u64,
    owner: PlayerId,
    name: &str,
    kind: CardKind,
    effect: Option<AbilityEffectKind>,
    target_req: TargetRequirement,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("test-{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing: SpellTiming::Instant,
        mana_cost: ManaCost::new(Vec::new()),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: target_req,
        spell_effect: effect,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: Vec::new(),
        color_identity: ColorIdentity::EMPTY,
    }
}

#[test]
fn hybrid_mana_solver_short_circuits_impossible_and_duplicate_costs() {
    // 32 hybrid symbols with only 31 mana would previously explore 2^31 branches.
    let cost = ManaCost::new(vec![ManaSymbol::Hybrid(Color::White, Color::Blue); 32]);
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::White), 16);
    pool.add(ManaUnit::Colored(Color::Blue), 15);
    assert!(matches!(
        pool.spend_cost(&cost),
        Err(ManaError::InsufficientHybrid { .. })
    ));

    // Identical hybrid pair (W/W) with sufficient white mana succeeds cleanly.
    let same_pair = ManaCost::new(vec![ManaSymbol::Hybrid(Color::White, Color::White); 24]);
    let mut ok_pool = ManaPool::new();
    ok_pool.add(ManaUnit::Colored(Color::White), 24);
    assert!(ok_pool.spend_cost(&same_pair).is_ok());
    assert!(ok_pool.is_empty());

    // Exact feasible split of distinct hybrids still succeeds.
    let mut exact = ManaPool::new();
    exact.add(ManaUnit::Colored(Color::White), 10);
    exact.add(ManaUnit::Colored(Color::Blue), 10);
    let balanced = ManaCost::new(vec![ManaSymbol::Hybrid(Color::White, Color::Blue); 20]);
    assert!(exact.spend_cost(&balanced).is_ok());
    assert!(exact.is_empty());
}

#[test]
fn draw_cards_breaks_immediately_on_empty_library_and_marks_loss() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("new engine");
    engine.state.game.phase = Phase::PrecombatMain;
    engine.state.game.priority.grant_to_active(p1);

    let spell = test_meta(
        10,
        p1,
        "Massive Draw",
        CardKind::Instant,
        Some(AbilityEffectKind::DrawCards(u32::MAX)),
        TargetRequirement::None,
    );
    engine.register_card_in_zone(spell, ZoneKind::Hand, Some(p1));

    let cast = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: ObjectId(10),
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .expect("cast succeeds");
    assert!(cast.game_over_winner.is_none());

    let res = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve breaks cleanly on empty library");
    assert_eq!(res.game_over_winner, Some(p2));
}

#[test]
fn destroy_target_skips_off_battlefield_stale_permanent() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("new engine");
    engine.state.game.phase = Phase::PrecombatMain;
    engine.state.game.priority.grant_to_active(p1);

    let mut target = test_meta(
        20,
        p2,
        "Vanishing Commander",
        CardKind::Creature,
        None,
        TargetRequirement::None,
    );
    target.commander_status = CommanderStatus::Commander;
    target.power_toughness = Some((2, 2));
    engine.register_card_in_zone(target, ZoneKind::Battlefield, None);

    let removal = test_meta(
        21,
        p1,
        "Targeted Removal",
        CardKind::Instant,
        Some(AbilityEffectKind::DestroyTarget),
        TargetRequirement::AnyPermanent,
    );
    engine.register_card_in_zone(removal, ZoneKind::Hand, Some(p1));

    engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: ObjectId(21),
                targets: vec![ActionTarget::Permanent(ObjectId(20))],
                from_command_zone: false,
            },
        )
        .expect("cast removal");

    // Simulate the target leaving the battlefield before resolution.
    let _ = engine.state.game.permanents.remove(&ObjectId(20));

    let res = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve stale destroy target");
    assert!(res.replacement_outcomes.is_empty());
}
