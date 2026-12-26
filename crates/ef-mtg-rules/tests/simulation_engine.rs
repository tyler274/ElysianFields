use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    AbilityEffectKind, AbilityId, ActionLegality, ActionTarget, AttackerDeclaration,
    BaseCharacteristics, BlockValidationError, BlockerDeclaration, CardDefId, CardKind, Color,
    ColorIdentity, CombatCreature, CombatDamageStep, CombatStep, CommanderStatus, CommanderTracker,
    ContinuousEffect, CounterKind, EffectModification, FormatRules, GameAction, GameEngine,
    IllegalityReason, KeywordAbility, Layer, LossReason, ManaCost, ManaSymbol, ManaUnit, ObjectId,
    ObjectMetadata, PendingTrigger, Phase, PlayerId, PlayerState, PlayerStatus, PtSublayer,
    ReplacementEffect, ReplacementEvent, ReplacementKind, ReplacementOutcome, ReplacementState,
    SbaAction, SpellTiming, SummoningSickness, TapState, TargetRequirement, TriggerTiming,
    TurnOrder, ZoneKind, apply_replacement, evaluate_layers, queue_triggers_apnap,
    resolve_combat_damage, validate_attackers, validate_blockers,
};

fn make_land(object_id: u64, owner: PlayerId, name: &str, color: Color) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("land-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Land,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: vec![color],
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Land".to_owned()],
        color_identity: ColorIdentity::from_color(color),
    }
}

#[allow(clippy::too_many_arguments)]
fn make_creature(
    object_id: u64,
    owner: PlayerId,
    name: &str,
    cost: ManaCost,
    power: i32,
    toughness: i32,
    keywords: impl IntoIterator<Item = KeywordAbility>,
    commander_status: CommanderStatus,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("creature-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: cost,
        mana_production: Vec::new(),
        power_toughness: Some((power, toughness)),
        keywords: keywords.into_iter().collect(),
        commander_status,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Sick,
        types: vec!["Creature".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

#[allow(clippy::too_many_arguments)]
fn make_spell(
    object_id: u64,
    owner: PlayerId,
    name: &str,
    kind: CardKind,
    timing: SpellTiming,
    cost: ManaCost,
    target_requirement: TargetRequirement,
    effect: AbilityEffectKind,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("spell-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing,
        mana_cost: cost,
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement,
        spell_effect: Some(effect),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec![format!("{kind:?}")],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn advance_to_phase(engine: &mut GameEngine, target: Phase) {
    for _ in 0..24 {
        if engine.state.game.phase == target {
            return;
        }
        let _ = engine.advance_phase();
    }
    panic!("failed to reach target phase {target:?}");
}

#[test]
fn multi_turn_casting_timing_and_lifo_stack_resolution() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("engine init");

    // Seed hands with lands, a sorcery, and an instant.
    engine.register_card_in_zone(
        make_land(1, p1, "Mountain A", Color::Red),
        ZoneKind::Hand,
        Some(p1),
    );
    engine.register_card_in_zone(
        make_land(2, p1, "Mountain B", Color::Red),
        ZoneKind::Hand,
        Some(p1),
    );
    engine.register_card_in_zone(
        make_spell(
            3,
            p1,
            "Scorch",
            CardKind::Sorcery,
            SpellTiming::Sorcery,
            ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
            TargetRequirement::Opponent,
            AbilityEffectKind::DealDamage(3),
        ),
        ZoneKind::Hand,
        Some(p1),
    );
    engine.register_card_in_zone(
        make_spell(
            4,
            p2,
            "Aegis Pulse",
            CardKind::Instant,
            SpellTiming::Instant,
            ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
            TargetRequirement::None,
            AbilityEffectKind::GainLife(4),
        ),
        ZoneKind::Hand,
        Some(p2),
    );
    engine.register_card_in_zone(
        make_land(5, p2, "Plains A", Color::White),
        ZoneKind::Battlefield,
        None,
    );

    // Move to P1's precombat main phase.
    advance_to_phase(&mut engine, Phase::PrecombatMain);
    assert_eq!(
        engine
            .apply_action(
                p1,
                GameAction::PlayLand {
                    object_id: ObjectId(1)
                }
            )
            .map(|_| ()),
        Ok(())
    );

    // Second land drop in the same turn is rejected with CR 305.2.
    let second_land = engine.explain_action_legality(
        p1,
        &GameAction::PlayLand {
            object_id: ObjectId(2),
        },
    );
    assert_eq!(
        second_land,
        ActionLegality::Illegal(IllegalityReason::LandDropAlreadyUsed)
    );
    if let ActionLegality::Illegal(reason) = second_land {
        assert_eq!(reason.cr_rule_ref(), "CR 305.2");
        assert!(!reason.plain_language_hint().is_empty());
    }

    // Tap Mountain A and cast Sorcery targeting P2.
    let _ = engine
        .apply_action(
            p1,
            GameAction::TapForMana {
                object_id: ObjectId(1),
                color: Color::Red,
            },
        )
        .expect("tap mana");
    let _ = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: ObjectId(3),
                targets: vec![ActionTarget::Player(p2)],
                from_command_zone: false,
            },
        )
        .expect("cast scorch");

    // P1 passes priority to P2; P2 responds with an Instant while the stack is non-empty!
    let _ = engine
        .apply_action(p1, GameAction::PassPriority)
        .expect("p1 pass");
    assert_eq!(engine.state.game.priority.holder(), Some(p2));

    let _ = engine
        .apply_action(
            p2,
            GameAction::TapForMana {
                object_id: ObjectId(5),
                color: Color::White,
            },
        )
        .expect("p2 tap plains");
    let _ = engine
        .apply_action(
            p2,
            GameAction::CastSpell {
                object_id: ObjectId(4),
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .expect("p2 cast instant on stack");
    assert_eq!(engine.state.game.stack.len(), 2);

    // LIFO: Aegis Pulse resolves first (20 -> 24), then Scorch resolves (24 -> 21).
    let _ = engine
        .apply_action(p2, GameAction::ResolveTopOfStack)
        .expect("resolve instant");
    assert_eq!(engine.state.game.players[&p2].life, 24);
    let _ = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve sorcery");
    assert_eq!(engine.state.game.players[&p2].life, 21);
    assert!(engine.state.game.stack.is_empty());

    // Advance to P1's next turn: land drop resets so Mountain B can be played.
    advance_to_phase(
        &mut engine,
        Phase::Ending(ef_mtg_rules::EndingStep::Cleanup),
    );
    let _ = engine.advance_phase(); // P2 Untap
    advance_to_phase(
        &mut engine,
        Phase::Ending(ef_mtg_rules::EndingStep::Cleanup),
    );
    let _ = engine.advance_phase(); // P1 Untap (turn 3)
    advance_to_phase(&mut engine, Phase::PrecombatMain);
    assert_eq!(engine.state.game.turn_order.turn_number(), 3);
    assert!(
        engine
            .apply_action(
                p1,
                GameAction::PlayLand {
                    object_id: ObjectId(2)
                }
            )
            .is_ok()
    );
}

#[test]
fn commander_replacement_tax_escalation_and_lethal_combat_damage() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine init");

    let cmd_id = ObjectId(100);
    engine.register_card_in_zone(
        make_creature(
            100,
            p1,
            "Astral Captain",
            ManaCost::new(vec![ManaSymbol::Generic(1)]),
            7,
            7,
            [KeywordAbility::Haste],
            CommanderStatus::Commander,
        ),
        ZoneKind::Command,
        None,
    );
    engine.register_card_in_zone(
        make_spell(
            200,
            p1,
            "Shatter Decree",
            CardKind::Sorcery,
            SpellTiming::Sorcery,
            ManaCost::new(vec![ManaSymbol::Generic(1)]),
            TargetRequirement::AnyPermanent,
            AbilityEffectKind::DestroyTarget,
        ),
        ZoneKind::Hand,
        Some(p1),
    );

    advance_to_phase(&mut engine, Phase::PrecombatMain);

    // Cast 1 (tax = 0).
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 1);
    let _ = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: cmd_id,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .expect("cast 1");
    assert_eq!(engine.state.game.commander_tracker.commander_tax(cmd_id), 2);
    let _ = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve cmd");

    // Destroy commander -> replacement sends it back to Command zone!
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 1);
    let _ = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: ObjectId(200),
                targets: vec![ActionTarget::Permanent(cmd_id)],
                from_command_zone: false,
            },
        )
        .expect("cast destroy");
    let destroy_res = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve destroy");
    assert!(destroy_res.replacement_outcomes.iter().any(|o| matches!(
        o,
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::ZoneChange {
                to: ZoneKind::Command,
                ..
            },
            rule_ref,
            ..
        } if rule_ref == "CR 903.9a"
    )));
    assert!(!engine.state.game.permanents.contains_key(&cmd_id));

    // With only 1 mana (base cost), tax error triggers cleanly with CR 903.8.
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 1);
    assert_eq!(
        engine.explain_action_legality(
            p1,
            &GameAction::CastSpell {
                object_id: cmd_id,
                targets: Vec::new(),
                from_command_zone: true,
            }
        ),
        ActionLegality::Illegal(IllegalityReason::CommanderTaxRequired { tax: 2 })
    );

    // Pay base 1 + tax 2 = 3 mana for Cast 2 (tax escalates to 4).
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 2);
    let _ = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: cmd_id,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .expect("cast 2");
    assert_eq!(engine.state.game.commander_tracker.commander_tax(cmd_id), 4);
    let _ = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("resolve cmd 2");

    // Swing 3 times with 7/7 commander -> 21 commander combat damage lethal!
    for hit in 1..=3 {
        advance_to_phase(&mut engine, Phase::Combat(CombatStep::DeclareAttackers));
        let _ = engine
            .apply_action(
                p1,
                GameAction::DeclareAttackers {
                    declarations: vec![AttackerDeclaration {
                        attacker: cmd_id,
                        defender: p2,
                    }],
                },
            )
            .expect("attack");
        advance_to_phase(&mut engine, Phase::Combat(CombatStep::CombatDamage));
        let dealt = engine
            .state
            .game
            .commander_tracker
            .combat_damage_dealt(p2, cmd_id);
        assert_eq!(dealt, hit * 7);
        if hit < 3 {
            assert_eq!(engine.state.game.players[&p2].status, PlayerStatus::Active);
            advance_to_phase(
                &mut engine,
                Phase::Ending(ef_mtg_rules::EndingStep::Cleanup),
            );
            let _ = engine.advance_phase(); // P2 turn
            advance_to_phase(
                &mut engine,
                Phase::Ending(ef_mtg_rules::EndingStep::Cleanup),
            );
            let _ = engine.advance_phase(); // P1 turn
        }
    }

    assert_eq!(
        engine.state.game.players[&p2].status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(cmd_id))
    );
    assert_eq!(engine.winner(), Some(p1));
}

#[test]
fn combat_keywords_cover_flying_reach_menace_first_strike_deathtouch_trample_lifelink_vigilance_haste_defender()
 {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let valid_defenders = BTreeSet::from([p2]);

    let make_c =
        |id, controller, power, toughness, sickness, kws: &[KeywordAbility]| CombatCreature {
            object_id: ObjectId(id),
            controller,
            power,
            toughness,
            marked_damage: 0,
            tapped_state: TapState::Untapped,
            summoning_sickness: sickness,
            commander_status: CommanderStatus::Standard,
            keywords: kws.iter().copied().collect(),
        };

    // Defender & summoning sickness vs Haste.
    let mut creatures = BTreeMap::from([
        (
            ObjectId(1),
            make_c(
                1,
                p1,
                0,
                5,
                SummoningSickness::Ready,
                &[KeywordAbility::Defender],
            ),
        ),
        (
            ObjectId(2),
            make_c(2, p1, 2, 2, SummoningSickness::Sick, &[]),
        ),
        (
            ObjectId(3),
            make_c(
                3,
                p1,
                2,
                2,
                SummoningSickness::Sick,
                &[KeywordAbility::Haste],
            ),
        ),
        (
            ObjectId(4),
            make_c(
                4,
                p1,
                3,
                3,
                SummoningSickness::Ready,
                &[KeywordAbility::Flying],
            ),
        ),
        (
            ObjectId(5),
            make_c(5, p2, 2, 2, SummoningSickness::Ready, &[]),
        ),
        (
            ObjectId(6),
            make_c(
                6,
                p2,
                2,
                4,
                SummoningSickness::Ready,
                &[KeywordAbility::Reach],
            ),
        ),
        (
            ObjectId(7),
            make_c(
                7,
                p1,
                4,
                4,
                SummoningSickness::Ready,
                &[KeywordAbility::Menace],
            ),
        ),
        (
            ObjectId(8),
            make_c(8, p2, 1, 1, SummoningSickness::Ready, &[]),
        ),
    ]);

    assert!(
        validate_attackers(
            p1,
            &[AttackerDeclaration {
                attacker: ObjectId(1),
                defender: p2
            }],
            &creatures,
            &valid_defenders,
        )
        .is_err()
    );
    assert!(
        validate_attackers(
            p1,
            &[AttackerDeclaration {
                attacker: ObjectId(2),
                defender: p2
            }],
            &creatures,
            &valid_defenders,
        )
        .is_err()
    );
    assert!(
        validate_attackers(
            p1,
            &[AttackerDeclaration {
                attacker: ObjectId(3),
                defender: p2
            }],
            &creatures,
            &valid_defenders,
        )
        .is_ok()
    );

    // Flying cannot be blocked by ground creature, can be blocked by Reach.
    let flying_attack = [AttackerDeclaration {
        attacker: ObjectId(4),
        defender: p2,
    }];
    assert!(matches!(
        validate_blockers(
            p2,
            &flying_attack,
            &[BlockerDeclaration {
                blocker: ObjectId(5),
                attacker: ObjectId(4)
            }],
            &creatures,
        ),
        Err(BlockValidationError::FlyingCannotBeBlocked { .. })
    ));
    assert!(
        validate_blockers(
            p2,
            &flying_attack,
            &[BlockerDeclaration {
                blocker: ObjectId(6),
                attacker: ObjectId(4)
            }],
            &creatures,
        )
        .is_ok()
    );

    // Menace requires >= 2 blockers.
    let menace_attack = [AttackerDeclaration {
        attacker: ObjectId(7),
        defender: p2,
    }];
    assert!(matches!(
        validate_blockers(
            p2,
            &menace_attack,
            &[BlockerDeclaration {
                blocker: ObjectId(5),
                attacker: ObjectId(7)
            }],
            &creatures,
        ),
        Err(BlockValidationError::MenaceRequiresTwoBlockers {
            blocker_count: 1,
            ..
        })
    ));
    assert!(
        validate_blockers(
            p2,
            &menace_attack,
            &[
                BlockerDeclaration {
                    blocker: ObjectId(5),
                    attacker: ObjectId(7)
                },
                BlockerDeclaration {
                    blocker: ObjectId(8),
                    attacker: ObjectId(7)
                },
            ],
            &creatures,
        )
        .is_ok()
    );

    // FirstStrike + Deathtouch + Trample + Lifelink + Vigilance resolution.
    let _ = creatures.insert(
        ObjectId(10),
        make_c(
            10,
            p1,
            5,
            3,
            SummoningSickness::Ready,
            &[
                KeywordAbility::FirstStrike,
                KeywordAbility::Deathtouch,
                KeywordAbility::Trample,
                KeywordAbility::Lifelink,
                KeywordAbility::Vigilance,
            ],
        ),
    );
    let _ = creatures.insert(
        ObjectId(11),
        make_c(11, p2, 10, 10, SummoningSickness::Ready, &[]),
    );

    let mut players = BTreeMap::from([
        (p1, PlayerState::new(p1, 20)),
        (p2, PlayerState::new(p2, 20)),
    ]);
    let mut tracker = CommanderTracker::new();

    let summary = resolve_combat_damage(
        &[AttackerDeclaration {
            attacker: ObjectId(10),
            defender: p2,
        }],
        &[BlockerDeclaration {
            blocker: ObjectId(11),
            attacker: ObjectId(10),
        }],
        &mut creatures,
        &mut players,
        &mut tracker,
    );

    // Vigilance attacker does NOT tap; FirstStrike kills the 10/10 with 1 Deathtouch damage,
    // Trample spills the remaining 4 damage to P2, Lifelink heals P1 for all 5 damage!
    assert!(summary.used_first_strike_step);
    assert!(summary.attacker_tapped_ids.is_empty());
    assert_eq!(summary.creatures_to_destroy, vec![ObjectId(11)]);
    assert_eq!(players[&p1].life, 25);
    assert_eq!(players[&p2].life, 16);
    assert!(summary.events.iter().any(|ev| matches!(
        ev,
        CombatDamageEvent::DealtToCreature {
            amount: 1,
            deathtouch: true,
            step: CombatDamageStep::FirstStrike,
            ..
        }
    )));
}

use ef_mtg_rules::CombatDamageEvent;

#[test]
fn cr_613_layer_ordering_and_timestamp_tie_break() {
    let target = ObjectId(77);
    let base = BaseCharacteristics {
        object_id: target,
        name: "Apprentice".to_owned(),
        controller: PlayerId(1),
        types: vec!["Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::Blue),
        keywords: BTreeSet::from([KeywordAbility::Flying]),
        power: 2,
        toughness: 2,
        counters: BTreeMap::from([(CounterKind::PlusOnePlusOne, 1)]),
        text_tags: Vec::new(),
    };

    // Intentionally supply effects out of layer order.
    let effects = vec![
        ContinuousEffect {
            id: 4,
            source: ObjectId(9),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target,
            effect: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 0,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(8),
            timestamp: 30,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target,
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 4,
            },
        },
        ContinuousEffect {
            id: 1,
            source: ObjectId(7),
            timestamp: 20,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target,
            effect: EffectModification::SetBasePt {
                power: 5,
                toughness: 5,
            },
        },
        ContinuousEffect {
            id: 5,
            source: ObjectId(10),
            timestamp: 5,
            layer: Layer::Ability,
            target,
            effect: EffectModification::RemoveKeyword(KeywordAbility::Flying),
        },
        ContinuousEffect {
            id: 6,
            source: ObjectId(11),
            timestamp: 40,
            layer: Layer::Ability,
            target,
            effect: EffectModification::GrantKeyword(KeywordAbility::Vigilance),
        },
        ContinuousEffect {
            id: 7,
            source: ObjectId(12),
            timestamp: 1,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target,
            effect: EffectModification::SwitchPt,
        },
    ];

    let eff = evaluate_layers(&base, &effects);
    // Layer 7b: ts20 (5/5) then ts30 (1/4) -> 1/4
    // Layer 7c: +2/+0 -> 3/4
    // Counters (+1/+1) -> 4/5
    // Layer 7d SwitchPt -> 5/4
    assert_eq!((eff.power, eff.toughness), (5, 4));
    assert!(!eff.keywords.contains(&KeywordAbility::Flying));
    assert!(eff.keywords.contains(&KeywordAbility::Vigilance));
    assert_eq!(eff.applied_effect_ids, vec![5, 6, 1, 2, 4, 7]);
}

#[test]
fn cr_603_apnap_trigger_ordering_and_cr_614_replacements() {
    let mut order = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)])
        .expect("4-player pod");
    order.mark_eliminated(PlayerId(4));

    let triggers = vec![
        PendingTrigger {
            source: ObjectId(10),
            controller: PlayerId(1),
            ability_id: AbilityId(1),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(20),
            controller: PlayerId(2),
            ability_id: AbilityId(2),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(30),
            controller: PlayerId(3),
            ability_id: AbilityId(3),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(40),
            controller: PlayerId(4),
            ability_id: AbilityId(4),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
    ];

    // Active player = P2 -> APNAP push order is P2, P3, P1 (P4 eliminated and skipped).
    let queued = queue_triggers_apnap(&order, PlayerId(2), triggers);
    let controllers: Vec<PlayerId> = queued.iter().map(|e| e.stack_item.controller()).collect();
    assert_eq!(controllers, vec![PlayerId(2), PlayerId(3), PlayerId(1)]);

    // Replacement effects: prevent damage & one-shot shield consumption.
    let mut replacements = vec![
        ReplacementEffect {
            id: 1,
            source: ObjectId(99),
            target: ObjectId(50),
            kind: ReplacementKind::ShieldPreventAllOnce,
            state: ReplacementState::Active,
        },
        ReplacementEffect {
            id: 2,
            source: ObjectId(98),
            target: ObjectId(50),
            kind: ReplacementKind::PreventDamage { amount: 2 },
            state: ReplacementState::Active,
        },
    ];

    assert_eq!(
        apply_replacement(
            ReplacementEvent::Damage {
                target: ObjectId(50),
                amount: 5,
            },
            &mut replacements
        ),
        ReplacementOutcome::PreventedAll {
            applied_effect_id: 1,
            rule_ref: "CR 614.1".to_owned(),
        }
    );
    assert_eq!(replacements[0].state, ReplacementState::Consumed);

    // Second hit falls through to PreventDamage { amount: 2 }.
    assert_eq!(
        apply_replacement(
            ReplacementEvent::Damage {
                target: ObjectId(50),
                amount: 5,
            },
            &mut replacements
        ),
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::Damage {
                target: ObjectId(50),
                amount: 3,
            },
            applied_effect_id: 2,
            rule_ref: "CR 615.1".to_owned(),
        }
    );
}

#[test]
fn explainable_illegal_actions_legal_enumeration_and_checkpoint_rewind() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("init");

    engine.register_card_in_zone(
        make_land(1, p1, "Island", Color::Blue),
        ZoneKind::Hand,
        Some(p1),
    );
    engine.register_card_in_zone(
        make_spell(
            2,
            p1,
            "Recall",
            CardKind::Sorcery,
            SpellTiming::Sorcery,
            ManaCost::new(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Blue),
            ]),
            TargetRequirement::None,
            AbilityEffectKind::DrawCards(1),
        ),
        ZoneKind::Hand,
        Some(p1),
    );

    advance_to_phase(&mut engine, Phase::PrecombatMain);
    let legal = engine.legal_actions(p1);
    assert!(legal.iter().any(
        |opt| matches!(opt.action, GameAction::PlayLand { object_id } if object_id == ObjectId(1))
    ));
    assert!(
        legal
            .iter()
            .any(|opt| opt.action == GameAction::PassPriority)
    );

    // Insufficient mana returns exact colored + generic shortfall with friendly explanation.
    let cast_check = engine.explain_action_legality(
        p1,
        &GameAction::CastSpell {
            object_id: ObjectId(2),
            targets: Vec::new(),
            from_command_zone: false,
        },
    );
    assert_eq!(
        cast_check,
        ActionLegality::Illegal(IllegalityReason::InsufficientMana {
            missing_generic: 1,
            missing_colored: BTreeMap::from([(Color::Blue, 1)]),
        })
    );
    if let ActionLegality::Illegal(reason) = cast_check {
        assert_eq!(reason.cr_rule_ref(), "CR 601.2f");
        assert!(reason.plain_language_hint().contains("1 U"));
    }

    // Wrong player priority check.
    assert_eq!(
        engine.explain_action_legality(p2, &GameAction::PassPriority),
        ActionLegality::Illegal(IllegalityReason::NotYourPriority)
    );

    // CheckpointStack safe rewind restores exact prior state & JSON determinism.
    engine.push_checkpoint();
    assert_eq!(engine.checkpoint_depth(), 1);
    let before_json = serde_json::to_string(&engine.state).expect("serialize before");

    let _ = engine
        .apply_action(
            p1,
            GameAction::PlayLand {
                object_id: ObjectId(1),
            },
        )
        .expect("play land");
    let _ = engine
        .apply_action(
            p1,
            GameAction::TapForMana {
                object_id: ObjectId(1),
                color: Color::Blue,
            },
        )
        .expect("tap island");
    assert_eq!(engine.state.action_log.len(), 2);

    assert!(engine.rewind_to_last_checkpoint());
    assert_eq!(engine.checkpoint_depth(), 0);
    let after_json = serde_json::to_string(&engine.state).expect("serialize after");
    assert_eq!(before_json, after_json);

    // Concede ends the match and triggers GameOver legality check.
    let res = engine
        .apply_action(p2, GameAction::Concede)
        .expect("concede");
    assert_eq!(res.game_over_winner, Some(p1));
    assert_eq!(
        engine.explain_action_legality(p1, &GameAction::PassPriority),
        ActionLegality::Illegal(IllegalityReason::GameOver)
    );
    assert!(
        engine
            .state
            .game
            .check_state_based_actions()
            .iter()
            .all(|s| !matches!(s, SbaAction::PlayerLoses { player, .. } if *player == p2))
    );
}

#[test]
fn cr_704_5h_deathtouch_blocker_destroys_attacker_in_engine() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("init");

    let mut attacker = make_creature(
        10,
        p1,
        "Iron Beast",
        ManaCost::new(vec![ManaSymbol::Generic(4)]),
        4,
        4,
        [],
        CommanderStatus::Standard,
    );
    attacker.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(attacker, ZoneKind::Battlefield, None);

    let mut blocker = make_creature(
        20,
        p2,
        "Venom Viper",
        ManaCost::new(vec![ManaSymbol::Generic(1)]),
        1,
        1,
        [KeywordAbility::Deathtouch],
        CommanderStatus::Standard,
    );
    blocker.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(blocker, ZoneKind::Battlefield, None);

    advance_to_phase(&mut engine, Phase::Combat(CombatStep::DeclareAttackers));
    let _ = engine
        .apply_action(
            p1,
            GameAction::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(10),
                    defender: p2,
                }],
            },
        )
        .expect("declare attacker");
    let _ = engine
        .apply_action(p1, GameAction::PassPriority)
        .expect("p1 pass");
    let _ = engine
        .apply_action(p2, GameAction::PassPriority)
        .expect("p2 pass");
    assert_eq!(
        engine.state.game.phase,
        Phase::Combat(CombatStep::DeclareBlockers)
    );
    let _ = engine
        .apply_action(
            p2,
            GameAction::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(20),
                    attacker: ObjectId(10),
                }],
            },
        )
        .expect("declare blocker");
    let _ = engine
        .apply_action(p1, GameAction::PassPriority)
        .expect("p1 pass to damage");
    let _ = engine
        .apply_action(p2, GameAction::PassPriority)
        .expect("p2 pass to damage");

    assert!(!engine.state.game.permanents.contains_key(&ObjectId(10)));
    assert!(!engine.state.game.permanents.contains_key(&ObjectId(20)));
    assert!(engine.state.game.zones.values().any(|z| {
        z.kind() == ZoneKind::Graveyard && z.owner() == Some(p1) && z.contains(ObjectId(10))
    }));
    assert!(engine.state.game.zones.values().any(|z| {
        z.kind() == ZoneKind::Graveyard && z.owner() == Some(p2) && z.contains(ObjectId(20))
    }));
}

#[test]
fn cr_704_5f_non_creature_survives_engine_run_sba_with_replacements() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("init");

    engine.register_card_in_zone(
        make_land(1, p1, "Plains", Color::White),
        ZoneKind::Battlefield,
        None,
    );
    assert!(!engine.state.game.permanents[&ObjectId(1)].is_creature);

    // Even with 0/0 stats and marked damage, non-creature survives both checks.
    if let Some(perm) = engine.state.game.permanents.get_mut(&ObjectId(1)) {
        perm.marked_damage = 3;
    }
    assert!(engine.state.game.check_state_based_actions().is_empty());
    let (sbas, outcomes) = engine.run_sba_with_replacements();
    assert!(sbas.is_empty());
    assert!(outcomes.is_empty());
    assert!(engine.state.game.permanents.contains_key(&ObjectId(1)));
    assert!(
        engine
            .state
            .game
            .zones
            .values()
            .any(|z| { z.kind() == ZoneKind::Battlefield && z.contains(ObjectId(1)) })
    );
}

#[test]
fn cr_800_4a_concede_cleans_permanents_control_stack_triggers_combat_and_priority() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3]).expect("init");
    advance_to_phase(&mut engine, Phase::PrecombatMain);

    // P2 owns a land (20) and a creature (21) on the battlefield.
    engine.register_card_in_zone(
        make_land(20, p2, "Swamp", Color::Black),
        ZoneKind::Battlefield,
        None,
    );
    let mut p2_creature = make_creature(
        21,
        p2,
        "Dread Stalker",
        ManaCost::new(vec![ManaSymbol::Generic(2)]),
        2,
        2,
        [],
        CommanderStatus::Standard,
    );
    p2_creature.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(p2_creature, ZoneKind::Battlefield, None);

    // P1 owns creature (10) which P2 currently controls via a ChangeController effect.
    let mut stolen = make_creature(
        10,
        p1,
        "Borrowed Guard",
        ManaCost::new(vec![ManaSymbol::Generic(2)]),
        2,
        3,
        [],
        CommanderStatus::Standard,
    );
    stolen.controller = p2;
    stolen.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(stolen, ZoneKind::Battlefield, None);
    engine.add_continuous_effect(ContinuousEffect {
        id: 1,
        source: ObjectId(20),
        timestamp: 0,
        layer: Layer::Control,
        target: ObjectId(10),
        effect: EffectModification::ChangeController(p2),
    });

    // P1 owns creature (11) attacking P3; P2 owns attacker (21) attacking P1; P1 attacks P2 with (12).
    let mut p1_attacker = make_creature(
        11,
        p1,
        "Sky Scout",
        ManaCost::new(vec![ManaSymbol::Generic(1)]),
        1,
        1,
        [],
        CommanderStatus::Standard,
    );
    p1_attacker.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(p1_attacker, ZoneKind::Battlefield, None);
    let mut p1_to_p2 = make_creature(
        12,
        p1,
        "Vanguard",
        ManaCost::new(vec![ManaSymbol::Generic(1)]),
        1,
        1,
        [],
        CommanderStatus::Standard,
    );
    p1_to_p2.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(p1_to_p2, ZoneKind::Battlefield, None);

    engine.state.current_attackers = vec![
        AttackerDeclaration {
            attacker: ObjectId(11),
            defender: p3,
        },
        AttackerDeclaration {
            attacker: ObjectId(21),
            defender: p1,
        },
        AttackerDeclaration {
            attacker: ObjectId(12),
            defender: p2,
        },
    ];
    engine.state.current_blockers = vec![
        BlockerDeclaration {
            blocker: ObjectId(10),
            attacker: ObjectId(11),
        },
        BlockerDeclaration {
            blocker: ObjectId(12),
            attacker: ObjectId(21),
        },
    ];

    // Put spells on the stack: P1's spell (31), P2's spell (32), and a spell owned by P2
    // but controlled by P3 (33).
    let p1_spell = make_spell(
        31,
        p1,
        "P1 Bolt",
        CardKind::Instant,
        SpellTiming::Instant,
        ManaCost::default(),
        TargetRequirement::None,
        AbilityEffectKind::GainLife(1),
    );
    let p2_spell = make_spell(
        32,
        p2,
        "P2 Curse",
        CardKind::Instant,
        SpellTiming::Instant,
        ManaCost::default(),
        TargetRequirement::None,
        AbilityEffectKind::GainLife(1),
    );
    let mut p2_owned_p3_ctrl = make_spell(
        33,
        p2,
        "P2 Stolen Spell",
        CardKind::Instant,
        SpellTiming::Instant,
        ManaCost::default(),
        TargetRequirement::None,
        AbilityEffectKind::GainLife(1),
    );
    p2_owned_p3_ctrl.controller = p3;
    engine.register_card_in_zone(p1_spell, ZoneKind::Hand, Some(p1));
    engine.register_card_in_zone(p2_spell, ZoneKind::Hand, Some(p2));
    engine.register_card_in_zone(p2_owned_p3_ctrl, ZoneKind::Stack, None);

    // P1 casts spell 31, passes priority to P2.
    let _ = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: ObjectId(31),
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .expect("p1 cast");
    let _ = engine
        .apply_action(p1, GameAction::PassPriority)
        .expect("p1 pass");
    assert_eq!(engine.state.game.priority.holder(), Some(p2));

    // P2 casts spell 32.
    let _ = engine
        .apply_action(
            p2,
            GameAction::CastSpell {
                object_id: ObjectId(32),
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .expect("p2 cast");

    // Push stack entry for P2-owned, P3-controlled spell 33.
    engine.state.game.stack.push(ef_mtg_rules::StackItem {
        id: ObjectId(999_001),
        kind: ef_mtg_rules::StackItemKind::Spell {
            object_id: ObjectId(33),
            controller: p3,
            card_def_id: CardDefId::new("spell-33"),
        },
    });
    let _ = engine.state.stack_payloads.insert(
        ObjectId(999_001),
        ef_mtg_rules::SpellStackPayload {
            source: ObjectId(33),
            controller: p3,
            owner: p2,
            name: "P2 Stolen Spell".to_owned(),
            targets: Vec::new(),
            effect: Some(AbilityEffectKind::GainLife(1)),
            enters_as_permanent: None,
        },
    );

    // Queue pending triggers for both P2 (must be purged) and P1 (must survive).
    engine.state.pending_triggers = vec![
        PendingTrigger {
            source: ObjectId(21),
            controller: p2,
            ability_id: AbilityId(2),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(11),
            controller: p1,
            ability_id: AbilityId(1),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
    ];

    // P2 concedes while holding priority.
    let res = engine
        .apply_action(p2, GameAction::Concede)
        .expect("p2 concedes");
    assert_eq!(res.game_over_winner, None);
    assert_eq!(
        engine.state.game.players[&p2].status,
        PlayerStatus::Lost(LossReason::Conceded)
    );
    assert!(engine.state.game.turn_order.is_eliminated(p2));

    // P2's owned permanents are gone from battlefield; P1's stolen permanent returns to P1.
    assert!(!engine.state.game.permanents.contains_key(&ObjectId(20)));
    assert!(!engine.state.game.permanents.contains_key(&ObjectId(21)));
    assert!(engine.state.game.zones.values().any(|z| {
        z.kind() == ZoneKind::Battlefield
            && !z.contains(ObjectId(20))
            && !z.contains(ObjectId(21))
            && z.contains(ObjectId(10))
    }));
    assert_eq!(engine.state.game.permanents[&ObjectId(10)].controller, p1);
    assert_eq!(engine.state.objects[&ObjectId(10)].controller, p1);
    assert_eq!(
        engine
            .effective_characteristics(ObjectId(10))
            .expect("eff")
            .controller,
        p1
    );
    assert!(engine.state.continuous_effects.is_empty());

    // P2's spell (32) and P2-owned spell (33) are gone from stack, payloads, and stack zone;
    // P1's spell (31) remains intact alongside P1's spawned trigger.
    let remaining_spells: Vec<ObjectId> = engine
        .state
        .game
        .stack
        .iter_top_down()
        .filter_map(|item| match item.kind {
            ef_mtg_rules::StackItemKind::Spell { object_id, .. } => Some(object_id),
            _ => None,
        })
        .collect();
    assert_eq!(remaining_spells, vec![ObjectId(31)]);
    assert!(!engine.state.stack_payloads.contains_key(&ObjectId(999_001)));
    assert!(engine.state.game.zones.values().any(|z| {
        z.kind() == ZoneKind::Stack
            && z.contains(ObjectId(31))
            && !z.contains(ObjectId(32))
            && !z.contains(ObjectId(33))
    }));

    // Only P1's pending trigger survived and was queued.
    assert_eq!(res.spawned_triggers.len(), 1);
    assert_eq!(res.spawned_triggers[0].stack_item.controller(), p1);
    assert!(engine.state.pending_triggers.is_empty());

    // Combat cleaned up: only P1 -> P3 attack remains; blockers tied to P2/returned control cleared.
    assert_eq!(
        engine.state.current_attackers,
        vec![AttackerDeclaration {
            attacker: ObjectId(11),
            defender: p3,
        }]
    );
    assert!(engine.state.current_blockers.is_empty());

    // Priority moved cleanly from P2 to P3 (next active seat), and P3 can pass without deadlock.
    assert_eq!(engine.state.game.priority.holder(), Some(p3));
    assert!(engine.apply_action(p3, GameAction::PassPriority).is_ok());
}

#[test]
fn cr_800_4a_active_player_concede_advances_turn_and_priority() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3]).expect("init");
    advance_to_phase(&mut engine, Phase::PrecombatMain);
    assert_eq!(engine.state.game.turn_order.active_player(), p1);
    assert_eq!(engine.state.game.priority.holder(), Some(p1));
    let turn_before = engine.state.game.turn_order.turn_number();

    let res = engine
        .apply_action(p1, GameAction::Concede)
        .expect("p1 concedes");
    assert_eq!(res.game_over_winner, None);
    assert_eq!(engine.state.game.turn_order.active_player(), p2);
    assert_eq!(engine.state.game.turn_order.turn_number(), turn_before + 1);
    assert_eq!(engine.state.game.priority.holder(), Some(p2));

    // Remaining players can continue passing priority cleanly.
    let _ = engine
        .apply_action(p2, GameAction::PassPriority)
        .expect("p2 passes");
    assert_eq!(engine.state.game.priority.holder(), Some(p3));
}

#[test]
fn non_creatures_cannot_attack_or_block_and_wrong_color_mana_reports_mana_mismatch() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3]).expect("init");
    advance_to_phase(&mut engine, Phase::PrecombatMain);

    let plains = make_land(101, p1, "Plains", Color::White);
    let opp_plains = make_land(102, p2, "Plains", Color::White);
    let mut beater = make_creature(
        103,
        p1,
        "Giant",
        ManaCost::default(),
        10,
        10,
        [],
        CommanderStatus::Standard,
    );
    beater.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(plains, ZoneKind::Battlefield, None);
    engine.register_card_in_zone(opp_plains, ZoneKind::Battlefield, None);
    engine.register_card_in_zone(beater, ZoneKind::Battlefield, None);

    // Wrong-color mana tap must report InsufficientMana (not InvalidTarget / CR 601.2c).
    let tap_err = engine
        .apply_action(
            p1,
            GameAction::TapForMana {
                object_id: ObjectId(101),
                color: Color::Blue,
            },
        )
        .expect_err("plains cannot tap for blue");
    assert!(matches!(
        tap_err,
        IllegalityReason::InsufficientMana {
            missing_generic: 0,
            ref missing_colored,
        } if missing_colored.get(&Color::Blue) == Some(&1)
    ));

    advance_to_phase(&mut engine, Phase::Combat(CombatStep::DeclareAttackers));
    assert!(
        engine
            .apply_action(
                p1,
                GameAction::DeclareAttackers {
                    declarations: vec![AttackerDeclaration {
                        attacker: ObjectId(101),
                        defender: p2,
                    }],
                },
            )
            .is_err(),
        "land must not attack"
    );

    engine
        .apply_action(
            p1,
            GameAction::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(103),
                    defender: p2,
                }],
            },
        )
        .expect("creature attacks");
    advance_to_phase(&mut engine, Phase::Combat(CombatStep::DeclareBlockers));

    // Non-defending player P3 cannot submit DeclareBlockers.
    assert_eq!(
        engine.explain_action_legality(
            p3,
            &GameAction::DeclareBlockers {
                declarations: Vec::new(),
            },
        ),
        ActionLegality::Illegal(IllegalityReason::NotYourPriority)
    );

    // Land cannot block attacking creature.
    assert!(
        engine
            .apply_action(
                p2,
                GameAction::DeclareBlockers {
                    declarations: vec![BlockerDeclaration {
                        blocker: ObjectId(102),
                        attacker: ObjectId(103),
                    }],
                },
            )
            .is_err(),
        "land must not block"
    );
}

#[test]
fn double_declare_blockers_rejects_already_assigned_blocker() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3]).expect("init");
    for id in [201, 202] {
        let mut atk = make_creature(
            id,
            p1,
            "Attacker",
            ManaCost::default(),
            3,
            3,
            [],
            CommanderStatus::Standard,
        );
        atk.summoning_sickness = SummoningSickness::Ready;
        engine.register_card_in_zone(atk, ZoneKind::Battlefield, None);
    }
    let blk = make_creature(
        210,
        p2,
        "Blocker",
        ManaCost::default(),
        2,
        2,
        [],
        CommanderStatus::Standard,
    );
    engine.register_card_in_zone(blk, ZoneKind::Battlefield, None);

    advance_to_phase(&mut engine, Phase::Combat(CombatStep::DeclareAttackers));
    engine
        .apply_action(
            p1,
            GameAction::DeclareAttackers {
                declarations: vec![
                    AttackerDeclaration {
                        attacker: ObjectId(201),
                        defender: p2,
                    },
                    AttackerDeclaration {
                        attacker: ObjectId(202),
                        defender: p2,
                    },
                ],
            },
        )
        .expect("declare attackers");
    advance_to_phase(&mut engine, Phase::Combat(CombatStep::DeclareBlockers));
    engine
        .apply_action(
            p2,
            GameAction::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(210),
                    attacker: ObjectId(201),
                }],
            },
        )
        .expect("first blocker declaration");
    assert!(
        engine
            .apply_action(
                p2,
                GameAction::DeclareBlockers {
                    declarations: vec![BlockerDeclaration {
                        blocker: ObjectId(210),
                        attacker: ObjectId(202),
                    }],
                },
            )
            .is_err(),
        "already-assigned blocker cannot be reused"
    );
}

#[test]
fn sba_elimination_runs_cr_800_4a_cleanup_and_resets_mid_combat_turn() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3, p4]).expect("init");
    let mut atk = make_creature(
        301,
        p1,
        "ActiveAttacker",
        ManaCost::default(),
        3,
        3,
        [],
        CommanderStatus::Standard,
    );
    atk.summoning_sickness = SummoningSickness::Ready;
    engine.register_card_in_zone(atk, ZoneKind::Battlefield, None);
    let p2_perm = make_creature(
        302,
        p2,
        "P2Ghost",
        ManaCost::default(),
        2,
        2,
        [],
        CommanderStatus::Standard,
    );
    engine.register_card_in_zone(p2_perm, ZoneKind::Battlefield, None);

    // Non-active P2 SBA loss cleans up permanents and combat entries.
    advance_to_phase(&mut engine, Phase::Combat(CombatStep::DeclareAttackers));
    engine
        .apply_action(
            p1,
            GameAction::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(301),
                    defender: p2,
                }],
            },
        )
        .expect("p1 attacks p2");
    engine.state.game.players.get_mut(&p2).expect("p2").life = 0;
    let _ = engine.run_sba_with_replacements();
    assert!(!engine.state.game.permanents.contains_key(&ObjectId(302)));
    assert!(engine.state.current_attackers.is_empty());

    // Active P1 SBA loss mid-combat resets phase, clears attackers/blockers, and empties mana pools.
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::Red), 2);
    engine.state.current_attackers.push(AttackerDeclaration {
        attacker: ObjectId(301),
        defender: p3,
    });
    engine.state.game.players.get_mut(&p1).expect("p1").life = 0;
    let _ = engine.run_sba_with_replacements();
    assert!(!engine.state.game.permanents.contains_key(&ObjectId(301)));
    assert!(engine.state.current_attackers.is_empty());
    assert!(engine.state.current_blockers.is_empty());
    assert_eq!(engine.state.game.turn_order.active_player(), p3);
    assert_eq!(
        engine.state.game.phase,
        Phase::Beginning(ef_mtg_rules::BeginningStep::Untap)
    );
    assert_eq!(engine.state.game.players[&p1].mana_pool.total(), 0);
}
