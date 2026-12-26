//! Upscaler backend catalog, quality presets, capability flags, and fail-closed
//! negotiation matrix bridging `ef-render-viewport-plan`.

use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};

use crate::error::UpscalerError;

/// Maximum supported dimension per display or render axis.
pub const MAX_DIMENSION_PX: u32 = 16_384;

/// Vendor-agnostic upscaler and ray-reconstruction backend identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UpscalerBackend {
    /// Native resolution rendering without temporal neural upscaling.
    Native,
    /// NVIDIA DLSS Super Resolution.
    Dlss,
    /// NVIDIA DLSS Ray Reconstruction (implies G32 Solari ReSTIR off by default).
    DlssRayReconstruction,
    /// Intel XeSS temporal upscaling.
    Xess,
    /// AMD FidelityFX Super Resolution temporal upscaling.
    Fsr,
    /// Apple MetalFX temporal/spatial upscaling.
    MetalFx,
    /// Portable browser WebGPU / WASM temporal accumulation fallback.
    WasmTemporal,
}

impl UpscalerBackend {
    /// Ordered catalog of every supported upscaler backend.
    pub const ALL: [Self; 7] = [
        Self::Native,
        Self::Dlss,
        Self::DlssRayReconstruction,
        Self::Xess,
        Self::Fsr,
        Self::MetalFx,
        Self::WasmTemporal,
    ];

    /// Stable lowercase identifier for deterministic digests and telemetry.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Dlss => "dlss",
            Self::DlssRayReconstruction => "dlss_ray_reconstruction",
            Self::Xess => "xess",
            Self::Fsr => "fsr",
            Self::MetalFx => "metal_fx",
            Self::WasmTemporal => "wasm_temporal",
        }
    }

    /// Whether this backend requires dedicated Tensor / matrix-acceleration hardware.
    #[must_use]
    pub const fn requires_tensor_cores(self) -> bool {
        matches!(self, Self::Dlss | Self::DlssRayReconstruction)
    }

    /// Whether this backend performs unified ray reconstruction denoising.
    #[must_use]
    pub const fn supports_ray_reconstruction(self) -> bool {
        matches!(self, Self::DlssRayReconstruction)
    }

    /// Whether this backend requires per-pixel motion vectors.
    #[must_use]
    pub const fn requires_motion_vectors(self) -> bool {
        !matches!(self, Self::Native)
    }

    /// Whether this backend can execute cleanly inside browser `wasm32` / WebGPU.
    #[must_use]
    pub const fn supports_wasm32(self) -> bool {
        matches!(self, Self::Native | Self::WasmTemporal)
    }

    /// Whether this backend pairs cleanly with hardware-assisted frame generation.
    #[must_use]
    pub const fn supports_frame_gen_pairing(self) -> bool {
        matches!(
            self,
            Self::Dlss | Self::DlssRayReconstruction | Self::Xess | Self::Fsr | Self::MetalFx
        )
    }

    /// Estimated GPU execution overhead at 1080p display resolution (milliseconds).
    #[must_use]
    pub const fn estimated_overhead_ms_1080p(self) -> f32 {
        match self {
            Self::Native => 0.15,
            Self::Dlss => 0.95,
            Self::DlssRayReconstruction => 1.35,
            Self::Xess => 1.25,
            Self::Fsr => 1.10,
            Self::MetalFx => 1.00,
            Self::WasmTemporal => 1.65,
        }
    }

    /// Estimated working-set VRAM footprint (MiB) scaled to the display resolution.
    #[must_use]
    pub fn working_vram_mb(self, display_width: u32, display_height: u32) -> u32 {
        let pixels = u64::from(display_width).saturating_mul(u64::from(display_height));
        let ref_1080p = 1920_u64 * 1080_u64;
        let scale_num = pixels.max(ref_1080p / 4);
        let base_1080p: u64 = match self {
            Self::Native => 16,
            Self::Dlss => 96,
            Self::DlssRayReconstruction => 148,
            Self::Xess => 112,
            Self::Fsr => 72,
            Self::MetalFx => 68,
            Self::WasmTemporal => 24,
        };
        let scaled = base_1080p.saturating_mul(scale_num) / ref_1080p;
        scaled.max(base_1080p / 2).min(u64::from(u32::MAX)) as u32
    }

    /// Fail-closed fallback backend for the given platform render target.
    #[must_use]
    pub const fn fallback_for_target(target: PlatformRenderTarget) -> Self {
        match target {
            PlatformRenderTarget::BrowserWebGpuPbr => Self::WasmTemporal,
            PlatformRenderTarget::DesktopHardwareRt | PlatformRenderTarget::MobileHybridRt => {
                Self::Native
            }
        }
    }
}

/// Resolution scaling preset shared across all upscaler backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum QualityPreset {
    /// 3.0× upscale factor (`1/3` linear render scale per axis).
    UltraPerformance,
    /// 2.0× upscale factor (`1/2` linear render scale per axis).
    Performance,
    /// 1.7× upscale factor (`~0.588` linear render scale per axis).
    Balanced,
    /// 1.5× upscale factor (`2/3` linear render scale per axis).
    Quality,
    /// 1.0× native-resolution temporal anti-aliasing (DLAA-style).
    Dlaa,
}

impl QualityPreset {
    /// Ordered catalog of every supported quality preset.
    pub const ALL: [Self; 5] = [
        Self::UltraPerformance,
        Self::Performance,
        Self::Balanced,
        Self::Quality,
        Self::Dlaa,
    ];

    /// Stable lowercase identifier for deterministic reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UltraPerformance => "ultra_performance",
            Self::Performance => "performance",
            Self::Balanced => "balanced",
            Self::Quality => "quality",
            Self::Dlaa => "dlaa",
        }
    }

    /// Linear render-to-display scaling factor per axis in `(0.0, 1.0]`.
    #[must_use]
    pub const fn render_scale(self) -> f32 {
        match self {
            Self::UltraPerformance => 1.0 / 3.0,
            Self::Performance => 0.5,
            Self::Balanced => 1.0 / 1.7,
            Self::Quality => 2.0 / 3.0,
            Self::Dlaa => 1.0,
        }
    }

    /// Recommended texture mip-bias in EV stops (`log2(render_scale) <= 0.0`).
    #[must_use]
    pub fn texture_mip_bias_ev(self) -> f32 {
        self.render_scale().log2()
    }

    /// Recommended Halton jitter phase cycle length (`round(8 * (display/render)^2)`).
    #[must_use]
    pub fn recommended_jitter_phase_count(self) -> u32 {
        let ratio = 1.0 / self.render_scale();
        let raw = (8.0 * ratio * ratio).round() as u32;
        raw.clamp(8, 128)
    }

    /// Compute internal render resolution for the requested display size.
    pub fn compute_render_resolution(
        self,
        display_width: u32,
        display_height: u32,
    ) -> Result<(u32, u32), UpscalerError> {
        validate_resolution(display_width, display_height)?;
        if self == Self::Dlaa {
            return Ok((display_width, display_height));
        }
        let scale = self.render_scale();
        let rw = ((display_width as f32 * scale).round() as u32).clamp(1, display_width);
        let rh = ((display_height as f32 * scale).round() as u32).clamp(1, display_height);
        Ok((rw, rh))
    }
}

/// GPU vendor classification used during capability negotiation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GpuVendor {
    /// NVIDIA GPU supporting DLSS / DLSS-RR when feature flags match.
    Nvidia,
    /// AMD GPU supporting FSR temporal paths.
    Amd,
    /// Intel GPU supporting XeSS XMX/DP4A paths.
    Intel,
    /// Apple silicon supporting MetalFX paths.
    Apple,
    /// Browser WebGPU / portable software or generic GPU runtime.
    GenericWebGpu,
    /// Headless CPU software reference runtime.
    CpuSoftware,
}

/// Compact capability bitflags avoiding excessive boolean struct fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CapabilityFlags(u32);

impl CapabilityFlags {
    /// Empty capability mask.
    pub const NONE: Self = Self(0);
    /// Hardware Tensor / matrix cores available.
    pub const TENSOR_CORES: Self = Self(1 << 0);
    /// Neural ray reconstruction driver/runtime support available.
    pub const RAY_RECONSTRUCTION: Self = Self(1 << 1);
    /// DP4a or Intel XMX matrix instructions available.
    pub const DP4A_OR_XMX: Self = Self(1 << 2);
    /// Apple MetalFX runtime framework available.
    pub const METAL_FX: Self = Self(1 << 3);
    /// General compute shaders available.
    pub const COMPUTE_SHADERS: Self = Self(1 << 4);
    /// Hardware optical-flow accelerator available for frame generation.
    pub const OPTICAL_FLOW: Self = Self(1 << 5);
    /// Per-pixel motion-vector buffer produced by the G-buffer pass.
    pub const MOTION_VECTORS: Self = Self(1 << 6);
    /// Low-latency Reflex-style frame pacing markers supported.
    pub const LOW_LATENCY_REFLEX: Self = Self(1 << 7);
    /// Separate post-framegen UI bypass composite layer available.
    pub const UI_BYPASS_LAYER: Self = Self(1 << 8);
    /// Reactive / transparency mask attachment produced by forward/hosiery passes.
    pub const REACTIVE_MASK: Self = Self(1 << 9);

    /// Construct flags from a raw bitmask.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Return the underlying bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Combine two capability flag sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Return `true` when every bit in `other` is set inside `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

/// Host hardware and render-graph capability descriptor for upscaler negotiation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendCapabilities {
    /// Target viewport architecture from `ef-render-viewport-plan`.
    pub target: PlatformRenderTarget,
    /// Primary GPU vendor family.
    pub vendor: GpuVendor,
    /// Runtime feature flag bitmask.
    pub flags: CapabilityFlags,
    /// Hard VRAM budget allocated to rendering + upscaler + framegen (MiB).
    pub vram_budget_mb: u32,
    /// Maximum hardware ray depth reported by the device.
    pub max_ray_depth: u8,
}

impl BackendCapabilities {
    /// Canonical desktop RTX-class hardware RT capability profile.
    #[must_use]
    pub fn desktop_rtx() -> Self {
        Self {
            target: PlatformRenderTarget::DesktopHardwareRt,
            vendor: GpuVendor::Nvidia,
            flags: CapabilityFlags::from_bits(
                CapabilityFlags::TENSOR_CORES.bits()
                    | CapabilityFlags::RAY_RECONSTRUCTION.bits()
                    | CapabilityFlags::DP4A_OR_XMX.bits()
                    | CapabilityFlags::COMPUTE_SHADERS.bits()
                    | CapabilityFlags::OPTICAL_FLOW.bits()
                    | CapabilityFlags::MOTION_VECTORS.bits()
                    | CapabilityFlags::LOW_LATENCY_REFLEX.bits()
                    | CapabilityFlags::UI_BYPASS_LAYER.bits()
                    | CapabilityFlags::REACTIVE_MASK.bits(),
            ),
            vram_budget_mb: PlatformRenderTarget::DesktopHardwareRt.vram_budget_mb(),
            max_ray_depth: 4,
        }
    }

    /// Canonical mobile/handheld hybrid RT capability profile (no hardware DLSS/optical flow).
    #[must_use]
    pub fn mobile_hybrid() -> Self {
        Self {
            target: PlatformRenderTarget::MobileHybridRt,
            vendor: GpuVendor::Amd,
            flags: CapabilityFlags::from_bits(
                CapabilityFlags::DP4A_OR_XMX.bits()
                    | CapabilityFlags::COMPUTE_SHADERS.bits()
                    | CapabilityFlags::MOTION_VECTORS.bits()
                    | CapabilityFlags::UI_BYPASS_LAYER.bits()
                    | CapabilityFlags::REACTIVE_MASK.bits(),
            ),
            vram_budget_mb: PlatformRenderTarget::MobileHybridRt.vram_budget_mb(),
            max_ray_depth: 2,
        }
    }

    /// Canonical browser WebGPU / WASM capability profile.
    #[must_use]
    pub fn webgpu_wasm() -> Self {
        Self {
            target: PlatformRenderTarget::BrowserWebGpuPbr,
            vendor: GpuVendor::GenericWebGpu,
            flags: CapabilityFlags::from_bits(
                CapabilityFlags::COMPUTE_SHADERS.bits()
                    | CapabilityFlags::MOTION_VECTORS.bits()
                    | CapabilityFlags::UI_BYPASS_LAYER.bits(),
            ),
            vram_budget_mb: PlatformRenderTarget::BrowserWebGpuPbr.vram_budget_mb(),
            max_ray_depth: 1,
        }
    }

    /// Check whether a specific upscaler backend is natively supported on this host.
    pub fn check_backend_support(
        &self,
        backend: UpscalerBackend,
        display_width: u32,
        display_height: u32,
    ) -> Result<(), String> {
        if self.target == PlatformRenderTarget::BrowserWebGpuPbr && !backend.supports_wasm32() {
            return Err(format!(
                "backend '{}' is unavailable on browser WebGPU/wasm32 target",
                backend.label()
            ));
        }

        if backend.requires_motion_vectors()
            && !self.flags.contains(CapabilityFlags::MOTION_VECTORS)
        {
            return Err(format!(
                "backend '{}' requires motion vectors",
                backend.label()
            ));
        }

        let needed_vram = backend.working_vram_mb(display_width, display_height);
        if needed_vram > self.vram_budget_mb {
            return Err(format!(
                "backend '{}' requires {needed_vram} MiB VRAM > budget {} MiB",
                backend.label(),
                self.vram_budget_mb
            ));
        }

        match backend {
            UpscalerBackend::Native => Ok(()),
            UpscalerBackend::WasmTemporal => {
                if self.flags.contains(CapabilityFlags::COMPUTE_SHADERS) {
                    Ok(())
                } else {
                    Err("backend 'wasm_temporal' requires compute shaders".to_owned())
                }
            }
            UpscalerBackend::Dlss => {
                if self.vendor != GpuVendor::Nvidia {
                    Err("backend 'dlss' requires an NVIDIA GPU".to_owned())
                } else if !self.flags.contains(CapabilityFlags::TENSOR_CORES) {
                    Err("backend 'dlss' requires Tensor Core hardware".to_owned())
                } else {
                    Ok(())
                }
            }
            UpscalerBackend::DlssRayReconstruction => {
                if self.vendor != GpuVendor::Nvidia {
                    Err("backend 'dlss_ray_reconstruction' requires an NVIDIA GPU".to_owned())
                } else if !self.flags.contains(CapabilityFlags::TENSOR_CORES) {
                    Err(
                        "backend 'dlss_ray_reconstruction' requires Tensor Core hardware"
                            .to_owned(),
                    )
                } else if !self.flags.contains(CapabilityFlags::RAY_RECONSTRUCTION) {
                    Err(
                        "backend 'dlss_ray_reconstruction' requires ray reconstruction support"
                            .to_owned(),
                    )
                } else {
                    Ok(())
                }
            }
            UpscalerBackend::Xess => {
                if self.flags.contains(CapabilityFlags::DP4A_OR_XMX)
                    && self.flags.contains(CapabilityFlags::COMPUTE_SHADERS)
                {
                    Ok(())
                } else {
                    Err("backend 'xess' requires DP4a/XMX and compute shaders".to_owned())
                }
            }
            UpscalerBackend::Fsr => {
                if self.flags.contains(CapabilityFlags::COMPUTE_SHADERS) {
                    Ok(())
                } else {
                    Err("backend 'fsr' requires compute shaders".to_owned())
                }
            }
            UpscalerBackend::MetalFx => {
                if self.vendor == GpuVendor::Apple && self.flags.contains(CapabilityFlags::METAL_FX)
                {
                    Ok(())
                } else {
                    Err("backend 'metal_fx' requires Apple silicon and MetalFX".to_owned())
                }
            }
        }
    }
}

/// Single row inside the capability negotiation matrix for a host device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityMatrixEntry {
    /// Evaluated upscaler backend.
    pub backend: UpscalerBackend,
    /// Whether this backend passed all host capability and VRAM checks.
    pub supported: bool,
    /// Fallback backend selected if unsupported.
    pub fallback_if_unsupported: UpscalerBackend,
    /// Rejection reason when `supported == false`.
    pub reason: Option<String>,
    /// Working-set VRAM requirement at the evaluated display resolution (MiB).
    pub working_vram_mb: u32,
}

/// Evaluate all 7 upscaler backends against the supplied host capabilities.
pub fn build_capability_matrix(
    caps: &BackendCapabilities,
    display_width: u32,
    display_height: u32,
) -> Result<Vec<CapabilityMatrixEntry>, UpscalerError> {
    validate_resolution(display_width, display_height)?;
    let fallback = UpscalerBackend::fallback_for_target(caps.target);
    let entries = UpscalerBackend::ALL
        .into_iter()
        .map(|backend| {
            let check = caps.check_backend_support(backend, display_width, display_height);
            let working_vram_mb = backend.working_vram_mb(display_width, display_height);
            CapabilityMatrixEntry {
                backend,
                supported: check.is_ok(),
                fallback_if_unsupported: fallback,
                reason: check.err(),
                working_vram_mb,
            }
        })
        .collect();
    Ok(entries)
}

/// Result of fail-closed upscaler backend and preset negotiation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NegotiatedUpscaler {
    /// Backend originally requested by the caller.
    pub requested: UpscalerBackend,
    /// Final selected backend after fail-closed capability negotiation.
    pub selected: UpscalerBackend,
    /// Effective quality preset (`Dlaa` when falling back to `Native`).
    pub preset: QualityPreset,
    /// Whether a fail-closed fallback occurred.
    pub fallback_applied: bool,
    /// Human-readable reason explaining the fallback, if any.
    pub fallback_reason: Option<String>,
    /// Internal render width in pixels.
    pub render_width: u32,
    /// Internal render height in pixels.
    pub render_height: u32,
    /// Target display width in pixels.
    pub display_width: u32,
    /// Target display height in pixels.
    pub display_height: u32,
    /// Working-set VRAM cost in MiB.
    pub vram_mb: u32,
    /// Recommended Halton (2,3) jitter phase count.
    pub jitter_phase_count: u32,
    /// Whether ReSTIR is enabled by default under the negotiated backend (G32 Solari rule).
    pub restir_default_enabled: bool,
    /// Estimated upscaler pass overhead in milliseconds at the negotiated display size.
    pub estimated_overhead_ms: f32,
}

/// Negotiate an upscaler backend and quality preset with fail-closed fallback to
/// `Native` (desktop/mobile) or `WasmTemporal` (browser WebGPU).
pub fn negotiate_upscaler(
    requested: UpscalerBackend,
    preset: QualityPreset,
    display_width: u32,
    display_height: u32,
    caps: &BackendCapabilities,
) -> Result<NegotiatedUpscaler, UpscalerError> {
    validate_resolution(display_width, display_height)?;

    let (selected, fallback_applied, fallback_reason) =
        match caps.check_backend_support(requested, display_width, display_height) {
            Ok(()) => (requested, false, None),
            Err(reason) => {
                let candidate = UpscalerBackend::fallback_for_target(caps.target);
                let chosen = if caps
                    .check_backend_support(candidate, display_width, display_height)
                    .is_ok()
                {
                    candidate
                } else {
                    UpscalerBackend::Native
                };
                let native_vram = chosen.working_vram_mb(display_width, display_height);
                if native_vram > caps.vram_budget_mb {
                    return Err(UpscalerError::VramBudgetExceeded {
                        requested_mb: native_vram,
                        limit_mb: caps.vram_budget_mb,
                    });
                }
                (chosen, true, Some(reason))
            }
        };

    let effective_preset = if selected == UpscalerBackend::Native {
        QualityPreset::Dlaa
    } else {
        preset
    };
    let (render_width, render_height) =
        effective_preset.compute_render_resolution(display_width, display_height)?;
    let vram_mb = selected.working_vram_mb(display_width, display_height);
    let pixel_scale = ((f64::from(display_width) * f64::from(display_height)) / (1920.0 * 1080.0))
        .max(0.25) as f32;
    let estimated_overhead_ms = selected.estimated_overhead_ms_1080p() * pixel_scale.sqrt();

    // G32 Solari rule: DLSS-RR defaults ReSTIR off.
    let restir_default_enabled = false;

    Ok(NegotiatedUpscaler {
        requested,
        selected,
        preset: effective_preset,
        fallback_applied,
        fallback_reason,
        render_width,
        render_height,
        display_width,
        display_height,
        vram_mb,
        jitter_phase_count: effective_preset.recommended_jitter_phase_count(),
        restir_default_enabled,
        estimated_overhead_ms,
    })
}

/// Validate display or render resolution bounds.
pub fn validate_resolution(width: u32, height: u32) -> Result<(), UpscalerError> {
    if width == 0 || height == 0 || width > MAX_DIMENSION_PX || height > MAX_DIMENSION_PX {
        return Err(UpscalerError::InvalidResolution { width, height });
    }
    Ok(())
}
