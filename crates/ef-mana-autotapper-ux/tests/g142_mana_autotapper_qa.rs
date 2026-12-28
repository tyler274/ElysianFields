#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mana_autotapper_ux::{
    AutoTapPlanner, CommanderAutotapRequest, CommanderAutotapStatus, CommanderManaAtom,
    CommanderManaCost, HandDemand, ManaColor, ManaCost, ManaPool, ManaSource, ManaSymbol,
    PaymentStatus, PlanningRequest, PreviewWarningKind, WarningBadge, score_source_penalty,
    solve_commander_autotap,
};

#[test]
fn penalty_tiers_order_basic_before_dual_utility_creature_pain_and_sacrifice() {
    let basic = ManaSource::new("basic", "Island", vec![ManaColor::U]).with_basic();
    let nonbasic = ManaSource::new("nonbasic", "Castle", vec![ManaColor::U]);
    let dual = ManaSource::new("dual", "Island Plains", vec![ManaColor::U, ManaColor::W])
        .with_dual_or_multi();
    let activated = ManaSource::new("act", "Hall", vec![ManaColor::U]).with_activated_ability();
    let utility = ManaSource::new("util", "Reliquary", vec![ManaColor::U]).with_utility();
    let creature = ManaSource::new("dork", "Bird", vec![ManaColor::U]).with_creature();
    let pain = ManaSource::new("pain", "Painland", vec![ManaColor::U]).with_life_cost(1);
    let treasure =
        ManaSource::new("treasure", "Treasure", vec![ManaColor::U]).with_sacrifice_required();

    let all = vec![
        basic.clone(),
        nonbasic.clone(),
        dual.clone(),
        activated.clone(),
        utility.clone(),
        creature.clone(),
        pain.clone(),
        treasure.clone(),
    ];
    let eligible: Vec<usize> = (0..all.len()).collect();
    let used = vec![false; all.len()];
    let demand = HandDemand::default();

    let scores: Vec<i64> = all
        .iter()
        .map(|s| score_source_penalty(s, &demand, &all, &eligible, &used))
        .collect();
    for pair in scores.windows(2) {
        assert!(
            pair[0] < pair[1],
            "expected strictly increasing penalty order, got {scores:?}"
        );
    }

    // Excluded sources are never tapped even when they have the lowest penalty.
    let mut excluded = BTreeSet::new();
    excluded.insert("basic".to_string());
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::U)]),
        vec![basic, nonbasic],
    );
    req.excluded_sources = excluded;
    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.highlighted_source_ids, vec!["nonbasic"]);
}

#[test]
fn hybrid_phyrexian_and_x_cost_solving_preserves_rarer_color_and_life() {
    let sources = vec![
        ManaSource::new("w1", "Plains", vec![ManaColor::W]).with_basic(),
        ManaSource::new("u1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("u2", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("r1", "Mountain", vec![ManaColor::R]).with_basic(),
    ];

    // Demand {W} in hand so {W/U} picks {U}, {G/P} pays 2 life (no green source),
    // and {X} = 2 spends remaining sources deterministically.
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Hybrid(ManaColor::W, ManaColor::U),
            ManaSymbol::Phyrexian(ManaColor::G),
            ManaSymbol::X(1),
        ]),
        sources,
    );
    req.x_value = 2;
    req.hand_color_demand.add(ManaColor::W, 2);
    req.available_life = 4;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.phyrexian_life_paid, 2);
    assert_eq!(preview.total_life_cost, 2);
    assert!(preview.warning_badges.iter().any(|b| matches!(
        b,
        WarningBadge::PhyrexianLifePaid {
            color: ManaColor::G,
            life_cost: 2
        }
    )));
    assert!(
        preview
            .warning_badges
            .iter()
            .any(|b| matches!(b, WarningBadge::LowLifeWarning { remaining_life: 2 }))
    );
    assert_eq!(preview.planned_taps.len(), 3);
    assert_eq!(preview.planned_taps[0].produced, ManaColor::U);
}

#[test]
fn undo_snapshot_restores_pre_tap_state_and_json_round_trips_deterministically() {
    let sources = vec![
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("mountain_1", "Mountain", vec![ManaColor::R]).with_basic(),
        ManaSource::new("tapped_1", "Swamp", vec![ManaColor::B])
            .with_basic()
            .with_tapped(),
    ];
    let mut floating = ManaPool::empty();
    floating.add(ManaColor::C, 1);

    let req = PlanningRequest {
        cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(ManaColor::U),
        ]),
        x_value: 0,
        floating,
        sources,
        hand_color_demand: HandDemand::default(),
        excluded_sources: BTreeSet::new(),
        full_control: ef_mana_autotapper_ux::FullControlMode::Disabled,
        available_life: 35,
        allow_phyrexian_life: true,
    };

    let a = AutoTapPlanner::plan_payment(&req);
    let b = AutoTapPlanner::plan_payment(&req);
    assert_eq!(a, b);
    assert_eq!(a.digest_fnv1a64, b.digest_fnv1a64);
    assert_eq!(a.floating_spent.get(ManaColor::C), 1);
    assert_eq!(a.highlighted_source_ids, vec!["island_1"]);

    // Undo snapshot must restore original floating pool, life, and all previously untapped sources.
    let (restored_pool, restored_untapped, restored_life) = a.undo_snapshot.restore();
    assert_eq!(restored_pool, floating);
    assert_eq!(restored_life, 35);
    assert_eq!(restored_untapped, vec!["island_1", "mountain_1"]);

    let json = a.to_json().expect("serialize preview");
    let decoded = ef_mana_autotapper_ux::TapPreview::from_json(&json).expect("deserialize");
    assert_eq!(a, decoded);
}

#[test]
fn commander_solver_flags_lock_conflicts_and_twobrid_overpay_deterministically() {
    let sources = vec![
        ManaSource::new("plains_1", "Plains", vec![ManaColor::W]).with_basic(),
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("island_2", "Island", vec![ManaColor::U]).with_basic(),
    ];

    // Conflicting ForceTap + ForceHold on the same source fails closed as LockConflict.
    let mut conflict_req = CommanderAutotapRequest::new(
        CommanderManaCost {
            atoms: vec![CommanderManaAtom::Twobrid(ManaColor::B)],
        },
        sources.clone(),
    );
    conflict_req.force_tap_ids.insert("plains_1".to_string());
    conflict_req.force_hold_ids.insert("plains_1".to_string());
    let conflict_plan = solve_commander_autotap(&conflict_req);
    assert_eq!(conflict_plan.status, CommanderAutotapStatus::LockConflict);
    assert!(conflict_plan.primary.warnings.iter().any(|w| matches!(
        &w.kind,
        PreviewWarningKind::ManualLockConflict { source_id } if source_id == "plains_1"
    )));

    // Clean {2/B} payment without black mana spends 2 generic and warns TwobridGenericOverpay.
    let req = CommanderAutotapRequest::new(
        CommanderManaCost {
            atoms: vec![CommanderManaAtom::Twobrid(ManaColor::B)],
        },
        sources,
    );
    let plan_a = solve_commander_autotap(&req);
    let plan_b = solve_commander_autotap(&req);
    assert_eq!(plan_a.digest_fnv1a64, plan_b.digest_fnv1a64);
    assert_eq!(plan_a.status, CommanderAutotapStatus::OptimalWithHoldUps);
    assert!(plan_a.primary.warnings.iter().any(|w| matches!(
        &w.kind,
        PreviewWarningKind::TwobridGenericOverpay {
            color: ManaColor::B
        }
    )));
}
