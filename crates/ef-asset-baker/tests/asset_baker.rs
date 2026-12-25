//! Integration tests for `ef-asset-baker`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_asset_baker::{
    AssetBakeConfig, AssetBakeReport, AssetBakerError, BakeScope, BakedVrmRigBundle,
    KeyArtLayerBundle, VoiceboxPackManifest, bake_19bone_vrm_summon_glb, bake_layered_key_art,
    bake_set_production_assets, bake_voicebox_pack, records_to_asset_inputs,
};
use ef_asset_pipeline::{CraftTool, DistributionProfile, LodBudget, validate_mesh_rig};
use ef_card_assets::{GLB_CHUNK_BIN, GLB_CHUNK_JSON, GLB_MAGIC, GLB_VERSION};
use ef_hsr_sets::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, PENACONY_SET_SIZE, PENACONY_SET2_SIZE, PlanarSetId,
    XIANZHOU_LUOFU_SET_SIZE, all_hsr_card_records, amphoreus_set, penacony_full_set, penacony_set2,
    xianzhou_luofu_set,
};
use ef_rig_anim::HumanoidBone;
use serde_json::Value;

const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let id = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef_asset_baker_{label}_{pid}_{id}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn assert_valid_png_rgba8(bytes: &[u8], expected_w: u32, expected_h: u32) {
    assert!(bytes.len() > 33, "PNG too small");
    assert_eq!(&bytes[0..8], &PNG_SIG, "invalid PNG signature");
    assert_eq!(&bytes[12..16], b"IHDR", "missing IHDR chunk");
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    assert_eq!(width, expected_w);
    assert_eq!(height, expected_h);
    assert_eq!(bytes[24], 8, "bit depth must be 8");
    assert_eq!(bytes[25], 6, "color type must be RGBA");
}

fn assert_valid_pcm16_wav(bytes: &[u8], expected_sr: u32, expected_frames: u64) {
    assert!(bytes.len() >= 44, "WAV header truncated");
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    let audio_fmt = u16::from_le_bytes([bytes[20], bytes[21]]);
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
    let sr = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let bits = u16::from_le_bytes([bytes[34], bytes[35]]);
    let data_len = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    assert_eq!(audio_fmt, 1, "expected PCM format");
    assert_eq!(channels, 1, "expected mono");
    assert_eq!(sr, expected_sr);
    assert_eq!(bits, 16);
    assert_eq!(u64::from(data_len), expected_frames * 2);
    assert_eq!(bytes.len(), 44 + data_len as usize);
}

#[test]
fn records_bridge_covers_all_four_hsr_sets_316_cards() {
    let pen = records_to_asset_inputs(&penacony_full_set());
    let pe2 = records_to_asset_inputs(&penacony_set2());
    let xlu = records_to_asset_inputs(&xianzhou_luofu_set());
    let amp = records_to_asset_inputs(&amphoreus_set());
    let all = records_to_asset_inputs(&all_hsr_card_records());

    assert_eq!(pen.len(), PENACONY_SET_SIZE);
    assert_eq!(pe2.len(), PENACONY_SET2_SIZE);
    assert_eq!(xlu.len(), XIANZHOU_LUOFU_SET_SIZE);
    assert_eq!(amp.len(), AMPHOREUS_SET_SIZE);
    assert_eq!(all.len(), ALL_HSR_RECORDS_SIZE);
    assert_eq!(all.len(), 316);
}

#[test]
fn layered_key_art_emits_valid_png_layers_and_craft_plans() {
    let inputs = records_to_asset_inputs(&xianzhou_luofu_set());
    let sample = &inputs[0];
    let bundle_a = bake_layered_key_art(sample, 64, 90).expect("bake key art");
    let bundle_b = bake_layered_key_art(sample, 64, 90).expect("deterministic re-bake");

    assert_eq!(bundle_a, bundle_b, "key-art bake must be deterministic");
    assert_valid_png_rgba8(&bundle_a.albedo_png, 64, 90);
    assert_valid_png_rgba8(&bundle_a.roughness_png, 64, 90);
    assert_valid_png_rgba8(&bundle_a.metallic_png, 64, 90);

    let tools: Vec<CraftTool> = bundle_a.craft_plans.iter().map(|p| p.tool).collect();
    assert_eq!(
        tools,
        vec![
            CraftTool::TextureCraft,
            CraftTool::MaterialCraft,
            CraftTool::PhotoCraft,
        ]
    );
    assert!(bundle_a.craft_plans.iter().all(|p| p.offline_only));

    // Reject zero dimensions.
    let err = bake_layered_key_art(sample, 0, 90).expect_err("zero width must fail");
    assert!(matches!(err, AssetBakerError::InvalidConfig { .. }));

    // serde_json round-trip.
    let encoded = serde_json::to_string(&bundle_a).expect("serialize KeyArtLayerBundle");
    let decoded: KeyArtLayerBundle =
        serde_json::from_str(&encoded).expect("deserialize KeyArtLayerBundle");
    assert_eq!(decoded, bundle_a);
}

#[test]
fn vrm_19bone_glb_passes_validation_with_capsules_and_hosiery_sidecar() {
    let xlu_inputs = records_to_asset_inputs(&xianzhou_luofu_set());
    let fu_xuan = xlu_inputs
        .iter()
        .find(|i| i.spec.name == "Fu Xuan")
        .expect("Fu Xuan present in XLU");
    let jing_yuan = xlu_inputs
        .iter()
        .find(|i| i.spec.name == "Jing Yuan")
        .expect("Jing Yuan present in XLU");

    let bundle = bake_19bone_vrm_summon_glb(fu_xuan, 1.65).expect("bake Fu Xuan 19-bone GLB");
    assert!(bundle.validation_passed);
    assert_eq!(bundle.mesh_spec.bones.len(), 19);
    assert_eq!(bundle.mesh_spec.inverse_bind_matrices.len(), 19);
    assert_eq!(bundle.collider_capsules.len(), 8);
    assert!(
        bundle.hosiery_sidecar.is_some(),
        "expected descriptive hosiery key to yield validated sidecar"
    );

    // Explicitly re-run validate_mesh_rig.
    let report = validate_mesh_rig(&bundle.mesh_spec, &LodBudget::default());
    assert!(report.passed, "unexpected mesh issues: {:?}", report.issues);
    assert_eq!(report.bone_count, 19);

    // Verify skin weights sum to 1.0.
    for sample in &bundle.mesh_spec.skin_samples {
        let sum: f32 = sample.weights.iter().sum();
        assert!((sum - 1.0).abs() < 1.0e-4, "weight sum {sum} != 1.0");
    }

    // Verify GLB container framing and 4-byte chunk alignment.
    let glb = &bundle.glb_bytes;
    assert!(glb.len() >= 28);
    assert_eq!(
        u32::from_le_bytes([glb[0], glb[1], glb[2], glb[3]]),
        GLB_MAGIC
    );
    assert_eq!(
        u32::from_le_bytes([glb[4], glb[5], glb[6], glb[7]]),
        GLB_VERSION
    );
    let total_len = u32::from_le_bytes([glb[8], glb[9], glb[10], glb[11]]) as usize;
    assert_eq!(total_len, glb.len());

    let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    let json_type = u32::from_le_bytes([glb[16], glb[17], glb[18], glb[19]]);
    assert_eq!(json_type, GLB_CHUNK_JSON);
    assert_eq!(json_len % 4, 0, "JSON chunk must be 4-byte aligned");

    let json_end = 20 + json_len;
    let json_val: Value =
        serde_json::from_slice(&glb[20..json_end]).expect("valid glTF JSON chunk");
    let joints = json_val["skins"][0]["joints"]
        .as_array()
        .expect("joints array");
    assert_eq!(joints.len(), 19);
    assert_eq!(json_val["skins"][0]["skeleton"].as_u64(), Some(1));

    let nodes = json_val["nodes"].as_array().expect("nodes array");
    assert_eq!(nodes.len(), 20, "1 mesh node + 19 humanoid bone nodes");
    for (idx, bone) in HumanoidBone::ALL.iter().enumerate() {
        assert_eq!(nodes[idx + 1]["name"].as_str(), Some(bone.as_str()));
    }

    let bin_len = u32::from_le_bytes([
        glb[json_end],
        glb[json_end + 1],
        glb[json_end + 2],
        glb[json_end + 3],
    ]) as usize;
    let bin_type = u32::from_le_bytes([
        glb[json_end + 4],
        glb[json_end + 5],
        glb[json_end + 6],
        glb[json_end + 7],
    ]);
    assert_eq!(bin_type, GLB_CHUNK_BIN);
    assert_eq!(bin_len % 4, 0, "BIN chunk must be 4-byte aligned");
    assert_eq!(json_end + 8 + bin_len, glb.len());

    // Card without hosiery key omits sidecar cleanly.
    let no_hosiery = bake_19bone_vrm_summon_glb(jing_yuan, 1.72).expect("bake Jing Yuan GLB");
    assert!(no_hosiery.hosiery_sidecar.is_none());
    assert_eq!(no_hosiery.collider_capsules.len(), 8);

    // Invalid scale fails closed.
    let bad = bake_19bone_vrm_summon_glb(fu_xuan, -1.0).expect_err("negative scale must fail");
    assert!(matches!(bad, AssetBakerError::InvalidConfig { .. }));

    // serde_json round-trip.
    let encoded = serde_json::to_string(&bundle).expect("serialize BakedVrmRigBundle");
    let decoded: BakedVrmRigBundle =
        serde_json::from_str(&encoded).expect("deserialize BakedVrmRigBundle");
    assert_eq!(decoded, bundle);
}

#[test]
fn voicebox_pack_passes_non_commercial_and_fails_closed_commercial() {
    let inputs = records_to_asset_inputs(&amphoreus_set());
    let nc_dir_a = TempDirGuard::new("vb_nc_a");
    let nc_dir_b = TempDirGuard::new("vb_nc_b");
    let comm_dir = TempDirGuard::new("vb_comm");

    let manifest_a = bake_voicebox_pack(
        "AMP",
        &inputs,
        nc_dir_a.path(),
        24_000,
        DistributionProfile::NonCommercial,
    )
    .expect("NonCommercial Voicebox pack must pass");
    let manifest_b = bake_voicebox_pack(
        "AMP",
        &inputs,
        nc_dir_b.path(),
        24_000,
        DistributionProfile::NonCommercial,
    )
    .expect("deterministic re-bake must pass");

    assert!(manifest_a.validation_passed);
    assert!(!manifest_a.cues.is_empty());
    assert_eq!(manifest_a.pack_hash, manifest_b.pack_hash);
    assert_eq!(manifest_a.total_bytes, manifest_b.total_bytes);

    let first_cue = &manifest_a.cues[0];
    let wav_bytes = fs::read(nc_dir_a.path().join(&first_cue.cue_filename)).expect("read wav cue");
    assert_valid_pcm16_wav(&wav_bytes, 24_000, first_cue.frame_count);
    assert_eq!(first_cue.frame_count, 6_000);
    assert!(nc_dir_a.path().join("voicebox_manifest.json").exists());

    // serde_json round-trip.
    let json = serde_json::to_string(&manifest_a).expect("serialize VoiceboxPackManifest");
    let decoded: VoiceboxPackManifest =
        serde_json::from_str(&json).expect("deserialize VoiceboxPackManifest");
    assert_eq!(decoded, manifest_a);

    // Commercial gate MUST fail closed without emitting files.
    let comm_out = comm_dir.path().join("blocked_out");
    let err = bake_voicebox_pack(
        "AMP",
        &inputs,
        &comm_out,
        24_000,
        DistributionProfile::Commercial,
    )
    .expect_err("Commercial profile must fail closed on cloned voices");
    match err {
        AssetBakerError::AudioValidation {
            issues,
            blocked_commercial_stems,
            ..
        } => {
            assert!(issues > 0);
            assert!(!blocked_commercial_stems.is_empty());
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
    assert!(
        !comm_out.exists(),
        "Commercial rejection must not leave partial output directory"
    );
}

#[test]
fn batch_pipeline_bakes_pe2_xlu_amp_deterministically_with_serde_roundtrip() {
    let sets_and_scopes = [
        (PlanarSetId::PenaconySet2, BakeScope::Sample),
        (PlanarSetId::XianzhouLuofu, BakeScope::Mythics),
        (PlanarSetId::Amphoreus, BakeScope::Sample),
    ];

    for (set_id, scope) in sets_and_scopes {
        let cfg = AssetBakeConfig {
            art_width: 48,
            art_height: 68,
            vrm_scale: 1.65,
            sample_rate_hz: 24_000,
            scope,
            profile: DistributionProfile::NonCommercial,
        };

        let dir_a = TempDirGuard::new("batch_a");
        let dir_b = TempDirGuard::new("batch_b");

        let report_a = bake_set_production_assets(set_id, dir_a.path(), &cfg).expect("bake a");
        let report_b = bake_set_production_assets(set_id, dir_b.path(), &cfg).expect("bake b");

        assert!(report_a.passed);
        assert_eq!(report_a.set_code, set_id.as_code());
        assert_eq!(report_a.cards_baked, report_b.cards_baked);
        assert_eq!(report_a.key_art_pngs, report_a.cards_baked * 3);
        assert!(report_a.vrm_glbs_validated > 0);
        assert!(report_a.voicebox_cues > 0);
        assert!(report_a.total_bytes > 0);
        assert_eq!(
            report_a.bake_hash,
            report_b.bake_hash,
            "bake_hash must be repeatable across tempdirs for {}",
            set_id.as_code()
        );
        assert!(dir_a.path().join("bake_report.json").exists());

        // Check XLU Mythics includes hosiery sidecars (Fu Xuan, Jingliu, Kafka, etc.).
        if set_id == PlanarSetId::XianzhouLuofu {
            assert!(
                report_a.hosiery_sidecars > 0,
                "expected XLU Mythics to bake hosiery sidecars"
            );
        }

        // serde_json round-trip on config and report.
        let cfg_json = serde_json::to_string(&cfg).expect("serialize AssetBakeConfig");
        let cfg_back: AssetBakeConfig =
            serde_json::from_str(&cfg_json).expect("deserialize AssetBakeConfig");
        assert_eq!(cfg_back, cfg);

        let rep_json = serde_json::to_string(&report_a).expect("serialize AssetBakeReport");
        let rep_back: AssetBakeReport =
            serde_json::from_str(&rep_json).expect("deserialize AssetBakeReport");
        assert_eq!(rep_back, report_a);
        println!(
            "BAKE set={} scope={scope:?} cards={} pngs={} glbs={} cues={} hosiery={} bytes={} hash=0x{:016x}",
            report_a.set_code,
            report_a.cards_baked,
            report_a.key_art_pngs,
            report_a.vrm_glbs_validated,
            report_a.voicebox_cues,
            report_a.hosiery_sidecars,
            report_a.total_bytes,
            report_a.bake_hash,
        );
    }
}

#[test]
fn all_316_hsr_humanoid_cards_bake_valid_19bone_vrm_and_hosiery_sidecars() {
    let all = records_to_asset_inputs(&all_hsr_card_records());
    assert_eq!(all.len(), ALL_HSR_RECORDS_SIZE);

    let mut rigs = 0_usize;
    let mut hosiery = 0_usize;
    for input in &all {
        if input.summon_kind.requires_humanoid_rig() {
            let bundle = bake_19bone_vrm_summon_glb(input, 1.65)
                .unwrap_or_else(|err| panic!("failed VRM bake for {}: {err}", input.spec.id));
            assert!(bundle.validation_passed);
            assert_eq!(bundle.mesh_spec.bones.len(), 19);
            assert_eq!(bundle.collider_capsules.len(), 8);
            rigs += 1;
            if input.hosiery_preset_key.is_some() {
                assert!(
                    bundle.hosiery_sidecar.is_some(),
                    "missing hosiery sidecar for {}",
                    input.spec.id
                );
                hosiery += 1;
            }
        }
    }
    assert!(rigs > 0);
    assert!(hosiery > 0);
    println!("ALL_316 rigs_validated={rigs} hosiery_sidecars={hosiery}");
}
