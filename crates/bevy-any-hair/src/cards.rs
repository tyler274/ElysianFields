//! Multi-LOD hair-card strip generator (`Lod0` dense ribbons, `Lod1` mid wisp
//! cards, `Lod2` WebGL2/Mobile silhouette cards) and pure-Rust procedural
//! multi-plane RGBA8 atlas baker (`albedo_alpha`, `normal_flow`, `strand_data`).

use std::f32::consts::TAU;
use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::guides::{MasterGuide, compute_xpbd_bind_u, compute_xpbd_surface_hold};
use crate::math::{Rng64, Vec3, Vec3Ext, smoothstep};
use crate::scalp::ScalpProxy;

/// Maximum procedural hair strands baked per atlas column.
pub const MAX_STRANDS_PER_COLUMN: usize = 512;

/// Hair-card detail tier guaranteeing `Lod0 >= Lod1 >= Lod2` triangles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LodTier {
    /// Dense hero ribbons for close-up desktop views.
    Lod0,
    /// Mid-distance clustered wisp cards.
    Lod1,
    /// Coarse silhouette cards tuned for WebGL2 and mobile budgets.
    Lod2,
}

impl LodTier {
    /// Human-readable ASCII label used in OBJ groups and JSON manifests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lod0 => "lod0",
            Self::Lod1 => "lod1",
            Self::Lod2 => "lod2",
        }
    }
}

/// Errors produced when baking cards or procedural atlases.
#[derive(Debug, Error, PartialEq)]
pub enum CardError {
    #[error("atlas dimension must be at least 16x16 and at most 2048x2048, got {width}x{height}")]
    InvalidAtlasDimensions { width: usize, height: usize },
    #[error("atlas column count must be in 1..=8, got {0}")]
    InvalidAtlasColumns(usize),
}

/// Vertex of an oriented hair-card ribbon strip.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HairCardVertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub tangent: Vec3,
    pub uv: [f32; 2],
    pub root_to_tip: f32,
    pub tie_group_id: u16,
    pub xpbd_bind_u: f32,
    pub xpbd_surface_hold: f32,
}

/// Triangle mesh representing all hair cards for a single LOD tier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairCardMesh {
    pub lod: LodTier,
    pub vertices: Vec<HairCardVertex>,
    pub indices: Vec<[u32; 3]>,
    pub card_count: usize,
}

impl HairCardMesh {
    /// Total triangle count in this LOD card mesh.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len()
    }

    /// Total vertex count in this LOD card mesh.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }
}

/// Set of three monotonically ordered hair-card LOD meshes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairCardLodSet {
    pub lod0: HairCardMesh,
    pub lod1: HairCardMesh,
    pub lod2: HairCardMesh,
}

impl HairCardLodSet {
    /// Returns `true` when triangle counts satisfy `Lod0 >= Lod1 >= Lod2`.
    #[must_use]
    pub fn is_monotonic(&self) -> bool {
        self.lod0.triangle_count() >= self.lod1.triangle_count()
            && self.lod1.triangle_count() >= self.lod2.triangle_count()
    }
}

/// Configuration controlling clustering and segment density across LODs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HairCardConfig {
    pub lod0_guides_per_card: usize,
    pub lod0_segments: usize,
    pub lod1_guides_per_card: usize,
    pub lod1_segments: usize,
    pub lod2_guides_per_card: usize,
    pub lod2_segments: usize,
    pub atlas_columns: usize,
    pub width_multiplier: f32,
}

impl Default for HairCardConfig {
    fn default() -> Self {
        Self {
            lod0_guides_per_card: 1,
            lod0_segments: 10,
            lod1_guides_per_card: 2,
            lod1_segments: 6,
            lod2_guides_per_card: 4,
            lod2_segments: 4,
            atlas_columns: 4,
            width_multiplier: 1.35,
        }
    }
}

/// Generates `Lod0`, `Lod1`, and `Lod2` oriented ribbon card meshes mapped cleanly
/// into `[0.0, 1.0]^2` UV space across `config.atlas_columns` multi-plane slots.
#[must_use]
pub fn generate_hair_card_lods(
    scalp: &ScalpProxy,
    guides: &[MasterGuide],
    config: &HairCardConfig,
) -> HairCardLodSet {
    let cols = config.atlas_columns.clamp(1, 8);
    let g0 = config.lod0_guides_per_card.max(1);
    let g1 = config.lod1_guides_per_card.max(g0);
    let g2 = config.lod2_guides_per_card.max(g1);
    let s0 = config.lod0_segments.max(2);
    let s1 = config.lod1_segments.clamp(2, s0);
    let s2 = config.lod2_segments.clamp(1, s1);

    let lod0 = build_lod_cards(
        scalp,
        guides,
        LodTier::Lod0,
        g0,
        s0,
        cols,
        config.width_multiplier,
    );
    let lod1 = build_lod_cards(
        scalp,
        guides,
        LodTier::Lod1,
        g1,
        s1,
        cols,
        config.width_multiplier * 1.30,
    );
    let lod2 = build_lod_cards(
        scalp,
        guides,
        LodTier::Lod2,
        g2,
        s2,
        cols,
        config.width_multiplier * 1.75,
    );

    HairCardLodSet { lod0, lod1, lod2 }
}

fn build_lod_cards(
    scalp: &ScalpProxy,
    guides: &[MasterGuide],
    lod: LodTier,
    guides_per_card: usize,
    segments: usize,
    atlas_columns: usize,
    width_scale: f32,
) -> HairCardMesh {
    let safe_width_scale = if width_scale.is_finite() && width_scale > 0.0 {
        width_scale.min(16.0)
    } else {
        1.0
    };
    let req_clearance = scalp.ellipsoid.min_clearance;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut card_count = 0usize;

    let col_width = 1.0 / atlas_columns as f32;
    let row_count = segments + 1;

    for (cluster_idx, chunk) in guides.chunks(guides_per_card.max(1)).enumerate() {
        let Some(primary) = chunk.first() else {
            continue;
        };
        if primary.points.len() < 2 {
            continue;
        }
        let slot = match lod {
            LodTier::Lod0 => cluster_idx % atlas_columns,
            LodTier::Lod1 => (cluster_idx + 1).min(atlas_columns - 1) % atlas_columns,
            LodTier::Lod2 => atlas_columns - 1,
        };
        let u_min = (slot as f32 * col_width).clamp(0.0, 1.0);
        let u_max = ((slot + 1) as f32 * col_width).clamp(u_min, 1.0);
        let base_vertex = vertices.len() as u32;

        for r in 0..row_count {
            let v = (r as f32 / segments as f32).clamp(0.0, 1.0);
            let mut avg_pos = Vec3::ZERO;
            let mut avg_tan = Vec3::ZERO;
            let mut avg_width = 0.0_f32;
            let mut max_braid = 0.0_f32;

            for g in chunk {
                let (p, t, w) = sample_guide_at(g, v);
                avg_pos = avg_pos.add(p);
                avg_tan = avg_tan.add(t);
                avg_width += w;
                if let Some(&h) = g.xpbd_surface_hold.first() {
                    max_braid = max_braid.max(h * 0.25);
                }
            }
            let inv = 1.0 / chunk.len() as f32;
            let center = scalp.enforce_point_clearance(avg_pos.scale(inv), req_clearance);
            let tangent = avg_tan.normalized_or(Vec3::new(0.0, -1.0, 0.0));
            let outward = scalp.query_clearance(center).normal;
            // Ribbon faces outward away from the scalp; side axis lies tangent to head.
            let mut side = outward.cross(tangent).normalized_or(Vec3::X);
            if side.len_sq() <= 1.0e-6 {
                side = tangent.orthonormal_basis().0;
            }
            let face_normal = tangent.cross(side).normalized_or(outward);

            let half_w = (avg_width * inv * 0.5 * safe_width_scale).max(0.0025);
            let left_pos =
                scalp.enforce_point_clearance(center.sub(side.scale(half_w)), req_clearance);
            let right_pos =
                scalp.enforce_point_clearance(center.add(side.scale(half_w)), req_clearance);

            let bind_u = compute_xpbd_bind_u(r, row_count, primary.tie_group_id);
            let hold = compute_xpbd_surface_hold(
                bind_u,
                primary.tie_group_id,
                primary.is_bangs,
                max_braid,
            );

            vertices.push(HairCardVertex {
                position: left_pos,
                normal: face_normal,
                tangent,
                uv: [u_min, v],
                root_to_tip: v,
                tie_group_id: primary.tie_group_id,
                xpbd_bind_u: bind_u,
                xpbd_surface_hold: hold,
            });
            vertices.push(HairCardVertex {
                position: right_pos,
                normal: face_normal,
                tangent,
                uv: [u_max, v],
                root_to_tip: v,
                tie_group_id: primary.tie_group_id,
                xpbd_bind_u: bind_u,
                xpbd_surface_hold: hold,
            });
        }

        for r in 0..segments {
            let a = base_vertex + (r * 2) as u32;
            let b = a + 1;
            let c = a + 2;
            let d = a + 3;
            indices.push([a, b, c]);
            indices.push([b, d, c]);
        }
        card_count += 1;
    }

    HairCardMesh {
        lod,
        vertices,
        indices,
        card_count,
    }
}

fn sample_guide_at(guide: &MasterGuide, t: f32) -> (Vec3, Vec3, f32) {
    let default_tan = Vec3::new(0.0, -1.0, 0.0);
    let n = guide.points.len();
    if n == 0 {
        return (Vec3::ZERO, default_tan, 0.005);
    }
    if n == 1 {
        let t0 = guide.tangents.first().copied().unwrap_or(default_tan);
        let w0 = guide.widths.first().copied().unwrap_or(0.005);
        return (guide.points[0], t0, w0);
    }
    let u = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    } * (n - 1) as f32;
    let i0 = (u.floor() as usize).min(n - 2);
    let i1 = i0 + 1;
    let frac = (u - i0 as f32).clamp(0.0, 1.0);
    let p = guide.points[i0].lerp(guide.points[i1], frac);
    let t0 = guide.tangents.get(i0).copied().unwrap_or(default_tan);
    let t1 = guide.tangents.get(i1).copied().unwrap_or(t0);
    let tan = t0.lerp(t1, frac).normalized_or(default_tan);
    let w0 = guide.widths.get(i0).copied().unwrap_or(0.005);
    let w1 = guide.widths.get(i1).copied().unwrap_or(w0);
    let w = w0 + (w1 - w0) * frac;
    (p, tan, w)
}

/// Pure-Rust RGBA8 image buffer with zero external image-crate dependencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbaImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    /// Allocates a zero-initialized RGBA8 image.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; width * height * 4],
        }
    }

    /// Reads an RGBA pixel at `(x, y)`.
    #[must_use]
    pub fn get_pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let idx = (y * self.width + x) * 4;
        [
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ]
    }

    /// Writes an RGBA pixel at `(x, y)`.
    pub fn set_pixel(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        let idx = (y * self.width + x) * 4;
        self.pixels[idx] = rgba[0];
        self.pixels[idx + 1] = rgba[1];
        self.pixels[idx + 2] = rgba[2];
        self.pixels[idx + 3] = rgba[3];
    }

    /// Computes fraction of pixels with non-zero alpha coverage (`[0.0, 1.0]`).
    #[must_use]
    pub fn alpha_coverage(&self) -> f32 {
        let total = self.width * self.height;
        if total == 0 {
            return 0.0;
        }
        let covered = self
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        covered as f32 / total as f32
    }
}

/// Configuration for the procedural multi-plane hair atlas baker.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HairAtlasConfig {
    pub width: usize,
    pub height: usize,
    pub columns: usize,
    pub strands_per_column: usize,
    pub root_rgb: [u8; 3],
    pub tip_rgb: [u8; 3],
    pub seed: u64,
}

impl Default for HairAtlasConfig {
    fn default() -> Self {
        Self {
            width: 256,
            height: 256,
            columns: 4,
            strands_per_column: 28,
            root_rgb: [36, 30, 34],
            tip_rgb: [88, 72, 78],
            seed: 0x00A1_7A12_A71A_5001,
        }
    }
}

/// Baked multi-plane RGBA8 textures matching the card-atlas contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HairAtlasBuffers {
    /// RGB = base-to-tip melanin tinted albedo, A = anti-aliased fiber coverage.
    pub albedo_alpha: RgbaImage,
    /// RG = tangent-space normal/flow X,Y encoded in `[0..=255]`, B = +Z normal, A = coverage.
    pub normal_flow: RgbaImage,
    /// R = root-to-tip `[0..=255]`, G = per-strand random ID, B = depth layer, A = coverage.
    pub strand_data: RgbaImage,
}

/// Bakes deterministic multi-plane hair card atlas maps in pure Rust with no
/// external image or rendering crate dependencies.
pub fn bake_procedural_atlas(config: &HairAtlasConfig) -> Result<HairAtlasBuffers, CardError> {
    if !(16..=2048).contains(&config.width) || !(16..=2048).contains(&config.height) {
        return Err(CardError::InvalidAtlasDimensions {
            width: config.width,
            height: config.height,
        });
    }
    if !(1..=8).contains(&config.columns) {
        return Err(CardError::InvalidAtlasColumns(config.columns));
    }

    let w = config.width;
    let h = config.height;
    let mut albedo_alpha = RgbaImage::new(w, h);
    let mut normal_flow = RgbaImage::new(w, h);
    let mut strand_data = RgbaImage::new(w, h);
    let mut depth_buf = vec![-1.0_f32; w * h];

    // Initialize neutral flat tangent normal on uncovered texels.
    for y in 0..h {
        for x in 0..w {
            normal_flow.set_pixel(x, y, [128, 128, 255, 0]);
        }
    }

    let mut rng = Rng64::new(config.seed);
    let col_w = w as f32 / config.columns as f32;

    for col in 0..config.columns {
        let x0 = (col as f32 * col_w).floor() as usize;
        let x1 = (((col + 1) as f32 * col_w).floor() as usize).min(w);
        let density_scale = match col {
            0 => 1.15,
            1 => 0.90,
            2 => 0.70,
            _ => 0.55,
        };
        let capped_strands = config.strands_per_column.min(MAX_STRANDS_PER_COLUMN);
        let strand_count = ((capped_strands as f32 * density_scale).round() as usize).max(4);
        let wave_amp_px = (col as f32 * 0.015 + 0.018) * (x1.saturating_sub(x0) as f32);

        for s in 0..strand_count {
            let rand_id = rng.next_f32();
            let depth = rng.next_f32();
            let center_u =
                0.14 + 0.72 * ((s as f32 + 0.5) / strand_count as f32) + rng.next_signed() * 0.04;
            let wave_freq = 0.8 + rng.next_f32() * 1.4;
            let wave_phase = rng.next_f32() * TAU;
            let half_width_px = (0.9 + rng.next_f32() * 1.35) * (w as f32 / 256.0).max(0.75);
            let max_v = if col + 1 == config.columns {
                0.76 + rng.next_f32() * 0.24
            } else {
                0.86 + rng.next_f32() * 0.14
            };
            let tint = 0.82 + rng.next_f32() * 0.36;

            for y in 0..h {
                let v = y as f32 / (h - 1).max(1) as f32;
                if v > max_v {
                    continue;
                }
                let root_fade = smoothstep(0.0, 0.06, v);
                let tip_fade = 1.0 - smoothstep(max_v * 0.68, max_v, v);
                let v_cov = (root_fade * tip_fade).clamp(0.0, 1.0);
                if v_cov <= 0.01 {
                    continue;
                }
                let local_w = (half_width_px * (0.45 + 0.55 * tip_fade)).max(0.65);
                let span_x = (x1.saturating_sub(x0)) as f32;
                let cx = x0 as f32
                    + center_u.clamp(0.08, 0.92) * span_x
                    + (v * wave_freq * TAU + wave_phase).sin() * wave_amp_px * v;
                let slope_x = (v * wave_freq * TAU + wave_phase).cos()
                    * wave_freq
                    * TAU
                    * (wave_amp_px / h.max(1) as f32);

                let min_x = (cx - local_w - 1.0).floor().max(x0 as f32) as usize;
                let max_x = (cx + local_w + 1.0)
                    .ceil()
                    .min((x1.saturating_sub(1)) as f32) as usize;
                for x in min_x..=max_x {
                    let dx = x as f32 - cx;
                    let norm_dx = (dx / local_w).clamp(-1.0, 1.0);
                    let edge_cov = (1.0 - norm_dx * norm_dx).max(0.0);
                    let alpha = (edge_cov * v_cov).clamp(0.0, 1.0);
                    if alpha <= 0.02 {
                        continue;
                    }
                    let idx = y * w + x;
                    // Front-most depth wins with deterministic blending on coverage.
                    if depth < depth_buf[idx] && alpha < 0.75 {
                        continue;
                    }
                    if depth >= depth_buf[idx] {
                        depth_buf[idx] = depth;
                    }

                    let r = ((f32::from(config.root_rgb[0])
                        + (f32::from(config.tip_rgb[0]) - f32::from(config.root_rgb[0])) * v)
                        * tint)
                        .clamp(0.0, 255.0) as u8;
                    let g = ((f32::from(config.root_rgb[1])
                        + (f32::from(config.tip_rgb[1]) - f32::from(config.root_rgb[1])) * v)
                        * tint)
                        .clamp(0.0, 255.0) as u8;
                    let b = ((f32::from(config.root_rgb[2])
                        + (f32::from(config.tip_rgb[2]) - f32::from(config.root_rgb[2])) * v)
                        * tint)
                        .clamp(0.0, 255.0) as u8;
                    let a_u8 = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;

                    let prev_a = albedo_alpha.get_pixel(x, y)[3];
                    if a_u8 >= prev_a || depth >= depth_buf[idx] {
                        albedo_alpha.set_pixel(x, y, [r, g, b, a_u8.max(prev_a)]);

                        // Unit tangent-space fiber normal biased subtly by strand flow slope.
                        let nx = (norm_dx * 0.65 + slope_x * 0.35).clamp(-0.9, 0.9);
                        let ny = (slope_x * 0.25).clamp(-0.5, 0.5);
                        let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                        let enc_x = (nx * 127.0 + 128.0).round().clamp(0.0, 255.0) as u8;
                        let enc_y = (ny * 127.0 + 128.0).round().clamp(0.0, 255.0) as u8;
                        let enc_z = (nz * 127.0 + 128.0).round().clamp(128.0, 255.0) as u8;
                        normal_flow.set_pixel(x, y, [enc_x, enc_y, enc_z, a_u8.max(prev_a)]);

                        let rtt_u8 = (v * 255.0).round().clamp(0.0, 255.0) as u8;
                        let id_u8 = (rand_id * 255.0).round().clamp(0.0, 255.0) as u8;
                        let depth_u8 = (depth * 255.0).round().clamp(0.0, 255.0) as u8;
                        strand_data.set_pixel(x, y, [rtt_u8, id_u8, depth_u8, a_u8.max(prev_a)]);
                    }
                }
            }
        }
    }

    Ok(HairAtlasBuffers {
        albedo_alpha,
        normal_flow,
        strand_data,
    })
}
