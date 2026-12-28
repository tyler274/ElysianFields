//! Incremental snapshot diffing and fail-closed monotonic card-count guard.

use std::collections::BTreeMap;

use ef_mtg_importer::sha256_hex;
use serde::{Deserialize, Serialize};

use crate::bundle::{OfflineCorpusBundle, SnapshotSource};
use crate::error::IngestorBridgeError;

/// Canonical digest and card-count record tracked within a [`SnapshotState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotRecord {
    /// Stable record identifier (card name, deck slug, commander name, or oracle log id).
    pub key: String,
    /// Lowercase SHA-256 hex digest of the normalized record payload.
    pub payload_sha256: String,
    /// Number of cards represented by this record.
    pub card_count: usize,
}

impl SnapshotRecord {
    /// Constructs a [`SnapshotRecord`] by hashing raw record bytes with `ef_mtg_importer::sha256_hex`.
    #[must_use]
    pub fn from_payload(key: impl Into<String>, payload: &[u8], card_count: usize) -> Self {
        Self {
            key: key.into(),
            payload_sha256: sha256_hex(payload),
            card_count,
        }
    }
}

/// Deterministic indexed snapshot used as either baseline or candidate in incremental diffs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotState {
    /// Canonical source classification.
    pub source: SnapshotSource,
    /// Snapshot revision identifier.
    pub snapshot_id: String,
    /// Ordered map of record key to record digest/card count.
    pub records: BTreeMap<String, SnapshotRecord>,
}

impl SnapshotState {
    /// Creates an empty [`SnapshotState`] for `source` and `snapshot_id`.
    #[must_use]
    pub fn new(source: SnapshotSource, snapshot_id: impl Into<String>) -> Self {
        Self {
            source,
            snapshot_id: snapshot_id.into(),
            records: BTreeMap::new(),
        }
    }

    /// Inserts or replaces a record keyed by `record.key`.
    pub fn insert(&mut self, record: SnapshotRecord) {
        let _previous = self.records.insert(record.key.clone(), record);
    }

    /// Total number of records stored in this snapshot.
    #[must_use]
    pub fn record_count(&self) -> usize {
        self.records.len()
    }

    /// Total card count summed across all records in this snapshot.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.records
            .values()
            .fold(0_usize, |acc, record| acc.saturating_add(record.card_count))
    }

    /// Computes a deterministic SHA-256 aggregate fingerprint over all ordered records.
    #[must_use]
    pub fn aggregate_sha256(&self) -> String {
        let mut frame = Vec::new();
        push_str(&mut frame, self.source.as_str());
        push_str(&mut frame, &self.snapshot_id);
        frame.extend_from_slice(&(self.records.len() as u64).to_le_bytes());
        for (key, record) in &self.records {
            push_str(&mut frame, key);
            push_str(&mut frame, &record.payload_sha256);
            frame.extend_from_slice(&(record.card_count as u64).to_le_bytes());
        }
        sha256_hex(&frame)
    }
}

/// Record present in both snapshots whose payload digest or card count changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifiedRecord {
    /// Stable record key.
    pub key: String,
    /// Previous record SHA-256 digest.
    pub previous_sha256: String,
    /// Next record SHA-256 digest.
    pub next_sha256: String,
    /// Previous card count attributed to this record.
    pub previous_card_count: usize,
    /// Next card count attributed to this record.
    pub next_card_count: usize,
}

/// Deterministic incremental diff report comparing two snapshots from the same source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotDiffReport {
    /// Canonical source classification shared by both snapshots.
    pub source: SnapshotSource,
    /// Baseline snapshot identifier.
    pub previous_snapshot_id: String,
    /// Candidate snapshot identifier.
    pub next_snapshot_id: String,
    /// Sorted keys present only in the candidate snapshot.
    pub added_keys: Vec<String>,
    /// Sorted records present in both snapshots whose hash or card count changed.
    pub modified_records: Vec<ModifiedRecord>,
    /// Sorted keys present only in the baseline snapshot.
    pub removed_keys: Vec<String>,
    /// Count of records identical across both snapshots.
    pub unchanged_count: usize,
    /// Total card count in the baseline snapshot.
    pub previous_card_count: usize,
    /// Total card count in the candidate snapshot.
    pub next_card_count: usize,
    /// Signed card-count delta (`next - previous`).
    pub card_count_delta: i64,
    /// `true` iff `next_card_count >= previous_card_count`.
    pub monotonic_passed: bool,
    /// Deterministic SHA-256 fingerprint sealing this diff report.
    pub diff_sha256: String,
}

/// Source-level change classification when comparing two [`OfflineCorpusBundle`] manifests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleDeltaKind {
    /// Source existed only in the candidate bundle.
    Added,
    /// Source existed only in the baseline bundle.
    Removed,
    /// Source existed in both bundles with a different SHA-256 digest or card count.
    Modified,
    /// Source entry matched in both bundles.
    Unchanged,
}

/// Per-source delta emitted by [`diff_bundle_manifests`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceBundleDelta {
    /// Canonical source classification.
    pub source: SnapshotSource,
    /// Classification of the source transition.
    pub kind: BundleDeltaKind,
    /// Baseline card count (`0` when newly added).
    pub previous_card_count: usize,
    /// Candidate card count (`0` when removed).
    pub next_card_count: usize,
    /// Signed card-count delta (`next - previous`).
    pub card_count_delta: i64,
}

/// Computes a deterministic incremental diff between `previous` and `next`.
///
/// Does not reject card-count regressions itself; pair with [`enforce_monotonic_diff`]
/// or call [`diff_snapshots_monotonic`] for fail-closed gating.
pub fn diff_snapshots(
    previous: &SnapshotState,
    next: &SnapshotState,
) -> Result<SnapshotDiffReport, IngestorBridgeError> {
    if previous.source != next.source {
        return Err(IngestorBridgeError::SourceMismatch {
            expected: previous.source,
            actual: next.source,
        });
    }

    let mut added_keys = Vec::new();
    let mut modified_records = Vec::new();
    let mut removed_keys = Vec::new();
    let mut unchanged_count = 0_usize;

    for (key, prev_record) in &previous.records {
        match next.records.get(key) {
            None => removed_keys.push(key.clone()),
            Some(next_record) => {
                if prev_record.payload_sha256 != next_record.payload_sha256
                    || prev_record.card_count != next_record.card_count
                {
                    modified_records.push(ModifiedRecord {
                        key: key.clone(),
                        previous_sha256: prev_record.payload_sha256.clone(),
                        next_sha256: next_record.payload_sha256.clone(),
                        previous_card_count: prev_record.card_count,
                        next_card_count: next_record.card_count,
                    });
                } else {
                    unchanged_count = unchanged_count.saturating_add(1);
                }
            }
        }
    }

    for key in next.records.keys() {
        if !previous.records.contains_key(key) {
            added_keys.push(key.clone());
        }
    }

    let previous_card_count = previous.total_cards();
    let next_card_count = next.total_cards();
    let card_count_delta = saturating_delta(previous_card_count, next_card_count);
    let monotonic_passed = next_card_count >= previous_card_count;

    let mut report = SnapshotDiffReport {
        source: previous.source,
        previous_snapshot_id: previous.snapshot_id.clone(),
        next_snapshot_id: next.snapshot_id.clone(),
        added_keys,
        modified_records,
        removed_keys,
        unchanged_count,
        previous_card_count,
        next_card_count,
        card_count_delta,
        monotonic_passed,
        diff_sha256: String::new(),
    };
    report.diff_sha256 = compute_diff_sha256(&report);
    Ok(report)
}

/// Fails closed when a [`SnapshotDiffReport`] reports or encodes a card-count regression.
pub fn enforce_monotonic_diff(report: &SnapshotDiffReport) -> Result<(), IngestorBridgeError> {
    if report.monotonic_passed && report.next_card_count >= report.previous_card_count {
        Ok(())
    } else {
        Err(IngestorBridgeError::MonotonicCardRegression {
            source_kind: report.source,
            previous_cards: report.previous_card_count,
            next_cards: report.next_card_count,
        })
    }
}

/// Computes an incremental diff and fails closed if card count decreased.
pub fn diff_snapshots_monotonic(
    previous: &SnapshotState,
    next: &SnapshotState,
) -> Result<SnapshotDiffReport, IngestorBridgeError> {
    let report = diff_snapshots(previous, next)?;
    enforce_monotonic_diff(&report)?;
    Ok(report)
}

/// Compares two [`OfflineCorpusBundle`] manifests source-by-source in deterministic order.
#[must_use]
pub fn diff_bundle_manifests(
    previous: &OfflineCorpusBundle,
    next: &OfflineCorpusBundle,
) -> Vec<SourceBundleDelta> {
    let prev_map: BTreeMap<SnapshotSource, &_> = previous
        .entries
        .iter()
        .map(|entry| (entry.source, entry))
        .collect();
    let next_map: BTreeMap<SnapshotSource, &_> = next
        .entries
        .iter()
        .map(|entry| (entry.source, entry))
        .collect();

    let mut deltas = Vec::new();
    for source in SnapshotSource::ALL {
        match (prev_map.get(&source), next_map.get(&source)) {
            (None, None) => {}
            (None, Some(next_entry)) => deltas.push(SourceBundleDelta {
                source,
                kind: BundleDeltaKind::Added,
                previous_card_count: 0,
                next_card_count: next_entry.card_count,
                card_count_delta: saturating_delta(0, next_entry.card_count),
            }),
            (Some(prev_entry), None) => deltas.push(SourceBundleDelta {
                source,
                kind: BundleDeltaKind::Removed,
                previous_card_count: prev_entry.card_count,
                next_card_count: 0,
                card_count_delta: saturating_delta(prev_entry.card_count, 0),
            }),
            (Some(prev_entry), Some(next_entry)) => {
                let kind = if prev_entry.sha256 == next_entry.sha256
                    && prev_entry.card_count == next_entry.card_count
                {
                    BundleDeltaKind::Unchanged
                } else {
                    BundleDeltaKind::Modified
                };
                deltas.push(SourceBundleDelta {
                    source,
                    kind,
                    previous_card_count: prev_entry.card_count,
                    next_card_count: next_entry.card_count,
                    card_count_delta: saturating_delta(
                        prev_entry.card_count,
                        next_entry.card_count,
                    ),
                });
            }
        }
    }
    deltas
}

fn saturating_delta(previous: usize, next: usize) -> i64 {
    if next >= previous {
        i64::try_from(next - previous).unwrap_or(i64::MAX)
    } else {
        let diff = i64::try_from(previous - next).unwrap_or(i64::MAX);
        diff.saturating_neg()
    }
}

fn compute_diff_sha256(report: &SnapshotDiffReport) -> String {
    let mut frame = Vec::new();
    push_str(&mut frame, report.source.as_str());
    push_str(&mut frame, &report.previous_snapshot_id);
    push_str(&mut frame, &report.next_snapshot_id);
    frame.extend_from_slice(&(report.added_keys.len() as u64).to_le_bytes());
    for key in &report.added_keys {
        push_str(&mut frame, key);
    }
    frame.extend_from_slice(&(report.modified_records.len() as u64).to_le_bytes());
    for item in &report.modified_records {
        push_str(&mut frame, &item.key);
        push_str(&mut frame, &item.previous_sha256);
        push_str(&mut frame, &item.next_sha256);
        frame.extend_from_slice(&(item.previous_card_count as u64).to_le_bytes());
        frame.extend_from_slice(&(item.next_card_count as u64).to_le_bytes());
    }
    frame.extend_from_slice(&(report.removed_keys.len() as u64).to_le_bytes());
    for key in &report.removed_keys {
        push_str(&mut frame, key);
    }
    frame.extend_from_slice(&(report.unchanged_count as u64).to_le_bytes());
    frame.extend_from_slice(&(report.previous_card_count as u64).to_le_bytes());
    frame.extend_from_slice(&(report.next_card_count as u64).to_le_bytes());
    frame.push(u8::from(report.monotonic_passed));
    sha256_hex(&frame)
}

fn push_str(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
}
