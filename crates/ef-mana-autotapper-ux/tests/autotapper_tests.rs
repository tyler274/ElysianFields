//! Comprehensive integration tests for `ef-mana-autotapper-ux`.

use ef_mana_autotapper_ux::{
    AutoTapPlanner, FullControlMode, HandDemand, ManaColor, ManaCost, ManaPool, ManaSource,
    ManaSymbol, PaymentStatus, PlanningRequest, TapPreview, WarningBadge, showcase_mana_autotapper,
    showcase_mana_autotapper_json,
};

fn basic_land(id: &str, name: &str, color: ManaColor) -> ManaSource {
    ManaSource::new(id, name, vec![color]).with_basic()
}

#[test]
fn prefers_basic_over_dual_for_generic_cost() {
    let sources = vec![
        ManaSource::new(
            "dual-wu",
            "Hallowed Fountain",
            vec![ManaColor::W, ManaColor::U],
        ),
        basic_land("plains-1", "Plains", ManaColor::W),
    ];
    let req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), sources);
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.highlighted_source_ids, vec!["plains-1"]);
    assert!(preview.colors_left_open.contains(&ManaColor::W));
    assert!(preview.colors_left_open.contains(&ManaColor::U));
}

#[test]
fn preserves_utility_land_over_basic() {
    let sources = vec![
        ManaSource::new("util-1", "Utility Tower", vec![ManaColor::C]).with_utility(),
        basic_land("island-1", "Island", ManaColor::U),
    ];
    let req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), sources);
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.highlighted_source_ids, vec!["island-1"]);
    assert!(
        !preview
            .warning_badges
            .iter()
            .any(|b| matches!(b, WarningBadge::UtilityLandTapped { .. }))
    );
}

#[test]
fn warns_when_forced_to_tap_utility_land() {
    let sources =
        vec![ManaSource::new("util-1", "Utility Tower", vec![ManaColor::C]).with_utility()];
    let req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), sources);
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert!(preview.warning_badges.iter().any(|b| matches!(
        b,
        WarningBadge::UtilityLandTapped { source_id } if source_id == "util-1"
    )));
}

#[test]
fn preserves_activated_ability_land_over_plain_nonbasic() {
    let sources = vec![
        ManaSource::new("act-1", "Castle Land", vec![ManaColor::W]).with_activated_ability(),
        ManaSource::new("nonbasic-1", "Simple Land", vec![ManaColor::W]),
    ];
    let req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), sources);
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.highlighted_source_ids, vec!["nonbasic-1"]);
}

#[test]
fn preserves_pain_land_over_basic_and_dual() {
    let sources = vec![
        ManaSource::new("pain-1", "Adarkar Wastes", vec![ManaColor::W, ManaColor::U])
            .with_life_cost(1),
        ManaSource::new("dual-1", "Tranquil Cove", vec![ManaColor::W, ManaColor::U]),
    ];
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::W)]),
        sources,
    );
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.highlighted_source_ids, vec!["dual-1"]);
    assert_eq!(preview.total_life_cost, 0);
}

#[test]
fn warns_pain_life_cost_when_forced() {
    let sources = vec![
        ManaSource::new("pain-1", "Adarkar Wastes", vec![ManaColor::W, ManaColor::U])
            .with_life_cost(1),
    ];
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.total_life_cost, 1);
    assert!(preview.warning_badges.iter().any(|b| matches!(
        b,
        WarningBadge::PainLifeCost { source_id, life_cost: 1 } if source_id == "pain-1"
    )));
}

#[test]
fn preserves_sacrifice_source_and_warns_when_forced() {
    let sources = vec![
        ManaSource::new("treasure-1", "Treasure", vec![ManaColor::R]).with_sacrifice_required(),
        basic_land("mountain-1", "Mountain", ManaColor::R),
    ];
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::R)]),
        sources.clone(),
    );
    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.highlighted_source_ids, vec!["mountain-1"]);

    let forced_req = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Colored(ManaColor::R),
            ManaSymbol::Colored(ManaColor::R),
        ]),
        sources,
    );
    let forced = AutoTapPlanner::plan_payment(&forced_req);
    assert_eq!(forced.status, PaymentStatus::AutoPlanned);
    assert!(forced.warning_badges.iter().any(|b| matches!(
        b,
        WarningBadge::SacrificeRequired { source_id } if source_id == "treasure-1"
    )));
}

#[test]
fn preserves_mana_creature_and_warns_when_forced() {
    let sources = vec![
        ManaSource::new("dork-1", "Llanowar Elf", vec![ManaColor::G]).with_creature(),
        basic_land("forest-1", "Forest", ManaColor::G),
    ];
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::G)]),
        sources.clone(),
    );
    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.highlighted_source_ids, vec!["forest-1"]);

    let forced_req = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Colored(ManaColor::G),
            ManaSymbol::Colored(ManaColor::G),
        ]),
        sources,
    );
    let forced = AutoTapPlanner::plan_payment(&forced_req);
    assert!(forced.warning_badges.iter().any(|b| matches!(
        b,
        WarningBadge::ManaCreatureTapped { source_id } if source_id == "dork-1"
    )));
}

#[test]
fn skips_summoning_sick_creature_and_tapped_sources() {
    let sources = vec![
        ManaSource::new("sick-1", "New Mana Dork", vec![ManaColor::G])
            .with_summoning_sick_creature(),
        basic_land("forest-tapped", "Tapped Forest", ManaColor::G).with_tapped(),
    ];
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::G)]),
        sources,
    );
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::Unpayable);
    assert!(preview.highlighted_source_ids.is_empty());
    assert_eq!(
        preview.unpaid_symbols,
        vec![ManaSymbol::Colored(ManaColor::G)]
    );
}

#[test]
fn deducts_floating_mana_before_tapping_sources() {
    let sources = vec![
        basic_land("island-1", "Island", ManaColor::U),
        basic_land("island-2", "Island", ManaColor::U),
    ];
    let mut floating = ManaPool::empty();
    floating.add(ManaColor::U, 1);
    floating.add(ManaColor::C, 1);

    let mut req = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(ManaColor::U),
        ]),
        sources,
    );
    req.floating = floating;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert!(preview.highlighted_source_ids.is_empty());
    assert_eq!(preview.floating_spent.get(ManaColor::U), 1);
    assert_eq!(preview.floating_spent.get(ManaColor::C), 1);
    assert!(preview.floating_remainder.is_empty());
}

#[test]
fn keeps_unused_floating_mana_as_remainder() {
    let mut floating = ManaPool::empty();
    floating.add(ManaColor::R, 2);
    floating.add(ManaColor::C, 1);

    let mut req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), Vec::new());
    req.floating = floating;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.floating_spent.get(ManaColor::C), 1);
    assert_eq!(preview.floating_remainder.get(ManaColor::R), 2);
    assert_eq!(preview.colors_left_open, vec![ManaColor::R]);
}

#[test]
fn hybrid_preserves_rarest_color_needed_in_hand() {
    let sources = vec![
        basic_land("plains-1", "Plains", ManaColor::W),
        basic_land("plains-2", "Plains", ManaColor::W),
        basic_land("island-1", "Island", ManaColor::U),
    ];
    let mut demand = HandDemand::empty();
    demand.add(ManaColor::U, 2);

    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Hybrid(ManaColor::W, ManaColor::U)]),
        sources,
    );
    req.hand_color_demand = demand;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.planned_taps.len(), 1);
    assert_eq!(preview.planned_taps[0].produced, ManaColor::W);
    assert!(preview.colors_left_open.contains(&ManaColor::U));
}

#[test]
fn hybrid_falls_back_to_second_branch_when_first_unavailable() {
    let sources = vec![basic_land("island-1", "Island", ManaColor::U)];
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Hybrid(ManaColor::W, ManaColor::U)]),
        sources,
    );
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.planned_taps[0].produced, ManaColor::U);
}

#[test]
fn phyrexian_prefers_mana_when_available() {
    let sources = vec![basic_land("swamp-1", "Swamp", ManaColor::B)];
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Phyrexian(ManaColor::B)]),
        sources,
    );
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.highlighted_source_ids, vec!["swamp-1"]);
    assert_eq!(preview.phyrexian_life_paid, 0);
    assert_eq!(preview.total_life_cost, 0);
}

#[test]
fn phyrexian_pays_two_life_and_warns_when_mana_missing() {
    let req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Phyrexian(ManaColor::B)]),
        Vec::new(),
    );
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.phyrexian_life_paid, 2);
    assert_eq!(preview.total_life_cost, 2);
    assert!(preview.warning_badges.iter().any(|b| matches!(
        b,
        WarningBadge::PhyrexianLifePaid {
            color: ManaColor::B,
            life_cost: 2
        }
    )));
}

#[test]
fn phyrexian_unpayable_when_life_payment_disallowed_or_too_low() {
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Phyrexian(ManaColor::R)]),
        Vec::new(),
    );
    req.allow_phyrexian_life = false;
    let p1 = AutoTapPlanner::plan_payment(&req);
    assert_eq!(p1.status, PaymentStatus::Unpayable);

    req.allow_phyrexian_life = true;
    req.available_life = 1;
    let p2 = AutoTapPlanner::plan_payment(&req);
    assert_eq!(p2.status, PaymentStatus::Unpayable);
}

#[test]
fn strict_colorless_requires_explicit_colorless_source() {
    let colored_only = vec![basic_land("plains-1", "Plains", ManaColor::W)];
    let req1 = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Colorless(1)]), colored_only);
    assert_eq!(
        AutoTapPlanner::plan_payment(&req1).status,
        PaymentStatus::Unpayable
    );

    let with_colorless = vec![
        basic_land("plains-1", "Plains", ManaColor::W),
        ManaSource::new("wastes-1", "Wastes", vec![ManaColor::C]).with_basic(),
    ];
    let req2 = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colorless(1)]),
        with_colorless,
    );
    let preview = AutoTapPlanner::plan_payment(&req2);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.highlighted_source_ids, vec!["wastes-1"]);
}

#[test]
fn x_cost_scales_with_x_value() {
    let sources = vec![
        basic_land("island-1", "Island", ManaColor::U),
        basic_land("island-2", "Island", ManaColor::U),
        basic_land("island-3", "Island", ManaColor::U),
        basic_land("island-4", "Island", ManaColor::U),
    ];
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::X(1), ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    req.x_value = 3;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.highlighted_source_ids.len(), 4);
}

#[test]
fn double_x_cost_unpayable_when_short() {
    let sources = vec![
        basic_land("m-1", "Mountain", ManaColor::R),
        basic_land("m-2", "Mountain", ManaColor::R),
        basic_land("m-3", "Mountain", ManaColor::R),
    ];
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::X(2), ManaSymbol::Colored(ManaColor::R)]),
        sources,
    );
    req.x_value = 2; // Needs 4 + 1 = 5 mana

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::Unpayable);
    assert_eq!(preview.unpaid_symbols.len(), 2);
}

#[test]
fn full_control_bypasses_auto_tap_with_manual_prompt() {
    let sources = vec![basic_land("island-1", "Island", ManaColor::U)];
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    req.full_control = FullControlMode::Enabled;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::ManualSelectionRequired);
    assert!(preview.highlighted_source_ids.is_empty());
    assert!(preview.planned_taps.is_empty());
    assert!(preview.manual_prompt.is_some());
    assert!(
        preview
            .warning_badges
            .contains(&WarningBadge::ManualControlRequired)
    );
}

#[test]
fn respects_user_pinned_excluded_sources() {
    let sources = vec![
        basic_land("island-a", "Island A", ManaColor::U),
        basic_land("island-b", "Island B", ManaColor::U),
    ];
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    req.excluded_sources.insert("island-a".to_string());

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert_eq!(preview.highlighted_source_ids, vec!["island-b"]);
}

#[test]
fn respects_priority_override() {
    let sources = vec![
        basic_land("plains-1", "Plains", ManaColor::W).with_priority_override(-2),
        ManaSource::new("dual-1", "Tap Me First", vec![ManaColor::W, ManaColor::U])
            .with_priority_override(5),
    ];
    let req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), sources);
    let preview = AutoTapPlanner::plan_payment(&req);

    assert_eq!(preview.highlighted_source_ids, vec!["dual-1"]);
}

#[test]
fn hand_demand_preserves_unique_color_fixer() {
    let hand_spells = vec![ManaCost::new(vec![
        ManaSymbol::Colored(ManaColor::G),
        ManaSymbol::Colored(ManaColor::G),
    ])];
    let demand = HandDemand::from_costs(&hand_spells);

    let sources = vec![
        basic_land("forest-1", "Forest", ManaColor::G),
        basic_land("plains-1", "Plains", ManaColor::W),
    ];
    let mut req = PlanningRequest::new(ManaCost::new(vec![ManaSymbol::Generic(1)]), sources);
    req.hand_color_demand = demand;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.highlighted_source_ids, vec!["plains-1"]);
    assert!(preview.colors_left_open.contains(&ManaColor::G));
}

#[test]
fn emits_low_life_warning_when_remaining_life_at_or_below_threshold() {
    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Phyrexian(ManaColor::B)]),
        Vec::new(),
    );
    req.available_life = 6;

    let preview = AutoTapPlanner::plan_payment(&req);
    assert_eq!(preview.status, PaymentStatus::AutoPlanned);
    assert!(
        preview
            .warning_badges
            .iter()
            .any(|b| matches!(b, WarningBadge::LowLifeWarning { remaining_life: 4 }))
    );
}

#[test]
fn undo_snapshot_restores_previous_state() {
    let sources = vec![
        basic_land("island-1", "Island", ManaColor::U),
        basic_land("island-2", "Island", ManaColor::U).with_tapped(),
    ];
    let mut floating = ManaPool::empty();
    floating.add(ManaColor::W, 1);

    let mut req = PlanningRequest::new(
        ManaCost::new(vec![ManaSymbol::Colored(ManaColor::U)]),
        sources,
    );
    req.floating = floating;
    req.available_life = 17;

    let preview = AutoTapPlanner::plan_payment(&req);
    let (restored_pool, restored_untapped, restored_life) = preview.undo_snapshot.restore();

    assert_eq!(restored_pool, floating);
    assert_eq!(restored_untapped, vec!["island-1"]);
    assert_eq!(restored_life, 17);
    assert_eq!(preview.undo_snapshot.tapped_source_ids, vec!["island-1"]);
}

#[test]
fn json_round_trip_and_digest_verification() {
    let sources = vec![
        basic_land("island-1", "Island", ManaColor::U),
        ManaSource::new("pain-1", "Shivan Reef", vec![ManaColor::U, ManaColor::R])
            .with_life_cost(1),
    ];
    let req = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Colored(ManaColor::U),
            ManaSymbol::Phyrexian(ManaColor::B),
        ]),
        sources,
    );
    let preview = AutoTapPlanner::plan_payment(&req);
    let json = preview.to_json().expect("serialize preview");
    let decoded = TapPreview::from_json(&json).expect("deserialize preview");

    assert_eq!(decoded, preview);
    assert_eq!(
        decoded.compute_digest().expect("digest"),
        decoded.digest_fnv1a64
    );
    assert_ne!(decoded.digest_fnv1a64, 0);
}

#[test]
fn deterministic_regardless_of_source_order() {
    let a = vec![
        basic_land("plains-b", "Plains B", ManaColor::W),
        basic_land("plains-a", "Plains A", ManaColor::W),
        ManaSource::new("dual-wu", "Dual", vec![ManaColor::W, ManaColor::U]),
    ];
    let mut b = a.clone();
    b.reverse();

    let cost = ManaCost::new(vec![ManaSymbol::Generic(1)]);
    let p1 = AutoTapPlanner::plan_payment(&PlanningRequest::new(cost.clone(), a));
    let p2 = AutoTapPlanner::plan_payment(&PlanningRequest::new(cost, b));

    assert_eq!(p1.highlighted_source_ids, vec!["plains-a"]);
    assert_eq!(p1, p2);
    assert_eq!(p1.digest_fnv1a64, p2.digest_fnv1a64);
}

#[test]
fn showcase_builds_valid_previews_and_json() {
    let showcase = showcase_mana_autotapper();
    assert_eq!(
        showcase.basic_vs_utility_preview.status,
        PaymentStatus::AutoPlanned
    );
    assert_eq!(
        showcase.hybrid_phyrexian_preview.status,
        PaymentStatus::AutoPlanned
    );
    assert_eq!(showcase.hybrid_phyrexian_preview.phyrexian_life_paid, 2);

    let json = showcase_mana_autotapper_json().expect("showcase json");
    assert!(json.contains("Plains"));
    assert!(json.contains("basic_vs_utility_preview"));
}
