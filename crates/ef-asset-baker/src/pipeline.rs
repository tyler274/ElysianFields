//! End-to-end deterministic production asset baking pipeline across all 4 HSR sets
//! (`PEN`, `PE2`, `XLU`, `AMP`).

use std::fs;
use std::path::Path;

use ef_asset_pipeline::DistributionProfile;
use ef_card_assets::{CardAssetInput, penacony_record_to_asset_input, sanitize_card_id};
use ef_hsr_sets::{CardRarity, PenaconyCardRecord, PlanarSetId, records_for_planar_set};
use serde::{Deserialize, Serialize};

use crate::error::AssetBakerError;
use crate::key_art::{MAX_KEY_ART_DIM, bake_layered_key_art};
use crate::voicebox_baker::{MAX_VOICE_SAMPLE_RATE_HZ, bake_voicebox_pack};
use crate::vrm_rig_baker::{MAX_VRM_SCALE, bake_19bone_vrm_summon_glb};

const SAMPLE_CARD_LIMIT: usize = 6;
const FNV_OFFSET_BASIS: u64 = ef_core::digest::FNV1A_OFFSET_BASIS_64;

/// Selection scope controlling how many cards in a planar set are baked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BakeScope {
    /// Bake only `CardRarity::Mythic` cards in the set.
    Mythics,
    /// Bake a deterministic representative sample (up to 6 cards) in the set.
    Sample,
    /// Bake every card in the set.
    Full,
}

/// Configuration parameters controlling production asset baking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetBakeConfig {
    /// Width of baked layered key-art and PBR foil PNGs in pixels.
    pub art_width: u32,
    /// Height of baked layered key-art and PBR foil PNGs in pixels.
    pub art_height: u32,
    /// Target height scale in meters passed to `HumanoidSkeleton::standard_vrm_skeleton`.
    pub vrm_scale: f32,
    /// Audio sample rate in Hertz for baked Voicebox `.wav` cues.
    pub sample_rate_hz: u32,
    /// Card selection scope (`Mythics`, `Sample`, or `Full`).
    pub scope: BakeScope,
    /// Distribution licensing profile enforced on Voicebox cues.
    pub profile: DistributionProfile,
}

impl Default for AssetBakeConfig {
    fn default() -> Self {
        Self {
            art_width: 128,
            art_height: 179,
            vrm_scale: 1.65,
            sample_rate_hz: 24_000,
            scope: BakeScope::Sample,
            profile: DistributionProfile::NonCommercial,
        }
    }
}

impl AssetBakeConfig {
    /// Validates all numeric bounds before baking starts.
    pub fn validate(&self) -> Result<(), AssetBakerError> {
        if self.art_width == 0
            || self.art_height == 0
            || self.art_width > MAX_KEY_ART_DIM
            || self.art_height > MAX_KEY_ART_DIM
        {
            return Err(AssetBakerError::InvalidConfig {
                reason: format!(
                    "art dimensions must be in 1..={MAX_KEY_ART_DIM}, got {}x{}",
                    self.art_width, self.art_height
                ),
            });
        }
        if !self.vrm_scale.is_finite() || self.vrm_scale <= 0.0 || self.vrm_scale > MAX_VRM_SCALE {
            return Err(AssetBakerError::InvalidConfig {
                reason: format!(
                    "vrm_scale must be finite in (0.0, {MAX_VRM_SCALE}], got {}",
                    self.vrm_scale
                ),
            });
        }
        if self.sample_rate_hz == 0 || self.sample_rate_hz > MAX_VOICE_SAMPLE_RATE_HZ {
            return Err(AssetBakerError::InvalidConfig {
                reason: format!(
                    "sample_rate_hz must be in 1..={MAX_VOICE_SAMPLE_RATE_HZ}, got {}",
                    self.sample_rate_hz
                ),
            });
        }
        Ok(())
    }
}

/// Summary report emitted to `<out_dir>/bake_report.json` after baking a planar set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetBakeReport {
    /// Uppercase planar set code (`PEN`, `PE2`, `XLU`, or `AMP`).
    pub set_code: String,
    /// Total cards baked according to `scope`.
    pub cards_baked: usize,
    /// Total key-art and PBR foil PNG files written (albedo, roughness, metallic per card).
    pub key_art_pngs: usize,
    /// Total 19-bone VRM summon `.glb` rigs baked and validated.
    pub vrm_glbs_validated: usize,
    /// Total Voicebox `.wav` cue files emitted.
    pub voicebox_cues: usize,
    /// Total validated `HosierySidecarSpec` JSON sidecars emitted.
    pub hosiery_sidecars: usize,
    /// Total bytes across all baked binary/JSON artifacts recorded by the pipeline.
    pub total_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest covering all baked artifact bytes.
    pub bake_hash: u64,
    /// `true` when all mesh, hosiery, and audio validations passed.
    pub passed: bool,
}

/// Converts any [`PenaconyCardRecord`] slice (`PEN`, `PE2`, `XLU`, `AMP`) into
/// [`CardAssetInput`] records preserving all authored descriptors.
#[must_use]
pub fn records_to_asset_inputs(records: &[PenaconyCardRecord]) -> Vec<CardAssetInput> {
    records.iter().map(penacony_record_to_asset_input).collect()
}

/// Bakes layered key-art PNGs + PBR foil maps, validated 19-bone VRM `.glb` summon rigs
/// (with 8 cloth-collider capsules and optional hosiery sidecars), and an offline Voicebox
/// line pack for `set_id` under `out_dir`.
pub fn bake_set_production_assets(
    set_id: PlanarSetId,
    out_dir: &Path,
    cfg: &AssetBakeConfig,
) -> Result<AssetBakeReport, AssetBakerError> {
    cfg.validate()?;

    let set_code = set_id.as_code().to_owned();
    let all_records = records_for_planar_set(set_id);
    let selected: Vec<PenaconyCardRecord> = select_records(all_records, cfg.scope);
    let inputs = records_to_asset_inputs(&selected);

    // Fail closed on Commercial licensing checks before writing key-art or VRM outputs.
    let voicebox_dir = out_dir.join("voicebox");
    let voicebox_manifest = bake_voicebox_pack(
        &set_code,
        &inputs,
        &voicebox_dir,
        cfg.sample_rate_hz,
        cfg.profile,
    )?;

    for sub in ["key_art", "vrm", "sidecars"] {
        let dir = out_dir.join(sub);
        fs::create_dir_all(&dir).map_err(|source| AssetBakerError::Io {
            path: sub.to_owned(),
            source,
        })?;
    }

    let mut key_art_pngs = 0_usize;
    let mut vrm_glbs_validated = 0_usize;
    let mut hosiery_sidecars = 0_usize;
    let mut total_bytes = voicebox_manifest.total_bytes;
    let mut bake_hash = FNV_OFFSET_BASIS;
    bake_hash = ef_core::digest::fnv1a_64_update(bake_hash, set_code.as_bytes());
    bake_hash =
        ef_core::digest::fnv1a_64_update(bake_hash, &voicebox_manifest.pack_hash.to_le_bytes());

    for input in &inputs {
        let safe_id = sanitize_card_id(input.spec.id.as_str());
        bake_hash = ef_core::digest::fnv1a_64_update(bake_hash, safe_id.as_bytes());

        // 1. Multi-layer key-art PNGs + PBR foil maps + Craft plans.
        let art = bake_layered_key_art(input, cfg.art_width, cfg.art_height)?;
        let albedo_rel = format!("key_art/{safe_id}_albedo.png");
        let rough_rel = format!("key_art/{safe_id}_roughness.png");
        let metal_rel = format!("key_art/{safe_id}_metallic.png");
        let plans_rel = format!("sidecars/{safe_id}_craft_plans.json");

        write_bytes(out_dir, &albedo_rel, &art.albedo_png)?;
        write_bytes(out_dir, &rough_rel, &art.roughness_png)?;
        write_bytes(out_dir, &metal_rel, &art.metallic_png)?;

        let plans_json = serde_json::to_vec_pretty(&art.craft_plans).map_err(|source| {
            AssetBakerError::Serialization {
                context: format!("craft plans '{safe_id}'"),
                source,
            }
        })?;
        write_bytes(out_dir, &plans_rel, &plans_json)?;

        key_art_pngs += 3;
        for chunk in [
            art.albedo_png.as_slice(),
            art.roughness_png.as_slice(),
            art.metallic_png.as_slice(),
            plans_json.as_slice(),
        ] {
            bake_hash = ef_core::digest::fnv1a_64_update(bake_hash, chunk);
            total_bytes = total_bytes.saturating_add(chunk.len() as u64);
        }

        // 2. 19-bone VRM glTF 2.0 summon rig + 8 capsules + optional hosiery sidecar.
        if input.summon_kind.requires_humanoid_rig() {
            let rig = bake_19bone_vrm_summon_glb(input, cfg.vrm_scale)?;
            let glb_rel = format!("vrm/{safe_id}_19bone.glb");
            let capsules_rel = format!("sidecars/{safe_id}_capsules.json");

            write_bytes(out_dir, &glb_rel, &rig.glb_bytes)?;
            let capsules_json =
                serde_json::to_vec_pretty(&rig.collider_capsules).map_err(|source| {
                    AssetBakerError::Serialization {
                        context: format!("capsules '{safe_id}'"),
                        source,
                    }
                })?;
            write_bytes(out_dir, &capsules_rel, &capsules_json)?;

            bake_hash = ef_core::digest::fnv1a_64_update(bake_hash, &rig.glb_bytes);
            bake_hash = ef_core::digest::fnv1a_64_update(bake_hash, &capsules_json);
            total_bytes = total_bytes
                .saturating_add(rig.glb_bytes.len() as u64)
                .saturating_add(capsules_json.len() as u64);

            if rig.validation_passed {
                vrm_glbs_validated += 1;
            }

            if let Some(hosiery) = &rig.hosiery_sidecar {
                let hosiery_rel = format!("sidecars/{safe_id}_hosiery.json");
                let hosiery_json = serde_json::to_vec_pretty(hosiery).map_err(|source| {
                    AssetBakerError::Serialization {
                        context: format!("hosiery sidecar '{safe_id}'"),
                        source,
                    }
                })?;
                write_bytes(out_dir, &hosiery_rel, &hosiery_json)?;
                bake_hash = ef_core::digest::fnv1a_64_update(bake_hash, &hosiery_json);
                total_bytes = total_bytes.saturating_add(hosiery_json.len() as u64);
                hosiery_sidecars += 1;
            }
        }
    }

    let report = AssetBakeReport {
        set_code,
        cards_baked: inputs.len(),
        key_art_pngs,
        vrm_glbs_validated,
        voicebox_cues: voicebox_manifest.cues.len(),
        hosiery_sidecars,
        total_bytes,
        bake_hash,
        passed: voicebox_manifest.validation_passed,
    };

    let report_json =
        serde_json::to_vec_pretty(&report).map_err(|source| AssetBakerError::Serialization {
            context: "bake_report.json".to_owned(),
            source,
        })?;
    write_bytes(out_dir, "bake_report.json", &report_json)?;

    Ok(report)
}

fn select_records(records: Vec<PenaconyCardRecord>, scope: BakeScope) -> Vec<PenaconyCardRecord> {
    match scope {
        BakeScope::Mythics => records
            .into_iter()
            .filter(|rec| rec.spec.rarity == CardRarity::Mythic)
            .collect(),
        BakeScope::Sample => records.into_iter().take(SAMPLE_CARD_LIMIT).collect(),
        BakeScope::Full => records,
    }
}

fn write_bytes(out_dir: &Path, rel_path: &str, bytes: &[u8]) -> Result<(), AssetBakerError> {
    let target = out_dir.join(rel_path);
    fs::write(&target, bytes).map_err(|source| AssetBakerError::Io {
        path: rel_path.to_owned(),
        source,
    })
}
