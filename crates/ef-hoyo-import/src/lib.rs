#![forbid(unsafe_code)]
//! Reusable offline PMX/MMD importer library, CLI backing helpers, and stdio
//! JSON-RPC 2.0 MCP server built on [`ef_hoyo_model_catalog`].
//!
//! This crate never accesses the network and never copies third-party `.pmx`
//! or texture binaries into exported output directories.

pub mod mcp;
pub mod pmx_mesh_and_bone_limit_bounds;

pub use pmx_mesh_and_bone_limit_bounds::{
    MAX_PMX_BONES, MAX_PMX_INDICES, MAX_PMX_MATERIALS, MAX_PMX_TEXTURES, MAX_PMX_TRIANGLES,
    MAX_PMX_VERTICES, PmxLimitBoundError, validate_bone_hierarchy_acyclic_pure,
    validate_bone_parent_index_pure, validate_material_texture_slot_pure,
    validate_material_texture_table_pure, validate_pmx_mesh_counts_pure,
    validate_triangle_index_pure,
};

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use bevy_any_hair::{
    AnyHairConfig, AnyHairError, DEFAULT_MASTER_GUIDE_COUNT, GroomManifest, GuideConfig,
    HairFlowField, LodTier, ScalpEllipsoid, ScalpProxy, SolidHairMesh, build_groom_manifest,
    build_hair_groom, export_cards_obj, export_groom_manifest_json,
};
use clap::ValueEnum;
use ef_hoyo_model_catalog::{
    BevyRigBlueprint, BlueprintError, BlueprintOptions, CatalogEntry, CatalogError,
    CatalogIndexOptions, CoordinateSpace, DEFAULT_MIRROR_ROOT, GameId, HoyoverseCatalogIndex,
    PmxError, PmxModel, PmxSummary, RigPhysicsExtraction, SemanticTag,
    build_rig_blueprint_with_options, extract_rig_physics, index_mirror, normalize_viewer_slug,
    parse_pmx, sha256_bytes, sha256_file,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// File name written for exported Bevy rig blueprints.
pub const BEVY_BLUEPRINT_FILE: &str = "bevy_rig_blueprint.json";

/// File name written for exported physics/semantic extraction metadata.
pub const PHYSICS_EXTRACTION_FILE: &str = "physics_extraction.json";

/// File name written for exported deterministic SHA-256 checksums.
pub const MANIFEST_SHA256_FILE: &str = "manifest.sha256";

/// Maximum `.pmx` file size accepted before reading into memory (64 MiB).
pub const MAX_PMX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Canonical ordered list of semantic tags reported in summaries.
pub const ALL_SEMANTIC_TAGS: [SemanticTag; 11] = [
    SemanticTag::HosieryStockings,
    SemanticTag::GarterStrap,
    SemanticTag::LaceTrim,
    SemanticTag::SkindentationZone,
    SemanticTag::SoftTissueJiggle,
    SemanticTag::HairChain,
    SemanticTag::SkirtCloth,
    SemanticTag::AbyssalVoid,
    SemanticTag::FaceStencil,
    SemanticTag::EyeHighlight,
    SemanticTag::StandardBody,
];

/// Primary 8 semantic tags highlighted in `inspect` text reports.
pub const PRIMARY_SEMANTIC_TAGS: [SemanticTag; 8] = [
    SemanticTag::HosieryStockings,
    SemanticTag::GarterStrap,
    SemanticTag::LaceTrim,
    SemanticTag::SkindentationZone,
    SemanticTag::SoftTissueJiggle,
    SemanticTag::HairChain,
    SemanticTag::SkirtCloth,
    SemanticTag::AbyssalVoid,
];

/// Errors returned by offline scan, inspect, export, and verify operations.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error("mirror root directory does not exist: {0}")]
    MissingMirrorRoot(String),

    #[error("no Phoshco catalog JSON manifests found under mirror root: {0}")]
    NoCatalogsFound(String),

    #[error("catalog error: {0}")]
    Catalog(#[from] CatalogError),

    #[error("model '{query}' not found in mirror root '{mirror_root}'")]
    ModelNotFound { query: String, mirror_root: String },

    #[error("ambiguous model query '{query}'; matches: {matches}")]
    AmbiguousModel { query: String, matches: String },

    #[error("model '{slug}' is indexed but PMX file is missing: {path}")]
    MissingPmxAsset { slug: String, path: String },

    #[error("invalid output directory path: {0}")]
    InvalidOutputDir(String),

    #[error("failed to read or write '{path}': {source}")]
    Io { path: String, source: io::Error },

    #[error("PMX parse error for '{path}': {source}")]
    Pmx { path: String, source: PmxError },

    #[error("blueprint conversion error for '{path}': {source}")]
    Blueprint {
        path: String,
        source: BlueprintError,
    },

    #[error("hair groom error: {0}")]
    AnyHair(String),

    #[error("invalid groom parameter '{field}': {detail}")]
    InvalidGroomParam { field: &'static str, detail: String },

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Game filter accepted by `scan` and `hoyo_scan_catalog`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum GameFilter {
    Hsr,
    Gi,
    Zzz,
    Hna,
    #[default]
    All,
}

impl GameFilter {
    /// Returns the matching [`GameId`], or `None` when filtering all games.
    #[must_use]
    pub const fn as_game_id(self) -> Option<GameId> {
        match self {
            Self::Hsr => Some(GameId::Hsr),
            Self::Gi => Some(GameId::Genshin),
            Self::Zzz => Some(GameId::Zzz),
            Self::Hna => Some(GameId::Hna),
            Self::All => None,
        }
    }

    /// Parses a string label (`hsr`, `gi`, `genshin`, `zzz`, `hna`, `all`).
    #[must_use]
    pub fn parse_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "hsr" => Some(Self::Hsr),
            "gi" | "genshin" => Some(Self::Gi),
            "zzz" => Some(Self::Zzz),
            "hna" => Some(Self::Hna),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    /// Canonical CLI/JSON string name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hsr => "hsr",
            Self::Gi => "gi",
            Self::Zzz => "zzz",
            Self::Hna => "hna",
            Self::All => "all",
        }
    }
}

/// Output format for CLI commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
}

/// Target coordinate handedness for `export-bevy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ValueEnum)]
pub enum Handedness {
    /// Bevy right-handed Y-up (negates Z and reverses triangle winding).
    #[default]
    #[value(name = "bevy-rh")]
    #[serde(rename = "bevy-rh")]
    BevyRh,
    /// Raw PMX left-handed Y-up coordinates and clockwise winding.
    #[value(name = "pmx-lh")]
    #[serde(rename = "pmx-lh")]
    PmxLh,
}

impl Handedness {
    /// Converts to [`CoordinateSpace`].
    #[must_use]
    pub const fn to_coordinate_space(self) -> CoordinateSpace {
        match self {
            Self::BevyRh => CoordinateSpace::BevyRightHanded,
            Self::PmxLh => CoordinateSpace::PmxLeftHanded,
        }
    }

    /// Parses a handedness string (`bevy-rh`, `pmx-lh`).
    #[must_use]
    pub fn parse_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "bevy-rh" => Some(Self::BevyRh),
            "pmx-lh" => Some(Self::PmxLh),
            _ => None,
        }
    }

    /// Canonical CLI/JSON string name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BevyRh => "bevy-rh",
            Self::PmxLh => "pmx-lh",
        }
    }
}

/// Returns the default offline mirror path.
#[must_use]
pub fn default_mirror_root() -> PathBuf {
    PathBuf::from(DEFAULT_MIRROR_ROOT)
}

/// Missing PMX entry reported by [`scan_catalog`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingEntry {
    pub game: String,
    pub is_skin: bool,
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub expected_pmx_path: Option<String>,
}

/// Compact game-level counts reported by [`scan_catalog`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameScanStats {
    pub total_entries: usize,
    pub skin_entries: usize,
    pub present_pmx: usize,
    pub missing_pmx: usize,
    pub present_portraits: usize,
    pub missing_portraits: usize,
}

/// Offline catalog scan report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanReport {
    pub mirror_root: String,
    pub game_filter: String,
    pub total_entries: usize,
    pub skin_entries: usize,
    pub present_pmx: usize,
    pub missing_pmx: usize,
    pub present_portraits: usize,
    pub missing_portraits: usize,
    pub by_game: BTreeMap<String, GameScanStats>,
    pub missing_catalogs: Vec<String>,
    pub missing_entries: Vec<MissingEntry>,
}

/// Compact catalog metadata attached to an `inspect` or `export-bevy` report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCatalogMeta {
    pub game: String,
    pub is_skin: bool,
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub directory: String,
    pub pmx_file: String,
}

impl From<&CatalogEntry> for ModelCatalogMeta {
    fn from(entry: &CatalogEntry) -> Self {
        Self {
            game: entry.game.as_str().to_owned(),
            is_skin: entry.is_skin,
            id: entry.id,
            name: entry.name.clone(),
            slug: entry.slug.clone(),
            directory: entry.directory.clone(),
            pmx_file: entry.pmx_file.clone(),
        }
    }
}

/// Semantic tag counts across materials, bones, and rigid bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticTagCounts {
    pub materials: BTreeMap<String, usize>,
    pub bones: BTreeMap<String, usize>,
    pub rigid_bodies: BTreeMap<String, usize>,
}

/// Summary statistics derived from [`RigPhysicsExtraction`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionCounts {
    pub spring_chain_count: usize,
    pub collider_proxy_count: usize,
    pub garter_strap_count: usize,
    pub jiggle_group_count: usize,
    pub skindentation_zone_count: usize,
    pub abyssal_void_material_count: usize,
    pub face_stencil_material_count: usize,
    pub eye_highlight_material_count: usize,
}

/// Complete offline inspection report for a single PMX model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InspectReport {
    pub source_path: String,
    pub source_sha256: String,
    pub byte_len: u64,
    pub catalog: Option<ModelCatalogMeta>,
    pub summary: PmxSummary,
    pub semantic_counts: SemanticTagCounts,
    pub extraction_counts: ExtractionCounts,
    pub extraction: RigPhysicsExtraction,
}

/// Result returned by [`export_bevy_blueprint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportReport {
    pub source_path: String,
    pub source_sha256: String,
    pub catalog: Option<ModelCatalogMeta>,
    pub output_dir: String,
    pub handedness: String,
    pub blueprint_path: String,
    pub blueprint_sha256: String,
    pub extraction_path: String,
    pub extraction_sha256: String,
    pub manifest_path: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub bone_count: usize,
    pub submesh_count: usize,
    pub collider_count: usize,
    pub joint_count: usize,
    pub spring_chain_count: usize,
}

/// Verification status for a single entry's PMX binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PmxVerifyStatus {
    Missing,
    Hashed,
    Parsed,
    Failed,
}

/// Verification record for a single audited mirror entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyEntryReport {
    pub game: String,
    pub is_skin: bool,
    pub slug: String,
    pub pmx_path: Option<String>,
    pub pmx_status: PmxVerifyStatus,
    pub pmx_byte_len: Option<u64>,
    pub pmx_sha256: Option<String>,
    pub portrait_exists: bool,
    pub portrait_sha256: Option<String>,
    pub vertex_count: Option<usize>,
    pub bone_count: Option<usize>,
    pub material_count: Option<usize>,
    pub rigid_body_count: Option<usize>,
    pub joint_count: Option<usize>,
    pub ok: bool,
    pub error: Option<String>,
}

/// Aggregate offline mirror integrity and optional batch PMX parse report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyMirrorReport {
    pub mirror_root: String,
    pub total_catalog_entries: usize,
    pub audited_entries: usize,
    pub parse_pmx_enabled: bool,
    pub verified_pmx_count: usize,
    pub missing_pmx_count: usize,
    pub parsed_pmx_count: usize,
    pub failed_count: usize,
    pub ok: bool,
    pub missing_catalogs: Vec<String>,
    pub entries: Vec<VerifyEntryReport>,
}

struct ResolvedModel {
    source_path: PathBuf,
    catalog: Option<ModelCatalogMeta>,
}

fn ensure_mirror_root(mirror_root: &Path) -> Result<(), ImportError> {
    if !mirror_root.is_dir() {
        return Err(ImportError::MissingMirrorRoot(
            mirror_root.display().to_string(),
        ));
    }
    Ok(())
}

fn load_catalog_index(mirror_root: &Path) -> Result<HoyoverseCatalogIndex, ImportError> {
    ensure_mirror_root(mirror_root)?;
    let index = index_mirror(
        mirror_root,
        CatalogIndexOptions {
            compute_hashes: false,
            include_skins: true,
        },
    )?;
    if index.entries.is_empty() && !index.missing_catalogs.is_empty() {
        return Err(ImportError::NoCatalogsFound(
            mirror_root.display().to_string(),
        ));
    }
    Ok(index)
}

pub(crate) fn is_invisible_or_bidi_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

pub(crate) fn contains_forbidden_path_char(s: &str) -> bool {
    s.chars()
        .any(|ch| ch.is_control() || is_invisible_or_bidi_char(ch))
}

fn resolve_target(target: &str, mirror_root: &Path) -> Result<ResolvedModel, ImportError> {
    if contains_forbidden_path_char(target) {
        return Err(ImportError::ModelNotFound {
            query: to_ascii_display(target),
            mirror_root: mirror_root.display().to_string(),
        });
    }
    let direct_path = Path::new(target);
    if direct_path.is_file() {
        return Ok(ResolvedModel {
            source_path: direct_path.to_path_buf(),
            catalog: None,
        });
    }

    let index = load_catalog_index(mirror_root)?;
    let entry = if let Some(exact) = index.find_by_slug(target) {
        exact
    } else {
        let matches = index.find_all_matching(target);
        match matches.as_slice() {
            [] => {
                return Err(ImportError::ModelNotFound {
                    query: to_ascii_display(target),
                    mirror_root: mirror_root.display().to_string(),
                });
            }
            [single] => *single,
            many => {
                let mut labels: Vec<String> = many
                    .iter()
                    .map(|e| format!("{}:{}", e.game.as_str(), e.slug))
                    .collect();
                labels.sort();
                return Err(ImportError::AmbiguousModel {
                    query: to_ascii_display(target),
                    matches: labels.join(", "),
                });
            }
        }
    };

    if !entry.pmx.exists {
        return Err(ImportError::MissingPmxAsset {
            slug: entry.slug.clone(),
            path: entry
                .pmx
                .path
                .clone()
                .unwrap_or_else(|| "<unresolved>".to_owned()),
        });
    }
    let Some(pmx_path) = entry.pmx.path.as_deref() else {
        return Err(ImportError::MissingPmxAsset {
            slug: entry.slug.clone(),
            path: "<unresolved>".to_owned(),
        });
    };

    Ok(ResolvedModel {
        source_path: PathBuf::from(pmx_path),
        catalog: Some(ModelCatalogMeta::from(entry)),
    })
}

fn read_and_parse_pmx(path: &Path) -> Result<(Vec<u8>, String, PmxModel), ImportError> {
    let meta = fs::metadata(path).map_err(|source| ImportError::Io {
        path: path.display().to_string(),
        source,
    })?;
    if meta.len() > MAX_PMX_FILE_BYTES {
        return Err(ImportError::Io {
            path: path.display().to_string(),
            source: io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "PMX file size {} exceeds limit {} bytes",
                    meta.len(),
                    MAX_PMX_FILE_BYTES
                ),
            ),
        });
    }
    let bytes = fs::read(path).map_err(|source| ImportError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let sha256 = sha256_bytes(&bytes);
    let model = parse_pmx(&bytes).map_err(|source| ImportError::Pmx {
        path: path.display().to_string(),
        source,
    })?;
    Ok((bytes, sha256, model))
}

fn tag_name(tag: SemanticTag) -> &'static str {
    match tag {
        SemanticTag::HosieryStockings => "HosieryStockings",
        SemanticTag::GarterStrap => "GarterStrap",
        SemanticTag::LaceTrim => "LaceTrim",
        SemanticTag::SkindentationZone => "SkindentationZone",
        SemanticTag::SoftTissueJiggle => "SoftTissueJiggle",
        SemanticTag::HairChain => "HairChain",
        SemanticTag::SkirtCloth => "SkirtCloth",
        SemanticTag::AbyssalVoid => "AbyssalVoid",
        SemanticTag::FaceStencil => "FaceStencil",
        SemanticTag::EyeHighlight => "EyeHighlight",
        SemanticTag::StandardBody => "StandardBody",
    }
}

fn init_tag_map() -> BTreeMap<String, usize> {
    ALL_SEMANTIC_TAGS
        .iter()
        .map(|tag| (tag_name(*tag).to_owned(), 0usize))
        .collect()
}

fn count_semantic_tags(extraction: &RigPhysicsExtraction) -> SemanticTagCounts {
    let mut materials = init_tag_map();
    let mut bones = init_tag_map();
    let mut rigid_bodies = init_tag_map();

    for item in &extraction.materials {
        for tag in &item.tags {
            *materials.entry(tag_name(*tag).to_owned()).or_insert(0) += 1;
        }
    }
    for item in &extraction.bones {
        for tag in &item.tags {
            *bones.entry(tag_name(*tag).to_owned()).or_insert(0) += 1;
        }
    }
    for item in &extraction.rigid_bodies {
        for tag in &item.tags {
            *rigid_bodies.entry(tag_name(*tag).to_owned()).or_insert(0) += 1;
        }
    }

    SemanticTagCounts {
        materials,
        bones,
        rigid_bodies,
    }
}

fn count_extraction(extraction: &RigPhysicsExtraction) -> ExtractionCounts {
    ExtractionCounts {
        spring_chain_count: extraction.spring_chains.len(),
        collider_proxy_count: extraction.collider_proxies.len(),
        garter_strap_count: extraction.garter_straps.len(),
        jiggle_group_count: extraction.jiggle_groups.len(),
        skindentation_zone_count: extraction.skindentation_zones.len(),
        abyssal_void_material_count: extraction.abyssal_void_materials.len(),
        face_stencil_material_count: extraction.face_stencil_materials.len(),
        eye_highlight_material_count: extraction.eye_highlight_materials.len(),
    }
}

fn matches_missing_catalog(missing: &str, filter: GameFilter) -> bool {
    let Some(game) = filter.as_game_id() else {
        return true;
    };
    game.catalog_candidates().contains(&missing)
}

/// Scans an offline Phoshco mirror without touching the network.
pub fn scan_catalog(mirror_root: &Path, filter: GameFilter) -> Result<ScanReport, ImportError> {
    let index = load_catalog_index(mirror_root)?;
    let selected_game = filter.as_game_id();

    let mut by_game: BTreeMap<String, GameScanStats> = BTreeMap::new();
    let mut missing_entries = Vec::new();
    let mut total_entries = 0usize;
    let mut skin_entries = 0usize;
    let mut present_pmx = 0usize;
    let mut missing_pmx = 0usize;
    let mut present_portraits = 0usize;
    let mut missing_portraits = 0usize;

    for entry in &index.entries {
        if let Some(game) = selected_game
            && entry.game != game
        {
            continue;
        }
        total_entries += 1;
        let game_stats = by_game
            .entry(entry.game.as_str().to_owned())
            .or_insert(GameScanStats {
                total_entries: 0,
                skin_entries: 0,
                present_pmx: 0,
                missing_pmx: 0,
                present_portraits: 0,
                missing_portraits: 0,
            });
        game_stats.total_entries += 1;

        if entry.is_skin {
            skin_entries += 1;
            game_stats.skin_entries += 1;
        }
        if entry.pmx.exists {
            present_pmx += 1;
            game_stats.present_pmx += 1;
        } else {
            missing_pmx += 1;
            game_stats.missing_pmx += 1;
            missing_entries.push(MissingEntry {
                game: entry.game.as_str().to_owned(),
                is_skin: entry.is_skin,
                id: entry.id,
                name: entry.name.clone(),
                slug: entry.slug.clone(),
                expected_pmx_path: entry.pmx.path.clone(),
            });
        }
        if entry.portrait.exists {
            present_portraits += 1;
            game_stats.present_portraits += 1;
        } else {
            missing_portraits += 1;
            game_stats.missing_portraits += 1;
        }
    }

    missing_entries.sort_by(|a, b| {
        a.game
            .cmp(&b.game)
            .then_with(|| a.is_skin.cmp(&b.is_skin))
            .then_with(|| a.slug.cmp(&b.slug))
            .then_with(|| a.id.cmp(&b.id))
    });

    let missing_catalogs = index
        .missing_catalogs
        .into_iter()
        .filter(|path| matches_missing_catalog(path, filter))
        .collect();

    Ok(ScanReport {
        mirror_root: mirror_root.display().to_string(),
        game_filter: filter.as_str().to_owned(),
        total_entries,
        skin_entries,
        present_pmx,
        missing_pmx,
        present_portraits,
        missing_portraits,
        by_game,
        missing_catalogs,
        missing_entries,
    })
}

/// Inspects a PMX file directly or by Phoshco viewer slug in `mirror_root`.
pub fn inspect_model(target: &str, mirror_root: &Path) -> Result<InspectReport, ImportError> {
    let resolved = resolve_target(target, mirror_root)?;
    let (bytes, source_sha256, model) = read_and_parse_pmx(&resolved.source_path)?;
    let summary = model.summary();
    let extraction = extract_rig_physics(&model);
    let semantic_counts = count_semantic_tags(&extraction);
    let extraction_counts = count_extraction(&extraction);

    Ok(InspectReport {
        source_path: resolved.source_path.display().to_string(),
        source_sha256,
        byte_len: bytes.len() as u64,
        catalog: resolved.catalog,
        summary,
        semantic_counts,
        extraction_counts,
        extraction,
    })
}

fn write_bytes_file(path: &Path, bytes: &[u8]) -> Result<(), ImportError> {
    fs::write(path, bytes).map_err(|source| ImportError::Io {
        path: path.display().to_string(),
        source,
    })
}

/// Exports deterministic Bevy rig blueprint, physics extraction, and SHA-256
/// manifest files into `out_dir` without copying any third-party `.pmx` or
/// texture binaries.
pub fn export_bevy_blueprint(
    target: &str,
    out_dir: &Path,
    mirror_root: &Path,
    handedness: Handedness,
) -> Result<ExportReport, ImportError> {
    if out_dir.as_os_str().is_empty() {
        return Err(ImportError::InvalidOutputDir("<empty>".to_owned()));
    }
    if out_dir.to_str().is_some_and(contains_forbidden_path_char) {
        return Err(ImportError::InvalidOutputDir(to_ascii_display(
            &out_dir.display().to_string(),
        )));
    }
    let resolved = resolve_target(target, mirror_root)?;
    let (_bytes, source_sha256, model) = read_and_parse_pmx(&resolved.source_path)?;
    let blueprint: BevyRigBlueprint = build_rig_blueprint_with_options(
        &model,
        BlueprintOptions {
            coordinate_space: handedness.to_coordinate_space(),
        },
    )
    .map_err(|source| ImportError::Blueprint {
        path: resolved.source_path.display().to_string(),
        source,
    })?;

    fs::create_dir_all(out_dir).map_err(|source| ImportError::Io {
        path: out_dir.display().to_string(),
        source,
    })?;

    let mut blueprint_bytes = serde_json::to_vec_pretty(&blueprint)?;
    blueprint_bytes.push(b'\n');
    let mut extraction_bytes = serde_json::to_vec_pretty(&blueprint.extraction)?;
    extraction_bytes.push(b'\n');

    let blueprint_sha256 = sha256_bytes(&blueprint_bytes);
    let extraction_sha256 = sha256_bytes(&extraction_bytes);

    let blueprint_path = out_dir.join(BEVY_BLUEPRINT_FILE);
    let extraction_path = out_dir.join(PHYSICS_EXTRACTION_FILE);
    let manifest_path = out_dir.join(MANIFEST_SHA256_FILE);

    write_bytes_file(&blueprint_path, &blueprint_bytes)?;
    write_bytes_file(&extraction_path, &extraction_bytes)?;

    // Deterministic alphabetically sorted sha256sum manifest (pure ASCII, LF).
    let manifest_content = format!(
        "{blueprint_sha256}  {BEVY_BLUEPRINT_FILE}\n{extraction_sha256}  {PHYSICS_EXTRACTION_FILE}\n"
    );
    write_bytes_file(&manifest_path, manifest_content.as_bytes())?;

    Ok(ExportReport {
        source_path: resolved.source_path.display().to_string(),
        source_sha256,
        catalog: resolved.catalog,
        output_dir: out_dir.display().to_string(),
        handedness: handedness.as_str().to_owned(),
        blueprint_path: blueprint_path.display().to_string(),
        blueprint_sha256,
        extraction_path: extraction_path.display().to_string(),
        extraction_sha256,
        manifest_path: manifest_path.display().to_string(),
        vertex_count: blueprint.mesh.positions.len(),
        triangle_count: blueprint.mesh.indices.len() / 3,
        bone_count: blueprint.skeleton.bones.len(),
        submesh_count: blueprint.mesh.submeshes.len(),
        collider_count: blueprint.physics.colliders.len(),
        joint_count: blueprint.physics.joints.len(),
        spring_chain_count: blueprint.extraction.spring_chains.len(),
    })
}

fn is_valid_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Runs an offline SHA-256 integrity audit and optional batch PMX parse audit
/// across mirrored entries. Fails closed if `mirror_root` is missing or empty.
pub fn verify_mirror(
    mirror_root: &Path,
    limit: Option<usize>,
    parse_pmx_enabled: bool,
) -> Result<VerifyMirrorReport, ImportError> {
    let index = load_catalog_index(mirror_root)?;
    let total_catalog_entries = index.entries.len();

    let mut ordered_entries: Vec<&CatalogEntry> = index.entries.iter().collect();
    ordered_entries.sort_by(|a, b| {
        a.game
            .cmp(&b.game)
            .then_with(|| a.is_skin.cmp(&b.is_skin))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.slug.cmp(&b.slug))
            .then_with(|| a.pmx_file.cmp(&b.pmx_file))
    });

    if let Some(max_items) = limit {
        ordered_entries.truncate(max_items);
    }

    let mut entries = Vec::with_capacity(ordered_entries.len());
    let mut verified_pmx_count = 0usize;
    let mut missing_pmx_count = 0usize;
    let mut parsed_pmx_count = 0usize;
    let mut failed_count = 0usize;

    for entry in ordered_entries {
        let portrait_sha256 = if entry.portrait.exists {
            entry
                .portrait
                .path
                .as_deref()
                .and_then(|p| sha256_file(Path::new(p)).ok())
        } else {
            None
        };

        let mut row = VerifyEntryReport {
            game: entry.game.as_str().to_owned(),
            is_skin: entry.is_skin,
            slug: entry.slug.clone(),
            pmx_path: entry.pmx.path.clone(),
            pmx_status: PmxVerifyStatus::Missing,
            pmx_byte_len: entry.pmx.byte_len,
            pmx_sha256: None,
            portrait_exists: entry.portrait.exists,
            portrait_sha256,
            vertex_count: None,
            bone_count: None,
            material_count: None,
            rigid_body_count: None,
            joint_count: None,
            ok: false,
            error: None,
        };

        if !entry.pmx.exists {
            missing_pmx_count += 1;
            failed_count += 1;
            row.error = Some("missing PMX file".to_owned());
            entries.push(row);
            continue;
        }

        let Some(pmx_path_str) = entry.pmx.path.as_deref() else {
            missing_pmx_count += 1;
            failed_count += 1;
            row.error = Some("unresolved PMX path".to_owned());
            entries.push(row);
            continue;
        };
        let pmx_path = Path::new(pmx_path_str);

        if parse_pmx_enabled {
            match fs::metadata(pmx_path) {
                Ok(meta) if meta.len() > MAX_PMX_FILE_BYTES => {
                    failed_count += 1;
                    row.pmx_status = PmxVerifyStatus::Failed;
                    row.error = Some(format!(
                        "PMX file size {} exceeds limit {} bytes",
                        meta.len(),
                        MAX_PMX_FILE_BYTES
                    ));
                    entries.push(row);
                    continue;
                }
                Err(err) => {
                    failed_count += 1;
                    row.pmx_status = PmxVerifyStatus::Failed;
                    row.error = Some(format!("PMX metadata failed: {err}"));
                    entries.push(row);
                    continue;
                }
                Ok(_) => {}
            }
            match fs::read(pmx_path) {
                Ok(bytes) => {
                    row.pmx_byte_len = Some(bytes.len() as u64);
                    let digest = sha256_bytes(&bytes);
                    if !is_valid_sha256_hex(&digest) || bytes.is_empty() {
                        failed_count += 1;
                        row.pmx_status = PmxVerifyStatus::Failed;
                        row.error = Some("invalid or empty PMX payload".to_owned());
                    } else {
                        row.pmx_sha256 = Some(digest);
                        verified_pmx_count += 1;
                        match parse_pmx(&bytes) {
                            Ok(model) => {
                                row.pmx_status = PmxVerifyStatus::Parsed;
                                row.vertex_count = Some(model.vertices.len());
                                row.bone_count = Some(model.bones.len());
                                row.material_count = Some(model.materials.len());
                                row.rigid_body_count = Some(model.rigid_bodies.len());
                                row.joint_count = Some(model.joints.len());
                                row.ok = true;
                                parsed_pmx_count += 1;
                            }
                            Err(err) => {
                                failed_count += 1;
                                row.pmx_status = PmxVerifyStatus::Failed;
                                row.error = Some(format!("PMX parse failed: {err}"));
                            }
                        }
                    }
                }
                Err(err) => {
                    failed_count += 1;
                    row.pmx_status = PmxVerifyStatus::Failed;
                    row.error = Some(format!("PMX read failed: {err}"));
                }
            }
        } else {
            match sha256_file(pmx_path) {
                Ok(digest) if is_valid_sha256_hex(&digest) => {
                    row.pmx_sha256 = Some(digest);
                    if row.pmx_byte_len.unwrap_or(0) == 0 {
                        failed_count += 1;
                        row.pmx_status = PmxVerifyStatus::Failed;
                        row.error = Some("empty PMX file".to_owned());
                    } else {
                        verified_pmx_count += 1;
                        row.pmx_status = PmxVerifyStatus::Hashed;
                        row.ok = true;
                    }
                }
                Ok(_) => {
                    failed_count += 1;
                    row.pmx_status = PmxVerifyStatus::Failed;
                    row.error = Some("invalid SHA-256 digest".to_owned());
                }
                Err(err) => {
                    failed_count += 1;
                    row.pmx_status = PmxVerifyStatus::Failed;
                    row.error = Some(format!("SHA-256 failed: {err}"));
                }
            }
        }

        entries.push(row);
    }

    let ok = failed_count == 0;
    Ok(VerifyMirrorReport {
        mirror_root: mirror_root.display().to_string(),
        total_catalog_entries,
        audited_entries: entries.len(),
        parse_pmx_enabled,
        verified_pmx_count,
        missing_pmx_count,
        parsed_pmx_count,
        failed_count,
        ok,
        missing_catalogs: index.missing_catalogs,
        entries,
    })
}

/// Converts any string to deterministic printable ASCII by escaping non-ASCII
/// code points as `\u{XXXX}` so CLI `text` output remains strictly pure ASCII.
#[must_use]
pub fn to_ascii_display(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else if ch == '\t' {
            out.push(' ');
        } else {
            let code = ch as u32;
            out.push_str(&format!("\\u{{{code:x}}}"));
        }
    }
    out
}

/// Formats a [`ScanReport`] as pure-ASCII text.
#[must_use]
pub fn format_scan_text(report: &ScanReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "mirror_root: {}\n",
        to_ascii_display(&report.mirror_root)
    ));
    out.push_str(&format!("game_filter: {}\n", report.game_filter));
    out.push_str(&format!(
        "totals: entries={} skins={} present_pmx={} missing_pmx={} present_portraits={} missing_portraits={}\n",
        report.total_entries,
        report.skin_entries,
        report.present_pmx,
        report.missing_pmx,
        report.present_portraits,
        report.missing_portraits
    ));
    for (game, stats) in &report.by_game {
        out.push_str(&format!(
            "game[{game}]: entries={} skins={} present_pmx={} missing_pmx={} present_portraits={} missing_portraits={}\n",
            stats.total_entries,
            stats.skin_entries,
            stats.present_pmx,
            stats.missing_pmx,
            stats.present_portraits,
            stats.missing_portraits
        ));
    }
    if report.missing_catalogs.is_empty() {
        out.push_str("missing_catalogs: none\n");
    } else {
        let joined: Vec<String> = report
            .missing_catalogs
            .iter()
            .map(|c| to_ascii_display(c))
            .collect();
        out.push_str(&format!("missing_catalogs: {}\n", joined.join(", ")));
    }
    if !report.missing_entries.is_empty() {
        out.push_str(&format!(
            "missing_entries ({}):\n",
            report.missing_entries.len()
        ));
        for item in &report.missing_entries {
            out.push_str(&format!(
                "  - {}:{} (skin={}, id={}) expected={}\n",
                item.game,
                item.slug,
                item.is_skin,
                item.id,
                to_ascii_display(item.expected_pmx_path.as_deref().unwrap_or("<none>"))
            ));
        }
    }
    out
}

/// Formats an [`InspectReport`] as pure-ASCII text.
#[must_use]
pub fn format_inspect_text(report: &InspectReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "source_path: {}\n",
        to_ascii_display(&report.source_path)
    ));
    out.push_str(&format!("source_sha256: {}\n", report.source_sha256));
    out.push_str(&format!("byte_len: {}\n", report.byte_len));
    if let Some(meta) = &report.catalog {
        out.push_str(&format!(
            "catalog: game={} slug={} id={} skin={}\n",
            meta.game, meta.slug, meta.id, meta.is_skin
        ));
    }
    let s = &report.summary;
    out.push_str(&format!(
        "model: version={:.1} name_en=\"{}\" name=\"{}\"\n",
        s.version,
        to_ascii_display(&s.name_en),
        to_ascii_display(&s.name)
    ));
    out.push_str(&format!(
        "counts: vertices={} triangles={} textures={} materials={} bones={} morphs={} display_frames={} rigid_bodies={} joints_6dof_spring={} trailing_bytes={}\n",
        s.vertex_count,
        s.triangle_count,
        s.texture_count,
        s.material_count,
        s.bone_count,
        s.morph_count,
        s.display_frame_count,
        s.rigid_body_count,
        s.joint_count,
        s.trailing_bytes
    ));
    out.push_str("semantic_tags:\n");
    for tag in PRIMARY_SEMANTIC_TAGS {
        let key = tag_name(tag);
        let m = report
            .semantic_counts
            .materials
            .get(key)
            .copied()
            .unwrap_or(0);
        let b = report.semantic_counts.bones.get(key).copied().unwrap_or(0);
        let r = report
            .semantic_counts
            .rigid_bodies
            .get(key)
            .copied()
            .unwrap_or(0);
        out.push_str(&format!(
            "  {key}: materials={m} bones={b} rigid_bodies={r}\n"
        ));
    }
    for tag in [
        SemanticTag::FaceStencil,
        SemanticTag::EyeHighlight,
        SemanticTag::StandardBody,
    ] {
        let key = tag_name(tag);
        let m = report
            .semantic_counts
            .materials
            .get(key)
            .copied()
            .unwrap_or(0);
        let b = report.semantic_counts.bones.get(key).copied().unwrap_or(0);
        let r = report
            .semantic_counts
            .rigid_bodies
            .get(key)
            .copied()
            .unwrap_or(0);
        out.push_str(&format!(
            "  {key}: materials={m} bones={b} rigid_bodies={r}\n"
        ));
    }
    let ec = &report.extraction_counts;
    out.push_str(&format!(
        "rig_physics_extraction: spring_chains={} collider_proxies={} garter_straps={} jiggle_groups={} skindentation_zones={} abyssal_void_materials={} face_stencil_materials={} eye_highlight_materials={}\n",
        ec.spring_chain_count,
        ec.collider_proxy_count,
        ec.garter_strap_count,
        ec.jiggle_group_count,
        ec.skindentation_zone_count,
        ec.abyssal_void_material_count,
        ec.face_stencil_material_count,
        ec.eye_highlight_material_count
    ));
    out
}

/// Formats an [`ExportReport`] as pure-ASCII text.
#[must_use]
pub fn format_export_text(report: &ExportReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "source_path: {}\n",
        to_ascii_display(&report.source_path)
    ));
    out.push_str(&format!("source_sha256: {}\n", report.source_sha256));
    out.push_str(&format!("handedness: {}\n", report.handedness));
    out.push_str(&format!(
        "output_dir: {}\n",
        to_ascii_display(&report.output_dir)
    ));
    out.push_str(&format!(
        "wrote: {} sha256={}\n",
        to_ascii_display(&report.blueprint_path),
        report.blueprint_sha256
    ));
    out.push_str(&format!(
        "wrote: {} sha256={}\n",
        to_ascii_display(&report.extraction_path),
        report.extraction_sha256
    ));
    out.push_str(&format!(
        "wrote: {}\n",
        to_ascii_display(&report.manifest_path)
    ));
    out.push_str(&format!(
        "exported: vertices={} triangles={} bones={} submeshes={} colliders={} joints={} spring_chains={}\n",
        report.vertex_count,
        report.triangle_count,
        report.bone_count,
        report.submesh_count,
        report.collider_count,
        report.joint_count,
        report.spring_chain_count
    ));
    out
}

/// Formats a [`VerifyMirrorReport`] as pure-ASCII text.
#[must_use]
pub fn format_verify_text(report: &VerifyMirrorReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "mirror_root: {}\n",
        to_ascii_display(&report.mirror_root)
    ));
    out.push_str(&format!(
        "status: {}\n",
        if report.ok { "ok" } else { "failed" }
    ));
    out.push_str(&format!(
        "totals: catalog_entries={} audited={} parse_pmx={} verified_pmx={} missing_pmx={} parsed_pmx={} failed={}\n",
        report.total_catalog_entries,
        report.audited_entries,
        report.parse_pmx_enabled,
        report.verified_pmx_count,
        report.missing_pmx_count,
        report.parsed_pmx_count,
        report.failed_count
    ));
    for entry in &report.entries {
        if !entry.ok {
            out.push_str(&format!(
                "fail: {}:{} error={}\n",
                entry.game,
                entry.slug,
                to_ascii_display(entry.error.as_deref().unwrap_or("unknown error"))
            ));
        }
    }
    out
}

/// Preset hair flow configuration accepted by `groom-hair`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ValueEnum)]
pub enum GroomPreset {
    #[default]
    #[value(name = "center-part")]
    #[serde(rename = "center-part")]
    CenterPart,
    #[value(name = "twin-tails")]
    #[serde(rename = "twin-tails")]
    TwinTails,
    #[value(name = "braided")]
    #[serde(rename = "braided")]
    Braided,
}

impl GroomPreset {
    /// Parses a preset string (`center-part`, `twin-tails`, `braided`).
    #[must_use]
    pub fn parse_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "center-part" | "center_part" => Some(Self::CenterPart),
            "twin-tails" | "twin_tails" => Some(Self::TwinTails),
            "braided" => Some(Self::Braided),
            _ => None,
        }
    }

    /// Canonical CLI/JSON string name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CenterPart => "center-part",
            Self::TwinTails => "twin-tails",
            Self::Braided => "braided",
        }
    }

    fn build_flow_field(self) -> HairFlowField {
        match self {
            Self::CenterPart => HairFlowField::center_part_layered(),
            Self::TwinTails => HairFlowField::twin_tails_with_bangs(),
            Self::Braided => HairFlowField::braided_side_part(),
        }
    }
}

/// Parameters controlling offline `bevy-any-hair` groom generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroomHairRequest {
    /// Destination path for deterministic ASCII Wavefront `.obj` hair cards.
    pub out_obj: PathBuf,
    /// Destination path for deterministic pretty-printed JSON groom manifest.
    pub out_json: PathBuf,
    /// Master guide strand count (`580..=605`, default `592`).
    pub guide_count: usize,
    /// Hair-card LOD tier (`0`, `1`, or `2`).
    pub lod: u8,
    /// Built-in flow field preset.
    pub preset: GroomPreset,
}

impl GroomHairRequest {
    /// Builds a request with the default guide count (`592`), LOD `0`, and preset.
    #[must_use]
    pub fn new(out_obj: PathBuf, out_json: PathBuf) -> Self {
        Self {
            out_obj,
            out_json,
            guide_count: DEFAULT_MASTER_GUIDE_COUNT,
            lod: 0,
            preset: GroomPreset::CenterPart,
        }
    }
}

/// Report returned by [`groom_hair`] and emitted by `groom-hair` / `hoyo_groom_hair`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroomHairReport {
    pub out_obj_path: String,
    pub out_json_path: String,
    pub obj_sha256: String,
    pub json_sha256: String,
    pub obj_bytes: usize,
    pub json_bytes: usize,
    pub preset: String,
    pub lod: String,
    pub guide_count: usize,
    pub child_strand_count: usize,
    pub card_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub min_recorded_clearance: f32,
    pub tie_group_count: usize,
    pub manifest: GroomManifest,
}

fn ensure_parent_dir(path: &Path) -> Result<(), ImportError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| ImportError::Io {
            path: parent.display().to_string(),
            source,
        })?;
    }
    Ok(())
}

/// Runs the deterministic offline `bevy-any-hair` pipeline and writes an ASCII
/// Wavefront `.obj` hair-card mesh plus pretty-printed JSON groom manifest.
pub fn groom_hair(request: &GroomHairRequest) -> Result<GroomHairReport, ImportError> {
    if request.out_obj.as_os_str().is_empty() {
        return Err(ImportError::InvalidGroomParam {
            field: "out_obj",
            detail: "path must not be empty".to_owned(),
        });
    }
    if request
        .out_obj
        .to_str()
        .is_some_and(contains_forbidden_path_char)
    {
        return Err(ImportError::InvalidGroomParam {
            field: "out_obj",
            detail: "path must not contain control or invisible characters".to_owned(),
        });
    }
    if request.out_json.as_os_str().is_empty() {
        return Err(ImportError::InvalidGroomParam {
            field: "out_json",
            detail: "path must not be empty".to_owned(),
        });
    }
    if request
        .out_json
        .to_str()
        .is_some_and(contains_forbidden_path_char)
    {
        return Err(ImportError::InvalidGroomParam {
            field: "out_json",
            detail: "path must not contain control or invisible characters".to_owned(),
        });
    }
    if request.out_obj == request.out_json {
        return Err(ImportError::InvalidGroomParam {
            field: "out_json",
            detail: "path must differ from out_obj".to_owned(),
        });
    }
    let lod_tier = match request.lod {
        0 => LodTier::Lod0,
        1 => LodTier::Lod1,
        2 => LodTier::Lod2,
        other => {
            return Err(ImportError::InvalidGroomParam {
                field: "lod",
                detail: format!("expected 0, 1, or 2, got {other}"),
            });
        }
    };

    let config = AnyHairConfig {
        guides: GuideConfig {
            master_guide_count: request.guide_count,
            ..GuideConfig::default()
        },
        ..AnyHairConfig::default()
    };
    config
        .guides
        .validate()
        .map_err(|err| ImportError::AnyHair(AnyHairError::from(err).to_string()))?;

    let scalp = ScalpProxy::uv_sphere(ScalpEllipsoid::default(), 10, 16);
    let solid = SolidHairMesh::synthetic_shell(&scalp, 0.025, config.guides.base_length);
    let flow = request.preset.build_flow_field();
    let groom = build_hair_groom(scalp, flow, Some(&solid), config)
        .map_err(|err| ImportError::AnyHair(err.to_string()))?;

    let selected_mesh = match lod_tier {
        LodTier::Lod0 => &groom.cards.lod0,
        LodTier::Lod1 => &groom.cards.lod1,
        LodTier::Lod2 => &groom.cards.lod2,
    };

    let obj_name = format!("any_hair_{}_{}", request.preset.as_str(), lod_tier.as_str());
    let obj_text = export_cards_obj(selected_mesh, &obj_name);
    let mut json_text =
        export_groom_manifest_json(&groom).map_err(|err| ImportError::AnyHair(err.to_string()))?;
    json_text.push('\n');

    ensure_parent_dir(&request.out_obj)?;
    ensure_parent_dir(&request.out_json)?;
    write_bytes_file(&request.out_obj, obj_text.as_bytes())?;
    write_bytes_file(&request.out_json, json_text.as_bytes())?;

    let obj_sha256 = sha256_bytes(obj_text.as_bytes());
    let json_sha256 = sha256_bytes(json_text.as_bytes());
    let manifest = build_groom_manifest(&groom);

    Ok(GroomHairReport {
        out_obj_path: request.out_obj.display().to_string(),
        out_json_path: request.out_json.display().to_string(),
        obj_sha256,
        json_sha256,
        obj_bytes: obj_text.len(),
        json_bytes: json_text.len(),
        preset: request.preset.as_str().to_owned(),
        lod: lod_tier.as_str().to_owned(),
        guide_count: manifest.master_guide_count,
        child_strand_count: manifest.child_strand_count,
        card_count: selected_mesh.card_count,
        vertex_count: selected_mesh.vertex_count(),
        triangle_count: selected_mesh.triangle_count(),
        min_recorded_clearance: manifest.min_recorded_clearance,
        tie_group_count: manifest.tie_group_count,
        manifest,
    })
}

/// Formats a [`GroomHairReport`] as pure-ASCII text.
#[must_use]
pub fn format_groom_hair_text(report: &GroomHairReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("preset: {}\n", report.preset));
    out.push_str(&format!("lod: {}\n", report.lod));
    out.push_str(&format!(
        "guides: master={} children={} tie_groups={} min_clearance_m={:.6}\n",
        report.guide_count,
        report.child_strand_count,
        report.tie_group_count,
        report.min_recorded_clearance
    ));
    out.push_str(&format!(
        "cards: count={} vertices={} triangles={}\n",
        report.card_count, report.vertex_count, report.triangle_count
    ));
    out.push_str(&format!(
        "wrote: {} bytes={} sha256={}\n",
        to_ascii_display(&report.out_obj_path),
        report.obj_bytes,
        report.obj_sha256
    ));
    out.push_str(&format!(
        "wrote: {} bytes={} sha256={}\n",
        to_ascii_display(&report.out_json_path),
        report.json_bytes,
        report.json_sha256
    ));
    out
}

/// Re-exports viewer slug normalization for callers building queries.
#[must_use]
pub fn canonical_slug(query: &str) -> String {
    normalize_viewer_slug(query)
}
