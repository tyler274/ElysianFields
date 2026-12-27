//! Headless pure-Rust parser and query index for the official Magic: The Gathering
//! Comprehensive Rules.

#![forbid(unsafe_code)]

pub mod cr_section_number_and_subrule_bounds;
mod error;
mod parser;
mod types;

pub use cr_section_number_and_subrule_bounds::{
    CR_BOUNDS_KANI_HARNESS_COUNT, CrBoundsError, MAX_CR_SECTION_NUMBER, MAX_CR_SUBRULE_ORDINAL,
    MIN_CR_SECTION_NUMBER, MIN_CR_SUBRULE_ORDINAL, canonical_rule_sort_key_pure,
    canonical_sort_key_for_rule, clamp_cr_section_pure, clamp_cr_subrule_pure,
    validate_cr_section_pure, validate_cr_subrule_pure, validate_rule_number_bounds_pure,
};
pub use error::CrError;
pub use parser::ComprehensiveRules;
pub use types::{ExtendedRule, KeywordIndex, RuleEntry, RuleNumber, RuleSection};
