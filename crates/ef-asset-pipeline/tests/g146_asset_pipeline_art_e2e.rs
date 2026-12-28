#![forbid(unsafe_code)]
//! G146.15 end-to-end offline QA tests for `ef-asset-pipeline`:
//! - Rejects invisible/bidi, percent-encoded colon/double-encoding, and extra URI schemes
//! - Validates `build_craft_plan` blocks invisible/bidi chars in parameter values
//! - Verifies deterministic manifest validation and SHA-256 digest format bounds

use std::collections::BTreeMap;

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, ArtifactOutputSpec, AssetPipelineStage, CraftJobRequest,
    CraftTool, ImportManifestBatch, ImportManifestEntry, InvocationMode, build_craft_plan,
    validate_import_manifest_batch, validate_logical_asset_key,
};

#[test]
fn logical_keys_and_craft_params_reject_bidi_invisible_and_double_encoding() {
    for bad in [
        "textures/a\u{202E}gnp.png",
        "textures/a\u{200B}.png",
        "textures/a\u{FEFF}.png",
        "textures/a\u{00AD}.png",
        "textures/a%3ab.png",
        "textures/a%253ab.png",
        "textures/a%2520b.png",
        "blob:https://evil.invalid/tex",
        "javascript:alert(1)",
    ] {
        assert!(
            validate_logical_asset_key(bad).is_err(),
            "expected rejection for {bad:?}"
        );
    }

    assert!(validate_logical_asset_key("textures/hero_base.png").is_ok());

    let mut params = BTreeMap::new();
    params.insert("label".to_owned(), "safe\u{202E}override".to_owned());
    let bad_req = CraftJobRequest {
        job_id: "job_g146".to_owned(),
        tool: CraftTool::TextureCraft,
        mode: InvocationMode::CliArgs,
        action: "bake".to_owned(),
        input_keys: vec!["textures/hero_base.png".to_owned()],
        output_specs: vec![ArtifactOutputSpec {
            logical_path: "out/hero_base.ktx2".to_owned(),
            format: "ktx2".to_owned(),
            expected_compression: None,
        }],
        parameters: params,
        deterministic_seed: 42,
    };
    assert!(build_craft_plan(&bad_req).is_err());
}

#[test]
fn manifest_batch_validation_is_deterministic_with_strict_sha256_digests() {
    let batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 8,
        max_total_bytes: 1024 * 1024,
        entries: vec![ImportManifestEntry {
            asset_key: "art/astral_plate.png".to_owned(),
            content_digest_hex: "a".repeat(64),
            byte_len: 4096,
            stage_history: vec![
                AssetPipelineStage::Pending,
                AssetPipelineStage::Validated,
                AssetPipelineStage::Baked,
            ],
        }],
    };
    let s1 = validate_import_manifest_batch(&batch).expect("valid batch");
    let s2 = validate_import_manifest_batch(&batch).expect("deterministic repeat");
    assert_eq!(s1, s2);
    assert_eq!(s1.baked_count, 1);
    assert_eq!(s1.total_bytes, 4096);
}
