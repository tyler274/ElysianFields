//! End-to-end deterministic card set asset build pipeline and manifest emission.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use ef_asset_pipeline::{
    AtlasLayout, AudioValidationReport, GltfVrmAssetSpec, LodBudget, MaterialManifest,
    ToolInvocationPlan, validate_audio_graph, validate_material_manifest, validate_mesh_rig,
};
use serde::{Deserialize, Serialize};

use crate::error::CardAssetError;
use crate::gen_2d::{
    build_card_craft_plans, pack_card_atlas, render_card_svg, render_card_thumbnail_png,
    render_foil_mask_png,
};
use crate::gen_3d::{
    VfxBindingMeta, build_material_manifest, build_vfx_binding, generate_card_slab_glb,
    generate_summon_rig_glb,
};
use crate::gen_audio::{build_audio_graph, cues_for_card, generate_card_sfx_wav};
use crate::types::{
    CardAssetBuildConfig, CardAssetInput, FNV_OFFSET_BASIS, SummonProxyKind, sanitize_card_id,
};

/// Combined per-card metadata sidecar emitted under `sidecars/<id>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardSidecarDocument {
    /// Sanitized card identifier.
    pub card_id: String,
    /// Collector number printed on the card.
    pub collector_number: String,
    /// Summon proxy classification.
    pub summon_kind: SummonProxyKind,
    /// Validated PBR and optional `ef-cloth-hair-sim` hosiery manifest.
    pub material: MaterialManifest,
    /// Optional validated 5-bone VRM humanoid summon specification.
    pub summon_rig: Option<GltfVrmAssetSpec>,
    /// `ef-vfx-summon` palette and shader binding metadata.
    pub vfx_binding: VfxBindingMeta,
}

/// Summary entry describing all generated artifacts for a single card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedCardBundle {
    /// Original card ID from `HsrCardSpec`.
    pub card_id: String,
    /// Path-safe sanitized card ID used in filenames.
    pub sanitized_id: String,
    /// Printed collector number.
    pub collector_number: String,
    /// 3D summon proxy classification.
    pub summon_kind: SummonProxyKind,
    /// Relative path to the SVG card frame.
    pub svg_path: String,
    /// Relative path to the thumbnail PNG.
    pub png_path: String,
    /// Optional relative path to the foil shimmer PNG.
    pub foil_png_path: Option<String>,
    /// Relative path to the card slab GLB.
    pub slab_glb_path: String,
    /// Optional relative path to the skinned summon proxy GLB.
    pub summon_rig_glb_path: Option<String>,
    /// Relative paths to synthesized WAV cue files.
    pub wav_paths: Vec<String>,
    /// Relative path to the JSON sidecar document.
    pub sidecar_path: String,
    /// Total SVG bytes written for this card.
    pub svg_bytes: usize,
    /// Total PNG bytes written for this card (thumbnail + optional foil).
    pub png_bytes: usize,
    /// Total GLB bytes written for this card (slab + optional summon rig).
    pub glb_bytes: usize,
    /// Total WAV bytes written for this card.
    pub wav_bytes: usize,
    /// Deterministic FNV-1a digest covering all bytes generated for this card.
    pub bundle_hash: u64,
}

/// Complete report serialized to `<out_dir>/set_asset_manifest.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetAssetBuildReport {
    /// Sanitized set code identifying the generated bundle.
    pub set_code: String,
    /// Total number of cards built.
    pub total_cards: usize,
    /// Sum of SVG bytes across all cards.
    pub total_svg_bytes: usize,
    /// Sum of PNG bytes across all cards.
    pub total_png_bytes: usize,
    /// Sum of GLB bytes across all cards.
    pub total_glb_bytes: usize,
    /// Sum of WAV bytes across all cards.
    pub total_wav_bytes: usize,
    /// Sum of sidecar JSON bytes across all cards.
    pub total_sidecar_bytes: usize,
    /// Packed power-of-two atlas width in pixels.
    pub atlas_width: u32,
    /// Packed power-of-two atlas height in pixels.
    pub atlas_height: u32,
    /// Fraction of packed atlas texels occupied by card thumbnails.
    pub atlas_utilization: f32,
    /// `true` when every generated summon rig passed `validate_mesh_rig`.
    pub mesh_validation_passed: bool,
    /// `true` when every generated material/hosiery manifest passed `validate_material_manifest`.
    pub material_validation_passed: bool,
    /// `true` when the full set audio graph passed `validate_audio_graph`.
    pub audio_validation_passed: bool,
    /// Number of typed Craft-suite upgrade plans generated.
    pub craft_plan_count: usize,
    /// Deterministic FNV-1a digest over all card bundles, atlas layout, and craft plans.
    pub bundle_hash: u64,
    /// Per-card generated artifact summaries.
    pub cards: Vec<GeneratedCardBundle>,
    /// Deterministic PoT atlas layout emitted by `ef_asset_pipeline::pack_pot_atlas`.
    pub atlas_layout: AtlasLayout,
    /// Typed Craft-suite upgrade plans emitted by `ef_asset_pipeline::build_craft_plan`.
    pub craft_plans: Vec<ToolInvocationPlan>,
    /// Audio validation report emitted by `ef_asset_pipeline::validate_audio_graph`.
    pub audio_report: AudioValidationReport,
}

/// Generates 2D (`SVG`/`PNG`/PoT atlas), 3D (`GLB` slabs + optional 5-bone summon rigs +
/// sidecars), and Audio (`WAV` cues + validated stem graph) assets for `inputs` under `out_dir`.
pub fn generate_card_assets_for_inputs(
    set_code: &str,
    inputs: &[CardAssetInput],
    out_dir: &Path,
    config: &CardAssetBuildConfig,
) -> Result<SetAssetBuildReport, CardAssetError> {
    config.validate()?;
    let safe_set = sanitize_card_id(set_code);

    // Reject duplicate sanitized card IDs before writing any files.
    let mut seen_ids = BTreeSet::new();
    for input in inputs {
        let safe_id = sanitize_card_id(input.spec.id.as_str());
        if !seen_ids.insert(safe_id.clone()) {
            return Err(CardAssetError::InvalidInput {
                card_id: input.spec.id.as_str().to_owned(),
                reason: format!("sanitized card id collision on '{safe_id}'"),
            });
        }
    }

    // Validate the full audio stem & licensing graph first so Commercial failures fail closed cleanly.
    let (stems, edges) = build_audio_graph(
        &safe_set,
        inputs,
        config.audio_sample_rate_hz,
        config.sfx_duration_ms,
    );
    let audio_report = validate_audio_graph(&stems, &edges, config.distribution_profile);
    if !audio_report.passed {
        let summary = audio_report
            .issues
            .iter()
            .map(|i| i.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(CardAssetError::AudioValidation {
            issues: audio_report.issues.len(),
            blocked_commercial_stems: audio_report.blocked_commercial_stems,
            summary,
        });
    }

    // Create output directory tree.
    for sub in ["svg", "png", "glb", "wav", "sidecars"] {
        let dir = out_dir.join(sub);
        fs::create_dir_all(&dir).map_err(|source| CardAssetError::Io {
            path: sub.to_owned(),
            source,
        })?;
    }

    let atlas_layout = pack_card_atlas(
        inputs,
        config.thumb_width,
        config.thumb_height,
        config.max_atlas_dim,
    )?;
    let lod_budget = LodBudget::default();

    let mut cards = Vec::with_capacity(inputs.len());
    let mut total_svg_bytes = 0_usize;
    let mut total_png_bytes = 0_usize;
    let mut total_glb_bytes = 0_usize;
    let mut total_wav_bytes = 0_usize;
    let mut total_sidecar_bytes = 0_usize;
    let mut set_hash = FNV_OFFSET_BASIS;
    set_hash = ef_core::digest::fnv1a_64_update(set_hash, safe_set.as_bytes());

    for input in inputs {
        let safe_id = sanitize_card_id(input.spec.id.as_str());
        let mut card_hash = FNV_OFFSET_BASIS;
        card_hash = ef_core::digest::fnv1a_64_update(card_hash, safe_id.as_bytes());

        // 2D: SVG + thumbnail PNG + optional foil mask PNG.
        let svg_rel = format!("svg/{safe_id}.svg");
        let svg = render_card_svg(input);
        write_bytes(out_dir, &svg_rel, svg.as_bytes())?;
        card_hash = ef_core::digest::fnv1a_64_update(card_hash, svg.as_bytes());
        let svg_bytes = svg.len();

        let png_rel = format!("png/{safe_id}.png");
        let png = render_card_thumbnail_png(input, config.thumb_width, config.thumb_height)?;
        write_bytes(out_dir, &png_rel, &png)?;
        card_hash = ef_core::digest::fnv1a_64_update(card_hash, &png);
        let mut png_bytes = png.len();

        let foil_png_path = if config.write_foil_maps {
            let foil_rel = format!("png/{safe_id}_foil.png");
            let foil_png = render_foil_mask_png(input, config.thumb_width, config.thumb_height)?;
            write_bytes(out_dir, &foil_rel, &foil_png)?;
            card_hash = ef_core::digest::fnv1a_64_update(card_hash, &foil_png);
            png_bytes += foil_png.len();
            Some(foil_rel)
        } else {
            None
        };

        // 3D: beveled card slab GLB + optional 5-bone skinned humanoid summon rig GLB.
        let slab_rel = format!("glb/{safe_id}_slab.glb");
        let slab_glb = generate_card_slab_glb(input);
        write_bytes(out_dir, &slab_rel, &slab_glb)?;
        card_hash = ef_core::digest::fnv1a_64_update(card_hash, &slab_glb);
        let mut glb_bytes = slab_glb.len();

        let (summon_rig_glb_path, summon_rig_spec) =
            if config.write_summon_rigs && input.summon_kind.requires_humanoid_rig() {
                let (rig_glb, rig_spec) = generate_summon_rig_glb(input);
                let mesh_report = validate_mesh_rig(&rig_spec, &lod_budget);
                if !mesh_report.passed {
                    let summary = mesh_report
                        .issues
                        .iter()
                        .map(|i| i.message.as_str())
                        .collect::<Vec<_>>()
                        .join("; ");
                    return Err(CardAssetError::MeshRigValidation {
                        card_id: safe_id,
                        issues: mesh_report.issues.len(),
                        summary,
                    });
                }
                let rig_rel = format!("glb/{safe_id}_summon.glb");
                write_bytes(out_dir, &rig_rel, &rig_glb)?;
                card_hash = ef_core::digest::fnv1a_64_update(card_hash, &rig_glb);
                glb_bytes += rig_glb.len();
                (Some(rig_rel), Some(rig_spec))
            } else {
                (None, None)
            };

        // Audio: synthesized 16-bit PCM WAV cues.
        let mut wav_paths = Vec::new();
        let mut wav_bytes = 0_usize;
        for cue in cues_for_card(input) {
            let wav_rel = format!("wav/{safe_id}_{}.wav", cue.as_str());
            let wav = generate_card_sfx_wav(
                input,
                cue,
                config.audio_sample_rate_hz,
                config.sfx_duration_ms,
            );
            write_bytes(out_dir, &wav_rel, &wav)?;
            card_hash = ef_core::digest::fnv1a_64_update(card_hash, &wav);
            wav_bytes += wav.len();
            wav_paths.push(wav_rel);
        }

        // Material + hosiery + VFX sidecar JSON (validated via ef-asset-pipeline).
        let material = build_material_manifest(input, &safe_id);
        let mat_report = validate_material_manifest(&material);
        if !mat_report.passed {
            let summary = mat_report
                .issues
                .iter()
                .map(|i| i.message.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(CardAssetError::MaterialValidation {
                card_id: safe_id,
                issues: mat_report.issues.len(),
                summary,
            });
        }
        let vfx_binding = build_vfx_binding(input, &safe_id);
        let sidecar_doc = CardSidecarDocument {
            card_id: safe_id.clone(),
            collector_number: input.collector_number.clone(),
            summon_kind: input.summon_kind,
            material,
            summon_rig: summon_rig_spec,
            vfx_binding,
        };
        let sidecar_json = serde_json::to_vec_pretty(&sidecar_doc).map_err(|source| {
            CardAssetError::Serialization {
                context: format!("sidecar '{safe_id}'"),
                source,
            }
        })?;
        let sidecar_rel = format!("sidecars/{safe_id}.json");
        write_bytes(out_dir, &sidecar_rel, &sidecar_json)?;
        card_hash = ef_core::digest::fnv1a_64_update(card_hash, &sidecar_json);

        total_svg_bytes += svg_bytes;
        total_png_bytes += png_bytes;
        total_glb_bytes += glb_bytes;
        total_wav_bytes += wav_bytes;
        total_sidecar_bytes += sidecar_json.len();
        set_hash = ef_core::digest::fnv1a_64_update(set_hash, &card_hash.to_le_bytes());

        cards.push(GeneratedCardBundle {
            card_id: input.spec.id.as_str().to_owned(),
            sanitized_id: safe_id,
            collector_number: input.collector_number.clone(),
            summon_kind: input.summon_kind,
            svg_path: svg_rel,
            png_path: png_rel,
            foil_png_path,
            slab_glb_path: slab_rel,
            summon_rig_glb_path,
            wav_paths,
            sidecar_path: sidecar_rel,
            svg_bytes,
            png_bytes,
            glb_bytes,
            wav_bytes,
            bundle_hash: card_hash,
        });
    }

    let craft_plans = build_card_craft_plans(&safe_set, inputs, set_hash)?;
    let atlas_bytes =
        serde_json::to_vec(&atlas_layout).map_err(|source| CardAssetError::Serialization {
            context: "atlas_layout".to_owned(),
            source,
        })?;
    set_hash = ef_core::digest::fnv1a_64_update(set_hash, &atlas_bytes);
    let plan_bytes =
        serde_json::to_vec(&craft_plans).map_err(|source| CardAssetError::Serialization {
            context: "craft_plans".to_owned(),
            source,
        })?;
    set_hash = ef_core::digest::fnv1a_64_update(set_hash, &plan_bytes);

    let report = SetAssetBuildReport {
        set_code: safe_set,
        total_cards: cards.len(),
        total_svg_bytes,
        total_png_bytes,
        total_glb_bytes,
        total_wav_bytes,
        total_sidecar_bytes,
        atlas_width: atlas_layout.atlas_width,
        atlas_height: atlas_layout.atlas_height,
        atlas_utilization: atlas_layout.utilization,
        mesh_validation_passed: true,
        material_validation_passed: true,
        audio_validation_passed: audio_report.passed,
        craft_plan_count: craft_plans.len(),
        bundle_hash: set_hash,
        cards,
        atlas_layout,
        craft_plans,
        audio_report,
    };

    let manifest_bytes =
        serde_json::to_vec_pretty(&report).map_err(|source| CardAssetError::Serialization {
            context: "set_asset_manifest.json".to_owned(),
            source,
        })?;
    write_bytes(out_dir, "set_asset_manifest.json", &manifest_bytes)?;
    Ok(report)
}

fn write_bytes(out_dir: &Path, rel_path: &str, bytes: &[u8]) -> Result<(), CardAssetError> {
    let target = out_dir.join(rel_path);
    fs::write(&target, bytes).map_err(|source| CardAssetError::Io {
        path: rel_path.to_owned(),
        source,
    })
}
