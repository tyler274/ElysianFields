#![forbid(unsafe_code)]
//! Audit QA tests for `ef-asset-pipeline` traversal/URI/separator rejection
//! and deterministic import manifest batch validation.

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineStage, ImportManifestBatch,
    ImportManifestBoundError, ImportManifestEntry, MAX_IMPORT_BATCH_ITEMS,
    checked_accumulate_batch_bytes_pure, clamp_import_batch_cap_pure,
    validate_import_manifest_batch, validate_logical_asset_key, validate_lower_hex_digest_pure,
    validate_stage_sequence_pure,
};

#[test]
fn logical_asset_key_rejects_encoded_traversal_alt_separators_and_schemes() {
    for bad in [
        "",
        "  leading",
        "/abs/path",
        "dir/../escape",
        "dir/%2e%2e/escape",
        "dir/%2fname",
        "dir/%5cname",
        "dir/file%00.png",
        "dir/file%252e%252e.png",
        "dir\u{2044}slash",
        "dir\u{FF0F}fullwidth",
        "dir\u{FF3C}backslash",
        "https://example.com/a.png",
        "data:image/png;base64,abc",
        "file:///etc/passwd",
        "dir/ctrl\nname",
    ] {
        assert!(
            validate_logical_asset_key(bad).is_err(),
            "expected key rejection for {bad:?}"
        );
    }
    assert!(validate_logical_asset_key("textures/hero_albedo.ktx2").is_ok());
}

#[test]
fn import_manifest_batch_enforces_stage_caps_duplicates_and_overflow() {
    assert_eq!(clamp_import_batch_cap_pure(0), 1);
    assert_eq!(
        clamp_import_batch_cap_pure(u32::MAX),
        MAX_IMPORT_BATCH_ITEMS
    );
    assert_eq!(
        checked_accumulate_batch_bytes_pure(u64::MAX, 1, u64::MAX),
        None
    );
    assert!(validate_lower_hex_digest_pure(&"0".repeat(64)));
    assert!(!validate_lower_hex_digest_pure(&"F".repeat(64)));

    assert!(
        validate_stage_sequence_pure(&[
            AssetPipelineStage::Pending,
            AssetPipelineStage::Validated,
            AssetPipelineStage::Baked,
        ])
        .is_ok()
    );
    assert!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Pending, AssetPipelineStage::Baked,])
            .is_err()
    );

    let entry = ImportManifestEntry {
        asset_key: "meshes/hero.glb".to_owned(),
        content_digest_hex: "b".repeat(64),
        byte_len: 1_024,
        stage_history: vec![AssetPipelineStage::Pending, AssetPipelineStage::Validated],
    };
    let dup_batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 16,
        max_total_bytes: 10_000,
        entries: vec![entry.clone(), entry],
    };
    assert!(matches!(
        validate_import_manifest_batch(&dup_batch),
        Err(ImportManifestBoundError::DuplicateAssetKey { .. })
    ));
}
