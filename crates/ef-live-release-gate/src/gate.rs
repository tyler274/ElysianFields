//! End-to-end release readiness gate orchestrator, fail-closed decision, and signed scorecard.

use ef_commander_full_corpus::{
    BPS_SCALE, CommanderCorpusRatchet, CommanderRatchetMetrics, evaluate_commander_ratchet,
    load_committed_commander_ratchet,
};
use ef_mtg_catalog_scale::{
    CatalogRatchet, RatchetMetrics, evaluate_ratchet, load_committed_ratchet,
};
use ef_release_packager::validate_version;
use serde::{Deserialize, Serialize};

use crate::digest::{ScorecardSignature, compute_scorecard_signature};
use crate::error::ReleaseGateError;
use crate::packaging_gate::{
    PackagingFindingKind, PackagingGateInput, PackagingGateReport, canonical_packaging_input,
    evaluate_packaging_gate,
};
use crate::thresholds::{
    CorpusGateSnapshot, FormalProofRatchetSnapshot, MonotonicCountsSnapshot, ReleaseGateThresholds,
};
use crate::voice_gate::{
    VoiceAssetRecord, VoiceDistributionMode, VoiceFindingKind, VoiceLicensingGateReport,
    canonical_voice_cast_baseline, evaluate_voice_licensing_gate,
};

/// Schema version for [`ReleaseScorecard`].
pub const SCORECARD_SCHEMA_VERSION: u32 = 1;

/// Canonical release version audited by [`run_live_release_gate_showcase`].
pub const SHOWCASE_RELEASE_VERSION: &str = "0.1.0";

/// Typed fail-closed blocker classification emitted by [`evaluate_release_gate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseBlockerKind {
    InvalidReleaseVersion,
    PillarCountRegression,
    McpToolCountRegression,
    CiGateCountRegression,
    FormalProofFloorRegression,
    FormalProofEscape,
    CorpusCoverageGap,
    CorpusPairwiseGap,
    CorpusOutlierDetected,
    CorpusLegalityViolation,
    CorpusRatchetViolation,
    PackagingPlatformMissing,
    PackagingWasmMountInvalid,
    PackagingSha256Invalid,
    PackagingManifestInvalid,
    PackagingArtifactMissing,
    SbomAuditFailed,
    SbomDigestMismatch,
    SbomIncomplete,
    CommercialVoiceLeak,
    VoiceFallbackInvalid,
    NarratorLockBroken,
}

/// Single deterministic blocking finding recorded in [`ReleaseDecision::Blocked`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseBlocker {
    /// Typed blocker classification.
    pub kind: ReleaseBlockerKind,
    /// Domain producing the blocker (`"monotonic_counts"`, `"formal_proofs"`, `"corpus"`, `"packaging"`, `"voice_licensing"`).
    pub domain: String,
    /// Stable rule or check identifier.
    pub id: String,
    /// Human-readable diagnostic.
    pub detail: String,
}

/// Fail-closed release readiness decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ReleaseDecision {
    /// Every monotonic floor, proof ratchet, corpus check, bundle hash, SBOM, and voice gate passed.
    Approved,
    /// One or more fail-closed blockers prevented release approval.
    Blocked {
        /// Canonically sorted blocking findings (non-empty).
        blockers: Vec<ReleaseBlocker>,
    },
}

impl ReleaseDecision {
    /// Returns `true` iff the decision is [`ReleaseDecision::Approved`].
    #[must_use]
    pub const fn is_approved(&self) -> bool {
        matches!(self, Self::Approved)
    }

    /// Returns the slice of blockers (empty when approved).
    #[must_use]
    pub fn blockers(&self) -> &[ReleaseBlocker] {
        match self {
            Self::Approved => &[],
            Self::Blocked { blockers } => blockers,
        }
    }
}

/// Concise pass/fail summary for one release-gate domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainGateSummary {
    /// Domain identifier.
    pub domain: String,
    /// `true` iff this domain produced zero blockers.
    pub passed: bool,
    /// Number of blockers attributed to this domain.
    pub blocker_count: usize,
    /// Concise domain status summary.
    pub summary: String,
}

/// Complete input bundle evaluated by [`evaluate_release_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseGateInput {
    /// Release semantic version token.
    pub release_version: String,
    /// Configurable monotonic floor thresholds.
    pub thresholds: ReleaseGateThresholds,
    /// Measured pillar, MCP tool, and CI gate counts.
    pub monotonic_counts: MonotonicCountsSnapshot,
    /// Measured Formal Proof Ratchet VI counts and escape count.
    pub formal_proofs: FormalProofRatchetSnapshot,
    /// Measured 28,000-card catalog scale, Commander set cover, and pairwise `t=2` metrics.
    pub corpus: CorpusGateSnapshot,
    /// 4-platform packaging manifests, SHA-256 vectors, and SBOM components.
    pub packaging: PackagingGateInput,
    /// Target voice distribution profile (`Commercial` default).
    pub voice_mode: VoiceDistributionMode,
    /// Cast voice manifest records audited under `voice_mode`.
    pub voice_cast: Vec<VoiceAssetRecord>,
}

/// Canonical unsigned payload sealed by [`ScorecardSignature`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ScorecardDigestPayload<'a> {
    schema_version: u32,
    release_version: &'a str,
    decision: &'a ReleaseDecision,
    domains: &'a [DomainGateSummary],
    thresholds: &'a ReleaseGateThresholds,
    monotonic_counts: &'a MonotonicCountsSnapshot,
    formal_proofs: &'a FormalProofRatchetSnapshot,
    corpus: &'a CorpusGateSnapshot,
    packaging_report: &'a PackagingGateReport,
    voice_report: &'a VoiceLicensingGateReport,
}

/// Deterministic, signed end-to-end release readiness scorecard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseScorecard {
    /// Scorecard schema version.
    pub schema_version: u32,
    /// Release version evaluated.
    pub release_version: String,
    /// Fail-closed release decision (`Approved` or `Blocked { blockers }`).
    pub decision: ReleaseDecision,
    /// Per-domain pass/fail summaries in deterministic order.
    pub domains: Vec<DomainGateSummary>,
    /// Thresholds applied during evaluation.
    pub thresholds: ReleaseGateThresholds,
    /// Measured pillar/MCP/CI-gate snapshot.
    pub monotonic_counts: MonotonicCountsSnapshot,
    /// Measured Formal Proof Ratchet VI snapshot.
    pub formal_proofs: FormalProofRatchetSnapshot,
    /// Measured 28,000-card corpus & pairwise `t=2` snapshot.
    pub corpus: CorpusGateSnapshot,
    /// Full 4-platform packaging, SHA-256, and CycloneDX 1.5 SBOM report.
    pub packaging_report: PackagingGateReport,
    /// Full voice licensing gate report.
    pub voice_report: VoiceLicensingGateReport,
    /// Deterministic dual-hash signature (`fnv1a64` + `sha256`).
    pub signature: ScorecardSignature,
}

impl ReleaseScorecard {
    /// Recomputes the canonical payload digest and verifies the attached [`ScorecardSignature`].
    #[must_use]
    pub fn verify_digest(&self) -> bool {
        let payload = ScorecardDigestPayload {
            schema_version: self.schema_version,
            release_version: &self.release_version,
            decision: &self.decision,
            domains: &self.domains,
            thresholds: &self.thresholds,
            monotonic_counts: &self.monotonic_counts,
            formal_proofs: &self.formal_proofs,
            corpus: &self.corpus,
            packaging_report: &self.packaging_report,
            voice_report: &self.voice_report,
        };
        let Ok(bytes) = serde_json::to_vec(&payload) else {
            return false;
        };
        let expected = compute_scorecard_signature(&self.release_version, &bytes);
        self.signature == expected
    }

    /// Serializes this scorecard as canonical pretty-printed JSON.
    pub fn to_json_pretty(&self) -> Result<String, ReleaseGateError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Converts an approved scorecard to `Ok(self)` or a blocked scorecard to [`ReleaseGateError::Blocked`].
    pub fn require_approved(self) -> Result<Self, ReleaseGateError> {
        match &self.decision {
            ReleaseDecision::Approved => Ok(self),
            ReleaseDecision::Blocked { blockers } => {
                let summary = blockers
                    .iter()
                    .map(|b| format!("{}:{}", b.domain, b.id))
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(ReleaseGateError::Blocked {
                    count: blockers.len(),
                    summary,
                })
            }
        }
    }
}

fn check_monotonic_counts(
    thresholds: &ReleaseGateThresholds,
    counts: &MonotonicCountsSnapshot,
    blockers: &mut Vec<ReleaseBlocker>,
) -> DomainGateSummary {
    let start = blockers.len();
    if counts.pillars < thresholds.min_pillars {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::PillarCountRegression,
            domain: "monotonic_counts".to_owned(),
            id: "pillars_floor".to_owned(),
            detail: format!(
                "pillars {} regressed below floor {}",
                counts.pillars, thresholds.min_pillars
            ),
        });
    }
    if counts.mcp_tools < thresholds.min_mcp_tools {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::McpToolCountRegression,
            domain: "monotonic_counts".to_owned(),
            id: "mcp_tools_floor".to_owned(),
            detail: format!(
                "mcp_tools {} regressed below floor {}",
                counts.mcp_tools, thresholds.min_mcp_tools
            ),
        });
    }
    if counts.ci_gates < thresholds.min_ci_gates {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::CiGateCountRegression,
            domain: "monotonic_counts".to_owned(),
            id: "ci_gates_floor".to_owned(),
            detail: format!(
                "ci_gates {} regressed below floor {}",
                counts.ci_gates, thresholds.min_ci_gates
            ),
        });
    }
    let count = blockers.len() - start;
    DomainGateSummary {
        domain: "monotonic_counts".to_owned(),
        passed: count == 0,
        blocker_count: count,
        summary: format!(
            "pillars={}/{} tools={}/{} gates={}/{}",
            counts.pillars,
            thresholds.min_pillars,
            counts.mcp_tools,
            thresholds.min_mcp_tools,
            counts.ci_gates,
            thresholds.min_ci_gates
        ),
    }
}

fn check_formal_proofs(
    thresholds: &ReleaseGateThresholds,
    proofs: &FormalProofRatchetSnapshot,
    blockers: &mut Vec<ReleaseBlocker>,
) -> DomainGateSummary {
    let start = blockers.len();
    let checks = [
        (
            "kani_floor",
            proofs.kani_harnesses,
            thresholds.min_kani_harnesses,
            "kani_harnesses",
        ),
        (
            "verus_floor",
            proofs.verus_proof_fns,
            thresholds.min_verus_proof_fns,
            "verus_proof_fns",
        ),
        (
            "lean_floor",
            proofs.lean_theorems,
            thresholds.min_lean_theorems,
            "lean_theorems",
        ),
        (
            "loom_floor",
            proofs.loom_models,
            thresholds.min_loom_models,
            "loom_models",
        ),
    ];
    for (id, actual, floor, label) in checks {
        if actual < floor {
            blockers.push(ReleaseBlocker {
                kind: ReleaseBlockerKind::FormalProofFloorRegression,
                domain: "formal_proofs".to_owned(),
                id: id.to_owned(),
                detail: format!("{label} {actual} regressed below ratchet floor {floor}"),
            });
        }
    }
    if proofs.escapes > thresholds.max_proof_escapes {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::FormalProofEscape,
            domain: "formal_proofs".to_owned(),
            id: "zero_proof_escapes".to_owned(),
            detail: format!(
                "formal proof escapes {} exceeded cap {}",
                proofs.escapes, thresholds.max_proof_escapes
            ),
        });
    }
    let count = blockers.len() - start;
    DomainGateSummary {
        domain: "formal_proofs".to_owned(),
        passed: count == 0,
        blocker_count: count,
        summary: format!(
            "kani={}/{} verus={}/{} lean={}/{} loom={}/{} escapes={}",
            proofs.kani_harnesses,
            thresholds.min_kani_harnesses,
            proofs.verus_proof_fns,
            thresholds.min_verus_proof_fns,
            proofs.lean_theorems,
            thresholds.min_lean_theorems,
            proofs.loom_models,
            thresholds.min_loom_models,
            proofs.escapes
        ),
    }
}

fn check_corpus(
    thresholds: &ReleaseGateThresholds,
    corpus: &CorpusGateSnapshot,
    blockers: &mut Vec<ReleaseBlocker>,
) -> DomainGateSummary {
    let start = blockers.len();

    if corpus.total_catalog_cards_audited < thresholds.min_catalog_cards_audited
        || corpus.total_unique_cards_covered < thresholds.min_unique_cards_covered
        || corpus.unique_coverage_bps < thresholds.min_unique_coverage_bps
        || corpus.unique_coverage_bps > BPS_SCALE
    {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::CorpusCoverageGap,
            domain: "corpus".to_owned(),
            id: "unique_28k_coverage".to_owned(),
            detail: format!(
                "catalog={}/{} unique={}/{} unique_bps={}/{}",
                corpus.total_catalog_cards_audited,
                thresholds.min_catalog_cards_audited,
                corpus.total_unique_cards_covered,
                thresholds.min_unique_cards_covered,
                corpus.unique_coverage_bps,
                thresholds.min_unique_coverage_bps
            ),
        });
    }

    if corpus.pairwise_pairs_covered < thresholds.min_pairwise_pairs_covered
        || corpus.pairwise_coverage_bps < thresholds.min_pairwise_coverage_bps
        || corpus.pairwise_coverage_bps > BPS_SCALE
        || corpus.permutation_pass_bps < thresholds.min_permutation_pass_bps
        || corpus.permutation_pass_bps > BPS_SCALE
    {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::CorpusPairwiseGap,
            domain: "corpus".to_owned(),
            id: "pairwise_t2_and_permutation".to_owned(),
            detail: format!(
                "pairwise_pairs={}/{} pairwise_bps={}/{} permutation_bps={}/{}",
                corpus.pairwise_pairs_covered,
                thresholds.min_pairwise_pairs_covered,
                corpus.pairwise_coverage_bps,
                thresholds.min_pairwise_coverage_bps,
                corpus.permutation_pass_bps,
                thresholds.min_permutation_pass_bps
            ),
        });
    }

    if corpus.uncovered_outliers > thresholds.max_uncovered_outliers {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::CorpusOutlierDetected,
            domain: "corpus".to_owned(),
            id: "uncovered_outliers".to_owned(),
            detail: format!(
                "uncovered_outliers {} exceeded cap {}",
                corpus.uncovered_outliers, thresholds.max_uncovered_outliers
            ),
        });
    }

    let legality_total = corpus
        .singleton_violations
        .saturating_add(corpus.color_identity_violations)
        .saturating_add(corpus.deck_size_violations)
        .saturating_add(corpus.pod_seat_violations);
    if legality_total > 0 {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::CorpusLegalityViolation,
            domain: "corpus".to_owned(),
            id: "commander_legality".to_owned(),
            detail: format!(
                "legality violations: singleton={} color_identity={} deck_size={} pod_seat={}",
                corpus.singleton_violations,
                corpus.color_identity_violations,
                corpus.deck_size_violations,
                corpus.pod_seat_violations
            ),
        });
    }

    let catalog_ratchet = load_committed_ratchet().unwrap_or(CatalogRatchet {
        schema_version: 1,
        total_cards_audited: thresholds.min_catalog_cards_audited,
        layouts_covered: thresholds.min_layouts_covered,
        families_covered: thresholds.min_families_covered,
        min_clean_parse_bps: thresholds.min_catalog_clean_parse_bps,
        min_synthesized_bps: thresholds.min_catalog_synthesized_bps,
        outlier_worklist_cap: thresholds.max_catalog_outlier_groups,
    });
    let catalog_check = evaluate_ratchet(
        &catalog_ratchet,
        &RatchetMetrics {
            total_cards_audited: corpus.total_catalog_cards_audited,
            layouts_covered: corpus.layouts_covered,
            families_covered: corpus.families_covered,
            clean_parse_bps: corpus.catalog_clean_parse_bps,
            synthesized_bps: corpus.catalog_synthesized_bps,
            outlier_worklist_groups: corpus.catalog_outlier_groups,
        },
    );
    if !catalog_check.passed
        || corpus.catalog_clean_parse_bps > BPS_SCALE
        || corpus.catalog_synthesized_bps > BPS_SCALE
    {
        let mut detail = catalog_check.violations.join("; ");
        if corpus.catalog_clean_parse_bps > BPS_SCALE {
            if !detail.is_empty() {
                detail.push_str("; ");
            }
            detail.push_str(&format!(
                "catalog_clean_parse_bps {} exceeded {BPS_SCALE}",
                corpus.catalog_clean_parse_bps
            ));
        }
        if corpus.catalog_synthesized_bps > BPS_SCALE {
            if !detail.is_empty() {
                detail.push_str("; ");
            }
            detail.push_str(&format!(
                "catalog_synthesized_bps {} exceeded {BPS_SCALE}",
                corpus.catalog_synthesized_bps
            ));
        }
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::CorpusRatchetViolation,
            domain: "corpus".to_owned(),
            id: "catalog_scale_ratchet".to_owned(),
            detail,
        });
    }

    let commander_ratchet = load_committed_commander_ratchet().unwrap_or(CommanderCorpusRatchet {
        schema_version: 1,
        total_unique_cards_covered: thresholds.min_unique_cards_covered,
        pods_generated: thresholds.min_commander_pods,
        pairwise_pairs_covered: thresholds.min_pairwise_pairs_covered,
        layouts_covered: thresholds.min_layouts_covered,
        families_covered: thresholds.min_families_covered,
        min_unique_coverage_bps: thresholds.min_unique_coverage_bps,
        min_pairwise_coverage_bps: thresholds.min_pairwise_coverage_bps,
        max_uncovered_outliers: thresholds.max_uncovered_outliers,
    });
    let commander_check = evaluate_commander_ratchet(
        &commander_ratchet,
        &CommanderRatchetMetrics {
            total_unique_cards_covered: corpus.total_unique_cards_covered,
            pods_generated: corpus.pods_generated,
            pairwise_pairs_covered: corpus.pairwise_pairs_covered,
            layouts_covered: corpus.layouts_covered,
            families_covered: corpus.families_covered,
            unique_coverage_bps: corpus.unique_coverage_bps,
            pairwise_coverage_bps: corpus.pairwise_coverage_bps,
            uncovered_outliers: corpus.uncovered_outliers,
        },
    );
    if !commander_check.passed {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::CorpusRatchetViolation,
            domain: "corpus".to_owned(),
            id: "commander_corpus_ratchet".to_owned(),
            detail: commander_check.violations.join("; "),
        });
    }

    let count = blockers.len() - start;
    DomainGateSummary {
        domain: "corpus".to_owned(),
        passed: count == 0,
        blocker_count: count,
        summary: format!(
            "cards={}/{} unique_bps={} pairwise_bps={} permutation_bps={} outliers={}",
            corpus.total_unique_cards_covered,
            thresholds.min_unique_cards_covered,
            corpus.unique_coverage_bps,
            corpus.pairwise_coverage_bps,
            corpus.permutation_pass_bps,
            corpus.uncovered_outliers
        ),
    }
}

fn map_packaging_findings(
    report: &PackagingGateReport,
    blockers: &mut Vec<ReleaseBlocker>,
) -> usize {
    let start = blockers.len();
    for finding in &report.findings {
        let kind = match finding.kind {
            PackagingFindingKind::PlatformMissing => ReleaseBlockerKind::PackagingPlatformMissing,
            PackagingFindingKind::WasmMountInvalid => ReleaseBlockerKind::PackagingWasmMountInvalid,
            PackagingFindingKind::Sha256Invalid => ReleaseBlockerKind::PackagingSha256Invalid,
            PackagingFindingKind::ManifestInvalid => ReleaseBlockerKind::PackagingManifestInvalid,
            PackagingFindingKind::ArtifactMissing => ReleaseBlockerKind::PackagingArtifactMissing,
            PackagingFindingKind::SbomAuditFailed => ReleaseBlockerKind::SbomAuditFailed,
            PackagingFindingKind::SbomDigestMismatch => ReleaseBlockerKind::SbomDigestMismatch,
            PackagingFindingKind::SbomIncomplete => ReleaseBlockerKind::SbomIncomplete,
        };
        blockers.push(ReleaseBlocker {
            kind,
            domain: "packaging".to_owned(),
            id: finding.scope.clone(),
            detail: finding.detail.clone(),
        });
    }
    blockers.len() - start
}

fn map_voice_findings(
    report: &VoiceLicensingGateReport,
    blockers: &mut Vec<ReleaseBlocker>,
) -> usize {
    let start = blockers.len();
    for finding in &report.findings {
        let kind = match finding.kind {
            VoiceFindingKind::CommercialVoiceLeak => ReleaseBlockerKind::CommercialVoiceLeak,
            VoiceFindingKind::VoiceFallbackInvalid => ReleaseBlockerKind::VoiceFallbackInvalid,
            VoiceFindingKind::NarratorLockBroken => ReleaseBlockerKind::NarratorLockBroken,
        };
        blockers.push(ReleaseBlocker {
            kind,
            domain: "voice_licensing".to_owned(),
            id: finding.speaker_id.clone(),
            detail: finding.detail.clone(),
        });
    }
    blockers.len() - start
}

/// Evaluates all G50 release readiness gates fail-closed without short-circuiting.
#[must_use]
pub fn evaluate_release_gate(input: &ReleaseGateInput) -> ReleaseScorecard {
    let mut blockers = Vec::new();

    if let Err(err) = validate_version(&input.release_version) {
        blockers.push(ReleaseBlocker {
            kind: ReleaseBlockerKind::InvalidReleaseVersion,
            domain: "release".to_owned(),
            id: "version_token".to_owned(),
            detail: err.to_string(),
        });
    }

    let counts_summary =
        check_monotonic_counts(&input.thresholds, &input.monotonic_counts, &mut blockers);
    let proofs_summary =
        check_formal_proofs(&input.thresholds, &input.formal_proofs, &mut blockers);
    let corpus_summary = check_corpus(&input.thresholds, &input.corpus, &mut blockers);

    let packaging_report =
        evaluate_packaging_gate(&input.packaging, input.thresholds.min_sbom_components);
    let pkg_blockers = map_packaging_findings(&packaging_report, &mut blockers);
    let packaging_summary = DomainGateSummary {
        domain: "packaging".to_owned(),
        passed: pkg_blockers == 0,
        blocker_count: pkg_blockers,
        summary: format!(
            "platforms={}/4 sbom_components={} spec={} nist_sha256={}",
            packaging_report.verified_platform_count,
            packaging_report.sbom_component_count,
            packaging_report.sbom_spec_version,
            packaging_report.nist_sha256_vectors_ok
        ),
    };

    let voice_report = evaluate_voice_licensing_gate(input.voice_mode, &input.voice_cast);
    let voice_blockers = map_voice_findings(&voice_report, &mut blockers);
    let voice_summary = DomainGateSummary {
        domain: "voice_licensing".to_owned(),
        passed: voice_blockers == 0,
        blocker_count: voice_blockers,
        summary: format!(
            "mode={:?} cloned_shipped={} excluded={} narrator_lock={}",
            voice_report.mode,
            voice_report.cloned_shipped_in_bundle_count,
            voice_report.cloned_excluded_count,
            voice_report.narrator_lock_ok
        ),
    };

    blockers.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.domain.cmp(&b.domain))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.detail.cmp(&b.detail))
    });

    let decision = if blockers.is_empty() {
        ReleaseDecision::Approved
    } else {
        ReleaseDecision::Blocked { blockers }
    };

    let domains = vec![
        counts_summary,
        proofs_summary,
        corpus_summary,
        packaging_summary,
        voice_summary,
    ];

    let payload = ScorecardDigestPayload {
        schema_version: SCORECARD_SCHEMA_VERSION,
        release_version: &input.release_version,
        decision: &decision,
        domains: &domains,
        thresholds: &input.thresholds,
        monotonic_counts: &input.monotonic_counts,
        formal_proofs: &input.formal_proofs,
        corpus: &input.corpus,
        packaging_report: &packaging_report,
        voice_report: &voice_report,
    };
    let canonical_bytes = serde_json::to_vec(&payload).unwrap_or_default();
    let signature = compute_scorecard_signature(&input.release_version, &canonical_bytes);

    ReleaseScorecard {
        schema_version: SCORECARD_SCHEMA_VERSION,
        release_version: input.release_version.clone(),
        decision,
        domains,
        thresholds: input.thresholds.clone(),
        monotonic_counts: input.monotonic_counts,
        formal_proofs: input.formal_proofs,
        corpus: input.corpus,
        packaging_report,
        voice_report,
        signature,
    }
}

/// Builds the canonical approved G50 baseline [`ReleaseGateInput`].
#[must_use]
pub fn canonical_release_gate_input() -> ReleaseGateInput {
    ReleaseGateInput {
        release_version: SHOWCASE_RELEASE_VERSION.to_owned(),
        thresholds: ReleaseGateThresholds::default(),
        monotonic_counts: MonotonicCountsSnapshot::default(),
        formal_proofs: FormalProofRatchetSnapshot::default(),
        corpus: CorpusGateSnapshot::default(),
        packaging: canonical_packaging_input(),
        voice_mode: VoiceDistributionMode::Commercial,
        voice_cast: canonical_voice_cast_baseline(),
    }
}

/// Runs the deterministic G50 end-to-end release readiness gate showcase.
#[must_use]
pub fn run_live_release_gate_showcase() -> ReleaseScorecard {
    let input = canonical_release_gate_input();
    evaluate_release_gate(&input)
}

/// Runs [`run_live_release_gate_showcase`] and returns canonical pretty-printed JSON.
#[must_use]
pub fn run_live_release_gate_showcase_json() -> String {
    let scorecard = run_live_release_gate_showcase();
    scorecard.to_json_pretty().unwrap_or_else(|err| {
        format!(
            "{{\"error\":\"serialization failed: {err}\",\"decision\":{{\"status\":\"blocked\"}}}}"
        )
    })
}
