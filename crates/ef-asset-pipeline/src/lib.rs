//! Headless pure-Rust asset validation, glTF/VRM skinning checks, deterministic PoT
//! atlas packing, PBR/hosiery sidecars, audio loop/stem graphs, and typed Craft-suite plans.

pub mod art_material;
pub mod audio_graph;
pub mod error;
pub mod manifest;
pub mod mesh_rig;
pub mod storytold_bridge;

pub use art_material::{
    AtlasLayout, AtlasPackedRect, AtlasRectInput, CompressionFormat, HosierySidecarSpec,
    MaterialIssueCode, MaterialManifest, MaterialValidationIssue, MaterialValidationReport,
    PbrChannelKind, PbrChannelSpec, pack_pot_atlas, pack_pot_atlas_with_format,
    validate_material_manifest,
};
pub use audio_graph::{
    AudioIssueCode, AudioStemSpec, AudioValidationIssue, AudioValidationReport,
    BossPhaseTransitionEdge, DistributionProfile, StemKind, validate_audio_graph,
};
pub use error::AssetPipelineError;
pub use manifest::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineManifest, AssetValidationSummary,
    validate_asset_manifest,
};
pub use mesh_rig::{
    BoneDef, GltfVrmAssetSpec, HumanoidSlot, LodBudget, MeshIssueCode, MeshPrimitiveSpec,
    MeshValidationIssue, MeshValidationReport, VertexSkinSample, validate_mesh_rig,
};
pub use storytold_bridge::{
    ArtifactOutputSpec, CraftJobRequest, CraftTool, InvocationMode, ToolInvocationPlan,
    build_craft_plan, validate_logical_asset_key,
};
