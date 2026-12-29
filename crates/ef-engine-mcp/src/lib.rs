#![forbid(unsafe_code)]
//! Unified headless developer CLI (`ef-cli`) and pure-Rust stdio JSON-RPC 2.0
//! MCP server (`ef-engine-mcp`) for Elysian Fields.

pub mod cli;
pub mod mcp;
pub mod tools;

use ef_arena_table_ux::ClusterError;
use ef_asset_baker::AssetBakerError;
use ef_campaign_meta::CampaignMetaError;
use ef_card_assets::CardAssetError;
use ef_diff_gui::DiffGuiError;
use ef_diff_render::DiffRenderError;
use ef_gpu_golden::GpuGoldenError;
use ef_hsr_sets::DraftError;
use ef_lfs_publisher::LfsPublishError;
use ef_match_controller::MatchError;
use ef_mtg_bulk::BulkImporterError;
use ef_mtg_cr::CrError;
use ef_mtg_deckbuilder::{DeckParseError, MulliganError, SideboardError};
use ef_mtg_importer::ImporterError;
use ef_mtg_rules::TurnOrderError;
use ef_mtg_subgames::SubgameError;
use ef_mtg_tournament::TournamentError;
use ef_render_pathtrace::PathTraceError;
use ef_rig_anim::RigAnimError;
use ef_scene_studio::SceneStudioError;
use thiserror::Error;

/// Top-level typed error returned by `ef-engine-mcp` tool dispatch and I/O helpers.
#[derive(Debug, Error)]
pub enum EngineMcpError {
    /// Requested MCP tool name is not registered.
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    /// Tool arguments violated the declared schema or domain preconditions.
    #[error("invalid params: {0}")]
    InvalidParams(String),
    /// Local filesystem or stdio I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON serialization or deserialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Comprehensive Rules parse failure.
    #[error("comprehensive rules error: {0}")]
    Cr(#[from] CrError),
    /// Game turn-order initialization error.
    #[error("turn order error: {0}")]
    TurnOrder(#[from] TurnOrderError),
    /// Recursive subgame execution error.
    #[error("subgame error: {0}")]
    Subgame(#[from] SubgameError),
    /// Scene Studio document, edit, or script error.
    #[error("scene studio error: {0}")]
    SceneStudio(#[from] SceneStudioError),
    /// Headless card asset generation or validation error.
    #[error("card asset error: {0}")]
    CardAsset(#[from] CardAssetError),
    /// Penacony Commander Draft simulation error.
    #[error("draft error: {0}")]
    Draft(#[from] DraftError),
    /// Offline MTG/HSR set importer or Git-LFS audit error.
    #[error("importer error: {0}")]
    Importer(#[from] ImporterError),
    /// Headless path-tracing or hosiery ray-bounce error.
    #[error("path-trace error: {0}")]
    PathTrace(#[from] PathTraceError),
    /// Humanoid skeleton validation, FK solving, or clip retargeting error.
    #[error("rig animation error: {0}")]
    RigAnim(#[from] RigAnimError),
    /// Differential rendering frame validation, scene rendering, or PNG emission error.
    #[error("diff-render error: {0}")]
    DiffRender(#[from] DiffRenderError),
    /// Headless GUI differential snapshot, audit, or replay error.
    #[error("diff-gui error: {0}")]
    DiffGui(#[from] DiffGuiError),
    /// Cross-genre meta-campaign hub, Spoiler Firewall, or save persistence error.
    #[error("campaign-meta error: {0}")]
    CampaignMeta(#[from] CampaignMetaError),
    /// Production key-art, 19-bone VRM rig, or Voicebox line pack baking error.
    #[error("asset-baker error: {0}")]
    AssetBaker(#[from] AssetBakerError),
    /// Bulk MTGJSON campaign configuration, parsing, or coverage ratchet error.
    #[error("mtg-bulk error: {0}")]
    MtgBulk(#[from] BulkImporterError),
    /// Git-LFS staging promotion, slug validation, or argv upload-plan error.
    #[error("lfs-publish error: {0}")]
    LfsPublish(#[from] LfsPublishError),
    /// Multi-backend GPU golden capture, integrity, or ratchet verification error.
    #[error("gpu-golden error: {0}")]
    GpuGolden(#[from] GpuGoldenError),
    /// 14-format tournament corpus or Swiss bracket execution error.
    #[error("tournament error: {0}")]
    Tournament(#[from] TournamentError),
    /// Decklist parsing error.
    #[error("deck parse error: {0}")]
    DeckParse(#[from] DeckParseError),
    /// London Mulligan transition error.
    #[error("mulligan error: {0}")]
    Mulligan(#[from] MulliganError),
    /// Best-of-three sideboard swap error.
    #[error("sideboard error: {0}")]
    Sideboard(#[from] SideboardError),
    /// Token/permanent cluster split error.
    #[error("cluster error: {0}")]
    Cluster(#[from] ClusterError),
    /// Interactive match controller or replay error.
    #[error("match controller error: {0}")]
    Match(#[from] MatchError),
    /// Headless verification check failed.
    #[error("check failed: {0}")]
    CheckFailed(String),
}

pub use cli::{CliCommand, CliOutputMode, CliRunResult, LayerPreset, parse_args, run_cli};
pub use mcp::{MCP_PROTOCOL_VERSION, handle_jsonrpc_message, run_stdio_server};
pub use tools::{
    DEFAULT_CR_RELATIVE_PATH, EXPECTED_CR_SHA256, ToolDefinition, call_tool, list_tool_definitions,
    resolve_default_cr_path, sha256_hex,
};
