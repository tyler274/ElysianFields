#![forbid(unsafe_code)]
//! Integration QA tests for `ef-mana-autotapper-ux`.

use std::collections::BTreeSet;

use ef_mana_autotapper_ux::{
    AutoTapPlanner, COLOR_BIT_C, COLOR_BIT_U, COLOR_BIT_W, COMMANDER_TAX_PER_CAST,
    CommanderAutotapRequest, CommanderAutotapStatus, CommanderManaCost, CompactManaSource,
    FullControlMode, HandDemand, LOW_LIFE_THRESHOLD, MAX_COMMANDER_CASTS, ManaColor, ManaCost,
    ManaPool, ManaSource, ManaSymbol, MinimalAutotapRequest, PaymentStatus, PlanningRequest,
    PreviewWarningKind, SourcePriorityKind, TapPreview, WarningBadge, commander_tax_pure,
    is_exact_payment_pure, score_source_penalty, showcase_mana_autotapper,
    showcase_mana_autotapper_json, solve_commander_autotap, solve_minimal_autotap,
    total_cost_with_commander_tax_pure, try_claim_source_bitmask, within_available_mana,
};

fn basic(id: &str, name: &str, color: ManaColor) -> ManaSource {
    ManaSource::new(id, name, vec![color]).with_basic()
}

#[test]
fn painland_dual_pip_preservation_and_score_ordering() {
    let sources = vec![
        basic("b-plains", "Plains", ManaColor::W),
        ManaSource::new("nb-white", "Nonbasic White", vec![ManaColor::W]),
        ManaSource::new(
            "dual-wu",
            "Hallowed Fountain",
            vec![ManaColor::W, ManaColor::U],
        ),
        ManaSource::new("act-w", "Castle Land", vec![ManaColor::W]).with_activated_ability(),
        ManaSource::new("util-c", "Utility Tower", vec![ManaColor::C]).with_utility(),
        ManaSource::new("dork-g", "Mana Dork", vec![ManaColor::G]).with_creature(),
        ManaSource::new(
            "pain-wu",
            "Adarkar Wastes",
            vec![ManaColor::W, ManaColor::U],
        )
        .with_life_cost(1),
        ManaSource::new("treasure", "Treasure", vec![ManaColor::W, ManaColor::U])
            .with_sacrifice_required(),
    ];
    let eligible: Vec<usize> = (0..sources.len()).collect();
    let used = vec![false; sources.len()];
    let empty_demand = HandDemand::empty();

    let scores: Vec<i64> = sources
        .iter()
        .map(|s| score_source_penalty(s, &empty_demand, &sources, &eligible, &used))
        .collect();
    for pair in scores.windows(2) {
        assert!(
            pair[0] < pair[1],
            "expected strictly rising penalty: {} < {}",
            pair[0],
            pair[1]
        );
    }

    // Paying {W}{U} with a basic Plains, basic Island, dual, and painland preserves both
    // the dual fixer and the painland with zero life cost.
    let dual_pip_sources = vec![
        ManaSource::new(
            "pain-wu",
            "Adarkar Wastes",
            vec![ManaColor::W, ManaColor::U],
        )
        .with_life_cost(1),
        ManaSource::new("dual-wu", "Tundra", vec![ManaColor::W, ManaColor::U]),
        basic("plains-1", "Plains", ManaColor::W),
        basic("island-1", "Island", ManaColor::U),
    ];
    let mut demand = HandDemand::empty();
    demand.add(ManaColor::U, 2);

    let mut req = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Colored(ManaColor::W),
            ManaSymbol::Colored(ManaColor::U),
        ]),
        dual_pip_sources,
    );
    req.hand_color_demand = demand;
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.total_life_cost, 0);
    assert_eq!(preview.phyrexian_life_paid, 0);
    assert_eq!(preview.highlighted_source_ids, vec!["plains-1", "island-1"]);
    assert!(preview.colors_left_open.contains(&ManaColor::W));
    assert!(preview.colors_left_open.contains(&ManaColor::U));
    assert!(preview.warning_badges.is_empty());

    // Commander tax pure helper clamps at MAX_COMMANDER_CASTS without overflow.
    assert_eq!(
        commander_tax_pure(u8::MAX),
        u16::from(MAX_COMMANDER_CASTS) * COMMANDER_TAX_PER_CAST
    );
    assert_eq!(
        total_cost_with_commander_tax_pure(u16::MAX, 1, 1, u8::MAX),
        u16::MAX
    );
    assert!(is_exact_payment_pure(5, 1, 2, 0, 1));
    assert!(!is_exact_payment_pure(4, 1, 2, 0, 1));
    assert!(!is_exact_payment_pure(6, 1, 2, 0, 1));
}

#[test]
fn undo_snapshot_safety_full_control_and_excluded_sources() {
    let sources = vec![
        basic("plains-1", "Plains", ManaColor::W),
        basic("tapped-island", "Island", ManaColor::U).with_tapped(),
        ManaSource::new(
            "pain-b",
            "Caves of Koilos",
            vec![ManaColor::W, ManaColor::B],
        )
        .with_life_cost(1),
    ];
    let mut floating = ManaPool::empty();
    floating.add(ManaColor::W, 1);

    // Pain land (1 life) + Phyrexian B (2 life) from 6 life leaves 3 <= LOW_LIFE_THRESHOLD.
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Colored(ManaColor::W),
            ManaSymbol::Generic(1),
            ManaSymbol::Phyrexian(ManaColor::G),
        ]),
        sources.clone(),
    );
    req.floating = floating;
    req.available_life = LOW_LIFE_THRESHOLD + 1;
    req.excluded_sources.insert("plains-1".to_string());

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.floating_spent.get(ManaColor::W), 1);
    assert_eq!(preview.floating_remainder.total(), 0);
    assert_eq!(preview.highlighted_source_ids, vec!["pain-b"]);
    assert_eq!(preview.total_life_cost, 3);
    assert_eq!(preview.phyrexian_life_paid, 2);
    assert!(preview.warning_badges.iter().any(|b| matches!(
        b,
        WarningBadge::LowLifeWarning { remaining_life } if *remaining_life == LOW_LIFE_THRESHOLD - 2
    )));

    // Undo snapshot restores exact pre-payment floating pool, untapped IDs, and life total.
    let (restored_floating, restored_untapped, restored_life) = preview.undo_snapshot.restore();
    assert_eq!(restored_floating, floating);
    assert_eq!(restored_life, LOW_LIFE_THRESHOLD + 1);
    assert_eq!(restored_untapped, vec!["pain-b", "plains-1"]);
    assert!(!restored_untapped.contains(&"tapped-island".to_string()));
    assert_eq!(preview.undo_snapshot.tapped_source_ids, vec!["pain-b"]);

    // Full Control bypasses auto-tapping and keeps undo snapshot consistent.
    let mut fc_req = req.clone();
    fc_req.full_control = FullControlMode::Enabled;
    let fc_preview = AutoTapPlanner::plan_payment(&fc_req);
    assert_eq!(fc_preview.status, PaymentStatus::ManualSelectionRequired);
    assert!(fc_preview.planned_taps.is_empty());
    assert!(fc_preview.highlighted_source_ids.is_empty());
    assert_eq!(fc_preview.total_life_cost, 0);
    assert!(fc_preview.manual_prompt.is_some());
    assert!(
        fc_preview
            .warning_badges
            .contains(&WarningBadge::ManualControlRequired)
    );
    assert_eq!(fc_preview.undo_snapshot.previous_floating, floating);
    assert!(fc_preview.undo_snapshot.tapped_source_ids.is_empty());

    // Excluding all eligible sources yields Unpayable without touching pinned sources.
    let mut exc_req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::W)]),
        sources.clone(),
    );
    exc_req.excluded_sources = BTreeSet::from(["plains-1".to_string(), "pain-b".to_string()]);
    let exc_preview = AutoTapPlanner::plan_payment(&exc_req);
    assert_eq!(exc_preview.status, PaymentStatus::Unpayable);
    assert!(exc_preview.planned_taps.is_empty());
    assert!(
        exc_preview
            .warning_badges
            .contains(&WarningBadge::UnpayableCost)
    );

    // Commander solver rejects ineligible and missing ForceTap IDs fail-closed.
    let mut bad_cmd_req = CommanderAutotapRequest::new(
        CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    bad_cmd_req
        .force_tap_ids
        .insert("tapped-island".to_string());
    bad_cmd_req.force_tap_ids.insert("nonexistent".to_string());
    let bad_plan = solve_commander_autotap(&bad_cmd_req);
    assert_eq!(bad_plan.status, CommanderAutotapStatus::LockConflict);
    assert_eq!(
        bad_plan
            .primary
            .warnings
            .iter()
            .filter(|w| matches!(w.kind, PreviewWarningKind::ManualLockConflict { .. }))
            .count(),
        2
    );

    // Bitmask claim and capacity bounds.
    let mask = try_claim_source_bitmask(0, 3).expect("slot 3 available");
    assert!(try_claim_source_bitmask(mask, 3).is_none());
    assert!(try_claim_source_bitmask(mask, 11).is_none());
    assert!(within_available_mana(2, 2));
    assert!(!within_available_mana(3, 2));
}

#[test]
fn deterministic_digest_json_roundtrip_and_showcase_invariants() {
    let sources_a = vec![
        basic("island-1", "Island", ManaColor::U),
        basic("plains-1", "Plains", ManaColor::W),
        basic("plains-2", "Plains", ManaColor::W),
        ManaSource::new("dual-wu", "Tundra", vec![ManaColor::W, ManaColor::U]),
    ];
    let mut sources_b = sources_a.clone();
    sources_b.reverse();

    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(ManaColor::W),
    ]);
    let preview_a = AutoTapPlanner::plan_payment(&PlanningRequest::new(cost.clone(), sources_a));
    let preview_b = AutoTapPlanner::plan_payment(&PlanningRequest::new(cost, sources_b));

    assert_eq!(preview_a.digest_fnv1a64, preview_b.digest_fnv1a64);
    assert_eq!(
        preview_a.digest_fnv1a64,
        preview_a.compute_digest().expect("digest computes")
    );
    assert_eq!(
        preview_a.highlighted_source_ids,
        preview_b.highlighted_source_ids
    );

    let json = preview_a.to_json().expect("preview serializes");
    assert!(json.is_ascii());
    let roundtrip = TapPreview::from_json(&json).expect("preview deserializes");
    assert_eq!(roundtrip, preview_a);

    // Mutating a field changes the computed digest.
    let mut mutated = preview_a.clone();
    mutated.total_life_cost += 1;
    assert_ne!(
        mutated.compute_digest().expect("mutated digest"),
        preview_a.digest_fnv1a64
    );

    // Minimal solver produces identical digest across input ordering.
    let compact_a = vec![
        CompactManaSource {
            source_id: 2,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 1,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_W,
            tapped: false,
        },
        CompactManaSource {
            source_id: 3,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_C,
            tapped: false,
        },
    ];
    let mut compact_b = compact_a.clone();
    compact_b.reverse();
    let min_req = MinimalAutotapRequest {
        color_req: [1, 1, 0, 0, 0],
        explicit_colorless: 0,
        base_generic: 1,
        prior_commander_casts: 0,
    };
    let min_a = solve_minimal_autotap(&compact_a, min_req).expect("solves a");
    let min_b = solve_minimal_autotap(&compact_b, min_req).expect("solves b");
    assert_eq!(min_a.digest_u64, min_b.digest_u64);
    assert_eq!(min_a.tapped_source_ids, min_b.tapped_source_ids);

    // Showcase JSON is pure ASCII and deterministic.
    let showcase = showcase_mana_autotapper();
    assert_eq!(
        showcase.basic_vs_utility_preview.status,
        PaymentStatus::AutoPlanned
    );
    assert_eq!(
        showcase.hybrid_phyrexian_preview.status,
        PaymentStatus::AutoPlanned
    );
    assert_eq!(
        showcase.basic_vs_utility_preview.digest_fnv1a64,
        showcase
            .basic_vs_utility_preview
            .compute_digest()
            .expect("showcase digest 1")
    );
    assert_eq!(
        showcase.hybrid_phyrexian_preview.digest_fnv1a64,
        showcase
            .hybrid_phyrexian_preview
            .compute_digest()
            .expect("showcase digest 2")
    );
    let showcase_json_1 = showcase_mana_autotapper_json().expect("showcase json 1");
    let showcase_json_2 = showcase_mana_autotapper_json().expect("showcase json 2");
    assert!(showcase_json_1.is_ascii());
    assert_eq!(showcase_json_1, showcase_json_2);
}
