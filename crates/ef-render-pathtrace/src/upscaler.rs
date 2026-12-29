//! Pluggable upscaler/reconstruction backends and SVGF edge-stopping weights.

use serde::{Deserialize, Serialize};

/// Supported neural reconstruction, super-resolution, and open denoiser backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpscalerBackendKind {
    /// Super Resolution, Ray Reconstruction, and Frame Generation.
    DlssSrRrFg,
    /// Cross-vendor temporal upscaling and optical-flow frame generation.
    Fsr34,
    /// AI super resolution and low-latency frame sync.
    XeSs2,
    /// Universal open variance-guided spatiotemporal a-trous denoiser.
    OpenSvgf,
}

/// Bitmask describing capabilities advertised by an [`UpscalerBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct UpscalerCapabilitySet(u32);

impl UpscalerCapabilitySet {
    /// Empty capability mask.
    pub const NONE: Self = Self(0);
    /// Temporal or ML super resolution.
    pub const SUPER_RESOLUTION: Self = Self(1 << 0);
    /// Neural ray reconstruction replacing traditional denoising.
    pub const RAY_RECONSTRUCTION: Self = Self(1 << 1);
    /// Frame interpolation / generation.
    pub const FRAME_GENERATION: Self = Self(1 << 2);
    /// Low-latency optical-flow pacing integration.
    pub const OPTICAL_FLOW_LOW_LATENCY: Self = Self(1 << 3);
    /// Requires demodulated diffuse/specular guide buffers.
    pub const DEMODULATED_GUIDES: Self = Self(1 << 4);
    /// Variance-guided spatiotemporal edge-stopping filtering.
    pub const TEMPORAL_VARIANCE_GUIDED: Self = Self(1 << 5);

    /// Return an empty capability set.
    pub const fn empty() -> Self {
        Self::NONE
    }

    /// Construct a capability set from raw bits.
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Return the raw bitmask value.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Check whether all flags in `other` are present.
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Combine two capability sets.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Scalar demodulated guide sample capturing hair/hosiery preservation signals.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DemodulatedGuideSet {
    /// Demodulated diffuse irradiance luminance (`>= 0.0`).
    pub diffuse_luminance: f32,
    /// Demodulated specular/anisotropic sheen luminance (`>= 0.0`).
    pub specular_luminance: f32,
    /// View-space linear depth (`>= 0.0`).
    pub linear_depth: f32,
    /// Unjittered screen-space motion vector magnitude in pixels.
    pub motion_vector_len: f32,
    /// Strain-coupled Beer-Lambert hosiery transmittance (`0.0..=1.0`).
    pub hosiery_transmittance: f32,
    /// Analytical band-limited fishnet/lace cord coverage (`0.0..=1.0`).
    pub hosiery_coverage: f32,
}

/// Deterministic reconstruction summary emitted by an [`UpscalerBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UpscaleResult {
    /// Backend that produced this reconstruction.
    pub backend: UpscalerBackendKind,
    /// Reconstructed demodulated diffuse luminance (`>= 0.0`).
    pub diffuse_reconstructed: f32,
    /// Reconstructed demodulated specular luminance (`>= 0.0`).
    pub specular_reconstructed: f32,
    /// Combined linear HDR luminance estimate (`>= 0.0`).
    pub combined_luminance: f32,
    /// Applied temporal history accumulation weight (`0.0..=1.0`).
    pub history_weight: f32,
    /// Whether disocclusion logic reset or heavily clamped temporal history.
    pub disocclusion_triggered: bool,
    /// Estimated GPU pass cost in milliseconds for budgeting audits.
    pub estimated_cost_ms: f32,
}

/// Abstract vendor-agnostic upscaler and denoiser contract.
pub trait UpscalerBackend: Send + Sync {
    /// Identify this backend implementation.
    fn kind(&self) -> UpscalerBackendKind;
    /// Advertise supported reconstruction and frame-generation capabilities.
    fn capabilities(&self) -> UpscalerCapabilitySet;
    /// Deterministically reconstruct a frame sample from demodulated guide inputs.
    fn reconstruct_frame(&self, input: &DemodulatedGuideSet) -> UpscaleResult;
}

/// Deterministic DLSS SR+RR+FG contract implementation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlssBackend;

/// Deterministic FSR 3/4 contract implementation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsrBackend;

/// Deterministic XeSS 2 contract implementation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XeSsBackend;

/// Deterministic open SVGF/NRD fallback denoiser contract implementation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSvgfBackend;

impl UpscalerBackend for DlssBackend {
    fn kind(&self) -> UpscalerBackendKind {
        UpscalerBackendKind::DlssSrRrFg
    }

    fn capabilities(&self) -> UpscalerCapabilitySet {
        UpscalerCapabilitySet::SUPER_RESOLUTION
            .union(UpscalerCapabilitySet::RAY_RECONSTRUCTION)
            .union(UpscalerCapabilitySet::FRAME_GENERATION)
            .union(UpscalerCapabilitySet::OPTICAL_FLOW_LOW_LATENCY)
            .union(UpscalerCapabilitySet::DEMODULATED_GUIDES)
    }

    fn reconstruct_frame(&self, input: &DemodulatedGuideSet) -> UpscaleResult {
        reconstruct_deterministic(self.kind(), input, 0.90, 0.96, 1.8)
    }
}

impl UpscalerBackend for FsrBackend {
    fn kind(&self) -> UpscalerBackendKind {
        UpscalerBackendKind::Fsr34
    }

    fn capabilities(&self) -> UpscalerCapabilitySet {
        UpscalerCapabilitySet::SUPER_RESOLUTION
            .union(UpscalerCapabilitySet::FRAME_GENERATION)
            .union(UpscalerCapabilitySet::OPTICAL_FLOW_LOW_LATENCY)
            .union(UpscalerCapabilitySet::DEMODULATED_GUIDES)
    }

    fn reconstruct_frame(&self, input: &DemodulatedGuideSet) -> UpscaleResult {
        reconstruct_deterministic(self.kind(), input, 0.84, 0.92, 2.1)
    }
}

impl UpscalerBackend for XeSsBackend {
    fn kind(&self) -> UpscalerBackendKind {
        UpscalerBackendKind::XeSs2
    }

    fn capabilities(&self) -> UpscalerCapabilitySet {
        UpscalerCapabilitySet::SUPER_RESOLUTION
            .union(UpscalerCapabilitySet::FRAME_GENERATION)
            .union(UpscalerCapabilitySet::OPTICAL_FLOW_LOW_LATENCY)
            .union(UpscalerCapabilitySet::DEMODULATED_GUIDES)
    }

    fn reconstruct_frame(&self, input: &DemodulatedGuideSet) -> UpscaleResult {
        reconstruct_deterministic(self.kind(), input, 0.86, 0.93, 2.0)
    }
}

impl UpscalerBackend for OpenSvgfBackend {
    fn kind(&self) -> UpscalerBackendKind {
        UpscalerBackendKind::OpenSvgf
    }

    fn capabilities(&self) -> UpscalerCapabilitySet {
        UpscalerCapabilitySet::DEMODULATED_GUIDES
            .union(UpscalerCapabilitySet::TEMPORAL_VARIANCE_GUIDED)
    }

    fn reconstruct_frame(&self, input: &DemodulatedGuideSet) -> UpscaleResult {
        reconstruct_deterministic(self.kind(), input, 0.78, 0.88, 2.4)
    }
}

/// Parameters controlling open SVGF edge-stopping filter sensitivity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SvgfEdgeParams {
    /// Linear depth difference normalization scale (`> 0.0`).
    pub sigma_depth: f32,
    /// Luminance variance normalization scale (`> 0.0`).
    pub sigma_luminance: f32,
    /// Hosiery/fishnet coverage boundary normalization scale (`> 0.0`).
    pub sigma_hosiery_coverage: f32,
    /// Motion-vector magnitude difference normalization scale (`> 0.0`).
    pub sigma_motion: f32,
}

impl Default for SvgfEdgeParams {
    fn default() -> Self {
        Self {
            sigma_depth: 0.1,
            sigma_luminance: 2.0,
            sigma_hosiery_coverage: 0.15,
            sigma_motion: 1.5,
        }
    }
}

/// Compute an SVGF edge-stopping weight strictly in `0.0..=1.0` across depth,
/// luminance, motion-vector delta, and hosiery/fishnet coverage boundaries.
pub fn compute_svgf_edge_weight(
    params: &SvgfEdgeParams,
    center: &DemodulatedGuideSet,
    neighbor: &DemodulatedGuideSet,
) -> f32 {
    let c = sanitize_guides(center);
    let n = sanitize_guides(neighbor);

    let depth_term = normalized_delta((c.linear_depth - n.linear_depth).abs(), params.sigma_depth);
    let lum_c = c.diffuse_luminance + c.specular_luminance;
    let lum_n = n.diffuse_luminance + n.specular_luminance;
    let lum_term = normalized_delta((lum_c - lum_n).abs(), params.sigma_luminance);
    let cov_term = normalized_delta(
        (c.hosiery_coverage - n.hosiery_coverage).abs(),
        params.sigma_hosiery_coverage,
    );
    let motion_term = normalized_delta(
        (c.motion_vector_len - n.motion_vector_len).abs(),
        params.sigma_motion,
    );

    let exponent = -(depth_term + lum_term + cov_term + motion_term);
    let weight = if exponent.is_finite() {
        exponent.exp()
    } else {
        0.0
    };
    weight.clamp(0.0, 1.0)
}

fn reconstruct_deterministic(
    backend: UpscalerBackendKind,
    input: &DemodulatedGuideSet,
    base_history: f32,
    specular_preservation: f32,
    estimated_cost_ms: f32,
) -> UpscaleResult {
    let g = sanitize_guides(input);

    // Semi-sheer fishnet/stocking edges and high motion trigger history clamping.
    let disocclusion_triggered =
        g.motion_vector_len > 2.0 || (g.hosiery_transmittance > 0.15 && g.hosiery_coverage > 0.35);

    let motion_atten = (-g.motion_vector_len * 0.25).exp().clamp(0.0, 1.0);
    let edge_guard = if disocclusion_triggered { 0.35 } else { 1.0 };
    let history_weight = (base_history * motion_atten * edge_guard).clamp(0.0, 1.0);

    // Blend diffuse slightly more aggressively than specular so yarn/hair glints stay crisp.
    let diffuse_scale = (0.94 + 0.06 * history_weight).clamp(0.0, 1.0);
    let specular_scale = (specular_preservation * (0.95 + 0.05 * history_weight)).clamp(0.0, 1.0);

    let diffuse_reconstructed = (g.diffuse_luminance * diffuse_scale).max(0.0);
    let specular_reconstructed = (g.specular_luminance * specular_scale).max(0.0);
    let combined_raw = diffuse_reconstructed + specular_reconstructed;
    let combined_luminance = if combined_raw.is_finite() {
        combined_raw.max(0.0)
    } else {
        f32::MAX
    };

    UpscaleResult {
        backend,
        diffuse_reconstructed,
        specular_reconstructed,
        combined_luminance,
        history_weight,
        disocclusion_triggered,
        estimated_cost_ms: estimated_cost_ms.max(0.0),
    }
}

fn sanitize_guides(input: &DemodulatedGuideSet) -> DemodulatedGuideSet {
    DemodulatedGuideSet {
        diffuse_luminance: sanitize_non_negative(input.diffuse_luminance),
        specular_luminance: sanitize_non_negative(input.specular_luminance),
        linear_depth: sanitize_non_negative(input.linear_depth),
        motion_vector_len: sanitize_non_negative(input.motion_vector_len),
        hosiery_transmittance: sanitize_unit(input.hosiery_transmittance),
        hosiery_coverage: sanitize_unit(input.hosiery_coverage),
    }
}

#[inline]
fn sanitize_non_negative(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

#[inline]
fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn normalized_delta(delta: f32, sigma: f32) -> f32 {
    let safe_sigma = if sigma.is_finite() && sigma > 1.0e-6 {
        sigma
    } else {
        1.0e-6
    };
    (sanitize_non_negative(delta) / safe_sigma).min(80.0)
}
