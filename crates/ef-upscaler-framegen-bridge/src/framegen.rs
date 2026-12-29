//! Frame-generation pacing planner enforcing optical-flow/motion-vector inputs,
//! Reflex-style latency caps, UI-bypass exclusion, VRAM budgets, and streaming caps.

use ef_asset_streaming::max_upload_bytes_for_target;
use ef_render_viewport_plan::{PlatformRenderTarget, RenderPassKind};
use ef_virtual_geometry::CLUSTER_PAGE_BYTES;
use serde::{Deserialize, Serialize};

use crate::backend::{BackendCapabilities, CapabilityFlags, UpscalerBackend, validate_resolution};
use crate::error::UpscalerError;

/// Frame-generation interpolation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FrameGenMode {
    /// No synthetic frames generated (1:1 render-to-present).
    Disabled,
    /// One generated frame inserted between every pair of rendered frames (2x output rate).
    Interpolated2x,
    /// Two generated frames inserted between every pair of rendered frames (3x output rate).
    Interpolated3x,
}

impl FrameGenMode {
    /// Stable lowercase label for deterministic reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Interpolated2x => "interpolated_2x",
            Self::Interpolated3x => "interpolated_3x",
        }
    }

    /// Number of synthetic frames generated per real rendered frame.
    #[must_use]
    pub const fn generated_frames_per_rendered(self) -> u32 {
        match self {
            Self::Disabled => 0,
            Self::Interpolated2x => 1,
            Self::Interpolated3x => 2,
        }
    }

    /// Output frame-rate multiplier.
    #[must_use]
    pub const fn multiplier(self) -> u32 {
        1 + self.generated_frames_per_rendered()
    }

    /// Step down one interpolation tier for fail-closed budget enforcement.
    #[must_use]
    pub const fn step_down(self) -> Self {
        match self {
            Self::Interpolated3x => Self::Interpolated2x,
            Self::Interpolated2x | Self::Disabled => Self::Disabled,
        }
    }
}

/// Optical-flow, motion-vector, and UI-bypass buffer readiness audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameGenInputRequirements {
    /// Required capability flags for safe frame interpolation.
    pub required_flags: CapabilityFlags,
    /// Flags provided by the active host/render-graph configuration.
    pub provided_flags: CapabilityFlags,
    /// Human-readable names of missing prerequisites.
    pub missing_requirements: Vec<String>,
    /// Whether all prerequisites were satisfied.
    pub satisfied: bool,
}

/// Tactical UI bypass exclusion contract ensuring HUD/card text is never interpolated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiBypassPlan {
    /// Whether UI/HUD layers are strictly excluded from optical-flow interpolation.
    pub excluded_from_interpolation: bool,
    /// Canonical `ef-render-viewport-plan` pass ID composited after frame generation.
    pub hud_pass_id: String,
    /// Whether UI composition occurs strictly post-framegen.
    pub post_framegen_composite: bool,
}

/// Pacing and latency budget inputs for [`plan_frame_generation`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameGenRequest {
    /// Desired interpolation mode.
    pub requested_mode: FrameGenMode,
    /// Negotiated upscaler backend paired with frame generation.
    pub upscaler: UpscalerBackend,
    /// Display width in pixels.
    pub display_width: u32,
    /// Display height in pixels.
    pub display_height: u32,
    /// Base render-graph frame time (ms) excluding upscaler and framegen.
    pub base_render_ms: f32,
    /// Upscaler pass overhead (ms).
    pub upscale_ms: f32,
    /// Base render-graph VRAM footprint (MiB) excluding upscaler and framegen.
    pub base_vram_mb: u32,
    /// Negotiated upscaler working-set VRAM (MiB).
    pub upscaler_vram_mb: u32,
    /// Maximum allowed end-to-end latency (ms), Reflex-style ceiling.
    pub max_latency_cap_ms: f32,
    /// Present queue depth (clamped to 1 when Reflex markers are enabled).
    pub queue_depth: u32,
}

/// Reflex-style low-latency pacing state paired with frame generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReflexPacingMode {
    /// Low-latency markers active; present queue depth clamped to 1 frame.
    Active,
    /// Standard queue pacing; Reflex-style markers unavailable.
    Standard,
}

/// Output plan emitted by [`plan_frame_generation`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameGenPlan {
    /// Mode originally requested by the caller.
    pub requested_mode: FrameGenMode,
    /// Final active mode after fail-closed capability, UI-bypass, VRAM, and latency gates.
    pub active_mode: FrameGenMode,
    /// Whether fail-closed fallback reduced or disabled interpolation.
    pub fallback_applied: bool,
    /// Explanation of why fallback occurred, if any.
    pub fallback_reason: Option<String>,
    /// Paired upscaler backend.
    pub upscaler: UpscalerBackend,
    /// Optical-flow / motion-vector / UI-bypass prerequisite audit.
    pub input_requirements: FrameGenInputRequirements,
    /// Tactical UI bypass exclusion metadata.
    pub ui_bypass: UiBypassPlan,
    /// Estimated end-to-end latency in milliseconds.
    pub estimated_latency_ms: f32,
    /// Enforced Reflex-style latency ceiling in milliseconds.
    pub max_latency_cap_ms: f32,
    /// Whether `estimated_latency_ms <= max_latency_cap_ms`.
    pub latency_within_cap: bool,
    /// Estimated effective presented frame rate after interpolation.
    pub effective_output_fps: u32,
    /// Total VRAM usage across render graph + upscaler + framegen (MiB).
    pub vram_used_mb: u32,
    /// Platform VRAM budget cap (MiB).
    pub vram_limit_mb: u32,
    /// Whether `vram_used_mb <= vram_limit_mb`.
    pub vram_within_budget: bool,
    /// Whether Reflex-style low-latency pacing markers are active.
    pub reflex_pacing: ReflexPacingMode,
    /// Per-frame streaming upload cap bridged from `ef-asset-streaming`.
    pub streaming_upload_bytes_per_frame: u64,
    /// Demand-paged cluster page size bridged from `ef-virtual-geometry`.
    pub virtual_geometry_page_bytes: u64,
}

/// Estimate frame-generation transient buffer VRAM footprint in MiB.
#[must_use]
pub fn estimate_framegen_vram_mb(
    mode: FrameGenMode,
    display_width: u32,
    display_height: u32,
) -> u32 {
    if mode == FrameGenMode::Disabled {
        return 0;
    }
    let pixels = u64::from(display_width).saturating_mul(u64::from(display_height));
    let ref_1080p = 1920_u64 * 1080_u64;
    let base_1080p: u64 = match mode {
        FrameGenMode::Disabled => 0,
        FrameGenMode::Interpolated2x => 180,
        FrameGenMode::Interpolated3x => 290,
    };
    let scaled = base_1080p.saturating_mul(pixels.max(ref_1080p / 4)) / ref_1080p;
    scaled.max(base_1080p / 2).min(u64::from(u32::MAX)) as u32
}

/// Estimate frame-generation GPU pass overhead (ms) per rendered frame.
#[must_use]
pub fn estimate_framegen_overhead_ms(
    mode: FrameGenMode,
    display_width: u32,
    display_height: u32,
) -> f32 {
    if mode == FrameGenMode::Disabled {
        return 0.0;
    }
    let pixel_scale = ((f64::from(display_width) * f64::from(display_height)) / (1920.0 * 1080.0))
        .max(0.25) as f32;
    let per_generated = 1.15 * pixel_scale.sqrt();
    per_generated * mode.generated_frames_per_rendered() as f32
}

/// Default Reflex-style latency ceiling (ms) for each platform target.
#[must_use]
pub const fn default_latency_cap_ms(target: PlatformRenderTarget) -> f32 {
    match target {
        PlatformRenderTarget::DesktopHardwareRt => 35.0,
        PlatformRenderTarget::MobileHybridRt => 45.0,
        PlatformRenderTarget::BrowserWebGpuPbr => 66.7,
    }
}

/// Audit required optical-flow, motion-vector, and UI-bypass prerequisites.
#[must_use]
pub fn audit_framegen_requirements(caps: &BackendCapabilities) -> FrameGenInputRequirements {
    let required_flags = CapabilityFlags::from_bits(
        CapabilityFlags::OPTICAL_FLOW.bits()
            | CapabilityFlags::MOTION_VECTORS.bits()
            | CapabilityFlags::UI_BYPASS_LAYER.bits(),
    );
    let mut missing = Vec::new();
    if !caps.flags.contains(CapabilityFlags::OPTICAL_FLOW) {
        missing.push("optical_flow".to_owned());
    }
    if !caps.flags.contains(CapabilityFlags::MOTION_VECTORS) {
        missing.push("motion_vectors".to_owned());
    }
    if !caps.flags.contains(CapabilityFlags::UI_BYPASS_LAYER) {
        missing.push("ui_bypass_layer".to_owned());
    }
    let satisfied = missing.is_empty();
    FrameGenInputRequirements {
        required_flags,
        provided_flags: caps.flags,
        missing_requirements: missing,
        satisfied,
    }
}

/// Compute end-to-end latency estimate (ms) with Reflex-style queue clamping.
#[must_use]
pub fn estimate_end_to_end_latency_ms(
    mode: FrameGenMode,
    base_render_ms: f32,
    upscale_ms: f32,
    display_width: u32,
    display_height: u32,
    queue_depth: u32,
    reflex_enabled: bool,
) -> f32 {
    let safe_base = if base_render_ms.is_finite() && base_render_ms > 0.0 {
        base_render_ms
    } else {
        0.0
    };
    let safe_upscale = if upscale_ms.is_finite() && upscale_ms > 0.0 {
        upscale_ms
    } else {
        0.0
    };
    let effective_queue = if reflex_enabled {
        queue_depth.clamp(1, 1)
    } else {
        queue_depth.max(1)
    };
    let fg_overhead = estimate_framegen_overhead_ms(mode, display_width, display_height);
    let interp_cadence_penalty = 0.5 * safe_base * mode.generated_frames_per_rendered() as f32;
    safe_base * (effective_queue as f32) + safe_upscale + fg_overhead + interp_cadence_penalty
}

/// Build a fail-closed frame-generation pacing plan enforcing optical-flow/motion-vector
/// requirements, UI-bypass exclusion, VRAM budget limits, and Reflex-style latency caps.
pub fn plan_frame_generation(
    request: &FrameGenRequest,
    caps: &BackendCapabilities,
) -> Result<FrameGenPlan, UpscalerError> {
    validate_resolution(request.display_width, request.display_height)?;
    validate_timing("base_render_ms", request.base_render_ms)?;
    validate_timing("upscale_ms", request.upscale_ms)?;
    if !request.max_latency_cap_ms.is_finite() || request.max_latency_cap_ms <= 0.0 {
        return Err(UpscalerError::NonFiniteValue(
            "max_latency_cap_ms must be finite and > 0".to_owned(),
        ));
    }

    let input_requirements = audit_framegen_requirements(caps);
    let reflex_pacing_active = caps.flags.contains(CapabilityFlags::LOW_LATENCY_REFLEX);
    let hud_pass_id = RenderPassKind::TacticalClarityOverlayComposite
        .default_pass_id()
        .to_owned();

    let mut active_mode = request.requested_mode;
    let mut fallback_reasons: Vec<String> = Vec::new();

    if active_mode != FrameGenMode::Disabled {
        if caps.target == PlatformRenderTarget::BrowserWebGpuPbr {
            active_mode = FrameGenMode::Disabled;
            fallback_reasons
                .push("frame generation unavailable on browser WebGPU target".to_owned());
        } else if !request.upscaler.supports_frame_gen_pairing() {
            active_mode = FrameGenMode::Disabled;
            fallback_reasons.push(format!(
                "upscaler '{}' cannot pair with frame generation",
                request.upscaler.label()
            ));
        } else if !input_requirements.satisfied {
            active_mode = FrameGenMode::Disabled;
            fallback_reasons.push(format!(
                "missing prerequisites: {}",
                input_requirements.missing_requirements.join(", ")
            ));
        }
    }

    // Fail-closed VRAM cap enforcement: step down 3x -> 2x -> Disabled.
    let base_plus_upscaler_vram = request
        .base_vram_mb
        .saturating_add(request.upscaler_vram_mb);
    if base_plus_upscaler_vram > caps.vram_budget_mb {
        return Err(UpscalerError::VramBudgetExceeded {
            requested_mb: base_plus_upscaler_vram,
            limit_mb: caps.vram_budget_mb,
        });
    }

    while active_mode != FrameGenMode::Disabled {
        let fg_vram =
            estimate_framegen_vram_mb(active_mode, request.display_width, request.display_height);
        let total = base_plus_upscaler_vram.saturating_add(fg_vram);
        if total <= caps.vram_budget_mb {
            break;
        }
        fallback_reasons.push(format!(
            "VRAM cap stepped down {} ({total} MiB > {} MiB)",
            active_mode.label(),
            caps.vram_budget_mb
        ));
        active_mode = active_mode.step_down();
    }

    // Fail-closed Reflex-style latency cap enforcement: step down 3x -> 2x -> Disabled.
    while active_mode != FrameGenMode::Disabled {
        let lat = estimate_end_to_end_latency_ms(
            active_mode,
            request.base_render_ms,
            request.upscale_ms,
            request.display_width,
            request.display_height,
            request.queue_depth,
            reflex_pacing_active,
        );
        if lat <= request.max_latency_cap_ms {
            break;
        }
        fallback_reasons.push(format!(
            "latency cap stepped down {} ({lat:.2} ms > {:.2} ms)",
            active_mode.label(),
            request.max_latency_cap_ms
        ));
        active_mode = active_mode.step_down();
    }

    let fg_vram =
        estimate_framegen_vram_mb(active_mode, request.display_width, request.display_height);
    let vram_used_mb = base_plus_upscaler_vram.saturating_add(fg_vram);
    let vram_within_budget = vram_used_mb <= caps.vram_budget_mb;

    let estimated_latency_ms = estimate_end_to_end_latency_ms(
        active_mode,
        request.base_render_ms,
        request.upscale_ms,
        request.display_width,
        request.display_height,
        request.queue_depth,
        reflex_pacing_active,
    );
    if !estimated_latency_ms.is_finite() {
        return Err(UpscalerError::NonFiniteValue(
            "estimated_latency_ms overflowed to non-finite".to_owned(),
        ));
    }
    let latency_within_cap = estimated_latency_ms <= request.max_latency_cap_ms;

    let frame_time_ms = (request.base_render_ms + request.upscale_ms).max(1.0);
    let base_fps = (1000.0 / frame_time_ms).floor() as u32;
    let target_fps = caps.target.target_fps();
    let effective_output_fps = base_fps
        .min(target_fps)
        .saturating_mul(active_mode.multiplier());

    let ui_bypass = UiBypassPlan {
        excluded_from_interpolation: true,
        hud_pass_id,
        post_framegen_composite: true,
    };

    let fallback_applied = active_mode != request.requested_mode;
    let fallback_reason = if fallback_reasons.is_empty() {
        None
    } else {
        Some(fallback_reasons.join("; "))
    };

    Ok(FrameGenPlan {
        requested_mode: request.requested_mode,
        active_mode,
        fallback_applied,
        fallback_reason,
        upscaler: request.upscaler,
        input_requirements,
        ui_bypass,
        estimated_latency_ms,
        max_latency_cap_ms: request.max_latency_cap_ms,
        latency_within_cap,
        effective_output_fps,
        vram_used_mb,
        vram_limit_mb: caps.vram_budget_mb,
        vram_within_budget,
        reflex_pacing: if reflex_pacing_active {
            ReflexPacingMode::Active
        } else {
            ReflexPacingMode::Standard
        },
        streaming_upload_bytes_per_frame: max_upload_bytes_for_target(caps.target),
        virtual_geometry_page_bytes: CLUSTER_PAGE_BYTES,
    })
}

/// Strictly validate that a frame-generation plan excludes tactical UI from interpolation.
pub fn validate_ui_bypass_strict(plan: &FrameGenPlan) -> Result<(), UpscalerError> {
    if plan.active_mode != FrameGenMode::Disabled
        && (!plan.ui_bypass.excluded_from_interpolation || !plan.ui_bypass.post_framegen_composite)
    {
        return Err(UpscalerError::UiBypassViolation(
            "tactical HUD/card text must be composited post-framegen".to_owned(),
        ));
    }
    Ok(())
}

fn validate_timing(field: &str, value: f32) -> Result<(), UpscalerError> {
    if !value.is_finite() || value < 0.0 {
        return Err(UpscalerError::NonFiniteValue(format!(
            "{field} must be finite and >= 0"
        )));
    }
    Ok(())
}
