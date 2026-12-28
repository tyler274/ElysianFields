//! Headless pure-Rust asset validation, glTF/VRM skinning checks, deterministic PoT
//! atlas packing, PBR/hosiery sidecars, audio loop/stem graphs, and typed Craft-suite plans.

#![forbid(unsafe_code)]

pub mod art_material;
pub mod audio_graph;
pub mod error;
pub mod import_manifest_and_hash_bounds;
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
pub use import_manifest_and_hash_bounds::{
    AssetPipelineStage, CONTENT_DIGEST_HEX_LEN, DEFAULT_IMPORT_BATCH_ITEMS,
    ImportManifestAuditSummary, ImportManifestBatch, ImportManifestBoundError, ImportManifestEntry,
    MAX_IMPORT_BATCH_BYTES, MAX_IMPORT_BATCH_ITEMS, MIN_IMPORT_BATCH_ITEMS, can_advance_stage_pure,
    checked_accumulate_batch_bytes_pure, clamp_import_batch_cap_pure,
    validate_import_manifest_batch, validate_lower_hex_digest_pure, validate_stage_sequence_pure,
};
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
