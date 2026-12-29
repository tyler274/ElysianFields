//! Pure-Rust bridge converting `bevy-gemcut-core` gemstone cuts and mineral
//! profiles into sharp-normal triangle buffers and tabletop Stellaron crystal
//! descriptors with WebGL2 LDR hue-clamping preservation.

use bevy_gemcut_core::format::{GemDesign, GemFormatError};
use bevy_gemcut_core::geometry::{GemGeometryError, GemMesh, build_gem_mesh};
use bevy_gemcut_core::optics::{MineralKind, MineralProfile, RaytraceConfig, trace_gem_optics};
use bevy_gemcut_core::presets::PresetCut;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Mirror of `scene_3d::STELLARON_ALPHA_MIN` for non-PBR pure-Rust consumers.
pub const GEM_STELLARON_ALPHA_MIN: f32 = 0.45;
/// Mirror of `scene_3d::STELLARON_ALPHA_MAX` for non-PBR pure-Rust consumers.
pub const GEM_STELLARON_ALPHA_MAX: f32 = 0.80;
/// Mirror of `scene_3d::STELLARON_MAX_HDR_EMISSIVE` for non-PBR pure-Rust consumers.
pub const GEM_STELLARON_MAX_HDR_EMISSIVE: f32 = 2.60;
/// Mirror of `scene_3d::STELLARON_LDR_MAX_BASE_EMISSIVE` for WebGL2 hue-clamping safety.
pub const GEM_STELLARON_LDR_MAX_BASE_EMISSIVE: f32 = 0.80;

/// Errors raised when converting a `bevy-gemcut-core` cut into tabletop crystal buffers.
#[derive(Debug, Error)]
pub enum GemcutBridgeError {
    #[error("crystal scale must be positive and finite (got {0})")]
    InvalidScale(f32),
    #[error("generated crystal mesh buffer is invalid: {0}")]
    InvalidBuffer(String),
    #[error("gem design parse error: {0}")]
    Format(#[from] GemFormatError),
    #[error("gem geometry build error: {0}")]
    Geometry(#[from] GemGeometryError),
}

/// Pure-Rust tabletop Stellaron / Mana / Relic crystal color variants
/// covering the four primary seat palettes (cyan, emerald green, amber gold,
/// magenta) plus sapphire blue.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StellaronGemVariant {
    /// Amber gold (Astral / Commander / Seat 2).
    #[default]
    AmberGold,
    /// Cyan (Preservation / Shield / Seat 0).
    Cyan,
    /// Emerald green (Hunt / Abundance / Seat 1).
    EmeraldGreen,
    /// Magenta (Void / Seat 3).
    Magenta,
    /// Sapphire blue (Erudition / Remembrance).
    Sapphire,
}

impl StellaronGemVariant {
    /// Complete ordered list of all five tabletop crystal variants.
    pub const ALL: [Self; 5] = [
        Self::AmberGold,
        Self::Cyan,
        Self::EmeraldGreen,
        Self::Magenta,
        Self::Sapphire,
    ];

    /// Stable machine key matching the tabletop palette color family.
    #[must_use]
    pub const fn color_family(self) -> &'static str {
        match self {
            Self::AmberGold => "amber_gold",
            Self::Cyan => "cyan",
            Self::EmeraldGreen => "emerald_green",
            Self::Magenta => "magenta",
            Self::Sapphire => "sapphire",
        }
    }

    /// Maps a mineral profile to its canonical tabletop crystal color family.
    #[must_use]
    pub const fn from_mineral(mineral: MineralKind) -> Self {
        match mineral {
            MineralKind::Diamond
            | MineralKind::Zircon
            | MineralKind::Yag
            | MineralKind::CubicZirconia
            | MineralKind::Moissanite => Self::Cyan,
            MineralKind::Emerald | MineralKind::Tourmaline | MineralKind::Sphene => {
                Self::EmeraldGreen
            }
            MineralKind::Garnet | MineralKind::Tanzanite => Self::Magenta,
            MineralKind::Corundum => Self::Sapphire,
            MineralKind::Quartz => Self::AmberGold,
        }
    }

    /// Base translucent sRGB RGBA tint matching `scene_3d::StellaronCrystalVariant::pbr_spec`.
    #[must_use]
    pub const fn base_rgba(self) -> [f32; 4] {
        match self {
            Self::AmberGold => [1.00, 0.72, 0.04, 0.74],
            Self::Cyan => [0.02, 0.88, 1.00, 0.72],
            Self::EmeraldGreen => [0.04, 0.98, 0.28, 0.72],
            Self::Magenta => [0.74, 0.06, 1.00, 0.74],
            Self::Sapphire => [0.04, 0.26, 1.00, 0.74],
        }
    }

    /// Base linear HDR emissive RGB matching `scene_3d::StellaronCrystalVariant::pbr_spec`.
    #[must_use]
    pub const fn emissive_rgb_hdr(self) -> [f32; 3] {
        match self {
            Self::AmberGold => [2.10, 1.26, 0.04],
            Self::Cyan => [0.02, 1.62, 2.10],
            Self::EmeraldGreen => [0.04, 2.08, 0.32],
            Self::Magenta => [1.48, 0.04, 2.10],
            Self::Sapphire => [0.04, 0.36, 2.12],
        }
    }

    /// Metallic facet factor matching `scene_3d::StellaronCrystalVariant::pbr_spec`.
    #[must_use]
    pub const fn metallic(self) -> f32 {
        match self {
            Self::AmberGold => 0.64,
            Self::Cyan => 0.56,
            Self::EmeraldGreen => 0.58,
            Self::Magenta => 0.60,
            Self::Sapphire => 0.62,
        }
    }

    /// Perceptual roughness matching `scene_3d::StellaronCrystalVariant::pbr_spec`.
    #[must_use]
    pub const fn perceptual_roughness(self) -> f32 {
        match self {
            Self::AmberGold | Self::Magenta => 0.12,
            Self::Cyan | Self::EmeraldGreen => 0.11,
            Self::Sapphire => 0.10,
        }
    }

    /// Fresnel reflectance matching `scene_3d::StellaronCrystalVariant::pbr_spec`.
    #[must_use]
    pub const fn reflectance(self) -> f32 {
        match self {
            Self::AmberGold | Self::EmeraldGreen => 0.74,
            Self::Cyan => 0.76,
            Self::Magenta => 0.72,
            Self::Sapphire => 0.78,
        }
    }

    /// Computes proportionally clamped linear emissive RGB preserving exact hue
    /// ratios under WebGL2 LDR (`ldr_safe = true`) using the same ceiling as
    /// `scene_3d::StellaronCrystalPbrSpec::effective_emissive_rgb`.
    #[must_use]
    pub fn effective_emissive_rgb(self, ldr_safe: bool) -> [f32; 3] {
        clamp_emissive_preserving_hue(self.emissive_rgb_hdr(), ldr_safe)
    }
}

/// Proportionally scales linear RGB emissive values down into `[0.0, 0.80]` when
/// `ldr_safe` is enabled so WebGL2 pulsing (`* 1.22 <= 1.0`) never clips channels
/// toward pale yellow or white.
#[must_use]
pub fn clamp_emissive_preserving_hue(emissive_rgb: [f32; 3], ldr_safe: bool) -> [f32; 3] {
    let er = sanitize_unit(emissive_rgb[0], 0.5, GEM_STELLARON_MAX_HDR_EMISSIVE);
    let eg = sanitize_unit(emissive_rgb[1], 0.5, GEM_STELLARON_MAX_HDR_EMISSIVE);
    let eb = sanitize_unit(emissive_rgb[2], 0.5, GEM_STELLARON_MAX_HDR_EMISSIVE);
    if !ldr_safe {
        return [er, eg, eb];
    }
    let peak = er.max(eg).max(eb);
    if peak <= GEM_STELLARON_LDR_MAX_BASE_EMISSIVE || peak <= f32::EPSILON {
        return [er, eg, eb];
    }
    let scale = GEM_STELLARON_LDR_MAX_BASE_EMISSIVE / peak;
    [er * scale, eg * scale, eb * scale]
}

/// Pure-Rust sharp-normal triangle mesh buffers converted from a `GemMesh`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GemCrystalMeshBuffers {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub face_count: usize,
    pub is_watertight: bool,
    pub is_bounded: bool,
    pub source_cut_id: String,
    pub scale: f32,
}

impl GemCrystalMeshBuffers {
    /// Validates non-empty indexed geometry, positive finite scale, finite coordinates, and unit-length normals.
    pub fn validate(&self) -> Result<(), GemcutBridgeError> {
        if !self.scale.is_finite() || self.scale <= 0.0 {
            return Err(GemcutBridgeError::InvalidScale(self.scale));
        }
        if self.positions.is_empty() {
            return Err(GemcutBridgeError::InvalidBuffer(
                "positions buffer is empty".to_owned(),
            ));
        }
        if self.positions.len() != self.normals.len() {
            return Err(GemcutBridgeError::InvalidBuffer(format!(
                "positions len {} != normals len {}",
                self.positions.len(),
                self.normals.len()
            )));
        }
        if self.indices.is_empty() || !self.indices.len().is_multiple_of(3) {
            return Err(GemcutBridgeError::InvalidBuffer(format!(
                "indices len {} must be non-zero multiple of 3",
                self.indices.len()
            )));
        }
        let max_idx = self.positions.len() as u32;
        for &idx in &self.indices {
            if idx >= max_idx {
                return Err(GemcutBridgeError::InvalidBuffer(format!(
                    "index {idx} out of bounds for {} vertices",
                    max_idx
                )));
            }
        }
        for (i, (&p, &n)) in self.positions.iter().zip(self.normals.iter()).enumerate() {
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return Err(GemcutBridgeError::InvalidBuffer(format!(
                    "non-finite position at vertex {i}"
                )));
            }
            if !n[0].is_finite() || !n[1].is_finite() || !n[2].is_finite() {
                return Err(GemcutBridgeError::InvalidBuffer(format!(
                    "non-finite normal at vertex {i}"
                )));
            }
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if (len - 1.0).abs() > 1.0e-3 {
                return Err(GemcutBridgeError::InvalidBuffer(format!(
                    "normal at vertex {i} is not unit length ({len})"
                )));
            }
        }
        Ok(())
    }
}

/// Complete tabletop crystal descriptor combining `bevy-gemcut-core` cut/mineral
/// optical data with a `StellaronCrystalVariant` palette and LDR-clamped emissive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GemstoneCrystalDescriptor {
    pub cut: PresetCut,
    pub cut_id: String,
    pub mineral: MineralKind,
    pub mineral_name: String,
    pub variant: StellaronGemVariant,
    pub color_family: String,
    pub refractive_index: f64,
    pub dispersion: f64,
    pub critical_angle_deg: f64,
    pub base_rgba: [f32; 4],
    pub emissive_rgb_hdr: [f32; 3],
    pub emissive_rgb_ldr: [f32; 3],
    pub metallic: f32,
    pub perceptual_roughness: f32,
    pub reflectance: f32,
    pub optical_iso_brightness: f64,
    pub optical_fire: f64,
    pub scale: f32,
}

/// Converts any [`GemDesign`] into validated sharp-normal triangle buffers.
pub fn build_gem_crystal_buffers(
    design: &GemDesign,
    source_cut_id: &str,
    scale: f32,
) -> Result<GemCrystalMeshBuffers, GemcutBridgeError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(GemcutBridgeError::InvalidScale(scale));
    }
    let mesh: GemMesh = build_gem_mesh(design)?;
    let positions: Vec<[f32; 3]> = mesh
        .sharp_vertices
        .iter()
        .map(|v| {
            [
                (v.x as f32) * scale,
                (v.y as f32) * scale,
                (v.z as f32) * scale,
            ]
        })
        .collect();
    let normals: Vec<[f32; 3]> = mesh
        .sharp_normals
        .iter()
        .map(|n| normalize_or_up([n.x as f32, n.y as f32, n.z as f32]))
        .collect();
    let buffers = GemCrystalMeshBuffers {
        positions,
        normals,
        indices: mesh.indices,
        face_count: mesh.metrics.face_count,
        is_watertight: mesh.metrics.is_watertight,
        is_bounded: mesh.metrics.is_bounded,
        source_cut_id: source_cut_id.to_owned(),
        scale,
    };
    buffers.validate()?;
    Ok(buffers)
}

/// Converts one of the 12 built-in [`PresetCut`] diagrams into sharp-normal triangle buffers.
pub fn build_preset_crystal_buffers(
    cut: PresetCut,
    scale: f32,
) -> Result<GemCrystalMeshBuffers, GemcutBridgeError> {
    let design = cut.to_design()?;
    build_gem_crystal_buffers(&design, cut.id(), scale)
}

/// Builds a [`GemstoneCrystalDescriptor`] pairing a [`PresetCut`], [`MineralKind`],
/// and tabletop [`StellaronGemVariant`] while preserving WebGL2 LDR hue clamping.
pub fn build_gemstone_crystal_descriptor(
    cut: PresetCut,
    mineral: MineralKind,
    variant: StellaronGemVariant,
    scale: f32,
) -> Result<GemstoneCrystalDescriptor, GemcutBridgeError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(GemcutBridgeError::InvalidScale(scale));
    }
    let design = cut.to_design()?;
    let mesh = build_gem_mesh(&design)?;
    let profile = MineralProfile::from_kind(mineral);
    let rt = RaytraceConfig {
        grid_res: 8,
        max_bounces: 12,
        spectral_samples: 3,
        tilt_angles_deg: vec![0.0, 8.0],
    };
    let optics = trace_gem_optics(&mesh, &profile, &rt);

    let emissive_rgb_hdr = variant.emissive_rgb_hdr();
    let emissive_rgb_ldr = variant.effective_emissive_rgb(true);
    let raw_base = variant.base_rgba();
    let base_rgba = [
        raw_base[0].clamp(0.0, 1.0),
        raw_base[1].clamp(0.0, 1.0),
        raw_base[2].clamp(0.0, 1.0),
        raw_base[3].clamp(GEM_STELLARON_ALPHA_MIN, GEM_STELLARON_ALPHA_MAX),
    ];

    // Slightly sharpen perceptual roughness for higher-RI stones while staying glossy.
    let ri_factor = ((profile.refractive_index - 1.5) / 1.15).clamp(0.0, 1.0) as f32;
    let perceptual_roughness =
        (variant.perceptual_roughness() * (1.0 - 0.30 * ri_factor)).clamp(0.05, 0.25);

    Ok(GemstoneCrystalDescriptor {
        cut,
        cut_id: cut.id().to_owned(),
        mineral,
        mineral_name: profile.name.to_owned(),
        variant,
        color_family: variant.color_family().to_owned(),
        refractive_index: profile.refractive_index,
        dispersion: profile.dispersion,
        critical_angle_deg: profile.critical_angle_rad().to_degrees(),
        base_rgba,
        emissive_rgb_hdr,
        emissive_rgb_ldr,
        metallic: variant.metallic(),
        perceptual_roughness,
        reflectance: variant.reflectance(),
        optical_iso_brightness: optics.iso_brightness,
        optical_fire: optics.fire,
        scale,
    })
}

/// Builds both sharp-normal triangle buffers and the matching descriptor in one call.
pub fn build_gemcut_crystal_asset(
    cut: PresetCut,
    mineral: MineralKind,
    variant: StellaronGemVariant,
    scale: f32,
) -> Result<(GemCrystalMeshBuffers, GemstoneCrystalDescriptor), GemcutBridgeError> {
    let buffers = build_preset_crystal_buffers(cut, scale)?;
    let descriptor = build_gemstone_crystal_descriptor(cut, mineral, variant, scale)?;
    Ok((buffers, descriptor))
}

#[cfg(feature = "3d-pbr")]
impl From<StellaronGemVariant> for crate::scene_3d::StellaronCrystalVariant {
    fn from(value: StellaronGemVariant) -> Self {
        match value {
            StellaronGemVariant::AmberGold => Self::AstralGold,
            StellaronGemVariant::Cyan => Self::PreservationCyan,
            StellaronGemVariant::EmeraldGreen => Self::HuntEmerald,
            StellaronGemVariant::Magenta => Self::NihilityViolet,
            StellaronGemVariant::Sapphire => Self::EruditionSapphire,
        }
    }
}

#[cfg(feature = "3d-pbr")]
impl From<crate::scene_3d::StellaronCrystalVariant> for StellaronGemVariant {
    fn from(value: crate::scene_3d::StellaronCrystalVariant) -> Self {
        match value {
            crate::scene_3d::StellaronCrystalVariant::AstralGold => Self::AmberGold,
            crate::scene_3d::StellaronCrystalVariant::PreservationCyan => Self::Cyan,
            crate::scene_3d::StellaronCrystalVariant::HuntEmerald => Self::EmeraldGreen,
            crate::scene_3d::StellaronCrystalVariant::NihilityViolet => Self::Magenta,
            crate::scene_3d::StellaronCrystalVariant::EruditionSapphire => Self::Sapphire,
        }
    }
}

/// Converts pure-Rust sharp-normal crystal buffers into a Bevy `Mesh`.
#[cfg(feature = "3d-pbr")]
#[must_use]
pub fn build_bevy_gem_mesh(buffers: &GemCrystalMeshBuffers) -> bevy::mesh::Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, Mesh, PrimitiveTopology};

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, buffers.positions.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, buffers.normals.clone());
    mesh.insert_indices(Indices::U32(buffers.indices.clone()));
    mesh
}

/// Convenience helper converting a [`PresetCut`] directly into a Bevy `Mesh`.
#[cfg(feature = "3d-pbr")]
pub fn build_stellaron_preset_mesh(
    cut: PresetCut,
    scale: f32,
) -> Result<bevy::mesh::Mesh, GemcutBridgeError> {
    let buffers = build_preset_crystal_buffers(cut, scale)?;
    Ok(build_bevy_gem_mesh(&buffers))
}

/// Builds a Bevy translucent [`StandardMaterial`] for a [`GemstoneCrystalDescriptor`]
/// while reusing `scene_3d::StellaronCrystalPbrSpec` LDR/HDR hue clamping verbatim.
#[cfg(feature = "3d-pbr")]
#[must_use]
pub fn build_bevy_gem_material(
    descriptor: &GemstoneCrystalDescriptor,
    ldr_safe: bool,
) -> bevy::pbr::StandardMaterial {
    use crate::scene_3d::StellaronCrystalPbrSpec;

    let spec = StellaronCrystalPbrSpec {
        base_rgba: descriptor.base_rgba,
        emissive_rgb: descriptor.emissive_rgb_hdr,
        metallic: descriptor.metallic,
        perceptual_roughness: descriptor.perceptual_roughness,
        reflectance: descriptor.reflectance,
    };
    spec.build_material_for_target(ldr_safe)
}

fn sanitize_unit(value: f32, fallback: f32, ceiling: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, ceiling)
    } else {
        fallback
    }
}

fn normalize_or_up(n: [f32; 3]) -> [f32; 3] {
    let len_sq = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
    if !len_sq.is_finite() || len_sq <= 1.0e-12 {
        return [0.0, 1.0, 0.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [n[0] * inv, n[1] * inv, n[2] * inv]
}
