#![forbid(unsafe_code)]
//! Manifest slot count clamping, schema version validation (`min <= ver <= current`),
//! duplicate slot-ID rejection, and overflow-safe byte-budget accounting.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::manifest::{AssetSlotKind, LFS_MANIFEST_SCHEMA_VERSION};

/// Minimum supported manifest schema version.
pub const MIN_MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Current supported manifest schema version reused from [`LFS_MANIFEST_SCHEMA_VERSION`].
pub const CURRENT_MANIFEST_SCHEMA_VERSION: u32 = LFS_MANIFEST_SCHEMA_VERSION;

/// Minimum allowed manifest slot capacity.
pub const MIN_MANIFEST_SLOT_CAP: u32 = 1;

/// Default manifest slot capacity.
pub const DEFAULT_MANIFEST_SLOT_CAP: u32 = 256;

/// Maximum allowed manifest slot capacity.
pub const MAX_MANIFEST_SLOT_CAP: u32 = 4_096;

/// Default cumulative byte budget for art pipeline manifest validation (1 GiB).
pub const DEFAULT_MANIFEST_BYTE_BUDGET: u64 = 1_024 * 1_024 * 1_024;

/// Deterministic error emitted when a manifest fails schema, slot, or byte-budget bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManifestBoundError {
    /// Version range supplied by the caller was inverted (`min > current`).
    InvalidSchemaVersionRange { min: u32, current: u32 },
    /// Manifest schema version fell outside `[min, current]`.
    UnsupportedSchemaVersion {
        version: u32,
        min: u32,
        current: u32,
    },
    /// Manifest slot count exceeded the clamped slot capacity.
    SlotCapExceeded { count: usize, cap: u32 },
    /// Slot identifier was empty or contained invalid whitespace/non-ASCII characters.
    InvalidSlotId { slot_id: String },
    /// Two or more entries declared the same slot identifier.
    DuplicateSlotId { slot_id: String },
    /// Cumulative byte count overflowed `u64` or exceeded `max_total_bytes`.
    ByteBudgetExceeded {
        slot_id: String,
        accumulated: u64,
        entry_bytes: u64,
        max_total_bytes: u64,
    },
}

/// Minimal slot declaration validated against schema, uniqueness, and byte bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSlotEntry {
    /// Unique pure-ASCII slot identifier.
    pub slot_id: String,
    /// Asset slot category from [`AssetSlotKind`].
    pub kind: AssetSlotKind,
    /// Declared payload size in bytes.
    pub byte_len: u64,
}

/// Manifest specification checked by [`validate_manifest_slot_bounds`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestBoundSpec {
    /// Declared manifest schema version.
    pub schema_version: u32,
    /// Requested slot cap (clamped into `[MIN_MANIFEST_SLOT_CAP, MAX_MANIFEST_SLOT_CAP]`).
    pub requested_slot_cap: u32,
    /// Ceiling for cumulative payload bytes across all slots.
    pub max_total_bytes: u64,
    /// Slot declarations to validate.
    pub slots: Vec<ManifestSlotEntry>,
}

/// Deterministic summary produced after a manifest passes all bounds checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestBoundSummary {
    /// Verified manifest schema version.
    pub schema_version: u32,
    /// Clamped slot capacity applied to the manifest.
    pub effective_slot_cap: u32,
    /// Number of unique validated slots.
    pub slot_count: u32,
    /// Total verified byte count across all slots.
    pub total_bytes: u64,
}

/// Clamps a requested manifest slot cap into `[MIN_MANIFEST_SLOT_CAP, MAX_MANIFEST_SLOT_CAP]`.
#[must_use]
pub const fn clamp_manifest_slot_cap_pure(requested_cap: u32) -> u32 {
    if requested_cap < MIN_MANIFEST_SLOT_CAP {
        MIN_MANIFEST_SLOT_CAP
    } else if requested_cap > MAX_MANIFEST_SLOT_CAP {
        MAX_MANIFEST_SLOT_CAP
    } else {
        requested_cap
    }
}

/// Validates that `version` falls inside `[min_version, current_version]`.
pub const fn validate_schema_version_pure(
    version: u32,
    min_version: u32,
    current_version: u32,
) -> Result<u32, ManifestBoundError> {
    if min_version > current_version {
        return Err(ManifestBoundError::InvalidSchemaVersionRange {
            min: min_version,
            current: current_version,
        });
    }
    if version < min_version || version > current_version {
        return Err(ManifestBoundError::UnsupportedSchemaVersion {
            version,
            min: min_version,
            current: current_version,
        });
    }
    Ok(version)
}

/// Returns `true` iff `version` satisfies
/// `MIN_MANIFEST_SCHEMA_VERSION <= version <= CURRENT_MANIFEST_SCHEMA_VERSION`.
#[must_use]
pub const fn is_supported_manifest_schema_version_pure(version: u32) -> bool {
    version >= MIN_MANIFEST_SCHEMA_VERSION && version <= CURRENT_MANIFEST_SCHEMA_VERSION
}

/// Overflow-safe cumulative byte accumulator capped at `max_total_bytes`.
#[must_use]
pub const fn checked_accumulate_manifest_bytes_pure(
    accumulated: u64,
    entry_bytes: u64,
    max_total_bytes: u64,
) -> Option<u64> {
    match accumulated.checked_add(entry_bytes) {
        Some(total) if total <= max_total_bytes => Some(total),
        _ => None,
    }
}

/// Validates a slot identifier is non-empty, trimmed, printable pure ASCII with no control chars.
#[must_use]
pub fn is_valid_slot_id_pure(slot_id: &str) -> bool {
    !slot_id.is_empty()
        && slot_id.trim() == slot_id
        && slot_id
            .bytes()
            .all(|b| b.is_ascii_graphic() || b == b' ' || b == b'-' || b == b'_')
}

/// Validates schema version, clamped slot capacity, slot-ID format, slot-ID uniqueness,
/// and overflow-safe cumulative byte budget for a [`ManifestBoundSpec`].
pub fn validate_manifest_slot_bounds(
    spec: &ManifestBoundSpec,
) -> Result<ManifestBoundSummary, ManifestBoundError> {
    let schema_version = validate_schema_version_pure(
        spec.schema_version,
        MIN_MANIFEST_SCHEMA_VERSION,
        CURRENT_MANIFEST_SCHEMA_VERSION,
    )?;

    let effective_slot_cap = clamp_manifest_slot_cap_pure(spec.requested_slot_cap);
    if spec.slots.len() > effective_slot_cap as usize {
        return Err(ManifestBoundError::SlotCapExceeded {
            count: spec.slots.len(),
            cap: effective_slot_cap,
        });
    }

    let mut seen_ids = BTreeSet::new();
    let mut total_bytes: u64 = 0;

    for slot in &spec.slots {
        if !is_valid_slot_id_pure(&slot.slot_id) {
            return Err(ManifestBoundError::InvalidSlotId {
                slot_id: slot.slot_id.clone(),
            });
        }
        if !seen_ids.insert(slot.slot_id.as_str()) {
            return Err(ManifestBoundError::DuplicateSlotId {
                slot_id: slot.slot_id.clone(),
            });
        }
        match checked_accumulate_manifest_bytes_pure(
            total_bytes,
            slot.byte_len,
            spec.max_total_bytes,
        ) {
            Some(next_total) => total_bytes = next_total,
            None => {
                return Err(ManifestBoundError::ByteBudgetExceeded {
                    slot_id: slot.slot_id.clone(),
                    accumulated: total_bytes,
                    entry_bytes: slot.byte_len,
                    max_total_bytes: spec.max_total_bytes,
                });
            }
        }
    }

    let slot_count = u32::try_from(spec.slots.len()).unwrap_or(effective_slot_cap);
    Ok(ManifestBoundSummary {
        schema_version,
        effective_slot_cap,
        slot_count,
        total_bytes,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_schema_version_and_slot_cap_bounds() {
        let version: u32 = kani::any();
        let min_version: u32 = kani::any();
        let current_version: u32 = kani::any();

        match validate_schema_version_pure(version, min_version, current_version) {
            Ok(v) => {
                assert!(min_version <= current_version);
                assert!(v == version);
                assert!(v >= min_version);
                assert!(v <= current_version);
            }
            Err(_) => {
                assert!(
                    min_version > current_version
                        || version < min_version
                        || version > current_version
                );
            }
        }

        let requested_cap: u32 = kani::any();
        let clamped_cap = clamp_manifest_slot_cap_pure(requested_cap);
        assert!(clamped_cap >= MIN_MANIFEST_SLOT_CAP);
        assert!(clamped_cap <= MAX_MANIFEST_SLOT_CAP);
        if requested_cap >= MIN_MANIFEST_SLOT_CAP && requested_cap <= MAX_MANIFEST_SLOT_CAP {
            assert!(clamped_cap == requested_cap);
        }
    }

    #[kani::proof]
    fn kani_manifest_byte_budget_accumulation_safe() {
        let accumulated: u64 = kani::any();
        let entry_bytes: u64 = kani::any();
        let max_total_bytes: u64 = kani::any();

        match checked_accumulate_manifest_bytes_pure(accumulated, entry_bytes, max_total_bytes) {
            Some(total) => {
                assert!(total >= accumulated);
                assert!(total >= entry_bytes);
                assert!(total <= max_total_bytes);
                assert!(total - accumulated == entry_bytes);
            }
            None => {
                let overflow_or_over_budget = match accumulated.checked_add(entry_bytes) {
                    Some(sum) => sum > max_total_bytes,
                    None => true,
                };
                assert!(overflow_or_over_budget);
            }
        }
    }
}
