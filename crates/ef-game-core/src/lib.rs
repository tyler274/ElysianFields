//! Shared headless pure-Rust utilities for Elysian Fields game crates.
//!
//! Provides deterministic hashing (`digest`), PRNG (`prng`), PCM16 encoding
//! (`pcm`), and the canonical Book 1-4B Spoiler Firewall confusable normalizer
//! (`spoiler_norm`) with zero external fanout into non-game crates.

#![forbid(unsafe_code)]

pub mod digest;
pub mod pcm;
pub mod prng;
pub mod spoiler_norm;

pub use digest::{
    FNV1A_OFFSET_BASIS_64, FNV1A_PRIME_64, fnv1a_64, fnv1a_64_str, fnv1a_64_update, hex_encode,
    sha256, sha256_hex,
};
pub use pcm::{
    WAV_HEADER_BYTES, WavError, WavHeader, constant_power_pan_gains, encode_wav_pcm_s16le,
    parse_wav_header, soft_knee_limit,
};
pub use prng::SplitMix64;
pub use spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, fold_confusable_ascii,
    is_book_spoiler_gated, normalize_spoiler_scan_key, scrub_gated_spoiler,
};
