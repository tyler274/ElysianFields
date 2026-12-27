use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineStage, ImportManifestBatch,
    ImportManifestBoundError, ImportManifestEntry, MAX_IMPORT_BATCH_ITEMS, MIN_IMPORT_BATCH_ITEMS,
    can_advance_stage_pure, checked_accumulate_batch_bytes_pure, clamp_import_batch_cap_pure,
    validate_import_manifest_batch, validate_lower_hex_digest_pure, validate_stage_sequence_pure,
};

fn valid_digest(hex_char: char) -> String {
    std::iter::repeat_n(hex_char, 64).collect()
}

#[test]
fn batch_item_cap_clamping_and_byte_accumulation_fail_closed() {
    assert_eq!(clamp_import_batch_cap_pure(0), MIN_IMPORT_BATCH_ITEMS);
    assert_eq!(clamp_import_batch_cap_pure(64), 64);
    assert_eq!(clamp_import_batch_cap_pure(99_999), MAX_IMPORT_BATCH_ITEMS);

    assert_eq!(checked_accumulate_batch_bytes_pure(100, 50, 200), Some(150));
    assert_eq!(
        checked_accumulate_batch_bytes_pure(100, 100, 200),
        Some(200)
    );
    assert_eq!(checked_accumulate_batch_bytes_pure(100, 101, 200), None);
    assert_eq!(
        checked_accumulate_batch_bytes_pure(u64::MAX - 5, 6, u64::MAX),
        None
    );

    let batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 1,
        max_total_bytes: 1_024,
        entries: vec![
            ImportManifestEntry {
                asset_key: "meshes/hero.glb".to_owned(),
                content_digest_hex: valid_digest('a'),
                byte_len: 512,
                stage_history: vec![AssetPipelineStage::Pending],
            },
            ImportManifestEntry {
                asset_key: "textures/hero.ktx2".to_owned(),
                content_digest_hex: valid_digest('b'),
                byte_len: 512,
                stage_history: vec![AssetPipelineStage::Pending],
            },
        ],
    };
    assert_eq!(
        validate_import_manifest_batch(&batch),
        Err(ImportManifestBoundError::BatchItemCapExceeded { count: 2, cap: 1 })
    );

    let overflow_batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 4,
        max_total_bytes: u64::MAX,
        entries: vec![
            ImportManifestEntry {
                asset_key: "meshes/a.glb".to_owned(),
                content_digest_hex: valid_digest('1'),
                byte_len: u64::MAX - 10,
                stage_history: vec![AssetPipelineStage::Pending],
            },
            ImportManifestEntry {
                asset_key: "meshes/b.glb".to_owned(),
                content_digest_hex: valid_digest('2'),
                byte_len: 11,
                stage_history: vec![AssetPipelineStage::Pending],
            },
        ],
    };
    assert_eq!(
        validate_import_manifest_batch(&overflow_batch),
        Err(ImportManifestBoundError::BatchByteBudgetExceeded {
            key: "meshes/b.glb".to_owned(),
            accumulated: u64::MAX - 10,
            entry_bytes: 11,
            max_total_bytes: u64::MAX,
        })
    );
}

#[test]
fn stage_ordering_strictly_enforces_pending_validated_baked() {
    assert!(can_advance_stage_pure(
        AssetPipelineStage::Pending,
        AssetPipelineStage::Validated
    ));
    assert!(can_advance_stage_pure(
        AssetPipelineStage::Validated,
        AssetPipelineStage::Baked
    ));
    assert!(!can_advance_stage_pure(
        AssetPipelineStage::Pending,
        AssetPipelineStage::Baked
    ));
    assert!(!can_advance_stage_pure(
        AssetPipelineStage::Validated,
        AssetPipelineStage::Pending
    ));
    assert!(!can_advance_stage_pure(
        AssetPipelineStage::Baked,
        AssetPipelineStage::Baked
    ));

    assert_eq!(
        validate_stage_sequence_pure(&[
            AssetPipelineStage::Pending,
            AssetPipelineStage::Validated,
            AssetPipelineStage::Baked,
        ]),
        Ok(AssetPipelineStage::Baked)
    );
    assert_eq!(
        validate_stage_sequence_pure(&[]),
        Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Pending,
            to: AssetPipelineStage::Pending,
        })
    );
    assert_eq!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Validated]),
        Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Pending,
            to: AssetPipelineStage::Validated,
        })
    );
    assert_eq!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Pending, AssetPipelineStage::Baked]),
        Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Pending,
            to: AssetPipelineStage::Baked,
        })
    );
}

#[test]
fn duplicate_keys_bad_digests_and_valid_batch_summary() {
    assert!(validate_lower_hex_digest_pure(&valid_digest('f')));
    assert!(!validate_lower_hex_digest_pure(&valid_digest('F')));
    assert!(!validate_lower_hex_digest_pure("abc123"));

    let valid_batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 16,
        max_total_bytes: 4_096,
        entries: vec![
            ImportManifestEntry {
                asset_key: "meshes/hero.glb".to_owned(),
                content_digest_hex: valid_digest('0'),
                byte_len: 1_000,
                stage_history: vec![
                    AssetPipelineStage::Pending,
                    AssetPipelineStage::Validated,
                    AssetPipelineStage::Baked,
                ],
            },
            ImportManifestEntry {
                asset_key: "audio/boss_loop.wav".to_owned(),
                content_digest_hex: valid_digest('c'),
                byte_len: 2_048,
                stage_history: vec![AssetPipelineStage::Pending, AssetPipelineStage::Validated],
            },
            ImportManifestEntry {
                asset_key: "textures/cape.ktx2".to_owned(),
                content_digest_hex: valid_digest('9'),
                byte_len: 512,
                stage_history: vec![AssetPipelineStage::Pending],
            },
        ],
    };

    let summary = validate_import_manifest_batch(&valid_batch).expect("valid batch should pass");
    assert_eq!(summary.effective_item_cap, 16);
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.total_bytes, 3_560);
    assert_eq!(summary.pending_count, 1);
    assert_eq!(summary.validated_count, 1);
    assert_eq!(summary.baked_count, 1);

    let mut duplicate_batch = valid_batch.clone();
    duplicate_batch.entries[1].asset_key = "meshes/hero.glb".to_owned();
    assert_eq!(
        validate_import_manifest_batch(&duplicate_batch),
        Err(ImportManifestBoundError::DuplicateAssetKey {
            key: "meshes/hero.glb".to_owned(),
        })
    );

    let mut bad_key_batch = valid_batch.clone();
    bad_key_batch.entries[0].asset_key = "../escape.glb".to_owned();
    assert!(matches!(
        validate_import_manifest_batch(&bad_key_batch),
        Err(ImportManifestBoundError::InvalidAssetKey { .. })
    ));

    let mut bad_digest_batch = valid_batch;
    bad_digest_batch.entries[2].content_digest_hex = valid_digest('A');
    assert_eq!(
        validate_import_manifest_batch(&bad_digest_batch),
        Err(ImportManifestBoundError::InvalidContentDigest {
            key: "textures/cape.ktx2".to_owned(),
        })
    );
}
