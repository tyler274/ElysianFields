//! Offline multi-set ingestion orchestrator driving `ef-mtg-bulk`, `ef-mtg-card-factory`,
//! and `ef-lfs-publisher` with resumable checkpoints and fail-closed coverage ratchets.

use ef_lfs_publisher::{
    CdnPackIndex, LfsPublishError, build_cdn_pack_index, build_lfs_upload_plan, diff_pack_indices,
};
use ef_mtg_bulk::{
    BulkImportConfig, BulkImporterError, CoverageRatchetBaseline, generate_synthetic_scale_corpus,
    run_bulk_atomic_campaign,
};
use ef_mtg_card_factory::{
    CardBlueprintInput, canonical_showcase_batch, compile_universal_card_batch, prioritize_outliers,
};
use ef_mtg_importer::{
    ImportFormat, ImporterError, LfsAssetEntry, LfsAuditReport, NormalizedSetImport, RawImportCard,
    RawImportFace, format_lfs_pointer, sha256_hex,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::checkpoint::{CheckpointHasher, MultiSetIngestPlan, SetIngestStatus};
use crate::manifest_entry_and_collector_bounds::MAX_SET_COLLECTOR_TOTAL;

/// Errors emitted while validating checkpoints, running batches, or enforcing ratchets.
#[derive(Debug, Error)]
pub enum IngestError {
    /// Batch configuration failed validation.
    #[error("invalid ingest batch configuration: {reason}")]
    InvalidConfig {
        /// Explanation of the invalid configuration field.
        reason: String,
    },

    /// Plan metadata or coverage value failed validation.
    #[error("invalid multi-set ingest plan: {reason}")]
    InvalidPlan {
        /// Explanation of the validation failure.
        reason: String,
    },

    /// A checkpoint's stored digest did not match its recomputed digest.
    #[error(
        "corrupted checkpoint digest for set `{set_code}`: expected {expected:#x}, found {found:#x}"
    )]
    CorruptedDigest {
        /// Set code whose checkpoint failed integrity checking.
        set_code: String,
        /// Recomputed canonical digest.
        expected: u64,
        /// Digest stored inside the checkpoint.
        found: u64,
    },

    /// Progress or cursor transition violated monotonicity rules.
    #[error("non-monotonic progress for set `{set_code}`: {reason}")]
    NonMonotonicProgress {
        /// Set code or plan identifier associated with the violation.
        set_code: String,
        /// Explanation of the monotonicity violation.
        reason: String,
    },

    /// Coverage fell below the required monotonic ratchet floor.
    #[error(
        "coverage ratchet failed for set `{set_code}`: {coverage_pct:.2}% < {required_min_pct:.2}% ({detail})"
    )]
    RatchetFailed {
        /// Set code that breached the ratchet.
        set_code: String,
        /// Measured coverage percentage.
        coverage_pct: f64,
        /// Required minimum coverage percentage.
        required_min_pct: f64,
        /// Diagnostic detail.
        detail: String,
    },

    /// Two checkpoints in the same plan shared a set code.
    #[error("duplicate set code `{set_code}` in multi-set ingest plan")]
    DuplicateSetCode {
        /// Conflicting set code.
        set_code: String,
    },

    /// A checkpoint had an empty or whitespace-only set code.
    #[error("set code in multi-set ingest plan must not be empty")]
    EmptySetCode,

    /// Requested checkpoint index exceeded the plan length.
    #[error("set index {index} out of bounds for plan with {total_sets} sets")]
    SetIndexOutOfBounds {
        /// Requested index.
        index: usize,
        /// Number of sets in the plan.
        total_sets: usize,
    },

    /// Error propagated from `ef-mtg-bulk`.
    #[error("bulk campaign error: {0}")]
    Bulk(#[from] BulkImporterError),

    /// Error propagated from `ef-lfs-publisher`.
    #[error("LFS publisher error: {0}")]
    Lfs(#[from] LfsPublishError),

    /// Error propagated from `ef-mtg-importer`.
    #[error("importer error: {0}")]
    Importer(#[from] ImporterError),

    /// JSON serialization or deserialization error.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Execution controls for a single resumable invocation of [`run_multi_set_ingest_plan`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngestBatchConfig {
    /// Maximum number of sets to execute during this invocation (must be `>= 1`).
    pub max_sets_per_run: usize,
    /// Minimum coverage percentage (`0.0..=100.0`) enforced fail-closed alongside the plan baseline.
    pub ratchet_min_coverage_pct: f64,
    /// When `true`, computes deterministic content-addressed CDN pack indices and LFS delta plans.
    pub verify_lfs_delta: bool,
}

impl Default for IngestBatchConfig {
    fn default() -> Self {
        Self {
            max_sets_per_run: 4,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: true,
        }
    }
}

/// Per-set summary emitted by [`run_multi_set_ingest_plan`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetRunOutcome {
    /// Canonical set code processed.
    pub set_code: String,
    /// Total cards recorded as processed for this set after this run.
    pub cards_processed: usize,
    /// Number of cards processed during this run (excluding previously checkpointed prefix).
    pub newly_processed_cards: usize,
    /// Bulk synthesizer auto-complete count.
    pub bulk_auto_complete: usize,
    /// Bulk synthesizer partial-assist count.
    pub bulk_partial_assist: usize,
    /// Bulk synthesizer manual-swarm count.
    pub bulk_manual_swarm: usize,
    /// Mean clause coverage percentage reported by `ef-mtg-bulk`.
    pub bulk_avg_ir_coverage_pct: f64,
    /// Number of full-executable card specs reported by `ef-mtg-card-factory`.
    pub factory_full_coverage_count: usize,
    /// Number of partial-coverage card specs reported by `ef-mtg-card-factory`.
    pub factory_partial_coverage_count: usize,
    /// Number of outlier-stub card specs reported by `ef-mtg-card-factory`.
    pub factory_outlier_count: usize,
    /// Percentage of cards reaching full or partial coverage in `ef-mtg-card-factory`.
    pub factory_compiled_or_partial_pct: f64,
    /// Number of prioritized outlier follow-up tasks produced by `ef-mtg-card-factory`.
    pub outlier_task_count: usize,
    /// Ratchet-evaluated coverage percentage for this set (`0.0..=100.0`).
    pub coverage_pct: f64,
    /// Deterministic FNV-1a 64-bit campaign hash returned by `ef-mtg-bulk`.
    pub bulk_campaign_hash: u64,
    /// Deterministic FNV-1a 64-bit report hash returned by `ef-mtg-card-factory`.
    pub factory_report_hash: u64,
    /// Deterministic CDN pack index hash when LFS delta verification ran.
    pub lfs_index_hash: Option<u64>,
    /// Unique LFS bytes scheduled for upload by the zero-duplicate delta check.
    pub lfs_bytes_to_upload: u64,
    /// Number of unchanged SHA-256 OIDs skipped during delta verification.
    pub lfs_unchanged_oids: usize,
    /// Whether the emitted `git lfs` upload plan was dry-run only.
    pub lfs_dry_run_only: Option<bool>,
    /// Resulting checkpoint status for this set.
    pub status: SetIngestStatus,
}

/// Deterministic summary of a single invocation of [`run_multi_set_ingest_plan`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultiSetIngestReport {
    /// Plan identifier matching the mutated [`MultiSetIngestPlan`].
    pub plan_id: String,
    /// Monotonic effective ratchet floor (`max(plan.ratchet_min, config.ratchet_min)`).
    pub effective_ratchet_min_coverage_pct: f64,
    /// Cursor index at the start of this invocation.
    pub started_from_index: usize,
    /// Cursor index at the end of this invocation.
    pub resume_from_index: usize,
    /// Number of previously completed sets skipped without re-processing.
    pub skipped_completed_sets: usize,
    /// Number of sets executed during this invocation.
    pub processed_sets_this_run: usize,
    /// Total completed sets in the plan after this invocation.
    pub completed_total: usize,
    /// Total sets declared in the plan.
    pub total_sets: usize,
    /// Total cards processed across sets executed in this run.
    pub total_cards_processed: usize,
    /// Mean coverage percentage across sets executed in this run (or `100.0` if none ran).
    pub aggregate_coverage_pct: f64,
    /// Whether LFS zero-duplicate delta verification executed for this run.
    pub lfs_delta_verified: bool,
    /// Total unique LFS bytes scheduled for upload across executed sets.
    pub lfs_total_bytes_to_upload: u64,
    /// Total unchanged OIDs skipped across executed sets.
    pub lfs_total_unchanged_oids: usize,
    /// Per-set deterministic outcomes in execution order.
    pub set_outcomes: Vec<SetRunOutcome>,
    /// Deterministic FNV-1a 64-bit hash over all timing-independent report fields.
    pub report_hash: u64,
}

/// Validates `config`, verifies `plan` integrity, and executes up to `config.max_sets_per_run`
/// incomplete sets offline using `ef-mtg-bulk`, `ef-mtg-card-factory`, and `ef-lfs-publisher`.
///
/// Completed sets before `plan.resume_from_index` are skipped without re-processing. If a set
/// breaches the effective monotonic coverage ratchet, its checkpoint is updated to
/// [`SetIngestStatus::RatchetFailed`] with a valid digest before returning
/// [`IngestError::RatchetFailed`].
pub fn run_multi_set_ingest_plan(
    plan: &mut MultiSetIngestPlan,
    config: &IngestBatchConfig,
) -> Result<MultiSetIngestReport, IngestError> {
    validate_config(config)?;
    plan.validate()?;

    let effective_ratchet = plan
        .ratchet_min_coverage_pct
        .max(config.ratchet_min_coverage_pct);
    let started_from_index = plan.resume_from_index;
    let skipped_completed_sets = started_from_index;
    let total_sets = plan.sets.len();

    let mut set_outcomes = Vec::new();
    let mut total_cards_processed = 0usize;
    let mut coverage_sum = 0.0_f64;
    let mut lfs_total_bytes_to_upload = 0u64;
    let mut lfs_total_unchanged_oids = 0usize;
    let mut prev_lfs_index: Option<CdnPackIndex> = None;

    let end_index = started_from_index
        .saturating_add(config.max_sets_per_run)
        .min(total_sets);

    for set_index in started_from_index..end_index {
        let (set_code, cards_total, already_processed, current_status) = {
            let cp = &plan.sets[set_index];
            (
                cp.set_code.clone(),
                cp.cards_total,
                cp.cards_processed,
                cp.status,
            )
        };

        if current_status.is_completed() {
            continue;
        }

        let max_cards = usize::try_from(MAX_SET_COLLECTOR_TOTAL).unwrap_or(usize::MAX);
        if cards_total > max_cards {
            return Err(IngestError::InvalidPlan {
                reason: format!(
                    "set `{set_code}` cards_total ({cards_total}) exceeds maximum {MAX_SET_COLLECTOR_TOTAL}"
                ),
            });
        }

        let set_import = build_offline_set_import(&set_code, cards_total);
        let remaining_cards = set_import
            .cards
            .get(already_processed..cards_total)
            .ok_or_else(|| IngestError::InvalidPlan {
                reason: format!(
                    "set `{set_code}` slice {already_processed}..{cards_total} out of bounds for {} cards",
                    set_import.cards.len()
                ),
            })?;
        let newly_processed_cards = remaining_cards.len();

        let remaining_import = NormalizedSetImport {
            set_code: set_code.clone(),
            set_name: set_import.set_name.clone(),
            source_format: set_import.source_format,
            cards: remaining_cards.to_vec(),
        };

        let bulk_cfg = BulkImportConfig {
            batch_size: 16,
            lane_count: 2,
            cr_rules_enabled: false,
        };
        let baseline = CoverageRatchetBaseline::default();
        let bulk_report = run_bulk_atomic_campaign(&remaining_import, &bulk_cfg, &baseline, None);

        let blueprints: Vec<CardBlueprintInput> = remaining_cards
            .iter()
            .map(CardBlueprintInput::from_raw_import)
            .collect();
        let factory_report = compile_universal_card_batch(&blueprints);
        let outlier_tasks = prioritize_outliers(&factory_report);

        let coverage_pct = f64::from(factory_report.compiled_or_partial_pct);

        let (lfs_index_hash, lfs_bytes_to_upload, lfs_unchanged_oids, lfs_dry_run_only) =
            if config.verify_lfs_delta {
                let set_slug = sanitize_set_slug(&set_code);
                let audit = build_synthetic_lfs_audit(&set_code, &set_slug, &set_import.cards);
                let index = build_cdn_pack_index(&audit, &set_slug);
                let empty_prev = empty_pack_index(&set_slug);
                let prev_ref = prev_lfs_index.as_ref().unwrap_or(&empty_prev);
                let delta = diff_pack_indices(prev_ref, &index);
                let upload_plan = build_lfs_upload_plan(&delta, &set_slug, "origin", "main")?;

                let result = (
                    Some(index.index_hash),
                    delta.bytes_to_upload,
                    delta.unchanged_oids.len(),
                    Some(upload_plan.dry_run_only),
                );
                prev_lfs_index = Some(index);
                result
            } else {
                (None, 0, 0, None)
            };

        if coverage_pct < effective_ratchet {
            plan.record_progress(
                set_index,
                cards_total,
                coverage_pct,
                SetIngestStatus::RatchetFailed,
            )?;
            return Err(IngestError::RatchetFailed {
                set_code,
                coverage_pct,
                required_min_pct: effective_ratchet,
                detail: "factory compiled_or_partial_pct breached effective ratchet floor"
                    .to_owned(),
            });
        }

        plan.record_progress(
            set_index,
            cards_total,
            coverage_pct,
            SetIngestStatus::Completed,
        )?;

        total_cards_processed = total_cards_processed.saturating_add(cards_total);
        coverage_sum += coverage_pct;
        lfs_total_bytes_to_upload = lfs_total_bytes_to_upload.saturating_add(lfs_bytes_to_upload);
        lfs_total_unchanged_oids = lfs_total_unchanged_oids.saturating_add(lfs_unchanged_oids);

        set_outcomes.push(SetRunOutcome {
            set_code,
            cards_processed: cards_total,
            newly_processed_cards,
            bulk_auto_complete: bulk_report.auto_complete_count,
            bulk_partial_assist: bulk_report.partial_assist_count,
            bulk_manual_swarm: bulk_report.manual_swarm_count,
            bulk_avg_ir_coverage_pct: f64::from(bulk_report.avg_ir_coverage_pct),
            factory_full_coverage_count: factory_report.full_coverage_count,
            factory_partial_coverage_count: factory_report.partial_coverage_count,
            factory_outlier_count: factory_report.outlier_count,
            factory_compiled_or_partial_pct: coverage_pct,
            outlier_task_count: outlier_tasks.len(),
            coverage_pct,
            bulk_campaign_hash: bulk_report.campaign_hash,
            factory_report_hash: factory_report.report_hash,
            lfs_index_hash,
            lfs_bytes_to_upload,
            lfs_unchanged_oids,
            lfs_dry_run_only,
            status: SetIngestStatus::Completed,
        });
    }

    let processed_sets_this_run = set_outcomes.len();
    let aggregate_coverage_pct = if processed_sets_this_run == 0 {
        100.0
    } else {
        coverage_sum / processed_sets_this_run as f64
    };

    let mut report = MultiSetIngestReport {
        plan_id: plan.plan_id.clone(),
        effective_ratchet_min_coverage_pct: effective_ratchet,
        started_from_index,
        resume_from_index: plan.resume_from_index,
        skipped_completed_sets,
        processed_sets_this_run,
        completed_total: plan.completed_count,
        total_sets,
        total_cards_processed,
        aggregate_coverage_pct,
        lfs_delta_verified: config.verify_lfs_delta,
        lfs_total_bytes_to_upload,
        lfs_total_unchanged_oids,
        set_outcomes,
        report_hash: 0,
    };
    report.report_hash = compute_report_hash(&report);
    Ok(report)
}

fn validate_config(config: &IngestBatchConfig) -> Result<(), IngestError> {
    if config.max_sets_per_run == 0 {
        return Err(IngestError::InvalidConfig {
            reason: "max_sets_per_run must be >= 1".to_owned(),
        });
    }
    if !config.ratchet_min_coverage_pct.is_finite()
        || !(0.0..=100.0).contains(&config.ratchet_min_coverage_pct)
    {
        return Err(IngestError::InvalidConfig {
            reason: format!(
                "ratchet_min_coverage_pct {} must be finite and within 0.0..=100.0",
                config.ratchet_min_coverage_pct
            ),
        });
    }
    Ok(())
}

/// Builds a deterministic offline [`NormalizedSetImport`] for `set_code` with exactly
/// `cards_total` cards using the workspace showcase batch and synthetic scale corpus.
fn build_offline_set_import(set_code: &str, cards_total: usize) -> NormalizedSetImport {
    if cards_total == 0 {
        return NormalizedSetImport {
            set_code: set_code.to_owned(),
            set_name: format!("Offline Set {set_code}"),
            source_format: ImportFormat::CustomHsrSet,
            cards: Vec::new(),
        };
    }

    let showcase = canonical_showcase_batch();
    let mut cards = Vec::with_capacity(cards_total);

    if cards_total <= showcase.len() {
        for (idx, bp) in showcase.into_iter().take(cards_total).enumerate() {
            cards.push(RawImportCard {
                name: bp.card_name.clone(),
                set_code: set_code.to_owned(),
                collector_number: format!("{:03}", idx + 1),
                layout: bp.layout,
                color_identity: Vec::new(),
                keywords: bp.keywords.clone(),
                faces: vec![RawImportFace {
                    name: bp.card_name,
                    mana_cost: bp.mana_cost,
                    type_line: bp.type_line,
                    oracle_text: bp.oracle_text,
                    power: None,
                    toughness: None,
                    loyalty: bp.loyalty,
                    defense: bp.defense,
                    keywords: bp.keywords,
                    color_identity: Vec::new(),
                }],
            });
        }
    } else {
        let synthetic = generate_synthetic_scale_corpus(cards_total);
        for (idx, mut card) in synthetic.cards.into_iter().take(cards_total).enumerate() {
            card.set_code = set_code.to_owned();
            card.collector_number = format!("{:03}", idx + 1);
            cards.push(card);
        }
    }

    NormalizedSetImport {
        set_code: set_code.to_owned(),
        set_name: format!("Offline Set {set_code}"),
        source_format: ImportFormat::MtgJsonAtomic,
        cards,
    }
}

/// Normalizes a set code into a lowercase ASCII path slug.
///
/// NOTE: This mapping is intentionally lossy and NOT injective: distinct set
/// codes such as `"A/B"`, `"A.B"`, and `"A-B"` all map to `"a-b"`, and `"_"`
/// collides with `"set-_"`. Callers using slugs as unique storage keys should
/// disambiguate or reject colliding slugs before writing files.
#[must_use]
pub fn sanitize_set_slug(set_code: &str) -> String {
    let mut slug: String = set_code
        .chars()
        .map(|ch| {
            let lower = ch.to_ascii_lowercase();
            if lower.is_ascii_alphanumeric() || lower == '-' || lower == '_' {
                lower
            } else {
                '-'
            }
        })
        .collect();
    if slug.is_empty() || slug.starts_with('-') || slug.starts_with('_') {
        slug = format!("set-{slug}");
    }
    slug
}

fn build_synthetic_lfs_audit(
    set_code: &str,
    set_slug: &str,
    cards: &[RawImportCard],
) -> LfsAuditReport {
    let shared_frame_bytes = b"ef-shared-card-frame-v1";
    let shared_frame_sha = sha256_hex(shared_frame_bytes);
    let shared_frame_size = shared_frame_bytes.len() as u64;

    let mut entries = Vec::with_capacity(cards.len().saturating_add(1));
    entries.push(LfsAssetEntry {
        relative_path: format!("assets/generated_cards/{set_slug}/shared_frame.png"),
        size_bytes: shared_frame_size,
        sha256_hex: shared_frame_sha.clone(),
        lfs_pointer_text: Some(format_lfs_pointer(&shared_frame_sha, shared_frame_size)),
        tracked_by_lfs: true,
        requires_lfs: true,
    });

    for card in cards {
        let payload = format!("{set_code}|{}|{}", card.collector_number, card.name);
        let bytes = payload.as_bytes();
        let size_bytes = bytes.len() as u64;
        let digest = sha256_hex(bytes);
        entries.push(LfsAssetEntry {
            relative_path: format!(
                "assets/generated_cards/{set_slug}/card_{}.png",
                card.collector_number
            ),
            size_bytes,
            sha256_hex: digest.clone(),
            lfs_pointer_text: Some(format_lfs_pointer(&digest, size_bytes)),
            tracked_by_lfs: true,
            requires_lfs: true,
        });
    }

    entries.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    let total_lfs_bytes = entries
        .iter()
        .filter(|e| e.tracked_by_lfs)
        .fold(0u64, |acc, e| acc.saturating_add(e.size_bytes));
    let total_files = entries.len();

    LfsAuditReport {
        root_dir: format!("assets/generated_cards/{set_slug}"),
        total_files,
        lfs_tracked_files: total_files,
        plain_text_files: 0,
        untracked_large_binaries: Vec::new(),
        total_lfs_bytes,
        entries,
        passed: true,
        manifest_hash: 0,
    }
}

fn empty_pack_index(set_slug: &str) -> CdnPackIndex {
    CdnPackIndex {
        schema_version: ef_lfs_publisher::CDN_PACK_SCHEMA_VERSION,
        set_slug: set_slug.to_owned(),
        entries: Vec::new(),
        total_bytes: 0,
        total_lfs_bytes: 0,
        index_hash: 0,
    }
}

fn compute_report_hash(report: &MultiSetIngestReport) -> u64 {
    let mut hasher = CheckpointHasher::new();
    hasher.write_str(&report.plan_id);
    hasher.write_u64(canonical_f64_bits(
        report.effective_ratchet_min_coverage_pct,
    ));
    hasher.write_u64(report.started_from_index as u64);
    hasher.write_u64(report.resume_from_index as u64);
    hasher.write_u64(report.skipped_completed_sets as u64);
    hasher.write_u64(report.processed_sets_this_run as u64);
    hasher.write_u64(report.completed_total as u64);
    hasher.write_u64(report.total_sets as u64);
    hasher.write_u64(report.total_cards_processed as u64);
    hasher.write_u64(canonical_f64_bits(report.aggregate_coverage_pct));
    hasher.write_bytes(&[u8::from(report.lfs_delta_verified)]);
    hasher.write_u64(report.lfs_total_bytes_to_upload);
    hasher.write_u64(report.lfs_total_unchanged_oids as u64);
    hasher.write_u64(report.set_outcomes.len() as u64);
    for outcome in &report.set_outcomes {
        hasher.write_str(&outcome.set_code);
        hasher.write_u64(outcome.cards_processed as u64);
        hasher.write_u64(outcome.newly_processed_cards as u64);
        hasher.write_u64(outcome.bulk_auto_complete as u64);
        hasher.write_u64(outcome.bulk_partial_assist as u64);
        hasher.write_u64(outcome.bulk_manual_swarm as u64);
        hasher.write_u64(canonical_f64_bits(outcome.bulk_avg_ir_coverage_pct));
        hasher.write_u64(outcome.factory_full_coverage_count as u64);
        hasher.write_u64(outcome.factory_partial_coverage_count as u64);
        hasher.write_u64(outcome.factory_outlier_count as u64);
        hasher.write_u64(canonical_f64_bits(outcome.factory_compiled_or_partial_pct));
        hasher.write_u64(outcome.outlier_task_count as u64);
        hasher.write_u64(canonical_f64_bits(outcome.coverage_pct));
        hasher.write_u64(outcome.bulk_campaign_hash);
        hasher.write_u64(outcome.factory_report_hash);
        match outcome.lfs_index_hash {
            Some(h) => {
                hasher.write_bytes(&[1]);
                hasher.write_u64(h);
            }
            None => hasher.write_bytes(&[0]),
        }
        hasher.write_u64(outcome.lfs_bytes_to_upload);
        hasher.write_u64(outcome.lfs_unchanged_oids as u64);
        match outcome.lfs_dry_run_only {
            Some(flag) => {
                hasher.write_bytes(&[1, u8::from(flag)]);
            }
            None => hasher.write_bytes(&[0]),
        }
        hasher.write_str(outcome.status.as_str());
    }
    hasher.finish()
}

fn canonical_f64_bits(value: f64) -> u64 {
    if value == 0.0 {
        0.0_f64.to_bits()
    } else {
        value.to_bits()
    }
}
