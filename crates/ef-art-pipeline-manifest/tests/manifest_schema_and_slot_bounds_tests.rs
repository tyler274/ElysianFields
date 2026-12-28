use ef_art_pipeline_manifest::{
    AssetSlotKind, CURRENT_MANIFEST_SCHEMA_VERSION, MAX_MANIFEST_SLOT_CAP,
    MIN_MANIFEST_SCHEMA_VERSION, MIN_MANIFEST_SLOT_CAP, ManifestBoundError, ManifestBoundSpec,
    ManifestSlotEntry, checked_accumulate_manifest_bytes_pure, clamp_manifest_slot_cap_pure,
    is_supported_manifest_schema_version_pure, is_valid_slot_id_pure,
    validate_manifest_slot_bounds, validate_schema_version_pure,
};

#[test]
fn schema_version_and_slot_cap_validation_fail_closed() {
    assert_eq!(clamp_manifest_slot_cap_pure(0), MIN_MANIFEST_SLOT_CAP);
    assert_eq!(clamp_manifest_slot_cap_pure(128), 128);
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

    assert_eq!(validate_schema_version_pure(2, 1, 3), Ok(2));
    assert_eq!(
        validate_schema_version_pure(2, 4, 2),
        Err(ManifestBoundError::InvalidSchemaVersionRange { min: 4, current: 2 })
    );
    assert_eq!(
        validate_schema_version_pure(4, 1, 3),
        Err(ManifestBoundError::UnsupportedSchemaVersion {
            version: 4,
            min: 1,
            current: 3,
        })
    );
}

#[test]
fn duplicate_slot_ids_invalid_ids_and_slot_cap_rejected() {
    assert!(is_valid_slot_id_pure("card_art/hero_01"));
    assert!(!is_valid_slot_id_pure(""));
    assert!(!is_valid_slot_id_pure(" leading"));
    assert!(!is_valid_slot_id_pure("bad\nslot"));

    let base = ManifestBoundSpec {
        schema_version: MIN_MANIFEST_SCHEMA_VERSION,
        requested_slot_cap: 2,
        max_total_bytes: 4_096,
        slots: vec![
            ManifestSlotEntry {
                slot_id: "card_art/hero".to_owned(),
                kind: AssetSlotKind::CardArt2d,
                byte_len: 1_024,
            },
            ManifestSlotEntry {
                slot_id: "voice/narrator".to_owned(),
                kind: AssetSlotKind::VoiceStem,
                byte_len: 2_048,
            },
        ],
    };
    let summary = validate_manifest_slot_bounds(&base).expect("valid spec");
    assert_eq!(summary.schema_version, MIN_MANIFEST_SCHEMA_VERSION);
    assert_eq!(summary.effective_slot_cap, 2);
    assert_eq!(summary.slot_count, 2);
    assert_eq!(summary.total_bytes, 3_072);

    let mut dup = base.clone();
    dup.slots[1].slot_id = "card_art/hero".to_owned();
    assert_eq!(
        validate_manifest_slot_bounds(&dup),
        Err(ManifestBoundError::DuplicateSlotId {
            slot_id: "card_art/hero".to_owned(),
        })
    );

    let mut over_cap = base.clone();
    over_cap.slots.push(ManifestSlotEntry {
        slot_id: "music/theme".to_owned(),
        kind: AssetSlotKind::MusicStem,
        byte_len: 512,
    });
    assert_eq!(
        validate_manifest_slot_bounds(&over_cap),
        Err(ManifestBoundError::SlotCapExceeded { count: 3, cap: 2 })
    );
}

#[test]
fn byte_budget_accumulation_rejects_overflow_and_over_budget() {
    assert_eq!(
        checked_accumulate_manifest_bytes_pure(100, 50, 200),
        Some(150)
    );
    assert_eq!(checked_accumulate_manifest_bytes_pure(100, 101, 200), None);
    assert_eq!(
        checked_accumulate_manifest_bytes_pure(u64::MAX - 2, 3, u64::MAX),
        None
    );

    let spec = ManifestBoundSpec {
        schema_version: CURRENT_MANIFEST_SCHEMA_VERSION,
        requested_slot_cap: 4,
        max_total_bytes: u64::MAX,
        slots: vec![
            ManifestSlotEntry {
                slot_id: "rig/a".to_owned(),
                kind: AssetSlotKind::CharacterRig3d,
                byte_len: u64::MAX - 10,
            },
            ManifestSlotEntry {
                slot_id: "rig/b".to_owned(),
                kind: AssetSlotKind::CharacterRig3d,
                byte_len: 11,
            },
        ],
    };
    assert_eq!(
        validate_manifest_slot_bounds(&spec),
        Err(ManifestBoundError::ByteBudgetExceeded {
            slot_id: "rig/b".to_owned(),
            accumulated: u64::MAX - 10,
            entry_bytes: 11,
            max_total_bytes: u64::MAX,
        })
    );
}
