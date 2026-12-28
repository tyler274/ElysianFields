//! Offline gemstone design catalog, SHA-256 deduplicated manifest schema,
//! built-in clean-room reference cuts, inspection, raytraced analysis, OBJ
//! export, and merit-function crown/pavilion optimization.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use bevy_gemcut_core::format::{
    GemDesign, GemFormatError, parse_asc, parse_gcs, parse_gem_binary, serialize_asc,
};
use bevy_gemcut_core::geometry::{GemGeometryError, GemMesh, build_gem_mesh};
use bevy_gemcut_core::optics::{
    MineralKind, MineralProfile, OpticalMetrics, RaytraceConfig, trace_gem_optics,
};
use bevy_gemcut_core::optimizer::{
    MeritWeights, OptimizationConfig, OptimizationResult, optimize_crown_pavilion_angles,
};
use bevy_gemcut_core::{PresetCut, export_obj};
use ef_hoyo_model_catalog::sha256_bytes;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current JSON schema version for persisted [`CatalogManifest`] files.
pub const CATALOG_SCHEMA_VERSION: &str = "1.0";

/// Maximum manifest JSON file size accepted by [`CatalogManifest::load_json`] (16 MiB).
pub const MAX_CATALOG_JSON_BYTES: u64 = 16 * 1024 * 1024;

/// Maximum individual design file size accepted during ingest/load (4 MiB).
pub const MAX_DESIGN_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Maximum directory recursion depth during [`CatalogManifest::scan_directory`].
pub const MAX_SCAN_DEPTH: usize = 16;

/// Default license recorded for built-in procedural reference cuts.
pub const BUILTIN_LICENSE: &str = "MIT OR Apache-2.0";

/// Default attribution recorded for built-in procedural reference cuts.
pub const BUILTIN_ATTRIBUTION: &str = "Clean-room procedural reference cut bundled in workspace";

/// Default author recorded for built-in procedural reference cuts.
pub const BUILTIN_AUTHOR: &str = "bevy-gemcut-core";

/// Supported gemstone diagram file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesignFormat {
    Asc,
    Gem,
    Gcs,
}

impl DesignFormat {
    /// Infers a design format from a file path extension.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "asc" => Some(Self::Asc),
            "gem" => Some(Self::Gem),
            "gcs" => Some(Self::Gcs),
            _ => None,
        }
    }

    /// Lowercase canonical file extension without leading dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Gem => "gem",
            Self::Gcs => "gcs",
        }
    }
}

/// Errors produced by catalog indexing, lookup, parsing, or export operations.
#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("design not found in built-in presets, catalog, or local filesystem: {0}")]
    NotFound(String),
    #[error("unsupported design format for path: {0}")]
    UnsupportedFormat(String),
    #[error("unknown mineral preset: {0}")]
    UnknownMineral(String),
    #[error("invalid catalog parameter: {0}")]
    InvalidParam(String),
    #[error("design parse error: {0}")]
    Format(#[from] GemFormatError),
    #[error("geometry build error: {0}")]
    Geometry(#[from] GemGeometryError),
    #[error("json serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

/// Compact optical performance summary aligned with catalog JSON schemas.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OpticalSummary {
    /// Isotropic upper-hemisphere light return fraction in `[0.0, 1.0]`.
    pub iso: f64,
    /// Cosine-weighted upper-hemisphere light return fraction in `[0.0, 1.0]`.
    pub cos: f64,
    /// Spectral exit-angle dispersion metric (fire) in `[0.0, 1.0]`.
    pub fire: f64,
    /// Scintillation contrast metric in `[0.0, 1.0]`.
    pub scint: f64,
    /// Pavilion light-leakage windowing fraction in `[0.0, 1.0]`.
    pub window: f64,
    /// Total primary ray-wavelength evaluations performed.
    pub rays_traced: usize,
}

fn sanitize_unit_f64(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl From<OpticalMetrics> for OpticalSummary {
    fn from(m: OpticalMetrics) -> Self {
        Self {
            iso: sanitize_unit_f64(m.iso_brightness),
            cos: sanitize_unit_f64(m.cos_brightness),
            fire: sanitize_unit_f64(m.fire),
            scint: sanitize_unit_f64(m.scintillation),
            window: sanitize_unit_f64(m.windowing),
            rays_traced: m.rays_traced,
        }
    }
}

/// Metadata supplied when ingesting an external `.asc`, `.gem`, or `.gcs` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestMetadata {
    pub id: Option<String>,
    pub title: Option<String>,
    pub source_path: Option<String>,
    pub license: String,
    pub attribution: String,
    pub author: String,
    pub tags: Vec<String>,
}

impl Default for IngestMetadata {
    fn default() -> Self {
        Self {
            id: None,
            title: None,
            source_path: None,
            license: "unknown".to_owned(),
            attribution: "local-offline-import".to_owned(),
            author: "unknown".to_owned(),
            tags: Vec::new(),
        }
    }
}

/// Indexed catalog entry for a single unique gemstone design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogRecord {
    pub id: String,
    pub title: String,
    pub format: DesignFormat,
    /// Lowercase hex SHA-256 of the raw source design bytes (used for deduplication).
    pub sha256: String,
    pub source_path: Option<String>,
    pub license: String,
    pub attribution: String,
    pub author: String,
    pub symmetry_fold: u32,
    pub symmetry_mirror: bool,
    pub gear: u32,
    pub refractive_index: f64,
    pub facet_count: usize,
    pub volume_mm3: f64,
    pub lw_ratio: f64,
    pub hw_ratio: f64,
    pub is_watertight: bool,
    pub recommended_mineral: String,
    pub optics: OpticalSummary,
    pub tags: Vec<String>,
}

/// Summary returned after scanning a local directory into a [`CatalogManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryIngestReport {
    pub scanned_files: usize,
    pub added_records: usize,
    pub deduplicated_skips: usize,
    pub failed_files: usize,
    pub errors: Vec<String>,
}

/// Persistent offline catalog manifest deduplicated by SHA-256 digest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogManifest {
    pub schema_version: String,
    pub records: Vec<CatalogRecord>,
}

impl Default for CatalogManifest {
    fn default() -> Self {
        Self {
            schema_version: CATALOG_SCHEMA_VERSION.to_owned(),
            records: Vec::new(),
        }
    }
}

impl CatalogManifest {
    /// Creates an empty manifest with the current schema version.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts `record` if no existing record carries the same `sha256` digest.
    ///
    /// Returns `true` when inserted, or `false` when deduplicated.
    pub fn insert_dedup(&mut self, record: CatalogRecord) -> bool {
        if self.records.iter().any(|r| r.sha256 == record.sha256) {
            return false;
        }
        self.records.push(record);
        true
    }

    /// Finds a record by exact ID, full SHA-256, or unique SHA-256 prefix (`>= 8` hex chars).
    #[must_use]
    pub fn find(&self, key: &str) -> Option<&CatalogRecord> {
        let needle = key.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return None;
        }
        if let Some(rec) = self
            .records
            .iter()
            .find(|r| r.id.to_ascii_lowercase() == needle || r.sha256 == needle)
        {
            return Some(rec);
        }
        if needle.len() >= 8 {
            let mut matches = self
                .records
                .iter()
                .filter(|r| r.sha256.starts_with(&needle));
            let first = matches.next()?;
            if matches.next().is_none() {
                return Some(first);
            }
        }
        None
    }

    /// Parses raw design bytes, computes geometry and optical metrics, hashes the
    /// payload with SHA-256, and inserts the entry if not already present.
    pub fn ingest_bytes(
        &mut self,
        bytes: &[u8],
        format: DesignFormat,
        meta: IngestMetadata,
    ) -> Result<(CatalogRecord, bool), CatalogError> {
        let sha256 = sha256_bytes(bytes);
        let design = parse_design_bytes(bytes, format)?;
        let mesh = build_gem_mesh(&design)?;
        let mineral = nearest_mineral_for_ri(design.refractive_index);
        let optics = OpticalSummary::from(trace_gem_optics(&mesh, &mineral, &default_index_rt()));

        let id = meta
            .id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                design
                    .title
                    .as_deref()
                    .map(slugify_ascii)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| format!("cut_{}", &sha256[..12]));
        let title = meta
            .title
            .filter(|s| !s.trim().is_empty())
            .or_else(|| design.title.clone())
            .or_else(|| design.headers.first().cloned())
            .unwrap_or_else(|| id.clone());

        let record = CatalogRecord {
            id: to_ascii_display(&id),
            title: to_ascii_display(&title),
            format,
            sha256,
            source_path: meta.source_path.map(|s| to_ascii_display(&s)),
            license: to_ascii_display(&meta.license),
            attribution: to_ascii_display(&meta.attribution),
            author: to_ascii_display(&meta.author),
            symmetry_fold: design.symmetry.fold,
            symmetry_mirror: design.symmetry.mirror,
            gear: design.gear,
            refractive_index: design.refractive_index,
            facet_count: mesh.metrics.face_count,
            volume_mm3: mesh.metrics.volume_mm3,
            lw_ratio: mesh.metrics.lw_ratio,
            hw_ratio: mesh.metrics.hw_ratio,
            is_watertight: mesh.metrics.is_watertight,
            recommended_mineral: to_ascii_display(mineral.name),
            optics,
            tags: meta
                .tags
                .into_iter()
                .map(|t| to_ascii_display(&t))
                .collect(),
        };

        let inserted = self.insert_dedup(record.clone());
        Ok((record, inserted))
    }

    /// Deterministically scans `dir` offline for `.asc`, `.gem`, and `.gcs` files
    /// and merges unique designs into this manifest.
    pub fn scan_directory(
        &mut self,
        dir: &Path,
        default_license: &str,
        default_attribution: &str,
        default_author: &str,
    ) -> Result<DirectoryIngestReport, CatalogError> {
        let mut files = Vec::new();
        collect_design_files(dir, 0, &mut files)?;
        files.sort();

        let mut report = DirectoryIngestReport {
            scanned_files: files.len(),
            added_records: 0,
            deduplicated_skips: 0,
            failed_files: 0,
            errors: Vec::new(),
        };

        for path in files {
            let Some(format) = DesignFormat::from_path(&path) else {
                continue;
            };
            if let Ok(meta) = fs::metadata(&path)
                && meta.len() > MAX_DESIGN_FILE_BYTES
            {
                report.failed_files += 1;
                report.errors.push(to_ascii_display(&format!(
                    "{}: file size {} exceeds limit {} bytes",
                    path.display(),
                    meta.len(),
                    MAX_DESIGN_FILE_BYTES
                )));
                continue;
            }
            let bytes = match fs::read(&path) {
                Ok(b) => b,
                Err(err) => {
                    report.failed_files += 1;
                    report
                        .errors
                        .push(to_ascii_display(&format!("{}: {err}", path.display())));
                    continue;
                }
            };
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(slugify_ascii)
                .filter(|s| !s.is_empty());
            let meta = IngestMetadata {
                id: stem,
                title: None,
                source_path: Some(path.display().to_string()),
                license: default_license.to_owned(),
                attribution: default_attribution.to_owned(),
                author: default_author.to_owned(),
                tags: vec!["local".to_owned()],
            };
            match self.ingest_bytes(&bytes, format, meta) {
                Ok((_, true)) => report.added_records += 1,
                Ok((_, false)) => report.deduplicated_skips += 1,
                Err(err) => {
                    report.failed_files += 1;
                    report
                        .errors
                        .push(to_ascii_display(&format!("{}: {err}", path.display())));
                }
            }
        }
        Ok(report)
    }

    /// Loads a manifest from a JSON file on disk.
    pub fn load_json(path: &Path) -> Result<Self, CatalogError> {
        let meta = fs::metadata(path).map_err(|source| CatalogError::Io {
            path: to_ascii_display(&path.display().to_string()),
            source,
        })?;
        if meta.len() > MAX_CATALOG_JSON_BYTES {
            return Err(CatalogError::InvalidParam(format!(
                "catalog manifest size {} exceeds limit {} bytes",
                meta.len(),
                MAX_CATALOG_JSON_BYTES
            )));
        }
        let text = fs::read_to_string(path).map_err(|source| CatalogError::Io {
            path: to_ascii_display(&path.display().to_string()),
            source,
        })?;
        let manifest: Self = serde_json::from_str(&text)?;
        Ok(manifest)
    }

    /// Persists the manifest as pretty-printed JSON.
    pub fn save_json(&self, path: &Path) -> Result<(), CatalogError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| CatalogError::Io {
                path: to_ascii_display(&parent.display().to_string()),
                source,
            })?;
        }
        let text = serde_json::to_string_pretty(self)?;
        fs::write(path, text).map_err(|source| CatalogError::Io {
            path: to_ascii_display(&path.display().to_string()),
            source,
        })
    }

    /// Returns records optionally filtered by tag and minimum facet count.
    #[must_use]
    pub fn filter(&self, tag: Option<&str>, min_facets: Option<usize>) -> Vec<&CatalogRecord> {
        let tag_needle = tag.map(|t| t.trim().to_ascii_lowercase());
        self.records
            .iter()
            .filter(|rec| {
                if let Some(min_f) = min_facets
                    && rec.facet_count < min_f
                {
                    return false;
                }
                if let Some(ref tn) = tag_needle
                    && !tn.is_empty()
                    && !rec.tags.iter().any(|t| t.to_ascii_lowercase() == *tn)
                {
                    return false;
                }
                true
            })
            .collect()
    }
}

/// Builds the complete built-in catalog containing all 12 clean-room reference
/// cuts from `bevy-gemcut-core::PresetCut::ALL`.
pub fn build_reference_catalog() -> Result<CatalogManifest, CatalogError> {
    let mut manifest = CatalogManifest::new();
    for preset in PresetCut::ALL {
        let asc = preset.to_asc();
        let meta = IngestMetadata {
            id: Some(preset.id().to_owned()),
            title: Some(preset.display_name().to_owned()),
            source_path: Some(format!("builtin://presets/{}.asc", preset.id())),
            license: BUILTIN_LICENSE.to_owned(),
            attribution: BUILTIN_ATTRIBUTION.to_owned(),
            author: BUILTIN_AUTHOR.to_owned(),
            tags: preset_tags(preset),
        };
        let _ = manifest.ingest_bytes(asc.as_bytes(), DesignFormat::Asc, meta)?;
    }
    Ok(manifest)
}

/// Detailed structural inspection report for a single gemstone design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InspectReport {
    pub id: String,
    pub title: String,
    pub format: DesignFormat,
    pub sha256: String,
    pub gear: u32,
    pub offset: f64,
    pub symmetry_fold: u32,
    pub symmetry_mirror: bool,
    pub refractive_index: f64,
    pub tier_count: usize,
    pub facet_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub length_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub lw_ratio: f64,
    pub hw_ratio: f64,
    pub tw_ratio: f64,
    pub volume_mm3: f64,
    pub is_watertight: bool,
    pub is_bounded: bool,
    pub headers: Vec<String>,
    pub notes: Vec<String>,
}

/// Full optical raytracing report for a gemstone design and mineral profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzeReport {
    pub id: String,
    pub title: String,
    pub sha256: String,
    pub mineral: String,
    pub mineral_ri: f64,
    pub dispersion: f64,
    pub specific_gravity: f64,
    pub carat_weight: f64,
    pub critical_angle_deg: f64,
    pub facet_count: usize,
    pub is_watertight: bool,
    pub optics: OpticalSummary,
    pub merit_score: f64,
}

/// Summary and payload returned by Wavefront `.obj` export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjExportReport {
    pub id: String,
    pub object_name: String,
    pub sha256: String,
    pub vertex_count: usize,
    pub normal_count: usize,
    pub triangle_count: usize,
    pub obj_bytes: usize,
    pub obj_sha256: String,
    pub obj_text: String,
}

/// Result report returned by crown/pavilion merit-function optimization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptimizeReport {
    pub id: String,
    pub mineral: String,
    pub initial_score: f64,
    pub final_score: f64,
    pub crown_delta_deg: f64,
    pub pavilion_delta_deg: f64,
    pub evaluations: usize,
    pub initial_optics: OpticalSummary,
    pub final_optics: OpticalSummary,
    pub optimized_asc: String,
    pub optimized_sha256: String,
}

/// Parses raw bytes into a [`GemDesign`] using the specified format.
pub fn parse_design_bytes(bytes: &[u8], format: DesignFormat) -> Result<GemDesign, CatalogError> {
    match format {
        DesignFormat::Asc => {
            let text = std::str::from_utf8(bytes).map_err(|err| {
                CatalogError::InvalidParam(format!("invalid UTF-8 in .asc input: {err}"))
            })?;
            Ok(parse_asc(text)?)
        }
        DesignFormat::Gem => Ok(parse_gem_binary(bytes)?),
        DesignFormat::Gcs => {
            let text = std::str::from_utf8(bytes).map_err(|err| {
                CatalogError::InvalidParam(format!("invalid UTF-8 in .gcs input: {err}"))
            })?;
            Ok(parse_gcs(text)?)
        }
    }
}

/// Resolves a mineral optical profile by case-insensitive name or alias.
pub fn resolve_mineral(name: &str) -> Result<MineralProfile, CatalogError> {
    let key = name.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    let kind = match key.as_str() {
        "diamond" | "dia" => MineralKind::Diamond,
        "corundum" | "sapphire" | "ruby" => MineralKind::Corundum,
        "quartz" | "rock_crystal" | "amethyst" | "citrine" => MineralKind::Quartz,
        "emerald" | "beryl" => MineralKind::Emerald,
        "garnet" | "almandine" | "pyrope" => MineralKind::Garnet,
        "zircon" => MineralKind::Zircon,
        "sphene" | "titanite" => MineralKind::Sphene,
        "moissanite" => MineralKind::Moissanite,
        "yag" => MineralKind::Yag,
        "cubic_zirconia" | "cz" => MineralKind::CubicZirconia,
        "tourmaline" => MineralKind::Tourmaline,
        "tanzanite" | "zoisite" => MineralKind::Tanzanite,
        _ => return Err(CatalogError::UnknownMineral(to_ascii_display(name))),
    };
    Ok(MineralProfile::from_kind(kind))
}

/// Inspects a built-in preset ID, catalog entry, or local `.asc`/`.gem`/`.gcs` file.
pub fn inspect_cut(
    target: &str,
    catalog: Option<&CatalogManifest>,
) -> Result<InspectReport, CatalogError> {
    let resolved = resolve_design_target(target, catalog)?;
    let mesh = build_gem_mesh(&resolved.design)?;
    Ok(InspectReport {
        id: resolved.id,
        title: resolved.title,
        format: resolved.format,
        sha256: resolved.sha256,
        gear: resolved.design.gear,
        offset: resolved.design.offset,
        symmetry_fold: resolved.design.symmetry.fold,
        symmetry_mirror: resolved.design.symmetry.mirror,
        refractive_index: resolved.design.refractive_index,
        tier_count: resolved.design.tiers.len(),
        facet_count: mesh.metrics.face_count,
        vertex_count: mesh.metrics.vertex_count,
        triangle_count: mesh.indices.len() / 3,
        length_mm: mesh.metrics.length_mm,
        width_mm: mesh.metrics.width_mm,
        height_mm: mesh.metrics.height_mm,
        lw_ratio: mesh.metrics.lw_ratio,
        hw_ratio: mesh.metrics.hw_ratio,
        tw_ratio: mesh.metrics.tw_ratio,
        volume_mm3: mesh.metrics.volume_mm3,
        is_watertight: mesh.metrics.is_watertight,
        is_bounded: mesh.metrics.is_bounded,
        headers: resolved
            .design
            .headers
            .iter()
            .map(|h| to_ascii_display(h))
            .collect(),
        notes: resolved
            .design
            .notes
            .iter()
            .map(|n| to_ascii_display(n))
            .collect(),
    })
}

/// Runs deterministic CPU spectral raytracing for a target design and mineral.
pub fn analyze_cut(
    target: &str,
    mineral_name: &str,
    grid_res: usize,
    spectral_samples: usize,
    catalog: Option<&CatalogManifest>,
) -> Result<AnalyzeReport, CatalogError> {
    let resolved = resolve_design_target(target, catalog)?;
    let mineral = resolve_mineral(mineral_name)?;
    let mesh = build_gem_mesh(&resolved.design)?;
    let cfg = RaytraceConfig {
        grid_res: grid_res.clamp(4, 64),
        max_bounces: 16,
        spectral_samples: spectral_samples.clamp(1, 11),
        tilt_angles_deg: vec![0.0, 5.0, 10.0, 15.0],
    };
    let metrics = trace_gem_optics(&mesh, &mineral, &cfg);
    let merit_score = bevy_gemcut_core::compute_merit_score(&metrics, &MeritWeights::default());

    Ok(AnalyzeReport {
        id: resolved.id,
        title: resolved.title,
        sha256: resolved.sha256,
        mineral: to_ascii_display(mineral.name),
        mineral_ri: mineral.refractive_index,
        dispersion: mineral.dispersion,
        specific_gravity: mineral.specific_gravity,
        carat_weight: mesh.metrics.carat_weight(mineral.specific_gravity),
        critical_angle_deg: mineral.critical_angle_rad().to_degrees(),
        facet_count: mesh.metrics.face_count,
        is_watertight: mesh.metrics.is_watertight,
        optics: OpticalSummary::from(metrics),
        merit_score,
    })
}

/// Exports a target design as a sharp-normal Wavefront `.obj` mesh.
pub fn export_cut_obj(
    target: &str,
    object_name: Option<&str>,
    catalog: Option<&CatalogManifest>,
) -> Result<ObjExportReport, CatalogError> {
    let resolved = resolve_design_target(target, catalog)?;
    let mesh: GemMesh = build_gem_mesh(&resolved.design)?;
    let obj_name = object_name
        .map(sanitize_obj_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| resolved.id.clone());
    let obj_text = export_obj(&mesh, &obj_name);
    let obj_sha256 = sha256_bytes(obj_text.as_bytes());
    let obj_bytes = obj_text.len();

    Ok(ObjExportReport {
        id: resolved.id,
        object_name: obj_name,
        sha256: resolved.sha256,
        vertex_count: mesh.sharp_vertices.len(),
        normal_count: mesh.sharp_normals.len(),
        triangle_count: mesh.indices.len() / 3,
        obj_bytes,
        obj_sha256,
        obj_text,
    })
}

/// Runs deterministic crown/pavilion angle optimization for a target design and mineral.
pub fn optimize_cut(
    target: &str,
    mineral_name: &str,
    iterations: usize,
    step_deg: f64,
    catalog: Option<&CatalogManifest>,
) -> Result<OptimizeReport, CatalogError> {
    if !step_deg.is_finite() || step_deg <= 0.0 {
        return Err(CatalogError::InvalidParam(
            "step_deg must be a positive finite number".to_owned(),
        ));
    }
    let resolved = resolve_design_target(target, catalog)?;
    let mineral = resolve_mineral(mineral_name)?;
    let config = OptimizationConfig {
        iterations: iterations.clamp(1, 12),
        initial_step_deg: step_deg.clamp(0.25, 8.0),
        ..OptimizationConfig::default()
    };
    let result: OptimizationResult =
        optimize_crown_pavilion_angles(&resolved.design, &mineral, &config)?;
    let optimized_asc = serialize_asc(&result.design);
    let optimized_sha256 = sha256_bytes(optimized_asc.as_bytes());

    Ok(OptimizeReport {
        id: resolved.id,
        mineral: to_ascii_display(mineral.name),
        initial_score: result.initial_score,
        final_score: result.final_score,
        crown_delta_deg: result.crown_delta_deg,
        pavilion_delta_deg: result.pavilion_delta_deg,
        evaluations: result.evaluations,
        initial_optics: OpticalSummary::from(result.initial_metrics),
        final_optics: OpticalSummary::from(result.final_metrics),
        optimized_asc,
        optimized_sha256,
    })
}

/// Replaces any non-ASCII scalar value with `?` so terminal/report output stays pure ASCII.
#[must_use]
pub fn to_ascii_display(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if matches!(
            c,
            '\u{0080}'..='\u{009F}'
                | '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        ) {
            continue;
        }
        if c.is_ascii() {
            if c.is_ascii_control() {
                out.push(' ');
            } else {
                out.push(c);
            }
        } else {
            out.push('?');
        }
    }
    out
}

struct ResolvedDesign {
    id: String,
    title: String,
    format: DesignFormat,
    sha256: String,
    design: GemDesign,
}

fn resolve_design_target(
    target: &str,
    catalog: Option<&CatalogManifest>,
) -> Result<ResolvedDesign, CatalogError> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(CatalogError::NotFound(trimmed.to_owned()));
    }
    if trimmed.contains('\0') {
        return Err(CatalogError::InvalidParam(
            "design target must not contain NUL bytes".to_owned(),
        ));
    }

    // 1. Check built-in preset IDs (normalized lowercase with '_' or '-').
    let normalized = trimmed.to_ascii_lowercase().replace(['-', ' '], "_");
    for preset in PresetCut::ALL {
        if preset.id() == normalized {
            let asc = preset.to_asc();
            let design = parse_asc(asc)?;
            return Ok(ResolvedDesign {
                id: preset.id().to_owned(),
                title: preset.display_name().to_owned(),
                format: DesignFormat::Asc,
                sha256: sha256_bytes(asc.as_bytes()),
                design,
            });
        }
    }

    // 2. Check optional loaded catalog manifest for a local source path.
    if let Some(manifest) = catalog
        && let Some(rec) = manifest.find(trimmed)
        && let Some(ref src) = rec.source_path
        && !src.starts_with("builtin://")
    {
        let path = Path::new(src);
        if path.is_file() {
            return load_design_from_path(path, Some(rec.id.clone()), Some(rec.title.clone()));
        }
    }

    // 3. Direct local filesystem path.
    let path = Path::new(trimmed);
    if path.is_file() {
        return load_design_from_path(path, None, None);
    }

    Err(CatalogError::NotFound(to_ascii_display(trimmed)))
}

fn load_design_from_path(
    path: &Path,
    override_id: Option<String>,
    override_title: Option<String>,
) -> Result<ResolvedDesign, CatalogError> {
    let format = DesignFormat::from_path(path).ok_or_else(|| {
        CatalogError::UnsupportedFormat(to_ascii_display(&path.display().to_string()))
    })?;
    let meta = fs::metadata(path).map_err(|source| CatalogError::Io {
        path: to_ascii_display(&path.display().to_string()),
        source,
    })?;
    if meta.len() > MAX_DESIGN_FILE_BYTES {
        return Err(CatalogError::InvalidParam(format!(
            "design file size {} exceeds limit {} bytes",
            meta.len(),
            MAX_DESIGN_FILE_BYTES
        )));
    }
    let bytes = fs::read(path).map_err(|source| CatalogError::Io {
        path: to_ascii_display(&path.display().to_string()),
        source,
    })?;
    let sha256 = sha256_bytes(&bytes);
    let design = parse_design_bytes(&bytes, format)?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(slugify_ascii)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("cut_{}", &sha256[..12]));
    let id = override_id.unwrap_or(stem);
    let title = override_title
        .or_else(|| design.title.clone())
        .or_else(|| design.headers.first().cloned())
        .unwrap_or_else(|| id.clone());
    Ok(ResolvedDesign {
        id: to_ascii_display(&id),
        title: to_ascii_display(&title),
        format,
        sha256,
        design,
    })
}

fn collect_design_files(
    dir: &Path,
    depth: usize,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<(), CatalogError> {
    if depth > MAX_SCAN_DEPTH {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|source| CatalogError::Io {
        path: to_ascii_display(&dir.display().to_string()),
        source,
    })?;
    let mut visited = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|source| CatalogError::Io {
            path: to_ascii_display(&dir.display().to_string()),
            source,
        })?;
        let file_type = entry.file_type().map_err(|source| CatalogError::Io {
            path: to_ascii_display(&entry.path().display().to_string()),
            source,
        })?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            if visited.insert(path.clone()) {
                collect_design_files(&path, depth.saturating_add(1), out)?;
            }
        } else if file_type.is_file() && DesignFormat::from_path(&path).is_some() {
            out.push(path);
        }
    }
    Ok(())
}

fn default_index_rt() -> RaytraceConfig {
    RaytraceConfig {
        grid_res: 10,
        max_bounces: 12,
        spectral_samples: 3,
        tilt_angles_deg: vec![0.0, 8.0],
    }
}

fn nearest_mineral_for_ri(ri: f64) -> MineralProfile {
    if !ri.is_finite() {
        return MineralProfile::from_kind(MineralKind::Quartz);
    }
    let profiles = bevy_gemcut_core::mineral_profiles();
    profiles
        .into_iter()
        .min_by(|a, b| {
            (a.refractive_index - ri)
                .abs()
                .total_cmp(&(b.refractive_index - ri).abs())
        })
        .unwrap_or_else(|| MineralProfile::from_kind(MineralKind::Quartz))
}

fn preset_tags(preset: PresetCut) -> Vec<String> {
    let mut tags = vec!["builtin".to_owned(), "reference".to_owned()];
    match preset {
        PresetCut::RoundBrilliant
        | PresetCut::Cushion
        | PresetCut::Marquise
        | PresetCut::Trillion
        | PresetCut::Princess => tags.push("brilliant".to_owned()),
        PresetCut::Emerald | PresetCut::Asscher | PresetCut::Octagon => {
            tags.push("step".to_owned())
        }
        PresetCut::Radiant => tags.push("mixed".to_owned()),
        PresetCut::HexStar | PresetCut::EightPointStar => tags.push("star".to_owned()),
        PresetCut::Briolette => tags.push("drop".to_owned()),
    }
    tags
}

fn sanitize_obj_name(input: &str) -> String {
    let ascii = to_ascii_display(input);
    let mut out = String::with_capacity(ascii.len());
    for ch in ascii.chars() {
        if ch.is_ascii_control() || ch.is_ascii_whitespace() {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    out.trim_matches('_').to_owned()
}

fn slugify_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_sep = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_sep = false;
        } else if !last_sep && !out.is_empty() {
            out.push('_');
            last_sep = true;
        }
    }
    out.trim_matches('_').to_owned()
}
