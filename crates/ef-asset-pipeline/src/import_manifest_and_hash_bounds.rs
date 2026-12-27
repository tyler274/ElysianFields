#![forbid(unsafe_code)]
//! Import manifest batch-cap, deterministic stage ordering, duplicate-key rejection,
//! digest-format validation, and overflow-safe byte accumulation bounds.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::manifest::ASSET_PIPELINE_SCHEMA_VERSION;
use crate::storytold_bridge::validate_logical_asset_key;

/// Minimum allowed item cap for a single import manifest batch.
pub const MIN_IMPORT_BATCH_ITEMS: u32 = 1;

/// Default item cap for a single import manifest batch.
pub const DEFAULT_IMPORT_BATCH_ITEMS: u32 = 64;

/// Maximum allowed item cap for a single import manifest batch.
pub const MAX_IMPORT_BATCH_ITEMS: u32 = 512;

/// Default ceiling for cumulative batch payload bytes (512 MiB).
pub const MAX_IMPORT_BATCH_BYTES: u64 = 512 * 1024 * 1024;

/// Required character length for lowercase hexadecimal content digests.
pub const CONTENT_DIGEST_HEX_LEN: usize = 64;

/// Deterministic lifecycle stage for an asset pipeline import item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum AssetPipelineStage {
    Pending = 0,
    Validated = 1,
    Baked = 2,
}

impl AssetPipelineStage {
    /// Returns the canonical zero-based ordinal rank of this stage.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Parses a stage ordinal rank back into [`AssetPipelineStage`].
    #[must_use]
    pub const fn from_rank(rank: u8) -> Option<Self> {
        match rank {
            0 => Some(Self::Pending),
            1 => Some(Self::Validated),
            2 => Some(Self::Baked),
            _ => None,
        }
    }

    /// Canonical lowercase stage identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Validated => "validated",
            Self::Baked => "baked",
        }
    }
}

/// Deterministic error returned when an import manifest batch violates pipeline bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportManifestBoundError {
    /// Batch schema version does not match [`ASSET_PIPELINE_SCHEMA_VERSION`].
    SchemaVersionMismatch { expected: String, actual: String },
    /// Batch contains more entries than its clamped item cap.
    BatchItemCapExceeded { count: usize, cap: u32 },
    /// Stage transition skipped a stage, moved backward, or repeated the same stage.
    InvalidStageTransition {
        from: AssetPipelineStage,
        to: AssetPipelineStage,
    },
    /// Logical asset key failed canonical key sanitization.
    InvalidAssetKey { key: String, reason: String },
    /// Two or more batch entries share the same logical asset key.
    DuplicateAssetKey { key: String },
    /// Entry content digest is not a strict 64-character lowercase hexadecimal string.
    InvalidContentDigest { key: String },
    /// Cumulative payload byte count overflowed `u64` or exceeded the configured ceiling.
    BatchByteBudgetExceeded {
        key: String,
        accumulated: u64,
        entry_bytes: u64,
        max_total_bytes: u64,
    },
}

/// Single entry inside an import manifest batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportManifestEntry {
    /// Logical relative asset key validated via [`validate_logical_asset_key`].
    pub asset_key: String,
    /// Strict 64-character lowercase hexadecimal content digest.
    pub content_digest_hex: String,
    /// Payload size in bytes.
    pub byte_len: u64,
    /// Stage transition history recorded for this entry.
    pub stage_history: Vec<AssetPipelineStage>,
}

/// Bounded import manifest batch subject to deterministic validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportManifestBatch {
    /// Manifest schema version string.
    pub schema_version: String,
    /// Requested item cap (clamped into `[MIN_IMPORT_BATCH_ITEMS, MAX_IMPORT_BATCH_ITEMS]`).
    pub requested_item_cap: u32,
    /// Ceiling for cumulative payload bytes across all entries.
    pub max_total_bytes: u64,
    /// Entries belonging to this import batch.
    pub entries: Vec<ImportManifestEntry>,
}

/// Deterministic summary produced after validating an [`ImportManifestBatch`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportManifestAuditSummary {
    /// Schema version verified against [`ASSET_PIPELINE_SCHEMA_VERSION`].
    pub schema_version: String,
    /// Clamped item cap applied during validation.
    pub effective_item_cap: u32,
    /// Number of validated unique entries.
    pub entry_count: u32,
    /// Total verified byte count across all entries.
    pub total_bytes: u64,
    /// Count of entries whose latest stage is `Pending`.
    pub pending_count: u32,
    /// Count of entries whose latest stage is `Validated`.
    pub validated_count: u32,
    /// Count of entries whose latest stage is `Baked`.
    pub baked_count: u32,
}

/// Clamps a requested import batch item cap into `[MIN_IMPORT_BATCH_ITEMS, MAX_IMPORT_BATCH_ITEMS]`.
#[must_use]
pub const fn clamp_import_batch_cap_pure(requested: u32) -> u32 {
    if requested < MIN_IMPORT_BATCH_ITEMS {
        MIN_IMPORT_BATCH_ITEMS
    } else if requested > MAX_IMPORT_BATCH_ITEMS {
        MAX_IMPORT_BATCH_ITEMS
    } else {
        requested
    }
}

/// Returns `true` iff `to` is the exact next stage after `from`
/// (`Pending -> Validated` or `Validated -> Baked`).
#[must_use]
pub const fn can_advance_stage_pure(from: AssetPipelineStage, to: AssetPipelineStage) -> bool {
    matches!(
        (from, to),
        (AssetPipelineStage::Pending, AssetPipelineStage::Validated)
            | (AssetPipelineStage::Validated, AssetPipelineStage::Baked)
    )
}

/// Validates a non-empty stage sequence, enforcing strictly forward single-step progression
/// starting from [`AssetPipelineStage::Pending`] (`Pending -> Validated -> Baked`).
pub fn validate_stage_sequence_pure(
    stages: &[AssetPipelineStage],
) -> Result<AssetPipelineStage, ImportManifestBoundError> {
    let Some(&first) = stages.first() else {
        return Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Pending,
            to: AssetPipelineStage::Pending,
        });
    };
    if first != AssetPipelineStage::Pending {
        return Err(ImportManifestBoundError::InvalidStageTransition {
            from: AssetPipelineStage::Pending,
            to: first,
        });
    }

    let mut current = first;
    for &next in &stages[1..] {
        if !can_advance_stage_pure(current, next) {
            return Err(ImportManifestBoundError::InvalidStageTransition {
                from: current,
                to: next,
            });
        }
        current = next;
    }

    Ok(current)
}

/// Returns `true` iff `digest` is exactly [`CONTENT_DIGEST_HEX_LEN`] lowercase ASCII hex digits.
#[must_use]
pub fn validate_lower_hex_digest_pure(digest: &str) -> bool {
    digest.len() == CONTENT_DIGEST_HEX_LEN
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Overflow-safe cumulative byte counter bounded by `max_total_bytes`.
///
/// Returns `Some(total)` iff `accumulated + entry_bytes` does not overflow `u64`
/// and is at most `max_total_bytes`.
#[must_use]
pub const fn checked_accumulate_batch_bytes_pure(
    accumulated: u64,
    entry_bytes: u64,
    max_total_bytes: u64,
) -> Option<u64> {
    match accumulated.checked_add(entry_bytes) {
        Some(total) if total <= max_total_bytes => Some(total),
        _ => None,
    }
}

/// Validates an entire [`ImportManifestBatch`] deterministically and fails closed on
/// schema mismatch, item-cap overflow, invalid keys, duplicate keys, malformed digests,
/// illegal stage transitions, and cumulative byte-budget overflow.
pub fn validate_import_manifest_batch(
    batch: &ImportManifestBatch,
) -> Result<ImportManifestAuditSummary, ImportManifestBoundError> {
    if batch.schema_version != ASSET_PIPELINE_SCHEMA_VERSION {
        return Err(ImportManifestBoundError::SchemaVersionMismatch {
            expected: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
            actual: batch.schema_version.clone(),
        });
    }

    let effective_item_cap = clamp_import_batch_cap_pure(batch.requested_item_cap);
    if batch.entries.len() > effective_item_cap as usize {
        return Err(ImportManifestBoundError::BatchItemCapExceeded {
            count: batch.entries.len(),
            cap: effective_item_cap,
        });
    }

    let mut seen_keys = BTreeSet::new();
    let mut total_bytes: u64 = 0;
    let mut pending_count: u32 = 0;
    let mut validated_count: u32 = 0;
    let mut baked_count: u32 = 0;

    for entry in &batch.entries {
        if let Err(err) = validate_logical_asset_key(&entry.asset_key) {
            return Err(ImportManifestBoundError::InvalidAssetKey {
                key: entry.asset_key.clone(),
                reason: err.to_string(),
            });
        }

        if !seen_keys.insert(entry.asset_key.as_str()) {
            return Err(ImportManifestBoundError::DuplicateAssetKey {
                key: entry.asset_key.clone(),
            });
        }

        if !validate_lower_hex_digest_pure(&entry.content_digest_hex) {
            return Err(ImportManifestBoundError::InvalidContentDigest {
                key: entry.asset_key.clone(),
            });
        }

        let final_stage = validate_stage_sequence_pure(&entry.stage_history)?;
        match final_stage {
            AssetPipelineStage::Pending => {
                pending_count = pending_count.saturating_add(1);
            }
            AssetPipelineStage::Validated => {
                validated_count = validated_count.saturating_add(1);
            }
            AssetPipelineStage::Baked => {
                baked_count = baked_count.saturating_add(1);
            }
        }

        match checked_accumulate_batch_bytes_pure(
            total_bytes,
            entry.byte_len,
            batch.max_total_bytes,
        ) {
            Some(next_total) => total_bytes = next_total,
            None => {
                return Err(ImportManifestBoundError::BatchByteBudgetExceeded {
                    key: entry.asset_key.clone(),
                    accumulated: total_bytes,
                    entry_bytes: entry.byte_len,
                    max_total_bytes: batch.max_total_bytes,
                });
            }
        }
    }

    let entry_count = u32::try_from(batch.entries.len()).unwrap_or(effective_item_cap);

    Ok(ImportManifestAuditSummary {
        schema_version: batch.schema_version.clone(),
        effective_item_cap,
        entry_count,
        total_bytes,
        pending_count,
        validated_count,
        baked_count,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_stage_transition_strictly_forward() {
        let from_raw: u8 = kani::any();
        let to_raw: u8 = kani::any();
        if let (Some(from), Some(to)) = (
            AssetPipelineStage::from_rank(from_raw),
            AssetPipelineStage::from_rank(to_raw),
        ) {
            let allowed = can_advance_stage_pure(from, to);
            let is_next_step = to.rank() == from.rank().saturating_add(1);
            assert!(allowed == is_next_step);
            if allowed {
                assert!(to.rank() > from.rank());
                assert!(from.rank() < AssetPipelineStage::Baked.rank());
            }
        } else {
            assert!(from_raw > 2 || to_raw > 2);
        }
    }

    #[kani::proof]
    fn kani_batch_cap_and_byte_accumulation_safe() {
        let requested: u32 = kani::any();
        let clamped = clamp_import_batch_cap_pure(requested);
        assert!(clamped >= MIN_IMPORT_BATCH_ITEMS);
        assert!(clamped <= MAX_IMPORT_BATCH_ITEMS);
        if requested >= MIN_IMPORT_BATCH_ITEMS && requested <= MAX_IMPORT_BATCH_ITEMS {
            assert!(clamped == requested);
        }

        let accumulated: u64 = kani::any();
        let entry_bytes: u64 = kani::any();
        let max_total_bytes: u64 = kani::any();
        match checked_accumulate_batch_bytes_pure(accumulated, entry_bytes, max_total_bytes) {
            Some(total) => {
                assert!(total >= accumulated);
                assert!(total >= entry_bytes);
                assert!(total <= max_total_bytes);
                assert!(total - accumulated == entry_bytes);
            }
            None => {
                let overflow_or_over_cap = match accumulated.checked_add(entry_bytes) {
                    Some(sum) => sum > max_total_bytes,
                    None => true,
                };
                assert!(overflow_or_over_cap);
            }
        }
    }
}
