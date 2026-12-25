//! Offline MTG set importer, automated rule synthesis, swarm worklist planner, Rust codegen,
//! and Git-LFS binary asset directory auditor.

pub mod codegen;
pub mod error;
pub mod formats;
mod hash;
pub mod lfs_pack;
pub mod swarm_assist;
pub mod synthesizer;

pub use codegen::{GeneratedRustBundle, generate_rust_set_module};
pub use error::ImporterError;
pub use formats::{
    ImportFormat, NormalizedSetImport, RawImportCard, RawImportFace, parse_auto_detect,
    parse_set_import,
};
pub use lfs_pack::{
    LfsAssetEntry, LfsAuditReport, LfsRule, audit_lfs_directory, audit_lfs_directory_with_prefix,
    canonical_gitattributes, format_lfs_pointer, is_path_lfs_tracked, parse_gitattributes,
    sha256_hex,
};
pub use swarm_assist::{
    SwarmLaneAssignment, SwarmRuleTask, SwarmTaskPriority, SwarmWorklist, build_swarm_worklist,
};
pub use synthesizer::{
    CrRuleExcerpt, SetImportReport, SynthesisTier, SynthesizedCardRule, UnresolvedClause,
    synthesize_set_rules,
};
