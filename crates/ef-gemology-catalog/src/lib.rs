#![forbid(unsafe_code)]
//! Offline Gemology Project catalog, analysis, OBJ export, angle optimization,
//! orthographic PMX bust-to-intaglio relief projection, and stdio JSON-RPC 2.0
//! MCP server.

pub mod catalog;
pub mod intaglio_proj;
pub mod mcp;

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
