//! Configurable monotonic floor thresholds and metric snapshots for G50 release gating.

use ef_commander_full_corpus::{BPS_SCALE, TOTAL_EXPECTED_PAIRS, load_committed_commander_ratchet};
use ef_mtg_catalog_scale::{CANONICAL_AUDIT_CARD_COUNT, load_committed_ratchet};
use serde::{Deserialize, Serialize};

/// Canonical G50 minimum architectural pillar count.
pub const DEFAULT_MIN_PILLARS: usize = 39;

/// Canonical G50 minimum registered MCP tool count.
pub const DEFAULT_MIN_MCP_TOOLS: usize = 158;

/// Canonical G50 minimum CI gate count.
pub const DEFAULT_MIN_CI_GATES: usize = 137;

/// Canonical Formal Proof Ratchet VI minimum Kani harness count.
pub const DEFAULT_MIN_KANI_HARNESSES: usize = 38;

/// Canonical Formal Proof Ratchet VI minimum Verus `proof fn` count.
pub const DEFAULT_MIN_VERUS_PROOF_FNS: usize = 76;

/// Canonical Formal Proof Ratchet VI minimum Lean 4 `theorem` count.
pub const DEFAULT_MIN_LEAN_THEOREMS: usize = 123;

/// Canonical Formal Proof Ratchet VI minimum Loom concurrency model count.
pub const DEFAULT_MIN_LOOM_MODELS: usize = 15;

/// Canonical maximum allowed proof escapes (`0`).
pub const DEFAULT_MAX_PROOF_ESCAPES: usize = 0;

/// Canonical minimum audited catalog and unique Commander corpus card count.
pub const DEFAULT_MIN_CORPUS_CARDS: usize = CANONICAL_AUDIT_CARD_COUNT;

/// Canonical required distinct official MTG layouts.
pub const DEFAULT_REQUIRED_LAYOUTS: usize = 23;

/// Canonical required distinct card-factory mechanic families.
pub const DEFAULT_REQUIRED_FAMILIES: usize = 12;

/// Canonical full-coverage basis-point floor (`10_000` bps = `100.00%`).
pub const DEFAULT_FULL_COVERAGE_BPS: u32 = BPS_SCALE;

/// Canonical maximum allowed uncovered corpus outliers (`0`).
pub const DEFAULT_MAX_CORPUS_OUTLIERS: usize = 0;

/// Canonical minimum SBOM component count for release completeness.
pub const DEFAULT_MIN_SBOM_COMPONENTS: usize = 10;

/// Configurable monotonic release-readiness thresholds enforced fail-closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseGateThresholds {
    /// Minimum architectural pillars registered (`>= 39`).
    pub min_pillars: usize,
    /// Minimum MCP tools registered (`>= 158`).
    pub min_mcp_tools: usize,
    /// Minimum CI gates enforced (`>= 137`).
    pub min_ci_gates: usize,
    /// Minimum Kani proof harnesses (`>= 38`).
    pub min_kani_harnesses: usize,
    /// Minimum Verus `proof fn` proofs (`>= 76`).
    pub min_verus_proof_fns: usize,
    /// Minimum Lean 4 theorems (`>= 123`).
    pub min_lean_theorems: usize,
    /// Minimum Loom concurrency models (`>= 15`).
    pub min_loom_models: usize,
    /// Maximum allowed formal proof escapes (`0`).
    pub max_proof_escapes: usize,
    /// Minimum catalog cards audited (`>= 28_000`).
    pub min_catalog_cards_audited: usize,
    /// Minimum unique cards covered by the Commander set cover (`>= 28_000`).
    pub min_unique_cards_covered: usize,
    /// Minimum legal 4-player Commander pods generated.
    pub min_commander_pods: usize,
    /// Minimum pairwise `t=2` interaction pairs covered (`>= 364`).
    pub min_pairwise_pairs_covered: usize,
    /// Minimum distinct official MTG layouts covered (`23`).
    pub min_layouts_covered: usize,
    /// Minimum distinct mechanic families covered (`12`).
    pub min_families_covered: usize,
    /// Minimum unique card coverage in basis points (`10_000`).
    pub min_unique_coverage_bps: u32,
    /// Minimum pairwise `t=2` coverage in basis points (`10_000`).
    pub min_pairwise_coverage_bps: u32,
    /// Minimum permutation parity pass rate in basis points (`10_000`).
    pub min_permutation_pass_bps: u32,
    /// Minimum catalog clean-parse ratio in basis points (from committed ratchet).
    pub min_catalog_clean_parse_bps: u32,
    /// Minimum catalog synthesis ratio in basis points (from committed ratchet).
    pub min_catalog_synthesized_bps: u32,
    /// Maximum catalog outlier worklist groups (from committed ratchet).
    pub max_catalog_outlier_groups: usize,
    /// Maximum allowed uncovered Commander corpus outliers (`0`).
    pub max_uncovered_outliers: usize,
    /// Minimum pinned SPDX-allowlisted components required in the release SBOM.
    pub min_sbom_components: usize,
}

impl Default for ReleaseGateThresholds {
    fn default() -> Self {
        let (min_clean_parse_bps, min_synthesized_bps, max_catalog_outlier_groups) =
            match load_committed_ratchet() {
                Ok(r) => (
                    r.min_clean_parse_bps,
                    r.min_synthesized_bps,
                    r.outlier_worklist_cap,
                ),
                Err(_) => (8_335, 8_663, 8),
            };
        let (min_commander_pods, min_pairwise_pairs_covered) =
            match load_committed_commander_ratchet() {
                Ok(r) => (r.pods_generated, r.pairwise_pairs_covered),
                Err(_) => (57, TOTAL_EXPECTED_PAIRS),
            };

        Self {
            min_pillars: DEFAULT_MIN_PILLARS,
            min_mcp_tools: DEFAULT_MIN_MCP_TOOLS,
            min_ci_gates: DEFAULT_MIN_CI_GATES,
            min_kani_harnesses: DEFAULT_MIN_KANI_HARNESSES,
            min_verus_proof_fns: DEFAULT_MIN_VERUS_PROOF_FNS,
            min_lean_theorems: DEFAULT_MIN_LEAN_THEOREMS,
            min_loom_models: DEFAULT_MIN_LOOM_MODELS,
            max_proof_escapes: DEFAULT_MAX_PROOF_ESCAPES,
            min_catalog_cards_audited: DEFAULT_MIN_CORPUS_CARDS,
            min_unique_cards_covered: DEFAULT_MIN_CORPUS_CARDS,
            min_commander_pods,
            min_pairwise_pairs_covered,
            min_layouts_covered: DEFAULT_REQUIRED_LAYOUTS,
            min_families_covered: DEFAULT_REQUIRED_FAMILIES,
            min_unique_coverage_bps: DEFAULT_FULL_COVERAGE_BPS,
            min_pairwise_coverage_bps: DEFAULT_FULL_COVERAGE_BPS,
            min_permutation_pass_bps: DEFAULT_FULL_COVERAGE_BPS,
            min_catalog_clean_parse_bps: min_clean_parse_bps,
            min_catalog_synthesized_bps: min_synthesized_bps,
            max_catalog_outlier_groups,
            max_uncovered_outliers: DEFAULT_MAX_CORPUS_OUTLIERS,
            min_sbom_components: DEFAULT_MIN_SBOM_COMPONENTS,
        }
    }
}

/// Measured ecosystem surface counts evaluated against monotonic floors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonotonicCountsSnapshot {
    /// Registered architectural pillars.
    pub pillars: usize,
    /// Registered MCP tools.
    pub mcp_tools: usize,
    /// Enforced CI gates.
    pub ci_gates: usize,
}

impl Default for MonotonicCountsSnapshot {
    fn default() -> Self {
        Self {
            pillars: DEFAULT_MIN_PILLARS,
            mcp_tools: DEFAULT_MIN_MCP_TOOLS,
            ci_gates: DEFAULT_MIN_CI_GATES,
        }
    }
}

/// Measured Formal Proof Ratchet VI metrics across Kani, Verus, Lean 4, and Loom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalProofRatchetSnapshot {
    /// Verified Kani bounded model-checking harnesses.
    pub kani_harnesses: usize,
    /// Verified Verus `proof fn` invariants.
    pub verus_proof_fns: usize,
    /// Verified Lean 4 theorems.
    pub lean_theorems: usize,
    /// Verified Loom concurrency models.
    pub loom_models: usize,
    /// Total formal proof escapes (`sorry`, `admit`, `assume`, `external_body`, `axiom`).
    pub escapes: usize,
}

impl Default for FormalProofRatchetSnapshot {
    fn default() -> Self {
        Self {
            kani_harnesses: DEFAULT_MIN_KANI_HARNESSES,
            verus_proof_fns: DEFAULT_MIN_VERUS_PROOF_FNS,
            lean_theorems: DEFAULT_MIN_LEAN_THEOREMS,
            loom_models: DEFAULT_MIN_LOOM_MODELS,
            escapes: DEFAULT_MAX_PROOF_ESCAPES,
        }
    }
}

/// Measured 28,000-card catalog scale, Commander set cover, and pairwise `t=2` metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusGateSnapshot {
    /// Total MTG catalog cards audited.
    pub total_catalog_cards_audited: usize,
    /// Unique catalog cards covered inside legal 4-player Commander pods.
    pub total_unique_cards_covered: usize,
    /// Total legal 4-player Commander pods generated.
    pub pods_generated: usize,
    /// Distinct pairwise `t=2` interaction pairs covered.
    pub pairwise_pairs_covered: usize,
    /// Distinct official MTG layouts covered (`23`).
    pub layouts_covered: usize,
    /// Distinct mechanic families covered (`12`).
    pub families_covered: usize,
    /// Catalog clean-parse ratio in basis points (`0..=10_000`).
    pub catalog_clean_parse_bps: u32,
    /// Catalog synthesized ratio in basis points (`0..=10_000`).
    pub catalog_synthesized_bps: u32,
    /// Catalog prioritized outlier worklist group count.
    pub catalog_outlier_groups: usize,
    /// Commander unique card coverage ratio in basis points (`0..=10_000`).
    pub unique_coverage_bps: u32,
    /// Commander pairwise `t=2` coverage ratio in basis points (`0..=10_000`).
    pub pairwise_coverage_bps: u32,
    /// Permutation parity pass ratio in basis points (`0..=10_000`).
    pub permutation_pass_bps: u32,
    /// Uncovered card outlier diagnostics emitted (`0` required).
    pub uncovered_outliers: usize,
    /// Commander singleton legality violations (`0` required).
    pub singleton_violations: usize,
    /// Commander color-identity legality violations (`0` required).
    pub color_identity_violations: usize,
    /// Commander deck-size legality violations (`0` required).
    pub deck_size_violations: usize,
    /// Commander pod-seat legality violations (`0` required).
    pub pod_seat_violations: usize,
}

impl Default for CorpusGateSnapshot {
    fn default() -> Self {
        let thresholds = ReleaseGateThresholds::default();
        Self {
            total_catalog_cards_audited: thresholds.min_catalog_cards_audited,
            total_unique_cards_covered: thresholds.min_unique_cards_covered,
            pods_generated: thresholds.min_commander_pods,
            pairwise_pairs_covered: thresholds.min_pairwise_pairs_covered,
            layouts_covered: thresholds.min_layouts_covered,
            families_covered: thresholds.min_families_covered,
            catalog_clean_parse_bps: thresholds.min_catalog_clean_parse_bps,
            catalog_synthesized_bps: thresholds.min_catalog_synthesized_bps,
            catalog_outlier_groups: thresholds.max_catalog_outlier_groups,
            unique_coverage_bps: BPS_SCALE,
            pairwise_coverage_bps: BPS_SCALE,
            permutation_pass_bps: BPS_SCALE,
            uncovered_outliers: 0,
            singleton_violations: 0,
            color_identity_violations: 0,
            deck_size_violations: 0,
            pod_seat_violations: 0,
        }
    }
}
