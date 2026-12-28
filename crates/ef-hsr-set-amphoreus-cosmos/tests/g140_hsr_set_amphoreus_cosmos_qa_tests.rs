#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_design_workbench::{
    DesignPack, SpoilerPolicy, lint_design_pack_text, merge_design_packs, validate_merged_packs,
};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, builtin_ruleset, default_extended_catalog,
    validate_deck_against_ruleset,
};
use ef_hsr_set_amphoreus_cosmos::{
    AMPHOREUS_PRECON_ID, AMPHOREUS_SET_CODE, COSMIC_PATHS_PRECON_ID, COSMIC_PATHS_SET_CODE,
    GOVERNED_SET_CODES, MAX_SET_SIZE, MIN_SET_SIZE, RarityDistribution, SetCollectorBoundError,
    SetRarityTier, amphoreus_flamechase_pack, cosmic_paths_pack, export_precons_moxfield,
    export_precons_mtga, showcase_amphoreus_cosmos_sets, showcase_amphoreus_cosmos_sets_json,
    validate_collector_number_in_bounds_pure, validate_rarity_distribution_pure,
    validate_sequential_collector_numbers_pure, validate_set_rarity_summary_pure,
};

#[test]
fn collector_bounds_rarity_conservation_and_card_uniqueness() {
    assert_eq!(
        GOVERNED_SET_CODES,
        [AMPHOREUS_SET_CODE, COSMIC_PATHS_SET_CODE]
    );
    const {
        assert!(MIN_SET_SIZE >= 1);
        assert!(MIN_SET_SIZE < MAX_SET_SIZE);
    }

    assert_eq!(SetRarityTier::from_rank(0), Some(SetRarityTier::Common));
    assert_eq!(SetRarityTier::from_rank(1), Some(SetRarityTier::Uncommon));
    assert_eq!(SetRarityTier::from_rank(2), Some(SetRarityTier::Rare));
    assert_eq!(SetRarityTier::from_rank(3), Some(SetRarityTier::Mythic));
    assert_eq!(SetRarityTier::from_rank(4), None);

    assert_eq!(
        validate_collector_number_in_bounds_pure(0, 28),
        Err(SetCollectorBoundError::CollectorNumberOutOfRange {
            collector_number: 0,
            set_size: 28,
        })
    );
    assert_eq!(
        validate_collector_number_in_bounds_pure(29, 28),
        Err(SetCollectorBoundError::CollectorNumberOutOfRange {
            collector_number: 29,
            set_size: 28,
        })
    );
    assert_eq!(
        validate_collector_number_in_bounds_pure(1, 0),
        Err(SetCollectorBoundError::InvalidSetSize { set_size: 0 })
    );
    assert_eq!(
        validate_collector_number_in_bounds_pure(1, MAX_SET_SIZE + 1),
        Err(SetCollectorBoundError::InvalidSetSize {
            set_size: MAX_SET_SIZE + 1,
        })
    );

    assert_eq!(
        validate_sequential_collector_numbers_pure(&[2, 3, 1], 3),
        Ok(3)
    );
    assert_eq!(
        validate_sequential_collector_numbers_pure(&[1, 3], 3),
        Err(SetCollectorBoundError::MissingCollectorNumber { expected_number: 2 })
    );
    assert_eq!(
        validate_sequential_collector_numbers_pure(&[1, 1, 2], 3),
        Err(SetCollectorBoundError::DuplicateCollectorNumber {
            collector_number: 1,
        })
    );

    let dist = RarityDistribution {
        common: 8,
        uncommon: 8,
        rare: 8,
        mythic: 4,
    };
    assert_eq!(validate_rarity_distribution_pure(dist, 28), Ok(28));
    assert_eq!(validate_set_rarity_summary_pure(dist, 28), Ok(28));
    assert_eq!(
        validate_rarity_distribution_pure(dist, 27),
        Err(SetCollectorBoundError::RarityCountMismatch {
            expected_total: 27,
            actual_total: 28,
        })
    );
    assert_eq!(
        validate_rarity_distribution_pure(
            RarityDistribution {
                common: u32::MAX,
                uncommon: 1,
                rare: 0,
                mythic: 0,
            },
            1
        ),
        Err(SetCollectorBoundError::RarityCountOverflow)
    );

    for (pack, expected_code) in [
        (amphoreus_flamechase_pack(), AMPHOREUS_SET_CODE),
        (cosmic_paths_pack(), COSMIC_PATHS_SET_CODE),
    ] {
        assert_eq!(pack.header.set_code, expected_code);
        assert_eq!(pack.cards.len(), 28);
        let size = u32::try_from(pack.cards.len()).expect("pack size fits u32");
        let seq: Vec<u32> = (1..=size).collect();
        assert_eq!(
            validate_sequential_collector_numbers_pure(&seq, size),
            Ok(size)
        );

        let names: BTreeSet<&str> = pack.cards.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names.len(), pack.cards.len());
        let ids: BTreeSet<&str> = pack.cards.iter().map(|c| c.card_id.as_str()).collect();
        assert_eq!(ids.len(), pack.cards.len());
        assert!(pack.cards.iter().all(|c| c.name.is_ascii()));
    }
}

#[test]
fn spoiler_firewall_blocks_gated_tokens_and_mechanics_ci_hold() {
    let restricted_token = ["ni", "hilux"].concat();
    let policy = SpoilerPolicy::default();
    let amp = amphoreus_flamechase_pack();
    let cos = cosmic_paths_pack();

    for pack in [&amp, &cos] {
        let json = pack.to_json_pretty().expect("serialize pack");
        assert!(!json.to_ascii_lowercase().contains(&restricted_token));
        let lint_issues = lint_design_pack_text(pack, &policy);
        assert!(
            lint_issues.is_empty(),
            "unexpected spoiler issues in {}: {:?}",
            pack.header.set_code,
            lint_issues
        );
    }

    let base_catalog = default_extended_catalog();
    let merged_report = validate_merged_packs(&[amp.clone(), cos.clone()], &base_catalog, &policy);
    assert!(
        merged_report.is_valid,
        "merged pack validation failed: {:?}",
        merged_report.issues
    );
    assert_eq!(merged_report.precon_reports.len(), 2);
    for precon_report in &merged_report.precon_reports {
        assert!(
            precon_report.is_legal,
            "precon report illegal: {:?}",
            precon_report
        );
    }

    let merged = merge_design_packs(&[amp.clone(), cos.clone()], &policy)
        .expect("AMP and COS merge cleanly");
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    for pack in [&amp, &cos] {
        let deck = pack.precons[0].to_deck_list();
        let legality = validate_deck_against_ruleset(&deck, &ruleset, &merged.catalog_snapshot);
        assert!(
            legality.is_legal,
            "precon {} failed Commander legality: deck={:?} card={:?}",
            pack.precons[0].precon_id, legality.deck_issues, legality.card_issues
        );
    }
}

#[test]
fn showcase_exports_and_pack_json_are_deterministic_and_roundtrip() {
    let a = showcase_amphoreus_cosmos_sets();
    let b = showcase_amphoreus_cosmos_sets();
    assert_eq!(a, b);
    assert_eq!(a.set_codes, vec!["AMP".to_owned(), "COS".to_owned()]);
    assert_eq!(a.amphoreus_card_count, 28);
    assert_eq!(a.cosmic_paths_card_count, 28);
    assert_eq!(a.merged_card_count, 56);
    assert_eq!(a.precon_count, 2);
    assert_eq!(a.encounter_count, 2);
    assert_eq!(a.relic_count, 8);
    assert!(a.merge_valid);
    assert_eq!(a.warning_count, 0);

    let json_a = showcase_amphoreus_cosmos_sets_json();
    let json_b = showcase_amphoreus_cosmos_sets_json();
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);

    for pack in [amphoreus_flamechase_pack(), cosmic_paths_pack()] {
        let raw = pack.to_json_pretty().expect("serialize");
        let parsed = DesignPack::from_json(&raw).expect("deserialize");
        assert_eq!(parsed, pack);
        assert_eq!(parsed.to_json_pretty().expect("re-serialize"), raw);
    }

    let mtga = export_precons_mtga();
    let mox = export_precons_moxfield();
    for precon_id in [AMPHOREUS_PRECON_ID, COSMIC_PATHS_PRECON_ID] {
        let mtga_text = mtga.get(precon_id).expect("mtga export exists");
        let mox_text = mox.get(precon_id).expect("moxfield export exists");
        assert!(mtga_text.is_ascii());
        assert!(mox_text.is_ascii());
        assert!(mtga_text.contains("Commander"));
        assert!(mox_text.starts_with("COMMANDER:\n"));
    }
    assert_eq!(mtga, export_precons_mtga());
    assert_eq!(mox, export_precons_moxfield());
}
