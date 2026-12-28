#![forbid(unsafe_code)]
//! Wave G141.30 QA suite for `ef-mana-autotapper-ux`.
//!
//! Covers:
//! - Optimal source priority ordering (basic before dual/pain/utility) and determinism
//! - Non-double-tap bitmask enforcement and Commander tax conservation bounds
//! - Instant-speed hold-up reservation and color-starvation avoidance
//! - Full Control manual override and `force_tap_ids` / `force_hold_ids` pin/lock safety

use ef_mana_autotapper_ux::{
    AutoTapPlanner, AutotapBoundsError, COLOR_BIT_G, COLOR_BIT_R, COLOR_BIT_U, COLOR_BIT_W,
    COMMANDER_TAX_PER_CAST, CommanderAutotapRequest, CommanderAutotapStatus, CommanderManaCost,
    CompactManaSource, FullControlMode, HandDemand, HoldUpReservation, MAX_COMMANDER_CASTS,
    MAX_SOLVER_SOURCES, ManaColor, ManaCost, ManaPool, ManaSource, ManaSymbol, PaymentStatus,
    PlanningRequest, SourcePriorityKind, commander_tax_pure, is_exact_payment_pure,
    solve_commander_autotap, solve_minimal_autotap, total_cost_with_commander_tax_pure,
    try_claim_source_slot_pure,
};

#[test]
fn minimal_solver_prefers_basics_enforces_no_double_tap_and_tracks_commander_tax() {
    let sources = vec![
        CompactManaSource {
            source_id: 1,
            kind: SourcePriorityKind::UtilityLand,
            color_mask: COLOR_BIT_W | COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 2,
            kind: SourcePriorityKind::PainLand,
            color_mask: COLOR_BIT_W | COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 3,
            kind: SourcePriorityKind::DualLand,
            color_mask: COLOR_BIT_W | COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 4,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_W,
            tapped: false,
        },
        CompactManaSource {
            source_id: 5,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 6,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_R,
            tapped: false,
        },
        CompactManaSource {
            source_id: 7,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_G,
            tapped: false,
        },
    ];

    let req = ef_mana_autotapper_ux::MinimalAutotapRequest {
        color_req: [1, 1, 0, 0, 0], // {W}{U}
        explicit_colorless: 0,
        base_generic: 0,
        prior_commander_casts: 1, // +{2} tax
    };
    let plan_a = solve_minimal_autotap(&sources, req).expect("minimal plan");
    let plan_b = solve_minimal_autotap(&sources, req).expect("repeat plan");
    assert_eq!(plan_a, plan_b);
    assert_eq!(plan_a.commander_tax, COMMANDER_TAX_PER_CAST);
    assert_eq!(plan_a.total_required, 4);
    assert_eq!(plan_a.tapped_source_ids, vec![4, 5, 6, 7]);
    assert_eq!(plan_a.claimed_mask.count_ones(), 4);

    // Duplicate source ID and >32 sources fail closed.
    let dup_sources = vec![sources[0], sources[0]];
    assert_eq!(
        solve_minimal_autotap(&dup_sources, req),
        Err(AutotapBoundsError::DuplicateSourceId { source_id: 1 })
    );
    let too_many: Vec<CompactManaSource> = (0..=MAX_SOLVER_SOURCES)
        .map(|i| CompactManaSource {
            source_id: i as u32,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_W,
            tapped: false,
        })
        .collect();
    assert_eq!(
        solve_minimal_autotap(&too_many, req),
        Err(AutotapBoundsError::TooManySources {
            count: MAX_SOLVER_SOURCES + 1,
        })
    );

    // Commander tax caps cleanly at MAX_COMMANDER_CASTS and slot claim blocks double-tap.
    assert_eq!(
        commander_tax_pure(u8::MAX),
        u16::from(MAX_COMMANDER_CASTS) * COMMANDER_TAX_PER_CAST
    );
    assert!(is_exact_payment_pure(
        total_cost_with_commander_tax_pure(2, 2, 1, 3),
        2,
        2,
        1,
        3
    ));
    let mask = try_claim_source_slot_pure(0, 5).expect("first claim");
    assert_eq!(try_claim_source_slot_pure(mask, 5), None);
    assert_eq!(
        try_claim_source_slot_pure(mask, MAX_SOLVER_SOURCES as u8),
        None
    );
}

#[test]
fn commander_solver_respects_hold_up_and_manual_force_hold_overrides() {
    let sources = vec![
        ManaSource::new("plains_1", "Plains", vec![ManaColor::W]).with_basic(),
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("island_2", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new(
            "dual_wu",
            "Hallowed Fountain",
            vec![ManaColor::W, ManaColor::U],
        ),
    ];

    // Paying {1}{W} while holding up Counterspell ({U}{U}) must preserve both Islands.
    let mut req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(ManaColor::W),
        ]),
        sources.clone(),
    );
    req.hold_up_reservations.push(HoldUpReservation::new(
        "Counterspell",
        CommanderManaCost::from_symbols([
            ManaSymbol::Colored(ManaColor::U),
            ManaSymbol::Colored(ManaColor::U),
        ]),
        100,
    ));

    let plan_a = solve_commander_autotap(&req);
    let plan_b = solve_commander_autotap(&req);
    assert_eq!(plan_a.digest_fnv1a64, plan_b.digest_fnv1a64);
    assert_eq!(plan_a.status, CommanderAutotapStatus::OptimalWithHoldUps);
    assert_eq!(plan_a.primary.preserved_hold_ups, vec!["Counterspell"]);
    assert!(plan_a.primary.broken_hold_ups.is_empty());

    // Manual force_hold on the only white sources forces Unpayable when paying {W}.
    let mut held_req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::W)]),
        sources,
    );
    held_req.force_hold_ids.insert("plains_1".to_owned());
    held_req.force_hold_ids.insert("dual_wu".to_owned());
    let held_plan = solve_commander_autotap(&held_req);
    assert_eq!(held_plan.status, CommanderAutotapStatus::Unpayable);
}

#[test]
fn full_control_mode_skips_auto_tapping_and_preserves_undo_snapshot() {
    let sources = vec![
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("mountain_1", "Mountain", vec![ManaColor::R]).with_basic(),
    ];
    let req = PlanningRequest {
        cost: ManaCost {
            symbols: vec![ManaSymbol::Colored(ManaColor::U)],
        },
        x_value: 0,
        floating: ManaPool::empty(),
        sources,
        hand_color_demand: HandDemand::default(),
        excluded_sources: Default::default(),
        full_control: FullControlMode::Enabled,
        available_life: 20,
        allow_phyrexian_life: true,
    };
    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::ManualSelectionRequired);
    assert!(preview.planned_taps.is_empty());
    assert!(preview.undo_snapshot.tapped_source_ids.is_empty());
    assert_eq!(preview.undo_snapshot.previous_life, 20);
    assert_ne!(preview.digest_fnv1a64, 0);
}
