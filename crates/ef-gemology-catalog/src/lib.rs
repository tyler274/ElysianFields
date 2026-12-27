#![forbid(unsafe_code)]
//! Offline Gemology Project catalog, analysis, OBJ export, angle optimization,
//! orthographic PMX bust-to-intaglio relief projection, and stdio JSON-RPC 2.0
//! MCP server.

pub mod catalog;
pub mod intaglio_proj;
pub mod mcp;
pub mod permanence_and_bounds;

pub use catalog::{
    AnalyzeReport, CATALOG_SCHEMA_VERSION, CatalogError, CatalogManifest, CatalogRecord,
    DesignFormat, DirectoryIngestReport, IngestMetadata, InspectReport, ObjExportReport,
    OpticalSummary, OptimizeReport, analyze_cut, build_reference_catalog, export_cut_obj,
    inspect_cut, optimize_cut, parse_design_bytes, resolve_mineral, to_ascii_display,
};
pub use intaglio_proj::{
    IntaglioPreviewSummary, IntaglioProjError, IntaglioProjectionAxis, IntaglioProjectionConfig,
    IntaglioProjectionReport, project_pmx_file_to_heightfield, project_pmx_to_heightfield,
    project_triangles_to_heightfield, sample_intaglio_preview_metrics,
};
pub use mcp::{MCP_PROTOCOL_VERSION, handle_request_line, list_tool_definitions, run_stdio_server};
pub use permanence_and_bounds::{
    DesignKind, IntaglioReliefBoundsError, IntaglioReliefSpec, LearnedDesignEntry,
    LearnedDesignVault, MAX_FACET_ANGLE_MDEG, MAX_FACET_COUNT, MAX_HOST_THICKNESS_UM,
    MAX_RELIEF_DIM_PX, MAX_RI_MILLI, MAX_TILT_MDEG, MIN_FACET_ANGLE_MDEG, MIN_FACET_COUNT,
    MIN_HOST_THICKNESS_UM, MIN_REMAINING_WALL_UM, MIN_RI_MILLI, MIN_TILT_MDEG,
    OPTICAL_SCORE_MAX_BPS, OpticalCutBoundsError, OpticalCutSpec, QualityTier, ReliefCarvingFace,
    VaultEntrySummary, VaultError, VaultInsertOutcome, can_accept_vault_update,
    card_power_bonus_from_optical_score, is_power_bonus_monotone_pair,
    validate_intaglio_relief_spec, validate_optical_cut_spec,
};
