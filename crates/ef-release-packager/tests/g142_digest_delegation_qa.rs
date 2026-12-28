//! G142.9 regression QA confirming `ef_release_packager::sha256::Sha256`
//! delegates directly to `ef_core::digest::Sha256` with NIST and streaming parity.

#![forbid(unsafe_code)]

use ef_release_packager::sha256::{
    NIST_SHA256_ABC, NIST_SHA256_EMPTY, Sha256, verify_nist_vectors,
};
use ef_release_packager::{sha256_bytes, sha256_hex};

#[test]
fn packager_streaming_digest_matches_core_and_nist_vectors() {
    assert!(verify_nist_vectors());
    assert_eq!(sha256_hex(b""), NIST_SHA256_EMPTY);
    assert_eq!(sha256_hex(b"abc"), NIST_SHA256_ABC);

    for len in [0usize, 1, 55, 56, 63, 64, 65, 119, 128, 257] {
        let data: Vec<u8> = (0..len).map(|i| ((i * 19 + 3) & 0xff) as u8).collect();
        let expected_bytes = sha256_bytes(&data);
        let expected_hex = sha256_hex(&data);
        for chunk in [1usize, 7, 32, 64] {
            let mut hasher = Sha256::new();
            for slice in data.chunks(chunk) {
                hasher.update(slice);
            }
            assert_eq!(hasher.finalize(), expected_bytes);
            assert_eq!(ef_core::digest::sha256(&data), expected_bytes);
            assert_eq!(ef_core::digest::sha256_hex(&data), expected_hex);
        }
    }
}
