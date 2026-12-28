#![forbid(unsafe_code)]

//! Pure-Rust offline multi-format Commander and tournament decklist corpus
//! coverage harness.
//!
//! Exercises curated offline decklist fixtures spanning Commander (10 distinct
//! archetypes), Standard, Modern, and Pauper across standard text interchange
//! formats through `ef-decklist-import`, `ef-mtg-deckbuilder` Rule-0 diagnostics,
//! and `ef-format-ruleset-engine`. Also runs deterministic 4-player pod seat
//! rotations and pairwise format matchups across visibility and banlist policy
//! combinations.

pub mod corpus;
pub mod coverage;
pub mod coverage_and_permutation_gate;
pub mod cr_corner_cases;
pub mod permutations;
pub mod runner;

pub use corpus::{
    BanlistPolicyTemplate, CommanderArchetype, CorpusFixture, CorpusFormat, NegativeExpectation,
    Rule0ConfigTemplate, builtin_corpus_fixtures, corpus_card_catalog,
};
pub use coverage::{CoverageMatrix, MechanicBucket, fnv1a_64, sha256_hex};
pub use coverage_and_permutation_gate::{
    CorpusGateReport, CoverageGateError, CoverageGatePolicy, FOUR_SEAT_MASK, FULL_COVERAGE_BPS,
    PermutationParityReport, RuleFamily, RuleFamilyCoverageReport,
    canonical_four_seat_permutations, compute_coverage_bps, evaluate_coverage_gate,
    is_valid_four_seat_bijection, run_corpus_coverage_and_permutation_gate,
    tally_rule_family_coverage, verify_four_seat_permutation_parity,
};
pub use cr_corner_cases::{
    ApnapTrigger, CombatKeywords, CombatOutcome, CombatScenario, CommanderPairingKind,
    CommanderZoneAction, CommanderZoneState, CrCornerCaseError, CrCornerCaseReport, CrLayer,
    LayerEffect, LayerEffectOp, LayerObjectState, ReplacementEffect, ReplacementOp,
    ReplacementOutcome, apply_replacement_order, evaluate_commander_tax_sequence,
    evaluate_layer_chain, order_apnap_stack, resolve_combat_math, run_cr_corner_case_corpus,
};
pub use permutations::{
    BanlistPolicyKind, MatchupPermutationResult, PermutationMatrix, PodRotationResult,
    RedactedDeckView,
};
pub use runner::{
    CorpusError, CorpusVerificationReport, FixtureSummary, FixtureVerificationResult,
    build_coverage_matrix, list_fixture_summaries, run_permutation_matrix, run_verification,
};
