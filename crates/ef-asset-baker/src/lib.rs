//! Production layered key-art, 19-bone VRM summon rig, and Voicebox line pack baker
//! across all four expanded HSR planar sets (`PEN`, `PE2`, `XLU`, `AMP`).

#![forbid(unsafe_code)]

pub mod asset_hash_and_lod_manifest_bounds;
pub mod error;
pub mod key_art;
pub mod pipeline;
pub mod voicebox_baker;
pub mod vrm_rig_baker;

pub use asset_hash_and_lod_manifest_bounds::{
    AssetManifestBoundsError, BakedManifestAsset, MAX_LOD_LEVELS, MAX_LOD_TRIS_CEILING,
    MAX_MANIFEST_TOTAL_BYTES, SHA256_HEX_LEN, checked_accumulate_bytes_pure, clamp_lod_tris_pure,
    digest_manifest_assets, is_lod_chain_monotonic_pure, is_lower_hex_byte_pure,
    validate_lod_tris_chain, validate_manifest_entries, validate_sha256_lower_hex,
};
pub use error::AssetBakerError;
pub use key_art::{KeyArtLayerBundle, bake_layered_key_art};
pub use pipeline::{
    AssetBakeConfig, AssetBakeReport, BakeScope, bake_set_production_assets,
    records_to_asset_inputs,
};
pub use voicebox_baker::{VoiceboxLineCue, VoiceboxPackManifest, bake_voicebox_pack};
pub use vrm_rig_baker::{BakedVrmRigBundle, bake_19bone_vrm_summon_glb};
