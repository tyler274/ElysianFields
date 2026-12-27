//! 3-band acoustic frequency response, energy-conserving materials, and nine
//! physical surface presets.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::{Add, Mul};

/// Representative center frequencies in Hertz for `(low, mid, high)` bands.
pub const BAND_FREQUENCIES_HZ: [f32; 3] = [250.0, 1_000.0, 4_000.0];

/// Opaque material identifier inside a [`MaterialLibrary`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct MaterialId(pub u16);

/// Three-band (`250 Hz / 1 kHz / 4 kHz`) acoustic scalar triplet clamped to `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AcousticBands {
    /// Low band centered at 250 Hz.
    pub low: f32,
    /// Mid band centered at 1 kHz.
    pub mid: f32,
    /// High band centered at 4 kHz.
    pub high: f32,
}

impl AcousticBands {
    /// All zeros.
    pub const ZERO: Self = Self {
        low: 0.0,
        mid: 0.0,
        high: 0.0,
    };

    /// All ones.
    pub const ONE: Self = Self {
        low: 1.0,
        mid: 1.0,
        high: 1.0,
    };

    /// Constructs a new band triplet with finite clamping to `[0.0, 1.0]`.
    #[must_use]
    pub fn new(low: f32, mid: f32, high: f32) -> Self {
        Self {
            low: clamp_unit(low),
            mid: clamp_unit(mid),
            high: clamp_unit(high),
        }
    }

    /// Constructs a uniform triplet with all bands equal to `v` (clamped).
    #[must_use]
    pub fn uniform(v: f32) -> Self {
        let c = clamp_unit(v);
        Self {
            low: c,
            mid: c,
            high: c,
        }
    }

    /// Clamps each band into finite `[0.0, 1.0]`.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self::new(self.low, self.mid, self.high)
    }

    /// Returns true if all three bands are finite and within `[0.0, 1.0]`.
    #[must_use]
    pub fn is_unit_finite(self) -> bool {
        (0.0..=1.0).contains(&self.low)
            && (0.0..=1.0).contains(&self.mid)
            && (0.0..=1.0).contains(&self.high)
    }

    /// Scalar multiplication clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn scale(self, s: f32) -> Self {
        let k = if s.is_finite() { s.max(0.0) } else { 0.0 };
        Self::new(self.low * k, self.mid * k, self.high * k)
    }

    /// Component-wise minimum.
    #[must_use]
    pub fn min(self, rhs: Self) -> Self {
        Self::new(
            self.low.min(rhs.low),
            self.mid.min(rhs.mid),
            self.high.min(rhs.high),
        )
    }

    /// Component-wise maximum.
    #[must_use]
    pub fn max(self, rhs: Self) -> Self {
        Self::new(
            self.low.max(rhs.low),
            self.mid.max(rhs.mid),
            self.high.max(rhs.high),
        )
    }

    /// Arithmetic mean of the three bands.
    #[must_use]
    pub fn average(self) -> f32 {
        ((self.low + self.mid + self.high) / 3.0).clamp(0.0, 1.0)
    }

    /// Perceptually weighted average emphasizing speech clarity in mid/high bands.
    #[must_use]
    pub fn perceptual_average(self) -> f32 {
        (0.2 * self.low + 0.35 * self.mid + 0.45 * self.high).clamp(0.0, 1.0)
    }

    /// Linearly interpolates between two band triplets.
    #[must_use]
    pub fn lerp(self, rhs: Self, t: f32) -> Self {
        let u = clamp_unit(t);
        Self::new(
            self.low + (rhs.low - self.low) * u,
            self.mid + (rhs.mid - self.mid) * u,
            self.high + (rhs.high - self.high) * u,
        )
    }

    /// Converts to a `[low, mid, high]` array.
    #[must_use]
    pub const fn to_array(self) -> [f32; 3] {
        [self.low, self.mid, self.high]
    }

    /// Converts energy dominance into a normalized RGB visualization hint
    /// (red = low rumble, green = mid voice, blue = high crisp transient).
    #[must_use]
    pub fn as_color_hint(self) -> [f32; 3] {
        let peak = self.low.max(self.mid).max(self.high);
        if !peak.is_finite() || peak <= 1.0e-6 {
            return [0.0, 0.0, 0.0];
        }
        [
            clamp_unit(self.low / peak),
            clamp_unit(self.mid / peak),
            clamp_unit(self.high / peak),
        ]
    }
}

impl Add for AcousticBands {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.low + rhs.low, self.mid + rhs.mid, self.high + rhs.high)
    }
}

impl Mul for AcousticBands {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        Self::new(self.low * rhs.low, self.mid * rhs.mid, self.high * rhs.high)
    }
}

/// Clamps any scalar float to finite `[0.0, 1.0]`, mapping `NaN` to `0.0`.
#[must_use]
pub fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else if v.is_nan() {
        0.0
    } else if v.is_sign_positive() {
        1.0
    } else {
        0.0
    }
}

/// Enforces per-band energy conservation on `(absorption, transmission)` and
/// returns `(absorption, reflection, transmission)` such that every component
/// is finite in `[0.0, 1.0]` and `absorption + reflection + transmission <= 1.0`
/// (which guarantees `transmission + reflection <= 1.0`).
#[must_use]
pub fn conserve_energy_band(absorption: f32, transmission: f32) -> (f32, f32, f32) {
    let mut a = clamp_unit(absorption);
    let mut t = clamp_unit(transmission);
    let sum = a + t;
    if !sum.is_finite() {
        a = 0.0;
        t = 0.0;
    } else if sum > 1.0 {
        let inv = 1.0 / sum;
        a = clamp_unit(a * inv);
        t = clamp_unit(t * inv);
        if a + t > 1.0 {
            t = (1.0 - a).max(0.0);
        }
    }
    let r = (1.0 - a - t).clamp(0.0, 1.0);
    (a, r, t)
}

/// Energy-conserving acoustic surface material properties.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcousticMaterial {
    /// Material identifier.
    pub id: MaterialId,
    /// Human-readable material label.
    pub name: String,
    /// Fraction of incident energy absorbed into heat per band.
    pub absorption: AcousticBands,
    /// Fraction of reflected energy scattered diffusely per band.
    pub scattering: AcousticBands,
    /// Fraction of incident energy transmitted through nominal thickness per band.
    pub transmission: AcousticBands,
    /// Nominal physical thickness in meters (strictly positive).
    pub thickness_m: f32,
}

impl AcousticMaterial {
    /// Creates a material and enforces per-band energy conservation.
    #[must_use]
    pub fn new(
        id: MaterialId,
        name: impl Into<String>,
        absorption: AcousticBands,
        scattering: AcousticBands,
        transmission: AcousticBands,
        thickness_m: f32,
    ) -> Self {
        let (a_l, _, t_l) = conserve_energy_band(absorption.low, transmission.low);
        let (a_m, _, t_m) = conserve_energy_band(absorption.mid, transmission.mid);
        let (a_h, _, t_h) = conserve_energy_band(absorption.high, transmission.high);
        let safe_thickness = if thickness_m.is_finite() {
            thickness_m.clamp(0.001, 10.0)
        } else {
            0.1
        };
        Self {
            id,
            name: name.into(),
            absorption: AcousticBands::new(a_l, a_m, a_h),
            scattering: scattering.clamped(),
            transmission: AcousticBands::new(t_l, t_m, t_h),
            thickness_m: safe_thickness,
        }
    }

    /// Returns reflected energy fraction per band (`1 - absorption - transmission`).
    #[must_use]
    pub fn reflection(&self) -> AcousticBands {
        let (_, r_l, _) = conserve_energy_band(self.absorption.low, self.transmission.low);
        let (_, r_m, _) = conserve_energy_band(self.absorption.mid, self.transmission.mid);
        let (_, r_h, _) = conserve_energy_band(self.absorption.high, self.transmission.high);
        AcousticBands::new(r_l, r_m, r_h)
    }

    /// Returns true if every band satisfies finite energy conservation.
    #[must_use]
    pub fn is_energy_conserving(&self) -> bool {
        let r = self.reflection();
        let check = |a: f32, rf: f32, t: f32| {
            a.is_finite()
                && rf.is_finite()
                && t.is_finite()
                && (0.0..=1.0).contains(&a)
                && (0.0..=1.0).contains(&rf)
                && (0.0..=1.0).contains(&t)
                && t + rf <= 1.0 + 1.0e-5
                && a + rf + t <= 1.0 + 1.0e-5
        };
        check(self.absorption.low, r.low, self.transmission.low)
            && check(self.absorption.mid, r.mid, self.transmission.mid)
            && check(self.absorption.high, r.high, self.transmission.high)
    }

    /// Computes effective transmission scaled by an optional actual wall span in meters.
    ///
    /// At nominal thickness `self.thickness_m`, returns `self.transmission`. Thicker
    /// walls attenuate exponentially (`t^(span / nominal)`), while thinner walls let
    /// proportionally more energy through without ever violating `[0.0, 1.0]`.
    #[must_use]
    pub fn effective_transmission(&self, thickness_override_m: Option<f32>) -> AcousticBands {
        let nominal = self.thickness_m.max(0.001);
        let ratio = match thickness_override_m {
            Some(span) if span.is_finite() && span > 0.0 => (span / nominal).clamp(0.1, 20.0),
            _ => 1.0,
        };
        let scale_band = |t: f32| {
            let c = clamp_unit(t);
            if c <= 0.0 {
                0.0
            } else {
                clamp_unit(c.powf(ratio))
            }
        };
        AcousticBands::new(
            scale_band(self.transmission.low),
            scale_band(self.transmission.mid),
            scale_band(self.transmission.high),
        )
    }
}

/// Nine built-in physical acoustic material presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MaterialPreset {
    /// Dense masonry stone wall.
    Stone,
    /// Structural hardwood plank or panel.
    Wood,
    /// Heavy pile carpet over pad.
    Carpet,
    /// Single- or double-pane architectural glass.
    Glass,
    /// Sheet or structural steel/aluminum.
    Metal,
    /// Shrubbery, leaves, and branches.
    Foliage,
    /// Calm water surface.
    WaterSurface,
    /// Heavy theatrical curtain or drapery.
    CurtainFabric,
    /// Poured reinforced concrete.
    Concrete,
}

impl MaterialPreset {
    /// Ordered list of all nine built-in presets.
    pub const ALL: [Self; 9] = [
        Self::Stone,
        Self::Wood,
        Self::Carpet,
        Self::Glass,
        Self::Metal,
        Self::Foliage,
        Self::WaterSurface,
        Self::CurtainFabric,
        Self::Concrete,
    ];

    /// Stable preset identifier.
    #[must_use]
    pub const fn id(self) -> MaterialId {
        match self {
            Self::Stone => MaterialId(1),
            Self::Wood => MaterialId(2),
            Self::Carpet => MaterialId(3),
            Self::Glass => MaterialId(4),
            Self::Metal => MaterialId(5),
            Self::Foliage => MaterialId(6),
            Self::WaterSurface => MaterialId(7),
            Self::CurtainFabric => MaterialId(8),
            Self::Concrete => MaterialId(9),
        }
    }

    /// Canonical ASCII preset name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stone => "Stone",
            Self::Wood => "Wood",
            Self::Carpet => "Carpet",
            Self::Glass => "Glass",
            Self::Metal => "Metal",
            Self::Foliage => "Foliage",
            Self::WaterSurface => "WaterSurface",
            Self::CurtainFabric => "CurtainFabric",
            Self::Concrete => "Concrete",
        }
    }

    /// Builds the energy-conserving [`AcousticMaterial`] for this preset.
    #[must_use]
    pub fn material(self) -> AcousticMaterial {
        match self {
            Self::Stone => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.02, 0.03, 0.05),
                AcousticBands::new(0.15, 0.25, 0.35),
                AcousticBands::new(0.01, 0.005, 0.001),
                0.35,
            ),
            Self::Wood => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.15, 0.10, 0.08),
                AcousticBands::new(0.20, 0.30, 0.35),
                AcousticBands::new(0.12, 0.06, 0.02),
                0.08,
            ),
            Self::Carpet => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.05, 0.25, 0.65),
                AcousticBands::new(0.30, 0.50, 0.70),
                AcousticBands::new(0.10, 0.05, 0.02),
                0.03,
            ),
            Self::Glass => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.18, 0.06, 0.04),
                AcousticBands::new(0.05, 0.08, 0.10),
                AcousticBands::new(0.25, 0.15, 0.08),
                0.02,
            ),
            Self::Metal => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.01, 0.01, 0.02),
                AcousticBands::new(0.08, 0.12, 0.18),
                AcousticBands::new(0.05, 0.02, 0.01),
                0.05,
            ),
            Self::Foliage => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.10, 0.25, 0.45),
                AcousticBands::new(0.55, 0.75, 0.85),
                AcousticBands::new(0.80, 0.55, 0.25),
                0.50,
            ),
            Self::WaterSurface => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.01, 0.01, 0.02),
                AcousticBands::new(0.12, 0.20, 0.28),
                AcousticBands::new(0.03, 0.01, 0.005),
                1.00,
            ),
            Self::CurtainFabric => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.14, 0.35, 0.60),
                AcousticBands::new(0.40, 0.60, 0.75),
                AcousticBands::new(0.65, 0.40, 0.18),
                0.015,
            ),
            Self::Concrete => AcousticMaterial::new(
                self.id(),
                self.name(),
                AcousticBands::new(0.01, 0.02, 0.03),
                AcousticBands::new(0.10, 0.20, 0.30),
                AcousticBands::new(0.008, 0.003, 0.0005),
                0.40,
            ),
        }
    }
}

/// Deterministic lookup table mapping [`MaterialId`] to [`AcousticMaterial`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialLibrary {
    materials: BTreeMap<MaterialId, AcousticMaterial>,
    fallback: AcousticMaterial,
}

impl Default for MaterialLibrary {
    fn default() -> Self {
        Self::with_presets()
    }
}

impl MaterialLibrary {
    /// Creates a library pre-populated with all nine built-in [`MaterialPreset`] values.
    #[must_use]
    pub fn with_presets() -> Self {
        let mut materials = BTreeMap::new();
        for preset in MaterialPreset::ALL {
            materials.insert(preset.id(), preset.material());
        }
        Self {
            materials,
            fallback: MaterialPreset::Stone.material(),
        }
    }

    /// Inserts or replaces a material in the library.
    pub fn insert(&mut self, material: AcousticMaterial) {
        self.materials.insert(material.id, material);
    }

    /// Looks up a material by ID, falling back to `Stone` if unknown.
    #[must_use]
    pub fn get(&self, id: MaterialId) -> &AcousticMaterial {
        self.materials.get(&id).unwrap_or(&self.fallback)
    }

    /// Returns the number of registered materials.
    #[must_use]
    pub fn len(&self) -> usize {
        self.materials.len()
    }

    /// Returns true if no materials are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }
}
