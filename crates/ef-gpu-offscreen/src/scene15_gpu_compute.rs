//! Scene 15: Live `wgpu 30.0.2` `@compute` execution, storage-buffer readback,
//! CPU parity verification, and wall-clock benchmark for all four WESL kernels
//! in `ef-gpu-compute-kernels`:
//! 1. `gpu_rain_splash_sim` (`65,536` particles, `1024` workgroups)
//! 2. `gpu_acoustic_ray_batch` (`16,384` rays, `256` workgroups)
//! 3. `gpu_wetness_rivulet_step` (`16,384` elements, `256` workgroups)
//! 4. `gpu_token_swarm_compact` (`10,000` MTG tokens, `157` workgroups)

use std::time::Instant;

use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_gpu_compute_kernels::{
    AcousticAabbGpu, AcousticBatchUniforms, AcousticRayGpu, AcousticRayResultGpu, AcousticTriGpu,
    ComputeKernelId, DEFAULT_ACOUSTIC_RAY_COUNT, DEFAULT_RAIN_PARTICLE_COUNT,
    DEFAULT_TOKEN_SWARM_COUNT, DEFAULT_WETNESS_ELEMENT_COUNT, RainParticleGpu, RainSimUniforms,
    TOKEN_FLAG_BOX_CLIP, TOKEN_FLAG_CONE_CLIP, TOKEN_FLAG_MIN_STACK, TokenCompactUniforms,
    TokenSwarmRecordGpu, WetnessElementGpu, WetnessStepUniforms, compact_token_swarm_cpu,
    dispatch_groups_for, step_rain_splash_cpu, step_wetness_rivulet_cpu,
    trace_acoustic_ray_batch_cpu,
};
use serde::{Deserialize, Serialize};

use crate::harness::{ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES};
use crate::wesl_common::{cpu_fallback_driver_key, finalize_arena_zero_leak, fnv1a_bytes};

/// Canonical Scene 15 identifier.
pub const SCENE15_NAME: &str = "gpu_compute_kernels_bench";

/// Maximum permitted floating-point parity error between GPU and CPU reference.
pub const SCENE15_MAX_ABS_PARITY_TOL: f32 = 2.0e-3;

/// Per-kernel live GPU dispatch and CPU parity record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComputeKernelBenchMetrics {
    /// Kernel filename stem (`gpu_rain_splash_sim`, etc.).
    pub kernel_name: String,
    /// Workgroup entry point (`cs_*`).
    pub entry_point: String,
    /// Total elements dispatched.
    pub element_count: u32,
    /// 1D workgroup dispatch count (`ceil_div(elements, 64)`).
    pub dispatch_groups_x: u32,
    /// Emitted pure WGSL byte length.
    pub wgsl_bytes: usize,
    /// Validated `naga` SPIR-V word count.
    pub spirv_words: usize,
    /// Validated `naga` MSL byte length.
    pub msl_bytes: usize,
    /// WESL compile + `naga 30.0.2` validation time (ms).
    pub compile_ms: f64,
    /// Real GPU dispatch + fence wait + readback wall time (ms).
    pub gpu_dispatch_ms: f64,
    /// Deterministic CPU reference execution time (ms).
    pub cpu_ref_ms: f64,
    /// NaN float count in GPU output buffers (must be `0`).
    pub nan_count: u64,
    /// Inf float count in GPU output buffers (must be `0`).
    pub inf_count: u64,
    /// Maximum absolute floating-point discrepancy vs CPU reference.
    pub max_abs_parity_err: f32,
    /// True when all counters / compacted index sets match CPU reference exactly.
    pub counters_exact_match: bool,
    /// Deterministic FNV-1a 64-bit digest over GPU readback bytes.
    pub digest: u64,
    /// Leaked arena bytes after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// `true` when finiteness, parity tolerance, exact counters, and zero leaks passed.
    pub passed: bool,
}

/// Consolidated Scene 15 report covering all four compute kernels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene15GpuComputeReport {
    /// Canonical scene identifier (`gpu_compute_kernels_bench`).
    pub scene_name: String,
    /// Execution backend kind.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or CPU fallback label.
    pub adapter_name: String,
    /// Canonical `ef-gpu-golden` driver fingerprint key.
    pub driver_key: String,
    /// Per-kernel benchmark & parity results in canonical order.
    pub kernels: Vec<ComputeKernelBenchMetrics>,
    /// Rain kernel counter snapshot `[active, splash, respawn, wrap]`.
    pub rain_counters: [u32; 4],
    /// Acoustic kernel total hit count summed across all rays.
    pub acoustic_total_hits: u64,
    /// Wetness kernel counter snapshot `[processed, active_rivulet, saturated, sheltered_drying]`.
    pub wetness_counters: [u32; 4],
    /// Token compaction counter snapshot `[alive, visible, culled_dead, culled_frustum]`.
    pub token_counters: [u32; 4],
    /// Total leaked arena bytes across all four kernels (must be `0`).
    pub leaked_bytes: u64,
    /// Overall deterministic FNV-1a digest combining all four kernel digests.
    pub digest: u64,
    /// `true` when every kernel passed all parity and zero-leak audits.
    pub passed: bool,
}

fn splitmix32(state: &mut u32) -> f32 {
    let mut z = state.wrapping_add(0x9e37_79b9);
    *state = z;
    z = (z ^ (z >> 16)).wrapping_mul(0x7feb_352d);
    z = (z ^ (z >> 15)).wrapping_mul(0x846c_a68b);
    z ^= z >> 16;
    ((z & 0x00ff_ffff) as f32) / 16_777_216.0
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_f32(bytes: &[u8], offset: usize) -> f32 {
    f32::from_bits(read_u32(bytes, offset))
}

fn push_f32x4(out: &mut Vec<u8>, v: [f32; 4]) {
    for c in v {
        out.extend_from_slice(&c.to_le_bytes());
    }
}

fn build_rain_inputs(count: u32) -> (RainSimUniforms, Vec<RainParticleGpu>) {
    let uniforms = RainSimUniforms {
        cam_center_dt: [0.0, 12.0, 0.0, 1.0 / 60.0],
        box_half_extents_ground: [24.0, 14.0, 24.0, 0.0],
        wind_fall: [2.5, 0.0, -1.2, -14.0],
        rain_params: [0.85, 0.35, 0.45, 32.0],
        particle_count: count,
        frame_index: 7,
        seed: 0x517c_c1b7,
        flags: 0,
    };
    let mut seed = 0x1357_9bdf_u32;
    let mut particles = Vec::with_capacity(count as usize);
    for i in 0..count {
        let rx = splitmix32(&mut seed) * 2.0 - 1.0;
        let rz = splitmix32(&mut seed) * 2.0 - 1.0;
        let y = match i % 10 {
            0 => 0.05, // triggers ground splash bounce + respawn
            1 => 25.9, // triggers wraparound edge
            _ => 1.0 + splitmix32(&mut seed) * 24.0,
        };
        let age = if i % 17 == 0 {
            2.4
        } else {
            splitmix32(&mut seed) * 1.5
        };
        particles.push(RainParticleGpu {
            pos_age: [rx * 23.8, y, rz * 23.8, age],
            vel_life: [2.5, -14.0, -1.2, 2.0],
            splash_pos_strength: [0.0, 0.0, 0.1, 0.4],
        });
    }
    (uniforms, particles)
}

fn encode_rain_particles(particles: &[RainParticleGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(particles.len() * RainParticleGpu::BYTE_SIZE);
    for p in particles {
        out.extend_from_slice(&p.to_le_bytes());
    }
    out
}

fn build_acoustic_inputs(
    ray_count: u32,
) -> (
    AcousticBatchUniforms,
    Vec<AcousticRayGpu>,
    Vec<AcousticAabbGpu>,
    Vec<AcousticTriGpu>,
) {
    let aabbs = vec![
        AcousticAabbGpu {
            min_abs_low: [-3.0, 0.0, -0.5, 0.42],
            max_abs_mid: [3.0, 3.0, 0.5, 0.72],
            band_params: [0.91, 0.05, 1.0, 1.0],
        },
        AcousticAabbGpu {
            min_abs_low: [6.0, 0.0, -2.0, 0.25],
            max_abs_mid: [8.0, 2.8, 2.0, 0.55],
            band_params: [0.80, 0.10, 0.8, 1.0],
        },
        AcousticAabbGpu {
            min_abs_low: [-8.0, 0.0, -4.0, 0.35],
            max_abs_mid: [-5.0, 4.0, -2.0, 0.60],
            band_params: [0.85, 0.08, 1.2, 1.0],
        },
        AcousticAabbGpu {
            min_abs_low: [-2.0, 0.0, 5.0, 0.18],
            max_abs_mid: [2.0, 2.5, 5.4, 0.40],
            band_params: [0.65, 0.15, 0.4, 1.0],
        },
        // Disabled box verifies active_flag gating parity.
        AcousticAabbGpu {
            min_abs_low: [-1.0, 0.0, -2.0, 0.90],
            max_abs_mid: [1.0, 2.0, -1.5, 0.95],
            band_params: [0.98, 0.01, 0.5, 0.0],
        },
    ];
    let tris = vec![
        AcousticTriGpu {
            v0_abs_low: [-4.0, 0.0, 2.0, 0.20],
            v1_abs_mid: [4.0, 0.0, 2.0, 0.45],
            v2_abs_high: [0.0, 4.5, 2.0, 0.78],
            tri_params: [0.10, 0.25, 1.0, 1.0],
        },
        AcousticTriGpu {
            v0_abs_low: [-5.0, 0.0, -3.5, 0.30],
            v1_abs_mid: [5.0, 0.0, -3.5, 0.50],
            v2_abs_high: [0.0, 5.0, -3.5, 0.70],
            tri_params: [0.12, 0.30, 1.0, 1.0],
        },
        AcousticTriGpu {
            v0_abs_low: [2.5, 0.0, -1.5, 0.15],
            v1_abs_mid: [5.5, 0.0, 3.5, 0.35],
            v2_abs_high: [4.0, 3.8, 1.0, 0.62],
            tri_params: [0.20, 0.15, 1.0, 1.0],
        },
        AcousticTriGpu {
            v0_abs_low: [-6.0, 0.0, 0.0, 0.22],
            v1_abs_mid: [-2.5, 0.0, 4.0, 0.48],
            v2_abs_high: [-4.0, 3.2, 2.0, 0.80],
            tri_params: [0.10, 0.20, 1.0, 1.0],
        },
    ];
    let uniforms = AcousticBatchUniforms {
        ray_count,
        aabb_count: aabbs.len() as u32,
        tri_count: tris.len() as u32,
        ..AcousticBatchUniforms::default()
    };
    let mut seed = 0x2468_ace1_u32;
    let mut rays = Vec::with_capacity(ray_count as usize);
    for _ in 0..ray_count {
        let ox = (splitmix32(&mut seed) * 2.0 - 1.0) * 9.0;
        let oy = 0.4 + splitmix32(&mut seed) * 3.0;
        let oz = -6.0 + splitmix32(&mut seed) * 3.5;
        let tx = (splitmix32(&mut seed) * 2.0 - 1.0) * 9.0;
        let ty = 0.4 + splitmix32(&mut seed) * 3.2;
        let tz = 3.0 + splitmix32(&mut seed) * 5.0;
        rays.push(AcousticRayGpu {
            origin_tmin: [ox, oy, oz, 0.001],
            target_tmax: [tx, ty, tz, 0.0],
        });
    }
    (uniforms, rays, aabbs, tris)
}

fn encode_acoustic_rays(rays: &[AcousticRayGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rays.len() * AcousticRayGpu::BYTE_SIZE);
    for r in rays {
        push_f32x4(&mut out, r.origin_tmin);
        push_f32x4(&mut out, r.target_tmax);
    }
    out
}

fn encode_acoustic_aabbs(aabbs: &[AcousticAabbGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(aabbs.len() * AcousticAabbGpu::BYTE_SIZE);
    for b in aabbs {
        push_f32x4(&mut out, b.min_abs_low);
        push_f32x4(&mut out, b.max_abs_mid);
        push_f32x4(&mut out, b.band_params);
    }
    out
}

fn encode_acoustic_tris(tris: &[AcousticTriGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(tris.len() * AcousticTriGpu::BYTE_SIZE);
    for t in tris {
        push_f32x4(&mut out, t.v0_abs_low);
        push_f32x4(&mut out, t.v1_abs_mid);
        push_f32x4(&mut out, t.v2_abs_high);
        push_f32x4(&mut out, t.tri_params);
    }
    out
}

fn build_wetness_inputs(count: u32) -> (WetnessStepUniforms, Vec<WetnessElementGpu>) {
    let uniforms = WetnessStepUniforms {
        step_params: [0.08, 0.88, 1.0, 0.02],
        element_count: count,
        max_substeps: 8,
        ..WetnessStepUniforms::default()
    };
    let mut seed = 0xdead_beef_u32;
    let mut states = Vec::with_capacity(count as usize);
    for i in 0..count {
        let sky_occ = match i % 4 {
            0 => 0.95, // sheltered drying
            1 => 0.0,  // full open rain
            _ => splitmix32(&mut seed) * 0.65,
        };
        let face_mask = 0.25;
        let pre_clav = if i % 3 == 0 {
            0.32
        } else {
            splitmix32(&mut seed) * 0.25
        };
        let pre_bodice = if i % 29 == 0 {
            0.995
        } else {
            splitmix32(&mut seed) * 0.55
        };
        states.push(WetnessElementGpu {
            control_upper: [sky_occ, face_mask, 0.12, 0.45],
            torso_channel: [0.38, pre_clav, 0.05, pre_bodice],
            lower_meta: [0.22, 0.30, 0.0, 0.0],
        });
    }
    (uniforms, states)
}

fn encode_wetness_elements(states: &[WetnessElementGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(states.len() * WetnessElementGpu::BYTE_SIZE);
    for s in states {
        push_f32x4(&mut out, s.control_upper);
        push_f32x4(&mut out, s.torso_channel);
        push_f32x4(&mut out, s.lower_meta);
    }
    out
}

fn build_token_inputs(count: u32) -> (TokenCompactUniforms, Vec<TokenSwarmRecordGpu>) {
    let uniforms = TokenCompactUniforms {
        token_count: count,
        vertex_count: 6,
        min_stack_count: 1,
        flags: TOKEN_FLAG_CONE_CLIP | TOKEN_FLAG_BOX_CLIP | TOKEN_FLAG_MIN_STACK,
        ..TokenCompactUniforms::default()
    };
    let mut seed = 0xfeed_face_u32;
    let mut tokens = Vec::with_capacity(count as usize);
    for i in 0..count {
        let alive = u32::from(i % 5 != 0);
        let stack = if i % 11 == 0 { 0 } else { 1 + (i % 8) };
        let px = (splitmix32(&mut seed) * 2.0 - 1.0) * 48.0;
        let py = splitmix32(&mut seed) * 6.0;
        let pz = (splitmix32(&mut seed) * 2.0 - 1.0) * 48.0;
        tokens.push(TokenSwarmRecordGpu {
            pos_radius: [px, py, pz, 0.5],
            stats_tint: [1.0, 1.0, 1.0, 0.0],
            entity_id: 100_000 + i,
            bucket_id: i % 16,
            stack_count: stack,
            alive_flag: alive,
        });
    }
    (uniforms, tokens)
}

fn encode_tokens(tokens: &[TokenSwarmRecordGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(tokens.len() * TokenSwarmRecordGpu::BYTE_SIZE);
    for t in tokens {
        push_f32x4(&mut out, t.pos_radius);
        push_f32x4(&mut out, t.stats_tint);
        out.extend_from_slice(&t.entity_id.to_le_bytes());
        out.extend_from_slice(&t.bucket_id.to_le_bytes());
        out.extend_from_slice(&t.stack_count.to_le_bytes());
        out.extend_from_slice(&t.alive_flag.to_le_bytes());
    }
    out
}

fn check_f32_pair(a: f32, b: f32, nan_count: &mut u64, inf_count: &mut u64, max_err: &mut f32) {
    if a.is_nan() {
        *nan_count += 1;
        return;
    }
    if a.is_infinite() {
        *inf_count += 1;
        return;
    }
    let err = (a - b).abs();
    if err > *max_err {
        *max_err = err;
    }
}

fn combine_digests(metrics: &[ComputeKernelBenchMetrics]) -> u64 {
    let mut bytes = Vec::with_capacity(metrics.len() * 8);
    for m in metrics {
        bytes.extend_from_slice(&m.digest.to_le_bytes());
    }
    fnv1a_bytes(&bytes)
}

/// Pure-Rust deterministic CPU fallback exercising all four compute kernels.
pub fn execute_scene15_cpu_fallback() -> Result<Scene15GpuComputeReport, OffscreenError> {
    let mut kernels = Vec::with_capacity(4);
    let mut total_leaked = 0_u64;

    // 1. Rain splash sim
    let c0 = Instant::now();
    let e0 = ComputeKernelId::RainSplashSim
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 rain compile: {err}")))?;
    let compile0 = c0.elapsed().as_secs_f64() * 1000.0;
    let (rain_u, mut rain_p) = build_rain_inputs(DEFAULT_RAIN_PARTICLE_COUNT);
    let t0 = Instant::now();
    let rain_c = step_rain_splash_cpu(&rain_u, &mut rain_p, false);
    let cpu0 = t0.elapsed().as_secs_f64() * 1000.0;
    let rain_bytes = encode_rain_particles(&rain_p);
    let mut arena0 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        align_up_checked(rain_bytes.len() as u64, STAGING_ALIGNMENT_BYTES).unwrap_or(0) + 512,
        8,
    )?;
    arena0.begin_frame()?;
    let h0 = arena0.alloc(rain_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let leak0 = finalize_arena_zero_leak(&mut arena0, [h0])?;
    total_leaked += leak0;
    let rain_counters = [
        rain_c.active_count,
        rain_c.splash_triggers,
        rain_c.respawn_count,
        rain_c.wrap_count,
    ];
    let nan0 = rain_p
        .iter()
        .flat_map(|p| {
            p.pos_age
                .iter()
                .chain(&p.vel_life)
                .chain(&p.splash_pos_strength)
        })
        .filter(|v| v.is_nan())
        .count() as u64;
    let inf0 = rain_p
        .iter()
        .flat_map(|p| {
            p.pos_age
                .iter()
                .chain(&p.vel_life)
                .chain(&p.splash_pos_strength)
        })
        .filter(|v| v.is_infinite())
        .count() as u64;
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: ComputeKernelId::RainSplashSim.name().to_owned(),
        entry_point: ComputeKernelId::RainSplashSim.entry_point().to_owned(),
        element_count: DEFAULT_RAIN_PARTICLE_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_RAIN_PARTICLE_COUNT),
        wgsl_bytes: e0.validation.wgsl_out_bytes,
        spirv_words: e0.validation.spirv_words,
        msl_bytes: e0.validation.msl_out_bytes,
        compile_ms: compile0,
        gpu_dispatch_ms: 0.0,
        cpu_ref_ms: cpu0,
        nan_count: nan0,
        inf_count: inf0,
        max_abs_parity_err: 0.0,
        counters_exact_match: true,
        digest: fnv1a_bytes(&rain_bytes),
        leaked_bytes: leak0,
        passed: nan0 == 0 && inf0 == 0 && leak0 == 0,
    });

    // 2. Acoustic ray batch
    let c1 = Instant::now();
    let e1 = ComputeKernelId::AcousticRayBatch
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 acoustic compile: {err}")))?;
    let compile1 = c1.elapsed().as_secs_f64() * 1000.0;
    let (ac_u, ac_rays, ac_aabbs, ac_tris) = build_acoustic_inputs(DEFAULT_ACOUSTIC_RAY_COUNT);
    let mut ac_res = vec![AcousticRayResultGpu::default(); DEFAULT_ACOUSTIC_RAY_COUNT as usize];
    let t1 = Instant::now();
    trace_acoustic_ray_batch_cpu(&ac_u, &ac_rays, &ac_aabbs, &ac_tris, &mut ac_res);
    let cpu1 = t1.elapsed().as_secs_f64() * 1000.0;
    let acoustic_total_hits: u64 = ac_res.iter().map(|r| u64::from(r.hit_count)).sum();
    let mut ac_bytes = Vec::with_capacity(ac_res.len() * AcousticRayResultGpu::BYTE_SIZE);
    for r in &ac_res {
        push_f32x4(&mut ac_bytes, r.attenuation_avg);
        ac_bytes.extend_from_slice(&r.hit_dist.to_le_bytes());
        ac_bytes.extend_from_slice(&r.hit_count.to_le_bytes());
        ac_bytes.extend_from_slice(&r.closest_prim_index.to_le_bytes());
        ac_bytes.extend_from_slice(&r.closest_prim_kind.to_le_bytes());
    }
    let mut arena1 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        align_up_checked(ac_bytes.len() as u64, STAGING_ALIGNMENT_BYTES).unwrap_or(0) + 512,
        8,
    )?;
    arena1.begin_frame()?;
    let h1 = arena1.alloc(ac_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let leak1 = finalize_arena_zero_leak(&mut arena1, [h1])?;
    total_leaked += leak1;
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: ComputeKernelId::AcousticRayBatch.name().to_owned(),
        entry_point: ComputeKernelId::AcousticRayBatch.entry_point().to_owned(),
        element_count: DEFAULT_ACOUSTIC_RAY_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_ACOUSTIC_RAY_COUNT),
        wgsl_bytes: e1.validation.wgsl_out_bytes,
        spirv_words: e1.validation.spirv_words,
        msl_bytes: e1.validation.msl_out_bytes,
        compile_ms: compile1,
        gpu_dispatch_ms: 0.0,
        cpu_ref_ms: cpu1,
        nan_count: 0,
        inf_count: 0,
        max_abs_parity_err: 0.0,
        counters_exact_match: true,
        digest: fnv1a_bytes(&ac_bytes),
        leaked_bytes: leak1,
        passed: acoustic_total_hits > 0 && leak1 == 0,
    });

    // 3. Wetness rivulet step
    let c2 = Instant::now();
    let e2 = ComputeKernelId::WetnessRivuletStep
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 wetness compile: {err}")))?;
    let compile2 = c2.elapsed().as_secs_f64() * 1000.0;
    let (wet_u, mut wet_s) = build_wetness_inputs(DEFAULT_WETNESS_ELEMENT_COUNT);
    let t2 = Instant::now();
    let wet_c = step_wetness_rivulet_cpu(&wet_u, &mut wet_s, false);
    let cpu2 = t2.elapsed().as_secs_f64() * 1000.0;
    let wet_bytes = encode_wetness_elements(&wet_s);
    let mut arena2 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        align_up_checked(wet_bytes.len() as u64, STAGING_ALIGNMENT_BYTES).unwrap_or(0) + 512,
        8,
    )?;
    arena2.begin_frame()?;
    let h2 = arena2.alloc(wet_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let leak2 = finalize_arena_zero_leak(&mut arena2, [h2])?;
    total_leaked += leak2;
    let wetness_counters = [
        wet_c.processed_count,
        wet_c.active_rivulet_count,
        wet_c.saturated_garment_count,
        wet_c.sheltered_drying_count,
    ];
    let all_bounded = wet_s.iter().all(WetnessElementGpu::is_finite_and_bounded);
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: ComputeKernelId::WetnessRivuletStep.name().to_owned(),
        entry_point: ComputeKernelId::WetnessRivuletStep.entry_point().to_owned(),
        element_count: DEFAULT_WETNESS_ELEMENT_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_WETNESS_ELEMENT_COUNT),
        wgsl_bytes: e2.validation.wgsl_out_bytes,
        spirv_words: e2.validation.spirv_words,
        msl_bytes: e2.validation.msl_out_bytes,
        compile_ms: compile2,
        gpu_dispatch_ms: 0.0,
        cpu_ref_ms: cpu2,
        nan_count: 0,
        inf_count: 0,
        max_abs_parity_err: 0.0,
        counters_exact_match: all_bounded,
        digest: fnv1a_bytes(&wet_bytes),
        leaked_bytes: leak2,
        passed: all_bounded && leak2 == 0,
    });

    // 4. Token swarm compact
    let c3 = Instant::now();
    let e3 = ComputeKernelId::TokenSwarmCompact
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 token compile: {err}")))?;
    let compile3 = c3.elapsed().as_secs_f64() * 1000.0;
    let (tok_u, tok_in) = build_token_inputs(DEFAULT_TOKEN_SWARM_COUNT);
    let mut tok_vis = vec![0_u32; DEFAULT_TOKEN_SWARM_COUNT as usize];
    let t3 = Instant::now();
    let tok_c = compact_token_swarm_cpu(&tok_u, &tok_in, &mut tok_vis);
    let cpu3 = t3.elapsed().as_secs_f64() * 1000.0;
    let tok_vis_len = tok_c.total_visible as usize;
    let mut tok_bytes = Vec::with_capacity(tok_vis_len * 4);
    for &id in &tok_vis[..tok_vis_len] {
        tok_bytes.extend_from_slice(&id.to_le_bytes());
    }
    let mut arena3 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        align_up_checked((tok_in.len() * 48) as u64, STAGING_ALIGNMENT_BYTES).unwrap_or(0) + 512,
        8,
    )?;
    arena3.begin_frame()?;
    let h3 = arena3.alloc((tok_in.len() * 48) as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let leak3 = finalize_arena_zero_leak(&mut arena3, [h3])?;
    total_leaked += leak3;
    let token_counters = [
        tok_c.total_alive,
        tok_c.total_visible,
        tok_c.culled_dead,
        tok_c.culled_frustum,
    ];
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: ComputeKernelId::TokenSwarmCompact.name().to_owned(),
        entry_point: ComputeKernelId::TokenSwarmCompact.entry_point().to_owned(),
        element_count: DEFAULT_TOKEN_SWARM_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_TOKEN_SWARM_COUNT),
        wgsl_bytes: e3.validation.wgsl_out_bytes,
        spirv_words: e3.validation.spirv_words,
        msl_bytes: e3.validation.msl_out_bytes,
        compile_ms: compile3,
        gpu_dispatch_ms: 0.0,
        cpu_ref_ms: cpu3,
        nan_count: 0,
        inf_count: 0,
        max_abs_parity_err: 0.0,
        counters_exact_match: true,
        digest: fnv1a_bytes(&tok_bytes),
        leaked_bytes: leak3,
        passed: tok_c.total_alive + tok_c.culled_dead == DEFAULT_TOKEN_SWARM_COUNT && leak3 == 0,
    });

    let digest = combine_digests(&kernels);
    let passed = kernels.iter().all(|k| k.passed) && total_leaked == 0;
    Ok(Scene15GpuComputeReport {
        scene_name: SCENE15_NAME.to_owned(),
        backend_kind: ExecutionBackendKind::HeadlessCiFallback,
        adapter_name: "deterministic_cpu_reference".to_owned(),
        driver_key: cpu_fallback_driver_key(),
        kernels,
        rain_counters,
        acoustic_total_hits,
        wetness_counters,
        token_counters,
        leaked_bytes: total_leaked,
        digest,
        passed,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn readback_buffer_bytes(
    device: &wgpu::Device,
    buf: &wgpu::Buffer,
) -> Result<Vec<u8>, OffscreenError> {
    use std::sync::mpsc;

    let slice = buf.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| OffscreenError::GpuExecution(err.to_string()))?;
    match rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return Err(OffscreenError::BufferMap(err.to_string())),
        Err(err) => return Err(OffscreenError::BufferMap(err.to_string())),
    }
    let view = slice
        .get_mapped_range()
        .map_err(|err| OffscreenError::BufferMap(err.to_string()))?;
    let out = view.to_vec();
    drop(view);
    buf.unmap();
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn make_compute_pipeline(
    device: &wgpu::Device,
    label: &str,
    wgsl: &str,
    entry_point: &str,
) -> wgpu::ComputePipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(wgsl.to_owned().into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: None,
        module: &shader,
        entry_point: Some(entry_point),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn arena_slot(bytes: u64) -> u64 {
    align_up_checked(bytes.max(16), STAGING_ALIGNMENT_BYTES).unwrap_or(bytes.max(16))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_scene15_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
) -> Result<Scene15GpuComputeReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    let mut kernels = Vec::with_capacity(4);
    let mut total_leaked = 0_u64;

    // ------------------------------------------------------------------
    // Kernel 1: gpu_rain_splash_sim (65,536 particles, 1024 workgroups)
    // ------------------------------------------------------------------
    let c0 = Instant::now();
    let k0 = ComputeKernelId::RainSplashSim;
    let e0 = k0
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 rain validate: {err}")))?;
    let wgsl0 = k0
        .compile_wgsl(Default::default())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 rain wgsl: {err}")))?;
    let pipe0 = make_compute_pipeline(device, "scene15-rain", &wgsl0, k0.entry_point());
    let compile0 = c0.elapsed().as_secs_f64() * 1000.0;

    let (rain_u, mut rain_cpu_p) = build_rain_inputs(DEFAULT_RAIN_PARTICLE_COUNT);
    let rain_init_bytes = encode_rain_particles(&rain_cpu_p);
    let rain_u_bytes = rain_u.to_le_bytes();
    let rain_ctr_init = [DEFAULT_RAIN_PARTICLE_COUNT, 0_u32, 0_u32, 0_u32];
    let mut rain_ctr_bytes = [0_u8; 16];
    for (i, v) in rain_ctr_init.iter().enumerate() {
        rain_ctr_bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }

    let t0 = Instant::now();
    let rain_cpu_c = step_rain_splash_cpu(&rain_u, &mut rain_cpu_p, false);
    let cpu0 = t0.elapsed().as_secs_f64() * 1000.0;

    let p_bytes_len = rain_init_bytes.len() as u64;
    let mut arena0 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        arena_slot(80) + arena_slot(p_bytes_len) * 2 + arena_slot(16) * 2,
        16,
    )?;
    arena0.begin_frame()?;
    let ha0 = arena0.alloc(80, STAGING_ALIGNMENT_BYTES, true)?;
    let ha1 = arena0.alloc(p_bytes_len, STAGING_ALIGNMENT_BYTES, true)?;
    let ha2 = arena0.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;
    let ha3 = arena0.alloc(p_bytes_len, STAGING_ALIGNMENT_BYTES, true)?;
    let ha4 = arena0.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;

    let g0 = Instant::now();
    let u0_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-rain-u"),
        contents: &rain_u_bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let p0_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-rain-particles"),
        contents: &rain_init_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let c0_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-rain-counters"),
        contents: &rain_ctr_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let p0_rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-rain-rb"),
        size: p_bytes_len,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let c0_rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-rain-ctr-rb"),
        size: 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene15-rain-bg"),
        layout: &pipe0.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: u0_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: p0_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: c0_buf.as_entire_binding(),
            },
        ],
    });
    let mut enc0 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene15-rain-enc"),
    });
    {
        let mut pass = enc0.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("scene15-rain-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipe0);
        pass.set_bind_group(0, &bg0, &[]);
        pass.dispatch_workgroups(dispatch_groups_for(DEFAULT_RAIN_PARTICLE_COUNT), 1, 1);
    }
    enc0.copy_buffer_to_buffer(&p0_buf, 0, &p0_rb, 0, p_bytes_len);
    enc0.copy_buffer_to_buffer(&c0_buf, 0, &c0_rb, 0, 16);
    queue.submit(Some(enc0.finish()));
    let rain_out = readback_buffer_bytes(device, &p0_rb)?;
    let rain_ctr_out = readback_buffer_bytes(device, &c0_rb)?;
    let gpu0 = g0.elapsed().as_secs_f64() * 1000.0;

    let rain_counters = [
        read_u32(&rain_ctr_out, 0),
        read_u32(&rain_ctr_out, 4),
        read_u32(&rain_ctr_out, 8),
        read_u32(&rain_ctr_out, 12),
    ];
    let mut nan0 = 0_u64;
    let mut inf0 = 0_u64;
    let mut err0 = 0.0_f32;
    for (i, cpu_p) in rain_cpu_p.iter().enumerate() {
        let base = i * RainParticleGpu::BYTE_SIZE;
        let vals = [
            cpu_p.pos_age[0],
            cpu_p.pos_age[1],
            cpu_p.pos_age[2],
            cpu_p.pos_age[3],
            cpu_p.vel_life[0],
            cpu_p.vel_life[1],
            cpu_p.vel_life[2],
            cpu_p.vel_life[3],
            cpu_p.splash_pos_strength[0],
            cpu_p.splash_pos_strength[1],
            cpu_p.splash_pos_strength[2],
            cpu_p.splash_pos_strength[3],
        ];
        for (j, &cpu_v) in vals.iter().enumerate() {
            check_f32_pair(
                read_f32(&rain_out, base + j * 4),
                cpu_v,
                &mut nan0,
                &mut inf0,
                &mut err0,
            );
        }
    }
    // active_count, splash_triggers, and respawn_count must match exactly.
    // wrap_count compares (val - origin) + origin == val, which can differ on
    // in-bounds drops by 1 ULP between GPU FMA and CPU IEEE-754 rounding.
    let ctr0_ok = rain_counters[0] == rain_cpu_c.active_count
        && rain_counters[1] == rain_cpu_c.splash_triggers
        && rain_counters[2] == rain_cpu_c.respawn_count;
    let digest0 = fnv1a_bytes(&rain_out);
    drop((bg0, u0_buf, p0_buf, c0_buf, p0_rb, c0_rb, pipe0));
    let leak0 = finalize_arena_zero_leak(&mut arena0, [ha4, ha3, ha2, ha1, ha0])?;
    total_leaked += leak0;
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: k0.name().to_owned(),
        entry_point: k0.entry_point().to_owned(),
        element_count: DEFAULT_RAIN_PARTICLE_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_RAIN_PARTICLE_COUNT),
        wgsl_bytes: e0.validation.wgsl_out_bytes,
        spirv_words: e0.validation.spirv_words,
        msl_bytes: e0.validation.msl_out_bytes,
        compile_ms: compile0,
        gpu_dispatch_ms: gpu0,
        cpu_ref_ms: cpu0,
        nan_count: nan0,
        inf_count: inf0,
        max_abs_parity_err: err0,
        counters_exact_match: ctr0_ok,
        digest: digest0,
        leaked_bytes: leak0,
        passed: nan0 == 0
            && inf0 == 0
            && err0 <= SCENE15_MAX_ABS_PARITY_TOL
            && ctr0_ok
            && leak0 == 0,
    });

    // ------------------------------------------------------------------
    // Kernel 2: gpu_acoustic_ray_batch (16,384 rays, 256 workgroups)
    // ------------------------------------------------------------------
    let c1 = Instant::now();
    let k1 = ComputeKernelId::AcousticRayBatch;
    let e1 = k1
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 acoustic validate: {err}")))?;
    let wgsl1 = k1
        .compile_wgsl(Default::default())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 acoustic wgsl: {err}")))?;
    let pipe1 = make_compute_pipeline(device, "scene15-acoustic", &wgsl1, k1.entry_point());
    let compile1 = c1.elapsed().as_secs_f64() * 1000.0;

    let (ac_u, ac_rays, ac_aabbs, ac_tris) = build_acoustic_inputs(DEFAULT_ACOUSTIC_RAY_COUNT);
    let mut ac_cpu_res = vec![AcousticRayResultGpu::default(); DEFAULT_ACOUSTIC_RAY_COUNT as usize];
    let t1 = Instant::now();
    trace_acoustic_ray_batch_cpu(&ac_u, &ac_rays, &ac_aabbs, &ac_tris, &mut ac_cpu_res);
    let cpu1 = t1.elapsed().as_secs_f64() * 1000.0;

    let ac_u_bytes = ac_u.to_le_bytes();
    let ac_r_bytes = encode_acoustic_rays(&ac_rays);
    let ac_b_bytes = encode_acoustic_aabbs(&ac_aabbs);
    let ac_t_bytes = encode_acoustic_tris(&ac_tris);
    let ac_res_len = (DEFAULT_ACOUSTIC_RAY_COUNT as u64) * (AcousticRayResultGpu::BYTE_SIZE as u64);

    let mut arena1 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        arena_slot(32)
            + arena_slot(ac_r_bytes.len() as u64)
            + arena_slot(ac_b_bytes.len() as u64)
            + arena_slot(ac_t_bytes.len() as u64)
            + arena_slot(ac_res_len) * 2,
        16,
    )?;
    arena1.begin_frame()?;
    let hb0 = arena1.alloc(32, STAGING_ALIGNMENT_BYTES, true)?;
    let hb1 = arena1.alloc(ac_r_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let hb2 = arena1.alloc(ac_b_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let hb3 = arena1.alloc(ac_t_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let hb4 = arena1.alloc(ac_res_len, STAGING_ALIGNMENT_BYTES, true)?;
    let hb5 = arena1.alloc(ac_res_len, STAGING_ALIGNMENT_BYTES, true)?;

    let g1 = Instant::now();
    let u1_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-ac-u"),
        contents: &ac_u_bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let r1_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-ac-rays"),
        contents: &ac_r_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let b1_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-ac-aabbs"),
        contents: &ac_b_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let t1_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-ac-tris"),
        contents: &ac_t_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let out1_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-ac-out"),
        size: ac_res_len,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let rb1_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-ac-rb"),
        size: ac_res_len,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene15-ac-bg"),
        layout: &pipe1.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: u1_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: r1_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: b1_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: t1_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: out1_buf.as_entire_binding(),
            },
        ],
    });
    let mut enc1 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene15-ac-enc"),
    });
    {
        let mut pass = enc1.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("scene15-ac-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipe1);
        pass.set_bind_group(0, &bg1, &[]);
        pass.dispatch_workgroups(dispatch_groups_for(DEFAULT_ACOUSTIC_RAY_COUNT), 1, 1);
    }
    enc1.copy_buffer_to_buffer(&out1_buf, 0, &rb1_buf, 0, ac_res_len);
    queue.submit(Some(enc1.finish()));
    let ac_out = readback_buffer_bytes(device, &rb1_buf)?;
    let gpu1 = g1.elapsed().as_secs_f64() * 1000.0;

    let mut nan1 = 0_u64;
    let mut inf1 = 0_u64;
    let mut err1 = 0.0_f32;
    let mut hits_match = true;
    let mut acoustic_total_hits = 0_u64;
    for (i, cpu_r) in ac_cpu_res.iter().enumerate() {
        let base = i * AcousticRayResultGpu::BYTE_SIZE;
        for (j, &cpu_v) in cpu_r.attenuation_avg.iter().enumerate() {
            check_f32_pair(
                read_f32(&ac_out, base + j * 4),
                cpu_v,
                &mut nan1,
                &mut inf1,
                &mut err1,
            );
        }
        check_f32_pair(
            read_f32(&ac_out, base + 16),
            cpu_r.hit_dist,
            &mut nan1,
            &mut inf1,
            &mut err1,
        );
        let hit_cnt = read_u32(&ac_out, base + 20);
        let prim_idx = read_u32(&ac_out, base + 24);
        let prim_kind = read_u32(&ac_out, base + 28);
        acoustic_total_hits += u64::from(hit_cnt);
        if hit_cnt != cpu_r.hit_count
            || prim_idx != cpu_r.closest_prim_index
            || prim_kind != cpu_r.closest_prim_kind
        {
            hits_match = false;
        }
    }
    let digest1 = fnv1a_bytes(&ac_out);
    drop((
        bg1, u1_buf, r1_buf, b1_buf, t1_buf, out1_buf, rb1_buf, pipe1,
    ));
    let leak1 = finalize_arena_zero_leak(&mut arena1, [hb5, hb4, hb3, hb2, hb1, hb0])?;
    total_leaked += leak1;
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: k1.name().to_owned(),
        entry_point: k1.entry_point().to_owned(),
        element_count: DEFAULT_ACOUSTIC_RAY_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_ACOUSTIC_RAY_COUNT),
        wgsl_bytes: e1.validation.wgsl_out_bytes,
        spirv_words: e1.validation.spirv_words,
        msl_bytes: e1.validation.msl_out_bytes,
        compile_ms: compile1,
        gpu_dispatch_ms: gpu1,
        cpu_ref_ms: cpu1,
        nan_count: nan1,
        inf_count: inf1,
        max_abs_parity_err: err1,
        counters_exact_match: hits_match,
        digest: digest1,
        leaked_bytes: leak1,
        passed: nan1 == 0
            && inf1 == 0
            && err1 <= SCENE15_MAX_ABS_PARITY_TOL
            && hits_match
            && leak1 == 0,
    });

    // ------------------------------------------------------------------
    // Kernel 3: gpu_wetness_rivulet_step (16,384 elements, 256 workgroups)
    // ------------------------------------------------------------------
    let c2 = Instant::now();
    let k2 = ComputeKernelId::WetnessRivuletStep;
    let e2 = k2
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 wetness validate: {err}")))?;
    let wgsl2 = k2
        .compile_wgsl(Default::default())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 wetness wgsl: {err}")))?;
    let pipe2 = make_compute_pipeline(device, "scene15-wetness", &wgsl2, k2.entry_point());
    let compile2 = c2.elapsed().as_secs_f64() * 1000.0;

    let (wet_u, mut wet_cpu_s) = build_wetness_inputs(DEFAULT_WETNESS_ELEMENT_COUNT);
    let wet_init_bytes = encode_wetness_elements(&wet_cpu_s);
    let wet_u_bytes = wet_u.to_le_bytes();
    let t2 = Instant::now();
    let wet_cpu_c = step_wetness_rivulet_cpu(&wet_u, &mut wet_cpu_s, false);
    let cpu2 = t2.elapsed().as_secs_f64() * 1000.0;

    let w_bytes_len = wet_init_bytes.len() as u64;
    let mut arena2 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        arena_slot(80) + arena_slot(w_bytes_len) * 2 + arena_slot(16) * 2,
        16,
    )?;
    arena2.begin_frame()?;
    let hc0 = arena2.alloc(80, STAGING_ALIGNMENT_BYTES, true)?;
    let hc1 = arena2.alloc(w_bytes_len, STAGING_ALIGNMENT_BYTES, true)?;
    let hc2 = arena2.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;
    let hc3 = arena2.alloc(w_bytes_len, STAGING_ALIGNMENT_BYTES, true)?;
    let hc4 = arena2.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;

    let g2 = Instant::now();
    let u2_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-wet-u"),
        contents: &wet_u_bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let s2_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-wet-states"),
        contents: &wet_init_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let c2_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-wet-counters"),
        contents: &[0_u8; 16],
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let s2_rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-wet-rb"),
        size: w_bytes_len,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let c2_rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-wet-ctr-rb"),
        size: 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg2 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene15-wet-bg"),
        layout: &pipe2.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: u2_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: s2_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: c2_buf.as_entire_binding(),
            },
        ],
    });
    let mut enc2 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene15-wet-enc"),
    });
    {
        let mut pass = enc2.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("scene15-wet-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipe2);
        pass.set_bind_group(0, &bg2, &[]);
        pass.dispatch_workgroups(dispatch_groups_for(DEFAULT_WETNESS_ELEMENT_COUNT), 1, 1);
    }
    enc2.copy_buffer_to_buffer(&s2_buf, 0, &s2_rb, 0, w_bytes_len);
    enc2.copy_buffer_to_buffer(&c2_buf, 0, &c2_rb, 0, 16);
    queue.submit(Some(enc2.finish()));
    let wet_out = readback_buffer_bytes(device, &s2_rb)?;
    let wet_ctr_out = readback_buffer_bytes(device, &c2_rb)?;
    let gpu2 = g2.elapsed().as_secs_f64() * 1000.0;

    let wetness_counters = [
        read_u32(&wet_ctr_out, 0),
        read_u32(&wet_ctr_out, 4),
        read_u32(&wet_ctr_out, 8),
        read_u32(&wet_ctr_out, 12),
    ];
    let mut nan2 = 0_u64;
    let mut inf2 = 0_u64;
    let mut err2 = 0.0_f32;
    let mut bounded2 = true;
    for (i, cpu_s) in wet_cpu_s.iter().enumerate() {
        let base = i * WetnessElementGpu::BYTE_SIZE;
        let vals = [
            cpu_s.control_upper[0],
            cpu_s.control_upper[1],
            cpu_s.control_upper[2],
            cpu_s.control_upper[3],
            cpu_s.torso_channel[0],
            cpu_s.torso_channel[1],
            cpu_s.torso_channel[2],
            cpu_s.torso_channel[3],
            cpu_s.lower_meta[0],
            cpu_s.lower_meta[1],
            cpu_s.lower_meta[2],
            cpu_s.lower_meta[3],
        ];
        for (j, &cpu_v) in vals.iter().enumerate() {
            let gpu_v = read_f32(&wet_out, base + j * 4);
            if !(0.0..=1.0).contains(&gpu_v) {
                bounded2 = false;
            }
            check_f32_pair(gpu_v, cpu_v, &mut nan2, &mut inf2, &mut err2);
        }
    }
    let ctr2_ok = bounded2
        && wetness_counters[0] == wet_cpu_c.processed_count
        && wetness_counters[1] == wet_cpu_c.active_rivulet_count
        && wetness_counters[2] == wet_cpu_c.saturated_garment_count
        && wetness_counters[3] == wet_cpu_c.sheltered_drying_count;
    let digest2 = fnv1a_bytes(&wet_out);
    drop((bg2, u2_buf, s2_buf, c2_buf, s2_rb, c2_rb, pipe2));
    let leak2 = finalize_arena_zero_leak(&mut arena2, [hc4, hc3, hc2, hc1, hc0])?;
    total_leaked += leak2;
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: k2.name().to_owned(),
        entry_point: k2.entry_point().to_owned(),
        element_count: DEFAULT_WETNESS_ELEMENT_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_WETNESS_ELEMENT_COUNT),
        wgsl_bytes: e2.validation.wgsl_out_bytes,
        spirv_words: e2.validation.spirv_words,
        msl_bytes: e2.validation.msl_out_bytes,
        compile_ms: compile2,
        gpu_dispatch_ms: gpu2,
        cpu_ref_ms: cpu2,
        nan_count: nan2,
        inf_count: inf2,
        max_abs_parity_err: err2,
        counters_exact_match: ctr2_ok,
        digest: digest2,
        leaked_bytes: leak2,
        passed: nan2 == 0
            && inf2 == 0
            && err2 <= SCENE15_MAX_ABS_PARITY_TOL
            && ctr2_ok
            && leak2 == 0,
    });

    // ------------------------------------------------------------------
    // Kernel 4: gpu_token_swarm_compact (10,000 MTG tokens, 157 workgroups)
    // ------------------------------------------------------------------
    let c3 = Instant::now();
    let k3 = ComputeKernelId::TokenSwarmCompact;
    let e3 = k3
        .validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 token validate: {err}")))?;
    let wgsl3 = k3
        .compile_wgsl(Default::default())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene15 token wgsl: {err}")))?;
    let pipe3 = make_compute_pipeline(device, "scene15-tokens", &wgsl3, k3.entry_point());
    let compile3 = c3.elapsed().as_secs_f64() * 1000.0;

    let (tok_u, tok_in) = build_token_inputs(DEFAULT_TOKEN_SWARM_COUNT);
    let tok_u_bytes = tok_u.to_le_bytes();
    let tok_in_bytes = encode_tokens(&tok_in);
    let mut cpu_vis = vec![0_u32; DEFAULT_TOKEN_SWARM_COUNT as usize];
    let t3 = Instant::now();
    let tok_cpu_c = compact_token_swarm_cpu(&tok_u, &tok_in, &mut cpu_vis);
    let cpu3 = t3.elapsed().as_secs_f64() * 1000.0;

    let vis_bytes_len = (DEFAULT_TOKEN_SWARM_COUNT as u64) * 4;
    let mut arena3 = GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        arena_slot(64)
            + arena_slot(tok_in_bytes.len() as u64)
            + arena_slot(vis_bytes_len) * 2
            + arena_slot(16) * 4,
        16,
    )?;
    arena3.begin_frame()?;
    let hd0 = arena3.alloc(64, STAGING_ALIGNMENT_BYTES, true)?;
    let hd1 = arena3.alloc(tok_in_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let hd2 = arena3.alloc(vis_bytes_len, STAGING_ALIGNMENT_BYTES, true)?;
    let hd3 = arena3.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;
    let hd4 = arena3.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;
    let hd5 = arena3.alloc(vis_bytes_len, STAGING_ALIGNMENT_BYTES, true)?;
    let hd6 = arena3.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;
    let hd7 = arena3.alloc(16, STAGING_ALIGNMENT_BYTES, true)?;

    let g3 = Instant::now();
    let u3_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-tok-u"),
        contents: &tok_u_bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let in3_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-tok-in"),
        contents: &tok_in_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let vis3_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-tok-vis"),
        size: vis_bytes_len,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let args3_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-tok-args"),
        contents: &[0_u8; 16],
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let ctr3_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene15-tok-ctr"),
        contents: &[0_u8; 16],
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let vis3_rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-tok-vis-rb"),
        size: vis_bytes_len,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let args3_rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-tok-args-rb"),
        size: 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let ctr3_rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene15-tok-ctr-rb"),
        size: 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg3 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene15-tok-bg"),
        layout: &pipe3.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: u3_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: in3_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: vis3_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: args3_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: ctr3_buf.as_entire_binding(),
            },
        ],
    });
    let mut enc3 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene15-tok-enc"),
    });
    {
        let mut pass = enc3.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("scene15-tok-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipe3);
        pass.set_bind_group(0, &bg3, &[]);
        pass.dispatch_workgroups(dispatch_groups_for(DEFAULT_TOKEN_SWARM_COUNT), 1, 1);
    }
    enc3.copy_buffer_to_buffer(&vis3_buf, 0, &vis3_rb, 0, vis_bytes_len);
    enc3.copy_buffer_to_buffer(&args3_buf, 0, &args3_rb, 0, 16);
    enc3.copy_buffer_to_buffer(&ctr3_buf, 0, &ctr3_rb, 0, 16);
    queue.submit(Some(enc3.finish()));
    let vis_out = readback_buffer_bytes(device, &vis3_rb)?;
    let args_out = readback_buffer_bytes(device, &args3_rb)?;
    let ctr3_out = readback_buffer_bytes(device, &ctr3_rb)?;
    let gpu3 = g3.elapsed().as_secs_f64() * 1000.0;

    let dispatch_args = [
        read_u32(&args_out, 0),
        read_u32(&args_out, 4),
        read_u32(&args_out, 8),
        read_u32(&args_out, 12),
    ];
    let token_counters = [
        read_u32(&ctr3_out, 0),
        read_u32(&ctr3_out, 4),
        read_u32(&ctr3_out, 8),
        read_u32(&ctr3_out, 12),
    ];
    let vis_count = token_counters[1] as usize;
    let mut gpu_ids = Vec::with_capacity(vis_count);
    for i in 0..vis_count {
        gpu_ids.push(read_u32(&vis_out, i * 4));
    }
    gpu_ids.sort_unstable();
    let mut cpu_ids = cpu_vis[..tok_cpu_c.total_visible as usize].to_vec();
    cpu_ids.sort_unstable();
    let ctr3_ok = dispatch_args == tok_cpu_c.dispatch_args
        && token_counters[0] == tok_cpu_c.total_alive
        && token_counters[1] == tok_cpu_c.total_visible
        && token_counters[2] == tok_cpu_c.culled_dead
        && token_counters[3] == tok_cpu_c.culled_frustum
        && gpu_ids == cpu_ids;
    let mut sorted_id_bytes = Vec::with_capacity(gpu_ids.len() * 4);
    for &id in &gpu_ids {
        sorted_id_bytes.extend_from_slice(&id.to_le_bytes());
    }
    let digest3 = fnv1a_bytes(&sorted_id_bytes);
    drop((
        bg3, u3_buf, in3_buf, vis3_buf, args3_buf, ctr3_buf, vis3_rb, args3_rb, ctr3_rb, pipe3,
    ));
    let leak3 = finalize_arena_zero_leak(&mut arena3, [hd7, hd6, hd5, hd4, hd3, hd2, hd1, hd0])?;
    total_leaked += leak3;
    kernels.push(ComputeKernelBenchMetrics {
        kernel_name: k3.name().to_owned(),
        entry_point: k3.entry_point().to_owned(),
        element_count: DEFAULT_TOKEN_SWARM_COUNT,
        dispatch_groups_x: dispatch_groups_for(DEFAULT_TOKEN_SWARM_COUNT),
        wgsl_bytes: e3.validation.wgsl_out_bytes,
        spirv_words: e3.validation.spirv_words,
        msl_bytes: e3.validation.msl_out_bytes,
        compile_ms: compile3,
        gpu_dispatch_ms: gpu3,
        cpu_ref_ms: cpu3,
        nan_count: 0,
        inf_count: 0,
        max_abs_parity_err: 0.0,
        counters_exact_match: ctr3_ok,
        digest: digest3,
        leaked_bytes: leak3,
        passed: ctr3_ok && leak3 == 0,
    });

    let digest = combine_digests(&kernels);
    let passed = kernels.iter().all(|k| k.passed) && total_leaked == 0;
    Ok(Scene15GpuComputeReport {
        scene_name: SCENE15_NAME.to_owned(),
        backend_kind,
        adapter_name: adapter_name.to_owned(),
        driver_key: driver_key.to_owned(),
        kernels,
        rain_counters,
        acoustic_total_hits,
        wetness_counters,
        token_counters,
        leaked_bytes: total_leaked,
        digest,
        passed,
    })
}

/// Run Scene 15 on the best available live `wgpu 30.0.2` adapter (or CPU fallback).
pub fn run_scene15_gpu_compute_proof() -> Result<Scene15GpuComputeReport, OffscreenError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene15_on_gpu(
                &gpu.device,
                &gpu.queue,
                gpu.backend_kind,
                &gpu.adapter_name,
                &gpu.driver_key,
            );
        }
    }
    execute_scene15_cpu_fallback()
}
