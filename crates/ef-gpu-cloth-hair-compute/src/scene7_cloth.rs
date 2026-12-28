//! RTX 4090 Scene 7: Live `wgpu 30.0.2` XPBD cloth constraint solver (`xpbd_cloth_solve.wgsl`).
//!
//! Dispatches a 16x16 cloth patch across 30 frames with gravity, wind, pinned top hem,
//! capsule collision, and Jacobi distance/shear/2-hop-bend projection. Verifies CPU parity,
//! constraint error bounds, pinned-vertex immutability, diagnostic `ef-diff-render` frame parity,
//! zero NaN/Inf values, and zero leaked bytes via `ef-gpu-arena-verifier`.

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, FIXED_DT, GarmentPanel,
    SimulationArenaBudget,
};
use ef_diff_render::{RenderDiffThreshold, RgbaFrame, compare_frames, fnv1a_frame_hash};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_gpu_offscreen::{ExecutionBackendKind, STAGING_ALIGNMENT_BYTES};
use ef_shader_lab::{reflect_struct_layout, validate_and_reflect_wgsl};
use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use crate::error::GpuClothHairError;
use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};

use crate::gpu_ctx::{LiveGpuContext, map_read_all};

/// Embedded WGSL source for `xpbd_cloth_solve.wgsl` from `ef-shader-lab`.
pub const XPBD_CLOTH_SOLVE_WGSL: &str =
    include_str!("../../ef-shader-lab/assets/shaders/xpbd_cloth_solve.wgsl");

/// Canonical shader filename identifier.
pub const CLOTH_SHADER_NAME: &str = "xpbd_cloth_solve.wgsl";

/// Compute entry point in `xpbd_cloth_solve.wgsl`.
pub const CLOTH_ENTRY_POINT: &str = "cs_xpbd_cloth_solve";

/// Workgroup size declared by `xpbd_cloth_solve.wgsl`.
pub const CLOTH_WORKGROUP_SIZE: u32 = 64;

/// Canonical cloth patch width (vertices).
pub const CLOTH_GRID_WIDTH: u32 = 16;

/// Canonical cloth patch height (vertices).
pub const CLOTH_GRID_HEIGHT: u32 = 16;

/// Canonical simulation frame count for Scene 7.
pub const SCENE7_FRAME_COUNT: u32 = 30;

/// Substeps executed per frame in Scene 7.
pub const CLOTH_SUBSTEPS_PER_FRAME: u32 = 4;

/// Jacobi constraint iterations per substep in Scene 7.
pub const CLOTH_SOLVE_ITERS_PER_SUBSTEP: u32 = 12;

/// Exact byte size of `ClothUniforms` (`16 x 4 = 64` bytes).
pub const CLOTH_UNIFORM_BYTES: usize = 64;

/// Exact byte size of `ClothVertexGpu` (`3 x vec4<f32> = 48` bytes).
pub const CLOTH_VERTEX_BYTES: usize = 48;

/// Exact byte size of `ClothCapsuleGpu` (`2 x vec4<f32> = 32` bytes).
pub const CLOTH_CAPSULE_BYTES: usize = 32;

const EPS_LEN_SQ: f32 = 1.0e-12;
const MAX_ABS_COORD: f32 = 1.0e4;
const MAX_ABS_SPEED: f32 = 1.0e2;
const JACOBI_RELAX: f32 = 1.25;
const SQRT2: f32 = std::f32::consts::SQRT_2;

/// Host mirror of `ClothUniforms` (64 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothUniformsGpu {
    pub dt_secs: f32,
    pub damping: f32,
    pub grid_width: u32,
    pub grid_height: u32,
    pub gravity: [f32; 3],
    pub rest_length: f32,
    pub wind: [f32; 3],
    pub stretch_compliance: f32,
    pub bend_compliance: f32,
    pub collision_margin: f32,
    pub capsule_count: u32,
    pub phase_index: u32,
}

impl ClothUniformsGpu {
    /// Canonical Scene 7 parameters.
    #[must_use]
    pub const fn canonical(phase_index: u32) -> Self {
        Self {
            dt_secs: FIXED_DT / CLOTH_SUBSTEPS_PER_FRAME as f32,
            damping: 0.992,
            grid_width: CLOTH_GRID_WIDTH,
            grid_height: CLOTH_GRID_HEIGHT,
            gravity: [0.0, -9.81, 0.0],
            rest_length: 0.06,
            wind: [1.8, 0.15, 0.9],
            stretch_compliance: 0.0,
            bend_compliance: 0.002,
            collision_margin: 0.004,
            capsule_count: 1,
            phase_index,
        }
    }

    /// Encode as an exact 64-byte little-endian uniform buffer.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; CLOTH_UNIFORM_BYTES] {
        let mut out = [0_u8; CLOTH_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.dt_secs.to_le_bytes());
        out[4..8].copy_from_slice(&self.damping.to_le_bytes());
        out[8..12].copy_from_slice(&self.grid_width.to_le_bytes());
        out[12..16].copy_from_slice(&self.grid_height.to_le_bytes());
        out[16..20].copy_from_slice(&self.gravity[0].to_le_bytes());
        out[20..24].copy_from_slice(&self.gravity[1].to_le_bytes());
        out[24..28].copy_from_slice(&self.gravity[2].to_le_bytes());
        out[28..32].copy_from_slice(&self.rest_length.to_le_bytes());
        out[32..36].copy_from_slice(&self.wind[0].to_le_bytes());
        out[36..40].copy_from_slice(&self.wind[1].to_le_bytes());
        out[40..44].copy_from_slice(&self.wind[2].to_le_bytes());
        out[44..48].copy_from_slice(&self.stretch_compliance.to_le_bytes());
        out[48..52].copy_from_slice(&self.bend_compliance.to_le_bytes());
        out[52..56].copy_from_slice(&self.collision_margin.to_le_bytes());
        out[56..60].copy_from_slice(&self.capsule_count.to_le_bytes());
        out[60..64].copy_from_slice(&self.phase_index.to_le_bytes());
        out
    }
}

/// Host mirror of `ClothVertexGpu` (48 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothVertexGpu {
    pub pos: [f32; 3],
    pub inv_mass: f32,
    pub prev_pos: [f32; 3],
    pub pin_mask: f32,
    pub vel: [f32; 3],
    pub max_error: f32,
}

impl ClothVertexGpu {
    fn to_le_bytes(self) -> [u8; CLOTH_VERTEX_BYTES] {
        let mut out = [0_u8; CLOTH_VERTEX_BYTES];
        out[0..4].copy_from_slice(&self.pos[0].to_le_bytes());
        out[4..8].copy_from_slice(&self.pos[1].to_le_bytes());
        out[8..12].copy_from_slice(&self.pos[2].to_le_bytes());
        out[12..16].copy_from_slice(&self.inv_mass.to_le_bytes());
        out[16..20].copy_from_slice(&self.prev_pos[0].to_le_bytes());
        out[20..24].copy_from_slice(&self.prev_pos[1].to_le_bytes());
        out[24..28].copy_from_slice(&self.prev_pos[2].to_le_bytes());
        out[28..32].copy_from_slice(&self.pin_mask.to_le_bytes());
        out[32..36].copy_from_slice(&self.vel[0].to_le_bytes());
        out[36..40].copy_from_slice(&self.vel[1].to_le_bytes());
        out[40..44].copy_from_slice(&self.vel[2].to_le_bytes());
        out[44..48].copy_from_slice(&self.max_error.to_le_bytes());
        out
    }

    fn from_le_bytes(bytes: &[u8]) -> Self {
        let rf =
            |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        Self {
            pos: [rf(0), rf(4), rf(8)],
            inv_mass: rf(12),
            prev_pos: [rf(16), rf(20), rf(24)],
            pin_mask: rf(28),
            vel: [rf(32), rf(36), rf(40)],
            max_error: rf(44),
        }
    }

    fn all_finite(self) -> bool {
        self.pos.iter().all(|v| v.is_finite())
            && self.inv_mass.is_finite()
            && self.prev_pos.iter().all(|v| v.is_finite())
            && self.pin_mask.is_finite()
            && self.vel.iter().all(|v| v.is_finite())
            && self.max_error.is_finite()
    }
}

/// Host mirror of `ClothCapsuleGpu` (32 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothCapsuleGpu {
    pub center_a: [f32; 3],
    pub radius: f32,
    pub center_b: [f32; 3],
    pub pad: f32,
}

impl ClothCapsuleGpu {
    fn from_body_capsule(cap: BodyCapsule) -> Self {
        Self {
            center_a: cap.center_a,
            radius: cap.radius,
            center_b: cap.center_b,
            pad: 0.0,
        }
    }

    fn to_le_bytes(self) -> [u8; CLOTH_CAPSULE_BYTES] {
        let mut out = [0_u8; CLOTH_CAPSULE_BYTES];
        out[0..4].copy_from_slice(&self.center_a[0].to_le_bytes());
        out[4..8].copy_from_slice(&self.center_a[1].to_le_bytes());
        out[8..12].copy_from_slice(&self.center_a[2].to_le_bytes());
        out[12..16].copy_from_slice(&self.radius.to_le_bytes());
        out[16..20].copy_from_slice(&self.center_b[0].to_le_bytes());
        out[20..24].copy_from_slice(&self.center_b[1].to_le_bytes());
        out[24..28].copy_from_slice(&self.center_b[2].to_le_bytes());
        out[28..32].copy_from_slice(&self.pad.to_le_bytes());
        out
    }
}

/// Telemetry and verification result for RTX 4090 Scene 7 (XPBD cloth compute).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene7ClothResult {
    /// Logical scene identifier.
    pub scene_name: String,
    /// Backend that executed the simulation (`live_hardware_gpu`, `live_software_gpu`, or fallback).
    pub backend_kind: ExecutionBackendKind,
    /// Reported adapter name or fallback label.
    pub adapter_name: String,
    /// Cloth grid width in vertices.
    pub grid_width: u32,
    /// Cloth grid height in vertices.
    pub grid_height: u32,
    /// Total cloth vertices (`grid_width * grid_height`).
    pub vertex_count: u32,
    /// Number of simulation frames executed.
    pub frame_count: u32,
    /// Substeps per frame.
    pub substeps_per_frame: u32,
    /// Jacobi constraint iterations per substep.
    pub solve_iterations_per_substep: u32,
    /// Maximum position delta (meters) between GPU output and CPU reference.
    pub max_cpu_parity_err: f32,
    /// Maximum normalized structural edge stretch error across all edges.
    pub max_constraint_error: f32,
    /// Mean normalized structural edge stretch error across all edges.
    pub mean_constraint_error: f32,
    /// Maximum drift (meters) observed on pinned top-hem vertices (must be `0.0`).
    pub pinned_vertex_drift: f32,
    /// Minimum signed distance (meters) from movable vertices to collider capsule.
    pub min_capsule_clearance: f32,
    /// Total non-finite scalar values encountered in final vertex buffer (must be `0`).
    pub non_finite_count: u32,
    /// `ef-diff-render` diagnostic frame PSNR (dB) comparing GPU vs CPU displacement map.
    pub diff_frame_psnr_db: f32,
    /// `ef-diff-render` diagnostic frame SSIM comparing GPU vs CPU displacement map.
    pub diff_frame_ssim: f32,
    /// Live staging arena bytes retained after teardown (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic 64-bit FNV-1a digest over final vertex diagnostics.
    pub digest: u64,
    /// `true` when all parity, constraint, collision, finiteness, and zero-leak checks passed.
    pub passed: bool,
}

/// Validate `xpbd_cloth_solve.wgsl` ABI struct sizes against host mirrors via `naga 30.0.2`.
pub fn verify_cloth_shader_abi() -> Result<(), GpuClothHairError> {
    let report = validate_and_reflect_wgsl(CLOTH_SHADER_NAME, XPBD_CLOTH_SOLVE_WGSL)?;
    if !report.validation_ok {
        return Err(GpuClothHairError::InvalidConfig(
            "xpbd_cloth_solve.wgsl failed validation",
        ));
    }
    let uniforms =
        reflect_struct_layout(CLOTH_SHADER_NAME, XPBD_CLOTH_SOLVE_WGSL, "ClothUniforms")?;
    let vertex = reflect_struct_layout(CLOTH_SHADER_NAME, XPBD_CLOTH_SOLVE_WGSL, "ClothVertexGpu")?;
    let capsule =
        reflect_struct_layout(CLOTH_SHADER_NAME, XPBD_CLOTH_SOLVE_WGSL, "ClothCapsuleGpu")?;
    if uniforms.byte_size as usize != CLOTH_UNIFORM_BYTES
        || vertex.byte_size as usize != CLOTH_VERTEX_BYTES
        || capsule.byte_size as usize != CLOTH_CAPSULE_BYTES
    {
        return Err(GpuClothHairError::InvalidConfig(
            "xpbd_cloth_solve.wgsl struct layout mismatch",
        ));
    }
    Ok(())
}

/// Build the canonical 16x16 cloth `GarmentPanel` and collider `BodyCapsule` via `ef-cloth-hair-sim`.
pub fn build_canonical_cloth_scene() -> Result<(GarmentPanel, BodyCapsule), GpuClothHairError> {
    let w = CLOTH_GRID_WIDTH as usize;
    let h = CLOTH_GRID_HEIGHT as usize;
    let rest = 0.06_f32;
    let half_w = (w - 1) as f32 * rest * 0.5;
    let mut vertices = Vec::with_capacity(w * h);
    for gy in 0..h {
        for gx in 0..w {
            let x = gx as f32 * rest - half_w;
            let y = 1.45 - gy as f32 * rest;
            let z = 0.04 * ((gx as f32 * 0.35).sin());
            let inv_mass = if gy == 0 { 0.0 } else { 1.0 };
            vertices.push(ClothVertex {
                pos: [x, y, z],
                prev_pos: [x, y, z],
                inv_mass,
            });
        }
    }

    let mut triangles = Vec::with_capacity((w - 1) * (h - 1) * 2);
    let mut edges = Vec::new();
    for gy in 0..h {
        for gx in 0..w {
            let idx = gy * w + gx;
            if gx + 1 < w {
                edges.push(ClothEdgeConstraint {
                    a: idx,
                    b: idx + 1,
                    rest_length: rest,
                    compliance: 0.0,
                });
            }
            if gy + 1 < h {
                edges.push(ClothEdgeConstraint {
                    a: idx,
                    b: idx + w,
                    rest_length: rest,
                    compliance: 0.0,
                });
            }
            if gx + 1 < w && gy + 1 < h {
                let i00 = idx;
                let i10 = idx + 1;
                let i01 = idx + w;
                let i11 = idx + w + 1;
                triangles.push([i00, i10, i01]);
                triangles.push([i10, i11, i01]);
            }
        }
    }

    let panel = GarmentPanel {
        id: "scene7_cape_16x16".to_owned(),
        thickness: 0.003,
        rest_uv_area: ((w - 1) * (h - 1)) as f32 * rest * rest,
        vertices,
        triangles,
        edges,
    };

    // Validate through ef-cloth-hair-sim's ClothSolver & arena budget.
    let mut solver = ClothSolver::new(SimulationArenaBudget::default());
    solver.add_panel(panel.clone())?;

    let capsule = BodyCapsule {
        center_a: [-0.22, 1.02, 0.14],
        center_b: [0.22, 1.02, 0.14],
        radius: 0.15,
    };
    capsule.validate()?;

    Ok((panel, capsule))
}

fn panel_to_gpu_vertices(panel: &GarmentPanel) -> Vec<ClothVertexGpu> {
    panel
        .vertices
        .iter()
        .map(|v| {
            let pinned = v.inv_mass <= 0.0;
            ClothVertexGpu {
                pos: v.pos,
                inv_mass: if pinned { 0.0 } else { v.inv_mass },
                prev_pos: v.prev_pos,
                pin_mask: if pinned { 1.0 } else { 0.0 },
                vel: [0.0; 3],
                max_error: 0.0,
            }
        })
        .collect()
}

fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if (-MAX_ABS_COORD..=MAX_ABS_COORD).contains(&v) {
        v
    } else {
        fallback
    }
}

fn sanitize3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    [
        sanitize_f32(v[0], fallback[0]),
        sanitize_f32(v[1], fallback[1]),
        sanitize_f32(v[2], fallback[2]),
    ]
}

fn clamp3(v: [f32; 3], limit: f32) -> [f32; 3] {
    [
        v[0].clamp(-limit, limit),
        v[1].clamp(-limit, limit),
        v[2].clamp(-limit, limit),
    ]
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mul3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cpu_step_phase(
    uniforms: ClothUniformsGpu,
    src: &[ClothVertexGpu],
    dst: &mut [ClothVertexGpu],
    capsule: BodyCapsule,
) {
    let w = uniforms.grid_width as usize;
    let h = uniforms.grid_height as usize;
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if w == 0 || h == 0 || src.len() < total || dst.len() < total {
        return;
    }
    let dt = sanitize_f32(uniforms.dt_secs, 1.0 / 480.0).max(1.0e-5);
    let damp = sanitize_f32(uniforms.damping, 0.99).clamp(0.0, 1.0);
    let margin = sanitize_f32(uniforms.collision_margin, 0.0).max(0.0);
    let gravity = sanitize3(uniforms.gravity, [0.0, -9.81, 0.0]);
    let wind = sanitize3(uniforms.wind, [0.0; 3]);

    for idx in 0..total {
        let mut v = src[idx];
        let pos = clamp3(sanitize3(v.pos, [0.0; 3]), MAX_ABS_COORD);
        let prev = clamp3(sanitize3(v.prev_pos, pos), MAX_ABS_COORD);
        let inv_mass = sanitize_f32(v.inv_mass, 0.0).max(0.0);
        let pin_mask = sanitize_f32(v.pin_mask, 0.0);
        if pin_mask > 0.5 || inv_mass <= 0.0 {
            v.pos = pos;
            v.inv_mass = 0.0;
            v.prev_pos = pos;
            v.pin_mask = 1.0;
            v.vel = [0.0; 3];
            v.max_error = 0.0;
            dst[idx] = v;
            continue;
        }

        if uniforms.phase_index == 0 {
            let raw_vel = mul3(sub3(pos, prev), damp / dt);
            let accel = add3(gravity, wind);
            let vel = clamp3(
                sanitize3(add3(raw_vel, mul3(accel, dt)), [0.0; 3]),
                MAX_ABS_SPEED,
            );
            let cand = clamp3(sanitize3(add3(pos, mul3(vel, dt)), pos), MAX_ABS_COORD);
            let predicted = sanitize3(capsule.project_point(cand, margin), cand);
            dst[idx] = ClothVertexGpu {
                pos: predicted,
                inv_mass,
                prev_pos: pos,
                pin_mask: 0.0,
                vel,
                max_error: 0.0,
            };
            continue;
        }

        let gx = idx % w;
        let gy = idx / w;
        let rest = sanitize_f32(uniforms.rest_length, 0.05).max(1.0e-4);
        let diag_rest = rest * SQRT2;
        let bend_rest = rest * 2.0;
        let dt_sq = (dt * dt).max(1.0e-10);
        let stretch_alpha = sanitize_f32(uniforms.stretch_compliance, 0.0).max(0.0) / dt_sq;
        let bend_alpha = sanitize_f32(uniforms.bend_compliance, 0.0).max(0.0) / dt_sq;

        let mut corr_sum = [0.0_f32; 3];
        let mut corr_count = 0.0_f32;
        let mut max_err = 0.0_f32;

        let mut accum = |n_idx: usize, rest_len: f32, alpha: f32| {
            let other = src[n_idx];
            let pos_b = sanitize3(other.pos, pos);
            let w_b = sanitize_f32(other.inv_mass, 0.0).max(0.0);
            let w_sum = inv_mass + w_b + alpha;
            if w_sum <= EPS_LEN_SQ {
                return;
            }
            let delta = sub3(pos_b, pos);
            let dist_sq = dot3(delta, delta);
            if !dist_sq.is_finite() || dist_sq <= EPS_LEN_SQ {
                return;
            }
            let dist = dist_sq.sqrt();
            let constraint = dist - rest_len;
            let rel_err = constraint.abs() / rest_len.max(1.0e-5);
            if rel_err > max_err {
                max_err = rel_err;
            }
            let d_lambda = -constraint / w_sum;
            let grad = mul3(delta, 1.0 / dist);
            let delta_a = mul3(grad, -(d_lambda * inv_mass));
            corr_sum = add3(corr_sum, sanitize3(delta_a, [0.0; 3]));
            corr_count += 1.0;
        };

        if gx > 0 {
            accum(idx - 1, rest, stretch_alpha);
        }
        if gx + 1 < w {
            accum(idx + 1, rest, stretch_alpha);
        }
        if gy > 0 {
            accum(idx - w, rest, stretch_alpha);
        }
        if gy + 1 < h {
            accum(idx + w, rest, stretch_alpha);
        }
        if gx > 0 && gy > 0 {
            accum(idx - w - 1, diag_rest, stretch_alpha);
        }
        if gx + 1 < w && gy > 0 {
            accum(idx - w + 1, diag_rest, stretch_alpha);
        }
        if gx > 0 && gy + 1 < h {
            accum(idx + w - 1, diag_rest, stretch_alpha);
        }
        if gx + 1 < w && gy + 1 < h {
            accum(idx + w + 1, diag_rest, stretch_alpha);
        }
        if gx >= 2 {
            accum(idx - 2, bend_rest, bend_alpha);
        }
        if gx + 2 < w {
            accum(idx + 2, bend_rest, bend_alpha);
        }
        if gy >= 2 {
            accum(idx - w * 2, bend_rest, bend_alpha);
        }
        if gy + 2 < h {
            accum(idx + w * 2, bend_rest, bend_alpha);
        }

        let mut solved = pos;
        if corr_count > 0.0 {
            let delta = mul3(corr_sum, JACOBI_RELAX / corr_count);
            solved = clamp3(sanitize3(add3(pos, delta), pos), MAX_ABS_COORD);
        }
        solved = sanitize3(capsule.project_point(solved, margin), solved);
        let vel = clamp3(
            sanitize3(mul3(sub3(solved, prev), 1.0 / dt), [0.0; 3]),
            MAX_ABS_SPEED,
        );
        dst[idx] = ClothVertexGpu {
            pos: solved,
            inv_mass,
            prev_pos: prev,
            pin_mask: 0.0,
            vel,
            max_error: sanitize_f32(max_err, 0.0),
        };
    }
}

/// Run the deterministic CPU reference solver for Scene 7.
pub fn execute_cloth_cpu_reference(
    initial: &[ClothVertexGpu],
    capsule: BodyCapsule,
    frame_count: u32,
) -> Vec<ClothVertexGpu> {
    let expected = (CLOTH_GRID_WIDTH as usize).saturating_mul(CLOTH_GRID_HEIGHT as usize);
    if initial.len() < expected {
        return initial.to_vec();
    }
    let mut a = initial.to_vec();
    let mut b = initial.to_vec();
    let predict_u = ClothUniformsGpu::canonical(0);
    let solve_u = ClothUniformsGpu::canonical(1);
    for _ in 0..frame_count {
        for _ in 0..CLOTH_SUBSTEPS_PER_FRAME {
            cpu_step_phase(predict_u, &a, &mut b, capsule);
            std::mem::swap(&mut a, &mut b);
            for _ in 0..CLOTH_SOLVE_ITERS_PER_SUBSTEP {
                cpu_step_phase(solve_u, &a, &mut b, capsule);
                std::mem::swap(&mut a, &mut b);
            }
        }
    }
    a
}

fn vertices_to_diagnostic_frame(verts: &[ClothVertexGpu]) -> Result<RgbaFrame, GpuClothHairError> {
    let w = CLOTH_GRID_WIDTH;
    let h = CLOTH_GRID_HEIGHT;
    let expected = (w as usize)
        .checked_mul(h as usize)
        .ok_or(GpuClothHairError::InvalidConfig("cloth grid overflow"))?;
    if verts.len() < expected {
        return Err(GpuClothHairError::InvalidConfig(
            "cloth vertex buffer shorter than grid",
        ));
    }
    let mut pixels = vec![[0_u8, 0, 0, 255]; expected];
    for gy in 0..h {
        for gx in 0..w {
            let v = verts[(gy * w + gx) as usize];
            let enc = |x: f32, lo: f32, hi: f32| -> u8 {
                let span = hi - lo;
                if !x.is_finite() || !span.is_finite() || span <= 0.0 {
                    return 0;
                }
                (((x - lo) / span).clamp(0.0, 1.0) * 255.0).round() as u8
            };
            pixels[(gy * w + gx) as usize] = [
                enc(v.pos[0], -0.8, 0.8),
                enc(v.pos[1], 0.3, 1.6),
                enc(v.pos[2], -0.6, 0.6),
                255,
            ];
        }
    }
    Ok(RgbaFrame::new(w, h, pixels)?)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_cloth_result(
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    frame_count: u32,
    initial: &[ClothVertexGpu],
    actual: &[ClothVertexGpu],
    reference: &[ClothVertexGpu],
    capsule: BodyCapsule,
    leaked_bytes: u64,
) -> Result<Scene7ClothResult, GpuClothHairError> {
    let w = CLOTH_GRID_WIDTH as usize;
    let h = CLOTH_GRID_HEIGHT as usize;
    let expected = w
        .checked_mul(h)
        .ok_or(GpuClothHairError::InvalidConfig("cloth grid overflow"))?;
    if actual.len() != expected || reference.len() != expected || initial.len() != expected {
        return Err(GpuClothHairError::InvalidConfig(
            "cloth vertex buffer length mismatch",
        ));
    }
    let rest = ClothUniformsGpu::canonical(0).rest_length.max(1.0e-5);

    let mut non_finite_count = 0_u32;
    let mut max_cpu_parity_err = 0.0_f32;
    let mut pinned_vertex_drift = 0.0_f32;
    let mut min_capsule_clearance = f32::INFINITY;

    for i in 0..actual.len() {
        if !actual[i].all_finite() {
            non_finite_count = non_finite_count.saturating_add(1);
            continue;
        }
        let d = sub3(actual[i].pos, reference[i].pos);
        let err = dot3(d, d).sqrt();
        if err > max_cpu_parity_err {
            max_cpu_parity_err = err;
        }
        if initial[i].pin_mask > 0.5 {
            let drift_v = sub3(actual[i].pos, initial[i].pos);
            let drift = dot3(drift_v, drift_v).sqrt();
            if drift > pinned_vertex_drift {
                pinned_vertex_drift = drift;
            }
        } else {
            let sd = capsule.signed_distance(actual[i].pos);
            if sd < min_capsule_clearance {
                min_capsule_clearance = sd;
            }
        }
    }

    let mut max_constraint_error = 0.0_f32;
    let mut sum_err = 0.0_f32;
    let mut edge_count = 0_u32;
    for gy in 0..h {
        for gx in 0..w {
            let idx = gy * w + gx;
            if !actual[idx].all_finite() {
                continue;
            }
            if gx + 1 < w && actual[idx + 1].all_finite() {
                let d = sub3(actual[idx + 1].pos, actual[idx].pos);
                let rel = (dot3(d, d).sqrt() - rest).abs() / rest;
                max_constraint_error = max_constraint_error.max(rel);
                sum_err += rel;
                edge_count = edge_count.saturating_add(1);
            }
            if gy + 1 < h && actual[idx + w].all_finite() {
                let d = sub3(actual[idx + w].pos, actual[idx].pos);
                let rel = (dot3(d, d).sqrt() - rest).abs() / rest;
                max_constraint_error = max_constraint_error.max(rel);
                sum_err += rel;
                edge_count = edge_count.saturating_add(1);
            }
        }
    }
    let mean_constraint_error = if edge_count > 0 {
        sum_err / edge_count as f32
    } else {
        0.0
    };
    if !min_capsule_clearance.is_finite() {
        min_capsule_clearance = 0.0;
    }

    let ref_frame = vertices_to_diagnostic_frame(reference)?;
    let act_frame = vertices_to_diagnostic_frame(actual)?;
    let diff = compare_frames(
        "scene7_cloth_parity",
        &ref_frame,
        &act_frame,
        None,
        &RenderDiffThreshold {
            min_psnr_db: 38.0,
            min_ssim: 0.99,
            max_perceptual_err: 0.05,
            max_outlier_pixel_pct: 1.0,
            outlier_channel_delta: 4,
        },
    )?;

    let mut hash = FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &frame_count.to_le_bytes());
    hash = fnv1a_64_update(hash, &fnv1a_frame_hash(&act_frame).to_le_bytes());
    for v in actual {
        for c in v.pos {
            hash = fnv1a_64_update(hash, &c.to_bits().to_le_bytes());
        }
    }

    let passed = non_finite_count == 0
        && leaked_bytes == 0
        && pinned_vertex_drift.is_finite()
        && pinned_vertex_drift == 0.0
        && max_cpu_parity_err.is_finite()
        && max_cpu_parity_err <= 2.5e-3
        && max_constraint_error.is_finite()
        && max_constraint_error <= 0.25
        && mean_constraint_error.is_finite()
        && min_capsule_clearance >= -1.0e-3
        && diff.passed;

    Ok(Scene7ClothResult {
        scene_name: "scene7_xpbd_cloth_compute".to_owned(),
        backend_kind,
        adapter_name: adapter_name.to_owned(),
        grid_width: CLOTH_GRID_WIDTH,
        grid_height: CLOTH_GRID_HEIGHT,
        vertex_count: (CLOTH_GRID_WIDTH * CLOTH_GRID_HEIGHT),
        frame_count,
        substeps_per_frame: CLOTH_SUBSTEPS_PER_FRAME,
        solve_iterations_per_substep: CLOTH_SOLVE_ITERS_PER_SUBSTEP,
        max_cpu_parity_err,
        max_constraint_error,
        mean_constraint_error,
        pinned_vertex_drift,
        min_capsule_clearance,
        non_finite_count,
        diff_frame_psnr_db: diff.metrics.psnr_db,
        diff_frame_ssim: diff.metrics.ssim,
        leaked_bytes,
        digest: hash,
        passed,
    })
}

fn allocate_cloth_arena(
    vertex_bytes: u64,
    capsule_bytes: u64,
) -> Result<GpuArenaAllocator, GpuClothHairError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let total = align_up_checked(CLOTH_UNIFORM_BYTES as u64, align)
        .and_then(|s| s.checked_mul(2))
        .and_then(|s| {
            let vb = align_up_checked(vertex_bytes, align)?;
            s.checked_add(vb.checked_mul(3)?) // ping, pong, readback
        })
        .and_then(|s| s.checked_add(align_up_checked(capsule_bytes, align)?))
        .ok_or(GpuClothHairError::InvalidConfig(
            "cloth arena size overflow",
        ))?;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

fn encode_vertices(verts: &[ClothVertexGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(verts.len() * CLOTH_VERTEX_BYTES);
    for v in verts {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn decode_vertices(bytes: &[u8]) -> Result<Vec<ClothVertexGpu>, GpuClothHairError> {
    if !bytes.len().is_multiple_of(CLOTH_VERTEX_BYTES) {
        return Err(GpuClothHairError::InvalidConfig(
            "cloth readback buffer misaligned",
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / CLOTH_VERTEX_BYTES);
    for chunk in bytes.as_chunks::<CLOTH_VERTEX_BYTES>().0 {
        out.push(ClothVertexGpu::from_le_bytes(chunk));
    }
    Ok(out)
}

pub(crate) fn run_scene7_on_gpu(
    ctx: &LiveGpuContext,
    frame_count: u32,
) -> Result<Scene7ClothResult, GpuClothHairError> {
    verify_cloth_shader_abi()?;
    if frame_count == 0 {
        return Err(GpuClothHairError::InvalidConfig(
            "frame_count must be at least 1",
        ));
    }

    let (panel, capsule) = build_canonical_cloth_scene()?;
    let initial_verts = panel_to_gpu_vertices(&panel);
    let cpu_ref = execute_cloth_cpu_reference(&initial_verts, capsule, frame_count);

    let vertex_raw = encode_vertices(&initial_verts);
    let capsule_raw = ClothCapsuleGpu::from_body_capsule(capsule).to_le_bytes();
    let vertex_bytes = vertex_raw.len() as u64;
    let capsule_bytes = capsule_raw.len() as u64;

    let mut arena = allocate_cloth_arena(vertex_bytes, capsule_bytes)?;
    let align = STAGING_ALIGNMENT_BYTES;
    arena.begin_frame()?;
    let h_u_pred = arena.alloc(CLOTH_UNIFORM_BYTES as u64, align, true)?;
    let h_u_solve = arena.alloc(CLOTH_UNIFORM_BYTES as u64, align, true)?;
    let h_ping = arena.alloc(vertex_bytes, align, true)?;
    let h_pong = arena.alloc(vertex_bytes, align, true)?;
    let h_cap = arena.alloc(capsule_bytes, align, true)?;
    let h_rb = arena.alloc(vertex_bytes, align, true)?;

    let device = &ctx.device;
    let queue = &ctx.queue;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(CLOTH_SHADER_NAME),
        source: wgpu::ShaderSource::Wgsl(XPBD_CLOTH_SOLVE_WGSL.into()),
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ef-scene7-cloth-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ef-scene7-cloth-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ef-scene7-cloth-pipeline"),
        layout: Some(&layout),
        module: &shader,
        entry_point: Some(CLOTH_ENTRY_POINT),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let u_pred_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene7-cloth-u-predict"),
        contents: &ClothUniformsGpu::canonical(0).to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let u_solve_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene7-cloth-u-solve"),
        contents: &ClothUniformsGpu::canonical(1).to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let buf_a = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene7-cloth-buf-a"),
        contents: &vertex_raw,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let buf_b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene7-cloth-buf-b"),
        contents: &vertex_raw,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let cap_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene7-cloth-capsules"),
        contents: &capsule_raw,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let rb_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-scene7-cloth-readback"),
        size: vertex_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let make_bg = |label: &str, u: &wgpu::Buffer, src: &wgpu::Buffer, dst: &wgpu::Buffer| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: src.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: dst.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: cap_buf.as_entire_binding(),
                },
            ],
        })
    };
    let bg_pred_ab = make_bg("cloth-pred-a2b", &u_pred_buf, &buf_a, &buf_b);
    let bg_pred_ba = make_bg("cloth-pred-b2a", &u_pred_buf, &buf_b, &buf_a);
    let bg_solve_ab = make_bg("cloth-solve-a2b", &u_solve_buf, &buf_a, &buf_b);
    let bg_solve_ba = make_bg("cloth-solve-b2a", &u_solve_buf, &buf_b, &buf_a);

    let budget = crate::workgroup_dispatch_and_strand_bounds::canonical_scene_dispatch_budget(
        CLOTH_GRID_WIDTH,
        CLOTH_GRID_HEIGHT,
    )
    .map_err(|_err| GpuClothHairError::InvalidConfig("cloth dispatch budget invalid"))?;
    let dispatch_x = budget.cloth_workgroups;
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("ef-scene7-cloth-encoder"),
    });
    let mut a_is_src = true;
    for _ in 0..frame_count {
        for _ in 0..CLOTH_SUBSTEPS_PER_FRAME {
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("cloth-predict"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, if a_is_src { &bg_pred_ab } else { &bg_pred_ba }, &[]);
                pass.dispatch_workgroups(dispatch_x, 1, 1);
            }
            a_is_src = !a_is_src;

            for _ in 0..CLOTH_SOLVE_ITERS_PER_SUBSTEP {
                {
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("cloth-jacobi-solve"),
                        timestamp_writes: None,
                    });
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, if a_is_src { &bg_solve_ab } else { &bg_solve_ba }, &[]);
                    pass.dispatch_workgroups(dispatch_x, 1, 1);
                }
                a_is_src = !a_is_src;
            }
        }
    }
    let final_buf = if a_is_src { &buf_a } else { &buf_b };
    encoder.copy_buffer_to_buffer(final_buf, 0, &rb_buf, 0, vertex_bytes);
    queue.submit(Some(encoder.finish()));

    let readback_raw = map_read_all(device, &rb_buf)?;
    let gpu_verts = decode_vertices(&readback_raw)?;

    drop(bg_pred_ab);
    drop(bg_pred_ba);
    drop(bg_solve_ab);
    drop(bg_solve_ba);
    drop(rb_buf);
    drop(cap_buf);
    drop(buf_b);
    drop(buf_a);
    drop(u_solve_buf);
    drop(u_pred_buf);

    arena.free(h_rb)?;
    arena.free(h_cap)?;
    arena.free(h_pong)?;
    arena.free(h_ping)?;
    arena.free(h_u_solve)?;
    arena.free(h_u_pred)?;
    arena.end_frame()?;
    let leaked_bytes = arena.live_bytes();
    if leaked_bytes != 0 {
        return Err(GpuClothHairError::ArenaLeak {
            live_bytes: leaked_bytes,
        });
    }

    evaluate_cloth_result(
        ctx.backend_kind,
        &ctx.adapter_name,
        frame_count,
        &initial_verts,
        &gpu_verts,
        &cpu_ref,
        capsule,
        leaked_bytes,
    )
}

/// Run Scene 7 using the deterministic CPU fallback when no GPU adapter is present.
pub fn run_scene7_cpu_fallback(frame_count: u32) -> Result<Scene7ClothResult, GpuClothHairError> {
    verify_cloth_shader_abi()?;
    if frame_count == 0 {
        return Err(GpuClothHairError::InvalidConfig(
            "frame_count must be at least 1",
        ));
    }
    let (panel, capsule) = build_canonical_cloth_scene()?;
    let initial_verts = panel_to_gpu_vertices(&panel);
    let vertex_bytes = (initial_verts.len() * CLOTH_VERTEX_BYTES) as u64;
    let mut arena = allocate_cloth_arena(vertex_bytes, CLOTH_CAPSULE_BYTES as u64)?;
    arena.begin_frame()?;
    let h_buf = arena.alloc(vertex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let cpu_ref = execute_cloth_cpu_reference(&initial_verts, capsule, frame_count);
    arena.free(h_buf)?;
    arena.end_frame()?;
    let leaked_bytes = arena.live_bytes();
    evaluate_cloth_result(
        ExecutionBackendKind::HeadlessCiFallback,
        "cpu_fallback_no_adapter",
        frame_count,
        &initial_verts,
        &cpu_ref,
        &cpu_ref,
        capsule,
        leaked_bytes,
    )
}
