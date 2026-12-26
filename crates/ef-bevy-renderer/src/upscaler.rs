//! Multi-vendor upscaler and ray-reconstruction bridge with automatic safe fallback
//! to open spatiotemporal SVGF/TAA on WebGPU, headless CI, and non-RT adapters.

use bevy::prelude::Resource;
use ef_render_pathtrace::{
    DemodulatedGuideSet, DlssBackend, FsrBackend, OpenSvgfBackend, UpscaleResult, UpscalerBackend,
    UpscalerBackendKind, XeSsBackend,
};
use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};

use crate::profiler::HardwareExecutionLabel;
use crate::restir::DecorrelationConfig;

/// Active super-resolution and reconstruction backend selected for the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActiveUpscalerKind {
    /// Super Resolution + Ray Reconstruction + optional Frame Generation.
    DlssSrRr,
    /// Cross-vendor temporal super-resolution and optical-flow pacing.
    Fsr4,
    /// AI super-resolution with low-latency frame synchronization.
    Xess2,
    /// Universal open variance-guided spatiotemporal SVGF/TAA fallback.
    SvgfTaaFallback,
}

impl ActiveUpscalerKind {
    /// Ordered list of all supported upscaler bridge kinds.
    pub const ALL: [Self; 4] = [
        Self::DlssSrRr,
        Self::Fsr4,
        Self::Xess2,
        Self::SvgfTaaFallback,
    ];

    /// Stable lowercase identifier for reports and logs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DlssSrRr => "dlss_sr_rr",
            Self::Fsr4 => "fsr4",
            Self::Xess2 => "xess2",
            Self::SvgfTaaFallback => "svgf_taa_fallback",
        }
    }

    /// Map to the matching `ef-render-pathtrace` backend discriminant.
    #[must_use]
    pub const fn to_pathtrace_backend(self) -> UpscalerBackendKind {
        match self {
            Self::DlssSrRr => UpscalerBackendKind::DlssSrRrFg,
            Self::Fsr4 => UpscalerBackendKind::Fsr34,
            Self::Xess2 => UpscalerBackendKind::XeSs2,
            Self::SvgfTaaFallback => UpscalerBackendKind::OpenSvgf,
        }
    }

    /// Map from an `ef-render-pathtrace` backend discriminant.
    #[must_use]
    pub const fn from_pathtrace_backend(kind: UpscalerBackendKind) -> Self {
        match kind {
            UpscalerBackendKind::DlssSrRrFg => Self::DlssSrRr,
            UpscalerBackendKind::Fsr34 => Self::Fsr4,
            UpscalerBackendKind::XeSs2 => Self::Xess2,
            UpscalerBackendKind::OpenSvgf => Self::SvgfTaaFallback,
        }
    }

    /// Whether this backend supports neural ray reconstruction.
    #[must_use]
    pub const fn supports_ray_reconstruction(self) -> bool {
        matches!(self, Self::DlssSrRr)
    }

    /// Whether this backend supports optical-flow or hardware frame generation.
    #[must_use]
    pub const fn supports_frame_gen(self) -> bool {
        matches!(self, Self::DlssSrRr | Self::Fsr4)
    }
}

/// Active upscaler bridge configuration stored in the Bevy ECS world.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpscalerBridgeConfig {
    /// Target platform rendering envelope.
    pub target: PlatformRenderTarget,
    /// Explicit host hardware classification governing fallback decisions.
    pub hardware_label: HardwareExecutionLabel,
    /// Currently selected primary upscaler backend.
    pub active_upscaler: ActiveUpscalerKind,
    /// Guaranteed cross-platform fallback backend (always [`ActiveUpscalerKind::SvgfTaaFallback`]).
    pub fallback_upscaler: ActiveUpscalerKind,
    /// Internal rendering resolution scale factor in `(0.0, 1.0]`.
    pub render_scale: f32,
    /// Whether neural ray reconstruction is active on this configuration.
    pub enable_ray_reconstruction: bool,
    /// Whether frame generation is permitted on this configuration.
    pub enable_frame_gen: bool,
    /// Stochastic decorrelation settings auto-enabled for [`ActiveUpscalerKind::DlssSrRr`].
    pub decorrelation: DecorrelationConfig,
}

impl UpscalerBridgeConfig {
    /// Whether this configuration fell back to the universal open SVGF/TAA path.
    #[must_use]
    pub const fn is_fallback(&self) -> bool {
        matches!(self.active_upscaler, ActiveUpscalerKind::SvgfTaaFallback)
    }

    /// Whether demodulated diffuse/specular guide buffers are required.
    #[must_use]
    pub const fn requires_demodulated_guides(&self) -> bool {
        true
    }
}

/// Select the safest, highest-fidelity upscaler backend for `(target, hardware_label)`.
///
/// Automatically falls back to [`ActiveUpscalerKind::SvgfTaaFallback`] on
/// [`HardwareExecutionLabel::HeadlessCi`], [`HardwareExecutionLabel::SoftwareWebGpu`],
/// and [`PlatformRenderTarget::BrowserWebGpuPbr`].
#[must_use]
pub fn select_upscaler_for_platform(
    target: PlatformRenderTarget,
    hardware_label: HardwareExecutionLabel,
) -> UpscalerBridgeConfig {
    let fallback_upscaler = ActiveUpscalerKind::SvgfTaaFallback;

    let active_upscaler = match (target, hardware_label) {
        (PlatformRenderTarget::BrowserWebGpuPbr, _)
        | (_, HardwareExecutionLabel::HeadlessCi | HardwareExecutionLabel::SoftwareWebGpu) => {
            ActiveUpscalerKind::SvgfTaaFallback
        }
        (PlatformRenderTarget::MobileHybridRt, HardwareExecutionLabel::MobileSoc)
        | (PlatformRenderTarget::DesktopHardwareRt, HardwareExecutionLabel::MobileSoc) => {
            ActiveUpscalerKind::Fsr4
        }
        (
            PlatformRenderTarget::DesktopHardwareRt | PlatformRenderTarget::MobileHybridRt,
            HardwareExecutionLabel::DesktopRtGpu,
        ) => {
            let plan = target.tier_selection_plan();
            ActiveUpscalerKind::from_pathtrace_backend(plan.recommended_upscaler)
        }
    };

    let render_scale = match (target, active_upscaler) {
        (PlatformRenderTarget::BrowserWebGpuPbr, _) => 1.0,
        (PlatformRenderTarget::MobileHybridRt, _) => 0.67,
        (PlatformRenderTarget::DesktopHardwareRt, ActiveUpscalerKind::SvgfTaaFallback) => 1.0,
        (PlatformRenderTarget::DesktopHardwareRt, _) => 0.75,
    };

    let enable_ray_reconstruction = active_upscaler.supports_ray_reconstruction()
        && matches!(hardware_label, HardwareExecutionLabel::DesktopRtGpu);
    let enable_frame_gen = active_upscaler.supports_frame_gen()
        && matches!(hardware_label, HardwareExecutionLabel::DesktopRtGpu)
        && matches!(target, PlatformRenderTarget::DesktopHardwareRt);
    let decorrelation = DecorrelationConfig::for_upscaler(active_upscaler);

    UpscalerBridgeConfig {
        target,
        hardware_label,
        active_upscaler,
        fallback_upscaler,
        render_scale,
        enable_ray_reconstruction,
        enable_frame_gen,
        decorrelation,
    }
}

/// Dispatch deterministic frame reconstruction through the configured backend contract
/// in `ef-render-pathtrace`.
#[must_use]
pub fn reconstruct_with_bridge(
    config: &UpscalerBridgeConfig,
    guide: &DemodulatedGuideSet,
) -> UpscaleResult {
    match config.active_upscaler {
        ActiveUpscalerKind::DlssSrRr => DlssBackend.reconstruct_frame(guide),
        ActiveUpscalerKind::Fsr4 => FsrBackend.reconstruct_frame(guide),
        ActiveUpscalerKind::Xess2 => XeSsBackend.reconstruct_frame(guide),
        ActiveUpscalerKind::SvgfTaaFallback => OpenSvgfBackend.reconstruct_frame(guide),
    }
}
