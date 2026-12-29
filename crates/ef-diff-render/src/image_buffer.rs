//! Frame buffers, sRGB/linear/OKLab color conversions, PNG encoding, and FNV-1a hashing.

use serde::{Deserialize, Serialize};

use crate::DiffRenderError;
use crate::diff_pixel_tolerance_and_psnr_bounds::MAX_FRAME_PIXELS;

use ef_core::digest::Fnv1a64Hasher;

/// Deterministic 8-bit sRGB RGBA image buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbaFrame {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Row-major RGBA8 pixel storage of length `width * height`.
    pub pixels: Vec<[u8; 4]>,
}

impl RgbaFrame {
    /// Construct and validate an [`RgbaFrame`] from explicit dimensions and pixel data.
    pub fn new(width: u32, height: u32, pixels: Vec<[u8; 4]>) -> Result<Self, DiffRenderError> {
        let frame = Self {
            width,
            height,
            pixels,
        };
        frame.validate()?;
        Ok(frame)
    }

    /// Allocate a uniform-color [`RgbaFrame`].
    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Result<Self, DiffRenderError> {
        let len = checked_pixel_count(width, height)?;
        Ok(Self {
            width,
            height,
            pixels: vec![rgba; len],
        })
    }

    /// Validate that dimensions are non-zero and match `pixels.len()`.
    pub fn validate(&self) -> Result<(), DiffRenderError> {
        let expected = checked_pixel_count(self.width, self.height)?;
        if self.pixels.len() != expected {
            return Err(DiffRenderError::InvalidBuffer {
                width: self.width,
                height: self.height,
                expected_len: expected,
                actual_len: self.pixels.len(),
            });
        }
        Ok(())
    }

    /// Fetch the RGBA pixel at `(x, y)` with bounds checking.
    #[must_use]
    pub fn get(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = (y as usize)
            .checked_mul(self.width as usize)?
            .checked_add(x as usize)?;
        self.pixels.get(idx).copied()
    }

    /// Pack pixels into a contiguous raw RGBA8 byte buffer.
    #[must_use]
    pub fn as_rgba_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len().saturating_mul(4));
        for px in &self.pixels {
            out.extend_from_slice(px);
        }
        out
    }
}

/// Deterministic linear HDR 32-bit floating-point RGBA image buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RgbaF32Frame {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Row-major linear HDR RGBA pixel storage of length `width * height`.
    pub pixels: Vec<[f32; 4]>,
}

impl RgbaF32Frame {
    /// Construct and validate an [`RgbaF32Frame`] from explicit dimensions and pixel data.
    pub fn new(width: u32, height: u32, pixels: Vec<[f32; 4]>) -> Result<Self, DiffRenderError> {
        let frame = Self {
            width,
            height,
            pixels,
        };
        frame.validate()?;
        Ok(frame)
    }

    /// Validate that dimensions are non-zero and match `pixels.len()`.
    pub fn validate(&self) -> Result<(), DiffRenderError> {
        let expected = checked_pixel_count(self.width, self.height)?;
        if self.pixels.len() != expected {
            return Err(DiffRenderError::InvalidBuffer {
                width: self.width,
                height: self.height,
                expected_len: expected,
                actual_len: self.pixels.len(),
            });
        }
        Ok(())
    }

    /// Return `true` if any pixel contains a `NaN` or infinite channel value.
    #[must_use]
    pub fn has_non_finite(&self) -> bool {
        self.pixels
            .iter()
            .any(|px| px.iter().any(|c| !c.is_finite()))
    }

    /// Count pixels containing at least one non-finite (`NaN` or `Inf`) channel.
    #[must_use]
    pub fn count_non_finite(&self) -> usize {
        self.pixels
            .iter()
            .filter(|px| px.iter().any(|c| !c.is_finite()))
            .count()
    }

    /// Return the maximum finite channel value across the buffer (`0.0` if empty or all non-finite).
    #[must_use]
    pub fn max_channel(&self) -> f32 {
        let mut max_val = 0.0_f32;
        let mut seen = false;
        for px in &self.pixels {
            for &c in px {
                if c.is_finite() && (!seen || c > max_val) {
                    max_val = c;
                    seen = true;
                }
            }
        }
        max_val
    }
}

/// Convert an 8-bit sRGB channel value (`0..=255`) into linear light (`0.0..=1.0`).
#[must_use]
pub fn srgb_to_linear(channel: u8) -> f32 {
    let s = f32::from(channel) / 255.0;
    srgb_norm_to_linear(s)
}

/// Convert a linear light channel value into an 8-bit sRGB value (`0..=255`).
///
/// Non-finite values map cleanly to `0`, and finite values are clamped to `0.0..=1.0`.
#[must_use]
pub fn linear_to_srgb(linear: f32) -> u8 {
    if !linear.is_finite() {
        return 0;
    }
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Convert normalized sRGB `[r, g, b]` in `0.0..=1.0` to perceptual OKLab `[L, a, b]`.
#[must_use]
pub fn srgb_to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let r = srgb_norm_to_linear(sanitize_unit(rgb[0]));
    let g = srgb_norm_to_linear(sanitize_unit(rgb[1]));
    let b = srgb_norm_to_linear(sanitize_unit(rgb[2]));

    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;

    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();

    [
        0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    ]
}

/// Compute the Euclidean OKLab color difference (`delta E`) between two OKLab triples.
#[must_use]
pub fn oklab_delta_e(a: [f32; 3], b: [f32; 3]) -> f32 {
    if !a.iter().all(|v| v.is_finite()) || !b.iter().all(|v| v.is_finite()) {
        return 0.0;
    }
    let dl = f64::from(a[0]) - f64::from(b[0]);
    let da = f64::from(a[1]) - f64::from(b[1]);
    let db = f64::from(a[2]) - f64::from(b[2]);
    let dist = (dl * dl + da * da + db * db).max(0.0).sqrt();
    if dist.is_finite() {
        dist.min(f64::from(f32::MAX)) as f32
    } else {
        0.0
    }
}

/// Encode an [`RgbaFrame`] into PNG bytes using `ef_card_assets::encode_rgba_png`.
pub fn encode_frame_png(frame: &RgbaFrame) -> Result<Vec<u8>, DiffRenderError> {
    frame.validate()?;
    let bytes = frame.as_rgba_bytes();
    Ok(ef_card_assets::encode_rgba_png(
        frame.width,
        frame.height,
        &bytes,
    )?)
}

/// Compute a deterministic 64-bit FNV-1a digest over frame dimensions and RGBA bytes.
#[must_use]
pub fn fnv1a_frame_hash(frame: &RgbaFrame) -> u64 {
    let mut hasher = Fnv1a64Hasher::new();
    hasher.write_u32(frame.width);
    hasher.write_u32(frame.height);
    for px in &frame.pixels {
        hasher.write_bytes(px);
    }
    hasher.finish()
}

fn checked_pixel_count(width: u32, height: u32) -> Result<usize, DiffRenderError> {
    if width == 0 || height == 0 {
        return Err(DiffRenderError::InvalidBuffer {
            width,
            height,
            expected_len: 0,
            actual_len: 0,
        });
    }
    let count =
        (width as usize)
            .checked_mul(height as usize)
            .ok_or(DiffRenderError::InvalidBuffer {
                width,
                height,
                expected_len: usize::MAX,
                actual_len: 0,
            })?;
    if (count as u64) > MAX_FRAME_PIXELS {
        return Err(DiffRenderError::InvalidBuffer {
            width,
            height,
            expected_len: count,
            actual_len: 0,
        });
    }
    Ok(count)
}

#[inline]
fn srgb_norm_to_linear(s: f32) -> f32 {
    if s <= 0.040_45 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
