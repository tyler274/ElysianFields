//! Self-contained finite-guarded 3D math, ray-AABB and Moller-Trumbore
//! ray-triangle intersection, and deterministic SplitMix64 sampling.

use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};
use std::ops::{Add, Mul, Neg, Sub};

/// Golden angle in radians (`pi * (3 - sqrt(5))`) for Fibonacci sphere sampling.
const GOLDEN_ANGLE_RAD: f32 = 2.399_963_1;

/// Minimum length below which a vector is considered degenerate.
pub const EPSILON_LEN: f32 = 1.0e-6;

/// Minimum ray intersection determinant threshold for Moller-Trumbore.
const EPSILON_DET: f32 = 1.0e-7;

/// Self-contained 3D vector backed directly by `[f32; 3]`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[repr(transparent)]
pub struct Vec3(pub [f32; 3]);

impl Vec3 {
    /// Zero vector `(0, 0, 0)`.
    pub const ZERO: Self = Self([0.0, 0.0, 0.0]);
    /// Unit `+X` vector.
    pub const RIGHT: Self = Self([1.0, 0.0, 0.0]);
    /// Unit `+Y` vector.
    pub const UP: Self = Self([0.0, 1.0, 0.0]);
    /// Unit `-Z` right-handed forward vector.
    pub const FORWARD: Self = Self([0.0, 0.0, -1.0]);

    /// Constructs a vector from scalar components.
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self([x, y, z])
    }

    /// Constructs a vector from an array.
    #[must_use]
    pub const fn from_array(v: [f32; 3]) -> Self {
        Self(v)
    }

    /// Converts this vector to a raw array.
    #[must_use]
    pub const fn to_array(self) -> [f32; 3] {
        self.0
    }

    /// X component.
    #[must_use]
    pub const fn x(self) -> f32 {
        self.0[0]
    }

    /// Y component.
    #[must_use]
    pub const fn y(self) -> f32 {
        self.0[1]
    }

    /// Z component.
    #[must_use]
    pub const fn z(self) -> f32 {
        self.0[2]
    }

    /// Returns component at `axis` (`0 = x`, `1 = y`, `2 = z`).
    #[must_use]
    pub const fn axis(self, axis: usize) -> f32 {
        self.0[axis]
    }

    /// Returns true if all components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.0[0].is_finite() && self.0[1].is_finite() && self.0[2].is_finite()
    }

    /// Replaces any non-finite component with `0.0`.
    #[must_use]
    pub fn sanitize(self) -> Self {
        Self([
            if self.0[0].is_finite() {
                self.0[0]
            } else {
                0.0
            },
            if self.0[1].is_finite() {
                self.0[1]
            } else {
                0.0
            },
            if self.0[2].is_finite() {
                self.0[2]
            } else {
                0.0
            },
        ])
    }

    /// Dot product of two vectors.
    #[must_use]
    pub fn dot(self, rhs: Self) -> f32 {
        self.0[0] * rhs.0[0] + self.0[1] * rhs.0[1] + self.0[2] * rhs.0[2]
    }

    /// Cross product `self x rhs`.
    #[must_use]
    pub fn cross(self, rhs: Self) -> Self {
        Self([
            self.0[1] * rhs.0[2] - self.0[2] * rhs.0[1],
            self.0[2] * rhs.0[0] - self.0[0] * rhs.0[2],
            self.0[0] * rhs.0[1] - self.0[1] * rhs.0[0],
        ])
    }

    /// Squared Euclidean length.
    #[must_use]
    pub fn length_sq(self) -> f32 {
        self.dot(self)
    }

    /// Euclidean length.
    #[must_use]
    pub fn length(self) -> f32 {
        self.length_sq().max(0.0).sqrt()
    }

    /// Euclidean distance between two points.
    #[must_use]
    pub fn distance(self, rhs: Self) -> f32 {
        (self - rhs).length()
    }

    /// Normalizes the vector, returning `None` if zero or non-finite.
    #[must_use]
    pub fn try_normalize(self) -> Option<Self> {
        let len_sq = self.length_sq();
        if !len_sq.is_finite() || len_sq <= EPSILON_LEN * EPSILON_LEN {
            return None;
        }
        let inv = 1.0 / len_sq.sqrt();
        let out = self * inv;
        if out.is_finite() { Some(out) } else { None }
    }

    /// Normalizes the vector, falling back to `fallback` if degenerate.
    #[must_use]
    pub fn normalize_or(self, fallback: Self) -> Self {
        self.try_normalize().unwrap_or(fallback)
    }

    /// Linearly interpolates between `self` and `rhs`.
    #[must_use]
    pub fn lerp(self, rhs: Self, t: f32) -> Self {
        let u = if t.is_finite() { t } else { 0.0 };
        self + (rhs - self) * u
    }

    /// Component-wise minimum.
    #[must_use]
    pub fn min(self, rhs: Self) -> Self {
        Self([
            self.0[0].min(rhs.0[0]),
            self.0[1].min(rhs.0[1]),
            self.0[2].min(rhs.0[2]),
        ])
    }

    /// Component-wise maximum.
    #[must_use]
    pub fn max(self, rhs: Self) -> Self {
        Self([
            self.0[0].max(rhs.0[0]),
            self.0[1].max(rhs.0[1]),
            self.0[2].max(rhs.0[2]),
        ])
    }

    /// Reflects an incident vector `self` about unit normal `normal`.
    #[must_use]
    pub fn reflect(self, normal: Self) -> Self {
        self - normal * (2.0 * self.dot(normal))
    }

    /// Component-wise scale.
    #[must_use]
    pub fn scale(self, s: f32) -> Self {
        Self([self.0[0] * s, self.0[1] * s, self.0[2] * s])
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self([
            self.0[0] + rhs.0[0],
            self.0[1] + rhs.0[1],
            self.0[2] + rhs.0[2],
        ])
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self([
            self.0[0] - rhs.0[0],
            self.0[1] - rhs.0[1],
            self.0[2] - rhs.0[2],
        ])
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self::Output {
        self.scale(rhs)
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self([-self.0[0], -self.0[1], -self.0[2]])
    }
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    /// Minimum corner.
    pub min: Vec3,
    /// Maximum corner.
    pub max: Vec3,
}

impl Aabb {
    /// Empty inverted bounding box ready for expansion.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            min: Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY),
            max: Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
        }
    }

    /// Returns true if this box contains no finite points.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.min.is_finite()
            || !self.max.is_finite()
            || self.min.x() > self.max.x()
            || self.min.y() > self.max.y()
            || self.min.z() > self.max.z()
    }

    /// Builds a tight box enclosing a triangle's three vertices.
    #[must_use]
    pub fn from_triangle(v0: Vec3, v1: Vec3, v2: Vec3) -> Self {
        let min = v0.min(v1).min(v2);
        let max = v0.max(v1).max(v2);
        Self { min, max }
    }

    /// Expands this box in-place to include `p` (ignoring non-finite points).
    pub fn expand_point(&mut self, p: Vec3) {
        if p.is_finite() {
            self.min = self.min.min(p);
            self.max = self.max.max(p);
        }
    }

    /// Returns the union of two boxes.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Center point of the bounding box.
    #[must_use]
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Side extents along each axis.
    #[must_use]
    pub fn extent(&self) -> Vec3 {
        self.max - self.min
    }

    /// Index (`0`, `1`, or `2`) of the longest axis.
    #[must_use]
    pub fn longest_axis(&self) -> usize {
        let e = self.extent();
        if e.x() >= e.y() && e.x() >= e.z() {
            0
        } else if e.y() >= e.z() {
            1
        } else {
            2
        }
    }

    /// Finite-guarded ray-AABB slab intersection returning entry distance `t_enter >= 0`
    /// if the ray hits within `[0.0, t_max]`.
    #[must_use]
    pub fn intersect_ray(&self, ray: Ray, t_max: f32) -> Option<f32> {
        if self.is_empty() || !t_max.is_finite() || t_max < 0.0 {
            return None;
        }
        let mut tmin = 0.0_f32;
        let mut tmax = t_max;
        for axis in 0..3 {
            let orig = ray.origin.axis(axis);
            let dir = ray.dir.axis(axis);
            let lo = self.min.axis(axis);
            let hi = self.max.axis(axis);
            if dir.abs() <= 1.0e-8 {
                if orig < lo || orig > hi {
                    return None;
                }
            } else {
                let inv_d = 1.0 / dir;
                let mut t0 = (lo - orig) * inv_d;
                let mut t1 = (hi - orig) * inv_d;
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                }
                tmin = tmin.max(t0);
                tmax = tmax.min(t1);
                if tmin > tmax {
                    return None;
                }
            }
        }
        if tmin.is_finite() && tmax.is_finite() && tmax >= 0.0 {
            Some(tmin.max(0.0))
        } else {
            None
        }
    }
}

/// Parametric ray `origin + dir * t` with finite normalized direction.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ray {
    /// Origin point in world space.
    pub origin: Vec3,
    /// Unit direction vector in world space.
    pub dir: Vec3,
}

impl Ray {
    /// Creates a ray, sanitizing origin and normalizing direction (falling back to `+X`).
    #[must_use]
    pub fn new(origin: Vec3, dir: Vec3) -> Self {
        Self {
            origin: origin.sanitize(),
            dir: dir.sanitize().normalize_or(Vec3::RIGHT),
        }
    }

    /// Evaluates the point at distance `t` along the ray.
    #[must_use]
    pub fn at(self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }
}

/// Result of a Moller-Trumbore ray-triangle intersection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayTriHit {
    /// Parametric distance along the ray.
    pub t: f32,
    /// Barycentric `u` coordinate.
    pub u: f32,
    /// Barycentric `v` coordinate.
    pub v: f32,
    /// Unit surface normal oriented to oppose the incoming ray when double-sided.
    pub normal: Vec3,
    /// World-space intersection point.
    pub point: Vec3,
}

/// Finite-guarded Moller-Trumbore ray-triangle intersection test.
#[must_use]
pub fn intersect_ray_triangle(
    ray: Ray,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    t_min: f32,
    t_max: f32,
    double_sided: bool,
) -> Option<RayTriHit> {
    if !ray.origin.is_finite() || !ray.dir.is_finite() || !t_min.is_finite() || !t_max.is_finite() {
        return None;
    }
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = ray.dir.cross(e2);
    let det = e1.dot(h);
    if !det.is_finite() {
        return None;
    }
    if double_sided {
        if det.abs() < EPSILON_DET {
            return None;
        }
    } else if det < EPSILON_DET {
        return None;
    }

    let inv_det = 1.0 / det;
    let s = ray.origin - v0;
    let u = inv_det * s.dot(h);
    if !u.is_finite() || !(0.0..=1.0).contains(&u) {
        return None;
    }

    let q = s.cross(e1);
    let v = inv_det * ray.dir.dot(q);
    if !v.is_finite() || v < 0.0 || u + v > 1.0 {
        return None;
    }

    let t = inv_det * e2.dot(q);
    if !t.is_finite() || t < t_min || t > t_max {
        return None;
    }

    let raw_normal = e1.cross(e2).normalize_or(Vec3::UP);
    let normal = if double_sided && raw_normal.dot(ray.dir) > 0.0 {
        -raw_normal
    } else {
        raw_normal
    };
    Some(RayTriHit {
        t,
        u,
        v,
        normal,
        point: ray.at(t),
    })
}

/// Deterministic SplitMix64 pseudorandom number generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Initializes the generator with an explicit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Generates the next 64-bit unsigned integer.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Generates a deterministic uniform float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        // Use top 24 bits for exact IEEE-754 f32 mantissa uniformity.
        let top = (self.next_u64() >> 40) as u32;
        (top as f32) * (1.0 / ((1u32 << 24) as f32))
    }

    /// Generates a deterministic uniform float in `[lo, hi)`.
    pub fn next_range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// Builds a right-handed orthonormal basis `(tangent, bitangent, normal)` from unit `n`.
#[must_use]
pub fn build_orthonormal_basis(n: Vec3) -> (Vec3, Vec3, Vec3) {
    let normal = n.normalize_or(Vec3::UP);
    let helper = if normal.y().abs() < 0.9 {
        Vec3::UP
    } else {
        Vec3::RIGHT
    };
    let tangent = helper.cross(normal).normalize_or(Vec3::RIGHT);
    let bitangent = normal.cross(tangent).normalize_or(Vec3::FORWARD);
    (tangent, bitangent, normal)
}

/// Returns the `index`-th direction on a `count`-point Fibonacci unit sphere.
#[must_use]
pub fn fibonacci_sphere_dir(index: usize, count: usize) -> Vec3 {
    if count == 0 {
        return Vec3::UP;
    }
    let n = count as f32;
    let i = index.min(count.saturating_sub(1)) as f32;
    let y = 1.0 - (2.0 * (i + 0.5)) / n;
    let y_clamped = y.clamp(-1.0, 1.0);
    let radius = (1.0 - y_clamped * y_clamped).max(0.0).sqrt();
    let theta = GOLDEN_ANGLE_RAD * i;
    Vec3::new(theta.cos() * radius, y_clamped, theta.sin() * radius).normalize_or(Vec3::UP)
}

/// Generates `count` evenly distributed directions on the unit sphere.
#[must_use]
pub fn fibonacci_sphere_dirs(count: usize) -> Vec<Vec3> {
    (0..count).map(|i| fibonacci_sphere_dir(i, count)).collect()
}

/// Samples a cosine-weighted direction in the hemisphere around `normal`.
#[must_use]
pub fn cosine_hemisphere_dir(normal: Vec3, u1: f32, u2: f32) -> Vec3 {
    let a = u1.clamp(0.0, 1.0);
    let b = u2.clamp(0.0, 1.0);
    let r = a.sqrt();
    let phi = TAU * b;
    let x = r * phi.cos();
    let z = r * phi.sin();
    let y = (1.0 - a).max(0.0).sqrt();
    let (t, bt, n) = build_orthonormal_basis(normal);
    (t * x + n * y + bt * z).normalize_or(n)
}

/// Computes a deterministic 2D unit disk offset angle for cone ray sampling.
#[must_use]
pub fn ring_offset_2d(index: usize, count: usize) -> (f32, f32) {
    if count == 0 {
        return (0.0, 0.0);
    }
    let angle = (index as f32 / count as f32) * TAU;
    (angle.cos(), angle.sin())
}

/// Returns `pi` as `f32` (re-exported for convenience in acoustic modules).
#[must_use]
pub const fn pi_f32() -> f32 {
    PI
}
