//! GPU uniform buffer ABI and validation helpers matching `GemstonePlaneUniforms`
//! in `shaders/gemstone_spectral_rt.wesl`.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

/// Maximum number of convex half-space facet planes supported by the shader ABI.
pub const MAX_GEMSTONE_PLANES: usize = 128;

/// Maximum number of concave cylindrical mandrel descriptors supported by the shader ABI.
pub const MAX_GEMSTONE_MANDRELS: usize = 8;

/// Maximum ray bounce iterations allowed by the shader loop.
pub const MAX_GEMSTONE_BOUNCES: u32 = 12;

/// Exact GPU uniform byte span matching `GemstonePlaneUniforms` (155 vec4 slots = 2480 bytes).
pub const GEMSTONE_UNIFORM_BYTES: usize = 2480;

/// Default Desktop spectral bounce count.
pub const DEFAULT_DESKTOP_BOUNCES: u32 = 12;

/// Default WebGL2 LDR spectral bounce count.
pub const DEFAULT_WEBGL2_BOUNCES: u32 = 6;

/// Default ambient refractive index (air).
pub const DEFAULT_AMBIENT_IOR: f32 = 1.0;

/// Intaglio shader carving mode selector compatible with the fixed 2480-byte
/// [`GemstonePlaneUniforms`] GPU ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum IntaglioShaderMode {
    /// Standard faceted crystal with no incised relief.
    #[default]
    None,
    /// Front-table incised intaglio relief.
    Front,
    /// Reverse-pavilion incised intaglio viewed through the front table.
    Reverse,
    /// Essex crystal dome magnifying a reverse-pavilion incised relief.
    EssexCrystal,
}

impl IntaglioShaderMode {
    /// Returns the matching `(intaglio, reverse_intaglio, essex_crystal)` flags.
    #[must_use]
    pub const fn feature_tuple(self) -> (bool, bool, bool) {
        match self {
            Self::None => (false, false, false),
            Self::Front => (true, false, false),
            Self::Reverse => (true, true, false),
            Self::EssexCrystal => (true, true, true),
        }
    }
}

/// Validation errors emitted when constructing gemstone shader uniforms or descriptors.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum GemstoneParamError {
    /// A numeric parameter fell outside its physical or shader-safe range.
    #[error("parameter '{field}' value {value} is outside valid range [{min}, {max}]")]
    OutOfRange {
        /// Field name.
        field: &'static str,
        /// Rejected value.
        value: f32,
        /// Inclusive lower bound.
        min: f32,
        /// Inclusive upper bound.
        max: f32,
    },
    /// A floating-point value was `NaN` or infinite.
    #[error("parameter '{field}' must be finite")]
    NonFinite {
        /// Field name.
        field: &'static str,
    },
    /// Supplied plane slice exceeded [`MAX_GEMSTONE_PLANES`].
    #[error("plane count {count} exceeds maximum {max}")]
    TooManyPlanes {
        /// Supplied plane count.
        count: usize,
        /// Maximum supported planes.
        max: usize,
    },
    /// Supplied mandrel slice exceeded [`MAX_GEMSTONE_MANDRELS`].
    #[error("mandrel count {count} exceeds maximum {max}")]
    TooManyMandrels {
        /// Supplied mandrel count.
        count: usize,
        /// Maximum supported mandrels.
        max: usize,
    },
    /// Vector had zero or near-zero length and could not be normalized.
    #[error("vector parameter '{field}' must have non-zero length")]
    ZeroVector {
        /// Field name.
        field: &'static str,
    },
}

pub(crate) fn check_finite_range(
    field: &'static str,
    value: f32,
    min: f32,
    max: f32,
) -> Result<(), GemstoneParamError> {
    if !value.is_finite() {
        return Err(GemstoneParamError::NonFinite { field });
    }
    if value < min || value > max {
        return Err(GemstoneParamError::OutOfRange {
            field,
            value,
            min,
            max,
        });
    }
    Ok(())
}

pub(crate) fn normalize3(field: &'static str, v: [f32; 3]) -> Result<[f32; 3], GemstoneParamError> {
    for component in v {
        if !component.is_finite() {
            return Err(GemstoneParamError::NonFinite { field });
        }
    }
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq <= 1.0e-12 {
        return Err(GemstoneParamError::ZeroVector { field });
    }
    let inv = 1.0 / len_sq.sqrt();
    Ok([v[0] * inv, v[1] * inv, v[2] * inv])
}

/// Concave cylindrical mandrel cut descriptor used for fantasy/concave gemstone faceting.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConcaveMandrelDescriptor {
    /// Cylinder axis direction (normalized when packed into uniforms).
    pub axis: [f32; 3],
    /// Cylinder radius in gemstone local units (`> 0`).
    pub radius: f32,
    /// Cylinder center point in gemstone local units.
    pub origin: [f32; 3],
    /// Half-length along `axis` in gemstone local units (`> 0`).
    pub half_length: f32,
}

impl ConcaveMandrelDescriptor {
    /// Validate finite bounds and normalize the cylinder axis.
    pub fn validated(&self) -> Result<Self, GemstoneParamError> {
        let axis = normalize3("mandrel.axis", self.axis)?;
        check_finite_range("mandrel.radius", self.radius, 1.0e-4, 100.0)?;
        check_finite_range("mandrel.half_length", self.half_length, 1.0e-4, 100.0)?;
        for c in self.origin {
            if !c.is_finite() {
                return Err(GemstoneParamError::NonFinite {
                    field: "mandrel.origin",
                });
            }
        }
        Ok(Self {
            axis,
            radius: self.radius,
            origin: self.origin,
            half_length: self.half_length,
        })
    }

    /// Pack into `(axis_and_radius, origin_and_half_length)` `vec4` slots.
    #[must_use]
    pub const fn pack(self) -> ([f32; 4], [f32; 4]) {
        (
            [self.axis[0], self.axis[1], self.axis[2], self.radius],
            [
                self.origin[0],
                self.origin[1],
                self.origin[2],
                self.half_length,
            ],
        )
    }
}

/// Ergonomic plain-Rust configuration struct mapped directly into [`GemstonePlaneUniforms`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GemstoneUniformConfig {
    /// Active convex half-space plane count (`0..=128`).
    pub plane_count: u32,
    /// Active concave cylindrical mandrel count (`0..=8`).
    pub mandrel_count: u32,
    /// Cauchy `B0` refractive index base coefficient (`>= 1.0`).
    pub b0: f32,
    /// Cauchy `B1` dispersion coefficient in `um^2` (`>= 0.0`).
    pub b1: f32,
    /// Ordinary-ray Beer-Lambert RGB absorption coefficients (`>= 0.0`).
    pub absorption_rgb: [f32; 3],
    /// Extraordinary-ray Beer-Lambert RGB absorption coefficients for pleochroism (`>= 0.0`).
    pub pleochroic_rgb: [f32; 3],
    /// Blend strength `[0.0, 1.0]` along the optical c-axis.
    pub pleochroic_strength: f32,
    /// Optical c-axis unit vector controlling pleochroism anisotropy.
    pub c_axis: [f32; 3],
    /// Maximum internal TIR bounce iterations (`1..=12`).
    pub max_bounces: u32,
    /// Hue-preserving WebGL2 LDR peak clamp (`[0.05, 1.0]`).
    pub ldr_clamp: f32,
    /// Ambient medium refractive index (typically `1.0` for air).
    pub ambient_ior: f32,
    /// Linear absorption path scale multiplier (`>= 0.0`).
    pub path_scale: f32,
    /// Studio environment roughness (`[0.0, 1.0]`).
    pub env_roughness: f32,
    /// HDR exposure multiplier (`>= 0.0`).
    pub exposure: f32,
    /// Enable Schlick dielectric Fresnel fast path when `true`.
    pub use_schlick: bool,
    /// Key light direction vector.
    pub sun_dir: [f32; 3],
    /// Key light intensity multiplier (`>= 0.0`).
    pub sun_intensity: f32,
}

impl Default for GemstoneUniformConfig {
    fn default() -> Self {
        Self {
            plane_count: 0,
            mandrel_count: 0,
            b0: 2.3512,
            b1: 0.02303,
            absorption_rgb: [0.02, 0.02, 0.02],
            pleochroic_rgb: [0.02, 0.02, 0.02],
            pleochroic_strength: 0.0,
            c_axis: [0.0, 1.0, 0.0],
            max_bounces: DEFAULT_DESKTOP_BOUNCES,
            ldr_clamp: 1.0,
            ambient_ior: DEFAULT_AMBIENT_IOR,
            path_scale: 1.0,
            env_roughness: 0.12,
            exposure: 1.0,
            use_schlick: false,
            sun_dir: [0.35, 0.85, 0.39],
            sun_intensity: 3.6,
        }
    }
}

fn serialize_planes<S>(planes: &[[f32; 4]; MAX_GEMSTONE_PLANES], ser: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    planes.as_slice().serialize(ser)
}

fn deserialize_planes<'de, D>(de: D) -> Result<[[f32; 4]; MAX_GEMSTONE_PLANES], D::Error>
where
    D: Deserializer<'de>,
{
    let items: Vec<[f32; 4]> = Vec::deserialize(de)?;
    if items.len() != MAX_GEMSTONE_PLANES {
        return Err(serde::de::Error::invalid_length(
            items.len(),
            &"exactly 128 vec4 plane entries",
        ));
    }
    let mut out = [[0.0_f32; 4]; MAX_GEMSTONE_PLANES];
    out.copy_from_slice(&items);
    Ok(out)
}

/// Plain 16-byte-aligned GPU uniform buffer ABI matching `GemstonePlaneUniforms`
/// (`2480` bytes total).
///
/// Uses plain `[[f32; 4]; 128]` planes so geometry crates can populate facet
/// half-spaces directly without circular crate dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct GemstonePlaneUniforms {
    /// Column-major view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = camera position in gem local space, `w` = HDR exposure multiplier.
    pub camera_pos_exposure: [f32; 4],
    /// `[plane_count, mandrel_count, max_bounces, use_schlick_u32]`.
    pub counts_and_bounces: [u32; 4],
    /// `[b0, b1, ldr_clamp, ambient_ior]`.
    pub dispersion_and_clamp: [f32; 4],
    /// `[absorption_r, absorption_g, absorption_b, path_scale]`.
    pub absorption_rgb_scale: [f32; 4],
    /// `[pleochroic_r, pleochroic_g, pleochroic_b, pleochroic_strength]`.
    pub pleochroic_rgb_strength: [f32; 4],
    /// `[c_axis_x, c_axis_y, c_axis_z, env_roughness]`.
    pub c_axis_and_roughness: [f32; 4],
    /// `[sun_dir_x, sun_dir_y, sun_dir_z, sun_intensity]`.
    pub sun_dir_and_intensity: [f32; 4],
    /// Outward unit facet normal `xyz` and signed plane distance `w` (`dot(n, p) <= w`).
    #[serde(
        serialize_with = "serialize_planes",
        deserialize_with = "deserialize_planes"
    )]
    pub planes: [[f32; 4]; MAX_GEMSTONE_PLANES],
    /// Concave cylindrical mandrel `[axis.x, axis.y, axis.z, radius]` entries.
    pub mandrel_axes: [[f32; 4]; MAX_GEMSTONE_MANDRELS],
    /// Concave cylindrical mandrel `[origin.x, origin.y, origin.z, half_length]` entries.
    pub mandrel_origins: [[f32; 4]; MAX_GEMSTONE_MANDRELS],
}

impl Default for GemstonePlaneUniforms {
    fn default() -> Self {
        Self::from_config(&GemstoneUniformConfig::default())
    }
}

impl GemstonePlaneUniforms {
    /// Construct a zeroed-plane uniform block from a plain configuration.
    #[must_use]
    pub const fn from_config(cfg: &GemstoneUniformConfig) -> Self {
        let max_b = if cfg.max_bounces > MAX_GEMSTONE_BOUNCES {
            MAX_GEMSTONE_BOUNCES
        } else {
            cfg.max_bounces
        };
        let p_cnt = if cfg.plane_count as usize > MAX_GEMSTONE_PLANES {
            MAX_GEMSTONE_PLANES as u32
        } else {
            cfg.plane_count
        };
        let m_cnt = if cfg.mandrel_count as usize > MAX_GEMSTONE_MANDRELS {
            MAX_GEMSTONE_MANDRELS as u32
        } else {
            cfg.mandrel_count
        };
        Self {
            view_proj: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            camera_pos_exposure: [0.0, 1.2, 2.8, cfg.exposure],
            counts_and_bounces: [p_cnt, m_cnt, max_b, if cfg.use_schlick { 1 } else { 0 }],
            dispersion_and_clamp: [cfg.b0, cfg.b1, cfg.ldr_clamp, cfg.ambient_ior],
            absorption_rgb_scale: [
                cfg.absorption_rgb[0],
                cfg.absorption_rgb[1],
                cfg.absorption_rgb[2],
                cfg.path_scale,
            ],
            pleochroic_rgb_strength: [
                cfg.pleochroic_rgb[0],
                cfg.pleochroic_rgb[1],
                cfg.pleochroic_rgb[2],
                cfg.pleochroic_strength,
            ],
            c_axis_and_roughness: [
                cfg.c_axis[0],
                cfg.c_axis[1],
                cfg.c_axis[2],
                cfg.env_roughness,
            ],
            sun_dir_and_intensity: [
                cfg.sun_dir[0],
                cfg.sun_dir[1],
                cfg.sun_dir[2],
                cfg.sun_intensity,
            ],
            planes: [[0.0; 4]; MAX_GEMSTONE_PLANES],
            mandrel_axes: [[0.0; 4]; MAX_GEMSTONE_MANDRELS],
            mandrel_origins: [[0.0; 4]; MAX_GEMSTONE_MANDRELS],
        }
    }

    /// Populate convex half-space facet planes (`[nx, ny, nz, d]`), updating `plane_count`.
    pub fn set_planes(&mut self, planes: &[[f32; 4]]) -> Result<(), GemstoneParamError> {
        if planes.len() > MAX_GEMSTONE_PLANES {
            return Err(GemstoneParamError::TooManyPlanes {
                count: planes.len(),
                max: MAX_GEMSTONE_PLANES,
            });
        }
        self.planes = [[0.0; 4]; MAX_GEMSTONE_PLANES];
        for (i, plane) in planes.iter().enumerate() {
            let n = normalize3("planes.normal", [plane[0], plane[1], plane[2]])?;
            if !plane[3].is_finite() {
                return Err(GemstoneParamError::NonFinite {
                    field: "planes.distance",
                });
            }
            self.planes[i] = [n[0], n[1], n[2], plane[3]];
        }
        self.counts_and_bounces[0] = planes.len() as u32;
        Ok(())
    }

    /// Populate concave cylindrical mandrel descriptors, updating `mandrel_count`.
    pub fn set_mandrels(
        &mut self,
        mandrels: &[ConcaveMandrelDescriptor],
    ) -> Result<(), GemstoneParamError> {
        if mandrels.len() > MAX_GEMSTONE_MANDRELS {
            return Err(GemstoneParamError::TooManyMandrels {
                count: mandrels.len(),
                max: MAX_GEMSTONE_MANDRELS,
            });
        }
        self.mandrel_axes = [[0.0; 4]; MAX_GEMSTONE_MANDRELS];
        self.mandrel_origins = [[0.0; 4]; MAX_GEMSTONE_MANDRELS];
        for (i, mandrel) in mandrels.iter().enumerate() {
            let (axis_r, origin_hl) = mandrel.validated()?.pack();
            self.mandrel_axes[i] = axis_r;
            self.mandrel_origins[i] = origin_hl;
        }
        self.counts_and_bounces[1] = mandrels.len() as u32;
        Ok(())
    }

    /// Validate all scalar parameters and bounds against the shader contract.
    pub fn validate(&self) -> Result<(), GemstoneParamError> {
        if self.plane_count() as usize > MAX_GEMSTONE_PLANES {
            return Err(GemstoneParamError::TooManyPlanes {
                count: self.plane_count() as usize,
                max: MAX_GEMSTONE_PLANES,
            });
        }
        if self.mandrel_count() as usize > MAX_GEMSTONE_MANDRELS {
            return Err(GemstoneParamError::TooManyMandrels {
                count: self.mandrel_count() as usize,
                max: MAX_GEMSTONE_MANDRELS,
            });
        }
        let bounces = self.max_bounces();
        if bounces == 0 || bounces > MAX_GEMSTONE_BOUNCES {
            return Err(GemstoneParamError::OutOfRange {
                field: "max_bounces",
                value: bounces as f32,
                min: 1.0,
                max: MAX_GEMSTONE_BOUNCES as f32,
            });
        }
        for col in &self.view_proj {
            for &v in col {
                if !v.is_finite() {
                    return Err(GemstoneParamError::NonFinite { field: "view_proj" });
                }
            }
        }
        for &v in &self.camera_pos_exposure[..3] {
            if !v.is_finite() {
                return Err(GemstoneParamError::NonFinite {
                    field: "camera_pos",
                });
            }
        }
        for plane in &self.planes[..self.plane_count() as usize] {
            let _ = normalize3("planes.normal", [plane[0], plane[1], plane[2]])?;
            if !plane[3].is_finite() {
                return Err(GemstoneParamError::NonFinite {
                    field: "planes.distance",
                });
            }
        }
        for i in 0..self.mandrel_count() as usize {
            let ax = self.mandrel_axes[i];
            let orig = self.mandrel_origins[i];
            let desc = ConcaveMandrelDescriptor {
                axis: [ax[0], ax[1], ax[2]],
                radius: ax[3],
                origin: [orig[0], orig[1], orig[2]],
                half_length: orig[3],
            };
            let _ = desc.validated()?;
        }
        check_finite_range("b0", self.b0(), 1.0, 5.0)?;
        check_finite_range("b1", self.b1(), 0.0, 0.5)?;
        check_finite_range("ldr_clamp", self.ldr_clamp(), 0.05, 1.0)?;
        check_finite_range("ambient_ior", self.ambient_ior(), 1.0, 3.0)?;
        check_finite_range("path_scale", self.absorption_rgb_scale[3], 0.0, 100.0)?;
        check_finite_range(
            "pleochroic_strength",
            self.pleochroic_rgb_strength[3],
            0.0,
            1.0,
        )?;
        check_finite_range("env_roughness", self.c_axis_and_roughness[3], 0.0, 1.0)?;
        check_finite_range("exposure", self.camera_pos_exposure[3], 0.0, 32.0)?;
        check_finite_range("sun_intensity", self.sun_dir_and_intensity[3], 0.0, 64.0)?;
        for c in self.absorption_rgb() {
            check_finite_range("absorption_rgb", c, 0.0, 200.0)?;
        }
        for c in self.pleochroic_rgb() {
            check_finite_range("pleochroic_rgb", c, 0.0, 200.0)?;
        }
        let _ = normalize3("c_axis", self.c_axis())?;
        let _ = normalize3(
            "sun_dir",
            [
                self.sun_dir_and_intensity[0],
                self.sun_dir_and_intensity[1],
                self.sun_dir_and_intensity[2],
            ],
        )?;
        Ok(())
    }

    /// Active convex half-space plane count.
    #[must_use]
    pub const fn plane_count(&self) -> u32 {
        self.counts_and_bounces[0]
    }

    /// Active concave cylindrical mandrel count.
    #[must_use]
    pub const fn mandrel_count(&self) -> u32 {
        self.counts_and_bounces[1]
    }

    /// Configured maximum internal bounce count.
    #[must_use]
    pub const fn max_bounces(&self) -> u32 {
        self.counts_and_bounces[2]
    }

    /// Whether the Schlick dielectric Fresnel fast path is forced on.
    #[must_use]
    pub const fn use_schlick(&self) -> bool {
        self.counts_and_bounces[3] != 0
    }

    /// Cauchy `B0` coefficient.
    #[must_use]
    pub const fn b0(&self) -> f32 {
        self.dispersion_and_clamp[0]
    }

    /// Cauchy `B1` coefficient (`um^2`).
    #[must_use]
    pub const fn b1(&self) -> f32 {
        self.dispersion_and_clamp[1]
    }

    /// Hue-preserving WebGL2 LDR clamp limit (`<= 1.0`).
    #[must_use]
    pub const fn ldr_clamp(&self) -> f32 {
        self.dispersion_and_clamp[2]
    }

    /// Ambient medium refractive index.
    #[must_use]
    pub const fn ambient_ior(&self) -> f32 {
        self.dispersion_and_clamp[3]
    }

    /// Ordinary-ray Beer-Lambert RGB absorption coefficients.
    #[must_use]
    pub const fn absorption_rgb(&self) -> [f32; 3] {
        [
            self.absorption_rgb_scale[0],
            self.absorption_rgb_scale[1],
            self.absorption_rgb_scale[2],
        ]
    }

    /// Extraordinary-ray Beer-Lambert RGB absorption coefficients.
    #[must_use]
    pub const fn pleochroic_rgb(&self) -> [f32; 3] {
        [
            self.pleochroic_rgb_strength[0],
            self.pleochroic_rgb_strength[1],
            self.pleochroic_rgb_strength[2],
        ]
    }

    /// Pleochroism blend strength (`[0.0, 1.0]`).
    #[must_use]
    pub const fn pleochroic_strength(&self) -> f32 {
        self.pleochroic_rgb_strength[3]
    }

    /// Optical c-axis direction vector.
    #[must_use]
    pub const fn c_axis(&self) -> [f32; 3] {
        [
            self.c_axis_and_roughness[0],
            self.c_axis_and_roughness[1],
            self.c_axis_and_roughness[2],
        ]
    }

    /// Exact ABI byte size matching `naga` reflection of `GemstonePlaneUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }

    /// Serialize to a deterministic little-endian byte vector matching the GPU ABI.
    #[must_use]
    pub fn to_le_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(GEMSTONE_UNIFORM_BYTES);
        for col in &self.view_proj {
            for &v in col {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        for &v in &self.camera_pos_exposure {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &self.counts_and_bounces {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for group in [
            self.dispersion_and_clamp,
            self.absorption_rgb_scale,
            self.pleochroic_rgb_strength,
            self.c_axis_and_roughness,
            self.sun_dir_and_intensity,
        ] {
            for &v in &group {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        for plane in &self.planes {
            for &v in plane {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        for axis in &self.mandrel_axes {
            for &v in axis {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        for origin in &self.mandrel_origins {
            for &v in origin {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        bytes
    }
}
