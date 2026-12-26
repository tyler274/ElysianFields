//! Deterministic 64-bit FNV-1a hashing helpers for cross-platform digests.

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Incremental 64-bit FNV-1a hasher producing identical results on native and Wasm targets.
#[derive(Debug, Clone, Copy)]
pub struct Fnv1a64 {
    state: u64,
}

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv1a64 {
    /// Creates a new hasher seeded with the standard FNV-1a offset basis.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FNV_OFFSET_BASIS,
        }
    }

    /// Feeds raw bytes into the digest.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(FNV_PRIME);
        }
    }

    /// Feeds a length-prefixed UTF-8 string into the digest to avoid boundary collisions.
    pub fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    /// Feeds a `u32` in little-endian byte order.
    pub fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds an `i32` in little-endian byte order.
    pub fn write_i32(&mut self, value: i32) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds a `u64` in little-endian byte order.
    pub fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds a boolean as a single byte (`0` or `1`).
    pub fn write_bool(&mut self, value: bool) {
        self.write_bytes(&[u8::from(value)]);
    }

    /// Returns the finalized 64-bit digest.
    #[must_use]
    pub const fn finish(self) -> u64 {
        self.state
    }
}

/// Computes the 64-bit FNV-1a hash of a byte slice.
#[must_use]
pub fn fnv1a_64_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_bytes(bytes);
    hasher.finish()
}
