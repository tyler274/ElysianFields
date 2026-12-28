//! Canonical FIPS 180-4 SHA-256 digest re-exports backed by `ef-core`.

pub use ef_core::digest::{sha256 as sha256_bytes, sha256_hex};
