//! HDR-safe linear RGBA palettes for all ten Paths and all seven Elements.

use bevy::color::LinearRgba;
use ef_hsr_sets::{ElementalType, PathIdentity};
use serde::{Deserialize, Serialize};

/// Serializable linear RGBA color supporting HDR emissive intensities (`0.0..=4.0`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LinearColorRgba {
    /// Linear red channel.
    pub r: f32,
    /// Linear green channel.
    pub g: f32,
    /// Linear blue channel.
    pub b: f32,
    /// Linear alpha channel.
    pub a: f32,
}

impl LinearColorRgba {
    /// Constructs a new [`LinearColorRgba`] from individual linear channels.
    #[must_use]
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Returns `true` when all channels are finite, RGB are in `0.0..=4.0`, and alpha is in `0.0..=1.0`.
    #[must_use]
    pub fn is_hdr_safe(self) -> bool {
        let rgb_ok = [self.r, self.g, self.b]
            .into_iter()
            .all(|c| c.is_finite() && (0.0..=4.0).contains(&c));
        let alpha_ok = self.a.is_finite() && (0.0..=1.0).contains(&self.a);
        rgb_ok && alpha_ok
    }

    /// Converts this color into a `bevy::color::LinearRgba`.
    #[must_use]
    pub const fn to_bevy_linear(self) -> LinearRgba {
        LinearRgba::new(self.r, self.g, self.b, self.a)
    }
}

impl From<LinearColorRgba> for LinearRgba {
    fn from(value: LinearColorRgba) -> Self {
        value.to_bevy_linear()
    }
}

impl From<LinearRgba> for LinearColorRgba {
    fn from(value: LinearRgba) -> Self {
        Self::new(value.red, value.green, value.blue, value.alpha)
    }
}

/// Returns the distinct HDR-safe emissive color associated with each of the ten HSR Paths.
#[must_use]
pub const fn path_palette(path: PathIdentity) -> LinearColorRgba {
    match path {
        PathIdentity::Destruction => LinearColorRgba::new(2.20, 0.34, 0.18, 1.0),
        PathIdentity::Preservation => LinearColorRgba::new(0.45, 1.15, 2.35, 1.0),
        PathIdentity::Hunt => LinearColorRgba::new(0.32, 1.95, 1.48, 1.0),
        PathIdentity::Abundance => LinearColorRgba::new(0.42, 2.10, 0.68, 1.0),
        PathIdentity::Nihility => LinearColorRgba::new(1.12, 0.28, 2.15, 1.0),
        PathIdentity::Elation => LinearColorRgba::new(2.45, 0.52, 1.38, 1.0),
        PathIdentity::Harmony => LinearColorRgba::new(2.30, 1.85, 0.48, 1.0),
        PathIdentity::Erudition => LinearColorRgba::new(0.55, 1.68, 2.50, 1.0),
        PathIdentity::Remembrance => LinearColorRgba::new(1.45, 1.92, 2.40, 1.0),
        PathIdentity::Propagation => LinearColorRgba::new(1.38, 2.18, 0.32, 1.0),
    }
}

/// Returns the distinct HDR-safe emissive color associated with each of the seven combat Elements.
#[must_use]
pub const fn element_palette(element: ElementalType) -> LinearColorRgba {
    match element {
        ElementalType::Physical => LinearColorRgba::new(1.65, 1.62, 1.54, 1.0),
        ElementalType::Fire => LinearColorRgba::new(2.60, 0.58, 0.14, 1.0),
        ElementalType::Ice => LinearColorRgba::new(0.58, 1.88, 2.65, 1.0),
        ElementalType::Lightning => LinearColorRgba::new(1.52, 0.46, 2.55, 1.0),
        ElementalType::Wind => LinearColorRgba::new(0.28, 2.15, 1.32, 1.0),
        ElementalType::Quantum => LinearColorRgba::new(0.54, 0.42, 2.38, 1.0),
        ElementalType::Imaginary => LinearColorRgba::new(2.50, 2.05, 0.36, 1.0),
    }
}
