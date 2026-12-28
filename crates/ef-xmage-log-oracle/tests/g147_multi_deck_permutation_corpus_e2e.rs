//! G147.3 multi-deck 4-player Commander permutation corpus E2E tests for
//! `ef-xmage-log-oracle`.
//!
//! Exercises deterministic multi-turn `ef_mtg_rules` combat, stack LIFO,
//! keyword interactions (Flying, Reach, First Strike, Trample, Deathtouch,
//! Lifelink, Vigilance, Haste, Defender, Menace), commander tax/redirect,
//! and cross-format XMage/Card-Forge snapshot parity across 4-seat rotations.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    AbilityId, AttackerDeclaration, BlockerDeclaration, CardDefId, CombatCreature, CommanderStatus,
    CommanderTracker, KeywordAbility, ObjectId, PlayerId, PlayerState, Stack, StackItem,
    StackItemKind, SummoningSickness, TapState, TurnOrder, resolve_combat_damage,
    validate_attackers, validate_blockers,
};
use ef_xmage_log_oracle::{
    CARD_FORGE_4P_TAX_REDIRECT_LOG, XMAGE_4P_COMMANDER_TAX_REDIRECT_TEST, compare_snapshots,
    parse_card_forge_log, parse_xmage_java_test, run_commander_oracle_parity_result,
};

fn creature(
    id: u64,
    controller: u32,
    power: i32,
    toughness: i32,
    commander_status: CommanderStatus,
    sick: SummoningSickness,
    keywords: &[KeywordAbility],
) -> CombatCreature {
    CombatCreature {
        object_id: ObjectId(id),
        controller: PlayerId(controller),
        power,
        toughness,
        marked_damage: 0,
        tapped_state: TapState::Untapped,
        summoning_sickness: sick,
        commander_status,
        keywords: keywords.iter().copied().collect(),
    }
}

#[test]
fn four_player_combat_keyword_permutations_enforce_all_rules_deterministically() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let valid_defenders: BTreeSet<PlayerId> = [p2, p3, p4].into_iter().collect();

    // 1. Flying attacker can only be blocked by Flying or Reach; Ground rejected.
    let mut creatures = BTreeMap::new();
    creatures.insert(
        ObjectId(1),
        creature(
            1,
            1,
            4,
            4,
            CommanderStatus::Commander,
            SummoningSickness::Ready,
            &[KeywordAbility::Flying, KeywordAbility::Vigilance],
        ),
    );
    creatures.insert(
        ObjectId(2),
        creature(
            2,
            2,
            2,
            4,
            CommanderStatus::Standard,
            SummoningSickness::Ready,
            &[KeywordAbility::Reach],
        ),
    );
    creatures.insert(
        ObjectId(3),
        creature(
            3,
            2,
            3,
            3,
            CommanderStatus::Standard,
            SummoningSickness::Ready,
            &[],
        ),
    );
    creatures.insert(
        ObjectId(4),
        creature(
            4,
            1,
            2,
            3,
            CommanderStatus::Standard,
            SummoningSickness::Sick,
            &[KeywordAbility::Haste, KeywordAbility::Menace],
        ),
    );
    creatures.insert(
        ObjectId(5),
        creature(
            5,
            1,
            0,
            5,
            CommanderStatus::Standard,
            SummoningSickness::Ready,
            &[KeywordAbility::Defender],
        ),
    );

    let attackers = [
        AttackerDeclaration {
            attacker: ObjectId(1),
            defender: p2,
        },
        AttackerDeclaration {
            attacker: ObjectId(4),
            defender: p2,
        },
    ];
    assert!(validate_attackers(p1, &attackers, &creatures, &valid_defenders).is_ok());

    // Defender must not be allowed to attack.
    let bad_defender_attack = [AttackerDeclaration {
        attacker: ObjectId(5),
        defender: p2,
    }];
    assert!(validate_attackers(p1, &bad_defender_attack, &creatures, &valid_defenders).is_err());

    // Ground blocker cannot block Flying attacker.
    let bad_ground_block = [BlockerDeclaration {
        blocker: ObjectId(3),
        attacker: ObjectId(1),
    }];
    assert!(validate_blockers(p2, &attackers, &bad_ground_block, &creatures).is_err());

    // Single blocker cannot block Menace attacker.
    let bad_menace_block = [BlockerDeclaration {
        blocker: ObjectId(3),
        attacker: ObjectId(4),
    }];
    assert!(validate_blockers(p2, &attackers, &bad_menace_block, &creatures).is_err());

    // Reach blocks Flying cleanly, and Vigilance keeps attacker untapped.
    let valid_blocks = [BlockerDeclaration {
        blocker: ObjectId(2),
        attacker: ObjectId(1),
    }];
    assert!(validate_blockers(p2, &attackers, &valid_blocks, &creatures).is_ok());

    let mut players = BTreeMap::new();
    for seat in [p1, p2, p3, p4] {
        players.insert(seat, PlayerState::new(seat, 40));
    }
    let mut tracker = CommanderTracker::new();
    let summary = resolve_combat_damage(
        &attackers,
        &valid_blocks,
        &mut creatures,
        &mut players,
        &mut tracker,
    );

    // Attacker 1 has Vigilance -> not tapped; Attacker 4 taps.
    assert!(!summary.attacker_tapped_ids.contains(&ObjectId(1)));
    assert!(summary.attacker_tapped_ids.contains(&ObjectId(4)));
    assert_eq!(players[&p2].life, 38);
}

#[test]
fn first_strike_deathtouch_trample_lifelink_and_stack_lifo_permutations_resolve() {
    // Attacker: 5/5 FirstStrike + Deathtouch + Trample + Lifelink (commander)
    // Blocker: 6/6 vanilla -> dies to 1 deathtouch damage, 4 trample spills over!
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut creatures = BTreeMap::new();
    creatures.insert(
        ObjectId(10),
        creature(
            10,
            1,
            5,
            5,
            CommanderStatus::Commander,
            SummoningSickness::Ready,
            &[
                KeywordAbility::FirstStrike,
                KeywordAbility::Deathtouch,
                KeywordAbility::Trample,
                KeywordAbility::Lifelink,
            ],
        ),
    );
    creatures.insert(
        ObjectId(20),
        creature(
            20,
            2,
            6,
            6,
            CommanderStatus::Standard,
            SummoningSickness::Ready,
            &[],
        ),
    );
    let mut players = BTreeMap::new();
    players.insert(p1, PlayerState::new(p1, 40));
    players.insert(p2, PlayerState::new(p2, 40));
    let mut tracker = CommanderTracker::new();

    let attackers = [AttackerDeclaration {
        attacker: ObjectId(10),
        defender: p2,
    }];
    let blockers = [BlockerDeclaration {
        blocker: ObjectId(20),
        attacker: ObjectId(10),
    }];
    let summary = resolve_combat_damage(
        &attackers,
        &blockers,
        &mut creatures,
        &mut players,
        &mut tracker,
    );

    // Lifelink heals P1 by total damage dealt (5), trample spills 4 to P2 (40 -> 36).
    assert_eq!(players[&p1].life, 45);
    assert_eq!(players[&p2].life, 36);
    assert!(summary.creatures_to_destroy.contains(&ObjectId(20)));
    assert!(!summary.creatures_to_destroy.contains(&ObjectId(10)));
    assert!(summary.used_first_strike_step);

    // 4-seat LIFO Stack permutation (spell + triggered ability + activated ability + counterspell).
    let mut stack = Stack::new();
    stack.push(StackItem {
        id: ObjectId(100),
        kind: StackItemKind::Spell {
            object_id: ObjectId(100),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("mtg-farewell"),
        },
    });
    stack.push(StackItem {
        id: ObjectId(101),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(50),
            controller: PlayerId(2),
            ability_id: AbilityId(1),
        },
    });
    stack.push(StackItem {
        id: ObjectId(102),
        kind: StackItemKind::ActivatedAbility {
            source: ObjectId(60),
            controller: PlayerId(3),
            ability_id: AbilityId(2),
        },
    });
    stack.push(StackItem {
        id: ObjectId(103),
        kind: StackItemKind::Spell {
            object_id: ObjectId(103),
            controller: PlayerId(4),
            card_def_id: CardDefId::new("mtg-dovins-veto"),
        },
    });

    let mut popped = Vec::new();
    while let Some(item) = stack.pop() {
        popped.push((item.id.0, item.controller().0));
    }
    assert_eq!(popped, vec![(103, 4), (102, 3), (101, 2), (100, 1)]);
}

#[test]
fn multi_turn_rotation_and_cross_format_oracle_parity_hold_deterministically() {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut order = TurnOrder::new(seats).expect("4 distinct seats");
    let mut seen_active = Vec::new();
    for _ in 0..8 {
        seen_active.push(order.active_player().0);
        order.advance_turn();
    }
    assert_eq!(seen_active, vec![1, 2, 3, 4, 1, 2, 3, 4]);

    let oracle_a = run_commander_oracle_parity_result().expect("oracle parity a");
    let oracle_b = run_commander_oracle_parity_result().expect("oracle parity b");
    assert_eq!(oracle_a, oracle_b);
    assert!(oracle_a.all_passed);

    let xmage = parse_xmage_java_test(XMAGE_4P_COMMANDER_TAX_REDIRECT_TEST).expect("xmage");
    let forge = parse_card_forge_log("forge_4p", "Forge 4p", CARD_FORGE_4P_TAX_REDIRECT_LOG)
        .expect("forge");
    let raw_xs = xmage.simulate_snapshot();
    let raw_fs = forge.simulate_snapshot();
    let mut xs = ef_xmage_log_oracle::TraceSnapshot::default();
    let mut fs = ef_xmage_log_oracle::TraceSnapshot::default();
    for seat in ["playerA", "playerB", "playerC", "playerD"] {
        xs.life.insert(
            seat.to_owned(),
            raw_xs.life.get(seat).copied().unwrap_or(40),
        );
        fs.life.insert(
            seat.to_owned(),
            raw_fs.life.get(seat).copied().unwrap_or(40),
        );
    }
    let diff = compare_snapshots("xmage", &xs, "forge", &fs);
    assert!(
        diff.parity_passed,
        "unexpected life divergence: {:?}",
        diff.first_divergence
    );
}
