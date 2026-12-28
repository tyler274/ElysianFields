#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_hsr_planar_expansion::{
    ExpansionBalanceSummary, ExpansionCardMetadata, ExpansionSetCode, analyze_expansion_balance,
    build_expansion_metadata, build_hsr_planar_expansion, cards_for_set,
    run_hsr_planar_expansion_showcase, validate_expansion_against_base,
};

fn spoiler_needle() -> String {
    ["ni", "hi", "lux"].concat()
}

#[test]
fn planar_expansion_metadata_covers_all_60_cards_with_valid_mv_ci_and_archetypes() {
    let cards = build_hsr_planar_expansion();
    let meta = build_expansion_metadata(&cards);
    assert_eq!(meta.len(), 60);

    for card in &cards {
        assert!(card.mana_value() <= 7, "{} MV too high", card.card_id);
        let ci = card.color_identity_code();
        assert!(
            ci == "C" || ci.chars().all(|c| "WUBRG".contains(c)),
            "invalid color identity {ci} for {}",
            card.card_id
        );
        // Ensure color identity string is strictly canonical WUBRG order with no dupes.
        let canonical_order: Vec<usize> = ci.chars().filter_map(|c| "WUBRG".find(c)).collect();
        if ci != "C" {
            for pair in canonical_order.windows(2) {
                assert!(
                    pair[0] < pair[1],
                    "non-canonical WUBRG order {ci} for {}",
                    card.card_id
                );
            }
        }
        let tags = card.archetype_tags();
        assert!(
            !tags.is_empty(),
            "missing archetype tags for {}",
            card.card_id
        );
        assert!(
            tags.iter().any(|t| t.starts_with("path:")),
            "missing path:* tag for {}",
            card.card_id
        );
    }

    // Spot-check Commander eligibility against CR 903.3.
    let by_id: std::collections::BTreeMap<&str, &ExpansionCardMetadata> =
        meta.iter().map(|m| (m.card_id.as_str(), m)).collect();
    assert!(by_id["blb-001"].commander_eligible); // Seele (Legendary Creature)
    assert!(!by_id["blb-014"].commander_eligible); // Chronicle of the Sealed Gate (Saga)
    assert!(!by_id["aec-006"].commander_eligible); // PW without "can be your commander"
    assert!(by_id["aec-015"].commander_eligible); // Aha (Legendary Creature)
}

#[test]
fn planar_expansion_color_pie_and_mv_curve_meet_balance_bounds() {
    let cards = build_hsr_planar_expansion();
    let summary = analyze_expansion_balance(&cards);

    assert_eq!(summary.total_cards, 60);
    assert!(summary.all_ascii);
    assert_eq!(summary.set_counts.len(), 4);
    for code in ["AEC", "AMC", "BLB", "XZA"] {
        assert_eq!(summary.set_counts.get(code).copied(), Some(15));
    }

    assert!(
        (250..=450).contains(&summary.avg_mana_value_x100),
        "avg MV {} (x100) outside 2.50..=4.50",
        summary.avg_mana_value_x100
    );

    for color in ["W", "U", "B", "R", "G"] {
        let count = summary.color_counts.get(color).copied().unwrap_or(0);
        let bps = summary.color_shares_bps.get(color).copied().unwrap_or(0);
        assert!(count > 0, "missing color {color}");
        assert!(
            (1_000..=3_500).contains(&bps),
            "color {color} share {bps} bps outside 10%..=35%"
        );
    }

    assert!(
        summary.ramp_count >= 5,
        "ramp count too low: {}",
        summary.ramp_count
    );
    assert!(
        summary.removal_count >= 5,
        "removal count too low: {}",
        summary.removal_count
    );
    assert!(
        summary.draw_scry_count >= 10,
        "draw/scry count too low: {}",
        summary.draw_scry_count
    );
    assert!(
        summary.commander_eligible_count >= 25,
        "commander pool too small: {}",
        summary.commander_eligible_count
    );

    for set in ExpansionSetCode::ALL {
        let per_set = analyze_expansion_balance(&cards_for_set(set));
        assert_eq!(per_set.total_cards, 15);
        assert!(per_set.all_ascii);
        assert!(
            per_set.mana_curve.len() >= 3,
            "set {} lacks curve spread: {:?}",
            set.as_code(),
            per_set.mana_curve
        );
    }
}

#[test]
fn planar_expansion_zero_duplicate_slots_ascii_and_zero_spoiler_leaks() {
    let cards = build_hsr_planar_expansion();
    let needle = spoiler_needle();
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();

    for card in &cards {
        assert!(ids.insert(card.card_id.as_str()));
        assert!(names.insert(card.name.as_str()));
        for field in [
            card.card_id.as_str(),
            card.name.as_str(),
            card.mana_cost.as_str(),
            card.type_line.as_str(),
            card.path_tag.as_str(),
            card.rules_text.as_str(),
        ] {
            assert!(field.is_ascii(), "non-ASCII in {}: {field:?}", card.card_id);
            assert!(
                !field.to_ascii_lowercase().contains(&needle),
                "spoiler leak in {}: {field:?}",
                card.card_id
            );
        }
    }

    let audit = validate_expansion_against_base(&cards, 4).expect("audit valid");
    assert_eq!(audit.duplicate_id_count, 0);
    assert_eq!(audit.combined_unique_card_count, 416);
    assert!(audit.spoiler_firewall_clean);
}

#[test]
fn planar_expansion_balance_summary_and_metadata_are_deterministic_and_ascii_json() {
    let cards = build_hsr_planar_expansion();
    let meta_a = build_expansion_metadata(&cards);
    let meta_b = build_expansion_metadata(&cards);
    assert_eq!(meta_a, meta_b);

    let sum_a: ExpansionBalanceSummary = analyze_expansion_balance(&cards);
    let sum_b: ExpansionBalanceSummary = analyze_expansion_balance(&cards);
    assert_eq!(sum_a, sum_b);
    assert_eq!(sum_a.determinism_hash, sum_b.determinism_hash);
    assert_ne!(sum_a.determinism_hash, 0);

    let sum_json = serde_json::to_string_pretty(&sum_a).expect("serialize summary");
    assert!(sum_json.is_ascii());
    assert!(!sum_json.to_ascii_lowercase().contains(&spoiler_needle()));
    let round_trip: ExpansionBalanceSummary =
        serde_json::from_str(&sum_json).expect("deserialize summary");
    assert_eq!(round_trip, sum_a);

    let showcase = run_hsr_planar_expansion_showcase();
    assert_ne!(showcase.catalog_hash, 0);
}
