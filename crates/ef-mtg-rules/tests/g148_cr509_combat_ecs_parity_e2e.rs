#![forbid(unsafe_code)]
//! E2E tests for CR 509-510 multi-blocker combat keywords and edge interactions.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::{
    BlockValidationError, CombatCreature, CombatDamageStep, CombatDefenderTarget, CommanderStatus,
    ExtendedCombatKeywords, ExtendedCombatProfile, KeywordAbility, OrderedMultiBlockAssignment,
    SummoningSickness, resolve_multi_blocker_combat_cr509_510,
};
use ef_mtg_rules::commander::CommanderTracker;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::state::{PlayerState, TapState};

fn make_profile(
    id: u64,
    controller: PlayerId,
    power: i32,
    toughness: i32,
    keywords: &[KeywordAbility],
    extra: ExtendedCombatKeywords,
    commander_status: CommanderStatus,
) -> (ObjectId, ExtendedCombatProfile) {
    let oid = ObjectId(id);
    let creature = CombatCreature {
        object_id: oid,
        controller,
        power,
        toughness,
        marked_damage: 0,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        commander_status,
        keywords: keywords.iter().copied().collect::<BTreeSet<_>>(),
    };
    (oid, ExtendedCombatProfile::new(creature, extra))
}

fn two_players(life: i32) -> (BTreeMap<PlayerId, PlayerState>, PlayerId, PlayerId) {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut players = BTreeMap::new();
    let _ = players.insert(p1, PlayerState::new(p1, life));
    let _ = players.insert(p2, PlayerState::new(p2, life));
    (players, p1, p2)
}

#[test]
fn trample_deathtouch_vs_indestructible_and_protection_blockers() {
    let (mut players, p1, p2) = two_players(40);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::new();

    // 6/6 Trample + Deathtouch + Lifelink commander attacking p2.
    let (att_id, att) = make_profile(
        1,
        p1,
        6,
        6,
        &[
            KeywordAbility::Trample,
            KeywordAbility::Deathtouch,
            KeywordAbility::Lifelink,
        ],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Commander,
    );
    // Blocker 1: 2/8 Indestructible -> lethal is 1 due to deathtouch, survives!
    let (b1_id, b1) = make_profile(
        2,
        p2,
        2,
        8,
        &[],
        ExtendedCombatKeywords::INDESTRUCTIBLE,
        CommanderStatus::Standard,
    );
    // Blocker 2: 1/5 Protection from attacker -> lethal is 1, damage prevented, excess still tramples!
    let (b2_id, b2) = make_profile(
        3,
        p2,
        1,
        5,
        &[],
        ExtendedCombatKeywords::PROTECTION_FROM_ATTACKER,
        CommanderStatus::Standard,
    );
    let _ = profiles.insert(att_id, att);
    let _ = profiles.insert(b1_id, b1);
    let _ = profiles.insert(b2_id, b2);

    let assignments = vec![OrderedMultiBlockAssignment {
        attacker: att_id,
        target: CombatDefenderTarget::Player(p2),
        ordered_blockers: vec![b1_id, b2_id],
    }];
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &assignments,
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid multi-block");

    // 1 to b1 (marked, indestructible survivor), 1 to b2 (prevented), 4 tramples to p2!
    assert_eq!(profiles[&b1_id].creature.marked_damage, 1);
    assert_eq!(profiles[&b2_id].creature.marked_damage, 0);
    assert_eq!(outcome.prevented_by_protection, vec![(att_id, b2_id, 1)]);
    assert_eq!(outcome.survivors_with_indestructible, vec![b1_id]);
    assert!(outcome.summary.creatures_to_destroy.is_empty());
    assert_eq!(
        outcome.excess_trample_to_target,
        vec![(att_id, CombatDefenderTarget::Player(p2), 4)]
    );
    assert_eq!(players[&p2].life, 36);
    assert_eq!(tracker.combat_damage_dealt(p2, att_id), 4);
    // Lifelink gains 1 (from b1) + 4 (from p2) = 5 (NOT the 1 prevented by protection).
    assert_eq!(players[&p1].life, 45);
}

#[test]
fn first_strike_kills_blocker_before_regular_and_double_strike_hits_twice() {
    let (mut players, p1, p2) = two_players(20);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::new();

    // 3/3 Double Strike + Trample attacking p2.
    let (att_id, att) = make_profile(
        10,
        p1,
        3,
        3,
        &[KeywordAbility::Trample],
        ExtendedCombatKeywords::DOUBLE_STRIKE,
        CommanderStatus::Standard,
    );
    // 5/2 blocker dies during First Strike -> deals NO regular damage back!
    let (b1_id, b1) = make_profile(
        11,
        p2,
        5,
        2,
        &[],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let _ = profiles.insert(att_id, att);
    let _ = profiles.insert(b1_id, b1);

    let assignments = vec![OrderedMultiBlockAssignment {
        attacker: att_id,
        target: CombatDefenderTarget::Player(p2),
        ordered_blockers: vec![b1_id],
    }];
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &assignments,
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid block");

    assert!(outcome.first_strike_step_ran);
    assert!(outcome.regular_step_ran);
    // First strike: 2 to b1 (lethal), 1 tramples to p2; b1 dies.
    // Regular: attacker hits p2 for 3 more; attacker takes 0 damage!
    assert_eq!(profiles[&att_id].creature.marked_damage, 0);
    assert_eq!(outcome.summary.creatures_to_destroy, vec![b1_id]);
    assert_eq!(players[&p2].life, 16);
    assert_eq!(
        outcome.double_strike_hits,
        vec![
            (att_id, CombatDamageStep::FirstStrike, 3),
            (att_id, CombatDamageStep::Regular, 3),
        ]
    );
}

#[test]
fn menace_rejects_single_blocker_and_allows_ordered_multi_block_with_planeswalker_and_battle() {
    let (mut players, p1, p2) = two_players(20);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::new();

    let (menace_id, menace) = make_profile(
        20,
        p1,
        5,
        4,
        &[KeywordAbility::Menace, KeywordAbility::Trample],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let (b1_id, b1) = make_profile(
        21,
        p2,
        2,
        2,
        &[],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let (b2_id, b2) = make_profile(
        22,
        p2,
        1,
        1,
        &[],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let _ = profiles.insert(menace_id, menace);
    let _ = profiles.insert(b1_id, b1);
    let _ = profiles.insert(b2_id, b2);

    // Single blocker rejected for Menace.
    let err = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: menace_id,
            target: CombatDefenderTarget::Planeswalker(ObjectId(90)),
            ordered_blockers: vec![b1_id],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect_err("menace rejects single blocker");
    assert_eq!(
        err,
        BlockValidationError::MenaceRequiresTwoBlockers {
            attacker: menace_id,
            blocker_count: 1,
        }
    );

    // Two blockers ordered [b1(2/2), b2(1/1)] -> 2 to b1, 1 to b2, 2 tramples to Planeswalker(90).
    let pw_outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: menace_id,
            target: CombatDefenderTarget::Planeswalker(ObjectId(90)),
            ordered_blockers: vec![b1_id, b2_id],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("two blockers valid for menace");
    assert_eq!(pw_outcome.planeswalker_damage.get(&ObjectId(90)), Some(&2));
    assert_eq!(pw_outcome.summary.creatures_to_destroy, vec![b1_id, b2_id]);
    assert_eq!(profiles[&menace_id].creature.marked_damage, 3);

    // Unblocked attack against a Battle records battle damage directly.
    let (battle_att_id, battle_att) = make_profile(
        23,
        p1,
        4,
        4,
        &[KeywordAbility::Lifelink],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let _ = profiles.insert(battle_att_id, battle_att);
    let battle_outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: battle_att_id,
            target: CombatDefenderTarget::Battle(ObjectId(91)),
            ordered_blockers: Vec::new(),
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("unblocked battle hit");
    assert_eq!(battle_outcome.battle_damage.get(&ObjectId(91)), Some(&4));
    assert_eq!(players[&p1].life, 24);
}
