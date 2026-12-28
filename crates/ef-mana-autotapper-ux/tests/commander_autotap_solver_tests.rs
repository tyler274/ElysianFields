//! Integration tests for Smart Commander Autotapper, hold-up interaction
//! reservation, hybrid/2-brid/Phyrexian/Treasure/pain previews, and locks.

use std::collections::BTreeSet;

use ef_mana_autotapper_ux::{
    CommanderAutotapRequest, CommanderAutotapStatus, CommanderManaAtom, CommanderManaCost,
    HoldUpReservation, ManaColor, ManaSource, ManaSymbol, PreviewWarningKind,
    solve_commander_autotap, try_claim_source_bitmask, within_available_mana,
};

fn commander_5c_board() -> Vec<ManaSource> {
    vec![
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("island_2", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("plains_1", "Plains", vec![ManaColor::W]).with_basic(),
        ManaSource::new("swamp_1", "Swamp", vec![ManaColor::B]).with_basic(),
        ManaSource::new(
            "command_tower",
            "Command Tower",
            vec![
                ManaColor::W,
                ManaColor::U,
                ManaColor::B,
                ManaColor::R,
                ManaColor::G,
            ],
        ),
        ManaSource::new(
            "pain_rw",
            "Battlefield Forge",
            vec![ManaColor::R, ManaColor::W],
        )
        .with_life_cost(1),
        ManaSource::new(
            "treasure_1",
            "Treasure",
            vec![
                ManaColor::W,
                ManaColor::U,
                ManaColor::B,
                ManaColor::R,
                ManaColor::G,
            ],
        )
        .with_sacrifice_required(),
    ]
}

#[test]
fn preserves_counterspell_uu_hold_up_reservation() {
    let sources = vec![
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("island_2", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("dual_uw", "Tundra", vec![ManaColor::U, ManaColor::W]),
        ManaSource::new("plains_1", "Plains", vec![ManaColor::W]).with_basic(),
    ];

    let mut req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(ManaColor::W),
        ]),
        sources,
    );
    req.hold_up_reservations.push(HoldUpReservation::new(
        "Counterspell (UU)",
        CommanderManaCost::from_symbols([
            ManaSymbol::Colored(ManaColor::U),
            ManaSymbol::Colored(ManaColor::U),
        ]),
        100,
    ));

    let plan = solve_commander_autotap(&req);
    assert_eq!(plan.status, CommanderAutotapStatus::OptimalWithHoldUps);
    assert_eq!(plan.primary.preserved_hold_ups, vec!["Counterspell (UU)"]);
    assert!(plan.primary.broken_hold_ups.is_empty());

    // At least 2 blue producers must remain untapped.
    let tapped: BTreeSet<&str> = plan
        .primary
        .assigned_taps
        .iter()
        .map(|t| t.source_id.as_str())
        .collect();
    assert_eq!(tapped.len(), 2);
    assert!(tapped.contains("plains_1"));
}

#[test]
fn avoids_mana_starvation_by_saving_command_tower_and_treasure() {
    let sources = commander_5c_board();
    let req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(ManaColor::W),
        ]),
        sources,
    );

    let plan = solve_commander_autotap(&req);
    assert_eq!(plan.status, CommanderAutotapStatus::OptimalWithHoldUps);
    assert_eq!(plan.primary.treasure_sacrifices, 0);
    assert_eq!(plan.primary.total_life_cost, 0);
    assert!(plan.primary.starved_colors.is_empty());

    let tapped: BTreeSet<&str> = plan
        .primary
        .assigned_taps
        .iter()
        .map(|t| t.source_id.as_str())
        .collect();
    assert!(!tapped.contains("treasure_1"));
    assert!(!tapped.contains("pain_rw"));
    assert!(!tapped.contains("command_tower"));
}

#[test]
fn handles_twobrid_phyrexian_hybrid_and_ranks_warnings() {
    let sources = vec![
        ManaSource::new("mountain_1", "Mountain", vec![ManaColor::R]).with_basic(),
        ManaSource::new("mountain_2", "Mountain", vec![ManaColor::R]).with_basic(),
        ManaSource::new("swamp_1", "Swamp", vec![ManaColor::B]).with_basic(),
    ];

    let req = CommanderAutotapRequest::new(
        CommanderManaCost::new(vec![
            CommanderManaAtom::Twobrid(ManaColor::U),
            CommanderManaAtom::Standard(ManaSymbol::Phyrexian(ManaColor::G)),
            CommanderManaAtom::Standard(ManaSymbol::Hybrid(ManaColor::B, ManaColor::R)),
        ]),
        sources,
    );

    let plan = solve_commander_autotap(&req);
    assert_eq!(plan.status, CommanderAutotapStatus::OptimalWithHoldUps);
    assert_eq!(plan.primary.phyrexian_life_paid, 2);
    assert!(plan.primary.warnings.iter().any(|w| matches!(
        w.kind,
        PreviewWarningKind::TwobridGenericOverpay {
            color: ManaColor::U
        }
    )));
    assert!(plan.primary.warnings.iter().any(|w| matches!(
        w.kind,
        PreviewWarningKind::PhyrexianLifeCost {
            color: ManaColor::G,
            life_cost: 2
        }
    )));
    assert!(
        plan.primary
            .warnings
            .iter()
            .any(|w| matches!(w.kind, PreviewWarningKind::HybridBranchUsed { .. }))
    );
    assert_eq!(
        plan.digest_fnv1a64,
        plan.compute_digest().expect("digest verifies")
    );
}

#[test]
fn enforces_force_tap_and_force_hold_and_rejects_conflicts() {
    let sources = vec![
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("treasure_1", "Treasure", vec![ManaColor::U, ManaColor::R])
            .with_sacrifice_required(),
        ManaSource::new("plains_1", "Plains", vec![ManaColor::W]).with_basic(),
    ];

    let mut req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
        sources.clone(),
    );
    req.force_tap_ids.insert("treasure_1".to_string());
    req.force_hold_ids.insert("island_1".to_string());

    let plan = solve_commander_autotap(&req);
    assert_eq!(plan.status, CommanderAutotapStatus::OptimalWithHoldUps);
    assert_eq!(plan.primary.assigned_taps.len(), 1);
    assert_eq!(plan.primary.assigned_taps[0].source_id, "treasure_1");
    assert!(plan.primary.assigned_taps[0].forced);
    assert_eq!(plan.primary.treasure_sacrifices, 1);

    // Conflicting ForceTap + ForceHold on same source must fail closed.
    let mut bad_req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    bad_req.force_tap_ids.insert("island_1".to_string());
    bad_req.force_hold_ids.insert("island_1".to_string());

    let bad_plan = solve_commander_autotap(&bad_req);
    assert_eq!(bad_plan.status, CommanderAutotapStatus::LockConflict);
    assert!(
        bad_plan
            .primary
            .warnings
            .iter()
            .any(|w| matches!(w.kind, PreviewWarningKind::ManualLockConflict { .. }))
    );
}

#[test]
fn reports_broken_hold_up_gracefully_when_mana_is_tight() {
    let sources = vec![
        ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("island_2", "Island", vec![ManaColor::U]).with_basic(),
    ];
    let mut req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    req.hold_up_reservations.push(HoldUpReservation::new(
        "Counterspell (UU)",
        CommanderManaCost::from_symbols([
            ManaSymbol::Colored(ManaColor::U),
            ManaSymbol::Colored(ManaColor::U),
        ]),
        100,
    ));

    let plan = solve_commander_autotap(&req);
    assert_eq!(plan.status, CommanderAutotapStatus::PaidWithBrokenHoldUps);
    assert_eq!(plan.primary.broken_hold_ups, vec!["Counterspell (UU)"]);
    assert!(
        plan.primary
            .warnings
            .iter()
            .any(|w| matches!(w.kind, PreviewWarningKind::HoldUpBroken { .. }))
    );
}

#[test]
fn never_double_taps_and_deterministic_digest_matches() {
    let sources = commander_5c_board();
    let req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(ManaColor::U),
            ManaSymbol::Colored(ManaColor::B),
        ]),
        sources.clone(),
    );

    let p1 = solve_commander_autotap(&req);
    let p2 = solve_commander_autotap(&req);
    assert_eq!(p1, p2);
    assert_eq!(p1.digest_fnv1a64, p2.digest_fnv1a64);

    let mut seen = BTreeSet::new();
    for tap in &p1.primary.assigned_taps {
        assert!(seen.insert(tap.source_index), "double-tapped source index");
    }
    assert!(p1.primary.assigned_taps.len() <= sources.len());

    // Match the two formal bitmask/count helpers exhaustively.
    for mask in 0u8..=255 {
        for idx in 0u8..8 {
            let bit = 1u8 << idx;
            let res = try_claim_source_bitmask(mask, idx);
            if (mask & bit) != 0 {
                assert!(res.is_none());
            } else {
                assert_eq!(res.unwrap().count_ones(), mask.count_ones() + 1);
            }
        }
    }
    assert!(within_available_mana(0, 0));
    assert!(!within_available_mana(1, 0));
}
