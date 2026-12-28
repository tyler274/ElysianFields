//! Canonical RIFF/WAVE PCM encoding, header parsing, limiting, and panning helpers.
//!
//! Pure-Rust, zero-unsafe, deterministic across native and `wasm32` targets.

use std::f32::consts::FRAC_PI_2;

use thiserror::Error;

/// Byte size of a canonical 16-bit PCM RIFF/WAVE header.
pub const WAV_HEADER_BYTES: usize = 44;

const PCM_FORMAT_TAG: u16 = 1;
const PCM_BITS_PER_SAMPLE: u16 = 16;
const PCM_BYTES_PER_SAMPLE: u16 = 2;
const SOFT_KNEE_THRESHOLD: f32 = 0.75;
const SOFT_KNEE_HEADROOM: f32 = 0.23;
const SOFT_KNEE_CEILING: f32 = 0.98;

/// Parsed metadata from a canonical 44-byte RIFF/WAVE PCM header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavHeader {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub byte_rate: u32,
    pub block_align: u16,
    pub data_bytes: u32,
}

/// Errors produced when validating a canonical 44-byte RIFF/WAVE PCM header.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WavError {
    #[error("WAV buffer too short: expected at least {WAV_HEADER_BYTES} bytes, got {len}")]
    TooShort { len: usize },
    #[error("missing or invalid RIFF chunk signature")]
    InvalidRiffHeader,
    #[error("missing or invalid WAVE format signature")]
    InvalidWaveTag,
    #[error("missing or invalid fmt subchunk header")]
    InvalidFmtChunk,
    #[error("unsupported WAV audio format tag {audio_format}; expected PCM (1)")]
    UnsupportedFormat { audio_format: u16 },
    #[error("unsupported WAV bit depth {bits_per_sample}; expected 16-bit PCM")]
    UnsupportedBitsPerSample { bits_per_sample: u16 },
    #[error("invalid channel count {channels}; must be greater than 0")]
    InvalidChannelCount { channels: u16 },
    #[error("invalid sample rate {sample_rate_hz}; must be greater than 0")]
    InvalidSampleRate { sample_rate_hz: u32 },
    #[error("missing or invalid data subchunk signature")]
    InvalidDataChunk,
    #[error(
        "WAV data length mismatch: header declares {header_bytes} bytes, buffer holds {available_bytes}"
    )]
    DataLengthMismatch {
        header_bytes: u32,
        available_bytes: usize,
    },
    #[error("interleaved sample count {sample_count} is not divisible by channel count {channels}")]
    UnalignedSampleCount { sample_count: usize, channels: u16 },
    #[error("WAV header size overflow while computing {field}")]
    SizeOverflow { field: &'static str },
}

fn write_wav_pcm_s16le_header(
    out: &mut Vec<u8>,
    sample_rate_hz: u32,
    channels: u16,
    data_bytes: u32,
    byte_rate: u32,
    block_align: u16,
) {
    let riff_chunk_size = 36_u32.saturating_add(data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_chunk_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&PCM_FORMAT_TAG.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate_hz.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&PCM_BITS_PER_SAMPLE.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
}

/// Encodes interleaved 16-bit signed PCM samples losslessly as a canonical 44-byte-header WAV.
///
/// Preserves the full signed 16-bit range (`i16::MIN..=i16::MAX`) bit-for-bit and fails closed
/// on zero sample rate, zero channels, unaligned sample counts, or RIFF header size overflow.
pub fn wav_from_pcm_i16_le(
    samples: &[i16],
    sample_rate_hz: u32,
    channels: u16,
) -> Result<Vec<u8>, WavError> {
    if sample_rate_hz == 0 {
        return Err(WavError::InvalidSampleRate { sample_rate_hz });
    }
    if channels == 0 {
        return Err(WavError::InvalidChannelCount { channels });
    }
    if !samples.len().is_multiple_of(usize::from(channels)) {
        return Err(WavError::UnalignedSampleCount {
            sample_count: samples.len(),
            channels,
        });
    }
    let data_len = samples
        .len()
        .checked_mul(usize::from(PCM_BYTES_PER_SAMPLE))
        .ok_or(WavError::SizeOverflow {
            field: "data_bytes",
        })?;
    let Ok(data_bytes) = u32::try_from(data_len) else {
        return Err(WavError::SizeOverflow {
            field: "data_bytes",
        });
    };
    let _ = 36_u32
        .checked_add(data_bytes)
        .ok_or(WavError::SizeOverflow {
            field: "riff_chunk_size",
        })?;
    let block_align = channels
        .checked_mul(PCM_BYTES_PER_SAMPLE)
        .ok_or(WavError::SizeOverflow {
            field: "block_align",
        })?;
    let byte_rate = sample_rate_hz
        .checked_mul(u32::from(block_align))
        .ok_or(WavError::SizeOverflow { field: "byte_rate" })?;

    let mut out = Vec::with_capacity(WAV_HEADER_BYTES.saturating_add(data_len));
    write_wav_pcm_s16le_header(
        &mut out,
        sample_rate_hz,
        channels,
        data_bytes,
        byte_rate,
        block_align,
    );
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    Ok(out)
}

/// Encodes interleaved `f32` audio samples as a canonical 44-byte-header 16-bit signed PCM WAV.
///
/// Finite samples are clamped to `[-1.0, 1.0]`. `NaN` samples are mapped to `0.0`.
#[must_use]
pub fn encode_wav_pcm_s16le(sample_rate_hz: u32, channels: u16, interleaved: &[f32]) -> Vec<u8> {
    let data_bytes_usize = interleaved.len().saturating_mul(2);
    let data_bytes = u32::try_from(data_bytes_usize).unwrap_or(u32::MAX);
    let block_align = channels.saturating_mul(PCM_BYTES_PER_SAMPLE);
    let byte_rate = sample_rate_hz.saturating_mul(u32::from(block_align));

    let mut out = Vec::with_capacity(WAV_HEADER_BYTES.saturating_add(data_bytes_usize));
    write_wav_pcm_s16le_header(
        &mut out,
        sample_rate_hz,
        channels,
        data_bytes,
        byte_rate,
        block_align,
    );

    for &sample in interleaved {
        let clamped = if sample.is_nan() {
            0.0_f32
        } else {
            sample.clamp(-1.0_f32, 1.0_f32)
        };
        let quantized = (clamped * 32_767.0_f32).round() as i16;
        out.extend_from_slice(&quantized.to_le_bytes());
    }
    out
}

/// Validates and parses the header of a canonical 44-byte RIFF/WAVE 16-bit PCM payload.
pub fn parse_wav_header(bytes: &[u8]) -> Result<WavHeader, WavError> {
    if bytes.len() < WAV_HEADER_BYTES {
        return Err(WavError::TooShort { len: bytes.len() });
    }
    if &bytes[0..4] != b"RIFF" {
        return Err(WavError::InvalidRiffHeader);
    }
    if &bytes[8..12] != b"WAVE" {
        return Err(WavError::InvalidWaveTag);
    }
    if &bytes[12..16] != b"fmt " {
        return Err(WavError::InvalidFmtChunk);
    }
    let fmt_size = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    if fmt_size != 16 {
        return Err(WavError::InvalidFmtChunk);
    }
    let audio_format = u16::from_le_bytes([bytes[20], bytes[21]]);
    if audio_format != PCM_FORMAT_TAG {
        return Err(WavError::UnsupportedFormat { audio_format });
    }
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
    if channels == 0 {
        return Err(WavError::InvalidChannelCount { channels });
    }
    let sample_rate_hz = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    if sample_rate_hz == 0 {
        return Err(WavError::InvalidSampleRate { sample_rate_hz });
    }
    let byte_rate = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);
    let block_align = u16::from_le_bytes([bytes[32], bytes[33]]);
    let bits_per_sample = u16::from_le_bytes([bytes[34], bytes[35]]);
    if bits_per_sample != PCM_BITS_PER_SAMPLE {
        return Err(WavError::UnsupportedBitsPerSample { bits_per_sample });
    }
    if &bytes[36..40] != b"data" {
        return Err(WavError::InvalidDataChunk);
    }
    let data_bytes = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    let available_bytes = bytes.len() - WAV_HEADER_BYTES;
    if available_bytes < data_bytes as usize {
        return Err(WavError::DataLengthMismatch {
            header_bytes: data_bytes,
            available_bytes,
        });
    }

    Ok(WavHeader {
        sample_rate_hz,
        channels,
        bits_per_sample,
        byte_rate,
        block_align,
        data_bytes,
    })
}

/// Soft-knee limiter preserving headroom within `[-0.98, 0.98]`.
///
/// Non-finite inputs (`NaN`, `+inf`, `-inf`) map to `0.0`.
#[must_use]
pub fn soft_knee_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0_f32;
    }
    let abs = x.abs();
    if abs <= SOFT_KNEE_THRESHOLD {
        x
    } else {
        let sign = x.signum();
        let excess = abs - SOFT_KNEE_THRESHOLD;
        let compressed =
            SOFT_KNEE_THRESHOLD + SOFT_KNEE_HEADROOM * (excess / (SOFT_KNEE_HEADROOM + excess));
        (sign * compressed).clamp(-SOFT_KNEE_CEILING, SOFT_KNEE_CEILING)
    }
}

/// Computes constant-power stereo panning gains `(left, right)` for `pan` in `[-1.0, 1.0]`.
///
/// Non-finite `pan` values are treated as center (`0.0`).
#[must_use]
pub fn constant_power_pan_gains(pan: f32) -> (f32, f32) {
    let clamped = if pan.is_finite() {
        pan.clamp(-1.0_f32, 1.0_f32)
    } else {
        0.0_f32
    };
    let norm = (clamped + 1.0_f32) * 0.5_f32;
    let angle = norm * FRAC_PI_2;
    (
        angle.cos().clamp(0.0_f32, 1.0_f32),
        angle.sin().clamp(0.0_f32, 1.0_f32),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_and_parse_wav_roundtrip() {
        let samples = [
            0.0_f32,
            0.5,
            -0.5,
            2.0,
            -2.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        let wav = encode_wav_pcm_s16le(48_000, 2, &samples);
        assert_eq!(wav.len(), WAV_HEADER_BYTES + samples.len() * 2);
        let header = parse_wav_header(&wav).expect("valid wav header");
        assert_eq!(
            header,
            WavHeader {
                sample_rate_hz: 48_000,
                channels: 2,
                bits_per_sample: 16,
                byte_rate: 48_000 * 4,
                block_align: 4,
                data_bytes: (samples.len() * 2) as u32,
            }
        );

        let sample_at = |idx: usize| -> i16 {
            let start = WAV_HEADER_BYTES + idx * 2;
            i16::from_le_bytes([wav[start], wav[start + 1]])
        };
        assert_eq!(sample_at(0), 0);
        assert_eq!(sample_at(3), 32_767);
        assert_eq!(sample_at(4), -32_767);
        assert_eq!(sample_at(5), 0); // NaN mapped to 0.0
        assert_eq!(sample_at(6), 32_767); // +inf clamped to +1.0
        assert_eq!(sample_at(7), -32_767); // -inf clamped to -1.0
    }

    #[test]
    fn i16_le_wav_encoding_is_lossless_and_checks_bounds() {
        let samples = [i16::MIN, 0, i16::MAX, -1];
        let wav = wav_from_pcm_i16_le(&samples, 48_000, 2).expect("valid i16 wav");
        assert_eq!(wav.len(), WAV_HEADER_BYTES + samples.len() * 2);
        let header = parse_wav_header(&wav).expect("valid header");
        assert_eq!(header.sample_rate_hz, 48_000);
        assert_eq!(header.channels, 2);
        assert_eq!(header.data_bytes, 8);
        for (idx, expected) in samples.into_iter().enumerate() {
            let start = WAV_HEADER_BYTES + idx * 2;
            let actual = i16::from_le_bytes([wav[start], wav[start + 1]]);
            assert_eq!(actual, expected);
        }

        let empty = wav_from_pcm_i16_le(&[], 24_000, 1).expect("valid empty wav");
        assert_eq!(empty.len(), WAV_HEADER_BYTES);
        assert_eq!(
            parse_wav_header(&empty).expect("empty header").data_bytes,
            0
        );

        assert_eq!(
            wav_from_pcm_i16_le(&[], 0, 1),
            Err(WavError::InvalidSampleRate { sample_rate_hz: 0 })
        );
        assert_eq!(
            wav_from_pcm_i16_le(&[], 24_000, 0),
            Err(WavError::InvalidChannelCount { channels: 0 })
        );
        assert_eq!(
            wav_from_pcm_i16_le(&[0, 1, 2], 24_000, 2),
            Err(WavError::UnalignedSampleCount {
                sample_count: 3,
                channels: 2,
            })
        );
        assert_eq!(
            wav_from_pcm_i16_le(&[], 24_000, u16::MAX),
            Err(WavError::SizeOverflow {
                field: "block_align"
            })
        );
        assert_eq!(
            wav_from_pcm_i16_le(&[], u32::MAX, 2),
            Err(WavError::SizeOverflow { field: "byte_rate" })
        );
    }

    #[test]
    fn parse_wav_header_rejects_malformed_inputs() {
        assert_eq!(
            parse_wav_header(&[0_u8; 10]),
            Err(WavError::TooShort { len: 10 })
        );
        let mut bad = encode_wav_pcm_s16le(44_100, 1, &[0.0]);
        bad[0] = b'X';
        assert_eq!(parse_wav_header(&bad), Err(WavError::InvalidRiffHeader));

        let mut bad_wave = encode_wav_pcm_s16le(44_100, 1, &[0.0]);
        bad_wave[8] = b'X';
        assert_eq!(parse_wav_header(&bad_wave), Err(WavError::InvalidWaveTag));

        let mut bad_fmt = encode_wav_pcm_s16le(44_100, 1, &[0.0]);
        bad_fmt[20] = 3; // IEEE float
        assert_eq!(
            parse_wav_header(&bad_fmt),
            Err(WavError::UnsupportedFormat { audio_format: 3 })
        );

        let mut truncated = encode_wav_pcm_s16le(44_100, 1, &[0.0, 0.1]);
        truncated.pop();
        assert_eq!(
            parse_wav_header(&truncated),
            Err(WavError::DataLengthMismatch {
                header_bytes: 4,
                available_bytes: 3,
            })
        );
    }

    #[test]
    fn soft_knee_limit_preserves_headroom_and_maps_non_finite() {
        assert_eq!(soft_knee_limit(0.0), 0.0);
        assert_eq!(soft_knee_limit(0.5), 0.5);
        assert_eq!(soft_knee_limit(-0.75), -0.75);
        assert!(soft_knee_limit(10.0) <= 0.98 && soft_knee_limit(10.0) > 0.75);
        assert!(soft_knee_limit(-10.0) >= -0.98 && soft_knee_limit(-10.0) < -0.75);
        assert_eq!(soft_knee_limit(f32::NAN), 0.0);
        assert_eq!(soft_knee_limit(f32::INFINITY), 0.0);
        assert_eq!(soft_knee_limit(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn constant_power_pan_gains_conserve_power() {
        let (l_left, r_left) = constant_power_pan_gains(-1.0);
        assert!((l_left - 1.0).abs() < 1e-6);
        assert!(r_left.abs() < 1e-6);

        let (l_right, r_right) = constant_power_pan_gains(1.0);
        assert!(l_right.abs() < 1e-6);
        assert!((r_right - 1.0).abs() < 1e-6);

        for i in -10..=10 {
            let pan = i as f32 / 10.0;
            let (l, r) = constant_power_pan_gains(pan);
            assert!((l * l + r * r - 1.0).abs() < 1e-5);
        }
        let (lc, rc) = constant_power_pan_gains(f32::NAN);
        assert!((lc - rc).abs() < 1e-6);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_soft_knee_limit_bounds() {
        let x: f32 = kani::any();
        let y = soft_knee_limit(x);
        assert!(y.is_finite());
        assert!(y >= -0.98_f32 && y <= 0.98_f32);
    }

    #[kani::proof]
    fn verify_constant_power_pan_gains_bounds() {
        let pan: f32 = kani::any();
        let (l, r) = constant_power_pan_gains(pan);
        assert!(l.is_finite() && r.is_finite());
        assert!(l >= 0.0_f32 && l <= 1.0_f32);
        assert!(r >= 0.0_f32 && r <= 1.0_f32);
    }

    #[kani::proof]
    fn verify_encode_wav_header_length_exact() {
        let s0: f32 = kani::any();
        let s1: f32 = kani::any();
        let wav = encode_wav_pcm_s16le(48_000, 2, &[s0, s1]);
        assert_eq!(wav.len(), WAV_HEADER_BYTES + 4);
        assert!(parse_wav_header(&wav).is_ok());
    }
}
