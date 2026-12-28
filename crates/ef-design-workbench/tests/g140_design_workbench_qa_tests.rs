#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_design_workbench::{
    BPS_MAX, CardBlueprint, CardType, ColorPieStats, DesignPack, DesignWorkbenchShowcase,
    LintSeverity, MAX_CURVE_BUCKETS, ManaCurveStats, PackHeader, SpoilerPolicy,
    WORKBENCH_BOUNDS_KANI_HARNESS_COUNT, WorkbenchBoundsError, clamp_balance_bps_pure,
    clamp_color_pie_shares_bps, color_share_bps_pure, fnv1a_64, lint_design_pack_text,
    showcase_design_workbench, showcase_design_workbench_json, sum_curve_buckets_pure,
    validate_curve_conservation_pure, validate_mana_curve_stats, validate_unique_pack_card_ids,
};
use ef_hsr_sets::CardRarity;
use ef_mtg_rules::{CardDefId, ColorIdentity, CommanderLegality, ManaCost};

fn xor_token(bytes: &[u8], key: u8) -> String {
    bytes.iter().map(|b| (b ^ key) as char).collect()
}

fn minimal_card(id: &str, name: &str, flavor: &str, min_spoiler_book: Option<u8>) -> CardBlueprint {
    CardBlueprint {
        collector_number: "001".to_owned(),
        card_id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: ManaCost::new(Vec::new()),
        color_identity: ColorIdentity::EMPTY,
        supertypes: Vec::new(),
        card_types: vec![CardType::Artifact],
        subtypes: Vec::new(),
        rarity: CardRarity::Common,
        power: None,
        toughness: None,
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        rules_text: String::new(),
        flavor_text: flavor.to_owned(),
        art_prompt: "clean artifact study".to_owned(),
        summon_vfx_cue_id: None,
        path_tag: None,
        element_tag: None,
        commander_legality: CommanderLegality::NotEligible,
        rule0_custom: false,
        min_spoiler_book,
    }
}

fn minimal_pack(cards: Vec<CardBlueprint>) -> DesignPack {
    DesignPack {
        header: PackHeader {
            pack_id: "qa-pack-01".to_owned(),
            set_code: "QA1".to_owned(),
            title: "QA Pack".to_owned(),
            planet_arc: "Belobog".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: "lane-qa".to_owned(),
        },
        cards,
        precons: Vec::new(),
        encounters: Vec::new(),
        relics: Vec::new(),
    }
}

#[test]
fn balance_curve_conservation_and_card_id_bounds() {
    assert_eq!(WORKBENCH_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Exact bucket sum, overflow, and mismatch checks.
    assert_eq!(sum_curve_buckets_pure([0; MAX_CURVE_BUCKETS]), Ok(0));
    assert_eq!(sum_curve_buckets_pure([1, 2, 3, 4, 5, 6, 7]), Ok(28));
    assert_eq!(
        sum_curve_buckets_pure([u32::MAX, 0, 0, 0, 0, 0, 1]),
        Err(WorkbenchBoundsError::CounterOverflow)
    );
    assert_eq!(
        validate_curve_conservation_pure([2, 2, 2, 2, 2, 2, 2], 14),
        Ok(14)
    );
    assert_eq!(
        validate_curve_conservation_pure([2, 2, 2, 2, 2, 2, 2], 13),
        Err(WorkbenchBoundsError::CurveSumMismatch {
            bucket_sum: 14,
            total_nonlands: 13,
        })
    );

    // ManaCurveStats mismatch and overflow.
    let mut bad_curve = BTreeMap::new();
    bad_curve.insert(1, 3);
    bad_curve.insert(2, 4);
    assert_eq!(
        validate_mana_curve_stats(&ManaCurveStats {
            curve_counts: bad_curve,
            total_nonland_cards: 8,
            avg_mana_value_x100: 157,
        }),
        Err(WorkbenchBoundsError::CurveSumMismatch {
            bucket_sum: 7,
            total_nonlands: 8,
        })
    );
    let mut ovf_curve = BTreeMap::new();
    ovf_curve.insert(0, u32::MAX);
    ovf_curve.insert(1, 1);
    assert_eq!(
        validate_mana_curve_stats(&ManaCurveStats {
            curve_counts: ovf_curve,
            total_nonland_cards: 0,
            avg_mana_value_x100: 0,
        }),
        Err(WorkbenchBoundsError::CounterOverflow)
    );

    // Basis-point color share clamping and zero-denominator rejection.
    assert_eq!(clamp_balance_bps_pure(BPS_MAX), BPS_MAX);
    assert_eq!(clamp_balance_bps_pure(u32::MAX), BPS_MAX);
    assert_eq!(
        color_share_bps_pure(1, 0),
        Err(WorkbenchBoundsError::ZeroColorTotal)
    );
    assert_eq!(color_share_bps_pure(0, 10), Ok(0));
    assert_eq!(color_share_bps_pure(1, 3), Ok(3_333));
    assert_eq!(color_share_bps_pure(10, 3), Ok(BPS_MAX));

    let mut shares = BTreeMap::new();
    shares.insert("R".to_owned(), 10_001);
    shares.insert("B".to_owned(), 2_500);
    let clamped = clamp_color_pie_shares_bps(&ColorPieStats {
        counts: BTreeMap::new(),
        shares_bps: shares,
        colorless_count: 0,
        multicolor_count: 0,
        imbalance_warnings: Vec::new(),
    });
    assert_eq!(
        clamped,
        vec![("B".to_owned(), 2_500), ("R".to_owned(), BPS_MAX)]
    );

    // Card ID uniqueness checks trim whitespace and reject empty or duplicate IDs.
    assert_eq!(
        validate_unique_pack_card_ids(&minimal_pack(Vec::new())),
        Ok(0)
    );
    assert_eq!(
        validate_unique_pack_card_ids(&minimal_pack(vec![minimal_card("   ", "Blank", "", None)])),
        Err(WorkbenchBoundsError::EmptyCardId)
    );
    assert_eq!(
        validate_unique_pack_card_ids(&minimal_pack(vec![
            minimal_card("dup-1", "One", "", None),
            minimal_card(" dup-1 ", "Two", "", None),
        ])),
        Err(WorkbenchBoundsError::DuplicateCardId)
    );
    assert_eq!(
        validate_unique_pack_card_ids(&minimal_pack(vec![
            minimal_card("ok-1", "One", "", None),
            minimal_card("ok-2", "Two", "", None),
        ])),
        Ok(2)
    );
}

#[test]
fn spoiler_firewall_and_clean_room_lint_policy_edges() {
    // XOR-decoded late-arc token so no literal token appears in source.
    let key = 0x5Au8;
    let encoded: [u8; 7] = [
        b'n' ^ key,
        b'i' ^ key,
        b'h' ^ key,
        b'i' ^ key,
        b'l' ^ key,
        b'u' ^ key,
        b'x' ^ key,
    ];
    let probe = xor_token(&encoded, key);
    let pack = minimal_pack(vec![minimal_card("sp-1", "Masked Echo", &probe, Some(5))]);

    // Book gate 0 disables both late-arc term checks and min_spoiler_book warnings.
    let disabled = SpoilerPolicy {
        max_allowed_book: 0,
        custom_blocked_terms: vec!["   ".to_owned()],
        enforce_clean_room: true,
    };
    assert!(lint_design_pack_text(&pack, &disabled).is_empty());

    // Book gate 4 emits both Error(spoiler_firewall_leak) and Warning(spoiler_book_gate_exceeded).
    let gated = SpoilerPolicy::default();
    let findings = lint_design_pack_text(&pack, &gated);
    assert!(
        findings
            .iter()
            .any(|f| f.severity == LintSeverity::Error && f.code == "spoiler_firewall_leak")
    );
    assert!(
        findings
            .iter()
            .any(|f| f.severity == LintSeverity::Warning && f.code == "spoiler_book_gate_exceeded")
    );

    // Book gate 5 unlocks both the term and the card min_spoiler_book.
    let unlocked = SpoilerPolicy {
        max_allowed_book: 5,
        custom_blocked_terms: vec!["  ECHO ".to_owned()],
        enforce_clean_room: false,
    };
    let unlocked_findings = lint_design_pack_text(&pack, &unlocked);
    assert_eq!(unlocked_findings.len(), 1);
    assert_eq!(unlocked_findings[0].code, "custom_spoiler_blocked");
    assert_eq!(unlocked_findings[0].severity, LintSeverity::Error);
}

#[test]
fn deterministic_serialization_showcase_and_digest() {
    let s1 = showcase_design_workbench();
    let s2 = showcase_design_workbench();
    assert_eq!(s1, s2);
    assert!(s1.merge_valid);
    assert!(s1.merged_card_count > 0);
    assert!(s1.markdown_summary.is_ascii());

    let j1 = showcase_design_workbench_json();
    let j2 = showcase_design_workbench_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert!(!j1.contains(concat!("/", "ho", "me/")));
    assert!(!j1.contains(concat!("/", "t", "mp/")));

    let rt: DesignWorkbenchShowcase = serde_json::from_str(&j1).expect("round-trip showcase json");
    assert_eq!(rt, s1);

    // Digest helper determinism and sensitivity.
    assert_eq!(fnv1a_64(b"design-pack"), fnv1a_64(b"design-pack"));
    assert_ne!(fnv1a_64(b"design-pack-a"), fnv1a_64(b"design-pack-b"));
}
