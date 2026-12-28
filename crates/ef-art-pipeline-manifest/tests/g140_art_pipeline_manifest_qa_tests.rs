#![forbid(unsafe_code)]

//! Integration QA covering Git-LFS SHA-256 content-addressed manifest schema
//! validation, duplicate-digest deduplication, Dev vs fail-closed Commercial
//! prompt/replacement parity gating, locked narrator fallback enforcement, and
//! deterministic canonical manifest serialization.

use ef_art_pipeline_manifest::{
    AssetSlotKind, CURRENT_MANIFEST_SCHEMA_VERSION, DEFAULT_MANIFEST_BYTE_BUDGET,
    DistributionProfile, LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID, LfsAssetEntry, LfsManifestV1,
    LicenseTier, MAX_MANIFEST_SLOT_CAP, MIN_MANIFEST_SCHEMA_VERSION, MIN_MANIFEST_SLOT_CAP,
    ManifestBoundError, ManifestBoundSpec, ManifestSlotEntry, ReplacementAction,
    checked_accumulate_manifest_bytes_pure, clamp_manifest_slot_cap_pure,
    evaluate_distribution_gate, format_lfs_pointer, is_supported_manifest_schema_version_pure,
    is_valid_sha256_hex, is_valid_slot_id_pure, parse_lfs_pointer, sha256_hex,
    validate_manifest_slot_bounds, validate_schema_version_pure,
};

#[test]
fn schema_slot_bounds_and_sha256_pointer_integrity_fail_closed() {
    assert_eq!(clamp_manifest_slot_cap_pure(0), MIN_MANIFEST_SLOT_CAP);
    assert_eq!(
        clamp_manifest_slot_cap_pure(u32::MAX),
        MAX_MANIFEST_SLOT_CAP
    );
    assert!(is_supported_manifest_schema_version_pure(
        CURRENT_MANIFEST_SCHEMA_VERSION
    ));
    assert!(!is_supported_manifest_schema_version_pure(0));
    assert_eq!(
        validate_schema_version_pure(1, 2, 1),
        Err(ManifestBoundError::InvalidSchemaVersionRange { min: 2, current: 1 })
    );
    assert_eq!(
        checked_accumulate_manifest_bytes_pure(u64::MAX, 1, u64::MAX),
        None
    );

    assert!(is_valid_slot_id_pure("card_art_001"));
    assert!(!is_valid_slot_id_pure(""));
    assert!(!is_valid_slot_id_pure(" leading"));
    assert!(!is_valid_slot_id_pure("bad\u{0007}ctrl"));

    let valid_spec = ManifestBoundSpec {
        schema_version: CURRENT_MANIFEST_SCHEMA_VERSION,
        requested_slot_cap: 16,
        max_total_bytes: DEFAULT_MANIFEST_BYTE_BUDGET,
        slots: vec![
            ManifestSlotEntry {
                slot_id: "card_01".to_owned(),
                kind: AssetSlotKind::CardArt2d,
                byte_len: 1_024,
            },
            ManifestSlotEntry {
                slot_id: "voice_01".to_owned(),
                kind: AssetSlotKind::VoiceStem,
                byte_len: 2_048,
            },
        ],
    };
    let summary = validate_manifest_slot_bounds(&valid_spec).expect("valid spec");
    assert_eq!(summary.slot_count, 2);
    assert_eq!(summary.total_bytes, 3_072);

    let mut dup_spec = valid_spec.clone();
    dup_spec.slots.push(ManifestSlotEntry {
        slot_id: "card_01".to_owned(),
        kind: AssetSlotKind::CardArt2d,
        byte_len: 64,
    });
    assert_eq!(
        validate_manifest_slot_bounds(&dup_spec),
        Err(ManifestBoundError::DuplicateSlotId {
            slot_id: "card_01".to_owned(),
        })
    );

    let mut over_spec = valid_spec;
    over_spec.max_total_bytes = 2_000;
    assert!(matches!(
        validate_manifest_slot_bounds(&over_spec),
        Err(ManifestBoundError::ByteBudgetExceeded { .. })
    ));

    // SHA-256 hex validation and Git-LFS v1 pointer round-trip.
    let digest = sha256_hex(b"elysian-fields-manifest-qa");
    assert!(is_valid_sha256_hex(&digest));
    assert!(!is_valid_sha256_hex(&digest.to_ascii_uppercase()));
    assert!(!is_valid_sha256_hex("deadbeef"));

    let ptr_text = format_lfs_pointer(&digest, 4_096).expect("format lfs pointer");
    let parsed = parse_lfs_pointer(&ptr_text).expect("parse lfs pointer");
    assert_eq!(parsed.sha256, digest);
    assert_eq!(parsed.size_bytes, 4_096);
    assert!(parse_lfs_pointer(&ptr_text.replace("4096", "4095")).is_ok());
    assert!(parse_lfs_pointer("version bad\n").is_err());

    assert_eq!(MIN_MANIFEST_SCHEMA_VERSION, 1);
}

#[test]
fn dev_vs_commercial_gate_enforces_replacement_prompt_and_narrator_fallback() {
    let clean_art_digest = sha256_hex(b"clean-art-plate");
    let clone_voice_digest = sha256_hex(b"clone-voice-stem");
    let unbacked_art_digest = sha256_hex(b"dev-only-card-art");

    let clean_art = LfsAssetEntry::with_formatted_pointer(
        "art_clean_01",
        AssetSlotKind::CardArt2d,
        &clean_art_digest,
        2_048,
        LicenseTier::CleanRoomOriginal,
        None,
        "prompt.card.clean.01",
    )
    .expect("clean art entry");

    let backed_clone_voice = LfsAssetEntry::with_formatted_pointer(
        "voice_clone_01",
        AssetSlotKind::VoiceStem,
        &clone_voice_digest,
        4_096,
        LicenseTier::NonCommercialClone,
        Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned()),
        "prompt.voice.clone.01",
    )
    .expect("voice clone entry");

    let unbacked_placeholder = LfsAssetEntry::with_formatted_pointer(
        "art_dev_01",
        AssetSlotKind::CardArt2d,
        &unbacked_art_digest,
        1_024,
        LicenseTier::DevPlaceholderOnly,
        None,
        "prompt.card.dev.01",
    )
    .expect("placeholder entry");

    // Dev profile allows all three with itemized replacement queue.
    let manifest_with_gap = LfsManifestV1::new(vec![
        unbacked_placeholder,
        backed_clone_voice.clone(),
        clean_art.clone(),
    ]);
    let dev_report = evaluate_distribution_gate(&manifest_with_gap, DistributionProfile::Dev);
    assert!(dev_report.allowed);
    assert_eq!(dev_report.replacement_required_count, 2);
    assert_eq!(dev_report.blocker_count, 0);

    // Commercial profile fails closed on unbacked placeholder while keeping prompt_ref_id.
    let comm_blocked =
        evaluate_distribution_gate(&manifest_with_gap, DistributionProfile::Commercial);
    assert!(!comm_blocked.allowed);
    assert_eq!(comm_blocked.blocker_count, 1);
    assert_eq!(comm_blocked.blockers[0].slot_id, "art_dev_01");
    assert_eq!(comm_blocked.blockers[0].prompt_ref_id, "prompt.card.dev.01");

    // Commercial profile passes once unbacked placeholder is replaced by a clean-room entry
    // and non-commercial voice stem routes to the locked narrator fallback UUID.
    let manifest_ready = LfsManifestV1::new(vec![clean_art, backed_clone_voice]);
    let comm_ok = evaluate_distribution_gate(&manifest_ready, DistributionProfile::Commercial);
    assert!(comm_ok.allowed);
    assert_eq!(comm_ok.fallback_routed_count, 1);
    assert!(
        comm_ok
            .decisions
            .iter()
            .any(|d| d.slot_id == "voice_clone_01"
                && d.action == ReplacementAction::FallbackNarratorUuid)
    );
}

#[test]
fn canonical_manifest_deduplication_and_json_roundtrip_are_deterministic() {
    let shared_digest = sha256_hex(b"shared-texture-payload");
    let e_b = LfsAssetEntry::with_formatted_pointer(
        "tex_b",
        AssetSlotKind::WeatherTexture,
        &shared_digest,
        512,
        LicenseTier::CleanRoomOriginal,
        None,
        "prompt.weather.01",
    )
    .expect("tex_b");
    let e_a = LfsAssetEntry::with_formatted_pointer(
        "tex_a",
        AssetSlotKind::WeatherTexture,
        &shared_digest,
        512,
        LicenseTier::CleanRoomOriginal,
        None,
        "prompt.weather.01",
    )
    .expect("tex_a");

    let m1 = LfsManifestV1::new(vec![e_b.clone(), e_a.clone()]);
    let m2 = LfsManifestV1::new(vec![e_a, e_b]);
    let j1 = serde_json::to_string_pretty(&m1).expect("serialize m1");
    let j2 = serde_json::to_string_pretty(&m2).expect("serialize m2");
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());

    let parsed = LfsManifestV1::from_json_str(&j1).expect("parse canonical json");
    assert_eq!(parsed, m1);

    let (deduped, groups) = m1.deduplicate_by_sha256();
    assert_eq!(deduped.entries.len(), 1);
    assert_eq!(deduped.entries[0].slot_id, "tex_a");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].reclaimable_bytes, 512);
}
