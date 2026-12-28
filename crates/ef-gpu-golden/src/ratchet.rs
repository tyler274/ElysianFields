//! Golden baseline capture, pure-Rust PNG integrity verification, monotonic
//! PSNR/SSIM/OKLab-Edge ratchet checking, diff-heatmap emission, and Git-LFS auditing.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_diff_render::{
    CanonicalDiffScene, RenderDiffThreshold, RgbaFrame, compare_frames, encode_frame_png,
    fnv1a_frame_hash, render_canonical_scene, render_diff_heatmap_png,
};
use ef_mtg_importer::{audit_lfs_directory_with_prefix, sha256_hex};
use serde::{Deserialize, Serialize};

use crate::GpuGoldenError;
use crate::backend::{GoldenCaptureSpec, GpuBackendTarget, backend_render_mode};

/// Schema version emitted into `golden_manifest.json`.
pub const GOLDEN_MANIFEST_SCHEMA_VERSION: u32 = 1;
/// Manifest filename written inside the golden baseline directory.
pub const GOLDEN_MANIFEST_FILENAME: &str = "golden_manifest.json";
/// Virtual repository prefix used when auditing golden PNGs against `.gitattributes`.
pub const GOLDEN_LFS_VIRTUAL_PREFIX: &str = "assets/generated_cards/gpu_goldens";

const MAX_RESOLUTION: u32 = 1024;
const MAX_NON_LFS_BINARY_BYTES: u64 = 0;
const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const ADLER_MOD: u32 = 65_521;

/// Single golden reference capture recorded in [`GoldenManifest`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoldenManifestEntry {
    /// Canonical differential scene captured in this PNG.
    pub scene: CanonicalDiffScene,
    /// Backend target used to produce this capture.
    pub backend: GpuBackendTarget,
    /// POSIX path to the PNG file relative to the golden directory.
    pub relative_png_path: String,
    /// Lowercase FIPS 180-4 SHA-256 hex digest of the encoded PNG bytes.
    pub sha256_oid: String,
    /// Monotonic minimum PSNR floor in decibels.
    pub psnr_floor_db: f32,
    /// Monotonic minimum mean windowed SSIM floor.
    pub ssim_floor: f32,
    /// Monotonic maximum allowed combined OKLab Delta-E + Sobel edge error.
    pub max_perceptual_err: f32,
    /// Deterministic FNV-1a hash over the decoded reference sRGB frame.
    pub frame_hash: u64,
}

/// Deterministic manifest indexing every golden PNG and its monotonic ratchet floors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoldenManifest {
    /// Manifest format version (`GOLDEN_MANIFEST_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Square pixel resolution shared by all entries in this manifest.
    pub resolution: u32,
    /// Deterministically sorted golden entries across scenes and backends.
    pub entries: Vec<GoldenManifestEntry>,
    /// Deterministic FNV-1a digest over schema version, resolution, and sorted entries.
    pub manifest_hash: u64,
}

/// Per-`(scene, backend)` verification result emitted by [`verify_against_goldens`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoldenCheckOutcome {
    /// Canonical differential scene evaluated.
    pub scene: CanonicalDiffScene,
    /// Backend target evaluated.
    pub backend: GpuBackendTarget,
    /// `true` when all monotonic quality floors and HDR finiteness checks passed.
    pub passed: bool,
    /// Observed PSNR in decibels against the golden reference PNG.
    pub psnr_db: f32,
    /// Observed mean windowed SSIM against the golden reference PNG.
    pub ssim: f32,
    /// Observed combined OKLab Delta-E + Sobel edge error.
    pub perceptual_edge_err: f32,
    /// Count of non-finite (`NaN` or `Inf`) pixels in the candidate HDR buffer.
    pub nan_or_inf_count: usize,
    /// Relative path to the emitted diff-heatmap PNG when a regression occurred.
    pub heatmap_path: Option<String>,
    /// Human-readable reasons why the check failed, if any.
    pub regression_reasons: Vec<String>,
}

/// Aggregated result of verifying fresh renders and Git-LFS hygiene against a golden directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoldenRatchetReport {
    /// `true` when every golden comparison and the Git-LFS directory audit passed.
    pub passed: bool,
    /// Number of golden entries compared during verification.
    pub captured_count: usize,
    /// `true` when all binary assets under the golden directory satisfy Git-LFS rules.
    pub lfs_audit_passed: bool,
    /// Individual comparison outcomes for each manifest entry.
    pub outcomes: Vec<GoldenCheckOutcome>,
    /// Verified manifest loaded from `golden_manifest.json`.
    pub manifest: GoldenManifest,
    /// Deterministic FNV-1a digest over report status, manifest hash, and outcomes.
    pub report_hash: u64,
}

/// Render and persist golden reference PNGs across all four canonical scenes x `backends`,
/// along with a deterministic, SHA-256-indexed `golden_manifest.json`.
pub fn capture_golden_baseline(
    out_dir: &Path,
    resolution: u32,
    backends: &[GpuBackendTarget],
) -> Result<GoldenManifest, GpuGoldenError> {
    validate_resolution(resolution)?;
    if backends.is_empty() {
        return Err(GpuGoldenError::EmptyBackends);
    }

    fs::create_dir_all(out_dir).map_err(|source| GpuGoldenError::Io {
        path: out_dir.display().to_string(),
        source,
    })?;

    let unique_backends: BTreeSet<GpuBackendTarget> = backends.iter().copied().collect();
    let mut entries = Vec::with_capacity(unique_backends.len() * CanonicalDiffScene::ALL.len());

    for backend in unique_backends {
        let mode = backend_render_mode(backend);
        for scene in CanonicalDiffScene::ALL {
            let spec = GoldenCaptureSpec::new(scene, backend, resolution);
            let (srgb_frame, hdr_frame) = render_canonical_scene(scene, mode, resolution, 0.0)?;
            let non_finite = hdr_frame.count_non_finite();
            if non_finite > 0 {
                return Err(GpuGoldenError::NonFiniteBaseline {
                    scene: scene.display_name().to_owned(),
                    backend: backend.display_name().to_owned(),
                    count: non_finite,
                });
            }

            let png_bytes = encode_frame_png(&srgb_frame)?;
            let relative_png_path = spec.relative_png_path();
            let target_path = out_dir.join(&relative_png_path);
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent).map_err(|source| GpuGoldenError::Io {
                    path: parent.display().to_string(),
                    source,
                })?;
            }
            fs::write(&target_path, &png_bytes).map_err(|source| GpuGoldenError::Io {
                path: target_path.display().to_string(),
                source,
            })?;

            entries.push(GoldenManifestEntry {
                scene,
                backend,
                relative_png_path,
                sha256_oid: sha256_hex(&png_bytes),
                psnr_floor_db: spec.threshold.min_psnr_db,
                ssim_floor: spec.threshold.min_ssim,
                max_perceptual_err: spec.threshold.max_perceptual_err,
                frame_hash: fnv1a_frame_hash(&srgb_frame),
            });
        }
    }

    entries.sort_by(|a, b| {
        (a.backend.slug(), a.scene.slug()).cmp(&(b.backend.slug(), b.scene.slug()))
    });

    let manifest_hash = compute_manifest_hash(GOLDEN_MANIFEST_SCHEMA_VERSION, resolution, &entries);
    let manifest = GoldenManifest {
        schema_version: GOLDEN_MANIFEST_SCHEMA_VERSION,
        resolution,
        entries,
        manifest_hash,
    };

    let manifest_path = out_dir.join(GOLDEN_MANIFEST_FILENAME);
    let manifest_json = serde_json::to_string_pretty(&manifest)?;
    fs::write(&manifest_path, manifest_json).map_err(|source| GpuGoldenError::Io {
        path: manifest_path.display().to_string(),
        source,
    })?;

    Ok(manifest)
}

/// Compare fresh canonical captures against the golden PNGs stored in `golden_dir`,
/// emit diff-heatmap PNGs under `heatmaps/` on any regression, fail closed on quality
/// or HDR finiteness regressions, and audit `golden_dir` for Git-LFS compliance.
pub fn verify_against_goldens(
    golden_dir: &Path,
    resolution: u32,
    perturbation: f32,
    gitattributes: &str,
) -> Result<GoldenRatchetReport, GpuGoldenError> {
    validate_resolution(resolution)?;
    if !perturbation.is_finite() || perturbation < 0.0 {
        return Err(GpuGoldenError::InvalidParameter(
            "perturbation must be finite and non-negative",
        ));
    }

    let manifest_path = golden_dir.join(GOLDEN_MANIFEST_FILENAME);
    let manifest_text =
        fs::read_to_string(&manifest_path).map_err(|source| GpuGoldenError::Io {
            path: manifest_path.display().to_string(),
            source,
        })?;
    let manifest: GoldenManifest = serde_json::from_str(&manifest_text)?;

    if manifest.schema_version != GOLDEN_MANIFEST_SCHEMA_VERSION {
        return Err(GpuGoldenError::UnsupportedSchemaVersion {
            expected: GOLDEN_MANIFEST_SCHEMA_VERSION,
            actual: manifest.schema_version,
        });
    }
    if manifest.resolution != resolution {
        return Err(GpuGoldenError::ResolutionMismatch {
            expected: manifest.resolution,
            actual: resolution,
        });
    }

    let expected_manifest_hash = compute_manifest_hash(
        manifest.schema_version,
        manifest.resolution,
        &manifest.entries,
    );
    if manifest.manifest_hash != expected_manifest_hash {
        return Err(GpuGoldenError::ManifestHashMismatch {
            expected: expected_manifest_hash,
            actual: manifest.manifest_hash,
        });
    }

    let mut outcomes = Vec::with_capacity(manifest.entries.len());

    for entry in &manifest.entries {
        sanitize_relative_path(&entry.relative_png_path)?;
        validate_entry_floors(entry)?;

        let png_path = golden_dir.join(&entry.relative_png_path);
        let png_bytes = fs::read(&png_path).map_err(|source| GpuGoldenError::Io {
            path: png_path.display().to_string(),
            source,
        })?;

        let actual_oid = sha256_hex(&png_bytes);
        if actual_oid != entry.sha256_oid {
            return Err(GpuGoldenError::GoldenIntegrityMismatch {
                path: entry.relative_png_path.clone(),
                expected: entry.sha256_oid.clone(),
                actual: actual_oid,
            });
        }

        let reference_frame = decode_stored_rgba_png(&png_bytes)?;
        if reference_frame.width != resolution || reference_frame.height != resolution {
            return Err(GpuGoldenError::ResolutionMismatch {
                expected: resolution,
                actual: reference_frame.width,
            });
        }
        let actual_frame_hash = fnv1a_frame_hash(&reference_frame);
        if actual_frame_hash != entry.frame_hash {
            return Err(GpuGoldenError::GoldenFrameHashMismatch {
                path: entry.relative_png_path.clone(),
                expected: entry.frame_hash,
                actual: actual_frame_hash,
            });
        }

        let spec = GoldenCaptureSpec::new(entry.scene, entry.backend, resolution);
        let threshold = RenderDiffThreshold {
            min_psnr_db: entry.psnr_floor_db,
            min_ssim: entry.ssim_floor,
            max_perceptual_err: entry.max_perceptual_err,
            max_outlier_pixel_pct: spec.threshold.max_outlier_pixel_pct,
            outlier_channel_delta: spec.threshold.outlier_channel_delta,
        };

        let mode = backend_render_mode(entry.backend);
        let (cand_srgb, cand_hdr) =
            render_canonical_scene(entry.scene, mode, resolution, perturbation)?;
        let comparison_name = format!("{}__{}", entry.backend.slug(), entry.scene.display_name());
        let diff_report = compare_frames(
            &comparison_name,
            &reference_frame,
            &cand_srgb,
            Some(&cand_hdr),
            &threshold,
        )?;

        let mut regression_reasons = diff_report.failure_reasons;
        if !diff_report.metrics.psnr_db.is_finite()
            || !diff_report.metrics.ssim.is_finite()
            || !diff_report.metrics.perceptual_edge_err.is_finite()
        {
            regression_reasons.push("computed diff metrics contained non-finite values".to_owned());
        }

        let passed = regression_reasons.is_empty();
        let heatmap_path = if passed {
            None
        } else {
            let rel_heatmap = spec.relative_heatmap_path();
            sanitize_relative_path(&rel_heatmap)?;
            let full_heatmap_path = golden_dir.join(&rel_heatmap);
            if let Some(parent) = full_heatmap_path.parent() {
                fs::create_dir_all(parent).map_err(|source| GpuGoldenError::Io {
                    path: parent.display().to_string(),
                    source,
                })?;
            }
            let heatmap_bytes = render_diff_heatmap_png(&reference_frame, &cand_srgb)?;
            fs::write(&full_heatmap_path, heatmap_bytes).map_err(|source| GpuGoldenError::Io {
                path: full_heatmap_path.display().to_string(),
                source,
            })?;
            Some(rel_heatmap)
        };

        outcomes.push(GoldenCheckOutcome {
            scene: entry.scene,
            backend: entry.backend,
            passed,
            psnr_db: diff_report.metrics.psnr_db,
            ssim: diff_report.metrics.ssim,
            perceptual_edge_err: diff_report.metrics.perceptual_edge_err,
            nan_or_inf_count: diff_report.metrics.nan_or_inf_count,
            heatmap_path,
            regression_reasons,
        });
    }

    let lfs_audit = audit_lfs_directory_with_prefix(
        golden_dir,
        GOLDEN_LFS_VIRTUAL_PREFIX,
        gitattributes,
        MAX_NON_LFS_BINARY_BYTES,
    )?;
    let lfs_audit_passed = lfs_audit.passed;
    let passed = lfs_audit_passed && outcomes.iter().all(|o| o.passed);
    let captured_count = outcomes.len();
    let report_hash =
        compute_report_hash(passed, lfs_audit_passed, manifest.manifest_hash, &outcomes);

    Ok(GoldenRatchetReport {
        passed,
        captured_count,
        lfs_audit_passed,
        outcomes,
        manifest,
        report_hash,
    })
}

fn validate_resolution(resolution: u32) -> Result<(), GpuGoldenError> {
    if resolution == 0 || resolution > MAX_RESOLUTION {
        return Err(GpuGoldenError::InvalidResolution(resolution));
    }
    Ok(())
}

fn validate_entry_floors(entry: &GoldenManifestEntry) -> Result<(), GpuGoldenError> {
    let valid = entry.psnr_floor_db.is_finite()
        && entry.ssim_floor.is_finite()
        && (-1.0..=1.0).contains(&entry.ssim_floor)
        && entry.max_perceptual_err.is_finite()
        && entry.max_perceptual_err >= 0.0;
    if !valid {
        return Err(GpuGoldenError::InvalidParameter(
            "manifest ratchet floor bounds must be finite and within valid ranges",
        ));
    }
    Ok(())
}

fn sanitize_relative_path(raw: &str) -> Result<(), GpuGoldenError> {
    if raw.is_empty()
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.contains('\\')
        || raw.contains("..")
    {
        return Err(GpuGoldenError::InvalidRelativePath(raw.to_owned()));
    }
    for segment in raw.split('/') {
        if segment.is_empty()
            || segment == "."
            || !segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return Err(GpuGoldenError::InvalidRelativePath(raw.to_owned()));
        }
    }
    Ok(())
}

fn compute_manifest_hash(
    schema_version: u32,
    resolution: u32,
    entries: &[GoldenManifestEntry],
) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &schema_version.to_le_bytes());
    hash = fnv1a_64_update(hash, &resolution.to_le_bytes());
    hash = fnv1a_64_update(hash, &(entries.len() as u64).to_le_bytes());
    for entry in entries {
        hash = fnv1a_64_update(hash, entry.backend.slug().as_bytes());
        hash = fnv1a_64_update(hash, &[0]);
        hash = fnv1a_64_update(hash, entry.scene.slug().as_bytes());
        hash = fnv1a_64_update(hash, &[0]);
        hash = fnv1a_64_update(hash, entry.relative_png_path.as_bytes());
        hash = fnv1a_64_update(hash, &[0]);
        hash = fnv1a_64_update(hash, entry.sha256_oid.as_bytes());
        hash = fnv1a_64_update(hash, &[0]);
        hash = fnv1a_64_update(hash, &entry.psnr_floor_db.to_bits().to_le_bytes());
        hash = fnv1a_64_update(hash, &entry.ssim_floor.to_bits().to_le_bytes());
        hash = fnv1a_64_update(hash, &entry.max_perceptual_err.to_bits().to_le_bytes());
        hash = fnv1a_64_update(hash, &entry.frame_hash.to_le_bytes());
    }
    hash
}

fn compute_report_hash(
    passed: bool,
    lfs_audit_passed: bool,
    manifest_hash: u64,
    outcomes: &[GoldenCheckOutcome],
) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &[u8::from(passed), u8::from(lfs_audit_passed)]);
    hash = fnv1a_64_update(hash, &manifest_hash.to_le_bytes());
    hash = fnv1a_64_update(hash, &(outcomes.len() as u64).to_le_bytes());
    for outcome in outcomes {
        hash = fnv1a_64_update(hash, outcome.backend.slug().as_bytes());
        hash = fnv1a_64_update(hash, &[0]);
        hash = fnv1a_64_update(hash, outcome.scene.slug().as_bytes());
        hash = fnv1a_64_update(hash, &[0]);
        hash = fnv1a_64_update(hash, &[u8::from(outcome.passed)]);
        hash = fnv1a_64_update(hash, &outcome.psnr_db.to_bits().to_le_bytes());
        hash = fnv1a_64_update(hash, &outcome.ssim.to_bits().to_le_bytes());
        hash = fnv1a_64_update(hash, &outcome.perceptual_edge_err.to_bits().to_le_bytes());
        hash = fnv1a_64_update(hash, &(outcome.nan_or_inf_count as u64).to_le_bytes());
        if let Some(heatmap) = &outcome.heatmap_path {
            hash = fnv1a_64_update(hash, heatmap.as_bytes());
        }
        hash = fnv1a_64_update(hash, &[0]);
    }
    hash
}

/// Strictly decode an uncompressed (stored-deflate, filter-0) RGBA8 PNG emitted by
/// `ef_diff_render::encode_frame_png`, verifying signature, chunk CRCs, and Adler-32.
fn decode_stored_rgba_png(bytes: &[u8]) -> Result<RgbaFrame, GpuGoldenError> {
    if bytes.len() < PNG_SIGNATURE.len() || bytes[..8] != PNG_SIGNATURE {
        return Err(GpuGoldenError::InvalidPng(
            "invalid PNG signature".to_owned(),
        ));
    }

    let mut pos = 8_usize;
    let mut dimensions: Option<(u32, u32)> = None;
    let mut idat = Vec::new();
    let mut saw_iend = false;

    while pos < bytes.len() {
        if pos + 8 > bytes.len() {
            return Err(GpuGoldenError::InvalidPng(
                "truncated chunk header".to_owned(),
            ));
        }
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let chunk_type = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| GpuGoldenError::InvalidPng("chunk length overflow".to_owned()))?;
        let crc_end = data_end
            .checked_add(4)
            .ok_or_else(|| GpuGoldenError::InvalidPng("chunk CRC overflow".to_owned()))?;
        if crc_end > bytes.len() {
            return Err(GpuGoldenError::InvalidPng(
                "truncated chunk payload".to_owned(),
            ));
        }

        let data = &bytes[data_start..data_end];
        let stored_crc = u32::from_be_bytes([
            bytes[data_end],
            bytes[data_end + 1],
            bytes[data_end + 2],
            bytes[data_end + 3],
        ]);
        let actual_crc = crc32_ieee(&bytes[pos + 4..data_end]);
        if actual_crc != stored_crc {
            return Err(GpuGoldenError::InvalidPng(
                "chunk CRC32 mismatch".to_owned(),
            ));
        }

        match chunk_type {
            b"IHDR" => {
                if dimensions.is_some() {
                    return Err(GpuGoldenError::InvalidPng(
                        "duplicate IHDR chunk".to_owned(),
                    ));
                }
                if len != 13 {
                    return Err(GpuGoldenError::InvalidPng("invalid IHDR length".to_owned()));
                }
                let width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                let height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                if width == 0 || height == 0 || width > MAX_RESOLUTION || height > MAX_RESOLUTION {
                    return Err(GpuGoldenError::InvalidPng(format!(
                        "IHDR dimensions {width}x{height} out of bounds (1..={MAX_RESOLUTION})"
                    )));
                }
                let bit_depth = data[8];
                let color_type = data[9];
                let compression = data[10];
                let filter = data[11];
                let interlace = data[12];
                if bit_depth != 8
                    || color_type != 6
                    || compression != 0
                    || filter != 0
                    || interlace != 0
                {
                    return Err(GpuGoldenError::InvalidPng(
                        "only non-interlaced 8-bit RGBA PNGs are supported".to_owned(),
                    ));
                }
                dimensions = Some((width, height));
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => {
                saw_iend = true;
                pos = crc_end;
                break;
            }
            _ => {}
        }

        pos = crc_end;
    }

    let Some((width, height)) = dimensions else {
        return Err(GpuGoldenError::InvalidPng("missing IHDR chunk".to_owned()));
    };
    if !saw_iend || pos != bytes.len() {
        return Err(GpuGoldenError::InvalidPng(
            "missing IEND chunk or trailing bytes".to_owned(),
        ));
    }

    let raw_scanlines = decode_zlib_stored(&idat)?;
    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| GpuGoldenError::InvalidPng("row width overflow".to_owned()))?;
    let stride = row_bytes
        .checked_add(1)
        .ok_or_else(|| GpuGoldenError::InvalidPng("scanline stride overflow".to_owned()))?;
    let expected_len = stride
        .checked_mul(height as usize)
        .ok_or_else(|| GpuGoldenError::InvalidPng("image byte length overflow".to_owned()))?;
    if raw_scanlines.len() != expected_len {
        return Err(GpuGoldenError::InvalidPng(format!(
            "scanline length mismatch: expected {expected_len}, got {}",
            raw_scanlines.len()
        )));
    }

    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| GpuGoldenError::InvalidPng("pixel count overflow".to_owned()))?;
    let mut pixels = Vec::with_capacity(pixel_count);
    for row in 0..height as usize {
        let start = row * stride;
        if raw_scanlines[start] != 0 {
            return Err(GpuGoldenError::InvalidPng(
                "unsupported PNG scanline filter type".to_owned(),
            ));
        }
        let row_slice = &raw_scanlines[start + 1..start + stride];
        for px in row_slice.as_chunks::<4>().0 {
            pixels.push(*px);
        }
    }

    Ok(RgbaFrame::new(width, height, pixels)?)
}

fn decode_zlib_stored(zlib: &[u8]) -> Result<Vec<u8>, GpuGoldenError> {
    if zlib.len() < 6 {
        return Err(GpuGoldenError::InvalidPng(
            "truncated zlib stream".to_owned(),
        ));
    }
    let cmf = zlib[0];
    let flg = zlib[1];
    if (cmf & 0x0F) != 8 || (u16::from(cmf) << 8 | u16::from(flg)) % 31 != 0 || (flg & 0x20) != 0 {
        return Err(GpuGoldenError::InvalidPng("invalid zlib header".to_owned()));
    }

    let mut pos = 2_usize;
    let payload_end = zlib.len() - 4;
    let mut out = Vec::new();
    let mut finished = false;

    while pos < payload_end {
        let header = zlib[pos];
        pos += 1;
        let bfinal = (header & 0x01) != 0;
        let btype = (header >> 1) & 0x03;
        if btype != 0 || (header >> 3) != 0 {
            return Err(GpuGoldenError::InvalidPng(
                "only stored deflate blocks are supported".to_owned(),
            ));
        }
        if pos + 4 > payload_end {
            return Err(GpuGoldenError::InvalidPng(
                "truncated stored deflate block header".to_owned(),
            ));
        }
        let len = u16::from_le_bytes([zlib[pos], zlib[pos + 1]]);
        let nlen = u16::from_le_bytes([zlib[pos + 2], zlib[pos + 3]]);
        pos += 4;
        if len != !nlen {
            return Err(GpuGoldenError::InvalidPng(
                "invalid stored deflate block length complement".to_owned(),
            ));
        }
        let block_end = pos
            .checked_add(usize::from(len))
            .ok_or_else(|| GpuGoldenError::InvalidPng("deflate block overflow".to_owned()))?;
        if block_end > payload_end {
            return Err(GpuGoldenError::InvalidPng(
                "truncated stored deflate block payload".to_owned(),
            ));
        }
        out.extend_from_slice(&zlib[pos..block_end]);
        pos = block_end;
        if bfinal {
            finished = true;
            break;
        }
    }

    if !finished || pos != payload_end {
        return Err(GpuGoldenError::InvalidPng(
            "incomplete or trailing deflate stream".to_owned(),
        ));
    }

    let stored_adler = u32::from_be_bytes([
        zlib[payload_end],
        zlib[payload_end + 1],
        zlib[payload_end + 2],
        zlib[payload_end + 3],
    ]);
    if adler32(&out) != stored_adler {
        return Err(GpuGoldenError::InvalidPng(
            "zlib Adler-32 mismatch".to_owned(),
        ));
    }

    Ok(out)
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % ADLER_MOD;
        s2 = (s2 + s1) % ADLER_MOD;
    }
    (s2 << 16) | s1
}

#[cfg(test)]
mod audit_tests {
    use super::*;

    fn push_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let crc_start = out.len();
        out.extend_from_slice(chunk_type);
        out.extend_from_slice(data);
        let crc = crc32_ieee(&out[crc_start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    #[test]
    fn decode_png_rejects_oversized_and_duplicate_ihdr() {
        let mut oversized = PNG_SIGNATURE.to_vec();
        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&(MAX_RESOLUTION + 1).to_be_bytes());
        ihdr[4..8].copy_from_slice(&1u32.to_be_bytes());
        ihdr[8] = 8;
        ihdr[9] = 6;
        push_png_chunk(&mut oversized, b"IHDR", &ihdr);
        push_png_chunk(&mut oversized, b"IEND", &[]);
        assert!(matches!(
            decode_stored_rgba_png(&oversized),
            Err(GpuGoldenError::InvalidPng(msg)) if msg.contains("out of bounds")
        ));

        let mut dup = PNG_SIGNATURE.to_vec();
        ihdr[0..4].copy_from_slice(&1u32.to_be_bytes());
        push_png_chunk(&mut dup, b"IHDR", &ihdr);
        push_png_chunk(&mut dup, b"IHDR", &ihdr);
        push_png_chunk(&mut dup, b"IEND", &[]);
        assert!(matches!(
            decode_stored_rgba_png(&dup),
            Err(GpuGoldenError::InvalidPng(msg)) if msg.contains("duplicate IHDR")
        ));
    }

    #[test]
    fn sanitize_relative_path_rejects_dot_segment() {
        assert!(sanitize_relative_path("./foo.png").is_err());
        assert!(sanitize_relative_path("a/./b.png").is_err());
        assert!(sanitize_relative_path("software_reference/card_foil_tabletop.png").is_ok());
    }
}
