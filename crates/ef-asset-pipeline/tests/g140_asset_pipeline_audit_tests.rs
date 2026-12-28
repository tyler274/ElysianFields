//! Focused audit regression tests for `ef-asset-pipeline`.
//!
//! Covers PBR channel `asset_key` traversal rejection, whitespace-trimmed
//! audio boss-phase self-loop / duplicate detection, pure-ASCII skin-weight
//! mismatch diagnostics, and atlas padding overflow guards.

#![forbid(unsafe_code)]

use ef_asset_pipeline::{
    AtlasRectInput, AudioIssueCode, AudioStemSpec, BossPhaseTransitionEdge, CompressionFormat,
    DistributionProfile, GltfVrmAssetSpec, LodBudget, MaterialIssueCode, MaterialManifest,
    MeshIssueCode, PbrChannelKind, PbrChannelSpec, StemKind, VertexSkinSample, pack_pot_atlas,
    validate_audio_graph, validate_material_manifest, validate_mesh_rig,
};

#[test]
fn material_manifest_rejects_traversal_and_unsafe_pbr_asset_keys() {
    for bad_key in [
        "../secret/albedo.ktx2",
        "/abs/path/albedo.ktx2",
        "textures/a\0b.ktx2",
        "textures/a;rm.ktx2",
    ] {
        let manifest = MaterialManifest {
            material_id: "mat.audit".to_owned(),
            pbr_channels: vec![PbrChannelSpec {
                channel: PbrChannelKind::BaseColor,
                asset_key: bad_key.to_owned(),
                compression: CompressionFormat::Bc7Srgb,
                srgb: true,
                min_dim: 64,
                max_dim: 1024,
            }],
            hosiery: None,
            compression_profile: CompressionFormat::Bc7Srgb,
        };
        let report = validate_material_manifest(&manifest);
        assert!(!report.passed, "expected rejection for key {bad_key:?}");
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.code == MaterialIssueCode::EmptyAssetKey)
        );
    }
}

#[test]
fn audio_graph_catches_trimmed_self_loops_and_duplicate_edges() {
    let stems = vec![AudioStemSpec {
        id: "boss_phase_1".to_owned(),
        kind: StemKind::MusicLoop,
        sample_rate_hz: 48_000,
        channels: 2,
        frame_count: 96_000,
        loop_start_frame: Some(0),
        loop_end_frame: Some(96_000),
        target_lufs: -14.0,
        peak_dbtp: -1.0,
        cloned_voice: false,
        fallback_voice_id: None,
        license_tag: "commercial-cleared".to_owned(),
    }];
    let edges = vec![
        BossPhaseTransitionEdge {
            from_stem_id: "boss_phase_1".to_owned(),
            to_stem_id: " boss_phase_1 ".to_owned(),
            phase_index: 1,
            crossfade_ms: 500,
            stinger_stem_id: None,
        },
        BossPhaseTransitionEdge {
            from_stem_id: " boss_phase_1".to_owned(),
            to_stem_id: "boss_phase_1".to_owned(),
            phase_index: 1,
            crossfade_ms: 500,
            stinger_stem_id: None,
        },
    ];
    let report = validate_audio_graph(&stems, &edges, DistributionProfile::Commercial);
    assert!(!report.passed);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.code == AudioIssueCode::EdgeSelfLoop)
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.code == AudioIssueCode::DuplicateTransitionEdge)
    );
}

#[test]
fn mesh_rig_skin_weight_diagnostic_is_pure_ascii_and_atlas_rejects_padding_overflow() {
    let spec = GltfVrmAssetSpec {
        asset_id: "rig.audit".to_owned(),
        meshes: Vec::new(),
        vertex_count: 0,
        triangle_count: 0,
        bones: Vec::new(),
        skin_samples: vec![VertexSkinSample {
            joints: [0, 0, 0, 0],
            weights: [0.5, 0.0, 0.0, 0.0],
        }],
        inverse_bind_matrices: Vec::new(),
        material_refs: Vec::new(),
        morph_targets: Vec::new(),
    };
    let report = validate_mesh_rig(&spec, &LodBudget::default());
    let mismatch = report
        .issues
        .iter()
        .find(|i| i.code == MeshIssueCode::SkinWeightSumMismatch)
        .expect("skin weight mismatch issue");
    assert!(
        mismatch.message.is_ascii(),
        "expected pure ASCII diagnostic, got: {}",
        mismatch.message
    );

    let overflow = pack_pot_atlas(
        &[AtlasRectInput {
            id: "huge".to_owned(),
            width: 16,
            height: 16,
            padding: u32::MAX,
        }],
        256,
    );
    assert!(overflow.is_err());
}
