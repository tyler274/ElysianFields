//! Deterministic 64-bit FNV-1a hashing utilities for replay-safe digests.

/// Standard 64-bit FNV-1a offset basis.
pub const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// Standard 64-bit FNV-1a prime.
pub const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Feeds raw bytes into an FNV-1a state.
#[inline]
pub fn fnv_bytes(state: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *state ^= u64::from(b);
        *state = state.wrapping_mul(FNV_PRIME);
    }
}

/// Feeds a `u8` tag byte into an FNV-1a state.
#[inline]
pub fn fnv_u8(state: &mut u64, value: u8) {
    fnv_bytes(state, &[value]);
}

/// Feeds a `bool` into an FNV-1a state.
#[inline]
pub fn fnv_bool(state: &mut u64, value: bool) {
    fnv_u8(state, u8::from(value));
}

/// Feeds a little-endian `u32` into an FNV-1a state.
#[inline]
pub fn fnv_u32(state: &mut u64, value: u32) {
    fnv_bytes(state, &value.to_le_bytes());
}

/// Feeds a little-endian `i32` into an FNV-1a state.
#[inline]
pub fn fnv_i32(state: &mut u64, value: i32) {
    fnv_bytes(state, &value.to_le_bytes());
}

/// Feeds a little-endian `u64` into an FNV-1a state.
#[inline]
pub fn fnv_u64(state: &mut u64, value: u64) {
    fnv_bytes(state, &value.to_le_bytes());
}

/// Feeds a length-prefixed UTF-8 string into an FNV-1a state.
#[inline]
pub fn fnv_str(state: &mut u64, value: &str) {
    fnv_u64(state, value.len() as u64);
    fnv_bytes(state, value.as_bytes());
}

/// Feeds an optional length-prefixed UTF-8 string into an FNV-1a state.
#[inline]
pub fn fnv_opt_str(state: &mut u64, value: Option<&str>) {
    match value {
        Some(s) => {
            fnv_u8(state, 1);
            fnv_str(state, s);
        }
        None => fnv_u8(state, 0),
    }
}

/// Feeds an `f32` into an FNV-1a state, canonicalizing `-0.0` to `+0.0`.
#[inline]
pub fn fnv_f32(state: &mut u64, value: f32) {
    let canonical = if value == 0.0 { 0.0_f32 } else { value };
    fnv_bytes(state, &canonical.to_bits().to_le_bytes());
}

/// Feeds a 3-component float vector into an FNV-1a state.
#[inline]
pub fn fnv_vec3(state: &mut u64, v: [f32; 3]) {
    fnv_f32(state, v[0]);
    fnv_f32(state, v[1]);
    fnv_f32(state, v[2]);
}
