//! Deterministic Halton (2, 3) sub-pixel jitter sequence, reactive / hosiery edge
//! protection masks, and the G32 Solari ReSTIR-off-by-default rule under DLSS-RR.

use ef_neural_render_frontier::ReservoirLayerKind;
use ef_render_viewport_plan::{
    HosieryWeaveKind, NYQUIST_CRITICAL_COVERAGE_PX, compute_anti_moire_mip_bias_ev,
};
use serde::{Deserialize, Serialize};

use crate::backend::{QualityPreset, UpscalerBackend, validate_resolution};
use crate::error::UpscalerError;

/// Maximum Halton jitter cycle length accepted by sequence builders.
pub const MAX_JITTER_PHASE_COUNT: u32 = 256;

/// Canonical G32 Solari active-light count threshold enabling unified ReSTIR opt-in.
pub const G32_MANY_LIGHT_RESTIR_THRESHOLD: u32 = 64;

/// Compute the exact base-`base` radical inverse (Halton sequence value) in `[0.0, 1.0)`.
#[must_use]
pub fn halton_value(mut index: u32, base: u32) -> f32 {
    if index == 0 || base < 2 {
        return 0.0;
    }
    let mut f = 1.0_f64;
    let mut result = 0.0_f64;
    let base_f = f64::from(base);
    while index > 0 {
        f /= base_f;
        result += f * f64::from(index % base);
        index /= base;
    }
    result as f32
}

/// Single deterministic sub-pixel jitter offset generated from Halton `(2, 3)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JitterSample {
    /// Zero-based index inside the current phase cycle.
    pub phase_index: u32,
    /// Unscaled offset in render pixels within `[-0.5, 0.5]`.
    pub render_offset_px: [f32; 2],
    /// Offset scaled by `render_to_display_ratio` for display-space stability checks.
    pub scaled_offset_px: [f32; 2],
    /// Linear render-to-display ratio (`render_width / display_width`).
    pub render_to_display_ratio: f32,
}

/// Full cyclic Halton `(2, 3)` jitter schedule paired with a quality preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JitterSequence {
    /// Quality preset determining the render-to-display ratio.
    pub preset: QualityPreset,
    /// Number of samples in one repeating jitter cycle.
    pub phase_count: u32,
    /// Linear render-to-display ratio used to scale sample offsets.
    pub render_to_display_ratio: f32,
    /// Precomputed deterministic jitter samples.
    pub samples: Vec<JitterSample>,
}

impl JitterSequence {
    /// Fetch the cyclic jitter sample for an arbitrary frame index.
    #[must_use]
    pub fn sample_for_frame(&self, frame_index: u64) -> JitterSample {
        if self.samples.is_empty() {
            return JitterSample {
                phase_index: 0,
                render_offset_px: [0.0, 0.0],
                scaled_offset_px: [0.0, 0.0],
                render_to_display_ratio: 1.0,
            };
        }
        let sample_len = u64::try_from(self.samples.len()).unwrap_or(u64::MAX);
        let modulus = u64::from(self.phase_count).min(sample_len).max(1);
        let idx = usize::try_from(frame_index % modulus).unwrap_or(0);
        self.samples.get(idx).copied().unwrap_or(self.samples[0])
    }
}

/// Generate a deterministic Halton `(2, 3)` sub-pixel jitter sequence scaled by the
/// actual render-to-display resolution ratio.
pub fn generate_halton_jitter_sequence(
    preset: QualityPreset,
    display_width: u32,
    display_height: u32,
    phase_count: u32,
) -> Result<JitterSequence, UpscalerError> {
    validate_resolution(display_width, display_height)?;
    if phase_count == 0 || phase_count > MAX_JITTER_PHASE_COUNT {
        return Err(UpscalerError::InvalidJitterPhaseCount { count: phase_count });
    }
    let (render_w, _render_h) = preset.compute_render_resolution(display_width, display_height)?;
    let ratio = (render_w as f32 / display_width as f32).clamp(0.1, 1.0);

    let samples = (0..phase_count)
        .map(|phase_index| {
            let hx = halton_value(phase_index + 1, 2) - 0.5;
            let hy = halton_value(phase_index + 1, 3) - 0.5;
            let render_offset_px = [hx.clamp(-0.5, 0.5), hy.clamp(-0.5, 0.5)];
            let scaled_offset_px = [render_offset_px[0] * ratio, render_offset_px[1] * ratio];
            JitterSample {
                phase_index,
                render_offset_px,
                scaled_offset_px,
                render_to_display_ratio: ratio,
            }
        })
        .collect();

    Ok(JitterSequence {
        preset,
        phase_count,
        render_to_display_ratio: ratio,
        samples,
    })
}

/// Bitflag mask controlling reactive, transparency, and hosiery edge protection
/// fed to temporal upscalers and DLSS Ray Reconstruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReactiveMaskFlags(u32);

impl ReactiveMaskFlags {
    /// No special reactive protection enabled.
    pub const NONE: Self = Self(0);
    /// Alpha-blended or transmissive surface requiring reactive weight.
    pub const ALPHA_TRANSPARENCY: Self = Self(1 << 0);
    /// Sheer nylon / denier hosiery grazing edge protection.
    pub const HOSIERY_SHEER_EDGE: Self = Self(1 << 1);
    /// Open diamond fishnet lattice prone to temporal moire shimmer.
    pub const FISHNET_OPEN_LATTICE: Self = Self(1 << 2);
    /// Scalloped lace trim requiring elevated band-limiting and clamping.
    pub const LACE_TRIM_EDGE: Self = Self(1 << 3);
    /// Additive VFX / Path aura overlay excluded from heavy history accumulation.
    pub const VFX_ADDITIVE: Self = Self(1 << 4);
    /// Foil/bevel specular highlight protection on tabletop cards.
    pub const CARD_FOIL_SPECULAR: Self = Self(1 << 5);
    /// Disoccluded temporal history detected via neural frontier reservoir layer checks.
    pub const DISOCCLUDED_HISTORY: Self = Self(1 << 6);
    /// Sub-pixel hair or LSS cord strand requiring sharper history rejection.
    pub const SUBPIXEL_HAIR_STRAND: Self = Self(1 << 7);

    /// Construct flags from a raw bitmask.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Return raw bitmask value.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Combine two reactive flag masks.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Check whether all bits in `other` are set inside `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Return `true` if any hosiery/fishnet/lace protection flag is set.
    #[must_use]
    pub const fn has_hosiery_protection(self) -> bool {
        (self.0
            & (Self::HOSIERY_SHEER_EDGE.0 | Self::FISHNET_OPEN_LATTICE.0 | Self::LACE_TRIM_EDGE.0))
            != 0
    }
}

/// Reactive mask directive passed alongside G-buffer and motion-vector attachments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReactiveMaskDirective {
    /// Active protection flags.
    pub flags: ReactiveMaskFlags,
    /// Reactive weight in `[0.0, 1.0]` steering temporal blend toward current frame.
    pub reactive_weight: f32,
    /// Transparency composition weight in `[0.0, 1.0]`.
    pub transparency_composition: f32,
    /// Positive anti-moire mip-bias (EV stops) synced with `ef-render-viewport-plan`.
    pub hosiery_mip_bias_ev: f32,
    /// Whether temporal history clamping must be strictly tightened this frame.
    pub force_history_clamp: bool,
    /// Associated hosiery weave family, when present.
    pub hosiery_weave: Option<HosieryWeaveKind>,
}

/// Translate a multi-layer reservoir splat classification from `ef-neural-render-frontier`
/// into reactive mask flags.
#[must_use]
pub const fn reactive_flags_from_reservoir(
    layer: ReservoirLayerKind,
    disoccluded: bool,
) -> ReactiveMaskFlags {
    let base = if disoccluded {
        ReactiveMaskFlags::DISOCCLUDED_HISTORY
    } else {
        ReactiveMaskFlags::NONE
    };
    match layer {
        ReservoirLayerKind::Foreground => base,
        ReservoirLayerKind::Midground => base,
        ReservoirLayerKind::Background => base.union(ReactiveMaskFlags::ALPHA_TRANSPARENCY),
    }
}

/// Build a validated reactive mask directive for hosiery, transparency, and disocclusion protection.
pub fn build_reactive_mask_directive(
    weave: Option<HosieryWeaveKind>,
    projected_coverage_px: f32,
    hero_3d_count: usize,
    reservoir_layer: ReservoirLayerKind,
    reservoir_disoccluded: bool,
    extra_flags: ReactiveMaskFlags,
) -> Result<ReactiveMaskDirective, UpscalerError> {
    if !projected_coverage_px.is_finite() || projected_coverage_px <= 0.0 {
        return Err(UpscalerError::NonFiniteValue(
            "projected_coverage_px must be finite and > 0".to_owned(),
        ));
    }

    let mut flags = extra_flags.union(reactive_flags_from_reservoir(
        reservoir_layer,
        reservoir_disoccluded,
    ));
    let mut reactive_weight = 0.05_f32;
    let mut transparency_composition = 0.0_f32;
    let mut hosiery_mip_bias_ev = 0.0_f32;

    if let Some(kind) = weave {
        hosiery_mip_bias_ev =
            compute_anti_moire_mip_bias_ev(kind, projected_coverage_px, hero_3d_count);
        flags = flags.union(ReactiveMaskFlags::ALPHA_TRANSPARENCY);
        let below_nyquist = projected_coverage_px < NYQUIST_CRITICAL_COVERAGE_PX;
        match kind {
            HosieryWeaveKind::SheerNylonDenier20 => {
                flags = flags.union(ReactiveMaskFlags::HOSIERY_SHEER_EDGE);
                reactive_weight = if below_nyquist { 0.65 } else { 0.40 };
                transparency_composition = 0.45;
            }
            HosieryWeaveKind::OpaqueMicrofiber => {
                flags = flags.union(ReactiveMaskFlags::HOSIERY_SHEER_EDGE);
                reactive_weight = if below_nyquist { 0.35 } else { 0.20 };
                transparency_composition = 0.15;
            }
            HosieryWeaveKind::DiamondFishnet => {
                flags = flags
                    .union(ReactiveMaskFlags::HOSIERY_SHEER_EDGE)
                    .union(ReactiveMaskFlags::FISHNET_OPEN_LATTICE);
                reactive_weight = if below_nyquist { 0.85 } else { 0.58 };
                transparency_composition = 0.65;
            }
            HosieryWeaveKind::LaceTrim => {
                flags = flags
                    .union(ReactiveMaskFlags::HOSIERY_SHEER_EDGE)
                    .union(ReactiveMaskFlags::LACE_TRIM_EDGE);
                reactive_weight = if below_nyquist { 0.88 } else { 0.62 };
                transparency_composition = 0.70;
            }
        }
    }

    if flags.contains(ReactiveMaskFlags::VFX_ADDITIVE) {
        reactive_weight = reactive_weight.max(0.75);
        transparency_composition = transparency_composition.max(0.80);
    }
    if flags.contains(ReactiveMaskFlags::CARD_FOIL_SPECULAR) {
        reactive_weight = reactive_weight.max(0.50);
    }
    if flags.contains(ReactiveMaskFlags::SUBPIXEL_HAIR_STRAND) {
        reactive_weight = reactive_weight.max(0.60);
    }
    if reservoir_disoccluded {
        reactive_weight = reactive_weight.max(0.92);
    }

    let force_history_clamp = reservoir_disoccluded
        || flags.has_hosiery_protection()
        || flags.contains(ReactiveMaskFlags::SUBPIXEL_HAIR_STRAND);

    Ok(ReactiveMaskDirective {
        flags,
        reactive_weight: reactive_weight.clamp(0.0, 1.0),
        transparency_composition: transparency_composition.clamp(0.0, 1.0),
        hosiery_mip_bias_ev: if hosiery_mip_bias_ev.is_finite() {
            hosiery_mip_bias_ev.max(0.0)
        } else {
            0.0
        },
        force_history_clamp,
        hosiery_weave: weave,
    })
}

/// G32 Solari ReSTIR integration mode paired with the negotiated upscaler backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RestirIntegrationMode {
    /// Default under DLSS-RR: keep ReSTIR disabled to avoid correlated denoiser noise.
    OffWithDlssRr,
    /// Opt-in unified ReSTIR triggered by high active-light counts (`>= 64`) or explicit override.
    OptInManyLight,
    /// Non-DLSS-RR desktop/mobile backend mode where ReSTIR can be opted in manually.
    OptInNonDlssBackend,
    /// Disabled permanently on constrained browser WebGPU paths.
    DisabledWebGpu,
}

/// Validated ReSTIR scheduling policy aligned with G32 Solari rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestirUpscalerPolicy {
    /// Active upscaler backend.
    pub backend: UpscalerBackend,
    /// Selected ReSTIR mode.
    pub mode: RestirIntegrationMode,
    /// Whether ReSTIR reservoir reuse is enabled.
    pub restir_enabled: bool,
    /// Whether DLSS Ray Reconstruction is currently active.
    pub dlss_rr_active: bool,
    /// Scene active-light count used for threshold checks.
    pub active_light_count: u32,
    /// Threshold triggering opt-in unified ReSTIR.
    pub many_light_threshold: u32,
}

/// Resolve the G32 Solari ReSTIR-off-by-default policy for the chosen upscaler backend.
#[must_use]
pub fn resolve_restir_policy(
    backend: UpscalerBackend,
    active_light_count: u32,
    explicit_opt_in: bool,
) -> RestirUpscalerPolicy {
    let dlss_rr_active = backend == UpscalerBackend::DlssRayReconstruction;
    let threshold = G32_MANY_LIGHT_RESTIR_THRESHOLD;
    let (mode, restir_enabled) = match backend {
        UpscalerBackend::WasmTemporal => (RestirIntegrationMode::DisabledWebGpu, false),
        UpscalerBackend::DlssRayReconstruction => {
            if explicit_opt_in || active_light_count >= threshold {
                (RestirIntegrationMode::OptInManyLight, true)
            } else {
                (RestirIntegrationMode::OffWithDlssRr, false)
            }
        }
        UpscalerBackend::Native
        | UpscalerBackend::Dlss
        | UpscalerBackend::Xess
        | UpscalerBackend::Fsr
        | UpscalerBackend::MetalFx => {
            if explicit_opt_in || active_light_count >= threshold {
                (RestirIntegrationMode::OptInManyLight, true)
            } else {
                (RestirIntegrationMode::OptInNonDlssBackend, false)
            }
        }
    };

    RestirUpscalerPolicy {
        backend,
        mode,
        restir_enabled,
        dlss_rr_active,
        active_light_count,
        many_light_threshold: threshold,
    }
}

/// Validate a caller-constructed ReSTIR policy against the G32 Solari invariants.
pub fn validate_restir_policy(policy: &RestirUpscalerPolicy) -> Result<(), UpscalerError> {
    let expects_dlss_rr = policy.backend == UpscalerBackend::DlssRayReconstruction;
    if policy.dlss_rr_active != expects_dlss_rr {
        return Err(UpscalerError::RestirPolicyConflict {
            backend: policy.backend.label().to_owned(),
            reason: "dlss_rr_active flag does not match active upscaler backend".to_owned(),
        });
    }
    if policy.backend == UpscalerBackend::WasmTemporal
        && (policy.restir_enabled || policy.mode != RestirIntegrationMode::DisabledWebGpu)
    {
        return Err(UpscalerError::RestirPolicyConflict {
            backend: policy.backend.label().to_owned(),
            reason: "browser WebGPU/WasmTemporal requires DisabledWebGpu with ReSTIR disabled"
                .to_owned(),
        });
    }
    if policy.mode == RestirIntegrationMode::OffWithDlssRr {
        if !policy.dlss_rr_active || policy.backend != UpscalerBackend::DlssRayReconstruction {
            return Err(UpscalerError::RestirPolicyConflict {
                backend: policy.backend.label().to_owned(),
                reason: "OffWithDlssRr requires active DLSS Ray Reconstruction".to_owned(),
            });
        }
        if policy.restir_enabled {
            return Err(UpscalerError::RestirPolicyConflict {
                backend: policy.backend.label().to_owned(),
                reason: "ReSTIR must remain disabled under OffWithDlssRr".to_owned(),
            });
        }
    }
    if policy.mode == RestirIntegrationMode::OptInManyLight && !policy.restir_enabled {
        return Err(UpscalerError::RestirPolicyConflict {
            backend: policy.backend.label().to_owned(),
            reason: "OptInManyLight requires restir_enabled == true".to_owned(),
        });
    }
    if policy.mode == RestirIntegrationMode::OptInNonDlssBackend && expects_dlss_rr {
        return Err(UpscalerError::RestirPolicyConflict {
            backend: policy.backend.label().to_owned(),
            reason: "OptInNonDlssBackend is incompatible with DLSS Ray Reconstruction".to_owned(),
        });
    }
    if policy.mode == RestirIntegrationMode::DisabledWebGpu && policy.restir_enabled {
        return Err(UpscalerError::RestirPolicyConflict {
            backend: policy.backend.label().to_owned(),
            reason: "DisabledWebGpu cannot enable ReSTIR".to_owned(),
        });
    }
    Ok(())
}
