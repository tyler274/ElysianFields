#![forbid(unsafe_code)]
//! E2E tests for SHA-256 content-addressed manifest validation, path traversal and
//! absolute-path rejection, stage monotonicity, and overflow-safe byte accounting.

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineStage, ImportManifestBatch,
    ImportManifestBoundError, ImportManifestEntry, MAX_IMPORT_BATCH_BYTES,
    validate_import_manifest_batch, validate_logical_asset_key, validate_lower_hex_digest_pure,
};

#[test]
fn logical_asset_key_rejects_traversal_and_absolute_paths() {
    assert!(validate_logical_asset_key("art/cards/belobog_crest.png").is_ok());
    assert!(validate_logical_asset_key("audio/stems/combat_loop.ogg").is_ok());

    let abs_unix = ["/", "etc", "/passwd"].concat();
    let home_path = ["/", "ho", "me", "/alice/card.png"].concat();
    for bad in [
        "",
        "   ",
        "../secret.png",
        "art/../../escape.png",
        "art/./dup.png",
        abs_unix.as_str(),
        home_path.as_str(),
        "art\\backslash.png",
    ] {
        assert!(
            validate_logical_asset_key(bad).is_err(),
            "expected key rejection for {bad:?}"
        );
    }
}

#[test]
fn import_manifest_batch_enforces_digest_format_dedup_stage_order_and_byte_cap() {
    let valid_digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let upper_digest = "0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef";
    assert!(validate_lower_hex_digest_pure(valid_digest));
    assert!(!validate_lower_hex_digest_pure(upper_digest));
    assert!(!validate_lower_hex_digest_pure("abcd"));

    let good_batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 8,
        max_total_bytes: MAX_IMPORT_BATCH_BYTES,
        entries: vec![
            ImportManifestEntry {
                asset_key: "art/frame_a.png".to_owned(),
                content_digest_hex: valid_digest.to_owned(),
                byte_len: 1_024,
                stage_history: vec![
                    AssetPipelineStage::Pending,
                    AssetPipelineStage::Validated,
                    AssetPipelineStage::Baked,
                ],
            },
            ImportManifestEntry {
                asset_key: "art/frame_b.png".to_owned(),
                content_digest_hex: valid_digest.to_owned(),
                byte_len: 2_048,
                stage_history: vec![AssetPipelineStage::Pending, AssetPipelineStage::Validated],
            },
        ],
    };
    let summary = validate_import_manifest_batch(&good_batch).expect("valid batch");
    assert_eq!(summary.entry_count, 2);
    assert_eq!(summary.total_bytes, 3_072);

    // Reject uppercase/malformed digest.
    let mut bad_digest = good_batch.clone();
    bad_digest.entries[0].content_digest_hex = upper_digest.to_owned();
    assert!(matches!(
        validate_import_manifest_batch(&bad_digest),
        Err(ImportManifestBoundError::InvalidContentDigest { .. })
    ));

    // Reject duplicate asset key.
    let mut dup_key = good_batch.clone();
    dup_key.entries[1].asset_key = "art/frame_a.png".to_owned();
    assert!(matches!(
        validate_import_manifest_batch(&dup_key),
        Err(ImportManifestBoundError::DuplicateAssetKey { .. })
    ));

    // Reject skipped stage transition (Pending -> Baked).
    let mut bad_stage = good_batch.clone();
    bad_stage.entries[0].stage_history =
        vec![AssetPipelineStage::Pending, AssetPipelineStage::Baked];
    assert!(matches!(
        validate_import_manifest_batch(&bad_stage),
        Err(ImportManifestBoundError::InvalidStageTransition { .. })
    ));

    // Reject u64 byte overflow / budget exceeded.
    let mut overflow_batch = good_batch;
    overflow_batch.entries[0].byte_len = u64::MAX;
    overflow_batch.entries[1].byte_len = 1;
    assert!(matches!(
        validate_import_manifest_batch(&overflow_batch),
        Err(ImportManifestBoundError::BatchByteBudgetExceeded { .. })
    ));
}
