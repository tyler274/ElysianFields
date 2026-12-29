//! Shared headless domain foundation for Elysian Fields.
//!
//! This crate is strictly free of rendering engine dependencies and owns:
//! - Validated typed identifiers (`SessionId`, `PracticeId`, `PhysicianId`, etc.)
//! - Product boundary classification (`CurieClinic` vs `CurieMobile`)
//! - Segment-bounded `/elysianfields` subpath normalization and loopback override safety
//! - Nine-language localization (`Locale` + `TextDirection`)
//! - WCAG 2.1 AA theme tokens and contrast verification
//! - Structured authentication/authorization refusal codes
//! - Canonical pure-Rust digest (`digest`), deterministic PRNG (`prng`), and PCM audio (`pcm`) helpers
//! - Re-exported `blake3` and `glam` crates for workspace-wide math and hashing reuse

#![forbid(unsafe_code)]

pub mod digest;
pub mod error;
pub mod id;
pub mod locale;
pub mod pcm;
pub mod prng;
pub mod product;
pub mod refusal;
pub mod spoiler_norm;
pub mod subpath;
pub mod telemetry;
pub mod theme;

pub use blake3;
pub use digest::{
    FNV1A_OFFSET_BASIS_64, FNV1A_PRIME_64, blake3_hash, blake3_hex, fnv1a_64, fnv1a_64_str,
    fnv1a_64_update, hex_encode, sha256, sha256_hex,
};
pub use error::{CoreError, IdError, SubpathError};
pub use glam;
pub use id::{
    AttemptId, ChatId, CitationId, CommandId, IdempotencyKey, PatientId, PhysicianId, PracticeId,
    RequestId, ResponseId, RunId, SessionId, SourceKey, TabId, TurnId, WorkItemId, WorkspaceId,
};
pub use locale::{LOCALE_STORAGE_KEY, Locale, TextDirection};
pub use pcm::{
    WAV_HEADER_BYTES, WavError, WavHeader, constant_power_pan_gains, encode_wav_pcm_s16le,
    parse_wav_header, soft_knee_limit, wav_from_pcm_i16_le,
};
pub use prng::SplitMix64;
pub use product::ProductBoundary;
pub use refusal::{RefusalCode, StructuredRefusal};
pub use spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, fold_confusable_ascii,
    is_book_spoiler_gated, normalize_spoiler_scan_key, scrub_gated_spoiler,
};
pub use subpath::{CachePolicy, LoopbackApiOverride, Subpath};
pub use telemetry::{
    ACCESS_LOG_JSON_ENV, AccessLogRingBuffer, DEFAULT_ACCESS_LOG_CAPACITY, HttpRequestId,
    REQUEST_ID_HEADER, ShutdownSignal, TelemetryPhiViolation, ZeroPhiAccessEvent,
    ZeroPhiRouteTemplate, assert_zero_phi, normalize_route_template,
};
pub use theme::{RgbColor, ThemeMode, ThemePalette};
