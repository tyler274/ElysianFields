//! 120 Hz shoulder-drape hair-contact solver, deterministic silhouette gap
//! auditor, and pure-data PMX-to-tabletop/Stage3D summon rig bridge.
//!
//! Pure-Rust (`#![forbid(unsafe_code)]`), `wasm32-unknown-unknown`-clean, and
//! zero external dependencies beyond workspace crates.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ef_cloth_hair_sim::HairSupportZone;
use ef_hoyo_model_catalog::{
    BevyRigBlueprint, GarterStrapAttachment, JiggleBoneGroup, SemanticTag, SkindentationZone,
    SubmeshSlot,
};
use ef_rig_anim::{HumanoidBone, HumanoidSkeleton};
use serde::{Deserialize, Serialize};

use crate::error::{Result, VrmSummonError};
use crate::rig::{
    MAX_SPRING_BONE_CHAIN_NODES, MAX_TOTAL_SPRING_BONE_NODES, SpringBoneChain, SpringBoneNode,
    StageSlot, SummonCardAnchor, VrmSummonBinding, compute_spawn_transform, validate_binding,
};

/// Fixed physics step frequency for the shoulder-drape hair solver (Hz).
pub const HAIR_SOLVER_HZ: f64 = 120.0;
/// Fixed step interval in milliseconds (`1000 / 120`).
pub const HAIR_SOLVER_STEP_MS: f64 = 1000.0 / HAIR_SOLVER_HZ;
/// Fixed step interval in seconds (`1 / 120`).
pub const HAIR_SOLVER_DT: f32 = 1.0 / 120.0;
/// Timestamp gap threshold above which springs reset to avoid hitch explosions.
pub const HAIR_GAP_RESET_MS: f64 = 100.0;
/// Spatial resolution of the front and rear torso depth grids (1 mm).
pub const HAIR_GRID_CELL_M: f32 = 0.001;
/// Base model-space Y coordinate mapped to row 0 of the torso depth grids.
pub const HAIR_GRID_BOTTOM_Y_M: f32 = 1.10;
/// Number of horizontal cells in each 1 mm torso depth grid (400 mm span).
pub const HAIR_GRID_WIDTH: usize = 401;
/// Number of vertical cells in each 1 mm torso depth grid (320 mm span).
pub const HAIR_GRID_HEIGHT: usize = 321;
/// Tile side length in grid cells for exact local triangle lookup (10 mm).
pub const HAIR_GRID_TILE_SIZE: usize = 10;
/// Number of triangle lookup tile columns.
pub const HAIR_GRID_COLUMNS: usize = 41;
/// Number of triangle lookup tile rows.
pub const HAIR_GRID_ROWS: usize = 33;
/// Maximum allowed depth drop per grid unit across the shoulder edge (mm/mm).
pub const SHOULDER_EDGE_SLOPE_MM_PER_MM: f32 = 1.5;
/// Model-space collar height below which lower rear links hold gravity drape.
pub const LOWER_CASCADE_COLLAR_HEIGHT_M: f32 = 1.32;
/// Maximum fraction of skull rotation carried into lower rear links below collar height.
pub const LOWER_CASCADE_MAX_HEAD_BLEND: f32 = 0.04;
/// Silhouette gap pixel threshold above which a row counts toward failure runs.
pub const GAP_AUDIT_THRESHOLD_PX: usize = 3;
/// Maximum allowed consecutive rows strictly exceeding [`GAP_AUDIT_THRESHOLD_PX`].
pub const GAP_AUDIT_MAX_CONSECUTIVE_ROWS: usize = 10;
/// Maximum permitted rear tip motion per 60 Hz frame during a slow shoulder roll (m).
pub const REAR_TIP_MAX_FRAME_SPEED_60HZ_M: f32 = 0.010;
/// Static pose settling tolerance in meters (1 mm).
pub const SETTLE_STATIC_TOLERANCE_M: f32 = 0.001;

const MAX_SPRING_IMPULSE: f32 = 10.0;
const FRONT_SOLVER_PASSES: usize = 24;
const FRONT_EARLY_PULL_PASSES: usize = 6;
const FRONT_VERIFY_START_PASS: usize = 16;
const REAR_SOLVER_PASSES: usize = 8;
const REAR_CLEARANCE_M: f32 = 0.003;
const FRONT_CLEARANCE_M: f32 = 0.003;
const EXACT_VERIFY_CLEARANCE_M: f32 = 0.001;
const EXACT_VERIFY_TRIGGER_M: f32 = 0.0005;

const _: () = assert!(HAIR_GRID_COLUMNS == HAIR_GRID_WIDTH.div_ceil(HAIR_GRID_TILE_SIZE));
const _: () = assert!(HAIR_GRID_ROWS == HAIR_GRID_HEIGHT.div_ceil(HAIR_GRID_TILE_SIZE));

// ---------------------------------------------------------------------------
// Minimal pure-Rust 3D math (zero external deps, wasm32-clean)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct V3 {
    x: f32,
    y: f32,
    z: f32,
}

impl V3 {
    const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    const X: Self = Self {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    const Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    const NEG_Y: Self = Self {
        x: 0.0,
        y: -1.0,
        z: 0.0,
    };

    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    const fn from_array(a: [f32; 3]) -> Self {
        Self {
            x: a[0],
            y: a[1],
            z: a[2],
        }
    }

    const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }

    fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    fn length_squared(self) -> f32 {
        self.dot(self)
    }

    fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    fn distance(self, rhs: Self) -> f32 {
        self.sub(rhs).length()
    }

    fn normalize_or(self, fallback: Self) -> Self {
        let len_sq = self.length_squared();
        if len_sq > 1.0e-12 && len_sq.is_finite() {
            self.scale(1.0 / len_sq.sqrt())
        } else {
            fallback
        }
    }

    fn clamp_length_max(self, max: f32) -> Self {
        if !self.x.is_finite()
            || !self.y.is_finite()
            || !self.z.is_finite()
            || !max.is_finite()
            || max <= 0.0
        {
            return Self::ZERO;
        }
        let peak = self.x.abs().max(self.y.abs()).max(self.z.abs());
        if peak <= 0.0 {
            return Self::ZERO;
        }
        let scaled = self.scale(1.0 / peak);
        let scaled_len = scaled.length();
        if !scaled_len.is_finite() || scaled_len <= 0.0 {
            return Self::ZERO;
        }
        let len = peak * scaled_len;
        if len > max {
            scaled.scale(max / scaled_len)
        } else {
            self
        }
    }

    fn min(self, rhs: Self) -> Self {
        Self::new(self.x.min(rhs.x), self.y.min(rhs.y), self.z.min(rhs.z))
    }

    fn max(self, rhs: Self) -> Self {
        Self::new(self.x.max(rhs.x), self.y.max(rhs.y), self.z.max(rhs.z))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Q4 {
    x: f32,
    y: f32,
    z: f32,
    w: f32,
}

impl Q4 {
    const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    const fn from_array(a: [f32; 4]) -> Self {
        Self {
            x: a[0],
            y: a[1],
            z: a[2],
            w: a[3],
        }
    }

    fn normalize(self) -> Self {
        let len_sq = self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w;
        if len_sq > 1.0e-12 && len_sq.is_finite() {
            let inv = 1.0 / len_sq.sqrt();
            Self {
                x: self.x * inv,
                y: self.y * inv,
                z: self.z * inv,
                w: self.w * inv,
            }
        } else {
            Self::IDENTITY
        }
    }

    fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z + self.w * rhs.w
    }

    fn conjugate(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            z: -self.z,
            w: self.w,
        }
    }

    fn mul_q(self, rhs: Self) -> Self {
        Self {
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
        }
    }

    fn mul_v(self, v: V3) -> V3 {
        let u = V3::new(self.x, self.y, self.z);
        let t = u.cross(v).scale(2.0);
        v.add(t.scale(self.w)).add(u.cross(t))
    }

    fn from_rotation_x(angle: f32) -> Self {
        let (s, c) = (angle * 0.5).sin_cos();
        Self {
            x: s,
            y: 0.0,
            z: 0.0,
            w: c,
        }
    }

    fn from_scaled_axis(v: V3) -> Self {
        let angle = v.length();
        if angle < 1.0e-7 {
            return Self::IDENTITY;
        }
        let axis = v.scale(1.0 / angle);
        let (s, c) = (angle * 0.5).sin_cos();
        Self {
            x: axis.x * s,
            y: axis.y * s,
            z: axis.z * s,
            w: c,
        }
    }

    fn to_scaled_axis(self) -> V3 {
        let q = self.normalize();
        let (x, y, z, w) = if q.w < 0.0 {
            (-q.x, -q.y, -q.z, -q.w)
        } else {
            (q.x, q.y, q.z, q.w)
        };
        let v = V3::new(x, y, z);
        let sin_half = v.length();
        if sin_half < 1.0e-7 {
            return v.scale(2.0);
        }
        let angle = 2.0 * sin_half.atan2(w.clamp(-1.0, 1.0));
        v.scale(angle / sin_half)
    }

    fn slerp(self, rhs: Self, t: f32) -> Self {
        let a = self.normalize();
        if !t.is_finite() {
            return a;
        }
        let t = t.clamp(0.0, 1.0);
        let mut b = rhs.normalize();
        let mut dot = a.dot(b);
        if dot < 0.0 {
            dot = -dot;
            b = Self {
                x: -b.x,
                y: -b.y,
                z: -b.z,
                w: -b.w,
            };
        }
        if dot > 0.9995 {
            return Self {
                x: a.x + (b.x - a.x) * t,
                y: a.y + (b.y - a.y) * t,
                z: a.z + (b.z - a.z) * t,
                w: a.w + (b.w - a.w) * t,
            }
            .normalize();
        }
        let theta = dot.clamp(-1.0, 1.0).acos();
        let sin_theta = theta.sin();
        if !sin_theta.is_finite() || sin_theta.abs() < 1.0e-6 {
            return a;
        }
        let w0 = ((1.0 - t) * theta).sin() / sin_theta;
        let w1 = (t * theta).sin() / sin_theta;
        Self {
            x: a.x * w0 + b.x * w1,
            y: a.y * w0 + b.y * w1,
            z: a.z * w0 + b.z * w1,
            w: a.w * w0 + b.w * w1,
        }
    }

    fn from_rotation_arc(from: V3, to: V3) -> Self {
        let f = from.normalize_or(V3::NEG_Y);
        let t = to.normalize_or(f);
        let d = f.dot(t);
        if d > 0.999_999 {
            return Self::IDENTITY;
        }
        if d < -0.999_999 {
            let ortho = if f.x.abs() < 0.9 { V3::X } else { V3::Y };
            let axis = f.cross(ortho).normalize_or(V3::X);
            return Self {
                x: axis.x,
                y: axis.y,
                z: axis.z,
                w: 0.0,
            };
        }
        let c = f.cross(t);
        Self {
            x: c.x,
            y: c.y,
            z: c.z,
            w: 1.0 + d,
        }
        .normalize()
    }

    fn from_mat4(m: &M4) -> Self {
        if !m.is_finite() {
            return Self::IDENTITY;
        }
        let m00 = m.c[0][0];
        let m10 = m.c[0][1];
        let m20 = m.c[0][2];
        let m01 = m.c[1][0];
        let m11 = m.c[1][1];
        let m21 = m.c[1][2];
        let m02 = m.c[2][0];
        let m12 = m.c[2][1];
        let m22 = m.c[2][2];

        let trace = m00 + m11 + m22;
        if trace > 0.0 {
            let disc = trace + 1.0;
            if !disc.is_finite() || disc <= 1.0e-12 {
                return Self::IDENTITY;
            }
            let s = disc.sqrt() * 2.0;
            Self {
                w: 0.25 * s,
                x: (m21 - m12) / s,
                y: (m02 - m20) / s,
                z: (m10 - m01) / s,
            }
            .normalize()
        } else if m00 > m11 && m00 > m22 {
            let disc = 1.0 + m00 - m11 - m22;
            if !disc.is_finite() || disc <= 1.0e-12 {
                return Self::IDENTITY;
            }
            let s = disc.sqrt() * 2.0;
            Self {
                w: (m21 - m12) / s,
                x: 0.25 * s,
                y: (m01 + m10) / s,
                z: (m02 + m20) / s,
            }
            .normalize()
        } else if m11 > m22 {
            let disc = 1.0 + m11 - m00 - m22;
            if !disc.is_finite() || disc <= 1.0e-12 {
                return Self::IDENTITY;
            }
            let s = disc.sqrt() * 2.0;
            Self {
                w: (m02 - m20) / s,
                x: (m01 + m10) / s,
                y: 0.25 * s,
                z: (m12 + m21) / s,
            }
            .normalize()
        } else {
            let disc = 1.0 + m22 - m00 - m11;
            if !disc.is_finite() || disc <= 1.0e-12 {
                return Self::IDENTITY;
            }
            let s = disc.sqrt() * 2.0;
            Self {
                w: (m10 - m01) / s,
                x: (m02 + m20) / s,
                y: (m12 + m21) / s,
                z: 0.25 * s,
            }
            .normalize()
        }
    }
}

/// Column-major 4x4 affine transform matrix (`[[f32; 4]; 4]`).
pub type Mat4Cols = [[f32; 4]; 4];

/// Identity column-major 4x4 matrix.
pub const MAT4_IDENTITY: Mat4Cols = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct M4 {
    c: Mat4Cols,
}

impl M4 {
    const IDENTITY: Self = Self { c: MAT4_IDENTITY };

    const fn from_cols(c: Mat4Cols) -> Self {
        Self { c }
    }

    const fn to_cols(self) -> Mat4Cols {
        self.c
    }

    fn from_rotation_translation(q: Q4, t: V3) -> Self {
        let q = q.normalize();
        let x2 = q.x + q.x;
        let y2 = q.y + q.y;
        let z2 = q.z + q.z;
        let xx = q.x * x2;
        let xy = q.x * y2;
        let xz = q.x * z2;
        let yy = q.y * y2;
        let yz = q.y * z2;
        let zz = q.z * z2;
        let wx = q.w * x2;
        let wy = q.w * y2;
        let wz = q.w * z2;
        Self {
            c: [
                [1.0 - (yy + zz), xy + wz, xz - wy, 0.0],
                [xy - wz, 1.0 - (xx + zz), yz + wx, 0.0],
                [xz + wy, yz - wx, 1.0 - (xx + yy), 0.0],
                [t.x, t.y, t.z, 1.0],
            ],
        }
    }

    fn from_rotation_x(angle: f32) -> Self {
        Self::from_rotation_translation(Q4::from_rotation_x(angle), V3::ZERO)
    }

    fn mul_m(self, rhs: Self) -> Self {
        let mut out = [[0.0_f32; 4]; 4];
        for (col, out_col) in out.iter_mut().enumerate() {
            for (row, cell) in out_col.iter_mut().enumerate() {
                *cell = self.c[0][row] * rhs.c[col][0]
                    + self.c[1][row] * rhs.c[col][1]
                    + self.c[2][row] * rhs.c[col][2]
                    + self.c[3][row] * rhs.c[col][3];
            }
        }
        Self { c: out }
    }

    fn transform_point3(self, p: V3) -> V3 {
        V3::new(
            self.c[0][0] * p.x + self.c[1][0] * p.y + self.c[2][0] * p.z + self.c[3][0],
            self.c[0][1] * p.x + self.c[1][1] * p.y + self.c[2][1] * p.z + self.c[3][1],
            self.c[0][2] * p.x + self.c[1][2] * p.y + self.c[2][2] * p.z + self.c[3][2],
        )
    }

    fn transform_vector3(self, v: V3) -> V3 {
        V3::new(
            self.c[0][0] * v.x + self.c[1][0] * v.y + self.c[2][0] * v.z,
            self.c[0][1] * v.x + self.c[1][1] * v.y + self.c[2][1] * v.z,
            self.c[0][2] * v.x + self.c[1][2] * v.y + self.c[2][2] * v.z,
        )
    }

    /// Rigid inverse for orthonormal rotation + translation matrices.
    fn inverse_rigid(self) -> Self {
        let t = V3::new(self.c[3][0], self.c[3][1], self.c[3][2]);
        let r0 = [self.c[0][0], self.c[1][0], self.c[2][0], 0.0];
        let r1 = [self.c[0][1], self.c[1][1], self.c[2][1], 0.0];
        let r2 = [self.c[0][2], self.c[1][2], self.c[2][2], 0.0];
        let itx = -(r0[0] * t.x + r1[0] * t.y + r2[0] * t.z);
        let ity = -(r0[1] * t.x + r1[1] * t.y + r2[1] * t.z);
        let itz = -(r0[2] * t.x + r1[2] * t.y + r2[2] * t.z);
        Self {
            c: [r0, r1, r2, [itx, ity, itz, 1.0]],
        }
    }

    fn z_axis_vec3(self) -> V3 {
        V3::new(self.c[2][0], self.c[2][1], self.c[2][2])
    }

    fn is_finite(self) -> bool {
        self.c.iter().flatten().all(|v| v.is_finite())
    }
}

/// Builds a column-major 4x4 matrix from a unit quaternion `[x, y, z, w]` and translation.
#[must_use]
pub fn mat4_from_quat_translation(quat_xyzw: [f32; 4], translation: [f32; 3]) -> Mat4Cols {
    M4::from_rotation_translation(Q4::from_array(quat_xyzw), V3::from_array(translation)).to_cols()
}

/// Transforms a 3D point by a column-major 4x4 affine matrix.
#[must_use]
pub fn mat4_transform_point(mat: &Mat4Cols, p: [f32; 3]) -> [f32; 3] {
    M4::from_cols(*mat)
        .transform_point3(V3::from_array(p))
        .to_array()
}

/// Transforms a 3D direction vector by a column-major 4x4 affine matrix.
#[must_use]
pub fn mat4_transform_vector(mat: &Mat4Cols, v: [f32; 3]) -> [f32; 3] {
    M4::from_cols(*mat)
        .transform_vector3(V3::from_array(v))
        .to_array()
}

/// Converts intrinsic YXZ Euler angles (radians) into a unit quaternion `[x, y, z, w]`.
#[must_use]
pub fn quat_from_euler_yxz(yaw: f32, pitch: f32, roll: f32) -> [f32; 4] {
    let (sy, cy) = (yaw * 0.5).sin_cos();
    let (sx, cx) = (pitch * 0.5).sin_cos();
    let (sz, cz) = (roll * 0.5).sin_cos();
    let qy = Q4 {
        x: 0.0,
        y: sy,
        z: 0.0,
        w: cy,
    };
    let qx = Q4 {
        x: sx,
        y: 0.0,
        z: 0.0,
        w: cx,
    };
    let qz = Q4 {
        x: 0.0,
        y: 0.0,
        z: sz,
        w: cz,
    };
    let q = qy.mul_q(qx).mul_q(qz).normalize();
    [q.x, q.y, q.z, q.w]
}

// ---------------------------------------------------------------------------
// 1 mm Torso Depth Grid + Flood Fill + Shoulder Taper
// ---------------------------------------------------------------------------

#[inline]
fn grid_cell_index(x: usize, y: usize) -> usize {
    let col = x.min(HAIR_GRID_WIDTH - 1);
    let row = y.min(HAIR_GRID_HEIGHT - 1);
    row * HAIR_GRID_WIDTH + col
}

#[inline]
fn grid_bilinear_index(x: usize, y: usize) -> usize {
    let col = x.min(HAIR_GRID_WIDTH - 2);
    let row = y.min(HAIR_GRID_HEIGHT - 2);
    row * HAIR_GRID_WIDTH + col
}

#[inline]
fn grid_tile_index(x: usize, y: usize) -> usize {
    let col = x.min(HAIR_GRID_COLUMNS - 1);
    let row = y.min(HAIR_GRID_ROWS - 1);
    row * HAIR_GRID_COLUMNS + col
}

/// Separate 1 mm orthographic depth grid representing either the front or rear
/// torso silhouette in chest-local space.
#[derive(Debug, Clone)]
pub struct GarmentDepthGrid {
    depths: Vec<f32>,
    authored_cells: usize,
    filled_cells: usize,
}

impl Default for GarmentDepthGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl GarmentDepthGrid {
    /// Allocates an empty 1 mm torso depth grid initialized to sentinel `-1.0`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            depths: vec![-1.0; HAIR_GRID_WIDTH * HAIR_GRID_HEIGHT],
            authored_cells: 0,
            filled_cells: 0,
        }
    }

    fn grid_coords(p: V3) -> (f32, f32) {
        (
            p.x / HAIR_GRID_CELL_M + (HAIR_GRID_WIDTH / 2) as f32,
            (p.y - HAIR_GRID_BOTTOM_Y_M) / HAIR_GRID_CELL_M,
        )
    }

    /// Rasterizes a stationary torso triangle keeping the outermost Z depth per 1 mm cell.
    pub fn add_triangle(&mut self, tri: [[f32; 3]; 3]) {
        if !tri.iter().flatten().all(|v| v.is_finite()) {
            return;
        }
        let a = V3::from_array(tri[0]);
        let b = V3::from_array(tri[1]);
        let c = V3::from_array(tri[2]);
        let (x0, y0) = Self::grid_coords(a.min(b).min(c));
        let (x1, y1) = Self::grid_coords(a.max(b).max(c));
        if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
            return;
        }
        if x1 < 0.0 || y1 < 0.0 {
            return;
        }
        let u = b.sub(a);
        let v = c.sub(a);
        let det = u.cross(v).z;
        if !det.is_finite() || det.abs() < 1.0e-12 {
            return;
        }
        let y_start = y0.ceil().max(0.0) as usize;
        let y_end = (y1.max(0.0) as usize).min(HAIR_GRID_HEIGHT - 1);
        let x_start = x0.ceil().max(0.0) as usize;
        let x_end = (x1.max(0.0) as usize).min(HAIR_GRID_WIDTH - 1);
        for y in y_start..=y_end {
            for x in x_start..=x_end {
                let sample_p = V3::new(
                    (x as f32 - (HAIR_GRID_WIDTH / 2) as f32) * HAIR_GRID_CELL_M,
                    HAIR_GRID_BOTTOM_Y_M + y as f32 * HAIR_GRID_CELL_M,
                    0.0,
                );
                let w = sample_p.sub(a);
                let s = w.cross(v).z / det;
                let t = u.cross(w).z / det;
                if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
                    let idx = grid_cell_index(x, y);
                    let z = a.z + s * u.z + t * v.z;
                    if z.is_finite() && z > self.depths[idx] {
                        self.depths[idx] = z;
                    }
                }
            }
        }
    }

    /// Breadth-first flood-fill extending the nearest valid front depth across
    /// collar and seam holes so front rays never fall through to the rear coat.
    pub fn finish_front_flood_fill(&mut self) {
        let mut queue = VecDeque::new();
        let mut authored = 0usize;
        for (i, d) in self.depths.iter_mut().enumerate() {
            if *d >= 0.0 {
                queue.push_back(i);
                authored += 1;
            } else {
                *d = -1.0;
            }
        }
        let len = self.depths.len();
        let mut filled = authored;
        while let Some(i) = queue.pop_front() {
            let col = i % HAIR_GRID_WIDTH;
            let val = self.depths[i];
            if col > 0 && self.depths[i - 1] < 0.0 {
                self.depths[i - 1] = val;
                queue.push_back(i - 1);
                filled += 1;
            }
            if col + 1 < HAIR_GRID_WIDTH && self.depths[i + 1] < 0.0 {
                self.depths[i + 1] = val;
                queue.push_back(i + 1);
                filled += 1;
            }
            if i >= HAIR_GRID_WIDTH && self.depths[i - HAIR_GRID_WIDTH] < 0.0 {
                self.depths[i - HAIR_GRID_WIDTH] = val;
                queue.push_back(i - HAIR_GRID_WIDTH);
                filled += 1;
            }
            if i + HAIR_GRID_WIDTH < len && self.depths[i + HAIR_GRID_WIDTH] < 0.0 {
                self.depths[i + HAIR_GRID_WIDTH] = val;
                queue.push_back(i + HAIR_GRID_WIDTH);
                filled += 1;
            }
        }
        self.authored_cells = authored;
        self.filled_cells = filled;
    }

    /// Two-sweep shoulder-edge depth taper capping depth drop at
    /// `<= 1.5 mm/mm` along either grid axis.
    pub fn soften_edges(&mut self) {
        let authored = self.depths.iter().filter(|&&d| d >= 0.0).count();
        self.authored_cells = authored;
        let drop = SHOULDER_EDGE_SLOPE_MM_PER_MM * HAIR_GRID_CELL_M;
        for row in self.depths.as_chunks_mut::<HAIR_GRID_WIDTH>().0 {
            for x in 1..HAIR_GRID_WIDTH {
                row[x] = row[x].max(row[x - 1] - drop);
            }
            for x in (0..HAIR_GRID_WIDTH - 1).rev() {
                row[x] = row[x].max(row[x + 1] - drop);
            }
        }
        let len = self.depths.len();
        for i in HAIR_GRID_WIDTH..len {
            self.depths[i] = self.depths[i].max(self.depths[i - HAIR_GRID_WIDTH] - drop);
        }
        for i in (0..len - HAIR_GRID_WIDTH).rev() {
            self.depths[i] = self.depths[i].max(self.depths[i + HAIR_GRID_WIDTH] - drop);
        }
        self.filled_cells = self.depths.iter().filter(|&&d| d > -1.0).count();
    }

    /// Bilinearly samples torso depth at chest-local coordinate `p`.
    #[must_use]
    pub fn depth(&self, p: [f32; 3]) -> f32 {
        if !p.iter().all(|v| v.is_finite()) {
            return -1.0;
        }
        let (fx, fy) = Self::grid_coords(V3::from_array(p));
        if !fx.is_finite() || !fy.is_finite() {
            return -1.0;
        }
        let x = fx.clamp(0.0, (HAIR_GRID_WIDTH - 2) as f32);
        let y = fy.clamp(0.0, (HAIR_GRID_HEIGHT - 2) as f32);
        let tx = x.fract();
        let ty = y.fract();
        let i = grid_bilinear_index(x as usize, y as usize);
        let r0 = self.depths[i] + tx * (self.depths[i + 1] - self.depths[i]);
        let r1 = self.depths[i + HAIR_GRID_WIDTH]
            + tx * (self.depths[i + HAIR_GRID_WIDTH + 1] - self.depths[i + HAIR_GRID_WIDTH]);
        r0 + ty * (r1 - r0)
    }

    /// Number of directly rasterized cells with depth `>= 0`.
    #[must_use]
    pub fn authored_cell_count(&self) -> usize {
        self.authored_cells
    }

    /// Number of valid cells after flood-fill or edge tapering.
    #[must_use]
    pub fn filled_cell_count(&self) -> usize {
        self.filled_cells
    }

    /// Measures the maximum downward drop per mm across adjacent cells along both axes.
    /// After [`Self::soften_edges`], this is bounded by [`SHOULDER_EDGE_SLOPE_MM_PER_MM`].
    #[must_use]
    pub fn max_taper_slope_mm_per_mm(&self) -> f32 {
        let mut max_drop = 0.0_f32;
        for y in 0..HAIR_GRID_HEIGHT {
            for x in 0..HAIR_GRID_WIDTH {
                let d = self.depths[grid_cell_index(x, y)];
                if x + 1 < HAIR_GRID_WIDTH {
                    let n = self.depths[grid_cell_index(x + 1, y)];
                    max_drop = max_drop.max((d - n).abs());
                }
                if y + 1 < HAIR_GRID_HEIGHT {
                    let n = self.depths[grid_cell_index(x, y + 1)];
                    max_drop = max_drop.max((d - n).abs());
                }
            }
        }
        max_drop / HAIR_GRID_CELL_M
    }

    /// Direct cell lookup by `(x, y)` coordinates.
    #[must_use]
    pub fn cell_depth(&self, x: usize, y: usize) -> f32 {
        self.depths[grid_cell_index(x, y)]
    }
}

// ---------------------------------------------------------------------------
// 120 Hz Shoulder-Drape Hair-Contact Solver
// ---------------------------------------------------------------------------

/// Support zone classification matching the Aha shoulder-drape solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HairSupportZoneKind {
    /// Upper bangs/crown following skull rotation.
    Head,
    /// Temple roots flaring gently around cheeks before curving to collarbone.
    Temple,
    /// Front locks draping across the sloping shoulder and chest.
    Chest,
    /// Rear cascade hanging under gravity with collar-gated skull blend.
    Back,
}

/// Pure-data descriptor for a single articulated hair link in a forked chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairStrandSpec {
    /// Palette joint index controlled by this link.
    pub joint: usize,
    /// Optional parent index into the solver's strand slice (shared fork pivot).
    pub parent: Option<usize>,
    /// Bind-pose root pivot position in model-space meters.
    pub root: [f32; 3],
    /// Normalized rest direction vector from root to child/tip.
    pub axis: [f32; 3],
    /// Exact segment length in meters.
    pub length: f32,
    /// Damped harmonic natural frequency (rad/s).
    pub frequency: f32,
    /// Angular impulse coupling factor.
    pub inertia: f32,
    /// Maximum allowed angular swing offset (radians).
    pub max_swing: f32,
    /// Anatomical support zone determining drape and collision rules.
    pub support: HairSupportZoneKind,
}

/// Skinned vertex sample with multi-bone weights and shared-pivot fork levers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairSkinSample {
    /// Bind-pose sample position in model-space meters.
    pub pos: [f32; 3],
    /// Up to four joint indices matching GPU skinning attributes.
    pub joints: [u16; 4],
    /// Normalized joint weights summing to 1.0.
    pub weights: [f32; 4],
    /// Accumulated `(strand_index, lever_vector)` pairs up the fork hierarchy.
    pub levers: Vec<(usize, [f32; 3])>,
}

/// Runtime strand state storing spec plus damped-spring lag vector.
#[derive(Debug, Clone)]
struct StrandState {
    spec: HairStrandSpec,
    root: V3,
    axis: V3,
    offset: V3,
    velocity: V3,
}

impl StrandState {
    fn from_spec(spec: HairStrandSpec) -> Self {
        let root = V3::from_array(spec.root);
        let axis = V3::from_array(spec.axis).normalize_or(V3::NEG_Y);
        let length = spec.length.max(0.001);
        Self {
            spec: HairStrandSpec {
                length,
                axis: axis.to_array(),
                ..spec
            },
            root,
            axis,
            offset: V3::ZERO,
            velocity: V3::ZERO,
        }
    }
}

/// Internal skin sample prepared for fast solver evaluation.
#[derive(Debug, Clone)]
struct InternalSample {
    pos: V3,
    joints: [u16; 4],
    weights: [f32; 4],
    levers: Vec<(usize, V3)>,
}

impl InternalSample {
    fn skinned(&self, palette: &[M4]) -> V3 {
        let mut out = V3::ZERO;
        for (&j, &w) in self.joints.iter().zip(&self.weights) {
            if w > 0.0
                && let Some(mat) = palette.get(j as usize)
            {
                out = out.add(mat.transform_point3(self.pos).scale(w));
            }
        }
        out
    }
}

/// Attachment and segment-length error metrics returned by QA probes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RigAttachmentMetrics {
    /// Maximum pivot discontinuity between any child link and its parent (m).
    pub max_pivot_error_m: f32,
    /// Maximum segment length drift from bind rest length (m).
    pub max_length_error_m: f32,
    /// True when every output joint matrix contains only finite floats.
    pub all_finite: bool,
}

/// Deterministic 120 Hz shoulder-drape hair-contact solver.
///
/// Mirrors the proven Aha contact pipeline:
/// - Separate 1 mm front and rear torso depth grids
/// - BFS hole flood-fill on the front grid
/// - Shoulder-edge taper capped at `<= 1.5 mm/mm` on the rear grid
/// - Shared-pivot forked-lock rotation preserving exact link lengths
/// - Lower-cascade gravity blend (`<= 4%` skull rotation below `1.32 m`)
/// - Fixed 120 Hz damped springs with `> 100 ms` timestamp-gap reset
/// - Exact triangle-level final penetration push-out near grid edges
#[derive(Debug, Clone)]
pub struct HairContactSolver {
    front_grid: GarmentDepthGrid,
    rear_grid: GarmentDepthGrid,
    triangles: Vec<Vec<[V3; 3]>>,
    strands: Vec<StrandState>,
    front_links: Vec<usize>,
    rear_links: Vec<usize>,
    front_samples: Vec<InternalSample>,
    front_guides: Vec<usize>,
    rear_samples: Vec<InternalSample>,
    rear_guides: Vec<usize>,
    chest_joint: Option<usize>,
    local_palette: Vec<M4>,
    corrections: Vec<f32>,
    last_state: Option<(f64, Q4)>,
    remainder_ms: f64,
    simulated_head: Q4,
    angular_velocity: V3,
    substep_count: u64,
    hitch_reset_count: u64,
}

impl Default for HairContactSolver {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl HairContactSolver {
    /// Creates an empty solver with initialized depth grids and zero strands.
    #[must_use]
    pub fn new_empty() -> Self {
        Self {
            front_grid: GarmentDepthGrid::new(),
            rear_grid: GarmentDepthGrid::new(),
            triangles: vec![Vec::new(); HAIR_GRID_COLUMNS * HAIR_GRID_ROWS],
            strands: Vec::new(),
            front_links: Vec::new(),
            rear_links: Vec::new(),
            front_samples: Vec::new(),
            front_guides: Vec::new(),
            rear_samples: Vec::new(),
            rear_guides: Vec::new(),
            chest_joint: None,
            local_palette: Vec::new(),
            corrections: Vec::new(),
            last_state: None,
            remainder_ms: 0.0,
            simulated_head: Q4::IDENTITY,
            angular_velocity: V3::ZERO,
            substep_count: 0,
            hitch_reset_count: 0,
        }
    }

    /// Constructs a solver from explicit strands, stationary torso triangles, and
    /// skinned hair vertex samples (model-space meters).
    #[must_use]
    pub fn from_geometry(
        strand_specs: Vec<HairStrandSpec>,
        chest_joint: Option<usize>,
        body_triangles: &[[[f32; 3]; 3]],
        front_samples: &[HairSkinSample],
        rear_samples: &[HairSkinSample],
    ) -> Self {
        let mut solver = Self::new_empty();
        solver.chest_joint = chest_joint;
        solver.strands = strand_specs
            .into_iter()
            .map(StrandState::from_spec)
            .collect();
        solver.corrections = vec![0.0; solver.strands.len()];

        for (i, s) in solver.strands.iter().enumerate() {
            match s.spec.support {
                HairSupportZoneKind::Chest => solver.front_links.push(i),
                HairSupportZoneKind::Back => solver.rear_links.push(i),
                HairSupportZoneKind::Head | HairSupportZoneKind::Temple => {}
            }
        }

        for tri in body_triangles {
            solver.front_grid.add_triangle(*tri);
            let rear_tri = [
                [tri[0][0], tri[0][1], -tri[0][2]],
                [tri[1][0], tri[1][1], -tri[1][2]],
                [tri[2][0], tri[2][1], -tri[2][2]],
            ];
            solver.rear_grid.add_triangle(rear_tri);

            let a = V3::from_array(tri[0]);
            let b = V3::from_array(tri[1]);
            let c = V3::from_array(tri[2]);
            let (x0, y0) = GarmentDepthGrid::grid_coords(a.min(b).min(c));
            let (x1, y1) = GarmentDepthGrid::grid_coords(a.max(b).max(c));
            if x1 < 0.0 || y1 < 0.0 {
                continue;
            }
            let tx0 = (x0.max(0.0) as usize / HAIR_GRID_TILE_SIZE).min(HAIR_GRID_COLUMNS - 1);
            let tx1 = (x1.max(0.0) as usize / HAIR_GRID_TILE_SIZE).min(HAIR_GRID_COLUMNS - 1);
            let ty0 = (y0.max(0.0) as usize / HAIR_GRID_TILE_SIZE).min(HAIR_GRID_ROWS - 1);
            let ty1 = (y1.max(0.0) as usize / HAIR_GRID_TILE_SIZE).min(HAIR_GRID_ROWS - 1);
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    solver.triangles[grid_tile_index(tx, ty)].push([a, b, c]);
                }
            }
        }

        solver.front_grid.finish_front_flood_fill();
        solver.rear_grid.soften_edges();

        for s in front_samples {
            let id = solver.front_samples.len();
            if (1.0..1.48).contains(&s.pos[1]) {
                solver.front_guides.push(id);
            }
            solver.front_samples.push(InternalSample {
                pos: V3::from_array(s.pos),
                joints: s.joints,
                weights: s.weights,
                levers: s
                    .levers
                    .iter()
                    .map(|&(k, v)| (k, V3::from_array(v)))
                    .collect(),
            });
        }

        for s in rear_samples {
            let id = solver.rear_samples.len();
            if (1.0..1.48).contains(&s.pos[1]) {
                solver.rear_guides.push(id);
            }
            solver.rear_samples.push(InternalSample {
                pos: V3::from_array(s.pos),
                joints: s.joints,
                weights: s.weights,
                levers: s
                    .levers
                    .iter()
                    .map(|&(k, v)| (k, V3::from_array(v)))
                    .collect(),
            });
        }

        solver
    }

    /// Builds a [`HairContactSolver`] directly from a [`BevyRigBlueprint`],
    /// excluding stencil/VFX helper slots and hair-weighted body ornaments.
    #[must_use]
    pub fn from_rig_blueprint(blueprint: &BevyRigBlueprint, unit_scale_to_meters: f32) -> Self {
        let scale = if unit_scale_to_meters.is_finite() && unit_scale_to_meters > 0.0 {
            unit_scale_to_meters
        } else {
            1.0
        };

        let mut chest_joint = None;
        let mut hair_bones: Vec<(usize, String, Option<usize>, V3)> = Vec::new();
        for b in &blueprint.skeleton.bones {
            let lower = format!("{} {}", b.name, b.name_en).to_ascii_lowercase();
            if chest_joint.is_none()
                && (lower.contains("chest")
                    || lower.contains("upper_body")
                    || b.name == "\u{4e0a}\u{534a}\u{8eab}2")
            {
                chest_joint = Some(b.index);
            }
            if b.tags.contains(&SemanticTag::HairChain) || lower.contains("hair") {
                let p = b.bind_translation;
                hair_bones.push((
                    b.index,
                    b.name_en.clone(),
                    b.parent,
                    V3::new(p[0] * scale, p[1] * scale, p[2] * scale),
                ));
            }
        }

        let mut strand_specs: Vec<HairStrandSpec> = Vec::with_capacity(hair_bones.len());
        let mut joint_to_strand: BTreeMap<usize, usize> = BTreeMap::new();
        let mut rear_joints: BTreeSet<usize> = BTreeSet::new();

        for (joint, name, parent_bone, root) in &hair_bones {
            let parent_strand = parent_bone.and_then(|p| joint_to_strand.get(&p).copied());
            let lower = name.to_ascii_lowercase();
            let is_front =
                lower.contains("hairf") || lower.contains("front") || lower.contains("bang");
            let is_back = lower.contains("hairb")
                || lower.contains("back")
                || lower.contains("rear")
                || lower.contains("tail");
            let is_side =
                lower.contains("hairl") || lower.contains("hairr") || lower.contains("side");

            let (frequency, inertia, max_swing, tip_len) = if is_front {
                (36.0, 0.15, 0.14, 0.033)
            } else if is_back {
                (12.0 + (root.y - 0.6).max(0.0) * 8.0, 0.32, 0.36, 0.15)
            } else {
                (23.0, 0.40, 0.26, 0.066)
            };

            let link = hair_bones
                .iter()
                .filter(|b| b.2 == Some(*joint))
                .map(|b| b.3.sub(*root))
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| {
                    let prev_axis =
                        parent_strand.map_or(V3::NEG_Y, |p| V3::from_array(strand_specs[p].axis));
                    prev_axis.scale(tip_len)
                });

            let support = if is_side {
                if parent_strand.is_some() {
                    HairSupportZoneKind::Chest
                } else {
                    HairSupportZoneKind::Temple
                }
            } else if is_back {
                rear_joints.insert(*joint);
                HairSupportZoneKind::Back
            } else {
                HairSupportZoneKind::Head
            };

            let idx = strand_specs.len();
            joint_to_strand.insert(*joint, idx);
            strand_specs.push(HairStrandSpec {
                joint: *joint,
                parent: parent_strand,
                root: root.to_array(),
                axis: link.normalize_or(V3::NEG_Y).to_array(),
                length: link.length().max(0.001),
                frequency,
                inertia,
                max_swing,
                support,
            });
        }

        let face_stencil: BTreeSet<usize> = blueprint
            .extraction
            .face_stencil_materials
            .iter()
            .copied()
            .collect();
        let eye_hi: BTreeSet<usize> = blueprint
            .extraction
            .eye_highlight_materials
            .iter()
            .copied()
            .collect();

        let mut body_triangles: Vec<[[f32; 3]; 3]> = Vec::new();
        let mut front_samples: Vec<HairSkinSample> = Vec::new();
        let mut rear_samples: Vec<HairSkinSample> = Vec::new();

        for sub in &blueprint.mesh.submeshes {
            if is_helper_submesh_slot(sub, &face_stencil, &eye_hi).is_some() {
                continue;
            }
            let start = sub.index_start as usize;
            let end = start.saturating_add(sub.index_count as usize);
            let Some(slice) = blueprint.mesh.indices.get(start..end) else {
                continue;
            };
            let is_hair_mat = sub.tags.contains(&SemanticTag::HairChain);
            if is_hair_mat {
                let mut seen = BTreeSet::new();
                for &vi in slice {
                    let vi = vi as usize;
                    if !seen.insert(vi)
                        || vi >= blueprint.mesh.positions.len()
                        || vi >= blueprint.mesh.joint_indices.len()
                        || vi >= blueprint.mesh.joint_weights.len()
                    {
                        continue;
                    }
                    let raw = blueprint.mesh.positions[vi];
                    let pos = [raw[0] * scale, raw[1] * scale, raw[2] * scale];
                    let joints = blueprint.mesh.joint_indices[vi];
                    let weights = blueprint.mesh.joint_weights[vi];
                    let is_back = joints
                        .iter()
                        .zip(weights)
                        .any(|(&j, w)| w > 0.0 && rear_joints.contains(&(j as usize)));
                    if !is_back && pos[1] > 1.45 {
                        continue;
                    }
                    let levers = build_sample_levers(
                        V3::from_array(pos),
                        joints,
                        weights,
                        &strand_specs,
                        &joint_to_strand,
                    );
                    if levers.is_empty() {
                        continue;
                    }
                    let sample = HairSkinSample {
                        pos,
                        joints,
                        weights,
                        levers,
                    };
                    if is_back {
                        rear_samples.push(sample);
                    } else {
                        front_samples.push(sample);
                    }
                }
            } else {
                for tri in slice.as_chunks::<3>().0 {
                    let [i0, i1, i2] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                    if i0 >= blueprint.mesh.positions.len()
                        || i1 >= blueprint.mesh.positions.len()
                        || i2 >= blueprint.mesh.positions.len()
                    {
                        continue;
                    }
                    // Exclude ornaments weighted to rear hair links.
                    let movable = [i0, i1, i2].iter().any(|&vi| {
                        let (Some(ji), Some(jw)) = (
                            blueprint.mesh.joint_indices.get(vi),
                            blueprint.mesh.joint_weights.get(vi),
                        ) else {
                            return false;
                        };
                        ji.iter()
                            .zip(jw)
                            .any(|(&j, &w)| w > 0.0 && rear_joints.contains(&(j as usize)))
                    });
                    if movable {
                        continue;
                    }
                    let map_p = |idx: usize| {
                        let p = blueprint.mesh.positions[idx];
                        [p[0] * scale, p[1] * scale, p[2] * scale]
                    };
                    body_triangles.push([map_p(i0), map_p(i1), map_p(i2)]);
                }
            }
        }

        Self::from_geometry(
            strand_specs,
            chest_joint,
            &body_triangles,
            &front_samples,
            &rear_samples,
        )
    }

    /// Resets the spring accumulator and offsets so the next call snaps cleanly.
    pub fn reset(&mut self) {
        self.last_state = None;
        self.remainder_ms = 0.0;
        self.angular_velocity = V3::ZERO;
        for s in &mut self.strands {
            s.offset = V3::ZERO;
            s.velocity = V3::ZERO;
        }
    }

    /// Read-only access to strand specifications.
    #[must_use]
    pub fn strands(&self) -> Vec<&HairStrandSpec> {
        self.strands.iter().map(|s| &s.spec).collect()
    }

    /// Read-only access to the front 1 mm flood-filled torso depth grid.
    #[must_use]
    pub fn front_grid(&self) -> &GarmentDepthGrid {
        &self.front_grid
    }

    /// Read-only access to the rear 1 mm shoulder-tapered torso depth grid.
    #[must_use]
    pub fn rear_grid(&self) -> &GarmentDepthGrid {
        &self.rear_grid
    }

    /// Total number of 120 Hz spring substeps executed.
    #[must_use]
    pub fn substep_count(&self) -> u64 {
        self.substep_count
    }

    /// Total number of timestamp-gap or large-jump hitch resets triggered.
    #[must_use]
    pub fn hitch_reset_count(&self) -> u64 {
        self.hitch_reset_count
    }

    /// Exact triangle-level signed Z clearance against stationary torso triangles
    /// in the local 10x10 mm tile containing `p`.
    #[must_use]
    pub fn exact_torso_gap(&self, p: [f32; 3]) -> Option<f32> {
        self.exact_gap_v3(V3::from_array(p))
    }

    fn exact_gap_v3(&self, p: V3) -> Option<f32> {
        if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
            return None;
        }
        let (x, y) = GarmentDepthGrid::grid_coords(p);
        if !(0.0..HAIR_GRID_WIDTH as f32).contains(&x)
            || !(0.0..HAIR_GRID_HEIGHT as f32).contains(&y)
        {
            return None;
        }
        let tile_idx = grid_tile_index(
            x as usize / HAIR_GRID_TILE_SIZE,
            y as usize / HAIR_GRID_TILE_SIZE,
        );
        self.triangles[tile_idx]
            .iter()
            .filter_map(|&[a, b, c]| {
                let u = b.sub(a);
                let v = c.sub(a);
                let w = p.sub(a);
                let det = u.cross(v).z;
                if !det.is_finite() || det.abs() < 1.0e-12 {
                    return None;
                }
                let s = w.cross(v).z / det;
                let t = u.cross(w).z / det;
                if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
                    let gap = w.z - s * u.z - t * v.z;
                    gap.is_finite().then_some(gap)
                } else {
                    None
                }
            })
            .min_by(f32::total_cmp)
    }

    /// Advances the fixed 120 Hz damped spring integrator.
    ///
    /// Returns `true` if a hitch reset fired (first frame, negative delta,
    /// timestamp gap `> 100 ms`, or abrupt rotation jump).
    pub fn advance_springs(&mut self, now_ms: f64, head_xyzw: [f32; 4]) -> bool {
        let head = Q4::from_array(head_xyzw).normalize();
        let previous = if now_ms.is_finite() {
            self.last_state.replace((now_ms, head))
        } else {
            self.last_state
        };
        let (then, from) = previous.unwrap_or((now_ms, head));
        let elapsed = now_ms - then;
        if previous.is_none()
            || !now_ms.is_finite()
            || !elapsed.is_finite()
            || !(0.0..=HAIR_GAP_RESET_MS).contains(&elapsed)
            || from.dot(head).abs() < 0.92
        {
            self.simulated_head = head;
            self.angular_velocity = V3::ZERO;
            self.remainder_ms = 0.0;
            for s in &mut self.strands {
                s.offset = V3::ZERO;
                s.velocity = V3::ZERO;
            }
            if previous.is_some() {
                self.hitch_reset_count = self.hitch_reset_count.saturating_add(1);
            }
            return true;
        }

        self.remainder_ms += elapsed;
        while self.remainder_ms + 1.0e-8 >= HAIR_SOLVER_STEP_MS {
            self.remainder_ms -= HAIR_SOLVER_STEP_MS;
            let frac = if elapsed > 0.0 {
                (1.0 - self.remainder_ms / elapsed).clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            let pose = from.slerp(head, frac);
            let omega = self
                .simulated_head
                .conjugate()
                .mul_q(pose)
                .to_scaled_axis()
                .scale(1.0 / HAIR_SOLVER_DT);
            let impulse = self
                .angular_velocity
                .sub(omega)
                .clamp_length_max(MAX_SPRING_IMPULSE);
            self.angular_velocity = omega;
            self.simulated_head = pose;
            for s in &mut self.strands {
                let w = s.spec.frequency;
                let accel = s.offset.scale(w).add(s.velocity.scale(1.25));
                s.velocity = s
                    .velocity
                    .add(impulse.scale(s.spec.inertia))
                    .sub(accel.scale(w * HAIR_SOLVER_DT));
                s.offset = s
                    .offset
                    .add(s.velocity.scale(HAIR_SOLVER_DT))
                    .clamp_length_max(s.spec.max_swing);
                let energy = s.offset.length_squared()
                    + s.velocity.length_squared() * HAIR_SOLVER_DT * HAIR_SOLVER_DT;
                if energy < 1.0e-12 && s.velocity.length_squared() < 1.0e-10 {
                    s.offset = V3::ZERO;
                    s.velocity = V3::ZERO;
                }
            }
            self.substep_count = self.substep_count.saturating_add(1);
        }
        false
    }

    /// Computes shoulder-drape target point for a front chest-supported link.
    fn front_target(&self, s: &StrandState, pivot: V3, head: Q4) -> V3 {
        let bind = s.root.add(s.axis.scale(s.spec.length));
        let load = (head.to_scaled_axis().length() / 0.65).min(1.0);
        let mut goal = bind;
        goal.x += 0.1 * (pivot.x - s.root.x);
        let tilt = head.mul_v(V3::X).y;
        let sign = if bind.x >= 0.0 { 1.0 } else { -1.0 };
        let slide = (-tilt * sign / 0.38).clamp(0.0, 1.0);
        let reach = ((pivot.y - 1.395) / 0.025).clamp(0.0, 1.0);
        let inward = slide * 0.048 * reach;
        goal.x -= sign * inward.min((bind.x.abs() - 0.045).max(0.0));
        if s.root.y > 1.44 {
            goal.x = goal.x.abs().max(bind.x.abs().min(0.0562)) * sign;
        }
        let raised = (tilt * sign / 0.38).clamp(0.0, 1.0);
        if s.root.y < 1.44 && bind.x.abs() < 0.10 {
            goal.x *= 1.0 - raised * 0.79 + slide * 0.17;
        }
        if bind.y < 1.28 {
            goal.x *= 1.0 - 0.707 * load;
        }
        let max_dx = s.spec.length * 0.64;
        goal.x = pivot.x + (goal.x - pivot.x).clamp(-max_dx, max_dx);
        let radius = (s.spec.length * s.spec.length - (goal.x - pivot.x).powi(2))
            .max(0.0)
            .sqrt();
        let mut low = pivot.z - radius * 0.65;
        let mut high = pivot.z + radius * 0.94;
        for _ in 0..8 {
            let z = (low + high) * 0.5;
            let y = pivot.y - (radius * radius - (z - pivot.z).powi(2)).max(0.0).sqrt();
            let depth = self.front_grid.depth([goal.x, y, z]);
            if z < depth + 0.011 {
                low = z;
            } else {
                high = z;
            }
        }
        let follow = if s.root.y > 1.44 { 0.586 } else { 1.0 };
        goal.z += (high - goal.z) * load * follow;
        goal
    }

    fn solve_back(&mut self, palette: &mut [M4]) {
        for _ in 0..REAR_SOLVER_PASSES {
            self.corrections.fill(0.0);
            let mut touched = false;
            for &id in &self.rear_guides {
                let sample = &self.rear_samples[id];
                let p = sample.skinned(palette);
                if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                    continue;
                }
                let (gx, gy) = GarmentDepthGrid::grid_coords(p);
                let outside = (-gx).max(gx - (HAIR_GRID_WIDTH - 1) as f32).max(0.0)
                    + (-gy).max(gy - (HAIR_GRID_HEIGHT - 1) as f32).max(0.0);
                let gap = -p.z - self.rear_grid.depth(p.to_array())
                    + outside * HAIR_GRID_CELL_M * SHOULDER_EDGE_SLOPE_MM_PER_MM
                    + (p.y - 1.405).max(0.0) * 5.0;
                if !gap.is_finite() || gap >= REAR_CLEARANCE_M {
                    continue;
                }
                let mut error = REAR_CLEARANCE_M - gap;
                let mut norm = 0.0001_f32;
                for &(i, v) in &sample.levers {
                    let d = -palette[self.strands[i].spec.joint].transform_vector3(v).y;
                    norm += d * d;
                    error -= d * self.corrections[i];
                }
                if !norm.is_finite() || norm <= 1.0e-12 || !error.is_finite() || error <= 0.0 {
                    continue;
                }
                touched = true;
                for &(i, v) in &sample.levers {
                    let d = -palette[self.strands[i].spec.joint].transform_vector3(v).y;
                    self.corrections[i] += 0.8 * error * d / norm;
                }
            }
            if !touched {
                break;
            }
            for &i in &self.rear_links {
                let s = &self.strands[i];
                let m = palette[s.spec.joint];
                let parent = s
                    .spec
                    .parent
                    .map_or(m, |j| palette[self.strands[j].spec.joint]);
                let pivot = parent.transform_point3(s.root);
                let turn = M4::from_rotation_x(self.corrections[i].clamp(-0.2, 0.2));
                let mut rotated = turn.mul_m(m);
                let offset = pivot.sub(rotated.transform_vector3(s.root));
                rotated.c[3] = [offset.x, offset.y, offset.z, 1.0];
                palette[s.spec.joint] = rotated;
            }
        }
    }

    fn solve_front(&mut self, palette: &mut [M4], head: Q4) {
        let engagement = (head.to_scaled_axis().length() / 0.45).min(1.0);
        if engagement == 0.0 || self.front_links.is_empty() {
            return;
        }
        for pass in 0..FRONT_SOLVER_PASSES {
            let verify = pass >= FRONT_VERIFY_START_PASS;
            let mut touched = false;
            self.corrections.fill(0.0);
            for &id in &self.front_guides {
                let sample = &self.front_samples[id];
                let p = sample.skinned(palette);
                if !p.x.is_finite()
                    || !p.y.is_finite()
                    || !p.z.is_finite()
                    || p.y > 1.405
                    || (!verify && sample.pos.y > 1.41)
                {
                    continue;
                }
                let pull = ((1.38 - p.y) / 0.035).clamp(0.0, 1.0);
                let gap = if verify {
                    let Some(g) = self.exact_gap_v3(p) else {
                        continue;
                    };
                    if g > EXACT_VERIFY_TRIGGER_M {
                        continue;
                    }
                    g
                } else {
                    p.z - self.front_grid.depth(p.to_array())
                };
                if !gap.is_finite() {
                    continue;
                }
                let slope = ((self.front_grid.depth([p.x, p.y + 0.004, p.z])
                    - self.front_grid.depth([p.x, p.y - 0.004, p.z]))
                    / 0.008)
                    .clamp(-1.6, 1.6);
                let mut change = 0.0_f32;
                let mut norm = 0.0001_f32;
                for &(idx, v) in &sample.levers {
                    let arm = palette[self.strands[idx].spec.joint].transform_vector3(v);
                    let d = arm.y + slope.min(0.0) * arm.z.max(0.0);
                    norm += d * d;
                    change += d * self.corrections[idx];
                }
                if !norm.is_finite() || norm <= 1.0e-12 {
                    continue;
                }
                let clearance = if verify {
                    EXACT_VERIFY_CLEARANCE_M
                } else {
                    FRONT_CLEARANCE_M
                };
                let error = clearance - gap - change;
                let rate = if error > 0.0 {
                    0.75
                } else if pass < FRONT_EARLY_PULL_PASSES {
                    0.0255 * engagement * pull
                } else {
                    continue;
                };
                touched = true;
                for &(idx, v) in &sample.levers {
                    let arm = palette[self.strands[idx].spec.joint].transform_vector3(v);
                    let d = arm.y + slope.min(0.0) * arm.z.max(0.0);
                    self.corrections[idx] += rate * error * d / norm;
                }
            }
            if verify && !touched {
                break;
            }
            for &i in &self.front_links {
                let s = &self.strands[i];
                let Some(parent_idx) = s.spec.parent else {
                    continue;
                };
                let pivot = palette[self.strands[parent_idx].spec.joint].transform_point3(s.root);
                let cur_axis = palette[s.spec.joint].transform_vector3(s.axis);
                let mut next_axis =
                    Q4::from_rotation_x(self.corrections[i].clamp(-0.3, 0.3)).mul_v(cur_axis);
                next_axis.y = next_axis.y.min(-0.2);
                let rot = Q4::from_rotation_arc(s.axis, next_axis.normalize_or(s.axis));
                palette[s.spec.joint] =
                    M4::from_rotation_translation(rot, pivot.sub(rot.mul_v(s.root)));
            }
        }
    }

    /// Evaluates one frame of the 120 Hz spring simulation and torso contact
    /// solver in place over a column-major joint matrix palette.
    pub fn apply(&mut self, now_ms: f64, head_xyzw: [f32; 4], palette: &mut [Mat4Cols]) {
        self.apply_with_head_pose(now_ms, head_xyzw, palette);
    }

    /// Full solver pass returning `true` if a hitch reset occurred on this frame.
    pub fn apply_with_head_pose(
        &mut self,
        now_ms: f64,
        head_xyzw: [f32; 4],
        palette: &mut [Mat4Cols],
    ) -> bool {
        let reset_fired = self.advance_springs(now_ms, head_xyzw);
        let head = Q4::from_array(head_xyzw).normalize();
        let chest = self
            .chest_joint
            .and_then(|i| palette.get(i).copied())
            .map(M4::from_cols)
            .filter(|m| m.is_finite())
            .unwrap_or(M4::IDENTITY);
        let inv_chest = chest.inverse_rigid();
        let head_local = Q4::from_mat4(&chest).conjugate().mul_q(head).normalize();

        // Write updated strand matrices in parent-first order.
        for i in 0..self.strands.len() {
            let s = &self.strands[i];
            if s.spec.joint >= palette.len() {
                continue;
            }
            let base = M4::from_cols(palette[s.spec.joint]);
            let parent = s
                .spec
                .parent
                .and_then(|p| palette.get(self.strands[p].spec.joint).copied())
                .map_or(base, M4::from_cols);
            let pivot = parent.transform_point3(s.root);

            // Lower rear cascade gravity blend: <= 4% of skull rotation below 1.32 m.
            let follow = if s.spec.support == HairSupportZoneKind::Back {
                let scalp = ((s.root.y - LOWER_CASCADE_COLLAR_HEIGHT_M) / 0.20).clamp(0.0, 1.0);
                let weight = LOWER_CASCADE_MAX_HEAD_BLEND + 0.68 * scalp * scalp;
                Q4::IDENTITY.slerp(head, weight)
            } else {
                head
            };

            let rest = follow.mul_v(s.axis);
            let lever = s
                .root
                .sub(V3::new(0.0, 1.443, 0.0))
                .scale(1.0 / s.spec.length);
            let lag = s
                .offset
                .cross(s.axis.add(lever.clamp_length_max(2.5).scale(0.65)));
            let mut direction = follow.mul_v(s.axis.add(lag).normalize_or(s.axis));

            if s.spec.support == HairSupportZoneKind::Back && s.spec.parent.is_some() {
                let drift = (s.root.z - inv_chest.transform_point3(pivot).z).min(0.0);
                direction = direction
                    .add(
                        chest
                            .z_axis_vec3()
                            .scale((drift / s.spec.length).max(-0.32)),
                    )
                    .normalize_or(rest);
            }

            if s.spec.support == HairSupportZoneKind::Chest {
                let local_pivot = inv_chest.transform_point3(pivot);
                let target = chest.transform_point3(self.front_target(s, local_pivot, head_local));
                let mut delta = target.sub(pivot);
                let horiz = delta.x * delta.x + delta.z * delta.z;
                delta.y = -(s.spec.length * s.spec.length - horiz)
                    .max(0.0)
                    .sqrt()
                    .max(0.45 * s.spec.length);
                let axis = delta
                    .add(lag.scale(s.spec.length * 0.15))
                    .normalize_or(s.axis);
                let rot = Q4::from_rotation_arc(s.axis, axis);
                palette[s.spec.joint] =
                    M4::from_rotation_translation(rot, pivot.sub(rot.mul_v(s.root))).to_cols();
                continue;
            }

            if s.spec.support == HairSupportZoneKind::Temple {
                let bend = (head.to_scaled_axis().length() - 0.45).clamp(0.0, 1.0);
                let sign = if s.root.x >= 0.0 { 1.0 } else { -1.0 };
                direction = head.mul_v(
                    s.axis
                        .add(lag.scale(0.25))
                        .add(V3::new(sign, 0.0, 0.6).scale(bend * 0.15))
                        .normalize_or(s.axis),
                );
                let end = inv_chest.transform_point3(pivot.add(direction.scale(s.spec.length)));
                direction = direction
                    .add(
                        chest
                            .z_axis_vec3()
                            .scale((1.42 - end.y).max(0.0) * 0.75 / s.spec.length),
                    )
                    .normalize_or(rest);
            }

            let end = pivot.add(direction.scale(s.spec.length));
            let local_end = inv_chest.transform_point3(end);
            if local_end.y > 1.22 {
                let bind_end = s.root.add(s.axis.scale(s.spec.length));
                let skull = V3::new(0.0, 1.507, 0.005);
                let neck = |v: V3| V3::new(0.0, v.y.clamp(1.34, 1.445), -0.009);
                let shoulder = |v: V3| V3::new(v.x.clamp(-0.115, 0.115), 1.321, -0.01);
                for (center, bind_center, radius) in [
                    (base.transform_point3(skull), skull, 0.087_f32),
                    (
                        chest.transform_point3(neck(local_end)),
                        neck(bind_end),
                        0.056,
                    ),
                    (
                        chest.transform_point3(shoulder(local_end)),
                        shoulder(bind_end),
                        0.071,
                    ),
                ] {
                    let sep = pivot.add(direction.scale(s.spec.length)).sub(center);
                    let clearance = radius.min(bind_end.distance(bind_center));
                    if sep.length_squared() < clearance * clearance {
                        direction = center
                            .add(sep.normalize_or(rest).scale(clearance))
                            .sub(pivot)
                            .normalize_or(rest);
                    }
                }
            }

            let swing = Q4::from_rotation_arc(rest, direction)
                .to_scaled_axis()
                .clamp_length_max(s.spec.max_swing);
            let rot = Q4::from_scaled_axis(swing).mul_q(follow);
            palette[s.spec.joint] =
                M4::from_rotation_translation(rot, pivot.sub(rot.mul_v(s.root))).to_cols();
        }

        // Convert to chest-local frame for torso grid and triangle-level solves.
        self.local_palette.clear();
        self.local_palette
            .extend(palette.iter().map(|m| inv_chest.mul_m(M4::from_cols(*m))));
        let mut local = std::mem::take(&mut self.local_palette);
        self.solve_back(&mut local);
        self.solve_front(&mut local, head_local);
        for s in &self.strands {
            if s.spec.joint < palette.len() && s.spec.joint < local.len() {
                palette[s.spec.joint] = chest.mul_m(local[s.spec.joint]).to_cols();
            }
        }
        self.local_palette = local;
        reset_fired
    }

    /// Evaluates pivot attachment continuity and exact segment-length preservation.
    #[must_use]
    pub fn check_attachment_and_lengths(
        &self,
        palette: &[Mat4Cols],
        head_joint_matrix: Mat4Cols,
    ) -> RigAttachmentMetrics {
        let mut max_pivot_error_m = 0.0_f32;
        let mut max_length_error_m = 0.0_f32;
        let mut all_finite = true;
        let head_m = M4::from_cols(head_joint_matrix);

        for s in &self.strands {
            let Some(m_cols) = palette.get(s.spec.joint) else {
                continue;
            };
            let m = M4::from_cols(*m_cols);
            all_finite &= m.is_finite();
            let parent = s
                .spec
                .parent
                .and_then(|p| palette.get(self.strands[p].spec.joint).copied())
                .map_or(head_m, M4::from_cols);
            let p_err = m
                .transform_point3(s.root)
                .distance(parent.transform_point3(s.root));
            max_pivot_error_m = max_pivot_error_m.max(p_err);

            let seg = m.transform_vector3(s.axis.scale(s.spec.length)).length();
            max_length_error_m = max_length_error_m.max((seg - s.spec.length).abs());
        }

        RigAttachmentMetrics {
            max_pivot_error_m,
            max_length_error_m,
            all_finite,
        }
    }
}

fn build_sample_levers(
    pos: V3,
    joints: [u16; 4],
    weights: [f32; 4],
    strands: &[HairStrandSpec],
    joint_to_strand: &BTreeMap<usize, usize>,
) -> Vec<(usize, [f32; 3])> {
    let mut levers: Vec<(usize, V3)> = Vec::new();
    for (&j, &w) in joints.iter().zip(&weights) {
        if w <= 0.0 {
            continue;
        }
        let mut end = pos;
        let mut link = joint_to_strand.get(&(j as usize)).copied();
        while let Some(i) = link {
            let s = &strands[i];
            if !matches!(
                s.support,
                HairSupportZoneKind::Chest | HairSupportZoneKind::Back
            ) {
                break;
            }
            let root = V3::from_array(s.root);
            let lever = end.sub(root).scale(w);
            if let Some((_, acc)) = levers.iter_mut().find(|(k, _)| *k == i) {
                *acc = acc.add(lever);
            } else {
                levers.push((i, lever));
            }
            end = root;
            link = s.parent;
        }
    }
    levers.into_iter().map(|(k, v)| (k, v.to_array())).collect()
}

// ---------------------------------------------------------------------------
// Deterministic Silhouette Gap Auditor
// ---------------------------------------------------------------------------

/// Configuration for the deterministic oblique silhouette gap auditor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SilhouetteGapAuditConfig {
    /// First scanline row inspected in viewport pixels (default `360`).
    pub first_row: usize,
    /// Exclusive end scanline row inspected in viewport pixels (default `470`).
    pub end_row: usize,
    /// Oblique camera yaw rotation around Y in radians (default `0.95`).
    pub yaw_camera_rad: f32,
    /// Projection scale in pixels per meter (default `1125.0`).
    pub scale_px_per_m: f32,
    /// Vertical model-space center mapped to row 0 offset (default `1.362 m`).
    pub center_y_m: f32,
    /// Gap threshold in pixels (default `3`).
    pub threshold_px: usize,
    /// Maximum allowed consecutive rows strictly exceeding `threshold_px` (default `10`).
    pub max_consecutive_rows: usize,
}

impl Default for SilhouetteGapAuditConfig {
    fn default() -> Self {
        Self {
            first_row: 360,
            end_row: 470,
            yaw_camera_rad: 0.95,
            scale_px_per_m: 1125.0,
            center_y_m: 1.362,
            threshold_px: GAP_AUDIT_THRESHOLD_PX,
            max_consecutive_rows: GAP_AUDIT_MAX_CONSECUTIVE_ROWS,
        }
    }
}

/// Deterministic silhouette gap audit result across chest scanlines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SilhouetteGapAuditReport {
    /// Widest observed background gap in pixels across covered rows.
    pub max_gap_px: usize,
    /// Longest run of consecutive rows with gap strictly `> threshold_px`.
    pub longest_consecutive_over_threshold: usize,
    /// Number of rows with both torso and hair lock coverage.
    pub covered_rows: usize,
    /// Applied pixel threshold.
    pub threshold_px: usize,
    /// Exclusive upper limit on consecutive rows over threshold.
    pub max_consecutive_rows: usize,
    /// Pass verdict: `covered_rows > 0 && longest_consecutive_over_threshold < max_consecutive_rows`.
    pub passed: bool,
    /// Per-row measured gap in pixels for the inspected band.
    pub row_gaps_px: Vec<usize>,
}

/// Audits background silhouette gap pixels between stationary/posed torso
/// triangles and projected hair-lock triangles across chest scanlines.
#[must_use]
pub fn audit_silhouette_gap(
    torso_tris: &[[[f32; 3]; 3]],
    hair_lock_tris: &[[[f32; 3]; 3]],
    config: &SilhouetteGapAuditConfig,
) -> SilhouetteGapAuditReport {
    let row_count = config.end_row.saturating_sub(config.first_row);
    if !config.scale_px_per_m.is_finite()
        || !config.yaw_camera_rad.is_finite()
        || !config.center_y_m.is_finite()
    {
        return SilhouetteGapAuditReport {
            max_gap_px: 0,
            longest_consecutive_over_threshold: 0,
            covered_rows: 0,
            threshold_px: config.threshold_px,
            max_consecutive_rows: config.max_consecutive_rows,
            passed: false,
            row_gaps_px: vec![0; row_count],
        };
    }
    let mut torso_right = vec![f32::NEG_INFINITY; row_count];
    let mut hair_left = vec![f32::INFINITY; row_count];
    let (sin_y, cos_y) = config.yaw_camera_rad.sin_cos();

    let project = |p: [f32; 3]| -> (f32, f32) {
        let sx = (p[0] * cos_y + p[2] * sin_y) * config.scale_px_per_m;
        let sy = (config.center_y_m - p[1]) * config.scale_px_per_m + 360.0;
        (sx, sy)
    };

    let mut rasterize = |tris: &[[[f32; 3]; 3]], is_torso: bool| {
        for tri in tris {
            if !tri.iter().flatten().all(|v| v.is_finite()) {
                continue;
            }
            let pts = [project(tri[0]), project(tri[1]), project(tri[2])];
            for e in 0..3 {
                let (ax, ay) = pts[e];
                let (bx, by) = pts[(e + 1) % 3];
                let dy = by - ay;
                if dy.abs() < 1.0e-6 {
                    continue;
                }
                let y0 = (ay.min(by) - 0.5).ceil();
                let y1 = (ay.max(by) - 0.5).floor();
                let start_row = (y0.max(config.first_row as f32)) as usize;
                let end_row = (y1.min((config.end_row.saturating_sub(1)) as f32)) as usize;
                if y1 < config.first_row as f32 || start_row > end_row || end_row >= config.end_row
                {
                    continue;
                }
                for row in start_row..=end_row {
                    let t = (row as f32 + 0.5 - ay) / dy;
                    if !(0.0..=1.0).contains(&t) {
                        continue;
                    }
                    let x = ax + (bx - ax) * t;
                    let idx = row - config.first_row;
                    if is_torso {
                        torso_right[idx] = torso_right[idx].max(x);
                    } else {
                        hair_left[idx] = hair_left[idx].min(x);
                    }
                }
            }
        }
    };

    rasterize(torso_tris, true);
    rasterize(hair_lock_tris, false);

    let mut max_gap_px = 0usize;
    let mut longest = 0usize;
    let mut run = 0usize;
    let mut covered_rows = 0usize;
    let mut row_gaps_px = Vec::with_capacity(row_count);

    for (&body_x, &lock_x) in torso_right.iter().zip(&hair_left) {
        if body_x.is_finite() && lock_x.is_finite() {
            covered_rows += 1;
            let raw = (lock_x - body_x).max(0.0);
            let gap_px = raw.round() as usize;
            row_gaps_px.push(gap_px);
            max_gap_px = max_gap_px.max(gap_px);
            if gap_px > config.threshold_px {
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0;
            }
        } else {
            row_gaps_px.push(0);
            run = 0;
        }
    }

    let passed = covered_rows > 0 && longest < config.max_consecutive_rows;
    SilhouetteGapAuditReport {
        max_gap_px,
        longest_consecutive_over_threshold: longest,
        covered_rows,
        threshold_px: config.threshold_px,
        max_consecutive_rows: config.max_consecutive_rows,
        passed,
        row_gaps_px,
    }
}

// ---------------------------------------------------------------------------
// PMX -> Tabletop / Stage3D Summon Rig Bridge
// ---------------------------------------------------------------------------

/// Reason a PMX submesh slot was automatically stripped during conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperStripReason {
    /// Tagged `SemanticTag::FaceStencil` or listed in `face_stencil_materials`.
    FaceStencil,
    /// Tagged `SemanticTag::EyeHighlight` or listed in `eye_highlight_materials`.
    EyeHighlight,
    /// Named mask/stencil/expression overlay slot (e.g., `Face_Mask`).
    MaskSlot,
    /// Named VFX/effect helper slot (e.g., `Effect_01`, `Effect_05`).
    EffectSlot,
}

/// Record describing a stripped stencil or VFX helper submesh slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrippedSubmeshSlot {
    /// Original PMX material index.
    pub material_index: usize,
    /// Raw PMX material name.
    pub name: String,
    /// English PMX material name.
    pub name_en: String,
    /// Triangle index count stripped from renderable submeshes.
    pub index_count: u32,
    /// Deterministic strip reason.
    pub reason: HelperStripReason,
}

/// Retained semantic material slot binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmxMaterialBinding {
    /// Original PMX material index.
    pub material_index: usize,
    /// Raw PMX material name.
    pub name: String,
    /// English PMX material name.
    pub name_en: String,
    /// First triangle index in the blueprint index buffer.
    pub index_start: u32,
    /// Number of triangle indices in this slot.
    pub index_count: u32,
    /// Relative primary texture path if declared.
    pub texture_path: Option<String>,
    /// True when the material requires alpha cutout/blend handling.
    pub alpha_cutout_hint: bool,
    /// True when backface culling is disabled.
    pub double_sided: bool,
    /// Sorted semantic classification tags.
    pub tags: Vec<SemanticTag>,
}

/// Extracted hair spring-chain binding derived from PMX rigid bodies and joints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmxHairChainBinding {
    /// Stable deterministic chain identifier.
    pub chain_id: String,
    /// PMX rigid body indices belonging to this chain.
    pub rigid_body_indices: Vec<usize>,
    /// PMX spring joint indices linking this chain.
    pub joint_indices: Vec<usize>,
    /// Optional skeleton bone index anchoring this chain.
    pub anchor_bone_index: Option<usize>,
    /// Node count clamped to the tabletop arena budget.
    pub node_count: usize,
}

/// Extracted cloth/skirt physics binding derived from PMX rigid bodies and joints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmxPhysicsBinding {
    /// Stable deterministic binding identifier.
    pub chain_id: String,
    /// Dominant semantic tag for this physics group.
    pub dominant_tag: SemanticTag,
    /// PMX rigid body indices belonging to this group.
    pub rigid_body_indices: Vec<usize>,
    /// PMX spring joint indices linking this group.
    pub joint_indices: Vec<usize>,
    /// Optional skeleton bone index anchoring this group.
    pub anchor_bone_index: Option<usize>,
}

/// Input options controlling [`pmx_blueprint_to_summon_rig`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmxSummonRigOptions {
    /// Stable Stage3D actor identifier.
    pub actor_id: String,
    /// Display name for the summoned character.
    pub display_name: String,
    /// Tabletop card object identifier.
    pub object_id: u64,
    /// Initial Stage3D blocking slot.
    pub stage_slot: StageSlot,
    /// Requested tabletop scale (clamped to `[MIN_SUMMON_SCALE, MAX_SUMMON_SCALE]`).
    pub requested_scale: f32,
    /// Optional explicit scale factor converting source PMX units to meters.
    /// When `None`, models taller than 3.5 source units are auto-normalized to ~1.65 m.
    pub unit_scale_to_meters: Option<f32>,
}

impl Default for PmxSummonRigOptions {
    fn default() -> Self {
        Self {
            actor_id: "pmx_summon".to_owned(),
            display_name: "PMX Summon".to_owned(),
            object_id: 1,
            stage_slot: StageSlot::Center,
            requested_scale: 1.0,
            unit_scale_to_meters: None,
        }
    }
}

/// Pure-data Bevy `0.20.1` tabletop/Stage3D summon rig descriptor converted from
/// an `ef_hoyo_model_catalog::BevyRigBlueprint`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmxSummonRigDescriptor {
    /// Stage3D actor identifier.
    pub actor_id: String,
    /// Raw PMX model name.
    pub model_name: String,
    /// English PMX model name.
    pub model_name_en: String,
    /// Scale factor applied to convert source coordinates to meters.
    pub unit_scale_to_meters: f32,
    /// Model height measured in raw source blueprint units.
    pub source_height_units: f32,
    /// Normalized model height in meters.
    pub scaled_height_m: f32,
    /// Validated tabletop/Stage3D summon binding.
    pub summon_binding: VrmSummonBinding,
    /// Non-helper renderable submesh slots retained after stencil/VFX stripping.
    pub retained_submeshes: Vec<PmxMaterialBinding>,
    /// Stencil and VFX helper slots stripped cleanly from the renderable rig.
    pub stripped_helper_slots: Vec<StrippedSubmeshSlot>,
    /// Extracted `HairChain` bindings.
    pub hair_chains: Vec<PmxHairChainBinding>,
    /// Extracted `SkirtCloth` bindings.
    pub skirt_cloth: Vec<PmxPhysicsBinding>,
    /// Extracted `GarterStrap` bindings.
    pub garter_straps: Vec<GarterStrapAttachment>,
    /// Extracted `SoftTissueJiggle` bone groups.
    pub soft_tissue_jiggle: Vec<JiggleBoneGroup>,
    /// Extracted `HosieryStockings` material bindings.
    pub hosiery_stockings: Vec<PmxMaterialBinding>,
    /// Extracted `AbyssalVoid` material bindings.
    pub abyssal_void_materials: Vec<PmxMaterialBinding>,
    /// Extracted tight-band skindentation zones.
    pub skindentation_zones: Vec<SkindentationZone>,
    /// Number of static collider proxies preserved for secondary motion.
    pub collider_proxy_count: usize,
    /// True when the blueprint contains at least one hair bone or hair spring chain.
    pub has_hair_contact_rig: bool,
}

/// Checks whether a submesh slot is a stencil/mask/VFX helper pass that must be
/// stripped from unlit/PBR tabletop character rigs.
#[must_use]
pub fn is_helper_submesh_slot(
    slot: &SubmeshSlot,
    face_stencil_materials: &BTreeSet<usize>,
    eye_highlight_materials: &BTreeSet<usize>,
) -> Option<HelperStripReason> {
    if face_stencil_materials.contains(&slot.material_index)
        || slot.tags.contains(&SemanticTag::FaceStencil)
    {
        return Some(HelperStripReason::FaceStencil);
    }
    if eye_highlight_materials.contains(&slot.material_index)
        || slot.tags.contains(&SemanticTag::EyeHighlight)
    {
        return Some(HelperStripReason::EyeHighlight);
    }
    let combined = format!("{} {}", slot.name, slot.name_en).to_ascii_lowercase();
    if combined.contains("face_mask")
        || combined.contains("facemask")
        || combined.contains("stencil")
        || combined.contains("expression_overlay")
        || combined.contains("alpha_overlay")
    {
        return Some(HelperStripReason::MaskSlot);
    }
    if combined.contains("effect_01")
        || combined.contains("effect_05")
        || combined.contains("effect_")
        || combined.contains("vfx_")
        || combined.contains("eye_hi")
    {
        return Some(HelperStripReason::EffectSlot);
    }
    None
}

fn to_material_binding(slot: &SubmeshSlot) -> PmxMaterialBinding {
    PmxMaterialBinding {
        material_index: slot.material_index,
        name: slot.name.clone(),
        name_en: slot.name_en.clone(),
        index_start: slot.index_start,
        index_count: slot.index_count,
        texture_path: slot.texture_path.clone(),
        alpha_cutout_hint: slot.alpha_cutout_hint,
        double_sided: slot.double_sided,
        tags: slot.tags.clone(),
    }
}

fn measure_blueprint_height(blueprint: &BevyRigBlueprint) -> f32 {
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in &blueprint.mesh.positions {
        if p[1].is_finite() {
            min_y = min_y.min(p[1]);
            max_y = max_y.max(p[1]);
        }
    }
    if min_y.is_finite() && max_y.is_finite() && max_y > min_y {
        max_y - min_y
    } else {
        1.65
    }
}

fn build_summon_spring_chains(hair_chains: &[PmxHairChainBinding]) -> Vec<SpringBoneChain> {
    let mut out = Vec::new();
    let mut budget_left = MAX_TOTAL_SPRING_BONE_NODES;
    for hc in hair_chains {
        if budget_left == 0 {
            break;
        }
        let nodes_n = hc
            .node_count
            .clamp(1, MAX_SPRING_BONE_CHAIN_NODES)
            .min(budget_left);
        let nodes = (0..nodes_n)
            .map(|i| SpringBoneNode {
                name: format!("{}_n{i:02}", hc.chain_id),
                local_offset: [0.0, -0.055, -0.004],
                hit_radius: 0.015,
            })
            .collect();
        out.push(SpringBoneChain {
            chain_id: hc.chain_id.clone(),
            root_bone: HumanoidBone::Head,
            support_zone: HairSupportZone::Back,
            stiffness: 0.42,
            drag_force: 0.35,
            gravity_power: 0.85,
            nodes,
        });
        budget_left = budget_left.saturating_sub(nodes_n);
    }
    if out.is_empty() {
        out.push(SpringBoneChain::default_chain(
            "pmx_hair_fallback_00",
            HumanoidBone::Head,
            HairSupportZone::Back,
            4,
            0.055,
        ));
    }
    out
}

/// Converts an `ef_hoyo_model_catalog::BevyRigBlueprint` into a validated
/// pure-data [`PmxSummonRigDescriptor`] ready for Bevy `0.20.1` tabletop/Stage3D.
///
/// Automatically strips `FaceStencil`, `EyeHighlight`, mask, and effect helper
/// submesh slots while preserving clean bindings for `HairChain`, `SkirtCloth`,
/// `GarterStrap`, `SoftTissueJiggle`, `HosieryStockings`, and `AbyssalVoid`.
pub fn pmx_blueprint_to_summon_rig(
    blueprint: &BevyRigBlueprint,
    options: &PmxSummonRigOptions,
) -> Result<PmxSummonRigDescriptor> {
    let source_height_units = measure_blueprint_height(blueprint);
    let unit_scale_to_meters = options.unit_scale_to_meters.unwrap_or_else(|| {
        if source_height_units > 3.5 {
            1.65 / source_height_units
        } else {
            1.0
        }
    });
    if !unit_scale_to_meters.is_finite() {
        return Err(VrmSummonError::NonFiniteValue {
            field: "unit_scale_to_meters",
        });
    }
    if unit_scale_to_meters <= 0.0 {
        return Err(VrmSummonError::OutOfRange {
            field: "unit_scale_to_meters",
            detail: format!("expected > 0.0, got {unit_scale_to_meters}"),
        });
    }
    let scaled_height_m = source_height_units * unit_scale_to_meters;

    let face_stencil_ids: BTreeSet<usize> = blueprint
        .extraction
        .face_stencil_materials
        .iter()
        .copied()
        .collect();
    let eye_highlight_ids: BTreeSet<usize> = blueprint
        .extraction
        .eye_highlight_materials
        .iter()
        .copied()
        .collect();
    let abyssal_ids: BTreeSet<usize> = blueprint
        .extraction
        .abyssal_void_materials
        .iter()
        .copied()
        .collect();

    let mut retained_submeshes = Vec::new();
    let mut stripped_helper_slots = Vec::new();
    let mut hosiery_stockings = Vec::new();
    let mut abyssal_void_materials = Vec::new();

    for slot in &blueprint.mesh.submeshes {
        if let Some(reason) = is_helper_submesh_slot(slot, &face_stencil_ids, &eye_highlight_ids) {
            stripped_helper_slots.push(StrippedSubmeshSlot {
                material_index: slot.material_index,
                name: slot.name.clone(),
                name_en: slot.name_en.clone(),
                index_count: slot.index_count,
                reason,
            });
            continue;
        }
        let binding = to_material_binding(slot);
        if slot.tags.contains(&SemanticTag::HosieryStockings) {
            hosiery_stockings.push(binding.clone());
        }
        if slot.tags.contains(&SemanticTag::AbyssalVoid)
            || abyssal_ids.contains(&slot.material_index)
        {
            abyssal_void_materials.push(binding.clone());
        }
        retained_submeshes.push(binding);
    }

    let mut hair_chains = Vec::new();
    let mut skirt_cloth = Vec::new();
    for sc in &blueprint.extraction.spring_chains {
        match sc.dominant_tag {
            SemanticTag::HairChain => {
                let node_count = sc.rigid_body_indices.len().max(1);
                hair_chains.push(PmxHairChainBinding {
                    chain_id: format!("pmx_hair_{:02}", sc.id),
                    rigid_body_indices: sc.rigid_body_indices.clone(),
                    joint_indices: sc.joint_indices.clone(),
                    anchor_bone_index: sc.anchor_bone_index,
                    node_count,
                });
            }
            SemanticTag::SkirtCloth => {
                skirt_cloth.push(PmxPhysicsBinding {
                    chain_id: format!("pmx_skirt_{:02}", sc.id),
                    dominant_tag: sc.dominant_tag,
                    rigid_body_indices: sc.rigid_body_indices.clone(),
                    joint_indices: sc.joint_indices.clone(),
                    anchor_bone_index: sc.anchor_bone_index,
                });
            }
            _ => {}
        }
    }

    let has_hair_bones = blueprint
        .skeleton
        .bones
        .iter()
        .any(|b| b.tags.contains(&SemanticTag::HairChain));
    let has_hair_contact_rig = has_hair_bones || !hair_chains.is_empty();

    let anchor = SummonCardAnchor {
        object_id: options.object_id,
        position: options.stage_slot.world_position(),
        yaw_rad: 0.0,
        requested_scale: options.requested_scale,
    };
    let spawn_transform = compute_spawn_transform(&anchor)?;
    let summon_binding = VrmSummonBinding {
        actor_id: options.actor_id.clone(),
        display_name: options.display_name.clone(),
        stage_slot: options.stage_slot,
        speaking_state: ef_vrm_stage::SpeakingState::Idle,
        skeleton: HumanoidSkeleton::standard_vrm_skeleton(1.0),
        spring_chains: build_summon_spring_chains(&hair_chains),
        spawn_transform,
    };
    validate_binding(&summon_binding)?;

    Ok(PmxSummonRigDescriptor {
        actor_id: options.actor_id.clone(),
        model_name: blueprint.model_name.clone(),
        model_name_en: blueprint.model_name_en.clone(),
        unit_scale_to_meters,
        source_height_units,
        scaled_height_m,
        summon_binding,
        retained_submeshes,
        stripped_helper_slots,
        hair_chains,
        skirt_cloth,
        garter_straps: blueprint.extraction.garter_straps.clone(),
        soft_tissue_jiggle: blueprint.extraction.jiggle_groups.clone(),
        hosiery_stockings,
        abyssal_void_materials,
        skindentation_zones: blueprint.extraction.skindentation_zones.clone(),
        collider_proxy_count: blueprint.extraction.collider_proxies.len(),
        has_hair_contact_rig,
    })
}
