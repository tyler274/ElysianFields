//! Multi-backend GPU golden capture target descriptors and render-mode mapping.

use ef_diff_render::{CanonicalDiffScene, RenderDiffThreshold, RenderMode};
use ef_render_pathtrace::{GraphicsApiKind, RenderTier};
use serde::{Deserialize, Serialize};

/// Graphics API or reference execution backend targeted by golden frame captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GpuBackendTarget {
    /// Vulkan inline ray query and ray-tracing pipeline backend.
    VulkanRayQuery,
    /// DirectX Raytracing 1.2 backend.
    Dx12Dxr12,
    /// Apple Metal 3/4 hardware ray tracing backend.
    Metal34Rt,
    /// WebGPU compute-shader BVH traversal backend.
    WebGpuCompute,
    /// Pure-CPU supersampled reference backend.
    SoftwareReference,
}

impl GpuBackendTarget {
    /// Ordered list of all supported golden capture backends.
    pub const ALL: [Self; 5] = [
        Self::VulkanRayQuery,
        Self::Dx12Dxr12,
        Self::Metal34Rt,
        Self::WebGpuCompute,
        Self::SoftwareReference,
    ];

    /// Stable lowercase filesystem-safe identifier for this backend.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::VulkanRayQuery => "vulkan_ray_query",
            Self::Dx12Dxr12 => "dx12_dxr12",
            Self::Metal34Rt => "metal34_rt",
            Self::WebGpuCompute => "webgpu_compute",
            Self::SoftwareReference => "software_reference",
        }
    }

    /// Human-readable display label for reports and diagnostics.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::VulkanRayQuery => "VulkanRayQuery",
            Self::Dx12Dxr12 => "Dx12Dxr12",
            Self::Metal34Rt => "Metal34Rt",
            Self::WebGpuCompute => "WebGpuCompute",
            Self::SoftwareReference => "SoftwareReference",
        }
    }

    /// Corresponding `ef-render-pathtrace` traversal API classification.
    #[must_use]
    pub const fn graphics_api(self) -> GraphicsApiKind {
        match self {
            Self::VulkanRayQuery => GraphicsApiKind::VulkanRayQuery,
            Self::Dx12Dxr12 => GraphicsApiKind::Dxr12,
            Self::Metal34Rt => GraphicsApiKind::Metal34Rt,
            Self::WebGpuCompute => GraphicsApiKind::WebGpuCompute,
            Self::SoftwareReference => GraphicsApiKind::SoftwareHeadless,
        }
    }

    /// Canonical `ef-render-pathtrace` render tier associated with this backend.
    #[must_use]
    pub const fn default_render_tier(self) -> RenderTier {
        match self {
            Self::VulkanRayQuery | Self::Dx12Dxr12 => RenderTier::Tier1DesktopPathTrace,
            Self::Metal34Rt => RenderTier::Tier3NeuralAssisted,
            Self::WebGpuCompute => RenderTier::Tier4MobileWebGpu,
            Self::SoftwareReference => RenderTier::Tier0Headless,
        }
    }
}

/// Identifying metadata for the GPU driver and OS environment that produced a capture.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DriverFingerprint {
    /// Hardware or software vendor identifier (for example, `"mesa"`, `"nvidia"`, `"apple"`).
    pub vendor: String,
    /// Target graphics backend used for rendering.
    pub backend: GpuBackendTarget,
    /// Reported driver version string.
    pub driver_version: String,
    /// Operating system family (for example, `"linux"`, `"windows"`, `"macos"`).
    pub os_family: String,
}

impl DriverFingerprint {
    /// Construct a new [`DriverFingerprint`].
    #[must_use]
    pub fn new(
        vendor: impl Into<String>,
        backend: GpuBackendTarget,
        driver_version: impl Into<String>,
        os_family: impl Into<String>,
    ) -> Self {
        Self {
            vendor: vendor.into(),
            backend,
            driver_version: driver_version.into(),
            os_family: os_family.into(),
        }
    }

    /// Stable composite key combining OS, backend slug, vendor, and driver version.
    #[must_use]
    pub fn canonical_key(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.os_family,
            self.backend.slug(),
            self.vendor,
            self.driver_version
        )
    }
}

/// Specification describing a single canonical golden frame capture and its acceptance threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoldenCaptureSpec {
    /// Canonical differential scene to render.
    pub scene: CanonicalDiffScene,
    /// Target graphics backend represented by this capture.
    pub backend: GpuBackendTarget,
    /// Square output resolution (`resolution × resolution`).
    pub resolution: u32,
    /// Per-scene differential acceptance threshold applied during ratchet verification.
    pub threshold: RenderDiffThreshold,
}

impl GoldenCaptureSpec {
    /// Build a [`GoldenCaptureSpec`] using the default threshold preset for `scene`.
    #[must_use]
    pub const fn new(
        scene: CanonicalDiffScene,
        backend: GpuBackendTarget,
        resolution: u32,
    ) -> Self {
        Self {
            scene,
            backend,
            resolution,
            threshold: default_threshold_for_scene(scene),
        }
    }

    /// Relative POSIX path where the golden reference PNG is stored beneath `golden_dir`.
    #[must_use]
    pub fn relative_png_path(&self) -> String {
        format!("{}/{}.png", self.backend.slug(), self.scene.slug())
    }

    /// Relative POSIX path where a regression diff-heatmap PNG is emitted beneath `golden_dir`.
    #[must_use]
    pub fn relative_heatmap_path(&self) -> String {
        format!(
            "heatmaps/{}__{}.heatmap.png",
            self.backend.slug(),
            self.scene.slug()
        )
    }
}

/// Default perceptual acceptance threshold matched to the optical profile of `scene`.
#[must_use]
pub const fn default_threshold_for_scene(scene: CanonicalDiffScene) -> RenderDiffThreshold {
    match scene {
        CanonicalDiffScene::HosierySheerGradient | CanonicalDiffScene::FishnetMoireStress => {
            RenderDiffThreshold::hosiery_moire_guard()
        }
        CanonicalDiffScene::CardFoilTabletop | CanonicalDiffScene::BossSummonVfxBloom => {
            RenderDiffThreshold::strict_cross_tier()
        }
    }
}

/// Map a [`GpuBackendTarget`] cleanly to its corresponding [`RenderMode`].
#[must_use]
pub const fn backend_render_mode(backend: GpuBackendTarget) -> RenderMode {
    match backend {
        GpuBackendTarget::VulkanRayQuery | GpuBackendTarget::Dx12Dxr12 => {
            RenderMode::Tier1PathTrace
        }
        GpuBackendTarget::Metal34Rt => RenderMode::Tier3NeuralAssisted,
        GpuBackendTarget::WebGpuCompute => RenderMode::Tier4MobileWebGpu,
        GpuBackendTarget::SoftwareReference => RenderMode::SupersampledReference,
    }
}
