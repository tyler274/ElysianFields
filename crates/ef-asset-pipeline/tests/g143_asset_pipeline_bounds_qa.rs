#![forbid(unsafe_code)]

//! G143 QA verifying asset pipeline path traversal hardening, manifest digest/byte
//! budget bounds, stage progression guards, and commercial voice license fail-closed checks.

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineStage, AudioIssueCode, AudioStemSpec,
    DistributionProfile, ImportManifestBatch, ImportManifestBoundError, ImportManifestEntry,
    MAX_IMPORT_BATCH_ITEMS, MIN_IMPORT_BATCH_ITEMS, StemKind, checked_accumulate_batch_bytes_pure,
    clamp_import_batch_cap_pure, validate_audio_graph, validate_import_manifest_batch,
    validate_logical_asset_key, validate_lower_hex_digest_pure, validate_stage_sequence_pure,
};

fn valid_hex_digest(ch: char) -> String {
    std::iter::repeat_n(ch, 64).collect()
}

#[test]
fn asset_keys_digests_caps_and_stage_sequences_fail_closed() {
    for bad in [
        "",
        "../escape.ktx2",
        "a/../b.png",
        "/etc/passwd",
        "C:\\Windows\\system32",
        "audio\\stem.wav",
        "  leading/space.png",
        "trailing/space.png ",
        "semi;colon.glb",
        "bad\0key.glb",
    ] {
        let err = validate_logical_asset_key(bad).expect_err("must reject unsafe asset key");
        assert!(err.to_string().is_ascii(), "non-ASCII error for {bad:?}");
    }
    assert!(validate_logical_asset_key("cards/hss/card_001.ktx2").is_ok());

    assert!(validate_lower_hex_digest_pure(&valid_hex_digest('a')));
    assert!(!validate_lower_hex_digest_pure(&valid_hex_digest('A')));
    assert!(!validate_lower_hex_digest_pure("deadbeef"));
    assert!(!validate_lower_hex_digest_pure(&valid_hex_digest('g')));

    assert_eq!(clamp_import_batch_cap_pure(0), MIN_IMPORT_BATCH_ITEMS);
    assert_eq!(
        clamp_import_batch_cap_pure(u32::MAX),
        MAX_IMPORT_BATCH_ITEMS
    );
    assert_eq!(
        checked_accumulate_batch_bytes_pure(u64::MAX, 1, u64::MAX),
        None
    );
    assert_eq!(checked_accumulate_batch_bytes_pure(10, 11, 20), None);
    assert_eq!(checked_accumulate_batch_bytes_pure(10, 10, 20), Some(20));

    assert_eq!(
        validate_stage_sequence_pure(&[
            AssetPipelineStage::Pending,
            AssetPipelineStage::Validated,
            AssetPipelineStage::Baked,
        ]),
        Ok(AssetPipelineStage::Baked)
    );
    assert!(matches!(
        validate_stage_sequence_pure(&[AssetPipelineStage::Pending, AssetPipelineStage::Baked]),
        Err(ImportManifestBoundError::InvalidStageTransition { .. })
    ));

    let dup_batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 8,
        max_total_bytes: 4096,
        entries: vec![
            ImportManifestEntry {
                asset_key: "cards/a.png".to_owned(),
                content_digest_hex: valid_hex_digest('0'),
                byte_len: 128,
                stage_history: vec![AssetPipelineStage::Pending],
            },
            ImportManifestEntry {
                asset_key: "cards/a.png".to_owned(),
                content_digest_hex: valid_hex_digest('1'),
                byte_len: 128,
                stage_history: vec![AssetPipelineStage::Pending],
            },
        ],
    };
    assert!(matches!(
        validate_import_manifest_batch(&dup_batch),
        Err(ImportManifestBoundError::DuplicateAssetKey { .. })
    ));

    let valid_batch = ImportManifestBatch {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        requested_item_cap: 8,
        max_total_bytes: 4096,
        entries: vec![ImportManifestEntry {
            asset_key: "cards/a.png".to_owned(),
            content_digest_hex: valid_hex_digest('a'),
            byte_len: 512,
            stage_history: vec![AssetPipelineStage::Pending, AssetPipelineStage::Validated],
        }],
    };
    let summary = validate_import_manifest_batch(&valid_batch).expect("valid batch");
    assert_eq!(summary.entry_count, 1);
    assert_eq!(summary.total_bytes, 512);
    assert_eq!(summary.validated_count, 1);
    assert_eq!(summary.baked_count, 0);
}

#[test]
fn audio_graph_blocks_non_commercial_clones_and_invalid_loudness_in_commercial_mode() {
    let cloned_voice = AudioStemSpec {
        id: "voice_clone_01".to_owned(),
        kind: StemKind::VoiceLine,
        sample_rate_hz: 24_000,
        channels: 1,
        frame_count: 24_000,
        loop_start_frame: None,
        loop_end_frame: None,
        target_lufs: -16.0,
        peak_dbtp: -1.5,
        cloned_voice: true,
        fallback_voice_id: None,
        license_tag: "non-commercial-only".to_owned(),
    };
    let bad_loudness = AudioStemSpec {
        id: "sfx_bad_lufs".to_owned(),
        kind: StemKind::SfxOneShot,
        sample_rate_hz: 24_000,
        channels: 2,
        frame_count: 12_000,
        loop_start_frame: None,
        loop_end_frame: None,
        target_lufs: f32::NAN,
        peak_dbtp: -0.1,
        cloned_voice: false,
        fallback_voice_id: None,
        license_tag: "commercial-cleared".to_owned(),
    };

    let comm_report = validate_audio_graph(
        &[cloned_voice.clone(), bad_loudness],
        &[],
        DistributionProfile::Commercial,
    );
    assert!(!comm_report.passed);
    assert!(
        comm_report
            .blocked_commercial_stems
            .contains(&"voice_clone_01".to_owned())
    );
    assert!(
        comm_report
            .issues
            .iter()
            .any(|i| i.code == AudioIssueCode::CommercialLicenseBlocked)
    );
    assert!(
        comm_report
            .issues
            .iter()
            .any(|i| i.code == AudioIssueCode::InvalidLoudness)
    );
    assert!(
        comm_report
            .issues
            .iter()
            .any(|i| i.code == AudioIssueCode::InsufficientHeadroom)
    );

    let non_comm = validate_audio_graph(&[cloned_voice], &[], DistributionProfile::NonCommercial);
    assert!(non_comm.passed);
    assert!(non_comm.blocked_commercial_stems.is_empty());
}
