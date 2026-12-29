//! Comprehensive tests for `ef-combat-choreography-ux`.

use ef_combat_choreography_ux::{
    ArrowColor, AttackTarget, COMMANDER_LETHAL_DAMAGE, CombatArrowKind, CombatCreature,
    CombatUxController, CombatUxError, DefenderState, IllegalBlockReason, Keyword, OutcomeBadge,
    PlaneswalkerState, VIEWPORT_MAX_BPS, ViewportPoint, fnv1a_64, sample_quadratic_bezier_bps,
    showcase_combat_choreography_ux, showcase_combat_choreography_ux_json,
};

fn base_two_player_controller(life0: i32, life1: i32) -> CombatUxController {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(
        0,
        life0,
        ViewportPoint::new(5_000, 9_000),
    ));
    ctrl.register_defender(DefenderState::new(
        1,
        life1,
        ViewportPoint::new(5_000, 1_000),
    ));
    ctrl
}

#[test]
fn attack_all_legal_skips_defender_tapped_and_summoning_sick() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(CombatCreature::new("ok-1", "Vanguard", 0, 2, 2));
    ctrl.register_creature(
        CombatCreature::new("wall", "Wall of Stone", 0, 0, 8).with_keyword(Keyword::Defender),
    );
    ctrl.register_creature(CombatCreature::new("tap", "Tired Knight", 0, 3, 3).with_tapped(true));
    ctrl.register_creature(
        CombatCreature::new("sick", "New Recruit", 0, 4, 4).with_summoning_sick(true),
    );

    let assigned = ctrl.attack_all_legal(0, 1);
    assert_eq!(assigned, vec!["ok-1".to_owned()]);
    assert_eq!(ctrl.attackers().len(), 1);
}

#[test]
fn attack_all_legal_includes_haste_summoning_sick() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("haste", "Raging Goblin", 0, 1, 1)
            .with_summoning_sick(true)
            .with_keyword(Keyword::Haste),
    );
    ctrl.register_creature(
        CombatCreature::new("haste-wall", "Blazing Wall", 0, 3, 4)
            .with_summoning_sick(true)
            .with_keywords([Keyword::Haste, Keyword::Defender]),
    );

    let assigned = ctrl.attack_all_legal(0, 1);
    assert_eq!(assigned, vec!["haste".to_owned()]);
}

#[test]
fn attack_all_legal_ignores_opponents_and_self_target() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(CombatCreature::new("p0", "P0 Bear", 0, 2, 2));
    ctrl.register_creature(CombatCreature::new("p1", "P1 Bear", 1, 2, 2));

    assert!(ctrl.attack_all_legal(0, 0).is_empty());
    assert!(ctrl.attack_all_legal(0, 99).is_empty());

    let assigned = ctrl.attack_all_legal(0, 1);
    assert_eq!(assigned, vec!["p0".to_owned()]);
}

#[test]
fn clear_all_assignments_resets_attackers_and_blockers() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(CombatCreature::new("a", "A", 0, 2, 2));
    ctrl.register_creature(CombatCreature::new("b", "B", 1, 2, 2));
    ctrl.declare_attacker("a", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("b", "a").unwrap();

    ctrl.clear_all_assignments();
    assert!(ctrl.attackers().is_empty());
    assert!(ctrl.blockers().is_empty());
    assert!(ctrl.arrows().is_empty());
}

#[test]
fn declare_attacker_rejects_illegal_targets_and_unready_creatures() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_planeswalker(PlaneswalkerState::new(
        "pw-own",
        "Own Walker",
        0,
        3,
        ViewportPoint::new(2_000, 8_000),
    ));
    ctrl.register_creature(CombatCreature::new("ok", "Ok", 0, 2, 2));
    ctrl.register_creature(CombatCreature::new("tapped", "Tap", 0, 2, 2).with_tapped(true));

    assert_eq!(
        ctrl.declare_attacker("missing", AttackTarget::Player { seat: 1 }),
        Err(CombatUxError::UnknownCreature("missing".to_owned()))
    );
    assert_eq!(
        ctrl.declare_attacker("tapped", AttackTarget::Player { seat: 1 }),
        Err(CombatUxError::CreatureCannotAttack("tapped".to_owned()))
    );
    assert_eq!(
        ctrl.declare_attacker("ok", AttackTarget::Player { seat: 0 }),
        Err(CombatUxError::CannotAttackSelf {
            attacker_id: "ok".to_owned(),
            seat: 0,
        })
    );
    assert_eq!(
        ctrl.declare_attacker(
            "ok",
            AttackTarget::Planeswalker {
                planeswalker_id: "pw-own".to_owned(),
                controller: 0,
            },
        ),
        Err(CombatUxError::CannotAttackOwnPlaneswalker {
            attacker_id: "ok".to_owned(),
            planeswalker_id: "pw-own".to_owned(),
        })
    );
}

#[test]
fn flying_unblockable_by_ground_creature_flags_illegal_badge() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("flyer", "Sky Drake", 0, 2, 3).with_keyword(Keyword::Flying),
    );
    ctrl.register_creature(CombatCreature::new("ground", "Grizzly Bear", 1, 2, 2));

    ctrl.declare_attacker("flyer", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("ground", "flyer").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    assert_eq!(pred.illegal_assignments.len(), 1);
    assert_eq!(
        pred.illegal_assignments[0].reason,
        IllegalBlockReason::AttackerFlyingUnblockable
    );
    let flyer_out = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "flyer")
        .unwrap();
    assert!(flyer_out.badges.contains(&OutcomeBadge::IllegalBlockReason(
        IllegalBlockReason::AttackerFlyingUnblockable
    )));
}

#[test]
fn flying_can_be_blocked_by_reach_and_flying() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("f1", "Angel", 0, 4, 4).with_keyword(Keyword::Flying),
    );
    ctrl.register_creature(
        CombatCreature::new("f2", "Falcon", 0, 1, 1).with_keyword(Keyword::Flying),
    );
    ctrl.register_creature(
        CombatCreature::new("reach", "Giant Spider", 1, 2, 4).with_keyword(Keyword::Reach),
    );
    ctrl.register_creature(
        CombatCreature::new("def-fly", "Gargoyle", 1, 2, 2).with_keyword(Keyword::Flying),
    );

    ctrl.declare_attacker("f1", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_attacker("f2", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("reach", "f1").unwrap();
    ctrl.declare_blocker("def-fly", "f2").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    assert!(pred.illegal_assignments.is_empty());
}

#[test]
fn menace_single_blocker_flags_illegal_reason() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("menace", "Ravenous Intruder", 0, 3, 2).with_keyword(Keyword::Menace),
    );
    ctrl.register_creature(CombatCreature::new("solo", "Lone Guard", 1, 2, 2));

    ctrl.declare_attacker("menace", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("solo", "menace").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    assert_eq!(pred.illegal_assignments.len(), 1);
    assert_eq!(
        pred.illegal_assignments[0].reason,
        IllegalBlockReason::MenaceRequiresTwoBlockers
    );
    let solo_out = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "solo")
        .unwrap();
    assert!(solo_out.badges.contains(&OutcomeBadge::IllegalBlockReason(
        IllegalBlockReason::MenaceRequiresTwoBlockers
    )));
}

#[test]
fn menace_double_blocker_is_legal() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("menace", "Warlord", 0, 3, 3).with_keyword(Keyword::Menace),
    );
    ctrl.register_creature(CombatCreature::new("b1", "Guard 1", 1, 2, 2));
    ctrl.register_creature(CombatCreature::new("b2", "Guard 2", 1, 2, 2));

    ctrl.declare_attacker("menace", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("b1", "menace").unwrap();
    ctrl.declare_blocker("b2", "menace").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    assert!(pred.illegal_assignments.is_empty());
}

#[test]
fn first_strike_kills_before_counter_damage() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("fs", "Blade Dancer", 0, 3, 1).with_keyword(Keyword::FirstStrike),
    );
    ctrl.register_creature(CombatCreature::new("normal", "Hill Giant", 1, 3, 3));

    ctrl.declare_attacker("fs", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("normal", "fs").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let fs_out = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "fs")
        .unwrap();
    let normal_out = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "normal")
        .unwrap();

    assert!(!fs_out.dies);
    assert_eq!(fs_out.damage_received_total, 0);
    assert!(normal_out.dies);
    assert_eq!(normal_out.damage_dealt_total, 0);
    assert!(normal_out.badges.contains(&OutcomeBadge::DiesInCombat));
}

#[test]
fn first_strike_vs_first_strike_trades_simultaneously() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("fs1", "Duelist A", 0, 2, 2).with_keyword(Keyword::FirstStrike),
    );
    ctrl.register_creature(
        CombatCreature::new("fs2", "Duelist B", 1, 2, 2).with_keyword(Keyword::FirstStrike),
    );

    ctrl.declare_attacker("fs1", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("fs2", "fs1").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    assert!(pred.creatures.iter().all(|c| c.dies));
}

#[test]
fn double_strike_lifelink_trample_unblocked_math() {
    let mut ctrl = base_two_player_controller(20, 12);
    ctrl.register_creature(
        CombatCreature::new("hero", "Radiant Champion", 0, 4, 4).with_keywords([
            Keyword::DoubleStrike,
            Keyword::Lifelink,
            Keyword::Trample,
        ]),
    );

    ctrl.declare_attacker("hero", AttackTarget::Player { seat: 1 })
        .unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let hero = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "hero")
        .unwrap();
    assert_eq!(hero.damage_to_player, 8);
    assert_eq!(hero.lifelink_gain, 8);
    assert!(hero.badges.contains(&OutcomeBadge::LifelinkGain(8)));
    assert!(hero.badges.contains(&OutcomeBadge::UnblockedFor(8)));

    let p0_delta = pred.seat_life_deltas.iter().find(|d| d.seat == 0).unwrap();
    assert_eq!(p0_delta.lifelink_gained, 8);
    assert_eq!(p0_delta.net_delta, 8);

    let p1 = pred.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert_eq!(p1.projected_life, 4);
}

#[test]
fn double_strike_trample_kills_blocker_first_then_full_second_hit_tramples() {
    let mut ctrl = base_two_player_controller(20, 10);
    ctrl.register_creature(
        CombatCreature::new("ds", "Storm Striker", 0, 5, 4).with_keywords([
            Keyword::DoubleStrike,
            Keyword::Trample,
            Keyword::Lifelink,
        ]),
    );
    ctrl.register_creature(CombatCreature::new("blk", "Bear", 1, 2, 2));

    ctrl.declare_attacker("ds", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("blk", "ds").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let ds = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "ds")
        .unwrap();
    let blk = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "blk")
        .unwrap();

    // First Strike: 2 to blk (kills it), 3 tramples. Regular: 0 live blockers, 5 tramples.
    assert_eq!(ds.trample_damage, 8);
    assert_eq!(ds.damage_to_player, 8);
    assert_eq!(ds.lifelink_gain, 10);
    assert_eq!(ds.damage_received_total, 0);
    assert!(blk.dies);
    assert!(ds.badges.contains(&OutcomeBadge::TramplesFor(8)));
    assert!(ds.badges.contains(&OutcomeBadge::LifelinkGain(10)));
}

#[test]
fn double_strike_non_trample_blocked_by_chump_deals_zero_to_player() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("ds", "Paladin", 0, 4, 4).with_keyword(Keyword::DoubleStrike),
    );
    ctrl.register_creature(CombatCreature::new("chump", "Token", 1, 1, 1));

    ctrl.declare_attacker("ds", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("chump", "ds").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let ds = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "ds")
        .unwrap();
    assert_eq!(ds.damage_to_player, 0);
    assert_eq!(ds.trample_damage, 0);
    let p1 = pred.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert_eq!(p1.projected_life, 20);
}

#[test]
fn deathtouch_trample_assigns_one_lethal_per_blocker() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("dt-tr", "Venom Wurm", 0, 6, 6)
            .with_keywords([Keyword::Deathtouch, Keyword::Trample]),
    );
    ctrl.register_creature(CombatCreature::new("b1", "Golem 1", 1, 2, 10));
    ctrl.register_creature(CombatCreature::new("b2", "Golem 2", 1, 2, 8));

    ctrl.declare_attacker("dt-tr", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("b1", "dt-tr").unwrap();
    ctrl.declare_blocker("b2", "dt-tr").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let atk = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "dt-tr")
        .unwrap();
    // 1 to b1, 1 to b2, 4 tramples to player!
    assert_eq!(atk.trample_damage, 4);
    assert_eq!(atk.damage_to_player, 4);
    assert_eq!(atk.blocker_splits[0].total_assigned, 1);
    assert_eq!(atk.blocker_splits[1].total_assigned, 1);
    assert!(atk.blocker_splits[0].dies);
    assert!(atk.blocker_splits[1].dies);
    assert!(!atk.dies);
    assert!(atk.badges.contains(&OutcomeBadge::SurvivesWithDamage(4)));
}

#[test]
fn deathtouch_trample_against_indestructible_assigns_one_and_tramples_rest() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("dt-tr", "Apex Viper", 0, 5, 5)
            .with_keywords([Keyword::Deathtouch, Keyword::Trample]),
    );
    ctrl.register_creature(
        CombatCreature::new("ind", "Darksteel Wall", 1, 1, 9).with_keyword(Keyword::Indestructible),
    );

    ctrl.declare_attacker("dt-tr", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("ind", "dt-tr").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let atk = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "dt-tr")
        .unwrap();
    let blk = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "ind")
        .unwrap();

    assert_eq!(atk.trample_damage, 4);
    assert_eq!(atk.damage_to_player, 4);
    assert!(!blk.dies);
    assert_eq!(blk.damage_received_total, 1);
    assert!(blk.badges.contains(&OutcomeBadge::SurvivesWithDamage(1)));
}

#[test]
fn deathtouch_blocker_kills_indestructible_does_not_die() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("god", "Immortal Titan", 0, 6, 6).with_keyword(Keyword::Indestructible),
    );
    ctrl.register_creature(
        CombatCreature::new("viper", "Cobra", 1, 1, 1).with_keyword(Keyword::Deathtouch),
    );

    ctrl.declare_attacker("god", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("viper", "god").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let god = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "god")
        .unwrap();
    let viper = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "viper")
        .unwrap();
    assert!(!god.dies);
    assert!(viper.dies);
}

#[test]
fn deathtouch_blocker_kills_large_normal_attacker() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(CombatCreature::new("wurm", "Elder Wurm", 0, 8, 8));
    ctrl.register_creature(
        CombatCreature::new("viper", "Fang", 1, 1, 1).with_keyword(Keyword::Deathtouch),
    );

    ctrl.declare_attacker("wurm", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("viper", "wurm").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let wurm = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "wurm")
        .unwrap();
    let viper = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "viper")
        .unwrap();
    assert!(wurm.dies);
    assert!(viper.dies);
}

#[test]
fn commander_21_damage_single_hit_triggers_crown_warning_and_pulsing_arrow() {
    let mut ctrl = base_two_player_controller(40, 40);
    ctrl.register_creature(
        CombatCreature::new("cmd", "Colossal Commander", 0, 21, 21).with_commander(true),
    );
    ctrl.declare_attacker("cmd", AttackTarget::Player { seat: 1 })
        .unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let p1 = pred.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert!(!p1.lethal_by_life);
    assert!(p1.lethal_by_commander);
    assert_eq!(p1.lethal_commander_sources, vec![("cmd".to_owned(), 21)]);

    let cmd = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "cmd")
        .unwrap();
    assert!(cmd.badges.contains(&OutcomeBadge::LethalCommanderDamage(
        COMMANDER_LETHAL_DAMAGE
    )));

    let warn_arrow = pred
        .arrows
        .iter()
        .find(|a| a.kind == CombatArrowKind::LethalCommanderWarning)
        .unwrap();
    assert_eq!(warn_arrow.color, ArrowColor::VioletGold);
    assert!(warn_arrow.pulsing);
    assert_eq!(warn_arrow.amount_label.as_deref(), Some("21 CMD"));
}

#[test]
fn commander_21_damage_cumulative_with_prior_damage_triggers_warning() {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 40, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(
        DefenderState::new(1, 35, ViewportPoint::new(5_000, 1_000))
            .with_commander_damage("cmd", 16),
    );
    ctrl.register_creature(CombatCreature::new("cmd", "Sky Captain", 0, 5, 5).with_commander(true));
    ctrl.declare_attacker("cmd", AttackTarget::Player { seat: 1 })
        .unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let p1 = pred.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert!(p1.lethal_by_commander);
    assert_eq!(p1.commander_damage_totals.get("cmd"), Some(&21));
}

#[test]
fn commander_damage_to_planeswalker_does_not_count_toward_21() {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 40, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(
        DefenderState::new(1, 40, ViewportPoint::new(5_000, 1_000))
            .with_commander_damage("cmd", 18),
    );
    ctrl.register_planeswalker(PlaneswalkerState::new(
        "pw-1",
        "Jace",
        1,
        4,
        ViewportPoint::new(7_500, 2_000),
    ));
    ctrl.register_creature(CombatCreature::new("cmd", "Captain", 0, 6, 6).with_commander(true));

    ctrl.declare_attacker(
        "cmd",
        AttackTarget::Planeswalker {
            planeswalker_id: "pw-1".to_owned(),
            controller: 1,
        },
    )
    .unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let p1 = pred.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert!(!p1.lethal_by_commander);
    assert_eq!(p1.commander_damage_totals.get("cmd"), Some(&18));

    let pw = pred
        .planeswalkers
        .iter()
        .find(|p| p.planeswalker_id == "pw-1")
        .unwrap();
    assert!(pw.destroyed);
    assert_eq!(pw.projected_loyalty, 0);

    let pw_arrow = pred
        .arrows
        .iter()
        .find(|a| a.kind == CombatArrowKind::AttackPlaneswalker)
        .unwrap();
    assert_eq!(pw_arrow.color, ArrowColor::Magenta);
}

#[test]
fn vigilance_emits_remains_untapped_badge() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("vig", "Sentinel", 0, 3, 4).with_keyword(Keyword::Vigilance),
    );
    ctrl.declare_attacker("vig", AttackTarget::Player { seat: 1 })
        .unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let vig = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "vig")
        .unwrap();
    assert!(vig.badges.contains(&OutcomeBadge::VigilanceRemainsUntapped));
}

#[test]
fn auto_block_optimal_saves_player_from_lethal_damage() {
    let mut ctrl = base_two_player_controller(20, 5);
    ctrl.register_creature(CombatCreature::new("atk-big", "Behemoth", 0, 6, 6).with_mana_value(6));
    ctrl.register_creature(CombatCreature::new("chump", "Peasant", 1, 1, 1).with_mana_value(1));

    ctrl.declare_attacker("atk-big", AttackTarget::Player { seat: 1 })
        .unwrap();
    let blocks = ctrl.auto_block_optimal(1);
    assert_eq!(blocks, vec![("chump".to_owned(), "atk-big".to_owned())]);

    let pred = ctrl.predict_combat_outcomes();
    let p1 = pred.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert!(!p1.lethal_by_life);
    assert_eq!(p1.projected_life, 5);
}

#[test]
fn auto_block_optimal_prevents_21_commander_damage_using_menace_pair() {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 40, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(
        DefenderState::new(1, 30, ViewportPoint::new(5_000, 1_000))
            .with_commander_damage("cmd-m", 15),
    );
    ctrl.register_creature(
        CombatCreature::new("cmd-m", "Dread General", 0, 6, 5)
            .with_commander(true)
            .with_keyword(Keyword::Menace)
            .with_mana_value(5),
    );
    ctrl.register_creature(CombatCreature::new("g1", "Token 1", 1, 1, 1).with_mana_value(1));
    ctrl.register_creature(CombatCreature::new("g2", "Token 2", 1, 1, 1).with_mana_value(1));

    ctrl.declare_attacker("cmd-m", AttackTarget::Player { seat: 1 })
        .unwrap();

    let blocks = ctrl.auto_block_optimal(1);
    assert_eq!(blocks.len(), 2);

    let pred = ctrl.predict_combat_outcomes();
    assert!(pred.illegal_assignments.is_empty());
    let p1 = pred.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert!(!p1.lethal_by_commander);
}

#[test]
fn auto_block_optimal_obeys_flying_and_prefers_favorable_free_kill() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("fly", "Sky Terror", 0, 3, 2)
            .with_keyword(Keyword::Flying)
            .with_mana_value(4),
    );
    ctrl.register_creature(CombatCreature::new("ground", "Wall", 1, 4, 4).with_mana_value(2));
    ctrl.register_creature(
        CombatCreature::new("spider", "Canopy Spider", 1, 2, 4)
            .with_keyword(Keyword::Reach)
            .with_mana_value(2),
    );

    ctrl.declare_attacker("fly", AttackTarget::Player { seat: 1 })
        .unwrap();

    let blocks = ctrl.auto_block_optimal(1);
    assert_eq!(blocks, vec![("spider".to_owned(), "fly".to_owned())]);

    let pred = ctrl.predict_combat_outcomes();
    assert!(pred.illegal_assignments.is_empty());
    let fly = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "fly")
        .unwrap();
    let spider = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "spider")
        .unwrap();
    assert!(fly.dies);
    assert!(!spider.dies);
}

#[test]
fn multi_blocker_reorder_changes_who_dies_and_damage_split() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(CombatCreature::new("atk", "Ogre", 0, 3, 4));
    ctrl.register_creature(CombatCreature::new("b1", "Knight A", 1, 2, 3));
    ctrl.register_creature(CombatCreature::new("b2", "Knight B", 1, 2, 3));

    ctrl.declare_attacker("atk", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("b1", "atk").unwrap();
    ctrl.declare_blocker("b2", "atk").unwrap();

    let split_first = ctrl
        .reorder_multi_blockers("atk", vec!["b1".to_owned(), "b2".to_owned()])
        .unwrap();
    assert_eq!(split_first[0].blocker_id, "b1");
    assert_eq!(split_first[0].total_assigned, 3);
    assert!(split_first[0].dies);
    assert_eq!(split_first[1].blocker_id, "b2");
    assert_eq!(split_first[1].total_assigned, 0);
    assert!(!split_first[1].dies);

    let split_reversed = ctrl
        .reorder_multi_blockers("atk", vec!["b2".to_owned(), "b1".to_owned()])
        .unwrap();
    assert_eq!(split_reversed[0].blocker_id, "b2");
    assert_eq!(split_reversed[0].total_assigned, 3);
    assert!(split_reversed[0].dies);
    assert_eq!(split_reversed[1].blocker_id, "b1");
    assert_eq!(split_reversed[1].total_assigned, 0);
    assert!(!split_reversed[1].dies);

    assert!(
        ctrl.reorder_multi_blockers("atk", vec!["b1".to_owned()])
            .is_err()
    );
}

#[test]
fn pre_existing_marked_damage_reduces_lethal_threshold() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("atk", "Rhino", 0, 4, 4).with_keyword(Keyword::Trample),
    );
    ctrl.register_creature(
        CombatCreature::new("hurt", "Injured Troll", 1, 2, 5).with_marked_damage(3),
    );

    ctrl.declare_attacker("atk", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("hurt", "atk").unwrap();

    let pred = ctrl.predict_combat_outcomes();
    let atk = pred
        .creatures
        .iter()
        .find(|c| c.creature_id == "atk")
        .unwrap();
    // Only 2 more damage needed to kill hurt (5 - 3), so 2 tramples over.
    assert_eq!(atk.trample_damage, 2);
    assert_eq!(atk.blocker_splits[0].lethal_threshold, 2);
    assert!(atk.blocker_splits[0].dies);
}

#[test]
fn deterministic_bezier_arrows_and_fnv1a_digest() {
    let mut ctrl = base_two_player_controller(20, 20);
    ctrl.register_creature(
        CombatCreature::new("a", "Trampler", 0, 6, 6)
            .with_keyword(Keyword::Trample)
            .with_anchor(ViewportPoint::new(4_000, 6_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("b", "Chump", 1, 1, 2).with_anchor(ViewportPoint::new(4_000, 3_500)),
    );

    ctrl.declare_attacker("a", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_blocker("b", "a").unwrap();

    let pred1 = ctrl.predict_combat_outcomes();
    let pred2 = ctrl.predict_combat_outcomes();
    assert_eq!(pred1.digest, pred2.digest);
    assert_eq!(pred1.digest.len(), 16);
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"ef-combat"), fnv1a_64(b"ef-combat"));
    assert_ne!(fnv1a_64(b"ef-combat"), fnv1a_64(b"ef-other"));

    for arrow in &pred1.arrows {
        assert!(arrow.start_bps.x_bps <= VIEWPORT_MAX_BPS);
        assert!(arrow.start_bps.y_bps <= VIEWPORT_MAX_BPS);
        assert!(arrow.control_bps.x_bps <= VIEWPORT_MAX_BPS);
        assert!(arrow.control_bps.y_bps <= VIEWPORT_MAX_BPS);
        assert!(arrow.end_bps.x_bps <= VIEWPORT_MAX_BPS);
        assert!(arrow.end_bps.y_bps <= VIEWPORT_MAX_BPS);

        let p0 = sample_quadratic_bezier_bps(arrow.start_bps, arrow.control_bps, arrow.end_bps, 0);
        let p1 = sample_quadratic_bezier_bps(
            arrow.start_bps,
            arrow.control_bps,
            arrow.end_bps,
            VIEWPORT_MAX_BPS,
        );
        let pm =
            sample_quadratic_bezier_bps(arrow.start_bps, arrow.control_bps, arrow.end_bps, 5_000);
        assert_eq!(p0, arrow.start_bps);
        assert_eq!(p1, arrow.end_bps);
        assert!(pm.x_bps <= VIEWPORT_MAX_BPS && pm.y_bps <= VIEWPORT_MAX_BPS);
    }

    assert!(
        pred1
            .arrows
            .iter()
            .any(|a| a.kind == CombatArrowKind::AttackPlayer && a.color == ArrowColor::Crimson)
    );
    assert!(
        pred1
            .arrows
            .iter()
            .any(|a| a.kind == CombatArrowKind::BlockAttacker && a.color == ArrowColor::Sapphire)
    );
    assert!(
        pred1
            .arrows
            .iter()
            .any(|a| a.kind == CombatArrowKind::TrampleSpillover && a.color == ArrowColor::Amber)
    );
}

#[test]
fn json_round_trip_controller_prediction_and_showcase() {
    let mut ctrl = base_two_player_controller(25, 18);
    ctrl.register_creature(
        CombatCreature::new("c1", "Phoenix", 0, 4, 3)
            .with_keywords([Keyword::Flying, Keyword::Haste]),
    );
    ctrl.declare_attacker("c1", AttackTarget::Player { seat: 1 })
        .unwrap();

    let ctrl_json = serde_json::to_string(&ctrl).unwrap();
    let ctrl_back: CombatUxController = serde_json::from_str(&ctrl_json).unwrap();
    assert_eq!(ctrl, ctrl_back);

    let pred = ctrl.predict_combat_outcomes();
    let pred_json = serde_json::to_string(&pred).unwrap();
    let pred_back = serde_json::from_str(&pred_json).unwrap();
    assert_eq!(pred, pred_back);

    let showcase = showcase_combat_choreography_ux();
    assert_eq!(showcase.attacker_count, 3);
    assert!(showcase.lethal_commander_warning_present);
    assert!(showcase.trample_arrow_present);
    assert!(!showcase.prediction_digest.is_empty());

    let showcase_json = showcase_combat_choreography_ux_json();
    assert!(showcase_json.contains("LethalCommanderWarning"));
}

#[test]
fn all_user_facing_combat_strings_are_ascii_safe() {
    for color in [
        ArrowColor::Crimson,
        ArrowColor::Magenta,
        ArrowColor::Sapphire,
        ArrowColor::Amber,
        ArrowColor::VioletGold,
    ] {
        assert!(color.hex().is_ascii(), "non-ASCII arrow color hex");
    }

    let errors = [
        CombatUxError::UnknownCreature("c1".to_owned()),
        CombatUxError::UnknownDefender(1),
        CombatUxError::UnknownPlaneswalker("pw1".to_owned()),
        CombatUxError::CreatureCannotAttack("c1".to_owned()),
        CombatUxError::CannotAttackSelf {
            attacker_id: "c1".to_owned(),
            seat: 0,
        },
        CombatUxError::CannotAttackOwnPlaneswalker {
            attacker_id: "c1".to_owned(),
            planeswalker_id: "pw1".to_owned(),
        },
        CombatUxError::NotAnAttacker("c1".to_owned()),
        CombatUxError::InvalidBlockerDeclaration {
            blocker_id: "b1".to_owned(),
            attacker_id: "a1".to_owned(),
            reason: "cannot block".to_owned(),
        },
        CombatUxError::InvalidBlockerReorder {
            attacker_id: "a1".to_owned(),
            reason: "bad order".to_owned(),
        },
    ];
    for err in errors {
        assert!(err.to_string().is_ascii(), "non-ASCII error display: {err}");
    }

    let showcase = showcase_combat_choreography_ux();
    for c in &showcase.prediction.creatures {
        assert!(c.creature_id.is_ascii());
        assert!(c.creature_name.is_ascii());
    }
    for pw in &showcase.prediction.planeswalkers {
        assert!(pw.planeswalker_id.is_ascii());
        assert!(pw.name.is_ascii());
    }
    for arrow in &showcase.prediction.arrows {
        assert!(arrow.id.is_ascii());
        assert!(arrow.source_id.is_ascii());
        assert!(arrow.target_id.is_ascii());
        if let Some(label) = &arrow.amount_label {
            assert!(label.is_ascii(), "non-ASCII arrow label: {label}");
        }
    }
    assert!(showcase_combat_choreography_ux_json().is_ascii());
}

#[test]
fn deterministic_snapshot_lethal_trample_and_auto_block_previews() {
    let showcase = showcase_combat_choreography_ux();
    assert_eq!(showcase.prediction_digest, "5b2fca7a027fd041");

    let arrow_summary: Vec<(&str, CombatArrowKind, ArrowColor, Option<&str>, bool)> = showcase
        .prediction
        .arrows
        .iter()
        .map(|a| {
            (
                a.id.as_str(),
                a.kind,
                a.color,
                a.amount_label.as_deref(),
                a.pulsing,
            )
        })
        .collect();
    assert_eq!(
        arrow_summary,
        vec![
            (
                "atk-atk-pw",
                CombatArrowKind::AttackPlaneswalker,
                ArrowColor::Magenta,
                Some("4 dmg"),
                false,
            ),
            (
                "atk-atk-trample",
                CombatArrowKind::AttackPlayer,
                ArrowColor::Crimson,
                Some("4 dmg"),
                false,
            ),
            (
                "trample-atk-trample",
                CombatArrowKind::TrampleSpillover,
                ArrowColor::Amber,
                Some("4 trample"),
                false,
            ),
            (
                "blk-blk-ind-atk-trample",
                CombatArrowKind::BlockAttacker,
                ArrowColor::Sapphire,
                None,
                false,
            ),
            (
                "atk-cmd-1",
                CombatArrowKind::AttackPlayer,
                ArrowColor::Crimson,
                Some("6 dmg"),
                false,
            ),
            (
                "cmdr-lethal-cmd-1-seat-1",
                CombatArrowKind::LethalCommanderWarning,
                ArrowColor::VioletGold,
                Some("21 CMD"),
                true,
            ),
        ]
    );

    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 20, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(
        DefenderState::new(1, 9, ViewportPoint::new(5_000, 1_000))
            .with_commander_damage("cmd-1", 16),
    );
    ctrl.register_creature(
        CombatCreature::new("cmd-1", "Astral Vanguard", 0, 5, 5)
            .with_commander(true)
            .with_keyword(Keyword::Flying)
            .with_mana_value(4)
            .with_anchor(ViewportPoint::new(3_500, 6_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("tr-1", "Stampede Engine", 0, 7, 6)
            .with_keywords([Keyword::Trample, Keyword::Deathtouch])
            .with_mana_value(5)
            .with_anchor(ViewportPoint::new(6_500, 6_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("blk-ground", "Bastion Bear", 1, 2, 4)
            .with_mana_value(2)
            .with_anchor(ViewportPoint::new(6_500, 3_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("blk-fly", "Cloud Guard", 1, 2, 5)
            .with_keyword(Keyword::Reach)
            .with_mana_value(3)
            .with_anchor(ViewportPoint::new(3_500, 3_500)),
    );

    ctrl.declare_attacker("cmd-1", AttackTarget::Player { seat: 1 })
        .unwrap();
    ctrl.declare_attacker("tr-1", AttackTarget::Player { seat: 1 })
        .unwrap();

    let pre_block = ctrl.predict_combat_outcomes();
    let pre_def1 = pre_block.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert!(pre_def1.lethal_by_life);
    assert!(pre_def1.lethal_by_commander);
    assert_eq!(pre_def1.projected_life, -3);
    assert_eq!(pre_block.digest, "0aeedce8b7e2ab67");

    let blocks = ctrl.auto_block_optimal(1);
    let post_block = ctrl.predict_combat_outcomes();
    assert_eq!(blocks, vec![("blk-fly".to_owned(), "cmd-1".to_owned())]);
    assert!(post_block.illegal_assignments.is_empty());
    let post_def1 = post_block.defenders.iter().find(|d| d.seat == 1).unwrap();
    assert!(!post_def1.lethal_by_commander);
    assert_eq!(post_def1.projected_life, 2);
    assert_eq!(post_block.digest, "57511734e9bc4869");
    assert_ne!(pre_block.digest, post_block.digest);

    // JSON round-trip preserves exact snapshot and digest.
    let json = serde_json::to_string(&post_block).unwrap();
    assert!(json.is_ascii());
    let rt: ef_combat_choreography_ux::CombatPrediction = serde_json::from_str(&json).unwrap();
    assert_eq!(rt, post_block);
}
