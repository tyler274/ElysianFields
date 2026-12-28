//! Deterministic power-of-two atlas packing, PBR channel rules, and hosiery sidecars.

use std::collections::BTreeSet;

use ef_cloth_hair_sim::{
    HosieryOpticalParams, HosieryPreset, PatternKind, evaluate_fishnet_coverage,
    evaluate_hosiery_transmittance,
};
use serde::{Deserialize, Serialize};

use crate::error::AssetPipelineError;
use crate::storytold_bridge::validate_logical_asset_key;

/// Target GPU texture compression profile recorded in atlas and material manifests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionFormat {
    Ktx2Uastc,
    Ktx2Etc1s,
    Bc7Srgb,
    Bc7Linear,
    Astc4x4,
    Astc6x6,
}

/// Input rectangle specification for deterministic shelf atlas packing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasRectInput {
    /// Unique identifier for the sub-texture.
    pub id: String,
    /// Unpadded content width in texels.
    pub width: u32,
    /// Unpadded content height in texels.
    pub height: u32,
    /// Uniform border padding added on all four sides in texels.
    pub padding: u32,
}

/// Packed rectangle coordinates and normalized UV bounds inside an [`AtlasLayout`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtlasPackedRect {
    /// Sub-texture identifier matching the input entry.
    pub id: String,
    /// Left texel coordinate of the unpadded content region.
    pub x: u32,
    /// Top texel coordinate of the unpadded content region.
    pub y: u32,
    /// Unpadded content width in texels.
    pub width: u32,
    /// Unpadded content height in texels.
    pub height: u32,
    /// Border padding preserved around the content region in texels.
    pub padding: u32,
    /// Normalized minimum UV coordinate (`[u_min, v_min]`).
    pub uv_min: [f32; 2],
    /// Normalized maximum UV coordinate (`[u_max, v_max]`).
    pub uv_max: [f32; 2],
}

/// Output of deterministic power-of-two shelf atlas packing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtlasLayout {
    /// Power-of-two atlas width in texels.
    pub atlas_width: u32,
    /// Power-of-two atlas height in texels.
    pub atlas_height: u32,
    /// Fraction of atlas texels occupied by unpadded rectangle content (`0.0..=1.0`).
    pub utilization: f32,
    /// Recommended GPU encoding format for the packed atlas.
    pub compression: CompressionFormat,
    /// Packed rectangles in deterministic shelf-placement order.
    pub rects: Vec<AtlasPackedRect>,
}

struct PreparedRect<'a> {
    input: &'a AtlasRectInput,
    padded_w: u32,
    padded_h: u32,
}

/// Deterministically shelf-packs rectangles into the smallest power-of-two atlas
/// (up to `max_dim x max_dim`) using [`CompressionFormat::Ktx2Uastc`].
///
/// Rectangles are ordered by padded height descending, then `id` ascending.
pub fn pack_pot_atlas(
    inputs: &[AtlasRectInput],
    max_dim: u32,
) -> Result<AtlasLayout, AssetPipelineError> {
    pack_pot_atlas_with_format(inputs, max_dim, CompressionFormat::Ktx2Uastc)
}

/// Deterministically shelf-packs rectangles into a power-of-two atlas with an explicit
/// [`CompressionFormat`] metadata profile.
pub fn pack_pot_atlas_with_format(
    inputs: &[AtlasRectInput],
    max_dim: u32,
    compression: CompressionFormat,
) -> Result<AtlasLayout, AssetPipelineError> {
    if max_dim == 0 || !max_dim.is_power_of_two() {
        return Err(AssetPipelineError::InvalidAtlasConfig(format!(
            "max_dim ({max_dim}) must be a positive power of two"
        )));
    }

    if inputs.is_empty() {
        return Ok(AtlasLayout {
            atlas_width: 1,
            atlas_height: 1,
            utilization: 0.0,
            compression,
            rects: Vec::new(),
        });
    }

    let mut seen_ids = BTreeSet::new();
    let mut prepared = Vec::with_capacity(inputs.len());
    let mut max_rect_w = 0_u32;
    let mut max_rect_h = 0_u32;
    let mut total_content_area = 0_u64;
    let mut total_padded_area = 0_u64;

    for rect in inputs {
        if rect.id.trim().is_empty() {
            return Err(AssetPipelineError::InvalidAtlasConfig(
                "atlas rectangle id must not be empty".to_owned(),
            ));
        }
        if !seen_ids.insert(rect.id.as_str()) {
            return Err(AssetPipelineError::InvalidAtlasConfig(format!(
                "duplicate atlas rectangle id '{}'",
                rect.id
            )));
        }
        if rect.width == 0 || rect.height == 0 {
            return Err(AssetPipelineError::InvalidAtlasConfig(format!(
                "atlas rectangle '{}' must have positive width and height",
                rect.id
            )));
        }

        let double_pad = rect.padding.checked_mul(2).ok_or_else(|| {
            AssetPipelineError::InvalidAtlasConfig(format!(
                "padding overflow on atlas rectangle '{}'",
                rect.id
            ))
        })?;
        let padded_w = rect.width.checked_add(double_pad).ok_or_else(|| {
            AssetPipelineError::InvalidAtlasConfig(format!(
                "padded width overflow on atlas rectangle '{}'",
                rect.id
            ))
        })?;
        let padded_h = rect.height.checked_add(double_pad).ok_or_else(|| {
            AssetPipelineError::InvalidAtlasConfig(format!(
                "padded height overflow on atlas rectangle '{}'",
                rect.id
            ))
        })?;

        if padded_w > max_dim || padded_h > max_dim {
            return Err(AssetPipelineError::AtlasOverflow {
                reason: format!(
                    "rectangle '{}' ({padded_w}x{padded_h} padded) exceeds max_dim {max_dim}",
                    rect.id
                ),
            });
        }

        max_rect_w = max_rect_w.max(padded_w);
        max_rect_h = max_rect_h.max(padded_h);
        total_content_area = total_content_area
            .saturating_add(u64::from(rect.width).saturating_mul(u64::from(rect.height)));
        total_padded_area = total_padded_area
            .saturating_add(u64::from(padded_w).saturating_mul(u64::from(padded_h)));

        prepared.push(PreparedRect {
            input: rect,
            padded_w,
            padded_h,
        });
    }

    // Deterministic shelf ordering: height descending, then id ascending.
    prepared.sort_by(|a, b| {
        b.padded_h
            .cmp(&a.padded_h)
            .then_with(|| a.input.id.cmp(&b.input.id))
    });

    let candidates = build_pot_candidates(max_rect_w, max_rect_h, total_padded_area, max_dim);
    for (canvas_w, canvas_h) in candidates {
        if let Some(rects) = try_shelf_pack(&prepared, canvas_w, canvas_h) {
            let canvas_area = u64::from(canvas_w).saturating_mul(u64::from(canvas_h));
            let utilization = if canvas_area == 0 {
                0.0
            } else {
                (total_content_area as f64 / canvas_area as f64).clamp(0.0, 1.0) as f32
            };
            return Ok(AtlasLayout {
                atlas_width: canvas_w,
                atlas_height: canvas_h,
                utilization,
                compression,
                rects,
            });
        }
    }

    Err(AssetPipelineError::AtlasOverflow {
        reason: format!(
            "{} rectangles could not fit within max PoT atlas {max_dim}x{max_dim}",
            prepared.len()
        ),
    })
}

fn build_pot_candidates(min_w: u32, min_h: u32, min_area: u64, max_dim: u32) -> Vec<(u32, u32)> {
    let mut widths = Vec::new();
    let mut w = min_w.next_power_of_two();
    while w <= max_dim {
        widths.push(w);
        if w == max_dim {
            break;
        }
        w *= 2;
    }

    let mut heights = Vec::new();
    let mut h = min_h.next_power_of_two();
    while h <= max_dim {
        heights.push(h);
        if h == max_dim {
            break;
        }
        h *= 2;
    }

    let mut pairs = Vec::new();
    for &cw in &widths {
        for &ch in &heights {
            if u64::from(cw).saturating_mul(u64::from(ch)) >= min_area {
                pairs.push((cw, ch));
            }
        }
    }

    // Prefer smallest area, then closest-to-square aspect ratio, then narrower width.
    pairs.sort_by_key(|&(cw, ch)| {
        let area = u64::from(cw).saturating_mul(u64::from(ch));
        let aspect_diff = cw.abs_diff(ch);
        (area, aspect_diff, cw)
    });
    pairs
}

fn try_shelf_pack(
    prepared: &[PreparedRect<'_>],
    canvas_w: u32,
    canvas_h: u32,
) -> Option<Vec<AtlasPackedRect>> {
    let mut cursor_x = 0_u32;
    let mut cursor_y = 0_u32;
    let mut shelf_h = 0_u32;
    let inv_w = 1.0_f32 / canvas_w as f32;
    let inv_h = 1.0_f32 / canvas_h as f32;
    let mut placed = Vec::with_capacity(prepared.len());

    for item in prepared {
        if item.padded_w > canvas_w || item.padded_h > canvas_h {
            return None;
        }

        if cursor_x > 0 && cursor_x.checked_add(item.padded_w)? > canvas_w {
            cursor_y = cursor_y.checked_add(shelf_h)?;
            cursor_x = 0;
            shelf_h = 0;
        }

        if cursor_y.checked_add(item.padded_h)? > canvas_h {
            return None;
        }

        let x = cursor_x + item.input.padding;
        let y = cursor_y + item.input.padding;
        let uv_min = [x as f32 * inv_w, y as f32 * inv_h];
        let uv_max = [
            (x + item.input.width) as f32 * inv_w,
            (y + item.input.height) as f32 * inv_h,
        ];

        placed.push(AtlasPackedRect {
            id: item.input.id.clone(),
            x,
            y,
            width: item.input.width,
            height: item.input.height,
            padding: item.input.padding,
            uv_min,
            uv_max,
        });

        cursor_x += item.padded_w;
        shelf_h = shelf_h.max(item.padded_h);
    }

    Some(placed)
}

/// Semantic PBR texture channel category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PbrChannelKind {
    BaseColor,
    Normal,
    MetallicRoughness,
    Occlusion,
    Emissive,
    Opacity,
    Sheen,
}

impl PbrChannelKind {
    /// Returns `true` when this channel stores sRGB color data rather than linear values.
    #[must_use]
    pub const fn expects_srgb(self) -> bool {
        matches!(self, Self::BaseColor | Self::Emissive | Self::Sheen)
    }
}

/// Metadata specification for a single PBR texture channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PbrChannelSpec {
    /// Semantic channel slot.
    pub channel: PbrChannelKind,
    /// Logical relative texture asset key.
    pub asset_key: String,
    /// GPU texture compression format.
    pub compression: CompressionFormat,
    /// Whether the texture should be sampled as sRGB.
    pub srgb: bool,
    /// Minimum permitted texel dimension.
    pub min_dim: u32,
    /// Maximum permitted texel dimension.
    pub max_dim: u32,
}

/// Optical and guide-buffer provenance sidecar linked to `ef-cloth-hair-sim` hosiery models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosierySidecarSpec {
    /// Optional built-in hosiery preset baseline.
    #[serde(default)]
    pub preset: Option<HosieryPreset>,
    /// Physically-inspired hosiery optical and lattice parameters from `ef-cloth-hair-sim`.
    pub optical_params: HosieryOpticalParams,
    /// Lower allowed Beer-Lambert transmittance bound at rest (`0.0..=1.0`).
    pub min_transmittance: f32,
    /// Upper allowed Beer-Lambert transmittance bound at rest (`0.0..=1.0`).
    pub max_transmittance: f32,
    /// Upper allowed extinction coefficient bound (`extinction_sigma`).
    pub max_absorption_sigma: f32,
    /// Non-zero checksum of the baked guide/tangent buffer bound to this material.
    pub guide_buffer_checksum: u64,
    /// Element count of the baked guide/tangent buffer.
    pub guide_buffer_len: usize,
}

/// Material manifest grouping PBR channels and an optional hosiery sidecar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialManifest {
    /// Unique material identifier.
    pub material_id: String,
    /// Declared PBR texture channels.
    pub pbr_channels: Vec<PbrChannelSpec>,
    /// Optional anisotropic stockings/fishnet/lace optical sidecar.
    #[serde(default)]
    pub hosiery: Option<HosierySidecarSpec>,
    /// Default texture compression profile for the material set.
    pub compression_profile: CompressionFormat,
}

/// Machine-readable diagnostic category for material validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialIssueCode {
    EmptyMaterialId,
    DuplicateChannel,
    EmptyAssetKey,
    ColorSpaceMismatch,
    InvalidTextureBounds,
    InvalidHosieryDenier,
    InvalidHosieryAbsorption,
    InvalidHosieryTransmittance,
    InvalidHosieryWeave,
    InvalidGuideChecksum,
}

/// Individual finding reported by [`validate_material_manifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialValidationIssue {
    /// Structured diagnostic code.
    pub code: MaterialIssueCode,
    /// Human-readable explanation.
    pub message: String,
}

/// Validation result for a single [`MaterialManifest`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialValidationReport {
    /// Identifier of the validated material.
    pub material_id: String,
    /// `true` when zero issues were recorded.
    pub passed: bool,
    /// Rest-state Beer-Lambert transmittance sampled from `ef-cloth-hair-sim`, if hosiery is present.
    pub evaluated_rest_transmittance: Option<f32>,
    /// Ordered validation findings.
    pub issues: Vec<MaterialValidationIssue>,
}

const MAX_DENIER: f32 = 200.0;

/// Validates PBR channel uniqueness, colorspace expectations, texture bounds,
/// and optional `ef-cloth-hair-sim` hosiery Beer-Lambert/SDF/guide-buffer sidecars.
#[must_use]
pub fn validate_material_manifest(manifest: &MaterialManifest) -> MaterialValidationReport {
    let mut issues = Vec::new();
    let mut evaluated_rest_transmittance = None;

    if manifest.material_id.trim().is_empty() {
        push_issue(
            &mut issues,
            MaterialIssueCode::EmptyMaterialId,
            "material_id must not be empty".to_owned(),
        );
    }

    let mut seen_channels = BTreeSet::new();
    for ch in &manifest.pbr_channels {
        if !seen_channels.insert(ch.channel) {
            push_issue(
                &mut issues,
                MaterialIssueCode::DuplicateChannel,
                format!("duplicate PBR channel '{:?}'", ch.channel),
            );
        }
        if ch.asset_key.trim().is_empty() {
            push_issue(
                &mut issues,
                MaterialIssueCode::EmptyAssetKey,
                format!("PBR channel '{:?}' has empty asset_key", ch.channel),
            );
        } else if let Err(err) = validate_logical_asset_key(&ch.asset_key) {
            push_issue(
                &mut issues,
                MaterialIssueCode::EmptyAssetKey,
                format!(
                    "PBR channel '{:?}' has unsafe asset_key '{}': {err}",
                    ch.channel, ch.asset_key
                ),
            );
        }
        if ch.srgb != ch.channel.expects_srgb() {
            push_issue(
                &mut issues,
                MaterialIssueCode::ColorSpaceMismatch,
                format!(
                    "PBR channel '{:?}' expects srgb={}, found srgb={}",
                    ch.channel,
                    ch.channel.expects_srgb(),
                    ch.srgb
                ),
            );
        }
        if ch.min_dim == 0 || ch.max_dim == 0 || ch.min_dim > ch.max_dim {
            push_issue(
                &mut issues,
                MaterialIssueCode::InvalidTextureBounds,
                format!(
                    "PBR channel '{:?}' has invalid texture bounds min_dim={} max_dim={}",
                    ch.channel, ch.min_dim, ch.max_dim
                ),
            );
        }
    }

    if let Some(hosiery) = &manifest.hosiery {
        evaluated_rest_transmittance = validate_hosiery_sidecar(hosiery, &mut issues);
    }

    MaterialValidationReport {
        material_id: manifest.material_id.clone(),
        passed: issues.is_empty(),
        evaluated_rest_transmittance,
        issues,
    }
}

fn validate_hosiery_sidecar(
    spec: &HosierySidecarSpec,
    issues: &mut Vec<MaterialValidationIssue>,
) -> Option<f32> {
    let params = &spec.optical_params;

    if !params.denier.is_finite() || params.denier <= 0.0 || params.denier > MAX_DENIER {
        push_issue(
            issues,
            MaterialIssueCode::InvalidHosieryDenier,
            format!(
                "denier ({}) must be finite and within (0.0, {MAX_DENIER}]",
                params.denier
            ),
        );
    }

    if !spec.max_absorption_sigma.is_finite()
        || spec.max_absorption_sigma <= 0.0
        || !params.extinction_sigma.is_finite()
        || params.extinction_sigma < 0.0
        || params.extinction_sigma > spec.max_absorption_sigma
    {
        push_issue(
            issues,
            MaterialIssueCode::InvalidHosieryAbsorption,
            format!(
                "extinction_sigma ({}) must be finite and within [0.0, {}]",
                params.extinction_sigma, spec.max_absorption_sigma
            ),
        );
    }

    if !params.rest_thickness.is_finite() || params.rest_thickness <= 0.0 {
        push_issue(
            issues,
            MaterialIssueCode::InvalidHosieryAbsorption,
            format!(
                "rest_thickness ({}) must be finite and > 0.0",
                params.rest_thickness
            ),
        );
    }

    if !params.sheen_strength.is_finite()
        || !(0.0..=1.0).contains(&params.sheen_strength)
        || !params.anisotropy.is_finite()
        || !(0.0..=1.0).contains(&params.anisotropy)
    {
        push_issue(
            issues,
            MaterialIssueCode::InvalidHosieryWeave,
            "sheen_strength and anisotropy must be finite and within [0.0, 1.0]".to_owned(),
        );
    }

    let bounds_ok = spec.min_transmittance.is_finite()
        && spec.max_transmittance.is_finite()
        && spec.min_transmittance >= 0.0
        && spec.max_transmittance <= 1.0
        && spec.min_transmittance <= spec.max_transmittance;

    let sample = evaluate_hosiery_transmittance(1.0, 1.0, params);
    if !bounds_ok
        || !sample.transmittance.is_finite()
        || sample.transmittance < spec.min_transmittance
        || sample.transmittance > spec.max_transmittance
    {
        push_issue(
            issues,
            MaterialIssueCode::InvalidHosieryTransmittance,
            format!(
                "rest transmittance ({:.4}) outside allowed bounds [{:.4}, {:.4}]",
                sample.transmittance, spec.min_transmittance, spec.max_transmittance
            ),
        );
    }

    if !params.lattice_pitch_mm.is_finite()
        || params.lattice_pitch_mm <= 0.0
        || !params.cord_radius_mm.is_finite()
        || params.cord_radius_mm < 0.0
        || params.cord_radius_mm >= 0.5 * params.lattice_pitch_mm
        || !params.knot_bulge_strength.is_finite()
        || !(0.0..=1.0).contains(&params.knot_bulge_strength)
    {
        push_issue(
            issues,
            MaterialIssueCode::InvalidHosieryWeave,
            format!(
                "invalid weave/SDF geometry: pitch={} cord_radius={} knot_bulge={}",
                params.lattice_pitch_mm, params.cord_radius_mm, params.knot_bulge_strength
            ),
        );
    } else if params.pattern != PatternKind::SolidWeave {
        let fishnet = evaluate_fishnet_coverage([0.0, 0.0], [1.0, 1.0], 0.1, params);
        if !fishnet.coverage.is_finite() || !(0.0..=1.0).contains(&fishnet.coverage) {
            push_issue(
                issues,
                MaterialIssueCode::InvalidHosieryWeave,
                format!(
                    "fishnet SDF coverage ({}) is out of [0.0, 1.0]",
                    fishnet.coverage
                ),
            );
        }
    }

    if spec.guide_buffer_checksum == 0 || spec.guide_buffer_len == 0 {
        push_issue(
            issues,
            MaterialIssueCode::InvalidGuideChecksum,
            "hosiery guide_buffer_checksum and guide_buffer_len must both be non-zero".to_owned(),
        );
    }

    Some(sample.transmittance)
}

fn push_issue(issues: &mut Vec<MaterialValidationIssue>, code: MaterialIssueCode, message: String) {
    issues.push(MaterialValidationIssue { code, message });
}
