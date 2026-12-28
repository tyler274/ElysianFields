//! FIPS 180-4 SHA-256 re-exports from `ef-core` and checksum verification helpers.
//!
//! `wasm32-unknown-unknown`-clean and strictly safe Rust.

use crate::error::PackagerError;
use std::fmt::Write as _;

/// Expected NIST FIPS 180-4 SHA-256 digest of the empty byte slice `""`.
pub const NIST_SHA256_EMPTY: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// Expected NIST FIPS 180-4 SHA-256 digest of `"abc"`.
pub const NIST_SHA256_ABC: &str =
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

/// Canonical streaming and one-shot FIPS 180-4 SHA-256 primitives from `ef-core`.
pub use ef_core::digest::{Sha256, sha256 as sha256_bytes, sha256_hex};

/// Validates that `hex` is exactly 64 lowercase hexadecimal ASCII characters.
pub fn validate_sha256_hex(hex: &str) -> Result<(), PackagerError> {
    let valid = hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if valid {
        Ok(())
    } else {
        Err(PackagerError::InvalidSha256Hex(hex.to_owned()))
    }
}

/// Verifies `bytes` against an expected lowercase SHA-256 hex digest.
pub fn verify_sha256(path: &str, bytes: &[u8], expected_hex: &str) -> Result<(), PackagerError> {
    validate_sha256_hex(expected_hex)?;
    let actual = sha256_hex(bytes);
    if actual == expected_hex {
        Ok(())
    } else {
        Err(PackagerError::ChecksumMismatch {
            path: path.to_owned(),
            expected: expected_hex.to_owned(),
            actual,
        })
    }
}

/// Formats a deterministic `SHA256SUMS` file sorted by path.
pub fn format_checksums_file(entries: &[(String, String)]) -> Result<String, PackagerError> {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = String::new();
    for (path, digest) in sorted {
        validate_sha256_hex(&digest)?;
        let _ = writeln!(&mut out, "{digest}  {path}");
    }
    Ok(out)
}

/// Verifies the built-in NIST FIPS 180-4 test vectors (`""` and `"abc"`).
#[must_use]
pub fn verify_nist_vectors() -> bool {
    sha256_hex(b"") == NIST_SHA256_EMPTY && sha256_hex(b"abc") == NIST_SHA256_ABC
}
