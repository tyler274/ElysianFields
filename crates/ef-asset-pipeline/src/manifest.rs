//! Unified asset pipeline manifest and aggregate validation entry point.

use serde::{Deserialize, Serialize};

use crate::art_material::{
    AtlasLayout, AtlasRectInput, CompressionFormat, MaterialManifest, MaterialValidationReport,
    pack_pot_atlas_with_format, validate_material_manifest,
};
use crate::audio_graph::{
    AudioStemSpec, AudioValidationReport, BossPhaseTransitionEdge, DistributionProfile,
    validate_audio_graph,
};
use crate::mesh_rig::{GltfVrmAssetSpec, LodBudget, MeshValidationReport, validate_mesh_rig};
use crate::storytold_bridge::{CraftJobRequest, ToolInvocationPlan, build_craft_plan};

/// Canonical schema version for [`AssetPipelineManifest`] documents.
pub const ASSET_PIPELINE_SCHEMA_VERSION: &str = "1.0.0";

/// Unified manifest bundling meshes, atlas inputs, materials/hosiery sidecars,
/// audio stems/phase edges, and typed Craft-suite job requests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetPipelineManifest {
    /// Manifest schema version string.
    pub schema_version: String,
    /// Logical bundle identifier.
    pub bundle_id: String,
    /// LOD budget enforced across all `meshes`.
    pub lod_budget: LodBudget,
    /// glTF/VRM rigged mesh specifications.
    #[serde(default)]
    pub meshes: Vec<GltfVrmAssetSpec>,
    /// Input rectangles for deterministic PoT atlas packing.
    #[serde(default)]
    pub atlas_inputs: Vec<AtlasRectInput>,
    /// Maximum allowed width/height for the packed PoT atlas.
    pub atlas_max_dim: u32,
    /// Recommended GPU compression profile for the packed atlas.
    pub atlas_compression: CompressionFormat,
    /// Material manifests with PBR channels and optional hosiery sidecars.
    #[serde(default)]
    pub materials: Vec<MaterialManifest>,
    /// Audio stems validated against loudness, loop, and licensing rules.
    #[serde(default)]
    pub audio_stems: Vec<AudioStemSpec>,
    /// Boss-phase transition edges referencing `audio_stems`.
    #[serde(default)]
    pub boss_phase_edges: Vec<BossPhaseTransitionEdge>,
    /// Craft-suite job requests compiled into typed CLI/MCP plans.
    #[serde(default)]
    pub craft_requests: Vec<CraftJobRequest>,
}

/// Complete validation summary returned for CLI, MCP, and CI consumption.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetValidationSummary {
    /// Schema version copied from the manifest.
    pub schema_version: String,
    /// Bundle identifier copied from the manifest.
    pub bundle_id: String,
    /// Distribution profile enforced for audio licensing checks.
    pub profile: DistributionProfile,
    /// `true` when every subsystem passed with zero errors or issues.
    pub passed: bool,
    /// Per-mesh rig and budget reports.
    pub mesh_reports: Vec<MeshValidationReport>,
    /// Packed PoT atlas layout when packing succeeded.
    pub atlas_layout: Option<AtlasLayout>,
    /// Error message when atlas packing failed.
    pub atlas_error: Option<String>,
    /// Per-material PBR and hosiery sidecar reports.
    pub material_reports: Vec<MaterialValidationReport>,
    /// Audio graph and commercial licensing report.
    pub audio_report: AudioValidationReport,
    /// Validated typed Craft-suite CLI/MCP plans.
    pub craft_plans: Vec<ToolInvocationPlan>,
    /// Errors emitted by invalid Craft-suite job requests.
    pub craft_errors: Vec<String>,
    /// Total count of issues and errors across all subsystems.
    pub total_issues: usize,
}

/// Validates an entire [`AssetPipelineManifest`] under the supplied [`DistributionProfile`].
#[must_use]
pub fn validate_asset_manifest(
    manifest: &AssetPipelineManifest,
    profile: DistributionProfile,
) -> AssetValidationSummary {
    let mesh_reports: Vec<MeshValidationReport> = manifest
        .meshes
        .iter()
        .map(|mesh| validate_mesh_rig(mesh, &manifest.lod_budget))
        .collect();

    let (atlas_layout, atlas_error) = if manifest.atlas_inputs.is_empty() {
        (None, None)
    } else {
        match pack_pot_atlas_with_format(
            &manifest.atlas_inputs,
            manifest.atlas_max_dim,
            manifest.atlas_compression,
        ) {
            Ok(layout) => (Some(layout), None),
            Err(err) => (None, Some(err.to_string())),
        }
    };

    let material_reports: Vec<MaterialValidationReport> = manifest
        .materials
        .iter()
        .map(validate_material_manifest)
        .collect();

    let audio_report =
        validate_audio_graph(&manifest.audio_stems, &manifest.boss_phase_edges, profile);

    let mut craft_plans = Vec::new();
    let mut craft_errors = Vec::new();
    for req in &manifest.craft_requests {
        match build_craft_plan(req) {
            Ok(plan) => craft_plans.push(plan),
            Err(err) => craft_errors.push(err.to_string()),
        }
    }

    let mesh_issues = mesh_reports
        .iter()
        .map(|r| r.issues.len())
        .fold(0_usize, usize::saturating_add);
    let material_issues = material_reports
        .iter()
        .map(|r| r.issues.len())
        .fold(0_usize, usize::saturating_add);
    let atlas_issues = usize::from(atlas_error.is_some());
    let total_issues = mesh_issues
        .saturating_add(material_issues)
        .saturating_add(atlas_issues)
        .saturating_add(audio_report.issues.len())
        .saturating_add(craft_errors.len());

    AssetValidationSummary {
        schema_version: manifest.schema_version.clone(),
        bundle_id: manifest.bundle_id.clone(),
        profile,
        passed: total_issues == 0,
        mesh_reports,
        atlas_layout,
        atlas_error,
        material_reports,
        audio_report,
        craft_plans,
        craft_errors,
        total_issues,
    }
}
