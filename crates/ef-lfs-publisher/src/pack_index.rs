//! Content-addressed CDN pack index builder and zero-duplicate-upload LFS delta differ.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_importer::LfsAuditReport;
use serde::{Deserialize, Serialize};

use crate::LfsPublishError;
use crate::lfs_pointer_oid_and_size_bounds::{
    LFS_OID_HEX_LEN, LfsPointerBoundError, validate_lfs_oid_hex_pure,
};
use crate::promoter::validate_relative_path_str;

/// Current schema version emitted for [`CdnPackIndex`] documents.
pub const CDN_PACK_SCHEMA_VERSION: u32 = 1;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Single file entry within a content-addressed [`CdnPackIndex`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CdnPackEntry {
    /// POSIX-normalized path of the asset.
    pub relative_path: String,
    /// Asset byte size.
    pub size_bytes: u64,
    /// Lowercase hexadecimal SHA-256 content digest.
    pub sha256_hex: String,
    /// `true` when the asset is stored via Git-LFS rather than plain Git.
    pub is_lfs: bool,
}

/// Deterministic, content-addressed manifest of all assets staged for a card set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CdnPackIndex {
    /// Manifest format version.
    pub schema_version: u32,
    /// Set slug owning this pack index.
    pub set_slug: String,
    /// Deterministically sorted asset entries.
    pub entries: Vec<CdnPackEntry>,
    /// Sum of `size_bytes` across all entries.
    pub total_bytes: u64,
    /// Sum of `size_bytes` across entries with `is_lfs == true`.
    pub total_lfs_bytes: u64,
    /// Deterministic FNV-1a 64-bit hash over schema version, set slug, and sorted entries.
    pub index_hash: u64,
}

/// Deduplicated Git-LFS delta between two [`CdnPackIndex`] snapshots.
///
/// Unchanged SHA-256 OIDs are never re-uploaded, even when copied or moved to a new path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsDeltaPlan {
    /// Sorted unique SHA-256 OIDs introduced by new paths and absent from `prev`.
    pub added_oids: Vec<String>,
    /// Sorted unique SHA-256 OIDs replacing an existing path's OID and absent from `prev`.
    pub changed_oids: Vec<String>,
    /// Sorted unique SHA-256 OIDs already present in `prev` (skipped during upload).
    pub unchanged_oids: Vec<String>,
    /// Sorted paths present in `prev` that no longer exist in `next`.
    pub removed_paths: Vec<String>,
    /// Total unique bytes requiring upload across `added_oids` and `changed_oids`.
    pub bytes_to_upload: u64,
}

/// Builds a sorted, hashed [`CdnPackIndex`] from a completed [`LfsAuditReport`].
#[must_use]
pub fn build_cdn_pack_index(audit: &LfsAuditReport, set_slug: &str) -> CdnPackIndex {
    let mut entries: Vec<CdnPackEntry> = audit
        .entries
        .iter()
        .map(|entry| CdnPackEntry {
            relative_path: entry.relative_path.clone(),
            size_bytes: entry.size_bytes,
            sha256_hex: entry.sha256_hex.clone(),
            is_lfs: entry.tracked_by_lfs,
        })
        .collect();
    entries.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

    let mut total_bytes = 0u64;
    let mut total_lfs_bytes = 0u64;
    for entry in &entries {
        total_bytes = total_bytes.saturating_add(entry.size_bytes);
        if entry.is_lfs {
            total_lfs_bytes = total_lfs_bytes.saturating_add(entry.size_bytes);
        }
    }

    let index_hash = compute_index_hash(CDN_PACK_SCHEMA_VERSION, set_slug, &entries);

    CdnPackIndex {
        schema_version: CDN_PACK_SCHEMA_VERSION,
        set_slug: set_slug.to_owned(),
        entries,
        total_bytes,
        total_lfs_bytes,
        index_hash,
    }
}

/// Fail-closed wrapper around [`build_cdn_pack_index`] that validates every entry's
/// `relative_path` against traversal/encoding/control chars and `sha256_hex` as a
/// strict 64-character lowercase hexadecimal OID before indexing.
///
/// # Errors
///
/// Returns [`LfsPublishError::InvalidPath`] if any entry carries an unsafe relative
/// path, or [`LfsPublishError::InvalidOid`] if any entry carries a wrong-length,
/// uppercase, or non-hexadecimal `sha256_hex` digest.
pub fn try_build_cdn_pack_index(
    audit: &LfsAuditReport,
    set_slug: &str,
) -> Result<CdnPackIndex, LfsPublishError> {
    for entry in &audit.entries {
        validate_relative_path_str(&entry.relative_path)?;
        if let Err(err) = validate_lfs_oid_hex_pure(&entry.sha256_hex) {
            let reason = match err {
                LfsPointerBoundError::InvalidOidLength { actual_len } => {
                    format!("expected {LFS_OID_HEX_LEN} lowercase hex chars, got {actual_len}")
                }
                LfsPointerBoundError::InvalidOidCharacter { index, byte } => {
                    format!("invalid hex byte 0x{byte:02x} at index {index}")
                }
                other => format!("OID validation failed: {other:?}"),
            };
            return Err(LfsPublishError::InvalidOid {
                path: entry.relative_path.clone(),
                reason,
            });
        }
    }
    Ok(build_cdn_pack_index(audit, set_slug))
}

/// Computes a zero-duplicate-upload [`LfsDeltaPlan`] advancing from `prev` to `next`.
///
/// Any LFS OID already present in `prev` is recorded in `unchanged_oids` and excluded from
/// `bytes_to_upload`, preventing redundant uploads on repeated runs or renamed copies.
#[must_use]
pub fn diff_pack_indices(prev: &CdnPackIndex, next: &CdnPackIndex) -> LfsDeltaPlan {
    let prev_by_path: BTreeMap<&str, &CdnPackEntry> = prev
        .entries
        .iter()
        .map(|entry| (entry.relative_path.as_str(), entry))
        .collect();
    let prev_lfs_oids: BTreeSet<&str> = prev
        .entries
        .iter()
        .filter(|entry| entry.is_lfs)
        .map(|entry| entry.sha256_hex.as_str())
        .collect();
    let next_paths: BTreeSet<&str> = next
        .entries
        .iter()
        .map(|entry| entry.relative_path.as_str())
        .collect();

    let mut unchanged_set: BTreeSet<String> = BTreeSet::new();
    let mut changed_sizes: BTreeMap<String, u64> = BTreeMap::new();
    let mut added_sizes: BTreeMap<String, u64> = BTreeMap::new();

    for entry in &next.entries {
        if !entry.is_lfs {
            continue;
        }
        let oid = entry.sha256_hex.as_str();
        if prev_lfs_oids.contains(oid) {
            unchanged_set.insert(oid.to_owned());
            continue;
        }

        let is_modification = matches!(
            prev_by_path.get(entry.relative_path.as_str()),
            Some(previous) if previous.is_lfs && previous.sha256_hex != oid
        );
        if is_modification {
            changed_sizes
                .entry(oid.to_owned())
                .or_insert(entry.size_bytes);
        } else {
            added_sizes
                .entry(oid.to_owned())
                .or_insert(entry.size_bytes);
        }
    }

    // Ensure an OID appearing in both modified and newly added paths is uploaded and counted once.
    added_sizes.retain(|oid, _| !changed_sizes.contains_key(oid));

    let bytes_to_upload = changed_sizes
        .values()
        .chain(added_sizes.values())
        .fold(0u64, |acc, &size| acc.saturating_add(size));

    let mut removed_paths: Vec<String> = prev
        .entries
        .iter()
        .filter(|entry| !next_paths.contains(entry.relative_path.as_str()))
        .map(|entry| entry.relative_path.clone())
        .collect();
    removed_paths.sort();
    removed_paths.dedup();

    LfsDeltaPlan {
        added_oids: added_sizes.into_keys().collect(),
        changed_oids: changed_sizes.into_keys().collect(),
        unchanged_oids: unchanged_set.into_iter().collect(),
        removed_paths,
        bytes_to_upload,
    }
}

fn compute_index_hash(schema_version: u32, set_slug: &str, entries: &[CdnPackEntry]) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_u64(u64::from(schema_version));
    hasher.write_str(set_slug);
    hasher.write_usize(entries.len());
    for entry in entries {
        hasher.write_str(&entry.relative_path);
        hasher.write_u64(entry.size_bytes);
        hasher.write_str(&entry.sha256_hex);
        hasher.write_bytes(&[u8::from(entry.is_lfs)]);
    }
    hasher.finish()
}

struct Fnv1a64(u64);

impl Fnv1a64 {
    const fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    const fn finish(self) -> u64 {
        self.0
    }
}
