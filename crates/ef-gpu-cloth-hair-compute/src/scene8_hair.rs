//! RTX 4090 Scene 8: Live `wgpu 30.0.2` LSS hair strand dynamics (`lss_hair_strand_step.wgsl`).
//!
//! Dispatches 32 hair strands x 8 nodes across 30 frames with Verlet/XPBD root-to-tip
//! follow-the-leader length projection, scalp capsule collision, specular tangent update,
//! CPU parity verification, zero NaN/Inf values, and zero leaked bytes via `ef-gpu-arena-verifier`.

use ef_cloth_hair_sim::{
    BodyCapsule, FIXED_DT, HairNode, HairSolver, HairStrand, HairSupportZone, SimulationArenaBudget,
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

/// Embedded WGSL source for `lss_hair_strand_step.wgsl` from `ef-shader-lab`.
pub const LSS_HAIR_STRAND_STEP_WGSL: &str =
    include_str!("../../ef-shader-lab/assets/shaders/lss_hair_strand_step.wgsl");

/// Canonical shader filename identifier.
pub const HAIR_SHADER_NAME: &str = "lss_hair_strand_step.wgsl";

/// Compute entry point in `lss_hair_strand_step.wgsl`.
pub const HAIR_ENTRY_POINT: &str = "cs_lss_hair_strand_step";

/// Workgroup size declared by `lss_hair_strand_step.wgsl`.
pub const HAIR_WORKGROUP_SIZE: u32 = 64;

/// Canonical hair strand count for Scene 8.
pub const HAIR_STRAND_COUNT: u32 = 32;

/// Canonical node count per strand for Scene 8.
pub const HAIR_NODES_PER_STRAND: u32 = 8;

/// Canonical simulation frame count for Scene 8.
pub const SCENE8_FRAME_COUNT: u32 = 30;

/// Substeps executed per frame in Scene 8.
pub const HAIR_SUBSTEPS_PER_FRAME: u32 = 2;

/// Exact byte size of `HairUniforms` (`16 x 4 = 64` bytes).
pub const HAIR_UNIFORM_BYTES: usize = 64;

/// Exact byte size of `HairNodeGpu` (`3 x vec4<f32> = 48` bytes).
pub const HAIR_NODE_BYTES: usize = 48;

/// Exact byte size of `ScalpCapsuleGpu` (`2 x vec4<f32> = 32` bytes).
pub const SCALP_CAPSULE_BYTES: usize = 32;

const EPS_LEN_SQ: f32 = 1.0e-12;
const MAX_ABS_COORD: f32 = 1.0e4;

/// Host mirror of `HairUniforms` (64 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HairUniformsGpu {
    pub dt_secs: f32,
    pub damping: f32,
    pub strand_count: u32,
    pub nodes_per_strand: u32,
    pub gravity: [f32; 3],
    pub segment_length: f32,
    pub wind: [f32; 3],
    pub stretch_compliance: f32,
    pub collision_margin: f32,
    pub capsule_count: u32,
    pub root_radius: f32,
    pub tip_radius: f32,
}

impl HairUniformsGpu {
    /// Canonical Scene 8 parameters.
    #[must_use]
    pub const fn canonical() -> Self {
        Self {
            dt_secs: FIXED_DT / HAIR_SUBSTEPS_PER_FRAME as f32,
            damping: 0.985,
            strand_count: HAIR_STRAND_COUNT,
            nodes_per_strand: HAIR_NODES_PER_STRAND,
            gravity: [0.0, -9.81, 0.0],
            segment_length: 0.035,
            wind: [1.4, 0.1, 0.65],
            stretch_compliance: 0.0,
            collision_margin: 0.002,
            capsule_count: 1,
            root_radius: 0.004,
            tip_radius: 0.001,
        }
    }

    /// Encode as an exact 64-byte little-endian uniform buffer.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; HAIR_UNIFORM_BYTES] {
        let mut out = [0_u8; HAIR_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.dt_secs.to_le_bytes());
        out[4..8].copy_from_slice(&self.damping.to_le_bytes());
        out[8..12].copy_from_slice(&self.strand_count.to_le_bytes());
        out[12..16].copy_from_slice(&self.nodes_per_strand.to_le_bytes());
        out[16..20].copy_from_slice(&self.gravity[0].to_le_bytes());
        out[20..24].copy_from_slice(&self.gravity[1].to_le_bytes());
        out[24..28].copy_from_slice(&self.gravity[2].to_le_bytes());
        out[28..32].copy_from_slice(&self.segment_length.to_le_bytes());
        out[32..36].copy_from_slice(&self.wind[0].to_le_bytes());
        out[36..40].copy_from_slice(&self.wind[1].to_le_bytes());
        out[40..44].copy_from_slice(&self.wind[2].to_le_bytes());
        out[44..48].copy_from_slice(&self.stretch_compliance.to_le_bytes());
        out[48..52].copy_from_slice(&self.collision_margin.to_le_bytes());
        out[52..56].copy_from_slice(&self.capsule_count.to_le_bytes());
        out[56..60].copy_from_slice(&self.root_radius.to_le_bytes());
        out[60..64].copy_from_slice(&self.tip_radius.to_le_bytes());
        out
    }
}

/// Host mirror of `HairNodeGpu` (48 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HairNodeGpu {
    pub pos: [f32; 3],
    pub inv_mass: f32,
    pub prev_pos: [f32; 3],
    pub radius: f32,
    pub tangent: [f32; 3],
    pub length_error: f32,
}

impl HairNodeGpu {
    fn to_le_bytes(self) -> [u8; HAIR_NODE_BYTES] {
        let mut out = [0_u8; HAIR_NODE_BYTES];
        out[0..4].copy_from_slice(&self.pos[0].to_le_bytes());
        out[4..8].copy_from_slice(&self.pos[1].to_le_bytes());
        out[8..12].copy_from_slice(&self.pos[2].to_le_bytes());
        out[12..16].copy_from_slice(&self.inv_mass.to_le_bytes());
        out[16..20].copy_from_slice(&self.prev_pos[0].to_le_bytes());
        out[20..24].copy_from_slice(&self.prev_pos[1].to_le_bytes());
        out[24..28].copy_from_slice(&self.prev_pos[2].to_le_bytes());
        out[28..32].copy_from_slice(&self.radius.to_le_bytes());
        out[32..36].copy_from_slice(&self.tangent[0].to_le_bytes());
        out[36..40].copy_from_slice(&self.tangent[1].to_le_bytes());
        out[40..44].copy_from_slice(&self.tangent[2].to_le_bytes());
        out[44..48].copy_from_slice(&self.length_error.to_le_bytes());
        out
    }

    fn from_le_bytes(bytes: &[u8]) -> Self {
        let rf =
            |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        Self {
            pos: [rf(0), rf(4), rf(8)],
            inv_mass: rf(12),
            prev_pos: [rf(16), rf(20), rf(24)],
            radius: rf(28),
            tangent: [rf(32), rf(36), rf(40)],
            length_error: rf(44),
        }
    }

    fn all_finite(self) -> bool {
        self.pos.iter().all(|v| v.is_finite())
            && self.inv_mass.is_finite()
            && self.prev_pos.iter().all(|v| v.is_finite())
            && self.radius.is_finite()
            && self.tangent.iter().all(|v| v.is_finite())
            && self.length_error.is_finite()
    }
}

/// Host mirror of `ScalpCapsuleGpu` (32 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScalpCapsuleGpu {
    pub center_a: [f32; 3],
    pub radius: f32,
    pub center_b: [f32; 3],
    pub pad: f32,
}

impl ScalpCapsuleGpu {
    fn from_body_capsule(cap: BodyCapsule) -> Self {
        Self {
            center_a: cap.center_a,
            radius: cap.radius,
            center_b: cap.center_b,
            pad: 0.0,
        }
    }

    fn to_le_bytes(self) -> [u8; SCALP_CAPSULE_BYTES] {
        let mut out = [0_u8; SCALP_CAPSULE_BYTES];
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

/// Telemetry and verification result for RTX 4090 Scene 8 (LSS hair strand compute).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene8HairResult {
    /// Logical scene identifier.
    pub scene_name: String,
    /// Backend that executed the simulation.
    pub backend_kind: ExecutionBackendKind,
    /// Reported adapter name or fallback label.
    pub adapter_name: String,
    /// Number of simulated strands.
    pub strand_count: u32,
    /// Number of nodes per strand.
    pub nodes_per_strand: u32,
    /// Total simulated hair nodes (`strand_count * nodes_per_strand`).
    pub total_nodes: u32,
    /// Number of simulation frames executed.
    pub frame_count: u32,
    /// Substeps per frame.
    pub substeps_per_frame: u32,
    /// Maximum position delta (meters) between GPU output and CPU reference.
    pub max_cpu_parity_err: f32,
    /// Maximum absolute segment length error (meters) across all strand segments.
    pub max_segment_length_error: f32,
    /// Mean absolute segment length error (meters) across all strand segments.
    pub mean_segment_length_error: f32,
    /// Minimum signed distance (meters) from movable hair nodes to scalp capsule surface.
    pub min_scalp_clearance: f32,
    /// Maximum unit-length deviation of specular tangents (`|len(t) - 1.0|`).
    pub max_tangent_norm_err: f32,
    /// Maximum drift (meters) observed on pinned root nodes (must be `0.0`).
    pub pinned_root_drift: f32,
    /// Total non-finite scalar values encountered in final node buffer (must be `0`).
    pub non_finite_count: u32,
    /// `ef-diff-render` diagnostic frame PSNR (dB) comparing GPU vs CPU strand map.
    pub diff_frame_psnr_db: f32,
    /// `ef-diff-render` diagnostic frame SSIM comparing GPU vs CPU strand map.
    pub diff_frame_ssim: f32,
    /// Live staging arena bytes retained after teardown (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic 64-bit FNV-1a digest over final node state.
    pub digest: u64,
    /// `true` when all parity, length, clearance, tangent, finiteness, and zero-leak checks passed.
    pub passed: bool,
}

/// Validate `lss_hair_strand_step.wgsl` ABI struct sizes against host mirrors via `naga 30.0.2`.
pub fn verify_hair_shader_abi() -> Result<(), GpuClothHairError> {
    let report = validate_and_reflect_wgsl(HAIR_SHADER_NAME, LSS_HAIR_STRAND_STEP_WGSL)?;
    if !report.validation_ok {
        return Err(GpuClothHairError::InvalidConfig(
            "lss_hair_strand_step.wgsl failed validation",
        ));
    }
    let uniforms =
        reflect_struct_layout(HAIR_SHADER_NAME, LSS_HAIR_STRAND_STEP_WGSL, "HairUniforms")?;
    let node = reflect_struct_layout(HAIR_SHADER_NAME, LSS_HAIR_STRAND_STEP_WGSL, "HairNodeGpu")?;
    let capsule = reflect_struct_layout(
        HAIR_SHADER_NAME,
        LSS_HAIR_STRAND_STEP_WGSL,
        "ScalpCapsuleGpu",
    )?;
    if uniforms.byte_size as usize != HAIR_UNIFORM_BYTES
        || node.byte_size as usize != HAIR_NODE_BYTES
        || capsule.byte_size as usize != SCALP_CAPSULE_BYTES
    {
        return Err(GpuClothHairError::InvalidConfig(
            "lss_hair_strand_step.wgsl struct layout mismatch",
        ));
    }
    Ok(())
}

/// Build the canonical 32-strand x 8-node hair rig and scalp `BodyCapsule` via `ef-cloth-hair-sim`.
pub fn build_canonical_hair_scene() -> Result<(Vec<HairStrand>, BodyCapsule), GpuClothHairError> {
    let uniforms = HairUniformsGpu::canonical();
    let capsule = BodyCapsule {
        center_a: [0.0, 1.56, 0.0],
        center_b: [0.0, 1.66, 0.0],
        radius: 0.095,
    };
    capsule.validate()?;

    let mut solver = HairSolver::new(SimulationArenaBudget::default());
    let root_clearance = capsule.radius + uniforms.collision_margin + uniforms.root_radius + 0.008;

    for s in 0..HAIR_STRAND_COUNT {
        let frac = s as f32 / HAIR_STRAND_COUNT as f32;
        let azimuth = frac * std::f32::consts::TAU;
        let ring = (s % 2) as f32 * 0.25;
        let elev = 0.35 + ring;
        let nx = azimuth.cos() * elev.cos();
        let ny = elev.sin();
        let nz = azimuth.sin() * elev.cos();
        let root = [
            capsule.center_b[0] + nx * root_clearance,
            capsule.center_b[1] + ny * root_clearance,
            capsule.center_b[2] + nz * root_clearance,
        ];

        let mut nodes = Vec::with_capacity(HAIR_NODES_PER_STRAND as usize);
        for i in 0..HAIR_NODES_PER_STRAND {
            let dist = i as f32 * uniforms.segment_length;
            let pos = [
                root[0] + nx * dist * 0.35,
                root[1] - dist * 0.90,
                root[2] + nz * dist * 0.35,
            ];
            let safe_pos = if i == 0 {
                root
            } else {
                capsule.project_point(pos, uniforms.collision_margin + uniforms.root_radius)
            };
            nodes.push(HairNode {
                pos: safe_pos,
                prev_pos: safe_pos,
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            });
        }

        let strand = HairStrand {
            support: if s % 4 == 0 {
                HairSupportZone::Temple
            } else {
                HairSupportZone::Head
            },
            segment_length: uniforms.segment_length,
            stretch_compliance: uniforms.stretch_compliance,
            bend_compliance: 0.002,
            nodes,
        };
        solver.add_strand(strand)?;
    }

    Ok((solver.strands, capsule))
}

fn strands_to_gpu_nodes(strands: &[HairStrand]) -> Vec<HairNodeGpu> {
    let u = HairUniformsGpu::canonical();
    let n_nodes = HAIR_NODES_PER_STRAND as usize;
    let denom = n_nodes.saturating_sub(1).max(1) as f32;
    let mut out = Vec::with_capacity(strands.len().saturating_mul(n_nodes));
    for strand in strands {
        for (i, node) in strand.nodes.iter().enumerate() {
            let t = i as f32 / denom;
            let radius = u.root_radius + (u.tip_radius - u.root_radius) * t;
            out.push(HairNodeGpu {
                pos: node.pos,
                inv_mass: node.inv_mass,
                prev_pos: node.prev_pos,
                radius,
                tangent: [0.0, -1.0, 0.0],
                length_error: 0.0,
            });
        }
    }
    out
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

fn clamp3(v: [f32; 3]) -> [f32; 3] {
    [
        v[0].clamp(-MAX_ABS_COORD, MAX_ABS_COORD),
        v[1].clamp(-MAX_ABS_COORD, MAX_ABS_COORD),
        v[2].clamp(-MAX_ABS_COORD, MAX_ABS_COORD),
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

fn safe_normalize(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(v, v);
    if len_sq > EPS_LEN_SQ {
        mul3(v, 1.0 / len_sq.sqrt())
    } else {
        fallback
    }
}

fn cpu_step_hair_substep(u: HairUniformsGpu, nodes: &mut [HairNodeGpu], capsule: BodyCapsule) {
    let dt = sanitize_f32(u.dt_secs, 1.0 / 120.0).max(1.0e-5);
    let damp = sanitize_f32(u.damping, 0.985).clamp(0.0, 1.0);
    let rest_len = sanitize_f32(u.segment_length, 0.03).max(1.0e-4);
    let alpha_tilde = sanitize_f32(u.stretch_compliance, 0.0).max(0.0) / (dt * dt).max(1.0e-10);
    let accel = add3(
        sanitize3(u.gravity, [0.0, -9.81, 0.0]),
        sanitize3(u.wind, [0.0; 3]),
    );
    let collision_margin = sanitize_f32(u.collision_margin, 0.0).max(0.0);
    let root_r = sanitize_f32(u.root_radius, 0.004).max(1.0e-4);
    let tip_r = sanitize_f32(u.tip_radius, 0.001).max(1.0e-4);
    let n_strands = u.strand_count as usize;
    let n_nodes = u.nodes_per_strand as usize;
    let Some(total_nodes) = n_strands.checked_mul(n_nodes) else {
        return;
    };
    if n_strands == 0 || n_nodes < 2 || nodes.len() < total_nodes {
        return;
    }

    for s in 0..n_strands {
        let base = s * n_nodes;
        let root_pos = clamp3(sanitize3(nodes[base].pos, [0.0; 3]));
        nodes[base].pos = root_pos;
        nodes[base].inv_mass = 0.0;
        nodes[base].prev_pos = root_pos;
        nodes[base].radius = root_r;

        // Predict movable nodes.
        for i in 1..n_nodes {
            let idx = base + i;
            let pos = sanitize3(nodes[idx].pos, root_pos);
            let prev = sanitize3(nodes[idx].prev_pos, pos);
            let inv_mass = sanitize_f32(nodes[idx].inv_mass, 1.0).max(0.0);
            let t_frac = i as f32 / (n_nodes - 1) as f32;
            let radius = root_r + (tip_r - root_r) * t_frac;
            if inv_mass <= 0.0 {
                nodes[idx].pos = pos;
                nodes[idx].prev_pos = pos;
                nodes[idx].radius = radius;
                continue;
            }
            let vel = mul3(sub3(pos, prev), damp);
            let next_pos = clamp3(sanitize3(add3(add3(pos, vel), mul3(accel, dt * dt)), pos));
            nodes[idx].pos = next_pos;
            nodes[idx].inv_mass = inv_mass;
            nodes[idx].prev_pos = pos;
            nodes[idx].radius = radius;
        }

        // Root-to-tip FTL XPBD length projection + scalp capsule collision.
        let mut prev_node_pos = root_pos;
        for i in 1..n_nodes {
            let idx = base + i;
            let inv_mass = sanitize_f32(nodes[idx].inv_mass, 1.0).max(0.0);
            let raw_pos = sanitize3(nodes[idx].pos, add3(prev_node_pos, [0.0, -rest_len, 0.0]));
            let mut solved = raw_pos;
            if inv_mass > 0.0 {
                let delta = sub3(raw_pos, prev_node_pos);
                let dist_sq = dot3(delta, delta);
                let (dir, dist) = if dist_sq > EPS_LEN_SQ {
                    let d = dist_sq.sqrt();
                    (mul3(delta, 1.0 / d), d)
                } else {
                    ([0.0, -1.0, 0.0], 0.0)
                };
                let constraint = dist - rest_len;
                let stiffness = inv_mass / (inv_mass + alpha_tilde).max(EPS_LEN_SQ);
                let target = clamp3(sanitize3(
                    add3(prev_node_pos, mul3(dir, dist - constraint * stiffness)),
                    raw_pos,
                ));
                let margin = collision_margin + nodes[idx].radius;
                solved = sanitize3(capsule.project_point(target, margin), target);
                let post_dir = safe_normalize(sub3(solved, prev_node_pos), dir);
                let post_cand = clamp3(sanitize3(
                    add3(prev_node_pos, mul3(post_dir, rest_len)),
                    solved,
                ));
                solved = sanitize3(capsule.project_point(post_cand, margin), post_cand);
            }
            nodes[idx].pos = solved;
            prev_node_pos = solved;
        }

        // Tangent and length-error update.
        let seg0 = sub3(nodes[base + 1].pos, root_pos);
        nodes[base].tangent = safe_normalize(seg0, [0.0, -1.0, 0.0]);
        nodes[base].length_error = (dot3(seg0, seg0).sqrt() - rest_len).abs();
        for i in 1..n_nodes {
            let idx = base + i;
            let curr = nodes[idx].pos;
            let prev = nodes[idx - 1].pos;
            let seg = sub3(curr, prev);
            let seg_len = dot3(seg, seg).sqrt();
            let mut tangent = safe_normalize(seg, [0.0, -1.0, 0.0]);
            if i + 1 < n_nodes {
                let next_dir = safe_normalize(sub3(nodes[idx + 1].pos, curr), tangent);
                tangent = safe_normalize(add3(tangent, next_dir), tangent);
            }
            nodes[idx].tangent = tangent;
            nodes[idx].length_error = (seg_len - rest_len).abs();
        }
    }
}

/// Run the deterministic CPU reference solver for Scene 8.
pub fn execute_hair_cpu_reference(
    initial: &[HairNodeGpu],
    capsule: BodyCapsule,
    frame_count: u32,
) -> Vec<HairNodeGpu> {
    let expected = (HAIR_STRAND_COUNT as usize).saturating_mul(HAIR_NODES_PER_STRAND as usize);
    if initial.len() < expected {
        return initial.to_vec();
    }
    let mut nodes = initial.to_vec();
    let u = HairUniformsGpu::canonical();
    for _ in 0..frame_count {
        for _ in 0..HAIR_SUBSTEPS_PER_FRAME {
            cpu_step_hair_substep(u, &mut nodes, capsule);
        }
    }
    nodes
}

fn nodes_to_diagnostic_frame(nodes: &[HairNodeGpu]) -> Result<RgbaFrame, GpuClothHairError> {
    let w = HAIR_STRAND_COUNT;
    let h = HAIR_NODES_PER_STRAND;
    let expected = (w as usize)
        .checked_mul(h as usize)
        .ok_or(GpuClothHairError::InvalidConfig("hair grid overflow"))?;
    if nodes.len() < expected {
        return Err(GpuClothHairError::InvalidConfig(
            "hair node buffer shorter than strand grid",
        ));
    }
    let mut pixels = vec![[0_u8, 0, 0, 255]; expected];
    for s in 0..w {
        for i in 0..h {
            let n = nodes[(s * h + i) as usize];
            let enc = |x: f32, lo: f32, hi: f32| -> u8 {
                let span = hi - lo;
                if !x.is_finite() || !span.is_finite() || span <= 0.0 {
                    return 0;
                }
                (((x - lo) / span).clamp(0.0, 1.0) * 255.0).round() as u8
            };
            pixels[(i * w + s) as usize] = [
                enc(n.pos[0], -0.6, 0.6),
                enc(n.pos[1], 1.2, 2.0),
                enc(n.tangent[0] * 0.5 + 0.5, 0.0, 1.0),
                255,
            ];
        }
    }
    Ok(RgbaFrame::new(w, h, pixels)?)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_hair_result(
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    frame_count: u32,
    initial: &[HairNodeGpu],
    actual: &[HairNodeGpu],
    reference: &[HairNodeGpu],
    capsule: BodyCapsule,
    leaked_bytes: u64,
) -> Result<Scene8HairResult, GpuClothHairError> {
    let u = HairUniformsGpu::canonical();
    let n_strands = HAIR_STRAND_COUNT as usize;
    let n_nodes = HAIR_NODES_PER_STRAND as usize;
    let expected = n_strands
        .checked_mul(n_nodes)
        .ok_or(GpuClothHairError::InvalidConfig("hair grid overflow"))?;
    if actual.len() != expected || reference.len() != expected || initial.len() != expected {
        return Err(GpuClothHairError::InvalidConfig(
            "hair node buffer length mismatch",
        ));
    }

    let mut non_finite_count = 0_u32;
    let mut max_cpu_parity_err = 0.0_f32;
    let mut max_tangent_norm_err = 0.0_f32;
    let mut pinned_root_drift = 0.0_f32;
    let mut min_scalp_clearance = f32::INFINITY;
    let mut max_segment_length_error = 0.0_f32;
    let mut sum_seg_err = 0.0_f32;
    let mut seg_count = 0_u32;

    for s in 0..n_strands {
        let base = s * n_nodes;
        for i in 0..n_nodes {
            let idx = base + i;
            if !actual[idx].all_finite() {
                non_finite_count = non_finite_count.saturating_add(1);
                continue;
            }
            let d = sub3(actual[idx].pos, reference[idx].pos);
            max_cpu_parity_err = max_cpu_parity_err.max(dot3(d, d).sqrt());

            let t_len = dot3(actual[idx].tangent, actual[idx].tangent).sqrt();
            max_tangent_norm_err = max_tangent_norm_err.max((t_len - 1.0).abs());

            if i == 0 {
                let r_drift = sub3(actual[idx].pos, initial[idx].pos);
                pinned_root_drift = pinned_root_drift.max(dot3(r_drift, r_drift).sqrt());
            } else {
                let sd = capsule.signed_distance(actual[idx].pos);
                min_scalp_clearance = min_scalp_clearance.min(sd);
                if actual[idx - 1].all_finite() {
                    let seg = sub3(actual[idx].pos, actual[idx - 1].pos);
                    let err = (dot3(seg, seg).sqrt() - u.segment_length).abs();
                    max_segment_length_error = max_segment_length_error.max(err);
                    sum_seg_err += err;
                    seg_count = seg_count.saturating_add(1);
                }
            }
        }
    }
    let mean_segment_length_error = if seg_count > 0 {
        sum_seg_err / seg_count as f32
    } else {
        0.0
    };
    if !min_scalp_clearance.is_finite() {
        min_scalp_clearance = 0.0;
    }

    let ref_frame = nodes_to_diagnostic_frame(reference)?;
    let act_frame = nodes_to_diagnostic_frame(actual)?;
    let diff = compare_frames(
        "scene8_hair_parity",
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
    for n in actual {
        for c in n.pos {
            hash = fnv1a_64_update(hash, &c.to_bits().to_le_bytes());
        }
    }

    let passed = non_finite_count == 0
        && leaked_bytes == 0
        && pinned_root_drift.is_finite()
        && pinned_root_drift == 0.0
        && max_cpu_parity_err.is_finite()
        && max_cpu_parity_err <= 2.5e-3
        && max_segment_length_error.is_finite()
        && max_segment_length_error <= 0.02
        && mean_segment_length_error.is_finite()
        && min_scalp_clearance >= -1.0e-3
        && max_tangent_norm_err.is_finite()
        && max_tangent_norm_err <= 1.0e-3
        && diff.passed;

    Ok(Scene8HairResult {
        scene_name: "scene8_lss_hair_compute".to_owned(),
        backend_kind,
        adapter_name: adapter_name.to_owned(),
        strand_count: HAIR_STRAND_COUNT,
        nodes_per_strand: HAIR_NODES_PER_STRAND,
        total_nodes: HAIR_STRAND_COUNT * HAIR_NODES_PER_STRAND,
        frame_count,
        substeps_per_frame: HAIR_SUBSTEPS_PER_FRAME,
        max_cpu_parity_err,
        max_segment_length_error,
        mean_segment_length_error,
        min_scalp_clearance,
        max_tangent_norm_err,
        pinned_root_drift,
        non_finite_count,
        diff_frame_psnr_db: diff.metrics.psnr_db,
        diff_frame_ssim: diff.metrics.ssim,
        leaked_bytes,
        digest: hash,
        passed,
    })
}

fn allocate_hair_arena(
    node_bytes: u64,
    capsule_bytes: u64,
) -> Result<GpuArenaAllocator, GpuClothHairError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let total = align_up_checked(HAIR_UNIFORM_BYTES as u64, align)
        .and_then(|s| s.checked_add(align_up_checked(node_bytes, align)?.checked_mul(2)?))
        .and_then(|s| s.checked_add(align_up_checked(capsule_bytes, align)?))
        .ok_or(GpuClothHairError::InvalidConfig("hair arena size overflow"))?;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        12,
    )?)
}

fn encode_nodes(nodes: &[HairNodeGpu]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nodes.len() * HAIR_NODE_BYTES);
    for n in nodes {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out
}

fn decode_nodes(bytes: &[u8]) -> Result<Vec<HairNodeGpu>, GpuClothHairError> {
    if !bytes.len().is_multiple_of(HAIR_NODE_BYTES) {
        return Err(GpuClothHairError::InvalidConfig(
            "hair readback buffer misaligned",
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / HAIR_NODE_BYTES);
    for chunk in bytes.as_chunks::<HAIR_NODE_BYTES>().0 {
        out.push(HairNodeGpu::from_le_bytes(chunk));
    }
    Ok(out)
}

pub(crate) fn run_scene8_on_gpu(
    ctx: &LiveGpuContext,
    frame_count: u32,
) -> Result<Scene8HairResult, GpuClothHairError> {
    verify_hair_shader_abi()?;
    if frame_count == 0 {
        return Err(GpuClothHairError::InvalidConfig(
            "frame_count must be at least 1",
        ));
    }

    let (strands, capsule) = build_canonical_hair_scene()?;
    let initial_nodes = strands_to_gpu_nodes(&strands);
    let cpu_ref = execute_hair_cpu_reference(&initial_nodes, capsule, frame_count);

    let node_raw = encode_nodes(&initial_nodes);
    let capsule_raw = ScalpCapsuleGpu::from_body_capsule(capsule).to_le_bytes();
    let node_bytes = node_raw.len() as u64;
    let capsule_bytes = capsule_raw.len() as u64;

    let mut arena = allocate_hair_arena(node_bytes, capsule_bytes)?;
    let align = STAGING_ALIGNMENT_BYTES;
    arena.begin_frame()?;
    let h_u = arena.alloc(HAIR_UNIFORM_BYTES as u64, align, true)?;
    let h_nodes = arena.alloc(node_bytes, align, true)?;
    let h_cap = arena.alloc(capsule_bytes, align, true)?;
    let h_rb = arena.alloc(node_bytes, align, true)?;

    let device = &ctx.device;
    let queue = &ctx.queue;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(HAIR_SHADER_NAME),
        source: wgpu::ShaderSource::Wgsl(LSS_HAIR_STRAND_STEP_WGSL.into()),
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ef-scene8-hair-bgl"),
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
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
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
        label: Some("ef-scene8-hair-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ef-scene8-hair-pipeline"),
        layout: Some(&layout),
        module: &shader,
        entry_point: Some(HAIR_ENTRY_POINT),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene8-hair-uniforms"),
        contents: &HairUniformsGpu::canonical().to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let nodes_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene8-hair-nodes"),
        contents: &node_raw,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let cap_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-scene8-hair-capsules"),
        contents: &capsule_raw,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let rb_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-scene8-hair-readback"),
        size: node_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ef-scene8-hair-bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: nodes_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: cap_buf.as_entire_binding(),
            },
        ],
    });

    let dispatch_x = crate::workgroup_dispatch_and_strand_bounds::checked_workgroup_dispatch_pure(
        HAIR_STRAND_COUNT,
        HAIR_WORKGROUP_SIZE,
    )
    .map_err(|_err| GpuClothHairError::InvalidConfig("hair dispatch exceeds WebGPU limit"))?;
    let _hair_buf_cap = crate::workgroup_dispatch_and_strand_bounds::checked_hair_buffer_bytes(
        HAIR_STRAND_COUNT,
        HAIR_NODES_PER_STRAND,
    )
    .map_err(|_err| GpuClothHairError::InvalidConfig("hair buffer budget exceeded"))?;
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("ef-scene8-hair-encoder"),
    });
    for _ in 0..frame_count {
        for _ in 0..HAIR_SUBSTEPS_PER_FRAME {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("hair-strand-step"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(dispatch_x, 1, 1);
        }
    }
    encoder.copy_buffer_to_buffer(&nodes_buf, 0, &rb_buf, 0, node_bytes);
    queue.submit(Some(encoder.finish()));

    let readback_raw = map_read_all(device, &rb_buf)?;
    let gpu_nodes = decode_nodes(&readback_raw)?;

    drop(bg);
    drop(rb_buf);
    drop(cap_buf);
    drop(nodes_buf);
    drop(u_buf);

    arena.free(h_rb)?;
    arena.free(h_cap)?;
    arena.free(h_nodes)?;
    arena.free(h_u)?;
    arena.end_frame()?;
    let leaked_bytes = arena.live_bytes();
    if leaked_bytes != 0 {
        return Err(GpuClothHairError::ArenaLeak {
            live_bytes: leaked_bytes,
        });
    }

    evaluate_hair_result(
        ctx.backend_kind,
        &ctx.adapter_name,
        frame_count,
        &initial_nodes,
        &gpu_nodes,
        &cpu_ref,
        capsule,
        leaked_bytes,
    )
}

/// Run Scene 8 using the deterministic CPU fallback when no GPU adapter is present.
pub fn run_scene8_cpu_fallback(frame_count: u32) -> Result<Scene8HairResult, GpuClothHairError> {
    verify_hair_shader_abi()?;
    if frame_count == 0 {
        return Err(GpuClothHairError::InvalidConfig(
            "frame_count must be at least 1",
        ));
    }
    let (strands, capsule) = build_canonical_hair_scene()?;
    let initial_nodes = strands_to_gpu_nodes(&strands);
    let node_bytes = (initial_nodes.len() * HAIR_NODE_BYTES) as u64;
    let mut arena = allocate_hair_arena(node_bytes, SCALP_CAPSULE_BYTES as u64)?;
    arena.begin_frame()?;
    let h_buf = arena.alloc(node_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let cpu_ref = execute_hair_cpu_reference(&initial_nodes, capsule, frame_count);
    arena.free(h_buf)?;
    arena.end_frame()?;
    let leaked_bytes = arena.live_bytes();
    evaluate_hair_result(
        ExecutionBackendKind::HeadlessCiFallback,
        "cpu_fallback_no_adapter",
        frame_count,
        &initial_nodes,
        &cpu_ref,
        &cpu_ref,
        capsule,
        leaked_bytes,
    )
}
