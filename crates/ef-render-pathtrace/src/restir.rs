//! Deterministic ReSTIR DI/GI/PT reservoir resampling and bounded Neural Radiance Cache simulation.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::PathTraceError;

/// Estimated resident bytes per cached NRC voxel entry.
pub const NRC_ENTRY_VRAM_BYTES: usize = 64;

const NRC_FIREFLY_CLAMP: f32 = 32.0;
const NRC_EMA_ALPHA: f32 = 0.25;

/// Deterministic SplitMix64 pseudo-random generator for reproducible resampling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RngState {
    state: u64,
}

impl RngState {
    /// Seed a new deterministic SplitMix64 stream.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Emit the next 64-bit pseudo-random integer.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Emit a uniform floating-point value in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let top24 = (self.next_u64() >> 40) as u32;
        (top24 as f32) * (1.0 / ((1u32 << 24) as f32))
    }
}

/// Candidate light or path-suffix sample evaluated during ReSTIR resampling.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathSample {
    /// Linear RGB radiance contribution.
    pub radiance: [f32; 3],
    /// Unnormalized target PDF (`p_hat`).
    pub target_pdf: f32,
    /// Proposal/source PDF (`p`).
    pub source_pdf: f32,
    /// Stable caller-supplied sample identifier for auditability.
    pub sample_id: u64,
}

impl PathSample {
    /// Compute Rec. 709 luminance of the sample radiance.
    pub fn luminance(&self) -> f32 {
        let r = sanitize_non_negative(self.radiance[0]);
        let g = sanitize_non_negative(self.radiance[1]);
        let b = sanitize_non_negative(self.radiance[2]);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

/// Streaming weighted reservoir storing one selected path sample.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Reservoir {
    /// Currently selected representative sample.
    pub selected: Option<PathSample>,
    /// Accumulated resampling weight sum (`w_sum`).
    pub weight_sum: f32,
    /// Total number of candidate samples observed (`M`).
    pub sample_count: u64,
    /// Unbiased contribution weight (`W = w_sum / (M * p_hat(selected))`).
    pub final_weight: f32,
}

impl Reservoir {
    /// Construct an empty reservoir.
    pub const fn new() -> Self {
        Self {
            selected: None,
            weight_sum: 0.0,
            sample_count: 0,
            final_weight: 0.0,
        }
    }

    /// Recompute `final_weight` from `weight_sum`, `sample_count`, and selected `target_pdf`.
    pub fn finalize(&mut self) {
        let Some(sample) = self.selected else {
            self.final_weight = 0.0;
            return;
        };
        if self.sample_count == 0 {
            self.final_weight = 0.0;
            return;
        }
        let denom = (self.sample_count as f32) * sample.target_pdf;
        if denom.is_finite() && denom > 1.0e-12 && self.weight_sum.is_finite() {
            self.final_weight = (self.weight_sum / denom).max(0.0);
        } else {
            self.final_weight = 0.0;
        }
    }

    /// Evaluate the unbiased weighted RGB radiance estimate of this reservoir.
    pub fn estimate_radiance(&self) -> [f32; 3] {
        let Some(sample) = self.selected else {
            return [0.0; 3];
        };
        let w = sanitize_non_negative(self.final_weight);
        [
            sanitize_non_negative(sample.radiance[0]) * w,
            sanitize_non_negative(sample.radiance[1]) * w,
            sanitize_non_negative(sample.radiance[2]) * w,
        ]
    }
}

/// Feed a candidate [`PathSample`] into `reservoir` using weighted reservoir sampling.
/// Returns `true` if `sample` replaced the currently selected entry.
pub fn update_reservoir(reservoir: &mut Reservoir, sample: PathSample, rng: &mut RngState) -> bool {
    let valid_pdfs = sample.target_pdf.is_finite()
        && sample.source_pdf.is_finite()
        && sample.target_pdf >= 0.0
        && sample.source_pdf > 0.0;
    let valid_rad = sample.radiance.iter().all(|c| c.is_finite() && *c >= 0.0);

    let weight = if valid_pdfs && valid_rad {
        let w = sample.target_pdf / sample.source_pdf;
        if w.is_finite() { w.max(0.0) } else { 0.0 }
    } else {
        0.0
    };

    reservoir.sample_count = reservoir.sample_count.saturating_add(1);
    let mut replaced = false;

    if weight > 0.0 {
        let next_sum = reservoir.weight_sum + weight;
        if next_sum.is_finite() {
            reservoir.weight_sum = next_sum;
            if reservoir.selected.is_none() || (rng.next_f32() * reservoir.weight_sum) < weight {
                reservoir.selected = Some(sample);
                replaced = true;
            }
        }
    }

    reservoir.finalize();
    replaced
}

/// Merge `src` into `dst` with Jacobian correction for spatiotemporal ReSTIR reuse.
/// Returns `true` if `src`'s selected sample replaced `dst`'s sample.
pub fn merge_reservoirs(
    dst: &mut Reservoir,
    src: &Reservoir,
    jacobian: f32,
    rng: &mut RngState,
) -> bool {
    if src.sample_count == 0 {
        return false;
    }

    let safe_j = if jacobian.is_finite() && jacobian > 0.0 {
        jacobian
    } else {
        0.0
    };

    let src_weight = match src.selected {
        Some(sample)
            if sample.target_pdf.is_finite()
                && sample.target_pdf >= 0.0
                && src.final_weight.is_finite()
                && src.final_weight >= 0.0 =>
        {
            let w = (src.sample_count as f32) * sample.target_pdf * src.final_weight * safe_j;
            if w.is_finite() { w.max(0.0) } else { 0.0 }
        }
        _ => 0.0,
    };

    dst.sample_count = dst.sample_count.saturating_add(src.sample_count);
    let mut replaced = false;

    if src_weight > 0.0
        && let Some(sample) = src.selected
    {
        let next_sum = dst.weight_sum + src_weight;
        if next_sum.is_finite() {
            dst.weight_sum = next_sum;
            if dst.selected.is_none() || (rng.next_f32() * dst.weight_sum) < src_weight {
                dst.selected = Some(sample);
                replaced = true;
            }
        }
    }

    dst.finalize();
    replaced
}

/// Compute the pairwise balance-heuristic MIS weight strictly within `0.0..=1.0`.
pub fn pairwise_mis_weight(
    canonical_pdf: f32,
    neighbor_pdf: f32,
    canonical_count: u64,
    neighbor_count: u64,
) -> f32 {
    let c_pdf = sanitize_non_negative(canonical_pdf);
    let n_pdf = sanitize_non_negative(neighbor_pdf);
    let num = (canonical_count as f32) * c_pdf;
    let den = num + (neighbor_count as f32) * n_pdf;
    if !den.is_finite() || den <= 1.0e-12 {
        0.0
    } else {
        (num / den).clamp(0.0, 1.0)
    }
}

/// Discrete spatial hash key identifying a voxel cell in the simulated NRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NrcVoxelKey {
    /// Grid X coordinate.
    pub x: i32,
    /// Grid Y coordinate.
    pub y: i32,
    /// Grid Z coordinate.
    pub z: i32,
    /// Hierarchical level of detail index.
    pub lod: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct NrcEntry {
    radiance: [f32; 3],
    samples: u32,
    last_access_tick: u64,
}

/// Bounded deterministic CPU simulation of an online Neural Radiance Cache
/// with firefly clamping and LRU eviction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeuralRadianceCacheSim {
    capacity: usize,
    tick: u64,
    evictions: u64,
    entries: BTreeMap<NrcVoxelKey, NrcEntry>,
}

impl NeuralRadianceCacheSim {
    /// Create a bounded radiance cache holding at most `capacity` voxel entries.
    pub const fn new(capacity: usize) -> Self {
        Self {
            capacity,
            tick: 0,
            evictions: 0,
            entries: BTreeMap::new(),
        }
    }

    /// Configured hard maximum number of cached voxels.
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of currently resident voxel entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Return `true` when the cache contains zero resident entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Cumulative count of evicted entries since cache creation.
    pub const fn eviction_count(&self) -> u64 {
        self.evictions
    }

    /// Estimated resident VRAM bytes for currently stored cache entries.
    pub fn estimated_vram_bytes(&self) -> usize {
        self.entries.len().saturating_mul(NRC_ENTRY_VRAM_BYTES)
    }

    /// Read a voxel radiance estimate and update its LRU access timestamp on hit.
    pub fn query(&mut self, key: NrcVoxelKey) -> Option<[f32; 3]> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let entry = self.entries.get_mut(&key)?;
        entry.last_access_tick = tick;
        Some(entry.radiance)
    }

    /// Read a voxel radiance estimate without altering LRU eviction ordering.
    pub fn peek(&self, key: NrcVoxelKey) -> Option<[f32; 3]> {
        self.entries.get(&key).map(|entry| entry.radiance)
    }

    /// Insert or blend a training radiance sample for `key`, applying firefly
    /// clamping and deterministic LRU eviction when at capacity.
    pub fn update(&mut self, key: NrcVoxelKey, radiance: [f32; 3]) -> Result<(), PathTraceError> {
        if !radiance.iter().all(|c| c.is_finite() && *c >= 0.0) {
            return Err(PathTraceError::InvalidInput(
                "NRC radiance update must be finite and non-negative",
            ));
        }

        if self.capacity == 0 {
            self.evictions = self.evictions.saturating_add(1);
            return Ok(());
        }

        let clamped = clamp_firefly(radiance);
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;

        if let Some(entry) = self.entries.get_mut(&key) {
            entry.radiance = [
                lerp(entry.radiance[0], clamped[0], NRC_EMA_ALPHA),
                lerp(entry.radiance[1], clamped[1], NRC_EMA_ALPHA),
                lerp(entry.radiance[2], clamped[2], NRC_EMA_ALPHA),
            ];
            entry.samples = entry.samples.saturating_add(1);
            entry.last_access_tick = tick;
            return Ok(());
        }

        if self.entries.len() >= self.capacity {
            self.evict_lru();
        }

        let _ = self.entries.insert(
            key,
            NrcEntry {
                radiance: clamped,
                samples: 1,
                last_access_tick: tick,
            },
        );
        Ok(())
    }

    fn evict_lru(&mut self) {
        let victim = self
            .entries
            .iter()
            .min_by_key(|(k, v)| (v.last_access_tick, **k))
            .map(|(k, _)| *k);
        if let Some(key) = victim {
            let _ = self.entries.remove(&key);
            self.evictions = self.evictions.saturating_add(1);
        }
    }
}

#[inline]
fn sanitize_non_negative(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn clamp_firefly(rgb: [f32; 3]) -> [f32; 3] {
    let lum = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    if !lum.is_finite() {
        let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
        if max_c > 0.0 && max_c.is_finite() {
            let scale = NRC_FIREFLY_CLAMP / max_c;
            [rgb[0] * scale, rgb[1] * scale, rgb[2] * scale]
        } else {
            [NRC_FIREFLY_CLAMP; 3]
        }
    } else if lum > NRC_FIREFLY_CLAMP {
        let scale = NRC_FIREFLY_CLAMP / lum;
        [rgb[0] * scale, rgb[1] * scale, rgb[2] * scale]
    } else {
        rgb
    }
}
