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
pub mod permutations;
pub mod runner;

pub use corpus::{
    BanlistPolicyTemplate, CommanderArchetype, CorpusFixture, CorpusFormat, NegativeExpectation,
    Rule0ConfigTemplate, builtin_corpus_fixtures, corpus_card_catalog,
};
pub use coverage::{CoverageMatrix, MechanicBucket, fnv1a_64, sha256_hex};
pub use permutations::{
    BanlistPolicyKind, MatchupPermutationResult, PermutationMatrix, PodRotationResult,
    RedactedDeckView,
};
pub use runner::{
    CorpusError, CorpusVerificationReport, FixtureSummary, FixtureVerificationResult,
    build_coverage_matrix, list_fixture_summaries, run_permutation_matrix, run_verification,
};
