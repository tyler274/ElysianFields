#![forbid(unsafe_code)]

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineStage, ImportManifestBatch, ImportManifestEntry,
    MAX_IMPORT_BATCH_BYTES, MAX_IMPORT_BATCH_ITEMS, can_advance_stage_pure,
    checked_accumulate_batch_bytes_pure, clamp_import_batch_cap_pure,
    validate_import_manifest_batch, validate_logical_asset_key, validate_lower_hex_digest_pure,
};

#[test]
fn logical_asset_key_blocks_control_bidi_and_percent_encoding() {
    assert!(validate_logical_asset_key("textures/card_back.ktx2").is_ok());
    for bad in [
        "",
        "   ",
        "/etc/passwd",
        "../secret.png",
        "textures/a\0b.png",
        "textures/a\u{0085}b.png",
        "textures/a\u{202E}gnp",
        "textures/a\u{200B}b.png",
        "textures/a%2eb.png",
        "textures/a%2fb.png",
        "textures/a%5cb.png",
        "textures/a%00b.png",
        "textures/a%3ab.png",
        "textures/a%40b.png",
        "textures/a%25b.png",
        "javascript:alert(1)",
        "data:text/plain,abc",
        "file:///etc/hosts",
        "textures/a;rm.png",
    ] {
        assert!(
            validate_logical_asset_key(bad).is_err(),
            "expected rejection for key: {bad:?}"
        );
    }
}

#[test]
fn import_manifest_bounds_and_digest_validation_are_overflow_safe() {
    assert_eq!(clamp_import_batch_cap_pure(0), 1);
    assert_eq!(
        clamp_import_batch_cap_pure(u32::MAX),
        MAX_IMPORT_BATCH_ITEMS
    );
    assert!(can_advance_stage_pure(
        AssetPipelineStage::Pending,
        AssetPipelineStage::Validated,
    ));
    assert!(!can_advance_stage_pure(
        AssetPipelineStage::Pending,
        AssetPipelineStage::Baked,
    ));
    assert!(validate_lower_hex_digest_pure(&"a".repeat(64)));
    assert!(!validate_lower_hex_digest_pure(&"A".repeat(64)));
    assert!(!validate_lower_hex_digest_pure("deadbeef"));

    assert!(checked_accumulate_batch_bytes_pure(u64::MAX, 1, u64::MAX).is_none());
    assert_eq!(
        checked_accumulate_batch_bytes_pure(10, 20, MAX_IMPORT_BATCH_BYTES),
        Some(30)
    );

    let batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 8,
        max_total_bytes: MAX_IMPORT_BATCH_BYTES,
        entries: vec![ImportManifestEntry {
            asset_key: "meshes/table.glb".to_owned(),
            content_digest_hex: "0".repeat(64),
            byte_len: 1024,
            stage_history: vec![AssetPipelineStage::Pending, AssetPipelineStage::Validated],
        }],
    };
    let summary = validate_import_manifest_batch(&batch).expect("valid batch");
    assert_eq!(summary.entry_count, 1);
    assert_eq!(summary.validated_count, 1);
}
