//! `O(1)` fast-weight MLP novel-view synthesis (`TTB-DVSM`) with a zero-byte KV cache.
//!
//! Models compact view-dependent neural radiance evaluation for holographic card dioramas
//! and distant planar backdrops without autoregressive history buffers.

use serde::{Deserialize, Serialize};

use crate::FrontierError;

/// Fixed encoded ray input dimensionality (`[ox, oy, oz, dx, dy, dz]`).
pub const DVSM_INPUT_DIM: usize = 6;
/// Fixed output dimensionality (`[r, g, b, density]`).
pub const DVSM_OUTPUT_DIM: usize = 4;
/// Hard upper bound on fast-weight hidden width to preserve `O(1)` frame budgets.
pub const DVSM_MAX_HIDDEN_DIM: usize = 128;
/// Hard upper bound on fast-weight MLP depth.
pub const DVSM_MAX_LAYERS: usize = 8;

const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01B3;
const EPS_DIR: f32 = 1.0e-6;

/// Configuration for a zero-KV-cache `TTB-DVSM` fast-weight MLP.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DvsmFastWeightConfig {
    /// Width of each hidden fast-weight layer (`1..=128`).
    pub hidden_dim: usize,
    /// Total affine layer count including the RGB/density output head (`1..=8`).
    pub layer_count: usize,
    /// Mandatory KV-cache footprint in bytes. Must always equal `0`.
    pub kv_cache_bytes: usize,
    /// Positive finite upper clamp on output linear RGB radiance.
    pub max_radiance: f32,
}

impl Default for DvsmFastWeightConfig {
    fn default() -> Self {
        Self {
            hidden_dim: 16,
            layer_count: 3,
            kv_cache_bytes: 0,
            max_radiance: 4.0,
        }
    }
}

impl DvsmFastWeightConfig {
    /// Validate structural bounds and enforce the strict zero-KV-cache invariant.
    pub fn validate(&self) -> Result<(), FrontierError> {
        if self.kv_cache_bytes != 0 {
            return Err(FrontierError::KvCacheForbidden {
                observed_bytes: self.kv_cache_bytes,
            });
        }
        if self.hidden_dim == 0 || self.hidden_dim > DVSM_MAX_HIDDEN_DIM {
            return Err(FrontierError::InvalidConfig(
                "dvsm hidden_dim must be within 1..=128",
            ));
        }
        if self.layer_count == 0 || self.layer_count > DVSM_MAX_LAYERS {
            return Err(FrontierError::InvalidConfig(
                "dvsm layer_count must be within 1..=8",
            ));
        }
        if !self.max_radiance.is_finite() || self.max_radiance <= 0.0 {
            return Err(FrontierError::InvalidConfig(
                "dvsm max_radiance must be finite and positive",
            ));
        }
        Ok(())
    }
}

/// Single dense affine layer storing row-major fast weights and biases.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FastWeightLayer {
    /// Input vector width.
    pub in_dim: usize,
    /// Output vector width.
    pub out_dim: usize,
    /// Row-major weights of length `out_dim * in_dim`.
    pub weights: Vec<f32>,
    /// Bias vector of length `out_dim`.
    pub bias: Vec<f32>,
}

impl FastWeightLayer {
    fn validate(&self) -> Result<(), FrontierError> {
        let expected_weights =
            self.in_dim
                .checked_mul(self.out_dim)
                .ok_or(FrontierError::InvalidConfig(
                    "dvsm layer dimensions overflow",
                ))?;
        if self.in_dim == 0 || self.out_dim == 0 {
            return Err(FrontierError::InvalidConfig(
                "dvsm layer dimensions must be non-zero",
            ));
        }
        if self.weights.len() != expected_weights {
            return Err(FrontierError::InvalidConfig(
                "dvsm layer weight buffer length mismatch",
            ));
        }
        if self.bias.len() != self.out_dim {
            return Err(FrontierError::InvalidConfig(
                "dvsm layer bias buffer length mismatch",
            ));
        }
        if self.weights.iter().any(|v| !v.is_finite()) || self.bias.iter().any(|v| !v.is_finite()) {
            return Err(FrontierError::NonFiniteInput(
                "dvsm layer weights and biases must be finite",
            ));
        }
        Ok(())
    }

    fn apply(&self, input: &[f32], output: &mut [f32]) {
        for (row, out_slot) in output.iter_mut().enumerate().take(self.out_dim) {
            let start = row * self.in_dim;
            let mut acc = self.bias[row];
            for (w, x) in self.weights[start..start + self.in_dim]
                .iter()
                .zip(input.iter())
            {
                acc += w * x;
            }
            *out_slot = acc;
        }
    }
}

/// Baked deterministic `TTB-DVSM` fast-weight MLP ready for `O(1)` view synthesis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BakedFastWeightMlp {
    /// Immutable runtime configuration with `kv_cache_bytes == 0`.
    pub config: DvsmFastWeightConfig,
    /// Stable identifier of the baked diorama or backdrop scene.
    pub scene_id: String,
    /// Ordered affine layers evaluated sequentially per ray.
    pub layers: Vec<FastWeightLayer>,
    /// Deterministic FNV-1a digest covering configuration and fast-weight parameters.
    pub parameter_digest: u64,
}

impl BakedFastWeightMlp {
    /// Bake a deterministic fast-weight MLP from `scene_id`, `config`, and `seed`.
    pub fn bake_deterministic(
        scene_id: impl Into<String>,
        config: DvsmFastWeightConfig,
        seed: u64,
    ) -> Result<Self, FrontierError> {
        config.validate()?;
        let scene_id = scene_id.into();
        if scene_id.trim().is_empty() {
            return Err(FrontierError::InvalidConfig(
                "dvsm scene_id must not be empty",
            ));
        }

        let mut rng_state = seed ^ fnv1a_bytes(scene_id.as_bytes());
        let mut layers = Vec::with_capacity(config.layer_count);

        for layer_idx in 0..config.layer_count {
            let in_dim = if layer_idx == 0 {
                DVSM_INPUT_DIM
            } else {
                config.hidden_dim
            };
            let out_dim = if layer_idx + 1 == config.layer_count {
                DVSM_OUTPUT_DIM
            } else {
                config.hidden_dim
            };

            let scale = (1.0_f32 / (in_dim as f32).sqrt()).min(0.5);
            let mut weights = Vec::with_capacity(in_dim * out_dim);
            for _ in 0..(in_dim * out_dim) {
                weights.push(next_signed_f32(&mut rng_state) * scale);
            }
            let mut bias = Vec::with_capacity(out_dim);
            for _ in 0..out_dim {
                bias.push(next_signed_f32(&mut rng_state) * 0.15);
            }
            layers.push(FastWeightLayer {
                in_dim,
                out_dim,
                weights,
                bias,
            });
        }

        let parameter_digest = compute_mlp_digest(&config, &scene_id, &layers);
        let mlp = Self {
            config,
            scene_id,
            layers,
            parameter_digest,
        };
        mlp.validate()?;
        Ok(mlp)
    }

    /// Validate zero-KV-cache invariant, layer topology, and parameter finiteness.
    pub fn validate(&self) -> Result<(), FrontierError> {
        self.config.validate()?;
        if self.scene_id.trim().is_empty() {
            return Err(FrontierError::InvalidConfig(
                "dvsm scene_id must not be empty",
            ));
        }
        if self.layers.len() != self.config.layer_count {
            return Err(FrontierError::InvalidConfig(
                "dvsm layer count does not match config.layer_count",
            ));
        }

        let mut expected_in = DVSM_INPUT_DIM;
        for (idx, layer) in self.layers.iter().enumerate() {
            layer.validate()?;
            if layer.in_dim != expected_in {
                return Err(FrontierError::InvalidConfig(
                    "dvsm layer input dimension chaining mismatch",
                ));
            }
            let is_last = idx + 1 == self.layers.len();
            if is_last && layer.out_dim != DVSM_OUTPUT_DIM {
                return Err(FrontierError::InvalidConfig(
                    "dvsm final layer output dimension must be 4 (rgb + density)",
                ));
            }
            if !is_last && layer.out_dim != self.config.hidden_dim {
                return Err(FrontierError::InvalidConfig(
                    "dvsm hidden layer output dimension must match config.hidden_dim",
                ));
            }
            expected_in = layer.out_dim;
        }
        Ok(())
    }

    /// Return the configured KV-cache size in bytes (always `0` for valid MLPs).
    #[must_use]
    pub const fn kv_cache_bytes(&self) -> usize {
        self.config.kv_cache_bytes
    }

    /// Exact multiply-add FLOP count per evaluated ray (strictly `O(1)` in view count).
    #[must_use]
    pub fn flops_per_ray(&self) -> usize {
        self.layers
            .iter()
            .map(|layer| {
                layer
                    .in_dim
                    .saturating_mul(layer.out_dim)
                    .saturating_mul(2)
                    .saturating_add(layer.out_dim)
            })
            .sum()
    }
}

/// Bounded linear radiance and volume density produced by one `O(1)` DVSM ray query.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DvsmRadianceSample {
    /// Finite linear RGB radiance clamped to `[0.0, config.max_radiance]`.
    pub rgb: [f32; 3],
    /// Finite volume density / opacity clamped to `[0.0, 1.0]`.
    pub density: f32,
    /// Observed KV-cache allocation in bytes (guaranteed `0`).
    pub kv_cache_bytes: usize,
    /// Exact number of MLP layers evaluated for this ray (`== config.layer_count`).
    pub layers_evaluated: usize,
}

/// Deterministically evaluate a single novel-view ray through a baked `TTB-DVSM` MLP.
///
/// Uses fixed stack-bounded activation buffers and zero KV-cache history so evaluation
/// cost is strictly `O(1)` regardless of prior views.
pub fn evaluate_dvsm_view(
    mlp: &BakedFastWeightMlp,
    ray_origin: [f32; 3],
    ray_dir: [f32; 3],
) -> Result<DvsmRadianceSample, FrontierError> {
    mlp.validate()?;
    if ray_origin.iter().any(|v| !v.is_finite()) || ray_dir.iter().any(|v| !v.is_finite()) {
        return Err(FrontierError::NonFiniteInput(
            "dvsm ray origin and direction must be finite",
        ));
    }

    let dir_len_sq = ray_dir[0] * ray_dir[0] + ray_dir[1] * ray_dir[1] + ray_dir[2] * ray_dir[2];
    if !dir_len_sq.is_finite() || dir_len_sq <= EPS_DIR * EPS_DIR {
        return Err(FrontierError::InvalidConfig(
            "dvsm ray direction must have non-zero length",
        ));
    }
    let inv_len = 1.0 / dir_len_sq.sqrt();

    let mut buf_a = [0.0_f32; DVSM_MAX_HIDDEN_DIM];
    let mut buf_b = [0.0_f32; DVSM_MAX_HIDDEN_DIM];

    buf_a[0] = (ray_origin[0] * 0.25).tanh();
    buf_a[1] = (ray_origin[1] * 0.25).tanh();
    buf_a[2] = (ray_origin[2] * 0.25).tanh();
    buf_a[3] = ray_dir[0] * inv_len;
    buf_a[4] = ray_dir[1] * inv_len;
    buf_a[5] = ray_dir[2] * inv_len;

    let mut read_a = true;
    let last_idx = mlp.layers.len() - 1;
    for (idx, layer) in mlp.layers.iter().enumerate() {
        if read_a {
            layer.apply(&buf_a[..layer.in_dim], &mut buf_b[..layer.out_dim]);
            if idx < last_idx {
                for v in &mut buf_b[..layer.out_dim] {
                    *v = silu(*v);
                }
            }
        } else {
            layer.apply(&buf_b[..layer.in_dim], &mut buf_a[..layer.out_dim]);
            if idx < last_idx {
                for v in &mut buf_a[..layer.out_dim] {
                    *v = silu(*v);
                }
            }
        }
        read_a = !read_a;
    }

    let head = if read_a {
        &buf_a[..DVSM_OUTPUT_DIM]
    } else {
        &buf_b[..DVSM_OUTPUT_DIM]
    };
    if head.iter().any(|v| !v.is_finite()) {
        return Err(FrontierError::NonFiniteOutput(
            "dvsm output head produced non-finite value",
        ));
    }

    let max_rad = mlp.config.max_radiance;
    let rgb = [
        (sigmoid(head[0]) * max_rad).clamp(0.0, max_rad),
        (sigmoid(head[1]) * max_rad).clamp(0.0, max_rad),
        (sigmoid(head[2]) * max_rad).clamp(0.0, max_rad),
    ];
    let density = sigmoid(head[3]).clamp(0.0, 1.0);

    Ok(DvsmRadianceSample {
        rgb,
        density,
        kv_cache_bytes: 0,
        layers_evaluated: mlp.layers.len(),
    })
}

fn silu(x: f32) -> f32 {
    x * sigmoid(x)
}

fn sigmoid(x: f32) -> f32 {
    let clamped = x.clamp(-20.0, 20.0);
    1.0 / (1.0 + (-clamped).exp())
}

fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn next_signed_f32(state: &mut u64) -> f32 {
    let unit = ((next_u64(state) >> 40) as u32) as f32 / ((1u32 << 24) as f32);
    unit * 2.0 - 1.0
}

fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn compute_mlp_digest(
    config: &DvsmFastWeightConfig,
    scene_id: &str,
    layers: &[FastWeightLayer],
) -> u64 {
    let mut hash = fnv1a_bytes(scene_id.as_bytes());
    for word in [
        config.hidden_dim as u64,
        config.layer_count as u64,
        config.kv_cache_bytes as u64,
        u64::from(config.max_radiance.to_bits()),
    ] {
        for b in word.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    for layer in layers {
        for val in layer.weights.iter().chain(layer.bias.iter()) {
            for b in val.to_bits().to_le_bytes() {
                hash ^= u64::from(b);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
        }
    }
    hash
}
