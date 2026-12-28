//! Targeted QA regression tests for Prompt Pack v2 schema bounds, clean-room
//! tamper rejection, Commercial IP/licensing metadata checks, and deterministic digests.
#![forbid(unsafe_code)]

use ef_asset_prompt_forge::{
    BuildDistributionMode, COMMERCIAL_NARRATOR_FALLBACK_UUID, PACK_V2_AUDIO_BRIEF_COUNT,
    PACK_V2_HAIR_COUNT, PACK_V2_ID, PACK_V2_INTAGLIO_COUNT, PACK_V2_SCHEMA_VERSION,
    PACK_V2_TOTAL_COUNT, PACK_V2_UI_PLATE_COUNT, ParityAssetClass, PlaceholderParityRecord,
    audit_commercial_replacement_parity, build_commercial_replacement_pack, build_prompt_pack_v2,
    render_prompt_pack_v2_json, render_prompt_pack_v2_markdown, starter_lifecycle_registry,
    validate_prompt_pack_v2, verify_commercial_replacement_pack,
};

#[test]
fn prompt_pack_v2_schema_counts_ascii_and_digests_are_deterministic() {
    let pack_a = build_prompt_pack_v2().expect("build v2 pack a");
    let pack_b = build_prompt_pack_v2().expect("build v2 pack b");
    assert_eq!(pack_a, pack_b);
    assert_eq!(pack_a.pack_id, PACK_V2_ID);
    assert_eq!(pack_a.schema_version, PACK_V2_SCHEMA_VERSION);
    assert_eq!(pack_a.hair_groom_prompts.len(), PACK_V2_HAIR_COUNT);
    assert_eq!(pack_a.intaglio_relief_prompts.len(), PACK_V2_INTAGLIO_COUNT);
    assert_eq!(
        pack_a.kinetic_ui_plate_prompts.len(),
        PACK_V2_UI_PLATE_COUNT
    );
    assert_eq!(pack_a.audio_sfx_briefs.len(), PACK_V2_AUDIO_BRIEF_COUNT);

    let report = validate_prompt_pack_v2(&pack_a);
    assert!(report.passed, "violations: {:?}", report.violations);
    assert_eq!(report.total_items, PACK_V2_TOTAL_COUNT);

    let json_a = render_prompt_pack_v2_json(&pack_a).expect("render json a");
    let json_b = render_prompt_pack_v2_json(&pack_b).expect("render json b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());

    let md = render_prompt_pack_v2_markdown(&pack_a);
    assert!(md.is_ascii());
    assert!(md.contains(PACK_V2_ID));
}

#[test]
fn prompt_pack_v2_rejects_tampered_schema_digest_and_spoiler_tokens() {
    let mut bad_schema = build_prompt_pack_v2().expect("build v2 pack");
    bad_schema.schema_version = 999;
    let rep_schema = validate_prompt_pack_v2(&bad_schema);
    assert!(!rep_schema.passed);

    let mut bad_digest = build_prompt_pack_v2().expect("build v2 pack");
    bad_digest.sha256_digest = "0".repeat(64);
    let rep_digest = validate_prompt_pack_v2(&bad_digest);
    assert!(!rep_digest.passed);

    let mut bad_id = build_prompt_pack_v2().expect("build v2 pack");
    bad_id.hair_groom_prompts[0].id = String::new();
    let rep_id = validate_prompt_pack_v2(&bad_id);
    assert!(!rep_id.passed);

    let mut bad_spoiler = build_prompt_pack_v2().expect("build v2 pack");
    bad_spoiler.audio_sfx_briefs[0].title = format!("Early cue referencing {}{}", "ni", "hilux");
    let rep_spoiler = validate_prompt_pack_v2(&bad_spoiler);
    assert!(!rep_spoiler.passed);
}

#[test]
fn commercial_replacement_pack_and_parity_audit_pass_clean_room_gates() {
    let pack = build_commercial_replacement_pack();
    verify_commercial_replacement_pack(&pack).expect("commercial pack valid");
    assert!(!COMMERCIAL_NARRATOR_FALLBACK_UUID.is_empty());

    let registry = starter_lifecycle_registry().expect("starter lifecycle registry");
    let commercial_eval = registry.evaluate_release_gate(BuildDistributionMode::Commercial);
    assert!(!commercial_eval.allowed);

    let blocked_records = vec![PlaceholderParityRecord {
        asset_id: "art.card.sample".to_owned(),
        asset_class: ParityAssetClass::Art2D,
        is_placeholder: true,
        replacement_prompt: Some("Original clean-room astral relic illustration.".to_owned()),
        non_commercial_only: true,
    }];
    assert!(matches!(
        audit_commercial_replacement_parity(&blocked_records),
        Err(ef_asset_prompt_forge::CommercialParityError::NonCommercialOnlyRemaining { .. })
    ));

    let records = vec![
        PlaceholderParityRecord {
            asset_id: "art.card.sample".to_owned(),
            asset_class: ParityAssetClass::Art2D,
            is_placeholder: true,
            replacement_prompt: Some("Original clean-room astral relic illustration.".to_owned()),
            non_commercial_only: false,
        },
        PlaceholderParityRecord {
            asset_id: "music.theme.sample".to_owned(),
            asset_class: ParityAssetClass::MusicStem,
            is_placeholder: false,
            replacement_prompt: None,
            non_commercial_only: false,
        },
    ];
    let audit = audit_commercial_replacement_parity(&records).expect("parity audit");
    assert_eq!(audit.total_assets, 2);
    assert_eq!(audit.total_placeholders, 1);
    assert_eq!(audit.covered_placeholders, 1);
    assert_eq!(audit.overall_coverage_bps, 10_000);
}
