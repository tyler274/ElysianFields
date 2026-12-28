//! Resumable multi-set checkpoint ledger with monotonic progress and digest verification.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::orchestrator::IngestError;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Lifecycle state of a single set inside a [`MultiSetIngestPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetIngestStatus {
    /// Set has not yet started processing.
    Pending,
    /// Set is partially processed and ready to resume from `cards_processed`.
    InProgress,
    /// Set finished processing all cards and satisfied the coverage ratchet.
    Completed,
    /// Set finished evaluation below the required coverage ratchet threshold.
    RatchetFailed,
}

impl SetIngestStatus {
    /// Canonical snake_case identifier for this status.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::RatchetFailed => "ratchet_failed",
        }
    }

    /// Returns `true` when this status represents a completed set that should be skipped on resume.
    #[must_use]
    pub const fn is_completed(self) -> bool {
        matches!(self, Self::Completed)
    }
}

/// Deterministic checkpoint entry tracking ingestion progress and integrity for one set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetIngestCheckpoint {
    /// Canonical set code (non-empty).
    pub set_code: String,
    /// Total number of cards planned for this set.
    pub cards_total: usize,
    /// Number of cards processed so far (`0..=cards_total`).
    pub cards_processed: usize,
    /// Coverage percentage recorded for this set (`0.0..=100.0`).
    pub coverage_pct: f64,
    /// Deterministic FNV-1a 64-bit integrity digest over this checkpoint's fields.
    pub digest: u64,
    /// Current ingestion status for this set.
    pub status: SetIngestStatus,
}

fn is_control_or_invisible_char(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch as u32,
            0x00AD
                | 0x061C
                | 0x180E
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2069
                | 0xFEFF
        )
}

fn has_forbidden_percent_encoding(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    ["%2e", "%2f", "%5c", "%00", "%25", "%3a", "%40"]
        .iter()
        .any(|pat| lower.contains(pat))
}

impl SetIngestCheckpoint {
    /// Creates a new `Pending` checkpoint with a valid initial digest.
    #[must_use]
    pub fn pending(set_code: impl Into<String>, cards_total: usize) -> Self {
        let mut checkpoint = Self {
            set_code: set_code.into(),
            cards_total,
            cards_processed: 0,
            coverage_pct: 0.0,
            digest: 0,
            status: SetIngestStatus::Pending,
        };
        checkpoint.refresh_digest();
        checkpoint
    }

    /// Computes the canonical FNV-1a 64-bit integrity digest over all non-digest fields.
    #[must_use]
    pub fn compute_digest(&self) -> u64 {
        let mut hasher = CheckpointHasher::new();
        hasher.write_str(&self.set_code);
        hasher.write_u64(self.cards_total as u64);
        hasher.write_u64(self.cards_processed as u64);
        let canonical_cov = if self.coverage_pct == 0.0 {
            0.0_f64
        } else {
            self.coverage_pct
        };
        hasher.write_u64(canonical_cov.to_bits());
        hasher.write_str(self.status.as_str());
        hasher.finish()
    }

    /// Returns `true` when `self.digest` matches [`Self::compute_digest`].
    #[must_use]
    pub fn verify_digest(&self) -> bool {
        self.digest == self.compute_digest()
    }

    /// Recomputes and stores `self.digest`.
    pub fn refresh_digest(&mut self) {
        self.digest = self.compute_digest();
    }

    /// Validates this checkpoint's digest, bounds, and status invariants.
    pub fn validate(&self) -> Result<(), IngestError> {
        if self.set_code.trim().is_empty()
            || self.set_code.chars().any(is_control_or_invisible_char)
            || has_forbidden_percent_encoding(&self.set_code)
        {
            return Err(IngestError::EmptySetCode);
        }
        let expected = self.compute_digest();
        if self.digest != expected {
            return Err(IngestError::CorruptedDigest {
                set_code: self.set_code.clone(),
                expected,
                found: self.digest,
            });
        }
        if !self.coverage_pct.is_finite() || !(0.0..=100.0).contains(&self.coverage_pct) {
            return Err(IngestError::InvalidPlan {
                reason: format!(
                    "set `{}` has non-finite or out-of-range coverage_pct {}",
                    self.set_code, self.coverage_pct
                ),
            });
        }
        if self.cards_processed > self.cards_total {
            return Err(IngestError::NonMonotonicProgress {
                set_code: self.set_code.clone(),
                reason: format!(
                    "cards_processed ({}) exceeds cards_total ({})",
                    self.cards_processed, self.cards_total
                ),
            });
        }
        match self.status {
            SetIngestStatus::Pending if self.cards_processed != 0 => {
                return Err(IngestError::NonMonotonicProgress {
                    set_code: self.set_code.clone(),
                    reason: format!(
                        "pending set must have cards_processed == 0, found {}",
                        self.cards_processed
                    ),
                });
            }
            SetIngestStatus::Completed if self.cards_processed != self.cards_total => {
                return Err(IngestError::NonMonotonicProgress {
                    set_code: self.set_code.clone(),
                    reason: format!(
                        "completed set must have cards_processed == cards_total ({}), found {}",
                        self.cards_total, self.cards_processed
                    ),
                });
            }
            _ => {}
        }
        Ok(())
    }
}

/// Resumable multi-set ingestion ledger tracking per-set checkpoints and monotonic cursor state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultiSetIngestPlan {
    /// Stable identifier for this ingestion plan.
    pub plan_id: String,
    /// Minimum required coverage percentage (`0.0..=100.0`) enforced fail-closed per set.
    pub ratchet_min_coverage_pct: f64,
    /// Ordered set checkpoints forming the ingestion batch.
    pub sets: Vec<SetIngestCheckpoint>,
    /// Exact count of sets currently in [`SetIngestStatus::Completed`].
    pub completed_count: usize,
    /// Index of the first non-completed set (or `sets.len()` when all sets are complete).
    pub resume_from_index: usize,
}

impl MultiSetIngestPlan {
    /// Constructs and validates a new [`MultiSetIngestPlan`], computing cursor fields automatically.
    pub fn new(
        plan_id: impl Into<String>,
        ratchet_min_coverage_pct: f64,
        sets: Vec<SetIngestCheckpoint>,
    ) -> Result<Self, IngestError> {
        let mut plan = Self {
            plan_id: plan_id.into(),
            ratchet_min_coverage_pct,
            sets,
            completed_count: 0,
            resume_from_index: 0,
        };
        plan.recompute_cursors();
        plan.validate()?;
        Ok(plan)
    }

    /// Recomputes `completed_count` and `resume_from_index` from `self.sets`.
    pub fn recompute_cursors(&mut self) {
        self.completed_count = self.sets.iter().filter(|s| s.status.is_completed()).count();
        self.resume_from_index = self
            .sets
            .iter()
            .position(|s| !s.status.is_completed())
            .unwrap_or(self.sets.len());
    }

    /// Validates plan metadata, uniqueness, digests, ratchet invariants, and monotonic cursors.
    pub fn validate(&self) -> Result<(), IngestError> {
        if self.plan_id.trim().is_empty()
            || self.plan_id.chars().any(is_control_or_invisible_char)
            || has_forbidden_percent_encoding(&self.plan_id)
        {
            return Err(IngestError::InvalidPlan {
                reason: "plan_id must be non-empty and free of control, invisible, or encoded traversal chars".to_owned(),
            });
        }
        if !self.ratchet_min_coverage_pct.is_finite()
            || !(0.0..=100.0).contains(&self.ratchet_min_coverage_pct)
        {
            return Err(IngestError::InvalidPlan {
                reason: format!(
                    "ratchet_min_coverage_pct {} must be finite and within 0.0..=100.0",
                    self.ratchet_min_coverage_pct
                ),
            });
        }

        let mut seen_codes = BTreeSet::new();
        let mut saw_non_completed = false;
        let mut expected_completed = 0usize;
        let mut expected_resume = self.sets.len();

        for (idx, checkpoint) in self.sets.iter().enumerate() {
            checkpoint.validate()?;

            if !seen_codes.insert(checkpoint.set_code.trim().to_owned()) {
                return Err(IngestError::DuplicateSetCode {
                    set_code: checkpoint.set_code.clone(),
                });
            }

            if checkpoint.status.is_completed() {
                if saw_non_completed {
                    return Err(IngestError::NonMonotonicProgress {
                        set_code: checkpoint.set_code.clone(),
                        reason: format!(
                            "completed set at index {idx} follows an incomplete set at index {expected_resume}"
                        ),
                    });
                }
                if checkpoint.coverage_pct < self.ratchet_min_coverage_pct {
                    return Err(IngestError::RatchetFailed {
                        set_code: checkpoint.set_code.clone(),
                        coverage_pct: checkpoint.coverage_pct,
                        required_min_pct: self.ratchet_min_coverage_pct,
                        detail: "completed checkpoint falls below plan ratchet baseline".to_owned(),
                    });
                }
                expected_completed = expected_completed.saturating_add(1);
            } else {
                if !saw_non_completed {
                    saw_non_completed = true;
                    expected_resume = idx;
                }
                if checkpoint.status == SetIngestStatus::InProgress && idx != expected_resume {
                    return Err(IngestError::NonMonotonicProgress {
                        set_code: checkpoint.set_code.clone(),
                        reason: format!(
                            "in-progress set at index {idx} skips incomplete set at index {expected_resume}"
                        ),
                    });
                }
            }
        }

        if self.completed_count != expected_completed {
            return Err(IngestError::NonMonotonicProgress {
                set_code: self.plan_id.clone(),
                reason: format!(
                    "completed_count ({}) does not match actual completed entries ({expected_completed})",
                    self.completed_count
                ),
            });
        }

        if self.resume_from_index != expected_resume {
            return Err(IngestError::NonMonotonicProgress {
                set_code: self.plan_id.clone(),
                reason: format!(
                    "resume_from_index ({}) does not match first incomplete index ({expected_resume})",
                    self.resume_from_index
                ),
            });
        }

        Ok(())
    }

    /// Advances the checkpoint at `set_index` while enforcing monotonic progress, digest
    /// integrity, and coverage ratchet invariants.
    pub fn record_progress(
        &mut self,
        set_index: usize,
        cards_processed: usize,
        coverage_pct: f64,
        status: SetIngestStatus,
    ) -> Result<(), IngestError> {
        let total_sets = self.sets.len();
        let min_pct = self.ratchet_min_coverage_pct;

        let checkpoint = self
            .sets
            .get_mut(set_index)
            .ok_or(IngestError::SetIndexOutOfBounds {
                index: set_index,
                total_sets,
            })?;

        let expected = checkpoint.compute_digest();
        if checkpoint.digest != expected {
            return Err(IngestError::CorruptedDigest {
                set_code: checkpoint.set_code.clone(),
                expected,
                found: checkpoint.digest,
            });
        }

        if !coverage_pct.is_finite() || !(0.0..=100.0).contains(&coverage_pct) {
            return Err(IngestError::InvalidPlan {
                reason: format!(
                    "set `{}` received invalid coverage_pct {coverage_pct}",
                    checkpoint.set_code
                ),
            });
        }

        if checkpoint.status.is_completed() && status != SetIngestStatus::Completed {
            return Err(IngestError::NonMonotonicProgress {
                set_code: checkpoint.set_code.clone(),
                reason: "cannot regress a completed set to a non-completed status".to_owned(),
            });
        }

        if cards_processed < checkpoint.cards_processed {
            return Err(IngestError::NonMonotonicProgress {
                set_code: checkpoint.set_code.clone(),
                reason: format!(
                    "cards_processed regressed from {} to {cards_processed}",
                    checkpoint.cards_processed
                ),
            });
        }

        if cards_processed > checkpoint.cards_total {
            return Err(IngestError::NonMonotonicProgress {
                set_code: checkpoint.set_code.clone(),
                reason: format!(
                    "cards_processed ({cards_processed}) exceeds cards_total ({})",
                    checkpoint.cards_total
                ),
            });
        }

        match status {
            SetIngestStatus::Pending if cards_processed != 0 => {
                return Err(IngestError::NonMonotonicProgress {
                    set_code: checkpoint.set_code.clone(),
                    reason: format!(
                        "pending status requires cards_processed == 0, got {cards_processed}"
                    ),
                });
            }
            SetIngestStatus::Completed => {
                if cards_processed != checkpoint.cards_total {
                    return Err(IngestError::NonMonotonicProgress {
                        set_code: checkpoint.set_code.clone(),
                        reason: format!(
                            "completed status requires cards_processed == cards_total ({}), got {cards_processed}",
                            checkpoint.cards_total
                        ),
                    });
                }
                if coverage_pct < min_pct {
                    return Err(IngestError::RatchetFailed {
                        set_code: checkpoint.set_code.clone(),
                        coverage_pct,
                        required_min_pct: min_pct,
                        detail: "cannot mark set completed below ratchet threshold".to_owned(),
                    });
                }
            }
            _ => {}
        }

        checkpoint.cards_processed = cards_processed;
        checkpoint.coverage_pct = if coverage_pct == 0.0 {
            0.0
        } else {
            coverage_pct
        };
        checkpoint.status = status;
        checkpoint.refresh_digest();

        self.recompute_cursors();
        Ok(())
    }

    /// Returns `true` when every set checkpoint has reached [`SetIngestStatus::Completed`].
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.completed_count == self.sets.len()
    }

    /// Computes a deterministic FNV-1a 64-bit hash over the full plan state.
    #[must_use]
    pub fn plan_hash(&self) -> u64 {
        let mut hasher = CheckpointHasher::new();
        hasher.write_str(&self.plan_id);
        let canonical_min = if self.ratchet_min_coverage_pct == 0.0 {
            0.0_f64
        } else {
            self.ratchet_min_coverage_pct
        };
        hasher.write_u64(canonical_min.to_bits());
        hasher.write_u64(self.completed_count as u64);
        hasher.write_u64(self.resume_from_index as u64);
        hasher.write_u64(self.sets.len() as u64);
        for set in &self.sets {
            hasher.write_u64(set.digest);
        }
        hasher.finish()
    }
}

pub(crate) struct CheckpointHasher(u64);

impl CheckpointHasher {
    pub(crate) const fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    pub(crate) fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    pub(crate) const fn finish(self) -> u64 {
        self.0
    }
}
