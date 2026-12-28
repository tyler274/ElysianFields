#![forbid(unsafe_code)]
//! G141.70 QA integration tests for `ef-mtg-card-factory`.
//!
//! Covers edge-case/malformed blueprints, core primitive & exotic outlier routing,
//! binding/priority metadata invariants, `from_raw_import` multi-face assembly,
//! hash sensitivity, and spoiler-firewall checks on showcase outputs.

use std::collections::BTreeSet;

use ef_mtg_card_factory::{
    CardBlueprintInput, CardFactoryBoundsError, CoverageTier, MAX_CREATURE_STAT, MIN_CREATURE_STAT,
    ManaPipBreakdown, MechanicBindingKind, OutlierPriority, UniversalCardBatchReport,
    canonical_showcase_batch, compile_universal_card_batch, compile_universal_card_batch_showcase,
    prioritize_outliers, validate_creature_stats, validate_mana_pip_breakdown,
};
use ef_mtg_importer::{RawImportCard, RawImportFace};
use ef_mtg_oracle::CardLayout;

#[test]
fn edge_case_malformed_and_outlier_blueprints_compile_safely() {
    let batch = vec![
        CardBlueprintInput {
            card_name: "Rampart Fortification".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Artifact - Fortification".to_owned(),
            mana_cost: Some("{2}".to_owned()),
            oracle_text: "Fortified land has \"{T}: Add {C}.\"".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: vec!["Fortify".to_owned()],
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Wayfarer // Swift Journey".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Creature - Scout".to_owned(),
            mana_cost: Some("{1}{G}".to_owned()),
            oracle_text: "Draw a card.".to_owned(),
            layout: CardLayout::Adventure,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: true,
        },
        CardBlueprintInput {
            card_name: "Puppet Master".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{4}{B}{B}".to_owned()),
            oracle_text: "You control target player during that player's next turn.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Chrono Stop".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Instant".to_owned(),
            mana_cost: Some("{4}{U}{U}".to_owned()),
            oracle_text: "End the turn.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Wishing Star".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{1}{R}".to_owned()),
            oracle_text: "Choose a card you own from outside the game and reveal it.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Tavern Dice".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Artifact".to_owned(),
            mana_cost: Some("{2}".to_owned()),
            oracle_text: "Roll a d20.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Sticker Booth".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Artifact".to_owned(),
            mana_cost: Some("{1}".to_owned()),
            oracle_text: "Put a sticker on target creature.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Old Wager".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{B}".to_owned()),
            oracle_text: "Put the top card of your library into the ante zone.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: String::new(),
            set_code: String::new(),
            type_line: String::new(),
            mana_cost: None,
            oracle_text: String::new(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Malformed Walker".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Planeswalker".to_owned(),
            mana_cost: Some("{INVALID}{999}".to_owned()),
            oracle_text: "+X: Draw a card.".to_owned(),
            layout: CardLayout::Planeswalker,
            loyalty: Some("not-a-number".to_owned()),
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
    ];

    let report = compile_universal_card_batch(&batch);
    assert_eq!(report.total_cards, batch.len());
    assert_eq!(
        report.full_coverage_count + report.partial_coverage_count + report.outlier_count,
        report.total_cards
    );

    let fort = &report.specs[0];
    assert!(
        fort.bindings
            .contains(&MechanicBindingKind::AuraOrEquipment)
    );

    let adv = &report.specs[1];
    assert!(adv.bindings.contains(&MechanicBindingKind::AltCost));
    assert!(adv.bindings.contains(&MechanicBindingKind::MdfcOrTdfc));

    let blank = &report.specs[8];
    assert_eq!(blank.generated_test_name, "test_card_unnamed");
    assert_eq!(blank.coverage_tier, CoverageTier::FullExecutable);

    let malformed = &report.specs[9];
    assert!(
        malformed
            .bindings
            .contains(&MechanicBindingKind::PlaneswalkerLoyalty)
    );

    let tasks = prioritize_outliers(&report);
    let puppet_task = tasks
        .iter()
        .find(|t| t.card_name == "Puppet Master")
        .expect("puppet master task");
    assert_eq!(puppet_task.priority, OutlierPriority::P0RulesPrimitive);
    let stop_task = tasks
        .iter()
        .find(|t| t.card_name == "Chrono Stop")
        .expect("chrono stop task");
    assert_eq!(stop_task.priority, OutlierPriority::P0RulesPrimitive);
    for exotic_name in ["Wishing Star", "Tavern Dice", "Sticker Booth", "Old Wager"] {
        let task = tasks
            .iter()
            .find(|t| t.card_name == exotic_name)
            .expect("exotic task present");
        assert!(
            task.priority == OutlierPriority::P3FlavorOrEdgeCase
                || task.priority == OutlierPriority::P0RulesPrimitive
        );
    }

    let json = serde_json::to_string(&report).expect("serialize edge report");
    let decoded: UniversalCardBatchReport =
        serde_json::from_str(&json).expect("deserialize edge report");
    assert_eq!(decoded.report_hash, report.report_hash);
}

#[test]
fn metadata_invariants_multi_face_assembly_and_hash_sensitivity() {
    let mut labels = BTreeSet::new();
    for kind in MechanicBindingKind::ALL {
        let label = kind.as_str();
        assert!(label.is_ascii() && !label.is_empty());
        assert!(labels.insert(label), "duplicate binding label {label}");
        assert!(kind.primary_cr_citation().starts_with("CR "));
        assert!(kind.suggested_crate().starts_with("ef-mtg-"));
    }

    let priorities = [
        OutlierPriority::P0RulesPrimitive,
        OutlierPriority::P1ReplacementOrLayer,
        OutlierPriority::P2SubgameOrRecursive,
        OutlierPriority::P3FlavorOrEdgeCase,
    ];
    let mut prio_labels = BTreeSet::new();
    for pair in priorities.windows(2) {
        assert!(pair[0] < pair[1]);
    }
    for prio in priorities {
        assert!(prio.as_str().is_ascii());
        assert!(prio_labels.insert(prio.as_str()));
    }

    // Multi-face raw import skips blank face oracle text and preserves keywords/back-face flag.
    let raw = RawImportCard {
        name: "Mirror Front // Mirror Back".to_owned(),
        set_code: "MDF".to_owned(),
        collector_number: "010".to_owned(),
        layout: CardLayout::ModalDfc,
        color_identity: vec!["U".to_owned()],
        keywords: vec!["Flying".to_owned()],
        faces: vec![
            RawImportFace {
                name: "Mirror Front".to_owned(),
                mana_cost: Some("{1}{U}".to_owned()),
                type_line: "Creature".to_owned(),
                oracle_text: "   ".to_owned(),
                power: Some("2".to_owned()),
                toughness: Some("2".to_owned()),
                loyalty: None,
                defense: None,
                keywords: vec!["Flying".to_owned()],
                color_identity: vec!["U".to_owned()],
            },
            RawImportFace {
                name: "Mirror Back".to_owned(),
                mana_cost: None,
                type_line: "Land".to_owned(),
                oracle_text: "{T}: Add {U}.".to_owned(),
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                keywords: vec!["Tap".to_owned()],
                color_identity: vec!["U".to_owned()],
            },
        ],
    };
    let bp = CardBlueprintInput::from_raw_import(&raw);
    assert!(bp.has_back_face);
    assert_eq!(bp.oracle_text, "{T}: Add {U}.");
    assert_eq!(bp.keywords, vec!["Flying".to_owned(), "Tap".to_owned()]);

    let base_report = compile_universal_card_batch(std::slice::from_ref(&bp));
    let mut renamed = bp.clone();
    renamed.card_name = "Mirror Front // Renamed Back".to_owned();
    let renamed_report = compile_universal_card_batch(&[renamed]);
    assert_ne!(base_report.report_hash, renamed_report.report_hash);

    let mut re_set = bp;
    re_set.set_code = "ALT".to_owned();
    let re_set_report = compile_universal_card_batch(&[re_set]);
    assert_ne!(base_report.report_hash, re_set_report.report_hash);
}

#[test]
fn showcase_spoiler_firewall_and_remaining_bounds_errors() {
    let showcase = canonical_showcase_batch();
    let report = compile_universal_card_batch_showcase();
    let gated = concat!("nihi", "lux");

    for card in &showcase {
        assert!(!card.card_name.to_ascii_lowercase().contains(gated));
        assert!(!card.set_code.to_ascii_lowercase().contains(gated));
        assert!(!card.oracle_text.to_ascii_lowercase().contains(gated));
    }
    let json = serde_json::to_string(&report).expect("serialize showcase report");
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
    assert!(!json.to_ascii_lowercase().contains(gated));

    // Remaining error variant coverage on mana pip mismatch and creature stat bounds.
    let pips = ManaPipBreakdown {
        white: 2,
        blue: 1,
        ..ManaPipBreakdown::default()
    };
    assert_eq!(
        validate_mana_pip_breakdown(pips, 4),
        Err(CardFactoryBoundsError::ManaValueMismatch {
            expected: 4,
            computed: 3,
        })
    );
    assert_eq!(
        validate_creature_stats(MAX_CREATURE_STAT + 1, MIN_CREATURE_STAT),
        Err(CardFactoryBoundsError::StatOutOfBounds {
            power: MAX_CREATURE_STAT + 1,
            toughness: MIN_CREATURE_STAT,
        })
    );
}
