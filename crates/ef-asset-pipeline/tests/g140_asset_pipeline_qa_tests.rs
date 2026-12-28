//! Integration QA contracts for `ef-asset-pipeline`:
//! stage ordering bounds, batch item/byte budget limits, lowercase 64-hex
//! content-address format checks, and deterministic manifest validation.

#![forbid(unsafe_code)]

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineManifest, AssetPipelineStage, AtlasRectInput,
    CONTENT_DIGEST_HEX_LEN, CompressionFormat, DEFAULT_IMPORT_BATCH_ITEMS, DistributionProfile,
    ImportManifestBatch, ImportManifestBoundError, ImportManifestEntry, LodBudget,
    MAX_IMPORT_BATCH_BYTES, MAX_IMPORT_BATCH_ITEMS, MIN_IMPORT_BATCH_ITEMS, can_advance_stage_pure,
    checked_accumulate_batch_bytes_pure, clamp_import_batch_cap_pure, validate_asset_manifest,
    validate_import_manifest_batch, validate_lower_hex_digest_pure, validate_stage_sequence_pure,
};

fn hex64(ch: char) -> String {
    std::iter::repeat_n(ch, CONTENT_DIGEST_HEX_LEN).collect()
}

#[test]
fn stage_ordering_and_batch_cap_bounds_fail_closed() {
    let stages = [
        AssetPipelineStage::Pending,
        AssetPipelineStage::Validated,
        AssetPipelineStage::Baked,
    ];
    for stage in stages {
        assert_eq!(AssetPipelineStage::from_rank(stage.rank()), Some(stage));
    }
    assert_eq!(AssetPipelineStage::from_rank(3), None);
    assert_eq!(AssetPipelineStage::from_rank(u8::MAX), None);

    for from in stages {
        for to in stages {
            let expected = to.rank() == from.rank().saturating_add(1);
            assert_eq!(can_advance_stage_pure(from, to), expected);
        }
    }

    assert_eq!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Pending]),
        Ok(AssetPipelineStage::Pending)
    );
    assert_eq!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Pending, AssetPipelineStage::Validated]),
        Ok(AssetPipelineStage::Validated)
    );
    assert_eq!(
        validate_stage_sequence_pure(&stages),
        Ok(AssetPipelineStage::Baked)
    );

    assert!(matches!(
        validate_stage_sequence_pure(&[]),
        Err(ImportManifestBoundError::InvalidStageTransition { .. })
    ));
    assert!(matches!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Validated]),
        Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Pending,
            to: AssetPipelineStage::Validated,
        })
    ));
    assert!(matches!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Pending, AssetPipelineStage::Baked]),
        Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Pending,
            to: AssetPipelineStage::Baked,
        })
    ));
    assert!(matches!(
        validate_stage_sequence_pure(&[
            AssetPipelineStage::Pending,
            AssetPipelineStage::Validated,
            AssetPipelineStage::Pending,
        ]),
        Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Validated,
            to: AssetPipelineStage::Pending,
        })
    ));

    assert_eq!(clamp_import_batch_cap_pure(0), MIN_IMPORT_BATCH_ITEMS);
    assert_eq!(
        clamp_import_batch_cap_pure(DEFAULT_IMPORT_BATCH_ITEMS),
        DEFAULT_IMPORT_BATCH_ITEMS
    );
    assert_eq!(
        clamp_import_batch_cap_pure(u32::MAX),
        MAX_IMPORT_BATCH_ITEMS
    );
}

#[test]
fn import_manifest_byte_budget_and_hex_digest_contracts() {
    assert_eq!(CONTENT_DIGEST_HEX_LEN, 64);
    assert!(validate_lower_hex_digest_pure(&hex64('a')));
    assert!(validate_lower_hex_digest_pure(&hex64('0')));
    assert!(!validate_lower_hex_digest_pure(&hex64('A')));
    assert!(!validate_lower_hex_digest_pure("deadbeef"));
    assert!(!validate_lower_hex_digest_pure(&format!(
        "{}g",
        "0".repeat(CONTENT_DIGEST_HEX_LEN - 1)
    )));

    assert_eq!(checked_accumulate_batch_bytes_pure(100, 50, 150), Some(150));
    assert_eq!(checked_accumulate_batch_bytes_pure(100, 51, 150), None);
    assert_eq!(
        checked_accumulate_batch_bytes_pure(u64::MAX, 1, u64::MAX),
        None
    );

    let entry = |key: &str, ch: char, byte_len: u64, history: Vec<AssetPipelineStage>| {
        ImportManifestEntry {
            asset_key: key.to_owned(),
            content_digest_hex: hex64(ch),
            byte_len,
            stage_history: history,
        }
    };

    let valid_batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: DEFAULT_IMPORT_BATCH_ITEMS,
        max_total_bytes: MAX_IMPORT_BATCH_BYTES,
        entries: vec![
            entry(
                "textures/hero_albedo.png",
                '0',
                1_024,
                vec![AssetPipelineStage::Pending],
            ),
            entry(
                "models/hero.vrm",
                '1',
                2_048,
                vec![AssetPipelineStage::Pending, AssetPipelineStage::Validated],
            ),
            entry(
                "audio/hero_theme.ogg",
                'a',
                4_096,
                vec![
                    AssetPipelineStage::Pending,
                    AssetPipelineStage::Validated,
                    AssetPipelineStage::Baked,
                ],
            ),
        ],
    };
    let summary = validate_import_manifest_batch(&valid_batch).expect("valid batch must pass");
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.total_bytes, 7_168);
    assert_eq!(
        summary.pending_count + summary.validated_count + summary.baked_count,
        summary.entry_count
    );

    let mut bad_schema = valid_batch.clone();
    bad_schema.schema_version = "9.9.9".to_owned();
    assert!(matches!(
        validate_import_manifest_batch(&bad_schema),
        Err(ImportManifestBoundError::SchemaVersionMismatch { .. })
    ));

    let mut over_cap = valid_batch.clone();
    over_cap.requested_item_cap = 2;
    assert!(matches!(
        validate_import_manifest_batch(&over_cap),
        Err(ImportManifestBoundError::BatchItemCapExceeded { count: 3, cap: 2 })
    ));

    let mut bad_key = valid_batch.clone();
    bad_key.entries[0].asset_key = "../escape.png".to_owned();
    assert!(matches!(
        validate_import_manifest_batch(&bad_key),
        Err(ImportManifestBoundError::InvalidAssetKey { .. })
    ));

    let mut dup_key = valid_batch.clone();
    dup_key.entries[1].asset_key = dup_key.entries[0].asset_key.clone();
    assert!(matches!(
        validate_import_manifest_batch(&dup_key),
        Err(ImportManifestBoundError::DuplicateAssetKey { .. })
    ));

    let mut bad_digest = valid_batch.clone();
    bad_digest.entries[2].content_digest_hex = hex64('F');
    assert!(matches!(
        validate_import_manifest_batch(&bad_digest),
        Err(ImportManifestBoundError::InvalidContentDigest { .. })
    ));

    let mut over_bytes = valid_batch;
    over_bytes.max_total_bytes = 5_000;
    assert!(matches!(
        validate_import_manifest_batch(&over_bytes),
        Err(ImportManifestBoundError::BatchByteBudgetExceeded { .. })
    ));
}

#[test]
fn unified_manifest_validation_is_deterministic_and_json_roundtrips() {
    let manifest = AssetPipelineManifest {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        bundle_id: "qa.bundle.alpha".to_owned(),
        lod_budget: LodBudget::default(),
        meshes: Vec::new(),
        atlas_inputs: vec![
            AtlasRectInput {
                id: "card/frame.png".to_owned(),
                width: 64,
                height: 64,
                padding: 2,
            },
            AtlasRectInput {
                id: "card/icon.png".to_owned(),
                width: 32,
                height: 32,
                padding: 2,
            },
        ],
        atlas_max_dim: 256,
        atlas_compression: CompressionFormat::Bc7Srgb,
        materials: Vec::new(),
        audio_stems: Vec::new(),
        boss_phase_edges: Vec::new(),
        craft_requests: Vec::new(),
    };

    let sum_a = validate_asset_manifest(&manifest, DistributionProfile::Commercial);
    let sum_b = validate_asset_manifest(&manifest, DistributionProfile::Commercial);
    assert_eq!(sum_a, sum_b);
    assert!(sum_a.passed);
    assert_eq!(sum_a.total_issues, 0);
    assert!(sum_a.atlas_layout.is_some());
    assert!(sum_a.atlas_error.is_none());

    let json = serde_json::to_string(&sum_a).expect("summary must serialize");
    let decoded: ef_asset_pipeline::AssetValidationSummary =
        serde_json::from_str(&json).expect("summary must deserialize");
    assert_eq!(decoded, sum_a);

    let mut overflow_manifest = manifest;
    overflow_manifest.atlas_max_dim = 16;
    let overflow_sum = validate_asset_manifest(&overflow_manifest, DistributionProfile::Commercial);
    assert!(!overflow_sum.passed);
    assert_eq!(overflow_sum.total_issues, 1);
    assert!(overflow_sum.atlas_error.is_some());
}
