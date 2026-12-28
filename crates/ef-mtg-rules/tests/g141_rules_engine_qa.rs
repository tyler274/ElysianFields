//! Extended QA tests for `ef-mtg-rules` covering SBA convergence, commander
//! 21-damage lethal threshold, hybrid mana payment complexity bounds,
//! `DrawCards(u32::MAX)` fail-closed termination, stale targets, and determinism.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, CardDefId, CardKind, Color, ColorIdentity, CommanderStatus,
    CommanderTracker, DestroyReason, FormatRules, GameAction, GameEngine, GameState,
    LETHAL_COMMANDER_DAMAGE, LETHAL_POISON_COUNTERS, LossReason, ManaCost, ManaError, ManaPool,
    ManaSymbol, ManaUnit, ObjectId, ObjectMetadata, PermanentState, Phase, PlayerId, SbaAction,
    SpellTiming, SummoningSickness, TapState, TargetRequirement, ZoneKind,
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
        card_def_id: CardDefId::new(format!("g141-{id}")),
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
fn sba_evaluates_life_poison_commander_damage_and_zero_toughness_deterministically() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p1, p2, p3, p4]).expect("state");

    // p1: 0 life; p2: lethal poison; p3: 20 cmdr dmg (safe); p4: 21 cmdr dmg (lethal).
    if let Some(ps) = state.players.get_mut(&p1) {
        ps.life = 0;
    }
    if let Some(ps) = state.players.get_mut(&p2) {
        ps.poison_counters = LETHAL_POISON_COUNTERS;
    }
    let cmdr = ObjectId(900);
    assert_eq!(
        state.commander_tracker.record_commander_combat_damage(
            p3,
            cmdr,
            LETHAL_COMMANDER_DAMAGE - 1
        ),
        20
    );
    assert_eq!(
        state
            .commander_tracker
            .record_commander_combat_damage(p4, cmdr, LETHAL_COMMANDER_DAMAGE),
        21
    );
    state.permanents.insert(
        ObjectId(401),
        PermanentState {
            object_id: ObjectId(401),
            card_def_id: CardDefId::new("g141-zero-tough"),
            controller: p3,
            owner: p3,
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 2,
            toughness: 0,
            marked_damage: 0,
            is_creature: true,
        },
    );
    state.permanents.insert(
        ObjectId(402),
        PermanentState {
            object_id: ObjectId(402),
            card_def_id: CardDefId::new("g141-lethal-dmg"),
            controller: p3,
            owner: p3,
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 2,
            toughness: 3,
            marked_damage: 3,
            is_creature: true,
        },
    );

    let sbas_a = state.check_state_based_actions();
    let sbas_b = state.check_state_based_actions();
    assert_eq!(sbas_a, sbas_b);
    assert!(sbas_a.contains(&SbaAction::PlayerLoses {
        player: p1,
        reason: LossReason::ZeroOrLessLife,
    }));
    assert!(sbas_a.contains(&SbaAction::PlayerLoses {
        player: p2,
        reason: LossReason::LethalPoison,
    }));
    assert!(!sbas_a.iter().any(|a| matches!(
        a,
        SbaAction::PlayerLoses { player, .. } if player == &p3
    )));
    assert!(sbas_a.contains(&SbaAction::PlayerLoses {
        player: p4,
        reason: LossReason::LethalCommanderDamage(cmdr),
    }));
    assert!(sbas_a.contains(&SbaAction::DestroyPermanent {
        object_id: ObjectId(401),
        reason: DestroyReason::ZeroOrLessToughness,
    }));
    assert!(sbas_a.contains(&SbaAction::DestroyPermanent {
        object_id: ObjectId(402),
        reason: DestroyReason::LethalDamage,
    }));
}

#[test]
fn commander_damage_tracks_distinct_commanders_independently_and_saturates() {
    let p1 = PlayerId(1);
    let cmdr_a = ObjectId(10);
    let cmdr_b = ObjectId(11);
    let mut tracker = CommanderTracker::new();
    assert_eq!(tracker.record_commander_combat_damage(p1, cmdr_a, 20), 20);
    assert_eq!(tracker.record_commander_combat_damage(p1, cmdr_b, 20), 20);
    assert!(tracker.lethal_commander_damage(p1).is_none());

    assert_eq!(
        tracker.record_commander_combat_damage(p1, cmdr_b, u32::MAX),
        u32::MAX
    );
    assert_eq!(
        tracker.lethal_commander_damage(p1),
        Some((cmdr_b, u32::MAX))
    );
    assert_eq!(tracker.record_cast_from_command_zone(cmdr_a), 2);
    assert_eq!(tracker.commander_tax(cmdr_a), 2);
}

#[test]
fn hybrid_mana_complexity_bounds_and_draw_u32_max_with_small_library() {
    let cost = ManaCost::new(vec![ManaSymbol::Hybrid(Color::Red, Color::Green); 30]);
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Red), 15);
    pool.add(ManaUnit::Colored(Color::Green), 14);
    assert!(matches!(
        pool.spend_cost(&cost),
        Err(ManaError::InsufficientHybrid { .. })
    ));

    pool.add(ManaUnit::Colored(Color::Green), 1);
    assert!(pool.spend_cost(&cost).is_ok());
    assert!(pool.is_empty());

    // DrawCards(u32::MAX) against a 3-card library draws 3 and terminates cleanly on the 4th.
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine");
    engine.state.game.phase = Phase::PrecombatMain;
    engine.state.game.priority.grant_to_active(p1);
    for lib_id in 100..103 {
        engine.register_card_in_zone(
            test_meta(
                lib_id,
                p1,
                "Card",
                CardKind::Instant,
                None,
                TargetRequirement::None,
            ),
            ZoneKind::Library,
            Some(p1),
        );
    }
    engine.register_card_in_zone(
        test_meta(
            10,
            p1,
            "Max Draw",
            CardKind::Instant,
            Some(AbilityEffectKind::DrawCards(u32::MAX)),
            TargetRequirement::None,
        ),
        ZoneKind::Hand,
        Some(p1),
    );
    engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: ObjectId(10),
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .expect("cast");
    let res = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve");
    assert_eq!(res.game_over_winner, Some(p2));
}

#[test]
fn stale_target_and_replay_determinism_hold() {
    let run_once = || {
        let p1 = PlayerId(1);
        let p2 = PlayerId(2);
        let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine");
        engine.state.game.phase = Phase::PrecombatMain;
        engine.state.game.priority.grant_to_active(p1);

        let mut target = test_meta(
            20,
            p2,
            "Target Creature",
            CardKind::Creature,
            None,
            TargetRequirement::None,
        );
        target.power_toughness = Some((2, 2));
        engine.register_card_in_zone(target, ZoneKind::Battlefield, None);

        engine.register_card_in_zone(
            test_meta(
                21,
                p1,
                "Removal",
                CardKind::Instant,
                Some(AbilityEffectKind::DestroyTarget),
                TargetRequirement::AnyPermanent,
            ),
            ZoneKind::Hand,
            Some(p1),
        );
        engine
            .apply_action(
                p1,
                GameAction::CastSpell {
                    object_id: ObjectId(21),
                    targets: vec![ActionTarget::Permanent(ObjectId(20))],
                    from_command_zone: false,
                },
            )
            .expect("cast");
        let _ = engine.state.game.permanents.remove(&ObjectId(20));
        let res = engine
            .apply_action(p1, GameAction::ResolveTopOfStack)
            .expect("resolve stale target");
        (res.game_over_winner, engine.state.game.permanents.len())
    };

    let a = run_once();
    let b = run_once();
    assert_eq!(a, b);
    assert_eq!(a, (None, 0));
}
