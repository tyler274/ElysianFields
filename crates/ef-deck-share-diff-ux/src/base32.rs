//! Pure-Rust RFC 4648 base32 codec (uppercase `A-Z2-7`, no padding).

use crate::error::ShareDiffError;

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Encodes `input` using RFC 4648 base32 without `=` padding.
#[must_use]
pub fn encode_unpadded(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }

    let out_len = (input.len().saturating_mul(8)).div_ceil(5);
    let mut out = String::with_capacity(out_len);
    let mut buffer: u32 = 0;
    let mut bits: u8 = 0;

    for byte in input {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((buffer >> bits) & 0x1F) as usize;
            out.push(char::from(ALPHABET[idx]));
        }
    }

    if bits > 0 {
        let idx = ((buffer << (5 - bits)) & 0x1F) as usize;
        out.push(char::from(ALPHABET[idx]));
    }

    out
}

/// Decodes an unpadded uppercase RFC 4648 base32 string.
///
/// Rejects padding characters, lowercase or non-alphabet symbols, invalid
/// quantum lengths (`1`, `3`, `6` mod `8`), and non-zero canonical trailing bits.
pub fn decode_unpadded(encoded: &str) -> Result<Vec<u8>, ShareDiffError> {
    if encoded.is_empty() {
        return Ok(Vec::new());
    }

    let rem = encoded.len() % 8;
    if matches!(rem, 1 | 3 | 6) {
        return Err(ShareDiffError::InvalidBase32 {
            reason: "invalid base32 quantum length",
        });
    }

    let mut out = Vec::with_capacity((encoded.len().saturating_mul(5)) / 8);
    let mut buffer: u32 = 0;
    let mut bits: u8 = 0;

    for byte in encoded.bytes() {
        let val = decode_symbol(byte).ok_or(ShareDiffError::InvalidBase32 {
            reason: "character outside uppercase RFC 4648 alphabet A-Z2-7",
        })?;
        buffer = (buffer << 5) | u32::from(val);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xFF) as u8);
        }
    }

    if bits > 0 {
        let mask = (1u32 << bits) - 1;
        if (buffer & mask) != 0 {
            return Err(ShareDiffError::InvalidBase32 {
                reason: "non-zero canonical trailing bits",
            });
        }
    }

    Ok(out)
}

#[inline]
const fn decode_symbol(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'2'..=b'7' => Some((byte - b'2') + 26),
        _ => None,
    }
}
