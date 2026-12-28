//! Offline ingest batch size clamping, strict monotonic record-offset
//! verification, exact accepted + skipped + rejected accounting, and
//! deterministic lowercase SHA-256 byte-digest format guarding.

use crate::bundle::{BUNDLE_SCHEMA_VERSION, SnapshotSource, validate_sha256_hex};
use crate::error::IngestorBridgeError;

/// Minimum allowed ingest batch size.
pub const MIN_INGEST_BATCH_SIZE: u32 = 1;

/// Maximum allowed ingest batch size.
pub const MAX_INGEST_BATCH_SIZE: u32 = 4096;

/// Default ingest batch size when unspecified.
pub const DEFAULT_INGEST_BATCH_SIZE: u32 = 256;

/// Exact byte length of a lowercase hexadecimal SHA-256 digest string.
pub const SHA256_LOWER_HEX_LEN: usize = 64;

/// Number of unconditional Kani proof harnesses in this module.
pub const INGESTOR_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded ingest batch validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestBoundsError {
    /// Candidate record offset did not strictly advance beyond the watermark.
    NonMonotonicOffset {
        /// Previous accepted/skipped watermark offset.
        prev: u64,
        /// Rejected candidate offset (`<= prev`).
        candidate: u64,
    },
    /// Incrementing an accounting counter would overflow `u32::MAX`.
    CounterOverflow,
}

/// Validation classification for a single ingest record candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordCheckKind {
    /// Digest format is valid and record is new.
    ValidFresh,
    /// Digest format is valid and record should be skipped idempotently.
    AlreadyPresentSkip,
    /// Digest format failed validation.
    InvalidDigest,
}

/// Outcome recorded for each submitted ingest record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestBatchDisposition {
    /// Record accepted and watermark offset advanced.
    Accepted,
    /// Record skipped idempotently and watermark offset advanced.
    Skipped,
    /// Record rejected without advancing the watermark offset.
    Rejected,
}

/// Exact disposition counters for one ingest batch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestBatchAccounting {
    /// Accepted record count (`<= max_batch_size`).
    pub accepted: u32,
    /// Skipped record count.
    pub skipped: u32,
    /// Rejected record count.
    pub rejected: u32,
}

impl IngestBatchAccounting {
    /// Exact sum across accepted, skipped, and rejected counters.
    #[must_use]
    pub const fn total_processed(self) -> u64 {
        (self.accepted as u64) + (self.skipped as u64) + (self.rejected as u64)
    }

    /// Returns `true` when `accepted + skipped + rejected == submitted`.
    #[must_use]
    pub const fn is_conserved(self, submitted: u64) -> bool {
        self.total_processed() == submitted
    }
}

/// Pure snapshot of batch cap, monotonic watermark offset, and accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngestBatchState {
    /// Configured batch cap (clamped during stepping).
    pub max_batch_size: u32,
    /// Last accepted or skipped record offset watermark.
    pub last_offset: Option<u64>,
    /// Manifest schema version carried with the batch state.
    pub schema_version: u32,
    /// Disposition counters for this batch.
    pub accounting: IngestBatchAccounting,
}

/// Clamps a requested ingest batch size into
/// `[MIN_INGEST_BATCH_SIZE, MAX_INGEST_BATCH_SIZE]`.
#[must_use]
pub const fn clamp_ingest_batch_size_pure(requested: u32) -> u32 {
    if requested < MIN_INGEST_BATCH_SIZE {
        MIN_INGEST_BATCH_SIZE
    } else if requested > MAX_INGEST_BATCH_SIZE {
        MAX_INGEST_BATCH_SIZE
    } else {
        requested
    }
}

/// Verifies strict monotonic progression of record offsets within a batch.
///
/// # Errors
///
/// Returns [`IngestBoundsError::NonMonotonicOffset`] when `prev_offset` is
/// `Some(prev)` and `candidate_offset <= prev`.
pub const fn validate_monotonic_record_offset_pure(
    prev_offset: Option<u64>,
    candidate_offset: u64,
) -> Result<u64, IngestBoundsError> {
    match prev_offset {
        None => Ok(candidate_offset),
        Some(prev) if candidate_offset > prev => Ok(candidate_offset),
        Some(prev) => Err(IngestBoundsError::NonMonotonicOffset {
            prev,
            candidate: candidate_offset,
        }),
    }
}

/// Deterministic byte-level guard confirming a 64-byte lowercase hex SHA-256
/// digest without allocations.
#[must_use]
pub fn validate_digest_bytes_format_pure(digest_bytes: &[u8]) -> bool {
    digest_bytes.len() == SHA256_LOWER_HEX_LEN
        && digest_bytes
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
}

/// Validates a string digest using the crate's existing [`validate_sha256_hex`]
/// guard.
///
/// # Errors
///
/// Propagates [`IngestorBridgeError`] when `digest` is not 64 lowercase hex
/// characters.
pub fn validate_record_digest(
    source: SnapshotSource,
    digest: &str,
) -> Result<(), IngestorBridgeError> {
    validate_sha256_hex(source, digest)
}

/// Pure, fail-closed single-step transition enforcing batch cap, digest guard,
/// strict monotonic record offsets, and exact `accepted + skipped + rejected`
/// accounting.
///
/// # Errors
///
/// Returns [`IngestBoundsError::CounterOverflow`] if the target disposition
/// counter is already at `u32::MAX`.
pub fn try_step_ingest_batch_pure(
    state: IngestBatchState,
    offset: u64,
    kind: RecordCheckKind,
) -> Result<(IngestBatchState, IngestBatchDisposition), IngestBoundsError> {
    let eff_cap = clamp_ingest_batch_size_pure(state.max_batch_size);
    let mut next_acct = state.accounting;
    let mut next_offset = state.last_offset;

    let disposition = if state.accounting.accepted >= eff_cap
        || matches!(kind, RecordCheckKind::InvalidDigest)
        || validate_monotonic_record_offset_pure(state.last_offset, offset).is_err()
    {
        next_acct.rejected = next_acct
            .rejected
            .checked_add(1)
            .ok_or(IngestBoundsError::CounterOverflow)?;
        IngestBatchDisposition::Rejected
    } else {
        match kind {
            RecordCheckKind::ValidFresh => {
                next_acct.accepted = next_acct
                    .accepted
                    .checked_add(1)
                    .ok_or(IngestBoundsError::CounterOverflow)?;
                next_offset = Some(offset);
                IngestBatchDisposition::Accepted
            }
            RecordCheckKind::AlreadyPresentSkip => {
                next_acct.skipped = next_acct
                    .skipped
                    .checked_add(1)
                    .ok_or(IngestBoundsError::CounterOverflow)?;
                next_offset = Some(offset);
                IngestBatchDisposition::Skipped
            }
            RecordCheckKind::InvalidDigest => {
                next_acct.rejected = next_acct
                    .rejected
                    .checked_add(1)
                    .ok_or(IngestBoundsError::CounterOverflow)?;
                IngestBatchDisposition::Rejected
            }
        }
    };

    Ok((
        IngestBatchState {
            max_batch_size: eff_cap,
            last_offset: next_offset,
            schema_version: state.schema_version,
            accounting: next_acct,
        },
        disposition,
    ))
}

/// Stateful offline verifier wrapping [`IngestBatchState`] and reusing
/// [`validate_sha256_hex`] and [`BUNDLE_SCHEMA_VERSION`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngestBatchVerifier {
    state: IngestBatchState,
}

impl IngestBatchVerifier {
    /// Creates a new verifier with a clamped batch cap and current schema
    /// version.
    #[must_use]
    pub const fn new(max_batch_size: u32) -> Self {
        Self {
            state: IngestBatchState {
                max_batch_size: clamp_ingest_batch_size_pure(max_batch_size),
                last_offset: None,
                schema_version: BUNDLE_SCHEMA_VERSION,
                accounting: IngestBatchAccounting {
                    accepted: 0,
                    skipped: 0,
                    rejected: 0,
                },
            },
        }
    }

    /// Effective clamped batch size cap.
    #[must_use]
    pub const fn max_batch_size(&self) -> u32 {
        self.state.max_batch_size
    }

    /// Current manifest schema version.
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        self.state.schema_version
    }

    /// Last accepted or skipped record offset watermark.
    #[must_use]
    pub const fn last_offset(&self) -> Option<u64> {
        self.state.last_offset
    }

    /// Current exact accounting snapshot.
    #[must_use]
    pub const fn accounting(&self) -> IngestBatchAccounting {
        self.state.accounting
    }

    /// Evaluates one record against batch cap, digest format, and monotonic
    /// offset checks.
    ///
    /// # Errors
    ///
    /// Returns [`IngestBoundsError::CounterOverflow`] if the target
    /// disposition counter would overflow `u32::MAX`.
    pub fn ingest_record(
        &mut self,
        source: SnapshotSource,
        offset: u64,
        digest: &str,
        already_present: bool,
    ) -> Result<IngestBatchDisposition, IngestBoundsError> {
        let kind = if validate_record_digest(source, digest).is_err() {
            RecordCheckKind::InvalidDigest
        } else if already_present {
            RecordCheckKind::AlreadyPresentSkip
        } else {
            RecordCheckKind::ValidFresh
        };
        let (next, disp) = try_step_ingest_batch_pure(self.state, offset, kind)?;
        self.state = next;
        Ok(disp)
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_ingest_batch_size_and_monotonic_offset() {
        let requested_size: u32 = kani::any();
        let clamped = clamp_ingest_batch_size_pure(requested_size);
        assert!(clamped >= MIN_INGEST_BATCH_SIZE);
        assert!(clamped <= MAX_INGEST_BATCH_SIZE);

        let has_prev: bool = kani::any();
        let prev_val: u64 = kani::any();
        let candidate: u64 = kani::any();
        let prev = if has_prev { Some(prev_val) } else { None };

        match validate_monotonic_record_offset_pure(prev, candidate) {
            Ok(out) => {
                assert_eq!(out, candidate);
                if let Some(p) = prev {
                    assert!(candidate > p);
                }
            }
            Err(IngestBoundsError::NonMonotonicOffset {
                prev: err_prev,
                candidate: err_cand,
            }) => {
                assert!(has_prev);
                assert_eq!(err_prev, prev_val);
                assert_eq!(err_cand, candidate);
                assert!(candidate <= prev_val);
            }
            Err(IngestBoundsError::CounterOverflow) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_ingest_accounting_conservation_and_cap_safe() {
        let max_batch_size: u32 = kani::any();
        let has_prev: bool = kani::any();
        let prev_val: u64 = kani::any();
        let offset: u64 = kani::any();
        let accepted: u32 = kani::any();
        let skipped: u32 = kani::any();
        let rejected: u32 = kani::any();
        let kind_tag: u8 = kani::any();

        let kind = match kind_tag % 3 {
            0 => RecordCheckKind::ValidFresh,
            1 => RecordCheckKind::AlreadyPresentSkip,
            _ => RecordCheckKind::InvalidDigest,
        };
        let state = IngestBatchState {
            max_batch_size,
            last_offset: if has_prev { Some(prev_val) } else { None },
            schema_version: BUNDLE_SCHEMA_VERSION,
            accounting: IngestBatchAccounting {
                accepted,
                skipped,
                rejected,
            },
        };

        let eff_cap = clamp_ingest_batch_size_pure(max_batch_size);
        let monotonic_ok = validate_monotonic_record_offset_pure(state.last_offset, offset).is_ok();
        let must_reject =
            accepted >= eff_cap || matches!(kind, RecordCheckKind::InvalidDigest) || !monotonic_ok;

        match try_step_ingest_batch_pure(state, offset, kind) {
            Ok((next, disp)) => {
                assert_eq!(next.max_batch_size, eff_cap);
                assert_eq!(
                    next.accounting.total_processed(),
                    state.accounting.total_processed() + 1
                );
                if must_reject {
                    assert_eq!(disp, IngestBatchDisposition::Rejected);
                    assert_eq!(next.last_offset, state.last_offset);
                } else {
                    assert_eq!(next.last_offset, Some(offset));
                    if let Some(p) = state.last_offset {
                        assert!(offset > p);
                    }
                    match kind {
                        RecordCheckKind::ValidFresh => {
                            assert_eq!(disp, IngestBatchDisposition::Accepted);
                            assert!(next.accounting.accepted <= eff_cap);
                        }
                        RecordCheckKind::AlreadyPresentSkip => {
                            assert_eq!(disp, IngestBatchDisposition::Skipped);
                        }
                        RecordCheckKind::InvalidDigest => unreachable!(),
                    }
                }
            }
            Err(IngestBoundsError::CounterOverflow) => {
                if must_reject {
                    assert_eq!(rejected, u32::MAX);
                } else if matches!(kind, RecordCheckKind::ValidFresh) {
                    assert_eq!(accepted, u32::MAX);
                } else {
                    assert_eq!(skipped, u32::MAX);
                }
            }
            Err(IngestBoundsError::NonMonotonicOffset { .. }) => unreachable!(),
        }
    }
}
