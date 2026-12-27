use ef_mana_autotapper_ux::{
    AutotapBoundsError, COLOR_BIT_C, COLOR_BIT_U, COLOR_BIT_W, CompactManaSource,
    MAX_SOLVER_SOURCES, MinimalAutotapRequest, SourcePriorityKind, solve_minimal_autotap,
    try_claim_source_slot_pure,
};

fn src(source_id: u32, kind: SourcePriorityKind, color_mask: u8) -> CompactManaSource {
    CompactManaSource {
        source_id,
        kind,
        color_mask,
        tapped: false,
    }
}

#[test]
fn solver_prefers_basics_and_colorless_before_dual_pain_utility() {
    let sources = vec![
        src(1, SourcePriorityKind::UtilityLand, COLOR_BIT_C),
        src(2, SourcePriorityKind::PainLand, COLOR_BIT_W | COLOR_BIT_U),
        src(3, SourcePriorityKind::DualLand, COLOR_BIT_W | COLOR_BIT_U),
        src(4, SourcePriorityKind::BasicOrColorless, COLOR_BIT_W),
        src(5, SourcePriorityKind::BasicOrColorless, COLOR_BIT_U),
        src(6, SourcePriorityKind::BasicOrColorless, COLOR_BIT_C),
    ];
    let req = MinimalAutotapRequest {
        color_req: [1, 1, 0, 0, 0], // {W}{U}
        explicit_colorless: 0,
        base_generic: 1, // {1}{W}{U} total = 3
        prior_commander_casts: 0,
    };
    let plan = solve_minimal_autotap(&sources, req).expect("basics satisfy {1}{W}{U}");
    assert_eq!(plan.total_required, 3);
    assert_eq!(plan.commander_tax, 0);
    assert_eq!(plan.tapped_source_ids, vec![4, 5, 6]);
    assert_eq!(plan.claimed_mask.count_ones(), 3);
    assert_eq!(plan.total_penalty, 30);
    assert_ne!(plan.digest_u64, 0);
}

#[test]
fn solver_applies_commander_tax_never_double_taps_and_fails_closed() {
    let sources = vec![
        src(10, SourcePriorityKind::BasicOrColorless, COLOR_BIT_W),
        src(11, SourcePriorityKind::BasicOrColorless, COLOR_BIT_U),
        src(12, SourcePriorityKind::DualLand, COLOR_BIT_W | COLOR_BIT_U),
        src(13, SourcePriorityKind::BasicOrColorless, COLOR_BIT_C),
        src(14, SourcePriorityKind::PainLand, COLOR_BIT_W | COLOR_BIT_U),
    ];
    // Base {1}{W}{U} + 1 prior cast (+2 tax) = 5 total mana.
    let req = MinimalAutotapRequest {
        color_req: [1, 1, 0, 0, 0],
        explicit_colorless: 0,
        base_generic: 1,
        prior_commander_casts: 1,
    };
    let plan = solve_minimal_autotap(&sources, req).expect("5 sources pay tax");
    assert_eq!(plan.commander_tax, 2);
    assert_eq!(plan.total_required, 5);
    assert_eq!(plan.tapped_source_ids, vec![10, 11, 12, 13, 14]);
    assert_eq!(plan.claimed_mask.count_ones(), 5);

    // 2 prior casts (+4 tax) = 7 total mana > 5 available -> InsufficientMana.
    let too_expensive = MinimalAutotapRequest {
        prior_commander_casts: 2,
        ..req
    };
    assert_eq!(
        solve_minimal_autotap(&sources, too_expensive),
        Err(AutotapBoundsError::InsufficientMana)
    );

    // Duplicate source IDs and oversized lists fail closed.
    let dup = vec![
        src(1, SourcePriorityKind::BasicOrColorless, COLOR_BIT_W),
        src(1, SourcePriorityKind::BasicOrColorless, COLOR_BIT_W),
    ];
    assert_eq!(
        solve_minimal_autotap(&dup, req),
        Err(AutotapBoundsError::DuplicateSourceId { source_id: 1 })
    );

    let too_many: Vec<CompactManaSource> = (0..(MAX_SOLVER_SOURCES as u32 + 1))
        .map(|i| src(i, SourcePriorityKind::BasicOrColorless, COLOR_BIT_C))
        .collect();
    assert_eq!(
        solve_minimal_autotap(&too_many, req),
        Err(AutotapBoundsError::TooManySources {
            count: MAX_SOLVER_SOURCES + 1
        })
    );

    assert!(try_claim_source_slot_pure(0b1, 0).is_none());
    assert!(try_claim_source_slot_pure(0, 32).is_none());
}
