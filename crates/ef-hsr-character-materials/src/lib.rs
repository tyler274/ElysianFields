#![forbid(unsafe_code)]
//! Game-side HoYoverse character material, garter-strap rigging, skindentation,
//! soft-tissue jiggle, wet-cloth, and abyssal-void preset registry.
//!
//! Keeps all character-specific calibration profiles strictly outside the
//! generic upstreamable `avian-avbd-cloth`, `avian-fluid-sim`, and
//! `bevy-wesl-hosiery` crates.

pub mod binding;
pub mod presets;
pub mod reference_garment_pbr;

use avian_avbd_cloth::AvbdError;
use avian_fluid_sim::FluidSimError;
use bevy_wesl_hosiery::MaterialParamError;
use thiserror::Error;

pub use binding::{
    BoundMaterialSlot, BoundRigBundle, bind_extraction_auto, bind_extraction_to_preset,
    bind_material_tags, build_garter_strap_rig, build_jiggle_chain, default_thigh_capsule,
};
pub use presets::{
    BenchmarkCharacterId, CalibrationVariantPreset, CharacterMaterialPreset, GarterAccentKind,
    GarterRigPreset, HosieryCalibrationZone, JigglePreset, MaterialContrastLayer, all_presets,
    calibration_variants, colored_sheer_25d_tinted_nylon_variant,
    dark_semi_opaque_50d_high_compression_variant, find_preset_by_slug, preset_for,
    white_semi_opaque_45d_variant,
};
pub use reference_garment_pbr::{
    DenierFalloffKind, DenierFalloffProfile, GarmentSurfaceDescriptor, GarmentSurfaceKind,
    GarterSkindentationSpec, HardwareAccentRole, MAX_BPS, MAX_DENIER, MAX_EDGE_BULGE_UM,
    MAX_IOR_MILLI, MAX_PLEAT_COUNT, MAX_SKINDENTATION_UM, MIN_CLEAR_VINYL_IOR_MILLI, MIN_DENIER,
    MIN_IOR_MILLI, MetallicHardwareSpec, PleatedSkirtOverlaySpec,
    REFERENCE_GARMENT_PBR_KANI_HARNESS_COUNT, ReferenceGarmentPbrPreset, ReferenceGarmentVariant,
    ReferencePbrError, Rgb8, all_reference_garment_presets, clamp_bps, clamp_denier,
    clamp_ior_milli, clamp_skindentation_um, evaluate_denier_opacity_bps,
    find_reference_garment_by_slug, normalize_surface_descriptor, reference_garment_preset,
};

/// Errors produced when validating presets or binding rig extractions.
#[derive(Debug, Error)]
pub enum HsrMaterialError {
    /// Optical, skindentation, or abyssal shader parameters were invalid.
    #[error("material parameter validation failed for `{preset}`: {source}")]
    MaterialParam {
        /// Character preset or slot label.
        preset: String,
        /// Underlying shader parameter error.
        #[source]
        source: MaterialParamError,
    },
    /// Garter-strap or AVBD constraint configuration failed validation.
    #[error("strap/cloth rig error for `{preset}`: {source}")]
    Avbd {
        /// Character preset or rig label.
        preset: String,
        /// Underlying AVBD error.
        #[source]
        source: AvbdError,
    },
    /// Wet-cloth coupling parameters failed validation.
    #[error("wet-cloth config validation failed for `{preset}`: {source}")]
    Fluid {
        /// Character preset or slot label.
        preset: String,
        /// Underlying fluid simulation error.
        #[source]
        source: FluidSimError,
    },
    /// Requested character slug did not match any registered benchmark preset.
    #[error("unknown benchmark character preset slug: `{0}`")]
    UnknownPresetSlug(String),
    /// A preset field contained a non-finite or out-of-range value.
    #[error("invalid preset parameter for `{preset}`: {reason}")]
    InvalidPresetParam {
        /// Character preset or sub-component label.
        preset: String,
        /// Pure-ASCII validation failure description.
        reason: &'static str,
    },
}
