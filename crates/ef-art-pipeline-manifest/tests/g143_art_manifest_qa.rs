#![forbid(unsafe_code)]

use ef_art_pipeline_manifest::{
    AssetSlotKind, CURRENT_MANIFEST_SCHEMA_VERSION, LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID,
    MAX_MANIFEST_SLOT_CAP, MIN_MANIFEST_SCHEMA_VERSION, MIN_MANIFEST_SLOT_CAP, ManifestBoundError,
    ManifestBoundSpec, ManifestSlotEntry, checked_accumulate_manifest_bytes_pure,
    clamp_manifest_slot_cap_pure, format_lfs_pointer, is_supported_manifest_schema_version_pure,
    is_valid_sha256_hex, is_valid_slot_id_pure, parse_lfs_pointer, sha256_hex,
    validate_manifest_slot_bounds, validate_schema_version_pure,
};

#[test]
fn g143_manifest_schema_slot_cap_and_byte_budget_bounds() {
    assert_eq!(clamp_manifest_slot_cap_pure(0), MIN_MANIFEST_SLOT_CAP);
    assert_eq!(
        clamp_manifest_slot_cap_pure(u32::MAX),
        MAX_MANIFEST_SLOT_CAP
    );
    assert!(is_supported_manifest_schema_version_pure(
        CURRENT_MANIFEST_SCHEMA_VERSION
    ));
    assert!(!is_supported_manifest_schema_version_pure(0));
    assert!(!is_supported_manifest_schema_version_pure(
        CURRENT_MANIFEST_SCHEMA_VERSION + 1
    ));
    assert!(matches!(
        validate_schema_version_pure(1, 3, 2),
        Err(ManifestBoundError::InvalidSchemaVersionRange { min: 3, current: 2 })
    ));

    assert_eq!(
        checked_accumulate_manifest_bytes_pure(u64::MAX, 1, u64::MAX),
        None
    );
    assert_eq!(checked_accumulate_manifest_bytes_pure(50, 51, 100), None);
    assert_eq!(
        checked_accumulate_manifest_bytes_pure(50, 50, 100),
        Some(100)
    );

    assert!(is_valid_slot_id_pure("hero_card-01"));
    assert!(!is_valid_slot_id_pure(""));
    assert!(!is_valid_slot_id_pure(" leading"));
    assert!(!is_valid_slot_id_pure("bad\nslot"));

    let valid_spec = ManifestBoundSpec {
        schema_version: MIN_MANIFEST_SCHEMA_VERSION,
        requested_slot_cap: 4,
        max_total_bytes: 1_000,
        slots: vec![
            ManifestSlotEntry {
                slot_id: "card-01".to_owned(),
                kind: AssetSlotKind::CardArt2d,
                byte_len: 400,
            },
            ManifestSlotEntry {
                slot_id: "card-02".to_owned(),
                kind: AssetSlotKind::CardArt2d,
                byte_len: 600,
            },
        ],
    };
    let summary = validate_manifest_slot_bounds(&valid_spec).expect("valid spec");
    assert_eq!(summary.slot_count, 2);
    assert_eq!(summary.total_bytes, 1_000);

    let mut dup = valid_spec.clone();
    dup.slots[1].slot_id = "card-01".to_owned();
    assert!(matches!(
        validate_manifest_slot_bounds(&dup),
        Err(ManifestBoundError::DuplicateSlotId { .. })
    ));

    let mut over_budget = valid_spec;
    over_budget.max_total_bytes = 999;
    assert!(matches!(
        validate_manifest_slot_bounds(&over_budget),
        Err(ManifestBoundError::ByteBudgetExceeded { .. })
    ));
}

#[test]
fn g143_lfs_pointer_round_trip_and_commercial_uuid_lock() {
    let digest = sha256_hex(b"ef-art-pipeline-manifest-g143");
    assert!(is_valid_sha256_hex(&digest));
    assert!(!is_valid_sha256_hex(&digest.to_ascii_uppercase()));
    assert!(!is_valid_sha256_hex("deadbeef"));

    let ptr = format_lfs_pointer(&digest, 4096).expect("format pointer");
    let parsed = parse_lfs_pointer(&ptr).expect("parse pointer");
    assert_eq!(parsed.sha256, digest);
    assert_eq!(parsed.size_bytes, 4096);
    assert!(ptr.is_ascii());

    assert_eq!(
        LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}
