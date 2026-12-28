// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Pure-Rust Git-LFS SHA-256 content-addressed art replacement manifest crate.
//!
//! Provides:
//! - FIPS 180-4 SHA-256 hashing and canonical lowercase hex validation.
//! - Git-LFS v1 pointer formatting, strict parsing, and tamper verification.
//! - Deterministic content-addressed manifest validation, deduplication, and
//!   `.gitattributes` LFS track rule generation.
//! - `Dev` (allow with itemized replacement queue) vs `Commercial`
//!   (fail-closed on unswapped placeholders/clones or missing narrator fallback
//!   UUID `00613a3b-6460-4b4c-81df-13b06418310e`) distribution gate evaluation.
//! - Transport-agnostic JSON-RPC 2.0 MCP server over shared `serde` DTOs.

pub mod gate;
pub mod manifest;
pub mod manifest_schema_and_slot_bounds;
pub mod mcp;

pub use gate::{
    DistributionGateReport, DistributionProfile, GateBlocker, GateEntryDecision, ReplacementAction,
    evaluate_distribution_gate,
};
pub use manifest::{
    AssetSlotKind, DuplicateDigestGroup, GIT_LFS_POINTER_VERSION, GitAttributesReport,
    LFS_MANIFEST_SCHEMA_VERSION, LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID, LfsAssetEntry,
    LfsManifestV1, LfsPointer, LicenseTier, ManifestError, ManifestStats, ValidationIssue,
    ValidationReport, format_lfs_pointer, generate_gitattributes_for_kinds, is_valid_sha256_hex,
    parse_lfs_pointer, sha256_bytes, sha256_hex,
};
pub use manifest_schema_and_slot_bounds::{
    CURRENT_MANIFEST_SCHEMA_VERSION, DEFAULT_MANIFEST_BYTE_BUDGET, DEFAULT_MANIFEST_SLOT_CAP,
    MAX_MANIFEST_SLOT_CAP, MIN_MANIFEST_SCHEMA_VERSION, MIN_MANIFEST_SLOT_CAP, ManifestBoundError,
    ManifestBoundSpec, ManifestBoundSummary, ManifestSlotEntry,
    checked_accumulate_manifest_bytes_pure, clamp_manifest_slot_cap_pure,
    is_supported_manifest_schema_version_pure, is_valid_slot_id_pure,
    validate_manifest_slot_bounds, validate_schema_version_pure,
};
pub use mcp::{
    DistributionGateRequest, FormatPointerRequest, FormatPointerResponse, JSONRPC_INVALID_PARAMS,
    JSONRPC_INVALID_REQUEST, JSONRPC_METHOD_NOT_FOUND, JSONRPC_PARSE_ERROR, MCP_PROTOCOL_VERSION,
    ManifestStatsRequest, ManifestValidateRequest, McpToolDescriptor, handle_json_line,
    mcp_tool_descriptors, serve_mcp,
};
