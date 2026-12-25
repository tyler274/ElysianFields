//! Headless pure-Rust parser and query index for the official Magic: The Gathering
//! Comprehensive Rules.

mod error;
mod parser;
mod types;

pub use error::CrError;
pub use parser::ComprehensiveRules;
pub use types::{ExtendedRule, KeywordIndex, RuleEntry, RuleNumber, RuleSection};
