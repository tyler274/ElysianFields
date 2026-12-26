//! Typed errors for compact deck share code encoding, decoding, and diffing.

use thiserror::Error;

/// Errors returned by share code codec, digest, and JSON helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ShareDiffError {
    /// Share code string exceeded the configured maximum character length.
    #[error("share code length {actual} exceeds maximum {max}")]
    ShareCodeTooLarge { actual: usize, max: usize },

    /// Raw binary payload exceeded the configured maximum byte length.
    #[error("payload size {actual} bytes exceeds maximum {max} bytes")]
    PayloadTooLarge { actual: usize, max: usize },

    /// Deck contains more entries than the share format permits.
    #[error("deck entry count {actual} exceeds maximum {max}")]
    TooManyEntries { actual: usize, max: usize },

    /// Deck name exceeded the maximum UTF-8 byte length.
    #[error("deck name length {actual} bytes exceeds maximum {max} bytes")]
    DeckNameTooLong { actual: usize, max: usize },

    /// Card name is empty after trimming or exceeded the maximum UTF-8 byte length.
    #[error("invalid card name length {actual} bytes (expected 1..={max})")]
    InvalidCardNameLength { actual: usize, max: usize },

    /// Card quantity is zero or exceeds the per-entry maximum.
    #[error("invalid card quantity {actual} for '{card}' (expected 1..={max})")]
    InvalidQuantity { card: String, actual: u32, max: u16 },

    /// Declared Bracket is outside `1..=5`.
    #[error("invalid declared bracket {actual} (expected 1..=5)")]
    InvalidBracket { actual: u8 },

    /// Share code is missing the required version prefix (`EFDECK1:`).
    #[error("invalid share code prefix (expected '{expected}')")]
    InvalidPrefix { expected: &'static str },

    /// Share code is missing the `-<crc32hex>` separator or has malformed checksum framing.
    #[error("malformed share code checksum framing")]
    InvalidChecksumFormat,

    /// CRC-32 checksum did not match the prefix and encoded payload.
    #[error("checksum mismatch: expected {expected:08X}, found {actual:08X}")]
    ChecksumMismatch { expected: u32, actual: u32 },

    /// Base32 payload contained an invalid character or non-canonical trailing bits.
    #[error("invalid RFC 4648 base32 payload: {reason}")]
    InvalidBase32 { reason: &'static str },

    /// Binary payload ended unexpectedly while decoding a field.
    #[error("truncated share code payload while reading {field}")]
    TruncatedPayload { field: &'static str },

    /// Binary payload carried extra unconsumed bytes after the final entry.
    #[error("share code payload has {remaining} unexpected trailing byte(s)")]
    TrailingBytes { remaining: usize },

    /// Binary payload version byte is not supported by this decoder.
    #[error("unsupported share code version {actual} (supported: {supported})")]
    UnsupportedVersion { actual: u8, supported: u8 },

    /// Binary payload carried an unrecognized deck format discriminator.
    #[error("invalid deck format discriminator {value}")]
    InvalidFormatTag { value: u8 },

    /// Binary payload carried an unrecognized deck section discriminator.
    #[error("invalid deck section discriminator {value}")]
    InvalidSectionTag { value: u8 },

    /// Binary payload carried non-UTF-8 text.
    #[error("invalid UTF-8 in {field} at byte offset {valid_up_to}")]
    InvalidUtf8 {
        field: &'static str,
        valid_up_to: usize,
    },

    /// Binary payload varint overflowed target width.
    #[error("integer overflow while decoding {field}")]
    VarintOverflow { field: &'static str },

    /// Binary payload contained an unsupported non-zero reserved flag bit.
    #[error("reserved flag bits set in {field}: 0x{bits:02X}")]
    InvalidFlagBits { field: &'static str, bits: u8 },

    /// JSON serialization or deserialization failed.
    #[error("json codec error: {message}")]
    JsonCodec { message: String },
}
