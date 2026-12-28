#![forbid(unsafe_code)]

use ef_mana_autotapper_ux::{
    AutotapBoundsError, COLOR_BIT_U, CommanderAutotapRequest, CommanderAutotapStatus,
    CommanderManaAtom, CommanderManaCost, CompactManaSource, HoldUpReservation, ManaColor,
    ManaSource, ManaSymbol, MinimalAutotapRequest, SourcePriorityKind, solve_commander_autotap,
    solve_minimal_autotap,
};

#[test]
fn multiple_phyrexian_hold_ups_do_not_double_spend_remaining_life() {
    let sources = vec![ManaSource::new("plains", "Plains", vec![ManaColor::W]).with_basic()];
    let mut req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::W)]),
        sources,
    );
    req.available_life = 2;
    req.allow_phyrexian_life = true;
    req.hold_up_reservations = vec![
        HoldUpReservation::new(
            "probe_a",
            CommanderManaCost {
                atoms: vec![CommanderManaAtom::Standard(ManaSymbol::Phyrexian(
                    ManaColor::U,
                ))],
            },
            20,
        ),
        HoldUpReservation::new(
            "probe_b",
            CommanderManaCost {
                atoms: vec![CommanderManaAtom::Standard(ManaSymbol::Phyrexian(
                    ManaColor::B,
                ))],
            },
            10,
        ),
    ];

    let plan = solve_commander_autotap(&req);
    assert_eq!(plan.status, CommanderAutotapStatus::PaidWithBrokenHoldUps);
    assert_eq!(plan.primary.preserved_hold_ups, vec!["probe_a"]);
    assert_eq!(plan.primary.broken_hold_ups, vec!["probe_b"]);
}

#[test]
fn minimal_autotap_rejects_duplicates_and_conserves_source_slots() {
    let dup_sources = vec![
        CompactManaSource {
            source_id: 7,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 7,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_U,
            tapped: false,
        },
    ];
    let req = MinimalAutotapRequest {
        color_req: [0, 1, 0, 0, 0],
        explicit_colorless: 0,
        base_generic: 0,
        prior_commander_casts: 0,
    };
    assert_eq!(
        solve_minimal_autotap(&dup_sources, req),
        Err(AutotapBoundsError::DuplicateSourceId { source_id: 7 })
    );

    let sources = vec![
        CompactManaSource {
            source_id: 1,
            kind: SourcePriorityKind::UtilityLand,
            color_mask: COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 2,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_U,
            tapped: false,
        },
    ];
    let solved = solve_minimal_autotap(&sources, req).expect("minimal autotap succeeds");
    assert_eq!(solved.tapped_source_ids, vec![2]);
    assert_eq!(solved.claimed_mask.count_ones(), 1);
    assert_eq!(solved.total_required, 1);
}
