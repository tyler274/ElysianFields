//! Compact cooperative-vector (`coop-vec`) neural BRDF MLP (`8DNA`) for fiber,
//! sheer nylon, microfiber, and metallic foil multi-scattering, paired with
//! multi-layer reservoir splatting thresholds for *ReSTIR PT Enhanced*.

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_pathtrace::{Reservoir, RngState, merge_reservoirs};
use serde::{Deserialize, Serialize};

use crate::FrontierError;

/// Native cooperative-vector tile alignment width (`8DNA`).
pub const COOP_VEC_TILE_WIDTH: usize = 8;
/// Encoded BRDF input dimensionality (`[wo, wi, stretch_norm, denier_norm]`).
pub const COOP_VEC_INPUT_DIM: usize = 8;

const EPS_LEN: f32 = 1.0e-6;
const FNV_OFFSET_BASIS: u64 = ef_core::digest::FNV1A_OFFSET_BASIS_64;

/// Supported material archetypes for compact cooperative-vector neural BRDF inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialFibreKind {
    /// Lustrous anisotropic silk filament weave.
    SilkFiber,
    /// Strain-coupled sheer nylon hosiery weave.
    SheerNylon,
    /// Matte high-denier microfiber knit.
    Microfiber,
    /// Specular holographic card foil laminate.
    MetallicFoil,
}

impl MaterialFibreKind {
    /// Canonical ordered list of all built-in material archetypes.
    pub const ALL: [Self; 4] = [
        Self::SilkFiber,
        Self::SheerNylon,
        Self::Microfiber,
        Self::MetallicFoil,
    ];

    /// Stable machine-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SilkFiber => "silk_fiber",
            Self::SheerNylon => "sheer_nylon",
            Self::Microfiber => "microfiber",
            Self::MetallicFoil => "metallic_foil",
        }
    }
}

/// Conditioned query passed to [`CoopVecBrdfMlp::evaluate`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CoopVecBrdfInput {
    /// Outgoing view direction (normalized internally).
    pub wo: [f32; 3],
    /// Incoming light direction (normalized internally).
    pub wi: [f32; 3],
    /// Local triangle/weave area stretch ratio (finite and positive; `1.0` at rest).
    pub stretch_area: f32,
    /// Linear fiber mass density in denier (finite and positive).
    pub denier: f32,
}

/// Compact 8-wide cooperative-vector neural BRDF MLP (`8DNA`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoopVecBrdfMlp {
    /// Target material archetype.
    pub material: MaterialFibreKind,
    /// Cooperative-vector SIMD/matrix tile width (always `8`).
    pub tile_width: usize,
    /// Encoded input dimension (always `8`).
    pub input_dim: usize,
    /// Hidden layer dimension (non-zero multiple of `8`).
    pub hidden_dim: usize,
    /// Input-to-hidden weights (`hidden_dim * input_dim`).
    pub w0: Vec<f32>,
    /// Hidden biases (`hidden_dim`).
    pub b0: Vec<f32>,
    /// Hidden-to-output RGB weights (`3 * hidden_dim`).
    pub w1: Vec<f32>,
    /// Output RGB biases (`3`).
    pub b1: Vec<f32>,
    /// Base linear RGB reflectance tint in `[0.0, 1.0]`.
    pub base_tint_rgb: [f32; 3],
    /// Anisotropic sheen contribution weight.
    pub sheen_gain: f32,
    /// Extinction slope governing denier / stretch optical density coupling.
    pub density_slope: f32,
}

impl CoopVecBrdfMlp {
    /// Construct a deterministic calibrated neural BRDF MLP for `material`.
    #[must_use]
    pub fn for_material(material: MaterialFibreKind) -> Self {
        let (base_tint_rgb, sheen_gain, density_slope, seed_tag) = match material {
            MaterialFibreKind::SilkFiber => ([0.72, 0.68, 0.78], 0.34, 0.045, 0x11_u64),
            MaterialFibreKind::SheerNylon => ([0.56, 0.50, 0.62], 0.42, 0.055, 0x22_u64),
            MaterialFibreKind::Microfiber => ([0.44, 0.42, 0.48], 0.16, 0.065, 0x33_u64),
            MaterialFibreKind::MetallicFoil => ([0.88, 0.80, 0.64], 0.58, 0.040, 0x44_u64),
        };
        Self::build_calibrated(material, base_tint_rgb, sheen_gain, density_slope, seed_tag)
    }

    /// Construct a neural BRDF MLP calibrated from an `ef-cloth-hair-sim` [`HosieryPreset`].
    #[must_use]
    pub fn from_hosiery_preset(preset: HosieryPreset) -> Self {
        let params = preset.optical_params();
        let material = if params.denier >= 60.0 {
            MaterialFibreKind::Microfiber
        } else {
            MaterialFibreKind::SheerNylon
        };
        let seed_tag = params.denier.to_bits() as u64 ^ (params.extinction_sigma.to_bits() as u64);
        let base_tint_rgb = [
            (0.32 + params.sheen_strength * 0.6).clamp(0.1, 0.95),
            (0.30 + params.sheen_strength * 0.55).clamp(0.1, 0.95),
            (0.36 + params.sheen_strength * 0.62).clamp(0.1, 0.95),
        ];
        Self::build_calibrated(
            material,
            base_tint_rgb,
            params.sheen_strength.clamp(0.05, 0.75),
            (params.extinction_sigma * 0.002).clamp(0.02, 0.12),
            seed_tag,
        )
    }

    fn build_calibrated(
        material: MaterialFibreKind,
        base_tint_rgb: [f32; 3],
        sheen_gain: f32,
        density_slope: f32,
        seed_tag: u64,
    ) -> Self {
        let hidden_dim = COOP_VEC_TILE_WIDTH;
        let state_init = FNV_OFFSET_BASIS ^ seed_tag;
        let mut state = ef_core::digest::fnv1a_64_update(state_init, material.label().as_bytes());

        let mut w0 = Vec::with_capacity(hidden_dim * COOP_VEC_INPUT_DIM);
        for _ in 0..(hidden_dim * COOP_VEC_INPUT_DIM) {
            w0.push(next_signed_f32(&mut state) * 0.22);
        }
        let mut b0 = Vec::with_capacity(hidden_dim);
        for _ in 0..hidden_dim {
            b0.push(next_signed_f32(&mut state) * 0.08);
        }
        let mut w1 = Vec::with_capacity(3 * hidden_dim);
        for _ in 0..(3 * hidden_dim) {
            w1.push(next_signed_f32(&mut state) * 0.18);
        }
        let b1 = [0.05, 0.05, 0.05].to_vec();

        Self {
            material,
            tile_width: COOP_VEC_TILE_WIDTH,
            input_dim: COOP_VEC_INPUT_DIM,
            hidden_dim,
            w0,
            b0,
            w1,
            b1,
            base_tint_rgb,
            sheen_gain,
            density_slope,
        }
    }

    /// Validate tile alignment, dimensions, and weight finiteness.
    pub fn validate(&self) -> Result<(), FrontierError> {
        if self.tile_width != COOP_VEC_TILE_WIDTH {
            return Err(FrontierError::InvalidConfig(
                "coop-vec BRDF tile_width must be 8",
            ));
        }
        if self.input_dim != COOP_VEC_INPUT_DIM {
            return Err(FrontierError::InvalidConfig(
                "coop-vec BRDF input_dim must be 8",
            ));
        }
        if self.hidden_dim == 0 || !self.hidden_dim.is_multiple_of(COOP_VEC_TILE_WIDTH) {
            return Err(FrontierError::InvalidConfig(
                "coop-vec BRDF hidden_dim must be a positive multiple of 8",
            ));
        }
        let expected_w0 =
            self.hidden_dim
                .checked_mul(self.input_dim)
                .ok_or(FrontierError::InvalidConfig(
                    "coop-vec BRDF hidden_dim * input_dim overflow",
                ))?;
        let expected_w1 = self
            .hidden_dim
            .checked_mul(3)
            .ok_or(FrontierError::InvalidConfig(
                "coop-vec BRDF 3 * hidden_dim overflow",
            ))?;
        if self.w0.len() != expected_w0
            || self.b0.len() != self.hidden_dim
            || self.w1.len() != expected_w1
            || self.b1.len() != 3
        {
            return Err(FrontierError::InvalidConfig(
                "coop-vec BRDF weight buffer length mismatch",
            ));
        }
        if self
            .w0
            .iter()
            .chain(self.b0.iter())
            .chain(self.w1.iter())
            .chain(self.b1.iter())
            .chain(self.base_tint_rgb.iter())
            .any(|v| !v.is_finite())
            || !self.sheen_gain.is_finite()
            || !self.density_slope.is_finite()
            || self.density_slope <= 0.0
        {
            return Err(FrontierError::NonFiniteInput(
                "coop-vec BRDF parameters must be finite with positive density_slope",
            ));
        }
        Ok(())
    }

    /// Evaluate bounded multi-scattering RGB reflectance in `[0.0, 1.0]` conditioned on
    /// outgoing/incoming directions, area stretch, and denier.
    ///
    /// Fiber scattering density scales monotonically with effective denier
    /// (`denier / stretch_area`), so higher denier increases coverage and lower stretch
    /// increases weave density consistently with Beer-Lambert fiber optics.
    pub fn evaluate(&self, input: &CoopVecBrdfInput) -> Result<[f32; 3], FrontierError> {
        self.validate()?;
        if input.wo.iter().any(|v| !v.is_finite()) || input.wi.iter().any(|v| !v.is_finite()) {
            return Err(FrontierError::NonFiniteInput(
                "coop-vec BRDF directions must be finite",
            ));
        }
        if !input.stretch_area.is_finite() || input.stretch_area <= 0.0 {
            return Err(FrontierError::InvalidConfig(
                "coop-vec BRDF stretch_area must be finite and positive",
            ));
        }
        if !input.denier.is_finite() || input.denier <= 0.0 {
            return Err(FrontierError::InvalidConfig(
                "coop-vec BRDF denier must be finite and positive",
            ));
        }

        let wo = normalize3(input.wo)?;
        let wi = normalize3(input.wi)?;
        let effective_denier = input.denier / input.stretch_area;
        let optical_coverage = 1.0 - (-self.density_slope * effective_denier).exp();
        let half_vec = normalize3_or_up([wo[0] + wi[0], wo[1] + wi[1], wo[2] + wi[2]]);
        let grazing = (1.0 - wo[2].abs().clamp(0.0, 1.0)).powf(2.4);
        let ndotl = wi[2].abs().clamp(0.0, 1.0);
        let spec_align = half_vec[2].abs().clamp(0.0, 1.0).powf(6.0);

        // Encode 8-wide cooperative-vector input using geometry only so denier/stretch
        // coupling remains strictly monotonic through optical_coverage.
        let feat = [wo[0], wo[1], wo[2], wi[0], wi[1], wi[2], ndotl, spec_align];

        let mut hidden = vec![0.0_f32; self.hidden_dim];
        for (h_idx, h_out) in hidden.iter_mut().enumerate() {
            let start = h_idx * self.input_dim;
            let mut acc = self.b0[h_idx];
            for (w, x) in self.w0[start..start + self.input_dim]
                .iter()
                .zip(feat.iter())
            {
                acc += w * x;
            }
            *h_out = acc.tanh();
        }

        let mut out = [0.0_f32; 3];
        for (c, out_slot) in out.iter_mut().enumerate() {
            let start = c * self.hidden_dim;
            let mut acc = self.b1[c];
            for (w, h) in self.w1[start..start + self.hidden_dim]
                .iter()
                .zip(hidden.iter())
            {
                acc += w * h;
            }
            let residual = 0.85 + 0.15 * sigmoid(acc);
            let directional = self.base_tint_rgb[c] * (0.28 + 0.52 * ndotl)
                + self.sheen_gain * (0.35 * grazing + 0.65 * spec_align);
            let energy = (directional * residual * optical_coverage).clamp(0.0, 1.0);
            if !energy.is_finite() {
                return Err(FrontierError::NonFiniteOutput(
                    "coop-vec BRDF produced non-finite reflectance",
                ));
            }
            *out_slot = energy;
        }
        Ok(out)
    }
}

/// Depth-stratified layer assignment for multi-layer reservoir splatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservoirLayerKind {
    /// Foreground silhouettes, hair strands, and card overlays.
    Foreground,
    /// Primary midground tabletop / actor surfaces.
    Midground,
    /// Distant backdrop / sky-dome layer.
    Background,
}

/// Configuration for foreground/background disocclusion thresholds paired with *ReSTIR PT Enhanced*.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MultiLayerReservoirSplatConfig {
    /// Relative depth delta separating foreground from midground layers.
    pub foreground_depth_threshold: f32,
    /// Relative depth delta separating midground from background layers.
    pub background_depth_threshold: f32,
    /// Minimum cosine between current and previous surface normals before disocclusion.
    pub normal_disocclusion_cos: f32,
    /// Maximum temporal reuse history cap (`M` limit).
    pub max_temporal_weight: f32,
    /// Maximum active depth layers (`>= 2`).
    pub max_layers: usize,
}

impl Default for MultiLayerReservoirSplatConfig {
    fn default() -> Self {
        Self {
            foreground_depth_threshold: 0.08,
            background_depth_threshold: 0.35,
            normal_disocclusion_cos: 0.85,
            max_temporal_weight: 20.0,
            max_layers: 3,
        }
    }
}

impl MultiLayerReservoirSplatConfig {
    /// Validate monotonic depth thresholds, normal cosine bounds, and layer cap.
    pub fn validate(&self) -> Result<(), FrontierError> {
        if !self.foreground_depth_threshold.is_finite()
            || !self.background_depth_threshold.is_finite()
            || self.foreground_depth_threshold <= 0.0
            || self.background_depth_threshold < self.foreground_depth_threshold
        {
            return Err(FrontierError::InvalidConfig(
                "reservoir splat depth thresholds must be finite with 0 < fg <= bg",
            ));
        }
        if !self.normal_disocclusion_cos.is_finite()
            || !(-1.0..=1.0).contains(&self.normal_disocclusion_cos)
        {
            return Err(FrontierError::InvalidConfig(
                "reservoir splat normal_disocclusion_cos must be within [-1.0, 1.0]",
            ));
        }
        if !self.max_temporal_weight.is_finite() || self.max_temporal_weight <= 0.0 {
            return Err(FrontierError::InvalidConfig(
                "reservoir splat max_temporal_weight must be finite and positive",
            ));
        }
        if self.max_layers < 2 {
            return Err(FrontierError::InvalidConfig(
                "reservoir splat max_layers must be at least 2",
            ));
        }
        Ok(())
    }
}

/// Layer classification and disocclusion result for one temporal reservoir pair.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReservoirSplatDecision {
    /// Assigned depth stratification layer.
    pub layer: ReservoirLayerKind,
    /// `true` when depth or normal discontinuity forbids merging temporal history.
    pub disoccluded: bool,
    /// Absolute relative depth difference `|current - prev| / max(current, prev, 1.0)`.
    pub depth_delta: f32,
    /// Cosine similarity between normalized current and previous normals.
    pub normal_dot: f32,
    /// Temporal weight scaling factor in `[0.0, 1.0]` (`0.0` when disoccluded).
    pub temporal_weight_scale: f32,
}

/// Classify layer membership and disocclusion between current and previous surface samples.
pub fn classify_reservoir_splat(
    config: &MultiLayerReservoirSplatConfig,
    current_depth: f32,
    prev_depth: f32,
    current_normal: [f32; 3],
    prev_normal: [f32; 3],
) -> Result<ReservoirSplatDecision, FrontierError> {
    config.validate()?;
    if !current_depth.is_finite()
        || !prev_depth.is_finite()
        || current_depth < 0.0
        || prev_depth < 0.0
    {
        return Err(FrontierError::InvalidConfig(
            "reservoir splat depths must be finite and non-negative",
        ));
    }
    let n_curr = normalize3(current_normal)?;
    let n_prev = normalize3(prev_normal)?;

    let denom = current_depth.max(prev_depth).max(1.0);
    let depth_delta = (current_depth - prev_depth).abs() / denom;
    let normal_dot =
        (n_curr[0] * n_prev[0] + n_curr[1] * n_prev[1] + n_curr[2] * n_prev[2]).clamp(-1.0, 1.0);

    let layer = if depth_delta <= config.foreground_depth_threshold {
        ReservoirLayerKind::Foreground
    } else if depth_delta <= config.background_depth_threshold {
        ReservoirLayerKind::Midground
    } else {
        ReservoirLayerKind::Background
    };

    let depth_disoccluded = depth_delta > config.foreground_depth_threshold;
    let normal_disoccluded = normal_dot < config.normal_disocclusion_cos;
    let disoccluded = depth_disoccluded || normal_disoccluded;

    let temporal_weight_scale = if disoccluded {
        0.0
    } else {
        let depth_keep = (1.0 - depth_delta / config.foreground_depth_threshold).clamp(0.0, 1.0);
        let normal_span = (1.0 - config.normal_disocclusion_cos).max(1.0e-4);
        let normal_keep =
            ((normal_dot - config.normal_disocclusion_cos) / normal_span).clamp(0.0, 1.0);
        (depth_keep * normal_keep).clamp(0.0, 1.0)
    };

    Ok(ReservoirSplatDecision {
        layer,
        disoccluded,
        depth_delta,
        normal_dot,
        temporal_weight_scale,
    })
}

/// Conditionally merge `src` into `dst` using `ef-render-pathtrace` reservoir resampling
/// gated by [`MultiLayerReservoirSplatConfig`] disocclusion checks.
#[allow(clippy::too_many_arguments)]
pub fn splat_reservoir_layered(
    config: &MultiLayerReservoirSplatConfig,
    dst: &mut Reservoir,
    src: &Reservoir,
    current_depth: f32,
    prev_depth: f32,
    current_normal: [f32; 3],
    prev_normal: [f32; 3],
    rng: &mut RngState,
) -> Result<ReservoirSplatDecision, FrontierError> {
    let decision = classify_reservoir_splat(
        config,
        current_depth,
        prev_depth,
        current_normal,
        prev_normal,
    )?;
    if !decision.disoccluded && decision.temporal_weight_scale > 0.0 {
        let mut clamped_src = *src;
        let max_m = config.max_temporal_weight.ceil() as u64;
        if clamped_src.sample_count > max_m {
            clamped_src.sample_count = max_m;
            clamped_src.finalize();
        }
        let _replaced = merge_reservoirs(dst, &clamped_src, decision.temporal_weight_scale, rng);
    }
    Ok(decision)
}

fn normalize3(v: [f32; 3]) -> Result<[f32; 3], FrontierError> {
    if v.iter().any(|c| !c.is_finite()) {
        return Err(FrontierError::NonFiniteInput(
            "vector components must be finite",
        ));
    }
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !len_sq.is_finite() || len_sq <= EPS_LEN * EPS_LEN {
        return Err(FrontierError::InvalidConfig(
            "vector must have non-zero length",
        ));
    }
    let inv = 1.0 / len_sq.sqrt();
    Ok([v[0] * inv, v[1] * inv, v[2] * inv])
}

fn normalize3_or_up(v: [f32; 3]) -> [f32; 3] {
    normalize3(v).unwrap_or([0.0, 0.0, 1.0])
}

fn sigmoid(x: f32) -> f32 {
    let clamped = x.clamp(-20.0, 20.0);
    1.0 / (1.0 + (-clamped).exp())
}

fn next_signed_f32(state: &mut u64) -> f32 {
    let mut rng = ef_core::prng::SplitMix64::new(*state);
    let value = rng.next_f32_signed();
    *state = rng.state();
    value
}
