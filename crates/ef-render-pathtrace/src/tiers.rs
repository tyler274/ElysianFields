//! Hardware capability descriptors and deterministic render tier selection.

use serde::{Deserialize, Serialize};

use crate::upscaler::UpscalerBackendKind;

/// Cross-platform rendering tiers separating headless simulation from GPU fidelity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RenderTier {
    /// Headless CPU simulation and CI verification with zero GPU initialization.
    Tier0Headless,
    /// Desktop hardware path tracing (Vulkan ray query, DXR 1.2, or Metal 3/4 RT).
    Tier1DesktopPathTrace,
    /// Hybrid raster/RT desktop tier paired with temporal or ML upscaling.
    Tier2HybridUpscaled,
    /// Desktop hardware path tracing augmented with online Neural Radiance Caching.
    Tier3NeuralAssisted,
    /// Mobile or browser WebGPU compute-BVH / lightweight hybrid tier.
    Tier4MobileWebGpu,
}

/// Graphics API traversal backend exposed by the host adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraphicsApiKind {
    /// Vulkan inline ray query and ray-tracing pipeline.
    VulkanRayQuery,
    /// DirectX Raytracing 1.2 with optional opacity micromaps and SER.
    Dxr12,
    /// Apple Metal 3/4 hardware ray tracing.
    Metal34Rt,
    /// WebGPU compute-shader BVH traversal.
    WebGpuCompute,
    /// Pure CPU headless mode without a graphics device.
    SoftwareHeadless,
}

/// Qualitative capability tier for hardware acceleration subsystems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CapabilityLevel {
    /// Feature is unavailable on the adapter.
    None,
    /// Partial, emulated, or entry-level hardware support.
    Basic,
    /// Full dedicated hardware acceleration.
    Full,
}

/// Hardware or optical-flow frame-generation support classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FrameGenSupport {
    /// Frame generation is not available.
    Unavailable,
    /// Vendor-agnostic or software optical-flow frame generation.
    OpticalFlow,
    /// Dedicated hardware-accelerated frame generation.
    HardwareAssisted,
}

/// Bitmask of fine-grained ray-tracing and neural acceleration features.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct RtFeatureFlags(u32);

impl RtFeatureFlags {
    /// No optional ray-tracing features enabled.
    pub const NONE: Self = Self(0);
    /// Inline ray query traversal support.
    pub const RAY_QUERY: Self = Self(1 << 0);
    /// Full ray-tracing shader pipeline support.
    pub const RT_PIPELINE: Self = Self(1 << 1);
    /// Hardware opacity micromaps (OMMs).
    pub const OPACITY_MICROMAPS: Self = Self(1 << 2);
    /// Shader execution reordering (SER).
    pub const SHADER_EXECUTION_REORDERING: Self = Self(1 << 3);
    /// Cooperative-matrix / wave-MMA math suitable for online NRC.
    pub const COOPERATIVE_MATRIX: Self = Self(1 << 4);
    /// Frame generation runtime support.
    pub const FRAME_GEN: Self = Self(1 << 5);

    /// Construct an empty flag set.
    pub const fn empty() -> Self {
        Self::NONE
    }

    /// Construct flags from raw bits.
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Return the raw bitmask value.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Check whether all bits in `other` are set.
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Return the bitwise union of two flag sets.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Adapter capabilities queried at startup to choose a deterministic render tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareCapabilities {
    /// Active graphics traversal API.
    pub api: GraphicsApiKind,
    /// Available dedicated or unified video memory in MiB.
    pub vram_mb: u32,
    /// Dedicated ray-tracing core tier.
    pub rt_cores_tier: CapabilityLevel,
    /// Dedicated tensor / ML inference core tier.
    pub tensor_ml_tier: CapabilityLevel,
    /// Support tier for opacity micromaps and shader execution reordering.
    pub omm_ser_support: CapabilityLevel,
    /// Maximum supported secondary ray bounce depth.
    pub max_ray_depth: u8,
    /// Available frame generation acceleration class.
    pub supports_frame_gen: FrameGenSupport,
    /// Fine-grained hardware feature flags.
    pub features: RtFeatureFlags,
}

/// Deterministic render tier and upscaler configuration emitted for a host adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierSelectionPlan {
    /// Selected execution tier.
    pub tier: RenderTier,
    /// Graphics traversal API bound to this plan.
    pub api: GraphicsApiKind,
    /// Preferred fail-soft upscaler / denoiser backend.
    pub recommended_upscaler: UpscalerBackendKind,
    /// Whether online Neural Radiance Caching is enabled.
    pub enable_nrc: bool,
    /// Clamped maximum path bounce depth allocated for this tier.
    pub max_bounces: u8,
    /// Concise human-readable explanation of why this tier was selected.
    pub rationale: String,
}

const DESKTOP_HYBRID_MIN_VRAM_MB: u32 = 4096;
const DESKTOP_PT_MIN_VRAM_MB: u32 = 6144;
const DESKTOP_NRC_MIN_VRAM_MB: u32 = 8192;

/// Select the highest safe rendering tier and upscaler matching `caps`.
pub fn select_render_tier(caps: &HardwareCapabilities) -> TierSelectionPlan {
    if caps.api == GraphicsApiKind::SoftwareHeadless {
        return TierSelectionPlan {
            tier: RenderTier::Tier0Headless,
            api: caps.api,
            recommended_upscaler: UpscalerBackendKind::OpenSvgf,
            enable_nrc: false,
            max_bounces: 0,
            rationale: "Headless CPU host selected Tier 0 with zero GPU initialization.".to_owned(),
        };
    }

    if caps.api == GraphicsApiKind::WebGpuCompute {
        return TierSelectionPlan {
            tier: RenderTier::Tier4MobileWebGpu,
            api: caps.api,
            recommended_upscaler: UpscalerBackendKind::OpenSvgf,
            enable_nrc: false,
            max_bounces: caps.max_ray_depth.min(1),
            rationale:
                "WebGPU compute target selected Tier 4 with 1-bounce hybrid rays and open SVGF."
                    .to_owned(),
        };
    }

    let recommended_upscaler = select_recommended_upscaler(caps);

    if caps.vram_mb < DESKTOP_HYBRID_MIN_VRAM_MB {
        return TierSelectionPlan {
            tier: RenderTier::Tier4MobileWebGpu,
            api: caps.api,
            recommended_upscaler: UpscalerBackendKind::OpenSvgf,
            enable_nrc: false,
            max_bounces: caps.max_ray_depth.min(1),
            rationale: "VRAM below 4096 MiB selected Tier 4 constrained half-res budget."
                .to_owned(),
        };
    }

    let nrc_capable = caps.rt_cores_tier == CapabilityLevel::Full
        && caps.tensor_ml_tier == CapabilityLevel::Full
        && caps.vram_mb >= DESKTOP_NRC_MIN_VRAM_MB
        && caps.features.contains(RtFeatureFlags::COOPERATIVE_MATRIX)
        && caps.max_ray_depth >= 2;

    if nrc_capable {
        let rationale = if caps.omm_ser_support == CapabilityLevel::Full {
            "Full RT/ML cores, cooperative matrix, OMM/SER, and >=8192 MiB VRAM enabled Tier 3 NRC."
        } else {
            "Full RT/ML cores, cooperative matrix, and >=8192 MiB VRAM enabled Tier 3 NRC."
        };
        return TierSelectionPlan {
            tier: RenderTier::Tier3NeuralAssisted,
            api: caps.api,
            recommended_upscaler,
            enable_nrc: true,
            max_bounces: caps.max_ray_depth.clamp(2, 6),
            rationale: rationale.to_owned(),
        };
    }

    if caps.rt_cores_tier == CapabilityLevel::Full && caps.vram_mb >= DESKTOP_PT_MIN_VRAM_MB {
        return TierSelectionPlan {
            tier: RenderTier::Tier1DesktopPathTrace,
            api: caps.api,
            recommended_upscaler,
            enable_nrc: false,
            max_bounces: caps.max_ray_depth.clamp(1, 4),
            rationale: "Full RT cores with >=6144 MiB VRAM selected Tier 1 desktop path tracing."
                .to_owned(),
        };
    }

    TierSelectionPlan {
        tier: RenderTier::Tier2HybridUpscaled,
        api: caps.api,
        recommended_upscaler,
        enable_nrc: false,
        max_bounces: caps.max_ray_depth.min(2),
        rationale: "Entry/partial RT hardware selected Tier 2 hybrid upscaled reconstruction."
            .to_owned(),
    }
}

fn select_recommended_upscaler(caps: &HardwareCapabilities) -> UpscalerBackendKind {
    match caps.api {
        GraphicsApiKind::SoftwareHeadless | GraphicsApiKind::WebGpuCompute => {
            UpscalerBackendKind::OpenSvgf
        }
        GraphicsApiKind::Metal34Rt => {
            if caps.vram_mb >= DESKTOP_HYBRID_MIN_VRAM_MB
                && caps.supports_frame_gen != FrameGenSupport::Unavailable
            {
                UpscalerBackendKind::Fsr34
            } else {
                UpscalerBackendKind::OpenSvgf
            }
        }
        GraphicsApiKind::VulkanRayQuery | GraphicsApiKind::Dxr12 => {
            if caps.tensor_ml_tier == CapabilityLevel::Full
                && caps.supports_frame_gen == FrameGenSupport::HardwareAssisted
                && caps.features.contains(RtFeatureFlags::FRAME_GEN)
            {
                UpscalerBackendKind::DlssSrRrFg
            } else if caps.supports_frame_gen == FrameGenSupport::OpticalFlow {
                UpscalerBackendKind::Fsr34
            } else if caps.tensor_ml_tier == CapabilityLevel::Full
                && caps.features.contains(RtFeatureFlags::RAY_QUERY)
            {
                UpscalerBackendKind::XeSs2
            } else {
                UpscalerBackendKind::OpenSvgf
            }
        }
    }
}
