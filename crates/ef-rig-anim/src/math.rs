//! Pure-Rust deterministic 3D vector, unit quaternion, and TRS transform math.

use serde::{Deserialize, Serialize};

const EPS_LEN_SQ: f32 = 1.0e-12;

/// Three-dimensional Cartesian vector (`f32`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    /// Zero vector `(0, 0, 0)`.
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    /// Unit scale vector `(1, 1, 1)`.
    pub const ONE: Self = Self::new(1.0, 1.0, 1.0);
    /// Positive X axis `(1, 0, 0)`.
    pub const UNIT_X: Self = Self::new(1.0, 0.0, 0.0);
    /// Positive Y axis `(0, 1, 0)`.
    pub const UNIT_Y: Self = Self::new(0.0, 1.0, 0.0);
    /// Positive Z axis `(0, 0, 1)`.
    pub const UNIT_Z: Self = Self::new(0.0, 0.0, 1.0);

    /// Constructs a new vector from components.
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Converts from a `[x, y, z]` array.
    #[must_use]
    pub const fn from_array(values: [f32; 3]) -> Self {
        Self::new(values[0], values[1], values[2])
    }

    /// Converts to a `[x, y, z]` array.
    #[must_use]
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// Converts to a `glam::Vec3`.
    #[must_use]
    pub const fn to_glam(self) -> glam::Vec3 {
        glam::Vec3::new(self.x, self.y, self.z)
    }

    /// Converts from a `glam::Vec3`.
    #[must_use]
    pub const fn from_glam(v: glam::Vec3) -> Self {
        Self::new(v.x, v.y, v.z)
    }

    /// Component-wise addition.
    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, rhs: Self) -> Self {
        Self::from_glam(self.to_glam() + rhs.to_glam())
    }

    /// Component-wise subtraction.
    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, rhs: Self) -> Self {
        Self::from_glam(self.to_glam() - rhs.to_glam())
    }

    /// Uniform scalar multiplication.
    #[must_use]
    pub fn scale(self, s: f32) -> Self {
        Self::from_glam(self.to_glam() * s)
    }

    /// Component-wise (Hadamard) multiplication.
    #[must_use]
    pub fn mul_components(self, rhs: Self) -> Self {
        Self::from_glam(self.to_glam() * rhs.to_glam())
    }

    /// Euclidean dot product.
    #[must_use]
    pub fn dot(self, rhs: Self) -> f32 {
        self.to_glam().dot(rhs.to_glam())
    }

    /// Right-handed cross product.
    #[must_use]
    pub fn cross(self, rhs: Self) -> Self {
        Self::from_glam(self.to_glam().cross(rhs.to_glam()))
    }

    /// Squared Euclidean length.
    #[must_use]
    pub fn length_sq(self) -> f32 {
        self.to_glam().length_squared()
    }

    /// Euclidean length.
    #[must_use]
    pub fn length(self) -> f32 {
        self.to_glam().length()
    }

    /// Returns a unit vector pointing in the same direction, or [`Self::ZERO`] if degenerate.
    #[must_use]
    pub fn normalize(self) -> Self {
        let g = self.to_glam();
        let len_sq = g.length_squared();
        if !len_sq.is_finite() || len_sq <= EPS_LEN_SQ {
            return Self::ZERO;
        }
        Self::from_glam(g * len_sq.sqrt().recip())
    }

    /// Linearly interpolates between `self` and `rhs` using clamped `alpha` in `[0.0, 1.0]`.
    #[must_use]
    pub fn lerp(self, rhs: Self, alpha: f32) -> Self {
        Self::from_glam(self.to_glam().lerp(rhs.to_glam(), clamp01(alpha)))
    }

    /// Returns `true` when all components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.to_glam().is_finite()
    }
}

/// Unit quaternion representing a 3D rotation (`[x, y, z, w]` convention).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    /// Identity rotation `(0, 0, 0, 1)`.
    pub const IDENTITY: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    /// Constructs a quaternion from components.
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// Converts to `[x, y, z, w]` array order.
    #[must_use]
    pub const fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }

    /// Converts to a `glam::Quat`.
    #[must_use]
    pub const fn to_glam(self) -> glam::Quat {
        glam::Quat::from_xyzw(self.x, self.y, self.z, self.w)
    }

    /// Converts from a `glam::Quat`.
    #[must_use]
    pub fn from_glam(q: glam::Quat) -> Self {
        Self::new(q.x, q.y, q.z, q.w)
    }

    /// Constructs a unit quaternion from an axis vector and rotation angle in radians.
    ///
    /// Returns [`Self::IDENTITY`] if `axis` is near-zero or any input is non-finite.
    #[must_use]
    pub fn from_axis_angle(axis: Vec3, angle_rad: f32) -> Self {
        if !axis.is_finite() || !angle_rad.is_finite() {
            return Self::IDENTITY;
        }
        let unit = axis.normalize();
        if unit.length_sq() <= EPS_LEN_SQ {
            return Self::IDENTITY;
        }
        Self::from_glam(glam::Quat::from_axis_angle(unit.to_glam(), angle_rad)).normalize()
    }

    /// Builds a rotation quaternion from intrinsic XYZ Euler angles (radians).
    #[must_use]
    pub fn from_euler_xyz(rx: f32, ry: f32, rz: f32) -> Self {
        let qx = Self::from_axis_angle(Vec3::UNIT_X, rx);
        let qy = Self::from_axis_angle(Vec3::UNIT_Y, ry);
        let qz = Self::from_axis_angle(Vec3::UNIT_Z, rz);
        qy.mul(qx).mul(qz).normalize()
    }

    /// Hamilton quaternion product `self * rhs`.
    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, rhs: Self) -> Self {
        Self::from_glam(self.to_glam() * rhs.to_glam())
    }

    /// Returns the conjugate `(-x, -y, -z, w)`.
    #[must_use]
    pub const fn conjugate(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, self.w)
    }

    /// Squared Euclidean norm.
    #[must_use]
    pub fn norm_sq(self) -> f32 {
        self.to_glam().length_squared()
    }

    /// Euclidean norm.
    #[must_use]
    pub fn norm(self) -> f32 {
        self.to_glam().length()
    }

    /// Normalizes the quaternion to unit length, returning [`Self::IDENTITY`] if degenerate.
    #[must_use]
    pub fn normalize(self) -> Self {
        let n_sq = self.norm_sq();
        if !n_sq.is_finite() || n_sq <= EPS_LEN_SQ {
            return Self::IDENTITY;
        }
        Self::from_glam(self.to_glam().normalize())
    }

    /// Four-component dot product.
    #[must_use]
    pub fn dot(self, rhs: Self) -> f32 {
        self.to_glam().dot(rhs.to_glam())
    }

    /// Shortest-arc spherical linear interpolation returning a unit quaternion.
    #[must_use]
    pub fn slerp(self, rhs: Self, alpha: f32) -> Self {
        let t = clamp01(alpha);
        let a = self.normalize();
        let b = rhs.normalize();
        Self::from_glam(a.to_glam().slerp(b.to_glam(), t)).normalize()
    }

    /// Rotates a 3D vector by this quaternion (automatically normalized).
    #[must_use]
    pub fn rotate_vec3(self, v: Vec3) -> Vec3 {
        Vec3::from_glam(self.normalize().to_glam() * v.to_glam())
    }

    /// Extracts the signed yaw angle (rotation about +Y) in radians in `[-PI, PI]`.
    #[must_use]
    pub fn yaw_radians(self) -> f32 {
        let q = self.normalize();
        let fwd = q.rotate_vec3(Vec3::UNIT_Z);
        fwd.x.atan2(fwd.z)
    }

    /// Returns `true` when all components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }
}

/// Local or world transform represented as translation, rotation quaternion, and non-zero scale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransformPose {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for TransformPose {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl TransformPose {
    /// Identity transform (zero translation, identity rotation, unit scale).
    pub const IDENTITY: Self = Self::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);

    /// Constructs a transform from translation, rotation, and scale.
    #[must_use]
    pub const fn new(translation: Vec3, rotation: Quat, scale: Vec3) -> Self {
        Self {
            translation,
            rotation,
            scale,
        }
    }

    /// Constructs a pure translation transform.
    #[must_use]
    pub const fn from_translation(translation: Vec3) -> Self {
        Self::new(translation, Quat::IDENTITY, Vec3::ONE)
    }

    /// Constructs a pure rotation transform.
    #[must_use]
    pub const fn from_rotation(rotation: Quat) -> Self {
        Self::new(Vec3::ZERO, rotation, Vec3::ONE)
    }

    /// Composes `self` (parent transform) with `child` (local transform) into parent space.
    #[must_use]
    pub fn compose(self, child: Self) -> Self {
        let scaled_child_t = self.scale.mul_components(child.translation);
        let translation = self
            .translation
            .add(self.rotation.rotate_vec3(scaled_child_t));
        let rotation = self.rotation.mul(child.rotation).normalize();
        let scale = self.scale.mul_components(child.scale);
        Self::new(translation, rotation, scale)
    }

    /// Interpolates between `self` and `other` with linear translation/scale and quaternion slerp.
    #[must_use]
    pub fn lerp(self, other: Self, alpha: f32) -> Self {
        Self::new(
            self.translation.lerp(other.translation, alpha),
            self.rotation.slerp(other.rotation, alpha),
            self.scale.lerp(other.scale, alpha),
        )
    }

    /// Returns `true` when all transform components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.translation.is_finite() && self.rotation.is_finite() && self.scale.is_finite()
    }
}

pub(crate) fn clamp01(value: f32) -> f32 {
    if !value.is_finite() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}
