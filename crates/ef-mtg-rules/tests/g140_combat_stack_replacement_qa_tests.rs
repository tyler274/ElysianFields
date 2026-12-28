#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::{
    AbilityId, AttackerDeclaration, BlockValidationError, BlockerDeclaration, CardDefId,
    CombatCreature, CombatDamageEvent, CombatDamageStep, CommanderStatus, CommanderTracker,
    DestroyReason, FormatRules, GameState, KeywordAbility, LETHAL_COMMANDER_DAMAGE, LossReason,
    ObjectId, PendingTrigger, PermanentState, PlayerId, PlayerStatus, ReplacementEffect,
    ReplacementEvent, ReplacementKind, ReplacementOutcome, ReplacementState, SbaAction, Stack,
    StackItem, StackItemKind, SummoningSickness, TapState, TriggerTiming, TurnOrder, ZoneKind,
    apply_replacement, push_triggers_apnap, resolve_combat_damage, validate_blockers,
};

fn creature(
    id: u64,
    controller: u32,
    power: i32,
    toughness: i32,
    commander_status: CommanderStatus,
    keywords: &[KeywordAbility],
) -> CombatCreature {
    CombatCreature {
        object_id: ObjectId(id),
        controller: PlayerId(controller),
        power,
        toughness,
        marked_damage: 0,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        commander_status,
        keywords: keywords.iter().copied().collect(),
    }
}

fn perm(
    id: u64,
    controller: u32,
    toughness: i32,
    marked_damage: u32,
    name: &str,
) -> PermanentState {
    PermanentState {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(name),
        controller: PlayerId(controller),
        owner: PlayerId(controller),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 3,
        toughness,
        marked_damage,
        is_creature: true,
    }
}

#[test]
fn stack_lifo_and_apnap_trigger_resolution_order() {
    let mut stack = Stack::new();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    let spell_bottom = StackItem {
        id: ObjectId(1),
        kind: StackItemKind::Spell {
            object_id: ObjectId(1),
            controller: p1,
            card_def_id: CardDefId::new("bottom-spell"),
        },
    };
    let spell_mid = StackItem {
        id: ObjectId(2),
        kind: StackItemKind::Spell {
            object_id: ObjectId(2),
            controller: p2,
            card_def_id: CardDefId::new("mid-spell"),
        },
    };
    let spell_top = StackItem {
        id: ObjectId(3),
        kind: StackItemKind::Spell {
            object_id: ObjectId(3),
            controller: p3,
            card_def_id: CardDefId::new("top-spell"),
        },
    };

    stack.push(spell_bottom);
    stack.push(spell_mid);
    stack.push(spell_top);

    assert_eq!(stack.len(), 3);
    assert_eq!(stack.peek().map(|item| item.id), Some(ObjectId(3)));
    let top_down: Vec<ObjectId> = stack.iter_top_down().map(|item| item.id).collect();
    assert_eq!(top_down, vec![ObjectId(3), ObjectId(2), ObjectId(1)]);

    // Removing P2's item keeps P3 above P1 in strict LIFO order.
    let removed = stack.remove_by_player(p2);
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].id, ObjectId(2));
    assert_eq!(stack.pop().map(|item| item.id), Some(ObjectId(3)));
    assert_eq!(stack.pop().map(|item| item.id), Some(ObjectId(1)));
    assert!(stack.is_empty());

    // APNAP ordering: P1 (active) goes on bottom, P2 middle, P3 top (resolves first).
    let turn_order = TurnOrder::new(vec![p1, p2, p3]).expect("valid turn order");
    let mut next_id = 100;
    let triggers = vec![
        PendingTrigger {
            source: ObjectId(10),
            controller: p1,
            ability_id: AbilityId(1),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(20),
            controller: p2,
            ability_id: AbilityId(2),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(30),
            controller: p3,
            ability_id: AbilityId(3),
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
    ];
    let pushed = push_triggers_apnap(&mut stack, &turn_order, p1, triggers, &mut next_id);
    assert_eq!(pushed.len(), 3);
    assert_eq!(next_id, 103);

    let pop_controllers: Vec<PlayerId> = std::iter::from_fn(|| stack.pop())
        .map(|item| item.controller())
        .collect();
    assert_eq!(pop_controllers, vec![p3, p2, p1]);
}

#[test]
fn combat_keywords_flying_reach_first_strike_deathtouch_trample_lifelink() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // Flying cannot be blocked by ground creature, can be blocked by reach creature.
    let mut evasive_map = BTreeMap::new();
    let _ = evasive_map.insert(
        ObjectId(1),
        creature(
            1,
            1,
            3,
            3,
            CommanderStatus::Standard,
            &[KeywordAbility::Flying],
        ),
    );
    let _ = evasive_map.insert(
        ObjectId(2),
        creature(2, 2, 2, 2, CommanderStatus::Standard, &[]),
    );
    let _ = evasive_map.insert(
        ObjectId(3),
        creature(
            3,
            2,
            2,
            4,
            CommanderStatus::Standard,
            &[KeywordAbility::Reach],
        ),
    );
    let attackers = [AttackerDeclaration {
        attacker: ObjectId(1),
        defender: p2,
    }];
    let ground_block = [BlockerDeclaration {
        blocker: ObjectId(2),
        attacker: ObjectId(1),
    }];
    assert_eq!(
        validate_blockers(p2, &attackers, &ground_block, &evasive_map),
        Err(BlockValidationError::FlyingCannotBeBlocked {
            attacker: ObjectId(1),
            blocker: ObjectId(2),
        })
    );
    let reach_block = [BlockerDeclaration {
        blocker: ObjectId(3),
        attacker: ObjectId(1),
    }];
    assert!(validate_blockers(p2, &attackers, &reach_block, &evasive_map).is_ok());

    // First Strike + Deathtouch + Trample + Lifelink commander vs large blocker.
    let mut game = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("valid game");
    let mut combat_creatures = BTreeMap::new();
    let _ = combat_creatures.insert(
        ObjectId(10),
        creature(
            10,
            1,
            6,
            4,
            CommanderStatus::Commander,
            &[
                KeywordAbility::FirstStrike,
                KeywordAbility::Deathtouch,
                KeywordAbility::Trample,
                KeywordAbility::Lifelink,
            ],
        ),
    );
    let _ = combat_creatures.insert(
        ObjectId(20),
        creature(20, 2, 8, 8, CommanderStatus::Standard, &[]),
    );

    let atk = [AttackerDeclaration {
        attacker: ObjectId(10),
        defender: p2,
    }];
    let blk = [BlockerDeclaration {
        blocker: ObjectId(20),
        attacker: ObjectId(10),
    }];
    let mut tracker = CommanderTracker::default();
    let summary = resolve_combat_damage(
        &atk,
        &blk,
        &mut combat_creatures,
        &mut game.players,
        &mut tracker,
    );

    assert!(summary.used_first_strike_step);
    assert!(summary.creatures_to_destroy.contains(&ObjectId(20)));
    assert!(!summary.creatures_to_destroy.contains(&ObjectId(10)));

    // 1 lethal deathtouch damage to blocker, 5 trample damage to P2, 6 lifelink gained by P1.
    assert_eq!(game.players[&p2].life, 35);
    assert_eq!(game.players[&p1].life, 46);
    assert_eq!(tracker.combat_damage_dealt(p2, ObjectId(10)), 5);
    assert!(summary.events.iter().any(|ev| matches!(
        ev,
        CombatDamageEvent::DealtToCreature {
            source: ObjectId(10),
            target: ObjectId(20),
            amount: 1,
            deathtouch: true,
            step: CombatDamageStep::FirstStrike,
        }
    )));
    assert!(summary.events.iter().any(|ev| matches!(
        ev,
        CombatDamageEvent::DealtToPlayer {
            source: ObjectId(10),
            target: PlayerId(2),
            amount: 5,
            commander_status: CommanderStatus::Commander,
            step: CombatDamageStep::FirstStrike,
        }
    )));
    let lifelink_total: u32 = summary
        .events
        .iter()
        .filter_map(|ev| match ev {
            CombatDamageEvent::LifeGained {
                player: PlayerId(1),
                source: ObjectId(10),
                amount,
                step: CombatDamageStep::FirstStrike,
            } => Some(*amount),
            _ => None,
        })
        .sum();
    assert_eq!(lifelink_total, 6);
}

#[test]
fn replacement_effects_and_sbas_zero_toughness_lethal_commander_and_life() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let cmdr = ObjectId(77);

    let mut replacements = vec![
        ReplacementEffect {
            id: 1,
            source: cmdr,
            target: cmdr,
            kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
            state: ReplacementState::Active,
        },
        ReplacementEffect {
            id: 2,
            source: ObjectId(50),
            target: ObjectId(50),
            kind: ReplacementKind::PreventDamage { amount: 3 },
            state: ReplacementState::Active,
        },
        ReplacementEffect {
            id: 3,
            source: ObjectId(60),
            target: ObjectId(60),
            kind: ReplacementKind::ShieldPreventAllOnce,
            state: ReplacementState::Active,
        },
    ];

    // Commander moving to graveyard is rewritten to Command zone (CR 903.9a).
    let death_event = ReplacementEvent::ZoneChange {
        object_id: cmdr,
        commander_status: CommanderStatus::Commander,
        from: ZoneKind::Battlefield,
        to: ZoneKind::Graveyard,
    };
    assert_eq!(
        apply_replacement(death_event, &mut replacements),
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::ZoneChange {
                object_id: cmdr,
                commander_status: CommanderStatus::Commander,
                from: ZoneKind::Battlefield,
                to: ZoneKind::Command,
            },
            applied_effect_id: 1,
            rule_ref: "CR 903.9a".to_owned(),
        }
    );

    // PreventDamage reduces 5 -> 2.
    assert_eq!(
        apply_replacement(
            ReplacementEvent::Damage {
                target: ObjectId(50),
                amount: 5,
            },
            &mut replacements,
        ),
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::Damage {
                target: ObjectId(50),
                amount: 2,
            },
            applied_effect_id: 2,
            rule_ref: "CR 615.1".to_owned(),
        }
    );

    // ShieldPreventAllOnce prevents first hit and is consumed before second hit.
    let hit = ReplacementEvent::Damage {
        target: ObjectId(60),
        amount: 4,
    };
    assert_eq!(
        apply_replacement(hit, &mut replacements),
        ReplacementOutcome::PreventedAll {
            applied_effect_id: 3,
            rule_ref: "CR 614.1".to_owned(),
        }
    );
    assert_eq!(
        apply_replacement(hit, &mut replacements),
        ReplacementOutcome::Unchanged(hit)
    );

    // SBA checks: zero toughness, lethal marked damage, <= 0 life, and >= 21 commander damage.
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p1, p2, p3]).expect("valid game");
    let _ = state
        .permanents
        .insert(ObjectId(11), perm(11, 1, 0, 0, "zero-toughness"));
    let _ = state
        .permanents
        .insert(ObjectId(12), perm(12, 1, 3, 3, "lethal-marked"));
    state.players.get_mut(&p2).expect("p2").life = 0;
    let _ =
        state
            .commander_tracker
            .record_commander_combat_damage(p3, cmdr, LETHAL_COMMANDER_DAMAGE);

    let actions = state.check_state_based_actions();
    assert!(actions.contains(&SbaAction::DestroyPermanent {
        object_id: ObjectId(11),
        reason: DestroyReason::ZeroOrLessToughness,
    }));
    assert!(actions.contains(&SbaAction::DestroyPermanent {
        object_id: ObjectId(12),
        reason: DestroyReason::LethalDamage,
    }));
    assert!(actions.contains(&SbaAction::PlayerLoses {
        player: p2,
        reason: LossReason::ZeroOrLessLife,
    }));
    assert!(actions.contains(&SbaAction::PlayerLoses {
        player: p3,
        reason: LossReason::LethalCommanderDamage(cmdr),
    }));

    state.apply_sba(&actions);
    assert!(!state.permanents.contains_key(&ObjectId(11)));
    assert!(!state.permanents.contains_key(&ObjectId(12)));
    assert_eq!(state.players[&p1].status, PlayerStatus::Active);
    assert_eq!(
        state.players[&p2].status,
        PlayerStatus::Lost(LossReason::ZeroOrLessLife)
    );
    assert_eq!(
        state.players[&p3].status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(cmdr))
    );
}
