#![forbid(unsafe_code)]
//! E2E tests for Bot AI CR 509-510 multi-blocker and extended-keyword combat evaluation.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_bot_ai::{
    Cr509CombatContext, Cr509CombatEvalConfig, evaluate_cr509_multi_blocker_line,
    evaluate_lethal_assignment_preview, select_best_blocker_order_for_attacker,
    select_best_defensive_cr509_block,
};
use ef_mtg_rules::combat::{
    CombatCreature, CombatDamageStep, CombatDefenderTarget, CommanderStatus,
    ExtendedCombatKeywords, ExtendedCombatProfile, KeywordAbility, OrderedMultiBlockAssignment,
    SummoningSickness,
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
    (
        oid,
        ExtendedCombatProfile::new(
            CombatCreature {
                object_id: oid,
                controller,
                power,
                toughness,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status,
                keywords: keywords.iter().copied().collect::<BTreeSet<_>>(),
            },
            extra,
        ),
    )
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
fn ai_values_deathtouch_trample_vs_indestructible_and_protection_blockers() {
    let (players, p1, p2) = two_players(20);
    let tracker = CommanderTracker::new();
    let config = Cr509CombatEvalConfig::default();

    // 6/6 Trample + Deathtouch + Lifelink commander.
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
    let (ind_id, ind) = make_profile(
        2,
        p2,
        2,
        10,
        &[],
        ExtendedCombatKeywords::INDESTRUCTIBLE,
        CommanderStatus::Standard,
    );
    let (prot_id, prot) = make_profile(
        3,
        p2,
        1,
        8,
        &[],
        ExtendedCombatKeywords::PROTECTION_FROM_ATTACKER,
        CommanderStatus::Standard,
    );

    let mut profiles = BTreeMap::new();
    let _ = profiles.insert(att_id, att);
    let _ = profiles.insert(ind_id, ind.clone());
    let _ = profiles.insert(prot_id, prot);

    // Lethal assignment preview is 1 against indestructible blocker with deathtouch.
    assert_eq!(
        evaluate_lethal_assignment_preview(&ind.creature, true, false),
        1
    );
    assert_eq!(
        evaluate_lethal_assignment_preview(&ind.creature, true, true),
        0
    );

    let ctx = Cr509CombatContext {
        attacker_player: p1,
        defender_player: p2,
        profiles: &profiles,
        players: &players,
        tracker: &tracker,
        config: &config,
    };
    let eval = evaluate_cr509_multi_blocker_line(
        &ctx,
        &[OrderedMultiBlockAssignment {
            attacker: att_id,
            target: CombatDefenderTarget::Player(p2),
            ordered_blockers: vec![ind_id, prot_id],
        }],
    )
    .expect("valid evaluation");

    assert_eq!(eval.excess_trample_damage, 4);
    assert_eq!(eval.prevented_by_protection, 1);
    assert_eq!(eval.indestructible_survivors, vec![ind_id]);
    assert_eq!(eval.defender_life_delta, -4);
    assert_eq!(eval.attacker_life_delta, 5);
    assert_eq!(eval.commander_damage_added.get(&(p2, att_id)), Some(&4));
    assert!(eval.ev_bps > 0);
}

#[test]
fn ai_prefers_best_blocker_order_for_first_strike_double_strike_kill() {
    let (players, p1, p2) = two_players(20);
    let tracker = CommanderTracker::new();
    let config = Cr509CombatEvalConfig::default();

    // 3/3 Double Strike + Trample vs a 6/2 blocker and a 1/5 blocker.
    let (att_id, att) = make_profile(
        10,
        p1,
        3,
        3,
        &[KeywordAbility::Trample],
        ExtendedCombatKeywords::DOUBLE_STRIKE,
        CommanderStatus::Standard,
    );
    let (fragile_id, fragile) = make_profile(
        11,
        p2,
        6,
        2,
        &[],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let (wall_id, wall) = make_profile(
        12,
        p2,
        1,
        5,
        &[],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );

    let mut profiles = BTreeMap::new();
    let _ = profiles.insert(att_id, att);
    let _ = profiles.insert(fragile_id, fragile);
    let _ = profiles.insert(wall_id, wall);

    let ctx = Cr509CombatContext {
        attacker_player: p1,
        defender_player: p2,
        profiles: &profiles,
        players: &players,
        tracker: &tracker,
        config: &config,
    };
    // Ordering [fragile(6/2), wall(1/5)] kills fragile in First Strike so attacker survives!
    let (best_order, best_eval) = select_best_blocker_order_for_attacker(
        &ctx,
        att_id,
        CombatDefenderTarget::Player(p2),
        &[wall_id, fragile_id],
    )
    .expect("best order found");

    assert_eq!(best_order, vec![fragile_id, wall_id]);
    assert!(best_eval.first_strike_step_ran);
    assert!(best_eval.attacker_losses.is_empty());
    assert_eq!(best_eval.defender_losses, vec![fragile_id]);
    assert_eq!(
        best_eval.double_strike_hits,
        vec![
            (att_id, CombatDamageStep::FirstStrike, 3),
            (att_id, CombatDamageStep::Regular, 3),
        ]
    );
}

#[test]
fn ai_defensive_block_search_respects_menace_and_prevents_lethal() {
    let (players, p1, p2) = two_players(5);
    let tracker = CommanderTracker::new();
    let config = Cr509CombatEvalConfig::default();

    // 5/5 Menace attacker threatening lethal on p2 at 5 life.
    let (menace_id, menace) = make_profile(
        20,
        p1,
        5,
        5,
        &[KeywordAbility::Menace],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let (b1_id, b1) = make_profile(
        21,
        p2,
        1,
        1,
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

    let mut profiles = BTreeMap::new();
    let _ = profiles.insert(menace_id, menace);
    let _ = profiles.insert(b1_id, b1);
    let _ = profiles.insert(b2_id, b2);

    let ctx = Cr509CombatContext {
        attacker_player: p1,
        defender_player: p2,
        profiles: &profiles,
        players: &players,
        tracker: &tracker,
        config: &config,
    };
    // Must commit BOTH blockers (single blocker illegal for Menace, no-block loses immediately!).
    let (chosen, eval) = select_best_defensive_cr509_block(
        &ctx,
        menace_id,
        CombatDefenderTarget::Player(p2),
        &[b1_id, b2_id],
    )
    .expect("defensive block chosen");

    assert_eq!(chosen.len(), 2);
    assert!(!eval.lethal_to_defender);
    assert_eq!(eval.defender_life_delta, 0);
}

#[test]
fn ai_values_planeswalker_and_battle_damage_and_non_mutating_state() {
    let (players, p1, p2) = two_players(20);
    let tracker = CommanderTracker::new();
    let config = Cr509CombatEvalConfig::default();

    let (att_id, att) = make_profile(
        30,
        p1,
        4,
        4,
        &[KeywordAbility::Lifelink],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let mut profiles = BTreeMap::new();
    let _ = profiles.insert(att_id, att);

    let ctx = Cr509CombatContext {
        attacker_player: p1,
        defender_player: p2,
        profiles: &profiles,
        players: &players,
        tracker: &tracker,
        config: &config,
    };
    let pw_eval = evaluate_cr509_multi_blocker_line(
        &ctx,
        &[OrderedMultiBlockAssignment {
            attacker: att_id,
            target: CombatDefenderTarget::Planeswalker(ObjectId(80)),
            ordered_blockers: Vec::new(),
        }],
    )
    .expect("pw eval");
    let battle_eval = evaluate_cr509_multi_blocker_line(
        &ctx,
        &[OrderedMultiBlockAssignment {
            attacker: att_id,
            target: CombatDefenderTarget::Battle(ObjectId(81)),
            ordered_blockers: Vec::new(),
        }],
    )
    .expect("battle eval");

    assert_eq!(pw_eval.planeswalker_damage_total, 4);
    assert_eq!(battle_eval.battle_damage_total, 4);
    assert!(pw_eval.ev_bps > battle_eval.ev_bps);
    // Original player state remains untouched.
    assert_eq!(players[&p1].life, 20);
    assert_eq!(players[&p2].life, 20);
}
