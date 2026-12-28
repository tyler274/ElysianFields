#![forbid(unsafe_code)]
//! Offline Gemology Project catalog, analysis, OBJ export, angle optimization,
//! orthographic PMX bust-to-intaglio relief projection, and stdio JSON-RPC 2.0
//! MCP server.

pub mod catalog;
pub mod intaglio_and_upgrade_scoring;
pub mod intaglio_proj;
pub mod mcp;
pub mod permanence_and_bounds;

pub use catalog::{
    AnalyzeReport, CATALOG_SCHEMA_VERSION, CatalogError, CatalogManifest, CatalogRecord,
    DesignFormat, DirectoryIngestReport, IngestMetadata, InspectReport, ObjExportReport,
    OpticalSummary, OptimizeReport, analyze_cut, build_reference_catalog, export_cut_obj,
    inspect_cut, optimize_cut, parse_design_bytes, resolve_mineral, to_ascii_display,
};
pub use intaglio_and_upgrade_scoring::{
    ExtractionDesignState, ExtractionOutcomeKind, INTAGLIO_SCORING_KANI_HARNESS_COUNT,
    IntaglioScoringError, IntaglioUpgradeInput, IntaglioUpgradeScore, MAX_CARD_UPGRADE_POWER_BONUS,
    MAX_COMBINED_SCORE_BPS, MAX_LIGHT_RETURN_BPS, MAX_REVERSE_INTAGLIO_RELIEF_UM,
    REVERSE_LIGHT_RETURN_WEIGHT_BPS, REVERSE_RELIEF_WEIGHT_BPS, TABLE_LIGHT_RETURN_WEIGHT_BPS,
    TABLE_RELIEF_WEIGHT_BPS, bounded_upgrade_power_bonus_pure,
    compute_combined_intaglio_score_bps_pure, merge_learned_designs_append_only,
    relief_depth_to_bps_pure, score_intaglio_upgrade, settle_extraction_preserving_designs_pure,
    verify_learned_design_permanence_pure,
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
