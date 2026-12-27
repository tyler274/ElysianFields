//! End-to-end release readiness orchestrator aggregating pillars, MCP tools, CI gates,
//! Formal Proof Ratchet VI, 28,000-card Commander corpus & pairwise `t=2` floors,
//! 4-platform packaging with FIPS 180-4 SHA-256 and CycloneDX 1.5 SPDX SBOM verification,
//! and fail-closed Commercial voice licensing enforcement.

#![forbid(unsafe_code)]

pub mod digest;
pub mod error;
pub mod gate;
pub mod packaging_gate;
pub mod release_gate_quorum_and_verdict_bounds;
pub mod thresholds;
pub mod voice_gate;

pub use digest::{
    FNV1A_64_OFFSET_BASIS, FNV1A_64_PRIME, SCORECARD_SIGNATURE_ALGORITHM, ScorecardSignature,
    compute_scorecard_signature, fnv1a_64, fnv1a_64_hex,
};
pub use error::ReleaseGateError;
pub use gate::{
    DomainGateSummary, ReleaseBlocker, ReleaseBlockerKind, ReleaseDecision, ReleaseGateInput,
    ReleaseScorecard, SCORECARD_SCHEMA_VERSION, SHOWCASE_RELEASE_VERSION,
    canonical_release_gate_input, evaluate_release_gate, run_live_release_gate_showcase,
    run_live_release_gate_showcase_json,
};
pub use packaging_gate::{
    CANONICAL_CHECKSUMS_BUNDLE_PATH, CANONICAL_SBOM_BUNDLE_PATH, PackagingFinding,
    PackagingFindingKind, PackagingGateInput, PackagingGateReport, PlatformGateStatus,
    canonical_packaging_input, canonical_sbom_components, evaluate_packaging_gate,
};
pub use release_gate_quorum_and_verdict_bounds::{
    GateOutcome, GateVerdict, RELEASE_GATE_BOUNDS_KANI_HARNESS_COUNT, ReleaseGateAccounting,
    ReleaseGateBoundsError, combine_quorum_with_verdict, downgrade_pure, evaluate_quorum_pure,
};
pub use thresholds::{
    CorpusGateSnapshot, DEFAULT_FULL_COVERAGE_BPS, DEFAULT_MAX_CORPUS_OUTLIERS,
    DEFAULT_MAX_PROOF_ESCAPES, DEFAULT_MIN_CI_GATES, DEFAULT_MIN_CORPUS_CARDS,
    DEFAULT_MIN_KANI_HARNESSES, DEFAULT_MIN_LEAN_THEOREMS, DEFAULT_MIN_LOOM_MODELS,
    DEFAULT_MIN_MCP_TOOLS, DEFAULT_MIN_PILLARS, DEFAULT_MIN_SBOM_COMPONENTS,
    DEFAULT_MIN_VERUS_PROOF_FNS, DEFAULT_REQUIRED_FAMILIES, DEFAULT_REQUIRED_LAYOUTS,
    FormalProofRatchetSnapshot, MonotonicCountsSnapshot, ReleaseGateThresholds,
};
pub use voice_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, CANONICAL_NARRATOR_NAME, CANONICAL_NARRATOR_SPEAKER_ID,
    VoiceAssetRecord, VoiceDistributionMode, VoiceFinding, VoiceFindingKind,
    VoiceLicensingGateReport, VoiceSourceKind, canonical_voice_cast_baseline,
    evaluate_voice_licensing_gate,
};
