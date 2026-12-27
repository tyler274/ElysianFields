//! Clean-room NVIDIA Streamline SDK ABI tags, resource descriptors, and DLSS 5
//! neural-rendering guide contract.
//!
//! Numeric feature and buffer IDs correspond to the published MIT Streamline
//! `2.14.16` `sl_core_types.h` ABI specification. Because `sl_dlss_nr.h` is not
//! yet published in that public MIT header set, `Dlss5NeuralRender` option
//! structs and extension buffer IDs (`>= 0x8000_0000`) are explicitly marked
//! forward-compatible clean-room contracts.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Published MIT Streamline SDK header version reflected by these constants.
pub const STREAMLINE_REF_SDK_VERSION: (u16, u16, u16) = (2, 14, 16);

/// Maximum artist style-lock weight in basis points (`100.00%`).
pub const MAX_STYLE_LOCK_BPS: u16 = 10_000;

/// Base ID reserved for clean-room extension buffers outside published SDK IDs.
pub const EXTENSION_BUFFER_TYPE_BASE: u32 = 0x8000_0000;

/// Published Streamline feature identifiers (`sl_core_types.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum StreamlineFeatureId {
    /// DLSS Super Resolution (`kFeatureDLSS = 0`).
    DlssSr = 0,
    /// NVIDIA Image Scaling (`kFeatureNIS = 2`).
    Nis = 2,
    /// NVIDIA Reflex low latency (`kFeatureReflex = 3`).
    Reflex = 3,
    /// Presentation Control Latency (`kFeaturePCL = 4`).
    Pcl = 4,
    /// DLSS Frame Generation (`kFeatureDLSS_G = 1000`).
    DlssFg = 1000,
    /// DLSS Ray Reconstruction (`kFeatureDLSS_RR = 1001`).
    DlssRr = 1001,
    /// DirectSR interoperability (`kFeatureDirectSR = 1003`).
    DirectSr = 1003,
    /// DLSS 5 Neural Rendering (`kFeatureDLSS_NR = 1004`; header contract pending).
    Dlss5NeuralRender = 1004,
}

impl StreamlineFeatureId {
    /// Returns the exact numeric Streamline feature identifier.
    #[must_use]
    pub const fn raw_id(self) -> u32 {
        self as u32
    }

    /// Returns `true` when this feature is a DLSS neural/reconstruction stage.
    #[must_use]
    pub const fn is_dlss_family(self) -> bool {
        matches!(
            self,
            Self::DlssSr | Self::DlssFg | Self::DlssRr | Self::Dlss5NeuralRender
        )
    }

    /// Returns `true` when option structs are currently forward-compatible clean-room contracts.
    #[must_use]
    pub const fn is_forward_compatible_extension(self) -> bool {
        matches!(self, Self::Dlss5NeuralRender)
    }
}

/// Streamline resource buffer types (`sl_core_types.h` + clean-room extensions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum StreamlineBufferType {
    Depth = 0,
    MotionVectors = 1,
    ScalingInputColor = 3,
    ScalingOutputColor = 4,
    Normals = 5,
    Roughness = 6,
    Albedo = 7,
    SpecularAlbedo = 8,
    Exposure = 13,
    NormalRoughness = 14,
    RaytracingDistance = 30,
    ReactiveMaskHint = 36,
    TransparencyAndCompositionMaskHint = 37,
    SpecularHitDistance = 42,
    DiffuseHitDistance = 45,
    LinearDepth = 49,
    TransparencyLayer = 51,
    TransparencyLayerOpacity = 52,
    SubsurfaceScatteringGuide = 58,
    RefractionGuide = 61,
    UpliftInputColor = 70,
    UpliftOutputColor = 71,
    UpliftControlMask = 72,
    /// Clean-room extension: 3D semantic material class guide buffer.
    SemanticMaterialGuide = 0x8000_0001,
    /// Clean-room extension: temporal neural radiance history buffer.
    NeuralRadianceHistory = 0x8000_0002,
}

impl StreamlineBufferType {
    /// Returns the numeric buffer type ID.
    #[must_use]
    pub const fn raw_id(self) -> u32 {
        self as u32
    }

    /// Returns `true` for clean-room extension tags outside published SDK IDs.
    #[must_use]
    pub const fn is_extension_tag(self) -> bool {
        self.raw_id() >= EXTENSION_BUFFER_TYPE_BASE
    }
}

/// Resource lifetime annotation matching Streamline tagging semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamlineResourceLifecycle {
    OnlyValidNow,
    ValidUntilPresent,
    ValidUntilEvaluate,
}

/// Typed resource tag descriptor attached to a Streamline evaluate frame.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StreamlineResourceTag {
    /// Logical resource buffer type.
    pub buffer_type: StreamlineBufferType,
    /// Resource lifetime validity scope.
    pub lifecycle: StreamlineResourceLifecycle,
    /// Render target width in pixels.
    pub width_px: u32,
    /// Render target height in pixels.
    pub height_px: u32,
    /// Whether this resource is mandatory for the requested feature set.
    pub required: bool,
}

/// Validated frame-level constants mirroring `sl_consts.h` (`Constants`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StreamlineCommonConstants {
    /// Row-major view-to-clip matrix.
    pub camera_view_to_clip: [[f32; 4]; 4],
    /// Row-major clip-to-camera-view matrix.
    pub clip_to_camera_view: [[f32; 4]; 4],
    /// Row-major clip-to-previous-clip reprojection matrix.
    pub clip_to_prev_clip: [[f32; 4]; 4],
    /// Active viewport width in pixels.
    pub viewport_width: u32,
    /// Active viewport height in pixels.
    pub viewport_height: u32,
    /// Sub-pixel jitter offset `(x, y)` in pixels.
    pub jitter_offset: [f32; 2],
    /// Motion vector scale `(x, y)`.
    pub mvec_scale: [f32; 2],
    /// Camera near plane distance (positive finite).
    pub camera_near: f32,
    /// Camera far plane distance (strictly greater than `camera_near`).
    pub camera_far: f32,
    /// Vertical field of view in radians (`0 < fov < pi`).
    pub camera_fov: f32,
    /// Viewport aspect ratio (positive finite).
    pub camera_aspect_ratio: f32,
    /// Reversed-Z depth convention flag.
    pub depth_inverted: bool,
    /// Explicit temporal history reset flag for camera cuts/teleports.
    pub reset: bool,
    /// Monotonic frame index.
    pub frame_index: u64,
}

/// Semantic material classes consumed by the 3D-guided DLSS 5 neural guide.
///
/// IDs strictly match `ef-shader-lab` and `ef-neural-render-frontier` (`0..=7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SemanticMaterialClass {
    Default = 0,
    Skin = 1,
    Hosiery = 2,
    Velvet = 3,
    Satin = 4,
    ClearVinyl = 5,
    Gemstone = 6,
    Foil = 7,
}

/// Per-class neural guidance weight entry (`0..=10_000` BPS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SemanticMaterialGuideWeight {
    /// Material class ID.
    pub class: SemanticMaterialClass,
    /// Weight preserving crisp artist-authored appearance (`0..=10_000` BPS).
    pub fidelity_weight_bps: u16,
    /// Multi-bounce neural radiance contribution cap (`0..=10_000` BPS).
    pub radiance_weight_bps: u16,
    /// Whether specular/transparency reactive mask protection is mandatory.
    pub protect_reactive_mask: bool,
}

/// Clean-room configuration for 3D-guided DLSS 5 neural rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dlss5NeuralGuideConfig {
    /// Artist style-lock blend strength (`0..=10_000` BPS).
    pub artist_style_lock_bps: u16,
    /// Multi-bounce radiance guidance strength (`0..=10_000` BPS).
    pub multi_bounce_weight_bps: u16,
    /// Reset temporal neural history on camera cut exceeding threshold.
    pub reset_on_camera_cut: bool,
    /// Reset temporal neural history when viewport dimensions change.
    pub reset_on_resize: bool,
    /// Must remain `false`: spatial radius halving degrades Solari denoising.
    pub allow_spatial_radius_halving: bool,
    /// Semantic material class guidance table.
    pub semantic_classes: Vec<SemanticMaterialGuideWeight>,
}

impl Default for Dlss5NeuralGuideConfig {
    fn default() -> Self {
        Self {
            artist_style_lock_bps: 8_500,
            multi_bounce_weight_bps: 6_500,
            reset_on_camera_cut: true,
            reset_on_resize: true,
            allow_spatial_radius_halving: false,
            semantic_classes: canonical_semantic_material_table(),
        }
    }
}

/// Canonical 8-class material guide table covering default, character, garment, and card materials.
#[must_use]
pub fn canonical_semantic_material_table() -> Vec<SemanticMaterialGuideWeight> {
    vec![
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::Default,
            fidelity_weight_bps: 8_500,
            radiance_weight_bps: 5_000,
            protect_reactive_mask: false,
        },
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::Skin,
            fidelity_weight_bps: 9_000,
            radiance_weight_bps: 6_000,
            protect_reactive_mask: false,
        },
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::Hosiery,
            fidelity_weight_bps: 9_500,
            radiance_weight_bps: 7_000,
            protect_reactive_mask: true,
        },
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::Velvet,
            fidelity_weight_bps: 8_800,
            radiance_weight_bps: 7_200,
            protect_reactive_mask: false,
        },
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::Satin,
            fidelity_weight_bps: 9_100,
            radiance_weight_bps: 7_500,
            protect_reactive_mask: true,
        },
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::ClearVinyl,
            fidelity_weight_bps: 9_600,
            radiance_weight_bps: 8_000,
            protect_reactive_mask: true,
        },
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::Gemstone,
            fidelity_weight_bps: 9_800,
            radiance_weight_bps: 8_500,
            protect_reactive_mask: true,
        },
        SemanticMaterialGuideWeight {
            class: SemanticMaterialClass::Foil,
            fidelity_weight_bps: 9_400,
            radiance_weight_bps: 7_800,
            protect_reactive_mask: true,
        },
    ]
}

/// Runtime backend selection keeping zero proprietary blobs required by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamlineRuntimeMode {
    /// Default open-source path backed by Bevy Solari + clean-room neural passes.
    #[default]
    NativeBevySolariNeuralPath,
    /// Optional dynamic probe when the user supplies `SL_SDK_DIR` / `DLSS_SDK`.
    DynamicStreamlineSdk,
}

/// Outcome of probing for an optional external Streamline SDK installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamlineSdkProbe {
    /// Effective active runtime mode.
    pub active_mode: StreamlineRuntimeMode,
    /// Whether proprietary SDK binaries were confirmed available.
    pub sdk_available: bool,
    /// Diagnostic reason for active selection or fail-closed fallback.
    pub reason: String,
}

/// Validation errors for Streamline constants, tags, and DLSS 5 guide configs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum StreamlineBridgeError {
    #[error("viewport dimensions must be non-zero ({width}x{height})")]
    ZeroViewport { width: u32, height: u32 },
    #[error("non-finite floating-point value in Streamline common constants")]
    NonFiniteConstant,
    #[error("invalid camera planes (near must be > 0 and far > near)")]
    InvalidCameraPlanes,
    #[error("invalid camera fov or aspect ratio")]
    InvalidCameraProjection,
    #[error("style-lock weight {value} exceeds {MAX_STYLE_LOCK_BPS} bps")]
    StyleLockOutOfBounds { value: u16 },
    #[error("multi-bounce weight {value} exceeds {MAX_STYLE_LOCK_BPS} bps")]
    MultiBounceOutOfBounds { value: u16 },
    #[error("spatial radius halving is explicitly forbidden for neural/Solari parity")]
    SpatialRadiusHalvingForbidden,
    #[error("dynamic Streamline SDK requested but proprietary SDK directory is absent")]
    DynamicSdkUnavailable,
}

/// Pure scalar validator for DLSS 5 style-lock, multi-bounce weight, and
/// spatial-radius-halving ban.
///
/// # Errors
///
/// Returns [`StreamlineBridgeError`] when bounds are exceeded or spatial radius
/// halving is enabled.
pub const fn validate_dlss5_guide_scalars(
    artist_style_lock_bps: u16,
    multi_bounce_weight_bps: u16,
    allow_spatial_radius_halving: bool,
) -> Result<(), StreamlineBridgeError> {
    if allow_spatial_radius_halving {
        return Err(StreamlineBridgeError::SpatialRadiusHalvingForbidden);
    }
    if artist_style_lock_bps > MAX_STYLE_LOCK_BPS {
        return Err(StreamlineBridgeError::StyleLockOutOfBounds {
            value: artist_style_lock_bps,
        });
    }
    if multi_bounce_weight_bps > MAX_STYLE_LOCK_BPS {
        return Err(StreamlineBridgeError::MultiBounceOutOfBounds {
            value: multi_bounce_weight_bps,
        });
    }
    Ok(())
}

/// Validates a [`Dlss5NeuralGuideConfig`], including all semantic material weights.
///
/// # Errors
///
/// Returns [`StreamlineBridgeError`] when bounds are exceeded or spatial radius
/// halving is enabled.
pub fn validate_dlss5_guide_config(
    config: &Dlss5NeuralGuideConfig,
) -> Result<(), StreamlineBridgeError> {
    validate_dlss5_guide_scalars(
        config.artist_style_lock_bps,
        config.multi_bounce_weight_bps,
        config.allow_spatial_radius_halving,
    )?;
    for entry in &config.semantic_classes {
        if entry.fidelity_weight_bps > MAX_STYLE_LOCK_BPS {
            return Err(StreamlineBridgeError::StyleLockOutOfBounds {
                value: entry.fidelity_weight_bps,
            });
        }
        if entry.radiance_weight_bps > MAX_STYLE_LOCK_BPS {
            return Err(StreamlineBridgeError::MultiBounceOutOfBounds {
                value: entry.radiance_weight_bps,
            });
        }
    }
    Ok(())
}

fn matrix_is_finite(mat: &[[f32; 4]; 4]) -> bool {
    for row in mat {
        for &val in row {
            if !val.is_finite() {
                return false;
            }
        }
    }
    true
}

/// Validates [`StreamlineCommonConstants`] for finite values and legal camera bounds.
///
/// # Errors
///
/// Returns [`StreamlineBridgeError`] on zero viewport, NaN/Inf values, or invalid
/// camera planes/projection.
pub fn validate_common_constants(
    c: &StreamlineCommonConstants,
) -> Result<(), StreamlineBridgeError> {
    if c.viewport_width == 0 || c.viewport_height == 0 {
        return Err(StreamlineBridgeError::ZeroViewport {
            width: c.viewport_width,
            height: c.viewport_height,
        });
    }
    if !matrix_is_finite(&c.camera_view_to_clip)
        || !matrix_is_finite(&c.clip_to_camera_view)
        || !matrix_is_finite(&c.clip_to_prev_clip)
        || !c.jitter_offset[0].is_finite()
        || !c.jitter_offset[1].is_finite()
        || !c.mvec_scale[0].is_finite()
        || !c.mvec_scale[1].is_finite()
        || !c.camera_near.is_finite()
        || !c.camera_far.is_finite()
        || !c.camera_fov.is_finite()
        || !c.camera_aspect_ratio.is_finite()
    {
        return Err(StreamlineBridgeError::NonFiniteConstant);
    }
    if c.camera_near <= 0.0 || c.camera_far <= c.camera_near {
        return Err(StreamlineBridgeError::InvalidCameraPlanes);
    }
    if c.camera_fov <= 0.0 || c.camera_fov >= core::f32::consts::PI || c.camera_aspect_ratio <= 0.0
    {
        return Err(StreamlineBridgeError::InvalidCameraProjection);
    }
    Ok(())
}

/// Builds the canonical resource-tag set required for DLSS 5 + RR + FG evaluation.
#[must_use]
pub fn build_dlss5_resource_tags(width_px: u32, height_px: u32) -> Vec<StreamlineResourceTag> {
    let mk = |buffer_type, lifecycle, required| StreamlineResourceTag {
        buffer_type,
        lifecycle,
        width_px,
        height_px,
        required,
    };
    vec![
        mk(
            StreamlineBufferType::Depth,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::MotionVectors,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::Albedo,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::SpecularAlbedo,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::NormalRoughness,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::RaytracingDistance,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::ReactiveMaskHint,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::TransparencyAndCompositionMaskHint,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::Exposure,
            StreamlineResourceLifecycle::ValidUntilPresent,
            true,
        ),
        mk(
            StreamlineBufferType::SemanticMaterialGuide,
            StreamlineResourceLifecycle::ValidUntilEvaluate,
            true,
        ),
        mk(
            StreamlineBufferType::NeuralRadianceHistory,
            StreamlineResourceLifecycle::ValidUntilPresent,
            true,
        ),
    ]
}

/// Probes optional user-supplied `SL_SDK_DIR` / `DLSS_SDK` paths.
///
/// Always succeeds for [`StreamlineRuntimeMode::NativeBevySolariNeuralPath`]
/// and fails closed with [`StreamlineBridgeError::DynamicSdkUnavailable`] if
/// [`StreamlineRuntimeMode::DynamicStreamlineSdk`] is requested without valid
/// local proprietary SDK paths.
///
/// # Errors
///
/// Returns [`StreamlineBridgeError::DynamicSdkUnavailable`] when dynamic SDK
/// mode is requested on a host lacking `SL_SDK_DIR` / `DLSS_SDK`.
pub fn probe_streamline_runtime(
    requested_mode: StreamlineRuntimeMode,
) -> Result<StreamlineSdkProbe, StreamlineBridgeError> {
    match requested_mode {
        StreamlineRuntimeMode::NativeBevySolariNeuralPath => Ok(StreamlineSdkProbe {
            active_mode: StreamlineRuntimeMode::NativeBevySolariNeuralPath,
            sdk_available: false,
            reason: "default zero-proprietary-blob native Bevy Solari neural path".to_owned(),
        }),
        StreamlineRuntimeMode::DynamicStreamlineSdk => probe_dynamic_sdk_env(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn probe_dynamic_sdk_env() -> Result<StreamlineSdkProbe, StreamlineBridgeError> {
    let sdk_dir = std::env::var("SL_SDK_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("DLSS_SDK").ok().filter(|s| !s.is_empty()));
    let Some(path_str) = sdk_dir else {
        return Err(StreamlineBridgeError::DynamicSdkUnavailable);
    };
    let path = std::path::Path::new(&path_str);
    if !path.is_dir() {
        return Err(StreamlineBridgeError::DynamicSdkUnavailable);
    }
    Ok(StreamlineSdkProbe {
        active_mode: StreamlineRuntimeMode::DynamicStreamlineSdk,
        sdk_available: true,
        reason: "user-supplied Streamline SDK directory detected".to_owned(),
    })
}

#[cfg(target_arch = "wasm32")]
fn probe_dynamic_sdk_env() -> Result<StreamlineSdkProbe, StreamlineBridgeError> {
    Err(StreamlineBridgeError::DynamicSdkUnavailable)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_dlss5_style_lock_and_spatial_halving_guard() {
        let style_lock: u16 = kani::any();
        let multi_bounce: u16 = kani::any();
        let allow_halving: bool = kani::any();

        let res = validate_dlss5_guide_scalars(style_lock, multi_bounce, allow_halving);
        if allow_halving {
            assert_eq!(
                res,
                Err(StreamlineBridgeError::SpatialRadiusHalvingForbidden)
            );
        } else if style_lock > MAX_STYLE_LOCK_BPS {
            assert_eq!(
                res,
                Err(StreamlineBridgeError::StyleLockOutOfBounds { value: style_lock })
            );
        } else if multi_bounce > MAX_STYLE_LOCK_BPS {
            assert_eq!(
                res,
                Err(StreamlineBridgeError::MultiBounceOutOfBounds {
                    value: multi_bounce
                })
            );
        } else {
            assert!(res.is_ok());
        }
    }

    #[kani::proof]
    fn kani_streamline_feature_ids_and_extension_tags_disjoint() {
        assert_ne!(
            StreamlineFeatureId::DlssSr.raw_id(),
            StreamlineFeatureId::DlssRr.raw_id()
        );
        assert_ne!(
            StreamlineFeatureId::DlssRr.raw_id(),
            StreamlineFeatureId::DlssFg.raw_id()
        );
        assert_ne!(
            StreamlineFeatureId::DlssFg.raw_id(),
            StreamlineFeatureId::Dlss5NeuralRender.raw_id()
        );
        assert!(StreamlineFeatureId::Dlss5NeuralRender.is_forward_compatible_extension());
        assert!(!StreamlineFeatureId::DlssSr.is_forward_compatible_extension());

        assert!(StreamlineBufferType::SemanticMaterialGuide.is_extension_tag());
        assert!(StreamlineBufferType::NeuralRadianceHistory.is_extension_tag());
        assert!(!StreamlineBufferType::Depth.is_extension_tag());
        assert!(!StreamlineBufferType::UpliftControlMask.is_extension_tag());
        assert!(StreamlineBufferType::UpliftControlMask.raw_id() < EXTENSION_BUFFER_TYPE_BASE);
    }
}
