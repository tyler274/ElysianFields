//! Integration tests for `ef-asset-pipeline`.

use std::collections::BTreeMap;

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, ArtifactOutputSpec, AssetPipelineError, AssetPipelineManifest,
    AtlasRectInput, AudioIssueCode, AudioStemSpec, BoneDef, BossPhaseTransitionEdge,
    CompressionFormat, CraftJobRequest, CraftTool, DistributionProfile, GltfVrmAssetSpec,
    HosierySidecarSpec, HumanoidSlot, InvocationMode, LodBudget, MaterialIssueCode,
    MaterialManifest, MeshIssueCode, MeshPrimitiveSpec, PbrChannelKind, PbrChannelSpec, StemKind,
    VertexSkinSample, build_craft_plan, pack_pot_atlas, pack_pot_atlas_with_format,
    validate_asset_manifest, validate_logical_asset_key, validate_material_manifest,
    validate_mesh_rig,
};
use ef_cloth_hair_sim::{HosieryPreset, evaluate_hosiery_transmittance};

const IDENTITY_4X4: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn valid_vrm_spec() -> GltfVrmAssetSpec {
    let bones = vec![
        BoneDef {
            name: "hips".to_owned(),
            parent_index: None,
            humanoid_slot: Some(HumanoidSlot::Hips),
        },
        BoneDef {
            name: "spine".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::Spine),
        },
        BoneDef {
            name: "head".to_owned(),
            parent_index: Some(1),
            humanoid_slot: Some(HumanoidSlot::Head),
        },
        BoneDef {
            name: "left_upper_leg".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::LeftUpperLeg),
        },
        BoneDef {
            name: "right_upper_leg".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::RightUpperLeg),
        },
    ];
    let bone_count = bones.len();

    GltfVrmAssetSpec {
        asset_id: "hero_avatar_lod0".to_owned(),
        meshes: vec![MeshPrimitiveSpec {
            name: "body".to_owned(),
            vertex_count: 1_200,
            triangle_count: 800,
            material_ref: "mat_body".to_owned(),
            morph_target_count: 8,
        }],
        vertex_count: 1_200,
        triangle_count: 800,
        bones,
        skin_samples: vec![
            VertexSkinSample {
                joints: [0, 1, 0, 0],
                weights: [0.6, 0.4, 0.0, 0.0],
            },
            VertexSkinSample {
                joints: [2, 1, 3, 4],
                weights: [0.5, 0.25, 0.15, 0.10],
            },
        ],
        inverse_bind_matrices: vec![IDENTITY_4X4; bone_count],
        material_refs: vec!["mat_body".to_owned()],
        morph_targets: vec!["blink".to_owned(), "smile".to_owned()],
    }
}

fn valid_hosiery_material(preset: HosieryPreset) -> MaterialManifest {
    let params = preset.optical_params();
    let sample = evaluate_hosiery_transmittance(1.0, 1.0, &params);
    MaterialManifest {
        material_id: "mat_hosiery".to_owned(),
        pbr_channels: vec![
            PbrChannelSpec {
                channel: PbrChannelKind::BaseColor,
                asset_key: "textures/hosiery_base.ktx2".to_owned(),
                compression: CompressionFormat::Ktx2Uastc,
                srgb: true,
                min_dim: 512,
                max_dim: 2048,
            },
            PbrChannelSpec {
                channel: PbrChannelKind::Normal,
                asset_key: "textures/hosiery_normal.ktx2".to_owned(),
                compression: CompressionFormat::Bc7Linear,
                srgb: false,
                min_dim: 512,
                max_dim: 2048,
            },
        ],
        hosiery: Some(HosierySidecarSpec {
            preset: Some(preset),
            optical_params: params,
            min_transmittance: (sample.transmittance - 0.05).max(0.0),
            max_transmittance: (sample.transmittance + 0.05).min(1.0),
            max_absorption_sigma: 64.0,
            guide_buffer_checksum: 0x9E37_79B9_7F4A_7C15,
            guide_buffer_len: 1_024,
        }),
        compression_profile: CompressionFormat::Ktx2Uastc,
    }
}

fn sample_stem(id: &str, kind: StemKind, cloned_voice: bool, license_tag: &str) -> AudioStemSpec {
    let (loop_start_frame, loop_end_frame) = match kind {
        StemKind::MusicLoop | StemKind::AmbienceBed => (Some(4_800), Some(480_000)),
        _ => (None, None),
    };
    AudioStemSpec {
        id: id.to_owned(),
        kind,
        sample_rate_hz: 48_000,
        channels: 2,
        frame_count: 480_000,
        loop_start_frame,
        loop_end_frame,
        target_lufs: -16.0,
        peak_dbtp: -1.5,
        cloned_voice,
        fallback_voice_id: None,
        license_tag: license_tag.to_owned(),
    }
}

fn sample_craft_request() -> CraftJobRequest {
    let mut parameters = BTreeMap::new();
    let _ = parameters.insert("atlas_max_dim".to_owned(), "2048".to_owned());
    let _ = parameters.insert("format".to_owned(), "ktx2_uastc".to_owned());

    CraftJobRequest {
        job_id: "bake-hero-atlas-01".to_owned(),
        tool: CraftTool::TextureCraft,
        mode: InvocationMode::CliArgs,
        action: "pack_atlas".to_owned(),
        input_keys: vec![
            "characters/hero/albedo.png".to_owned(),
            "characters/hero/normal.png".to_owned(),
        ],
        output_specs: vec![ArtifactOutputSpec {
            logical_path: "baked/hero_atlas.ktx2".to_owned(),
            format: "ktx2".to_owned(),
            expected_compression: Some(CompressionFormat::Ktx2Uastc),
        }],
        parameters,
        deterministic_seed: 42_001,
    }
}

#[test]
fn valid_vrm_mesh_rig_passes() {
    let spec = valid_vrm_spec();
    let report = validate_mesh_rig(&spec, &LodBudget::default());
    assert!(
        report.passed,
        "expected pass, got issues: {:?}",
        report.issues
    );
    assert!(report.missing_humanoid_slots.is_empty());
    assert_eq!(report.total_vertices, 1_200);
    assert_eq!(report.total_triangles, 800);
    assert_eq!(report.bone_count, 5);
}

#[test]
fn mesh_rig_detects_skinning_cycle_ibm_and_missing_slot() {
    let mut spec = valid_vrm_spec();
    // Break weight sum, introduce negative weight, and set OOB joint index.
    spec.skin_samples[0].weights = [0.6, 0.5, 0.0, 0.0];
    spec.skin_samples[1].joints[2] = 99;
    spec.skin_samples[1].weights = [-0.1, 0.5, 0.4, 0.2];
    // Introduce parent cycle: hips (0) -> spine (1) -> hips (0).
    spec.bones[0].parent_index = Some(1);
    // Drop required core slot LeftUpperLeg.
    spec.bones[3].humanoid_slot = None;
    // Singular inverse bind matrix on bone 2.
    spec.inverse_bind_matrices[2] = [[0.0; 4]; 4];
    // Exceed vertex budget.
    let budget = LodBudget {
        max_vertices: 500,
        ..LodBudget::default()
    };

    let report = validate_mesh_rig(&spec, &budget);
    assert!(!report.passed);
    assert!(
        report
            .missing_humanoid_slots
            .contains(&HumanoidSlot::LeftUpperLeg)
    );

    let codes: Vec<MeshIssueCode> = report.issues.iter().map(|i| i.code).collect();
    assert!(codes.contains(&MeshIssueCode::SkinWeightSumMismatch));
    assert!(codes.contains(&MeshIssueCode::JointOutOfBounds));
    assert!(codes.contains(&MeshIssueCode::InvalidSkinWeight));
    assert!(codes.contains(&MeshIssueCode::BoneHierarchyCycle));
    assert!(codes.contains(&MeshIssueCode::MissingHumanoidSlot));
    assert!(codes.contains(&MeshIssueCode::InvalidInverseBindMatrix));
    assert!(codes.contains(&MeshIssueCode::VertexBudgetExceeded));
}

#[test]
fn pot_atlas_packing_is_deterministic_non_overlapping_and_pot() {
    let inputs_a = vec![
        AtlasRectInput {
            id: "cape".to_owned(),
            width: 120,
            height: 200,
            padding: 2,
        },
        AtlasRectInput {
            id: "badge".to_owned(),
            width: 64,
            height: 64,
            padding: 2,
        },
        AtlasRectInput {
            id: "hair".to_owned(),
            width: 180,
            height: 128,
            padding: 4,
        },
        AtlasRectInput {
            id: "eye".to_owned(),
            width: 64,
            height: 64,
            padding: 2,
        },
    ];
    let mut inputs_b = inputs_a.clone();
    inputs_b.reverse();

    let layout_a = pack_pot_atlas(&inputs_a, 1024).expect("atlas pack should succeed");
    let layout_b = pack_pot_atlas_with_format(&inputs_b, 1024, CompressionFormat::Ktx2Uastc)
        .expect("reversed atlas pack should succeed");

    assert_eq!(layout_a, layout_b);
    assert!(layout_a.atlas_width.is_power_of_two());
    assert!(layout_a.atlas_height.is_power_of_two());
    assert!(layout_a.utilization > 0.0 && layout_a.utilization <= 1.0);
    assert_eq!(layout_a.rects.len(), 4);

    // Verify deterministic order (height desc, id asc) and zero overlap including padding.
    assert_eq!(layout_a.rects[0].id, "cape");
    assert_eq!(layout_a.rects[1].id, "hair");
    assert_eq!(layout_a.rects[2].id, "badge");
    assert_eq!(layout_a.rects[3].id, "eye");

    for (i, a) in layout_a.rects.iter().enumerate() {
        assert!(a.uv_min[0] >= 0.0 && a.uv_min[1] >= 0.0);
        assert!(a.uv_max[0] <= 1.0 && a.uv_max[1] <= 1.0);
        assert!(a.uv_min[0] < a.uv_max[0] && a.uv_min[1] < a.uv_max[1]);

        let ax0 = a.x - a.padding;
        let ay0 = a.y - a.padding;
        let ax1 = a.x + a.width + a.padding;
        let ay1 = a.y + a.height + a.padding;
        assert!(ax1 <= layout_a.atlas_width && ay1 <= layout_a.atlas_height);

        for b in layout_a.rects.iter().skip(i + 1) {
            let bx0 = b.x - b.padding;
            let by0 = b.y - b.padding;
            let bx1 = b.x + b.width + b.padding;
            let by1 = b.y + b.height + b.padding;
            let overlaps = ax0 < bx1 && ax1 > bx0 && ay0 < by1 && ay1 > by0;
            assert!(!overlaps, "rects '{}' and '{}' overlap", a.id, b.id);
        }
    }
}

#[test]
fn pot_atlas_rejects_overflow_and_invalid_max_dim() {
    let inputs = vec![AtlasRectInput {
        id: "huge".to_owned(),
        width: 300,
        height: 128,
        padding: 4,
    }];
    let err = pack_pot_atlas(&inputs, 256).expect_err("should overflow 256x256");
    assert!(matches!(err, AssetPipelineError::AtlasOverflow { .. }));

    let cfg_err = pack_pot_atlas(&inputs, 300).expect_err("non-PoT max_dim must fail");
    assert!(matches!(cfg_err, AssetPipelineError::InvalidAtlasConfig(_)));

    let empty = pack_pot_atlas(&[], 512).expect("empty atlas yields 1x1 PoT");
    assert_eq!(empty.atlas_width, 1);
    assert_eq!(empty.atlas_height, 1);
    assert!(empty.rects.is_empty());
}

#[test]
fn material_and_hosiery_sidecar_validation() {
    let sheer =
        validate_material_manifest(&valid_hosiery_material(HosieryPreset::Denier15SheerSilk));
    assert!(
        sheer.passed,
        "expected sheer hosiery pass: {:?}",
        sheer.issues
    );
    assert!(sheer.evaluated_rest_transmittance.is_some());

    let fishnet = validate_material_manifest(&valid_hosiery_material(HosieryPreset::FishnetFine));
    assert!(
        fishnet.passed,
        "expected fishnet hosiery pass: {:?}",
        fishnet.issues
    );

    let mut broken = valid_hosiery_material(HosieryPreset::FishnetWide);
    broken.pbr_channels[1].srgb = true; // Normal map must be linear.
    let hosiery = broken.hosiery.as_mut().expect("hosiery present");
    hosiery.optical_params.denier = -5.0;
    hosiery.optical_params.extinction_sigma = 999.0;
    hosiery.optical_params.cord_radius_mm = hosiery.optical_params.lattice_pitch_mm;
    hosiery.guide_buffer_checksum = 0;

    let report = validate_material_manifest(&broken);
    assert!(!report.passed);
    let codes: Vec<MaterialIssueCode> = report.issues.iter().map(|i| i.code).collect();
    assert!(codes.contains(&MaterialIssueCode::ColorSpaceMismatch));
    assert!(codes.contains(&MaterialIssueCode::InvalidHosieryDenier));
    assert!(codes.contains(&MaterialIssueCode::InvalidHosieryAbsorption));
    assert!(codes.contains(&MaterialIssueCode::InvalidHosieryWeave));
    assert!(codes.contains(&MaterialIssueCode::InvalidGuideChecksum));
}

#[test]
fn audio_graph_loop_edges_and_commercial_gate() {
    let music_p1 = sample_stem("boss_p1", StemKind::MusicLoop, false, "commercial-cleared");
    let music_p2 = sample_stem("boss_p2", StemKind::MusicLoop, false, "commercial-cleared");
    let stinger = sample_stem(
        "break_stinger",
        StemKind::SfxOneShot,
        false,
        "commercial-cleared",
    );
    let mut cloned = sample_stem(
        "vo_hero_cloned",
        StemKind::VoiceLine,
        true,
        "non-commercial-only",
    );
    let fallback = sample_stem(
        "vo_hero_synth",
        StemKind::VoiceLine,
        false,
        "commercial-cleared",
    );

    let edges = vec![BossPhaseTransitionEdge {
        from_stem_id: "boss_p1".to_owned(),
        to_stem_id: "boss_p2".to_owned(),
        phase_index: 2,
        crossfade_ms: 1_200,
        stinger_stem_id: Some("break_stinger".to_owned()),
    }];

    // NonCommercial allows cloned voices without fallback.
    let stems_no_fb = vec![
        music_p1.clone(),
        music_p2.clone(),
        stinger.clone(),
        cloned.clone(),
    ];
    let nc_report = ef_asset_pipeline::validate_audio_graph(
        &stems_no_fb,
        &edges,
        DistributionProfile::NonCommercial,
    );
    assert!(nc_report.passed, "expected NC pass: {:?}", nc_report.issues);

    // Commercial fails closed when cloned voice lacks a non-cloned fallback.
    let com_blocked = ef_asset_pipeline::validate_audio_graph(
        &stems_no_fb,
        &edges,
        DistributionProfile::Commercial,
    );
    assert!(!com_blocked.passed);
    assert_eq!(com_blocked.blocked_commercial_stems, vec!["vo_hero_cloned"]);
    assert!(
        com_blocked
            .issues
            .iter()
            .any(|i| i.code == AudioIssueCode::CommercialLicenseBlocked)
    );

    // Commercial passes once cloned voice points to an existing non-cloned cleared fallback.
    cloned.fallback_voice_id = Some("vo_hero_synth".to_owned());
    let stems_with_fb = vec![music_p1, music_p2, stinger, cloned, fallback];
    let com_cleared = ef_asset_pipeline::validate_audio_graph(
        &stems_with_fb,
        &edges,
        DistributionProfile::Commercial,
    );
    assert!(
        com_cleared.passed,
        "expected cleared commercial pass: {:?}",
        com_cleared.issues
    );
    assert!(com_cleared.blocked_commercial_stems.is_empty());
}

#[test]
fn audio_graph_catches_invalid_loops_loudness_and_edges() {
    let mut bad_loop = sample_stem(
        "amb_bad",
        StemKind::AmbienceBed,
        false,
        "commercial-cleared",
    );
    bad_loop.loop_start_frame = Some(500);
    bad_loop.loop_end_frame = Some(500); // start >= end
    bad_loop.sample_rate_hz = 0;
    bad_loop.peak_dbtp = 0.2; // above -0.5 dBTP headroom ceiling

    let edges = vec![BossPhaseTransitionEdge {
        from_stem_id: "amb_bad".to_owned(),
        to_stem_id: "missing_stem".to_owned(),
        phase_index: 1,
        crossfade_ms: 400,
        stinger_stem_id: None,
    }];

    let report = ef_asset_pipeline::validate_audio_graph(
        &[bad_loop],
        &edges,
        DistributionProfile::Commercial,
    );
    assert!(!report.passed);
    let codes: Vec<AudioIssueCode> = report.issues.iter().map(|i| i.code).collect();
    assert!(codes.contains(&AudioIssueCode::InvalidLoopRange));
    assert!(codes.contains(&AudioIssueCode::InvalidSampleRate));
    assert!(codes.contains(&AudioIssueCode::InsufficientHeadroom));
    assert!(codes.contains(&AudioIssueCode::EdgeUnknownStem));
}

#[test]
fn craft_bridge_builds_typed_offline_plans_and_rejects_traversal() {
    for tool in CraftTool::ALL {
        let mut req = sample_craft_request();
        req.tool = tool;
        let plan = build_craft_plan(&req).expect("valid craft plan");
        assert!(plan.offline_only);
        assert_eq!(plan.program, tool.program_name());
        assert_eq!(plan.mcp_method, "tools/call");
        assert_eq!(plan.deterministic_seed, 42_001);
        assert!(plan.args.contains(&"--offline".to_owned()));
        assert_eq!(plan.mcp_params["name"].as_str(), Some(tool.mcp_tool_name()));
        assert_eq!(
            plan.mcp_params["arguments"]["offline_only"].as_bool(),
            Some(true)
        );
    }

    let unsafe_keys = [
        "",
        "  leading/space.png",
        "../secret.png",
        "textures/../../etc/passwd",
        "textures/./file.png",
        "/absolute/path.png",
        "C:/windows/path.png",
        "textures/bad;rm.png",
        "textures/bad|cat.png",
        "textures/$(whoami).png",
        "textures/null\0byte.png",
        "textures/new\nline.png",
        "textures/back\\slash.png",
    ];
    for key in unsafe_keys {
        let err = validate_logical_asset_key(key)
            .expect_err(&format!("key '{key:?}' should be rejected"));
        assert!(matches!(err, AssetPipelineError::InvalidAssetKey { .. }));

        let mut req = sample_craft_request();
        req.input_keys = vec![key.to_owned()];
        assert!(build_craft_plan(&req).is_err());
    }
}

#[test]
fn unified_manifest_validation_and_serde_json_round_trip() {
    let manifest = AssetPipelineManifest {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        bundle_id: "bundle_stage_demo".to_owned(),
        lod_budget: LodBudget::default(),
        meshes: vec![valid_vrm_spec()],
        atlas_inputs: vec![
            AtlasRectInput {
                id: "ui_card".to_owned(),
                width: 256,
                height: 256,
                padding: 4,
            },
            AtlasRectInput {
                id: "ui_icon".to_owned(),
                width: 64,
                height: 64,
                padding: 2,
            },
        ],
        atlas_max_dim: 1024,
        atlas_compression: CompressionFormat::Ktx2Uastc,
        materials: vec![valid_hosiery_material(HosieryPreset::Denier15SheerSilk)],
        audio_stems: vec![
            sample_stem("bgm_p1", StemKind::MusicLoop, false, "commercial-cleared"),
            sample_stem("bgm_p2", StemKind::MusicLoop, false, "commercial-cleared"),
            sample_stem("vo_clone", StemKind::VoiceLine, true, "non-commercial-only"),
        ],
        boss_phase_edges: vec![BossPhaseTransitionEdge {
            from_stem_id: "bgm_p1".to_owned(),
            to_stem_id: "bgm_p2".to_owned(),
            phase_index: 2,
            crossfade_ms: 1_000,
            stinger_stem_id: None,
        }],
        craft_requests: vec![sample_craft_request()],
    };

    let json = serde_json::to_string_pretty(&manifest).expect("manifest serializes");
    let decoded: AssetPipelineManifest =
        serde_json::from_str(&json).expect("manifest deserializes");
    assert_eq!(manifest, decoded);

    let nc_summary = validate_asset_manifest(&decoded, DistributionProfile::NonCommercial);
    assert!(
        nc_summary.passed,
        "expected NC summary pass: {nc_summary:?}"
    );
    assert_eq!(nc_summary.total_issues, 0);
    assert!(nc_summary.atlas_layout.is_some());
    assert_eq!(nc_summary.craft_plans.len(), 1);

    let com_summary = validate_asset_manifest(&decoded, DistributionProfile::Commercial);
    assert!(!com_summary.passed);
    assert_eq!(com_summary.total_issues, 1);
    assert_eq!(
        com_summary.audio_report.blocked_commercial_stems,
        vec!["vo_clone"]
    );
}
