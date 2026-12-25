//! Production layered key-art, 19-bone VRM summon rig, and Voicebox line pack baker
//! across all four expanded HSR planar sets (`PEN`, `PE2`, `XLU`, `AMP`).

pub mod error;
pub mod key_art;
pub mod pipeline;
pub mod voicebox_baker;
pub mod vrm_rig_baker;

pub use error::AssetBakerError;
pub use key_art::{KeyArtLayerBundle, bake_layered_key_art};
pub use pipeline::{
    AssetBakeConfig, AssetBakeReport, BakeScope, bake_set_production_assets,
    records_to_asset_inputs,
};
pub use voicebox_baker::{VoiceboxLineCue, VoiceboxPackManifest, bake_voicebox_pack};
pub use vrm_rig_baker::{BakedVrmRigBundle, bake_19bone_vrm_summon_glb};
