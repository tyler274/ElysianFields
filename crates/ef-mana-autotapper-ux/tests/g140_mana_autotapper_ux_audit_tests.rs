#![forbid(unsafe_code)]
//! Regression tests covering solver bounds, DoS/OOM resistance, lethal
//! hold-up pain checks, and saturating arithmetic in `ef-mana-autotapper-ux`.

use ef_mana_autotapper_ux::{
    AutoTapPlanner, AutotapBoundsError, COLOR_BIT_W, CommanderAutotapRequest,
    CommanderAutotapStatus, CommanderManaCost, CompactManaSource, HoldUpReservation, ManaColor,
    ManaCost, ManaPool, ManaSource, ManaSymbol, MinimalAutotapRequest, PaymentStatus,
    PlanningRequest, SourcePriorityKind, solve_commander_autotap, solve_minimal_autotap,
};

fn all_five_color_mask() -> u8 {
    0b0001_1111
}

#[test]
fn minimal_solver_bounds_backtracking_on_32_five_color_sources() {
    // 16 sources can produce white, 16 cannot; requesting 17 white pips forces
    // exhaustive backtracking that previously hung without a node budget.
    let mut sources = Vec::with_capacity(32);
    for id in 0..16_u32 {
        sources.push(CompactManaSource {
            source_id: id,
            kind: SourcePriorityKind::DualLand,
            color_mask: all_five_color_mask(),
            tapped: false,
        });
    }
    for id in 16..32_u32 {
        sources.push(CompactManaSource {
            source_id: id,
            kind: SourcePriorityKind::DualLand,
            color_mask: all_five_color_mask() & !COLOR_BIT_W,
            tapped: false,
        });
    }
    let req = MinimalAutotapRequest {
        color_req: [17, 0, 0, 0, 0],
        explicit_colorless: 0,
        base_generic: 0,
        prior_commander_casts: 0,
    };
    let result = solve_minimal_autotap(&sources, req);
    assert!(matches!(result, Err(AutotapBoundsError::InsufficientMana)));
}

#[test]
fn commander_solver_rejects_huge_generic_colorless_and_x_without_oom() {
    let sources = vec![ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic()];

    let generic_req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Generic(u32::MAX)]),
        sources.clone(),
    );
    let generic_plan = solve_commander_autotap(&generic_req);
    assert_eq!(generic_plan.status, CommanderAutotapStatus::Unpayable);
    assert_ne!(generic_plan.digest_fnv1a64, 0);

    let colorless_req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colorless(u32::MAX)]),
        sources.clone(),
    );
    let colorless_plan = solve_commander_autotap(&colorless_req);
    assert_eq!(colorless_plan.status, CommanderAutotapStatus::Unpayable);
    assert_ne!(colorless_plan.digest_fnv1a64, 0);

    let mut x_req =
        CommanderAutotapRequest::new(CommanderManaCost::from_symbols([ManaSymbol::X(2)]), sources);
    x_req.x_value = u32::MAX;
    let x_plan = solve_commander_autotap(&x_req);
    assert_eq!(x_plan.status, CommanderAutotapStatus::Unpayable);
    assert_ne!(x_plan.digest_fnv1a64, 0);
}

#[test]
fn commander_solver_rejects_oversized_hold_up_without_oom() {
    let sources = vec![ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic()];
    let mut req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    req.hold_up_reservations.push(HoldUpReservation::new(
        "absurd_hold_up",
        CommanderManaCost::from_symbols([ManaSymbol::Generic(u32::MAX)]),
        100,
    ));

    let plan = solve_commander_autotap(&req);
    assert_eq!(plan.status, CommanderAutotapStatus::PaidWithBrokenHoldUps);
    assert_eq!(plan.primary.broken_hold_ups, vec!["absurd_hold_up"]);
    assert!(plan.primary.preserved_hold_ups.is_empty());
}

#[test]
fn commander_solver_hold_up_rejects_lethal_pain_land_for_colored_and_generic() {
    let sources = vec![
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("lethal_pain", "Pain Spire", vec![ManaColor::U]).with_life_cost(5),
    ];

    let mut colored_req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
        sources.clone(),
    );
    colored_req.available_life = 2;
    colored_req
        .hold_up_reservations
        .push(HoldUpReservation::new(
            "hold_u",
            CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
            100,
        ));
    let colored_plan = solve_commander_autotap(&colored_req);
    assert_eq!(
        colored_plan.status,
        CommanderAutotapStatus::PaidWithBrokenHoldUps
    );
    assert_eq!(colored_plan.primary.broken_hold_ups, vec!["hold_u"]);

    let mut generic_req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    generic_req.available_life = 2;
    generic_req
        .hold_up_reservations
        .push(HoldUpReservation::new(
            "hold_1",
            CommanderManaCost::from_symbols([ManaSymbol::Generic(1)]),
            100,
        ));
    let generic_plan = solve_commander_autotap(&generic_req);
    assert_eq!(
        generic_plan.status,
        CommanderAutotapStatus::PaidWithBrokenHoldUps
    );
    assert_eq!(generic_plan.primary.broken_hold_ups, vec!["hold_1"]);
}

#[test]
fn planner_bounds_huge_generic_colorless_x_and_floating_without_oom() {
    let sources = vec![ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic()];

    let generic_req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Generic(u32::MAX)]),
        sources.clone(),
    );
    let generic_preview = AutoTapPlanner::plan_payment(&generic_req);
    assert_eq!(generic_preview.status, PaymentStatus::Unpayable);
    assert_eq!(
        generic_preview.unpaid_symbols,
        vec![ManaSymbol::Generic(u32::MAX - 1)]
    );

    let colorless_req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colorless(u32::MAX)]),
        sources.clone(),
    );
    let colorless_preview = AutoTapPlanner::plan_payment(&colorless_req);
    assert_eq!(colorless_preview.status, PaymentStatus::Unpayable);
    assert_eq!(
        colorless_preview.unpaid_symbols,
        vec![ManaSymbol::Colorless(u32::MAX)]
    );

    let mut x_req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::X(2)]), sources.clone());
    x_req.x_value = u32::MAX;
    let x_preview = AutoTapPlanner::plan_payment(&x_req);
    assert_eq!(x_preview.status, PaymentStatus::Unpayable);
    assert_eq!(
        x_preview.unpaid_symbols,
        vec![ManaSymbol::Generic(u32::MAX - 1)]
    );

    let mut floating_req =
        PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(u32::MAX)]), sources);
    floating_req.floating.add(ManaColor::C, u32::MAX);
    let floating_preview = AutoTapPlanner::plan_payment(&floating_req);
    assert_eq!(floating_preview.status, PaymentStatus::Unpayable);
    assert!(!floating_preview.unpaid_symbols.is_empty());
}

#[test]
fn planner_handles_max_hand_color_demand_without_overflow() {
    let sources = vec![ManaSource::new(
        "dual_uw",
        "Tundra",
        vec![ManaColor::U, ManaColor::W],
    )];
    let mut req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), sources);
    req.hand_color_demand.add(ManaColor::U, u32::MAX);
    req.hand_color_demand.add(ManaColor::W, u32::MAX);

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.planned_taps.len(), 1);
}

#[test]
fn mana_pool_total_saturates_instead_of_overflowing() {
    let mut pool = ManaPool::empty();
    for color in ManaColor::ALL {
        pool.add(color, u32::MAX);
    }
    assert_eq!(pool.total(), u32::MAX);
    assert!(!pool.is_empty());
}
