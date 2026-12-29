//! Focused audit regression tests for `ef-combat-choreography-ux`.
//!
//! Covers huge-damage `i32`/`u32` sign-flip & overflow fixes in `predictor`
//! and `controller::auto_block_optimal`, `MAX_JUICE_TARGETS` slash-curve
//! bounding, and CR 510 combat damage assignment cap enforcement.

#![forbid(unsafe_code)]

use ef_combat_choreography_ux::{
    AttackTarget, BlockerDamageSpec, CombatCreature, CombatDamageError, CombatDamageStrikePhase,
    CombatJuiceRequest, CombatKeywordFlags, CombatMotionMode, CombatUxController, DefenderState,
    FinisherTier, Keyword, MAX_JUICE_TARGETS, MAX_ORDERED_BLOCKERS, ViewportPoint,
    assign_combat_damage_ordered, build_combat_juice_plan,
};

#[test]
fn predictor_handles_huge_double_strike_damage_without_sign_flip() {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 20, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(
        DefenderState::new(1, 40, ViewportPoint::new(5_000, 1_000))
            .with_commander_damage("cmd-huge", u32::MAX),
    );
    ctrl.register_creature(
        CombatCreature::new("cmd-huge", "Overflow Titan", 0, i32::MAX, 10)
            .with_commander(true)
            .with_keywords([Keyword::DoubleStrike, Keyword::Lifelink]),
    );
    ctrl.declare_attacker("cmd-huge", AttackTarget::Player { seat: 1 })
        .expect("declare huge attacker");

    let pred = ctrl.predict_combat_outcomes();
    let def1 = pred
        .defenders
        .iter()
        .find(|d| d.seat == 1)
        .expect("defender 1 outcome");
    assert!(def1.lethal_by_life, "huge unblocked damage must be lethal");
    assert!(
        def1.projected_life <= 0,
        "projected life must not flip positive"
    );
    assert!(def1.lethal_by_commander);

    let seat0 = pred
        .seat_life_deltas
        .iter()
        .find(|s| s.seat == 0)
        .expect("seat 0 delta");
    assert!(seat0.net_delta >= 0, "huge lifelink must not flip negative");
}

#[test]
fn auto_block_optimal_prevents_overflow_lethal_damage() {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 20, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(
        DefenderState::new(1, 20, ViewportPoint::new(5_000, 1_000))
            .with_commander_damage("cmd-huge", u32::MAX),
    );
    ctrl.register_creature(
        CombatCreature::new("cmd-huge", "Colossus", 0, i32::MAX, 10)
            .with_commander(true)
            .with_keyword(Keyword::DoubleStrike),
    );
    ctrl.register_creature(CombatCreature::new("chump", "Chump Guard", 1, 1, 1));
    ctrl.declare_attacker("cmd-huge", AttackTarget::Player { seat: 1 })
        .expect("declare attacker");

    let blocks = ctrl.auto_block_optimal(1);
    assert_eq!(
        blocks,
        vec![("chump".to_owned(), "cmd-huge".to_owned())],
        "auto-block must still chump huge double-strike commander"
    );
}

#[test]
fn juice_plan_caps_target_curves_and_damage_plan_caps_blockers() {
    let targets = vec![ViewportPoint::new(5_000, 3_000); MAX_JUICE_TARGETS + 20];
    let plan = build_combat_juice_plan(&CombatJuiceRequest {
        attacker_pos: ViewportPoint::new(5_000, 7_000),
        target_positions: targets,
        keywords: vec![Keyword::Trample],
        impact_damage: 6,
        is_commander_lethal: false,
        rain_intensity_bps: 4_000,
        thunder_distance_m: 100,
        finisher_tier: FinisherTier::FrontSignet,
        motion_mode: CombatMotionMode::Standard,
    });
    assert_eq!(plan.slash_curves.len(), MAX_JUICE_TARGETS);

    let too_many_blockers: Vec<BlockerDamageSpec> = (0..=MAX_ORDERED_BLOCKERS)
        .map(|i| BlockerDamageSpec {
            blocker_id: i as u32,
            toughness: 2,
            already_marked_damage: 0,
            indestructible: false,
        })
        .collect();
    assert_eq!(
        assign_combat_damage_ordered(
            10,
            &too_many_blockers,
            CombatKeywordFlags::default(),
            CombatDamageStrikePhase::Regular,
        ),
        Err(CombatDamageError::BlockerCountExceedsCap {
            count: MAX_ORDERED_BLOCKERS + 1,
            max: MAX_ORDERED_BLOCKERS,
        })
    );
}
