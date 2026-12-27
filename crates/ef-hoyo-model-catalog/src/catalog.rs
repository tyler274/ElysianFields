//! Offline Phoshco HoYoverse model catalog indexer with relaxed viewer slug
//! normalization, path-traversal-safe asset resolution, and pure-Rust SHA-256
//! digesting. Never accesses the network.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::classifier::{RigPhysicsExtraction, SemanticTag, extract_rig_physics};
use crate::pmx::parse_pmx;

/// Default local mirror directory placeholder for offline Phoshco HoYoverse model repos.
/// Override at runtime via `--mirror-root` or `HOYOVERSE_MODEL_MIRROR`.
pub const DEFAULT_MIRROR_ROOT: &str = "$HOYOVERSE_MODEL_MIRROR";

/// Supported game titles indexed from Phoshco JSON manifests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GameId {
    Hsr,
    Genshin,
    Zzz,
    Hna,
    WutheringWaves,
}

impl GameId {
    pub const ALL: [Self; 5] = [
        Self::Hsr,
        Self::Genshin,
        Self::Zzz,
        Self::Hna,
        Self::WutheringWaves,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hsr => "hsr",
            Self::Genshin => "genshin",
            Self::Zzz => "zzz",
            Self::Hna => "hna",
            Self::WutheringWaves => "wuwa",
        }
    }

    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Hsr => "Honkai: Star Rail",
            Self::Genshin => "Genshin Impact",
            Self::Zzz => "Zenless Zone Zero",
            Self::Hna => "Honkai: Nexus Anima",
            Self::WutheringWaves => "Wuthering Waves",
        }
    }

    #[must_use]
    pub const fn catalog_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Hsr => &["hsr/hsr.json", "hsr.json"],
            Self::Genshin => &["gi/genshin.json", "genshin/genshin.json", "genshin.json"],
            Self::Zzz => &["zzz/zzz.json", "zzz.json"],
            Self::Hna => &["hna/hna.json", "hna.json"],
            Self::WutheringWaves => &["ww/wuwa.json", "wuwa/wuwa.json", "wuwa.json"],
        }
    }

    #[must_use]
    pub const fn skin_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Hsr => &["hsr/skins.json"],
            Self::Genshin => &["gi/skins.json", "genshin/skins.json"],
            Self::Zzz => &["zzz/skins.json"],
            Self::Hna => &["hna/skins.json"],
            Self::WutheringWaves => &["ww/skins.json", "wuwa/skins.json"],
        }
    }

    #[must_use]
    pub const fn mirror_dir(self) -> &'static str {
        match self {
            Self::Hsr => "hsr",
            Self::Genshin => "gi",
            Self::Zzz => "zzz",
            Self::Hna => "hna",
            Self::WutheringWaves => "ww",
        }
    }
}

/// Errors produced when reading or parsing offline catalog manifests.
#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("failed to read catalog file {path}: {source}")]
    Io { path: String, source: io::Error },

    #[error("invalid JSON in {game} catalog ({source_label}): {source}")]
    Json {
        game: &'static str,
        source_label: String,
        source: serde_json::Error,
    },
}

/// Raw character entry matching Phoshco's `hsr.json` / `genshin.json` /
/// `zzz.json` / `hna.json` / `wuwa.json` / `skins.json` schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawPhoshcoCharacter {
    pub id: i64,
    pub name: String,
    #[serde(default, alias = "weaponType", alias = "weapon")]
    pub weapon_type: String,
    #[serde(default, alias = "attribute")]
    pub element: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub rarity: i32,
    #[serde(default)]
    pub region: Option<String>,
    pub directory: String,
    pub image: String,
    pub pmx: String,
    #[serde(default)]
    pub exception: bool,
}

/// Offline resolution metadata for a single local file asset (`.pmx` or portrait).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedAsset {
    pub path: Option<String>,
    pub exists: bool,
    pub byte_len: Option<u64>,
    pub sha256: Option<String>,
}

/// Resolved offline asset entry for a character or alternate skin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub game: GameId,
    pub is_skin: bool,
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub search_key: String,
    pub weapon_type: String,
    pub element: String,
    pub gender: String,
    pub rarity: i32,
    pub region: Option<String>,
    pub directory: String,
    pub pmx_file: String,
    pub portrait_file: String,
    pub exception: bool,
    pub pmx: ResolvedAsset,
    pub portrait: ResolvedAsset,
}

impl CatalogEntry {
    /// Matches a query against the entry's normalized viewer slug or relaxed
    /// search key (for example `drratio` or `kazuha` matching `kaedeharakazuha`).
    #[must_use]
    pub fn matches_query(&self, query: &str) -> bool {
        let needle = normalize_viewer_slug(query);
        if needle.is_empty() {
            return false;
        }
        self.slug == needle || self.search_key.contains(&needle)
    }
}

/// Summary counts across an indexed offline mirror.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogSummary {
    pub total_entries: usize,
    pub skin_entries: usize,
    pub present_pmx_count: usize,
    pub present_portrait_count: usize,
    pub by_game: BTreeMap<String, usize>,
}

/// Complete offline catalog index report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoyoverseCatalogIndex {
    pub mirror_root: String,
    pub entries: Vec<CatalogEntry>,
    pub missing_catalogs: Vec<String>,
    pub summary: CatalogSummary,
}

impl HoyoverseCatalogIndex {
    /// Finds the first entry whose exact viewer slug matches `query`.
    #[must_use]
    pub fn find_by_slug(&self, query: &str) -> Option<&CatalogEntry> {
        let needle = normalize_viewer_slug(query);
        self.entries.iter().find(|entry| entry.slug == needle)
    }

    /// Returns all entries matching `query` via exact slug or relaxed substring.
    #[must_use]
    pub fn find_all_matching(&self, query: &str) -> Vec<&CatalogEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.matches_query(query))
            .collect()
    }

    /// Returns all entries belonging to `game`.
    #[must_use]
    pub fn find_by_game(&self, game: GameId) -> Vec<&CatalogEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.game == game)
            .collect()
    }
}

/// Options controlling offline mirror indexing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogIndexOptions {
    pub compute_hashes: bool,
    pub include_skins: bool,
}

impl Default for CatalogIndexOptions {
    fn default() -> Self {
        Self {
            compute_hashes: true,
            include_skins: true,
        }
    }
}

fn decode_percent_spaces(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() && bytes[i + 1] == b'2' && bytes[i + 2] == b'0' {
            out.push(' ');
            i += 3;
            continue;
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Normalizes a character name or URL segment using Phoshco's viewer slug
/// rules: lowercase, remove periods, whitespace, and punctuation.
#[must_use]
pub fn normalize_viewer_slug(input: &str) -> String {
    decode_percent_spaces(input)
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect()
}

/// Produces a relaxed search key preserving ASCII alphanumeric characters for
/// fuzzy/substring lookup (matching `kaedeharakazuha` for `kazuha`).
#[must_use]
pub fn relaxed_search_key(input: &str) -> String {
    normalize_viewer_slug(input)
}

/// Parses a Phoshco character catalog JSON array without touching the filesystem.
pub fn parse_catalog_json(
    game: GameId,
    json: &str,
    is_skin: bool,
) -> Result<Vec<RawPhoshcoCharacter>, CatalogError> {
    let source_label = if is_skin {
        format!("{}/skins.json", game.as_str())
    } else {
        format!("{}/{}.json", game.as_str(), game.as_str())
    };
    serde_json::from_str(json).map_err(|source| CatalogError::Json {
        game: game.as_str(),
        source_label,
        source,
    })
}

/// Indexes all locally present Phoshco catalogs under `root` strictly offline.
pub fn index_mirror(
    root: &Path,
    options: CatalogIndexOptions,
) -> Result<HoyoverseCatalogIndex, CatalogError> {
    let mut entries = Vec::new();
    let mut missing_catalogs = Vec::new();

    for game in GameId::ALL {
        match find_existing_candidate(root, game.catalog_candidates()) {
            Some(path) => {
                let raw_list = read_catalog_file(game, &path)?;
                for raw in raw_list {
                    entries.push(resolve_entry(root, game, false, raw, options));
                }
            }
            None => {
                missing_catalogs.push(game.catalog_candidates()[0].to_owned());
            }
        }

        if options.include_skins
            && let Some(skin_path) = find_existing_candidate(root, game.skin_candidates())
        {
            let raw_skins = read_catalog_file(game, &skin_path)?;
            for raw in raw_skins {
                entries.push(resolve_entry(root, game, true, raw, options));
            }
        }
    }

    let mut by_game: BTreeMap<String, usize> = BTreeMap::new();
    let mut skin_entries = 0usize;
    let mut present_pmx_count = 0usize;
    let mut present_portrait_count = 0usize;

    for entry in &entries {
        *by_game.entry(entry.game.as_str().to_owned()).or_insert(0) += 1;
        if entry.is_skin {
            skin_entries += 1;
        }
        if entry.pmx.exists {
            present_pmx_count += 1;
        }
        if entry.portrait.exists {
            present_portrait_count += 1;
        }
    }

    let total_entries = entries.len();
    Ok(HoyoverseCatalogIndex {
        mirror_root: root.display().to_string(),
        entries,
        missing_catalogs,
        summary: CatalogSummary {
            total_entries,
            skin_entries,
            present_pmx_count,
            present_portrait_count,
            by_game,
        },
    })
}

fn find_existing_candidate(root: &Path, candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(|rel| root.join(rel))
        .find(|path| path.is_file())
}

fn read_catalog_file(game: GameId, path: &Path) -> Result<Vec<RawPhoshcoCharacter>, CatalogError> {
    let text = std::fs::read_to_string(path).map_err(|source| CatalogError::Io {
        path: path.display().to_string(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|source| CatalogError::Json {
        game: game.as_str(),
        source_label: path.display().to_string(),
        source,
    })
}

fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let rel = relative.trim().replace('\\', "/");
    if rel.is_empty() {
        return None;
    }
    let rel_path = Path::new(&rel);
    if rel_path.is_absolute() {
        return None;
    }
    let mut out = root.to_path_buf();
    for component in rel_path.components() {
        match component {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

fn resolve_pmx_candidates(root: &Path, game: GameId, directory: &str, pmx: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let dir_trim = directory.trim_matches('/');
    let pmx_trim = pmx.trim_matches('/');
    if dir_trim.is_empty() || pmx_trim.is_empty() {
        return out;
    }
    let combined = format!("{dir_trim}/{pmx_trim}");
    if let Some(p) = safe_join(root, &combined) {
        out.push(p);
    }
    let game_prefix = format!("{}/", game.mirror_dir());
    if !dir_trim.starts_with(&game_prefix) {
        let prefixed = format!("{}/{combined}", game.mirror_dir());
        if let Some(p) = safe_join(root, &prefixed) {
            out.push(p);
        }
    }
    out
}

fn resolve_portrait_candidates(root: &Path, game: GameId, image: &str) -> Vec<PathBuf> {
    let img_trim = image.trim_matches('/');
    if img_trim.is_empty() {
        return Vec::new();
    }
    let rels = [
        img_trim.to_owned(),
        format!("model-viewer/docs/res/assets/{img_trim}"),
        format!("model-viewer/res/assets/{img_trim}"),
        format!("{}/{img_trim}", game.mirror_dir()),
    ];
    rels.iter().filter_map(|rel| safe_join(root, rel)).collect()
}

fn probe_file(candidates: &[PathBuf], compute_hashes: bool) -> ResolvedAsset {
    let Some(first) = candidates.first() else {
        return ResolvedAsset {
            path: None,
            exists: false,
            byte_len: None,
            sha256: None,
        };
    };
    if let Some(existing) = candidates.iter().find(|p| p.is_file()) {
        let byte_len = std::fs::metadata(existing).ok().map(|m| m.len());
        let sha256 = if compute_hashes {
            sha256_file(existing).ok()
        } else {
            None
        };
        ResolvedAsset {
            path: Some(existing.display().to_string()),
            exists: true,
            byte_len,
            sha256,
        }
    } else {
        ResolvedAsset {
            path: Some(first.display().to_string()),
            exists: false,
            byte_len: None,
            sha256: None,
        }
    }
}

fn resolve_entry(
    root: &Path,
    game: GameId,
    is_skin: bool,
    raw: RawPhoshcoCharacter,
    options: CatalogIndexOptions,
) -> CatalogEntry {
    let pmx_candidates = resolve_pmx_candidates(root, game, &raw.directory, &raw.pmx);
    let portrait_candidates = resolve_portrait_candidates(root, game, &raw.image);

    let pmx = probe_file(&pmx_candidates, options.compute_hashes);
    let portrait = probe_file(&portrait_candidates, options.compute_hashes);

    let slug = normalize_viewer_slug(&raw.name);
    let search_key = relaxed_search_key(&raw.name);

    CatalogEntry {
        game,
        is_skin,
        id: raw.id,
        name: raw.name,
        slug,
        search_key,
        weapon_type: raw.weapon_type,
        element: raw.element,
        gender: raw.gender,
        rarity: raw.rarity,
        region: raw.region,
        directory: raw.directory,
        pmx_file: raw.pmx,
        portrait_file: raw.image,
        exception: raw.exception,
        pmx,
        portrait,
    }
}

// ---------------------------------------------------------------------------
// Deterministic cross-game fabric / garter / jiggle / rig benchmark helper.
// ---------------------------------------------------------------------------

/// Ordered list of semantic tags tracked in [`CrossGameBenchmarkReport`].
pub const BENCHMARK_SEMANTIC_TAGS: [SemanticTag; 8] = [
    SemanticTag::HosieryStockings,
    SemanticTag::GarterStrap,
    SemanticTag::LaceTrim,
    SemanticTag::SkindentationZone,
    SemanticTag::SoftTissueJiggle,
    SemanticTag::HairChain,
    SemanticTag::SkirtCloth,
    SemanticTag::AbyssalVoid,
];

/// Returns the canonical snake_case key for a [`SemanticTag`].
#[must_use]
pub const fn semantic_tag_key(tag: SemanticTag) -> &'static str {
    match tag {
        SemanticTag::HosieryStockings => "hosiery_stockings",
        SemanticTag::GarterStrap => "garter_strap",
        SemanticTag::LaceTrim => "lace_trim",
        SemanticTag::SkindentationZone => "skindentation_zone",
        SemanticTag::SoftTissueJiggle => "soft_tissue_jiggle",
        SemanticTag::HairChain => "hair_chain",
        SemanticTag::SkirtCloth => "skirt_cloth",
        SemanticTag::AbyssalVoid => "abyssal_void",
        SemanticTag::FaceStencil => "face_stencil",
        SemanticTag::EyeHighlight => "eye_highlight",
        SemanticTag::StandardBody => "standard_body",
    }
}

/// Offline mirror presence state for a single franchise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FranchiseMirrorStatus {
    Present,
    MissingMirror,
}

impl FranchiseMirrorStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::MissingMirror => "missing_mirror",
        }
    }
}

/// Aggregated hit counts for a single semantic tag across materials, bones,
/// rigid bodies, and distinct parsed models.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticTagStats {
    pub material_hits: usize,
    pub bone_hits: usize,
    pub rigid_body_hits: usize,
    pub models_with_tag: usize,
}

/// Per-franchise catalog and semantic physics/material benchmark summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FranchiseBenchmark {
    pub game: GameId,
    pub status: FranchiseMirrorStatus,
    pub expected_catalog: String,
    pub catalog_entries: usize,
    pub skin_entries: usize,
    pub present_pmx_count: usize,
    pub parsed_pmx_count: usize,
    pub failed_pmx_count: usize,
    pub total_vertices: usize,
    pub total_materials: usize,
    pub total_bones: usize,
    pub total_rigid_bodies: usize,
    pub total_spring_chains: usize,
    pub total_collider_proxies: usize,
    pub total_garter_straps: usize,
    pub total_jiggle_groups: usize,
    pub total_skindentation_zones: usize,
    pub total_abyssal_void_materials: usize,
    pub semantic_tags: BTreeMap<String, SemanticTagStats>,
}

impl FranchiseBenchmark {
    fn new(game: GameId) -> Self {
        let mut semantic_tags = BTreeMap::new();
        for tag in BENCHMARK_SEMANTIC_TAGS {
            semantic_tags.insert(
                semantic_tag_key(tag).to_owned(),
                SemanticTagStats::default(),
            );
        }
        Self {
            game,
            status: FranchiseMirrorStatus::MissingMirror,
            expected_catalog: game.catalog_candidates()[0].to_owned(),
            catalog_entries: 0,
            skin_entries: 0,
            present_pmx_count: 0,
            parsed_pmx_count: 0,
            failed_pmx_count: 0,
            total_vertices: 0,
            total_materials: 0,
            total_bones: 0,
            total_rigid_bodies: 0,
            total_spring_chains: 0,
            total_collider_proxies: 0,
            total_garter_straps: 0,
            total_jiggle_groups: 0,
            total_skindentation_zones: 0,
            total_abyssal_void_materials: 0,
            semantic_tags,
        }
    }
}

/// Cross-franchise aggregate counts computed across all entries in
/// [`CrossGameBenchmarkReport::franchises`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossGameBenchmarkTotals {
    pub present_franchises: usize,
    pub missing_franchises: usize,
    pub catalog_entries: usize,
    pub skin_entries: usize,
    pub present_pmx_count: usize,
    pub parsed_pmx_count: usize,
    pub failed_pmx_count: usize,
    pub total_vertices: usize,
    pub total_materials: usize,
    pub total_bones: usize,
    pub total_rigid_bodies: usize,
    pub total_spring_chains: usize,
    pub total_collider_proxies: usize,
    pub total_garter_straps: usize,
    pub total_jiggle_groups: usize,
    pub total_skindentation_zones: usize,
    pub total_abyssal_void_materials: usize,
    pub semantic_tags: BTreeMap<String, SemanticTagStats>,
}

/// Deterministic cross-game fabric, garter, jiggle, and rig benchmark report
/// covering HSR, Genshin Impact, ZZZ, HNA, and Wuthering Waves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossGameBenchmarkReport {
    pub mirror_root: String,
    pub franchises: BTreeMap<String, FranchiseBenchmark>,
    pub totals: CrossGameBenchmarkTotals,
}

impl CrossGameBenchmarkReport {
    /// Creates an empty report pre-populated with all 5 franchises marked
    /// [`FranchiseMirrorStatus::MissingMirror`] and all 8 benchmark semantic
    /// tags initialized to zero.
    #[must_use]
    pub fn new(mirror_root: impl Into<String>) -> Self {
        let mut franchises = BTreeMap::new();
        for game in GameId::ALL {
            franchises.insert(game.as_str().to_owned(), FranchiseBenchmark::new(game));
        }
        let mut report = Self {
            mirror_root: mirror_root.into(),
            franchises,
            totals: CrossGameBenchmarkTotals::default(),
        };
        report.finalize_totals();
        report
    }

    /// Initializes franchise mirror status and catalog counts from an indexed
    /// [`HoyoverseCatalogIndex`].
    #[must_use]
    pub fn from_index(index: &HoyoverseCatalogIndex) -> Self {
        let mut report = Self::new(index.mirror_root.clone());
        report.record_catalog_index(index);
        report.finalize_totals();
        report
    }

    /// Records franchise presence and catalog counts from `index`.
    pub fn record_catalog_index(&mut self, index: &HoyoverseCatalogIndex) {
        for game in GameId::ALL {
            let entry = self
                .franchises
                .entry(game.as_str().to_owned())
                .or_insert_with(|| FranchiseBenchmark::new(game));
            let is_missing = index
                .missing_catalogs
                .iter()
                .any(|missing| game.catalog_candidates().contains(&missing.as_str()));
            entry.status = if is_missing {
                FranchiseMirrorStatus::MissingMirror
            } else {
                FranchiseMirrorStatus::Present
            };
            entry.catalog_entries = 0;
            entry.skin_entries = 0;
            entry.present_pmx_count = 0;
        }

        for item in &index.entries {
            let entry = self
                .franchises
                .entry(item.game.as_str().to_owned())
                .or_insert_with(|| FranchiseBenchmark::new(item.game));
            entry.status = FranchiseMirrorStatus::Present;
            entry.catalog_entries += 1;
            if item.is_skin {
                entry.skin_entries += 1;
            }
            if item.pmx.exists {
                entry.present_pmx_count += 1;
            }
        }
    }

    /// Records one parsed model's vertex count and [`RigPhysicsExtraction`]
    /// into the corresponding franchise bucket.
    pub fn record_model_extraction(
        &mut self,
        game: GameId,
        vertex_count: usize,
        extraction: &RigPhysicsExtraction,
    ) {
        let bucket = self
            .franchises
            .entry(game.as_str().to_owned())
            .or_insert_with(|| FranchiseBenchmark::new(game));
        bucket.status = FranchiseMirrorStatus::Present;
        bucket.parsed_pmx_count += 1;
        bucket.total_vertices += vertex_count;
        bucket.total_materials += extraction.materials.len();
        bucket.total_bones += extraction.bones.len();
        bucket.total_rigid_bodies += extraction.rigid_bodies.len();
        bucket.total_spring_chains += extraction.spring_chains.len();
        bucket.total_collider_proxies += extraction.collider_proxies.len();
        bucket.total_garter_straps += extraction.garter_straps.len();
        bucket.total_jiggle_groups += extraction.jiggle_groups.len();
        bucket.total_skindentation_zones += extraction.skindentation_zones.len();
        bucket.total_abyssal_void_materials += extraction.abyssal_void_materials.len();

        let mut seen_tags: BTreeSet<SemanticTag> = BTreeSet::new();

        for mat in &extraction.materials {
            for &tag in &mat.tags {
                if BENCHMARK_SEMANTIC_TAGS.contains(&tag) {
                    let key = semantic_tag_key(tag);
                    if let Some(stats) = bucket.semantic_tags.get_mut(key) {
                        stats.material_hits += 1;
                    }
                    seen_tags.insert(tag);
                }
            }
        }
        for bone in &extraction.bones {
            for &tag in &bone.tags {
                if BENCHMARK_SEMANTIC_TAGS.contains(&tag) {
                    let key = semantic_tag_key(tag);
                    if let Some(stats) = bucket.semantic_tags.get_mut(key) {
                        stats.bone_hits += 1;
                    }
                    seen_tags.insert(tag);
                }
            }
        }
        for rb in &extraction.rigid_bodies {
            for &tag in &rb.tags {
                if BENCHMARK_SEMANTIC_TAGS.contains(&tag) {
                    let key = semantic_tag_key(tag);
                    if let Some(stats) = bucket.semantic_tags.get_mut(key) {
                        stats.rigid_body_hits += 1;
                    }
                    seen_tags.insert(tag);
                }
            }
        }
        for tag in seen_tags {
            let key = semantic_tag_key(tag);
            if let Some(stats) = bucket.semantic_tags.get_mut(key) {
                stats.models_with_tag += 1;
            }
        }
    }

    /// Records a model read or parse failure without aborting the benchmark.
    pub fn record_model_failure(&mut self, game: GameId) {
        let bucket = self
            .franchises
            .entry(game.as_str().to_owned())
            .or_insert_with(|| FranchiseBenchmark::new(game));
        bucket.failed_pmx_count += 1;
    }

    /// Recomputes deterministic aggregate [`CrossGameBenchmarkTotals`] from all
    /// per-franchise buckets.
    pub fn finalize_totals(&mut self) {
        let mut totals = CrossGameBenchmarkTotals::default();
        for tag in BENCHMARK_SEMANTIC_TAGS {
            totals.semantic_tags.insert(
                semantic_tag_key(tag).to_owned(),
                SemanticTagStats::default(),
            );
        }
        for franchise in self.franchises.values() {
            match franchise.status {
                FranchiseMirrorStatus::Present => totals.present_franchises += 1,
                FranchiseMirrorStatus::MissingMirror => totals.missing_franchises += 1,
            }
            totals.catalog_entries += franchise.catalog_entries;
            totals.skin_entries += franchise.skin_entries;
            totals.present_pmx_count += franchise.present_pmx_count;
            totals.parsed_pmx_count += franchise.parsed_pmx_count;
            totals.failed_pmx_count += franchise.failed_pmx_count;
            totals.total_vertices += franchise.total_vertices;
            totals.total_materials += franchise.total_materials;
            totals.total_bones += franchise.total_bones;
            totals.total_rigid_bodies += franchise.total_rigid_bodies;
            totals.total_spring_chains += franchise.total_spring_chains;
            totals.total_collider_proxies += franchise.total_collider_proxies;
            totals.total_garter_straps += franchise.total_garter_straps;
            totals.total_jiggle_groups += franchise.total_jiggle_groups;
            totals.total_skindentation_zones += franchise.total_skindentation_zones;
            totals.total_abyssal_void_materials += franchise.total_abyssal_void_materials;

            for (key, stats) in &franchise.semantic_tags {
                let agg = totals.semantic_tags.entry(key.clone()).or_default();
                agg.material_hits += stats.material_hits;
                agg.bone_hits += stats.bone_hits;
                agg.rigid_body_hits += stats.rigid_body_hits;
                agg.models_with_tag += stats.models_with_tag;
            }
        }
        self.totals = totals;
    }

    /// Returns the benchmark bucket for `game`, if present.
    #[must_use]
    pub fn franchise(&self, game: GameId) -> Option<&FranchiseBenchmark> {
        self.franchises.get(game.as_str())
    }
}

/// Runs an offline cross-game PMX benchmark over all present catalogs under
/// `root`. Missing franchise mirrors (such as an absent `ww/` directory) are
/// recorded gracefully as [`FranchiseMirrorStatus::MissingMirror`].
pub fn benchmark_mirror(
    root: &Path,
    options: CatalogIndexOptions,
) -> Result<CrossGameBenchmarkReport, CatalogError> {
    benchmark_mirror_with_limit(root, options, None)
}

/// Runs a deterministic offline cross-game PMX benchmark with an optional
/// per-franchise model parsing cap. Entries are sorted by
/// `(game, is_skin, slug, id)` before the cap is applied.
pub fn benchmark_mirror_with_limit(
    root: &Path,
    options: CatalogIndexOptions,
    max_models_per_game: Option<usize>,
) -> Result<CrossGameBenchmarkReport, CatalogError> {
    let index = index_mirror(root, options)?;
    let mut report = CrossGameBenchmarkReport::from_index(&index);

    let mut present_entries: Vec<&CatalogEntry> =
        index.entries.iter().filter(|e| e.pmx.exists).collect();
    present_entries.sort_by(|a, b| {
        a.game
            .cmp(&b.game)
            .then_with(|| a.is_skin.cmp(&b.is_skin))
            .then_with(|| a.slug.cmp(&b.slug))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut parsed_per_game: BTreeMap<GameId, usize> = BTreeMap::new();
    for entry in present_entries {
        if let Some(limit) = max_models_per_game {
            let count = parsed_per_game.entry(entry.game).or_insert(0);
            if *count >= limit {
                continue;
            }
            *count += 1;
        }
        let Some(pmx_path) = entry.pmx.path.as_deref() else {
            report.record_model_failure(entry.game);
            continue;
        };
        let Ok(bytes) = std::fs::read(pmx_path) else {
            report.record_model_failure(entry.game);
            continue;
        };
        let Ok(model) = parse_pmx(&bytes) else {
            report.record_model_failure(entry.game);
            continue;
        };
        let extraction = extract_rig_physics(&model);
        report.record_model_extraction(entry.game, model.vertices.len(), &extraction);
    }

    report.finalize_totals();
    Ok(report)
}

// ---------------------------------------------------------------------------
// Pure-Rust FIPS 180-4 SHA-256 (streaming, zero external dependencies).
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_bytes: u64,
}

impl Sha256 {
    const fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buffer: [0u8; 64],
            buffer_len: 0,
            total_bytes: 0,
        }
    }

    fn update(&mut self, mut input: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(input.len() as u64);

        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(input.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&input[..take]);
            self.buffer_len += take;
            input = &input[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }

        while input.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&input[..64]);
            self.compress(&block);
            input = &input[64..];
        }

        if !input.is_empty() {
            self.buffer[..input.len()].copy_from_slice(input);
            self.buffer_len = input.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_bytes.wrapping_mul(8);
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;

        if self.buffer_len > 56 {
            for byte in &mut self.buffer[self.buffer_len..64] {
                *byte = 0;
            }
            let block = self.buffer;
            self.compress(&block);
            self.buffer_len = 0;
        }

        for byte in &mut self.buffer[self.buffer_len..56] {
            *byte = 0;
        }
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            for byte in word.to_be_bytes() {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                hex.push(HEX[(byte >> 4) as usize] as char);
                hex.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
        hex
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().enumerate().take(16) {
            let j = i * 4;
            *word = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

/// Computes the lowercase hex SHA-256 digest of an in-memory byte slice.
#[must_use]
pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize_hex()
}

/// Streams a file in 64 KiB chunks and returns its lowercase hex SHA-256 digest.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hasher.finalize_hex())
}
