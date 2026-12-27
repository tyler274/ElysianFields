//! Pre-allocated fractional-sample circular delay line with cubic Hermite interpolation.

use crate::sanitize_sample;

/// Hard ceiling on pre-allocated delay line length (1,048,576 samples = 4 MiB).
pub const MAX_DELAY_SAMPLES: usize = 1 << 20;

/// Power-of-two ring buffer supporting zero-allocation linear and 4-point cubic Hermite reads.
#[derive(Debug, Clone)]
pub struct FractionalDelayLine {
    buffer: Vec<f32>,
    mask: usize,
    write_idx: usize,
    max_delay_samples: f32,
}

impl FractionalDelayLine {
    /// Allocates a circular buffer capable of holding at least `max_delay_samples`,
    /// capped at [`MAX_DELAY_SAMPLES`] to prevent allocation overflow panics.
    #[must_use]
    pub fn new(max_delay_samples: usize) -> Self {
        let capped = max_delay_samples.min(MAX_DELAY_SAMPLES);
        let min_len = capped.saturating_add(4).max(8);
        let capacity = min_len.next_power_of_two();
        Self {
            buffer: vec![0.0; capacity],
            mask: capacity - 1,
            write_idx: 0,
            max_delay_samples: capped as f32,
        }
    }

    /// Maximum supported delay in samples.
    #[must_use]
    pub fn max_delay_samples(&self) -> f32 {
        self.max_delay_samples
    }

    /// Zeroes the delay buffer and resets the write cursor.
    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_idx = 0;
    }

    /// Advances the write cursor and stores a sanitized sample.
    #[inline]
    pub fn push(&mut self, sample: f32) {
        self.write_idx = self.write_idx.wrapping_add(1) & self.mask;
        self.buffer[self.write_idx] = sanitize_sample(sample);
    }

    /// Reads at a fractional delay (in samples behind the most recently pushed sample)
    /// using 4-point cubic Hermite (Catmull-Rom) interpolation when `delay_samples >= 1.0`,
    /// falling back to linear interpolation in `[0.0, 1.0)`.
    #[inline]
    #[must_use]
    pub fn read_hermite(&self, delay_samples: f32) -> f32 {
        let d = if delay_samples.is_finite() {
            delay_samples.clamp(0.0, self.max_delay_samples)
        } else {
            0.0
        };
        if d < 1.0 {
            let y0 = self.buffer[self.write_idx];
            let y1 = self.buffer[self.write_idx.wrapping_sub(1) & self.mask];
            return sanitize_sample(y0 + (y1 - y0) * d);
        }

        let int_delay = d.floor() as usize;
        let t = d - int_delay as f32;
        let ym1 = self.buffer[self.write_idx.wrapping_sub(int_delay - 1) & self.mask];
        let y0 = self.buffer[self.write_idx.wrapping_sub(int_delay) & self.mask];
        let y1 = self.buffer[self.write_idx.wrapping_sub(int_delay + 1) & self.mask];
        let y2 = self.buffer[self.write_idx.wrapping_sub(int_delay + 2) & self.mask];

        let c0 = y0;
        let c1 = 0.5 * (y1 - ym1);
        let c2 = ym1 - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
        let c3 = 0.5 * (y2 - ym1) + 1.5 * (y0 - y1);
        sanitize_sample(((c3 * t + c2) * t + c1) * t + c0)
    }

    /// Reads at a fractional delay using linear interpolation.
    #[inline]
    #[must_use]
    pub fn read_linear(&self, delay_samples: f32) -> f32 {
        let d = if delay_samples.is_finite() {
            delay_samples.clamp(0.0, self.max_delay_samples)
        } else {
            0.0
        };
        let int_delay = d.floor() as usize;
        let t = d - int_delay as f32;
        let y0 = self.buffer[self.write_idx.wrapping_sub(int_delay) & self.mask];
        let y1 = self.buffer[self.write_idx.wrapping_sub(int_delay + 1) & self.mask];
        sanitize_sample(y0 + (y1 - y0) * t)
    }
}
