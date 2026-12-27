//! Pure-Rust deterministic math, bounding-box, and PRNG primitives for
//! `bevy-any-hair`.

use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

/// 2D single-precision vector.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    /// Constructs a new `Vec2`.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Returns `true` if both components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// 3D single-precision vector.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    pub const UNIT_X: Self = Self::new(1.0, 0.0, 0.0);
    pub const UNIT_Y: Self = Self::new(0.0, 1.0, 0.0);
    pub const UNIT_Z: Self = Self::new(0.0, 0.0, 1.0);

    /// Constructs a new `Vec3`.
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Converts to a plain `[f32; 3]` array.
    #[must_use]
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// Converts from a plain `[f32; 3]` array.
    #[must_use]
    pub const fn from_array(a: [f32; 3]) -> Self {
        Self::new(a[0], a[1], a[2])
    }

    /// Returns `true` if all components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    /// Scalar multiplication.
    #[must_use]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    /// Component-wise multiplication.
    #[must_use]
    pub fn hadamard(self, rhs: Self) -> Self {
        Self::new(self.x * rhs.x, self.y * rhs.y, self.z * rhs.z)
    }

    /// Euclidean dot product.
    #[must_use]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    /// Euclidean cross product.
    #[must_use]
    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    /// Squared Euclidean length.
    #[must_use]
    pub fn len_sq(self) -> f32 {
        self.dot(self)
    }

    /// Euclidean length.
    #[must_use]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }

    /// Distance to another point.
    #[must_use]
    pub fn dist(self, rhs: Self) -> f32 {
        self.sub(rhs).len()
    }

    /// Squared distance to another point.
    #[must_use]
    pub fn dist_sq(self, rhs: Self) -> f32 {
        self.sub(rhs).len_sq()
    }

    /// Returns unit-length vector, or `fallback` when degenerate or non-finite.
    #[must_use]
    pub fn normalized_or(self, fallback: Self) -> Self {
        let lsq = self.len_sq();
        if !lsq.is_finite() || lsq <= 1.0e-12 {
            fallback
        } else {
            self.scale(1.0 / lsq.sqrt())
        }
    }

    /// Linear interpolation between `self` and `rhs`.
    #[must_use]
    pub fn lerp(self, rhs: Self, t: f32) -> Self {
        self.add(rhs.sub(self).scale(t))
    }

    /// Component-wise minimum.
    #[must_use]
    pub fn min(self, rhs: Self) -> Self {
        Self::new(self.x.min(rhs.x), self.y.min(rhs.y), self.z.min(rhs.z))
    }

    /// Component-wise maximum.
    #[must_use]
    pub fn max(self, rhs: Self) -> Self {
        Self::new(self.x.max(rhs.x), self.y.max(rhs.y), self.z.max(rhs.z))
    }

    /// Projects `self` onto the plane orthogonal to unit normal `n`.
    #[must_use]
    pub fn project_onto_plane(self, n: Self) -> Self {
        self.sub(n.scale(self.dot(n)))
    }

    /// Builds a stable right-handed orthonormal frame `(tangent, bitangent)`
    /// orthogonal to unit normal `self`.
    #[must_use]
    pub fn orthonormal_basis(self) -> (Self, Self) {
        let n = self.normalized_or(Self::UNIT_Y);
        let helper = if n.y.abs() < 0.9 {
            Self::UNIT_Y
        } else {
            Self::UNIT_X
        };
        let t = helper.cross(n).normalized_or(Self::UNIT_Z);
        let b = n.cross(t).normalized_or(Self::UNIT_X);
        (t, b)
    }

    /// Indexes component `0=x`, `1=y`, `2=z`.
    #[must_use]
    pub fn axis(self, axis: usize) -> f32 {
        match axis {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
}

/// Component-wise vector addition.
impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

/// Component-wise vector subtraction.
impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

/// Axis-aligned 3D bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb3 {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb3 {
    /// Creates an empty inverted box ready to expand with points.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            min: Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY),
            max: Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
        }
    }

    /// Builds an AABB enclosing all provided points. Returns `None` if empty.
    #[must_use]
    pub fn from_points(points: &[Vec3]) -> Option<Self> {
        let first = *points.first()?;
        let mut aabb = Self {
            min: first,
            max: first,
        };
        for &p in &points[1..] {
            aabb.expand_point(p);
        }
        Some(aabb)
    }

    /// Expands this box to enclose `p`.
    pub fn expand_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    /// Expands this box to enclose `other`.
    pub fn expand_box(&mut self, other: Self) {
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    /// Returns a box padded symmetrically by `margin`.
    #[must_use]
    pub fn expand_margin(self, margin: f32) -> Self {
        let m = margin.max(0.0);
        let delta = Vec3::new(m, m, m);
        Self {
            min: self.min.sub(delta),
            max: self.max.add(delta),
        }
    }

    /// Returns the centroid of the box.
    #[must_use]
    pub fn center(self) -> Vec3 {
        self.min.add(self.max).scale(0.5)
    }

    /// Returns the box size along each axis.
    #[must_use]
    pub fn extents(self) -> Vec3 {
        self.max.sub(self.min)
    }

    /// Returns the squared Euclidean distance from `p` to the box (`0.0` inside).
    #[must_use]
    pub fn distance_sq_to_point(self, p: Vec3) -> f32 {
        let cx = p.x.clamp(self.min.x, self.max.x);
        let cy = p.y.clamp(self.min.y, self.max.y);
        let cz = p.z.clamp(self.min.z, self.max.z);
        p.dist_sq(Vec3::new(cx, cy, cz))
    }

    /// Returns `true` if `p` lies inside or on the boundary of this box.
    #[must_use]
    pub fn contains(self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
}

/// Clamps a float into `[0.0, 1.0]`, replacing non-finite inputs with `0.0`.
#[must_use]
pub fn clamp01(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Cubic Hermite smoothstep mapping `[edge0, edge1]` to `[0.0, 1.0]`.
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() <= 1.0e-7 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = clamp01((x - edge0) / denom);
    t * t * (3.0 - 2.0 * t)
}

/// Deterministic SplitMix64 PRNG portable across native and `wasm32`.
#[derive(Debug, Clone)]
pub struct Rng64 {
    state: u64,
}

impl Rng64 {
    /// Creates a new generator from a 64-bit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Produces the next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Produces a uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let top24 = (self.next_u64() >> 40) as u32;
        (top24 as f32) * (1.0 / 16_777_216.0)
    }

    /// Produces a uniform `f32` in `[-1.0, 1.0]`.
    pub fn next_signed(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}

/// Computes a deterministic 64-bit FNV-1a checksum for a byte slice.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
