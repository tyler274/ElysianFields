//! Extended Primary Surface Replacement (PSR) and ray-routing rules beyond
//! upstream Solari 0.20 defaults, including holographic card foils and
//! alpha-masked / refractive sheer and fishnet hosiery.

use ef_cloth_hair_sim::{HosieryPreset, PatternKind, evaluate_hosiery_transmittance};
use serde::{Deserialize, Serialize};

use crate::SolariError;

/// Material routing family governed by the extended PSR contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PsrMaterialClass {
    /// Conductor microfacet surfaces eligible for specular PSR bounces.
    Metal,
    /// Opaque dielectrics using the boosted specular-lobe sampling probability.
    Dielectric,
    /// Iridescent holographic trading-card foil with thin-film interference.
    HolographicCardFoil,
    /// Continuous knit sheer or semi-opaque hosiery evaluated via Beer-Lambert attenuation.
    AlphaMaskedSheerHosiery,
    /// Open diamond/hex fishnet or scalloped lace lattice requiring refractive continuation.
    RefractiveFishnetHosiery,
}

impl PsrMaterialClass {
    /// Stable lowercase label for reports and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Metal => "metal",
            Self::Dielectric => "dielectric",
            Self::HolographicCardFoil => "holographic_card_foil",
            Self::AlphaMaskedSheerHosiery => "alpha_masked_sheer_hosiery",
            Self::RefractiveFishnetHosiery => "refractive_fishnet_hosiery",
        }
    }

    /// Relative ray-budget multiplier consumed by the VRPT cluster allocator.
    #[must_use]
    pub const fn vrpt_priority_weight(self) -> f32 {
        match self {
            Self::Dielectric => 1.0,
            Self::Metal => 1.45,
            Self::AlphaMaskedSheerHosiery => 1.75,
            Self::HolographicCardFoil => 2.15,
            Self::RefractiveFishnetHosiery => 2.35,
        }
    }
}

/// Ray-traversal action assigned to a material class during PSR evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RayRoutingAction {
    /// Replace primary hit with specular reflection vertex when roughness permits.
    PrimarySurfaceReplace,
    /// Invoke alpha-cutout any-hit mask before committing opacity.
    AlphaCutoutAnyHit,
    /// Continue ray through open lattice / transmissive sheath with Beer-Lambert weight.
    RefractiveContinue,
    /// Split diffuse base and anisotropic/specular sheen lobes at the primary vertex.
    DualLobeSplitPsr,
    /// Shade directly without extending the PSR chain.
    DirectShadeNoPsr,
}

/// Denoiser and reconstruction guide-buffer contract required by a routed material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuideBufferContract {
    /// Linear or reversed-Z primary depth buffer is required.
    pub has_depth: bool,
    /// Motion vectors represent regular surface velocity, strictly decoupled from specular reflection motion.
    pub regular_non_specular_motion_vectors: bool,
    /// Perceptual roughness in `[0.0, 1.0]`.
    pub roughness: f32,
    /// Metallicity mask in `[0.0, 1.0]`.
    pub metallic: f32,
    /// Transmission weight in `[0.0, 1.0]`.
    pub transmission: f32,
    /// Opacity / alpha coverage mask in `[0.0, 1.0]`.
    pub alpha_coverage: f32,
    /// Thin-film index of refraction (`>= 1.0`, `1.0` disables thin-film interference).
    pub thin_film_ior: f32,
    /// Thin-film layer thickness in nanometers (`>= 0.0`).
    pub thin_film_thickness_nm: f32,
    /// Anisotropic microfiber sheen shaping factor in `[0.0, 1.0]`.
    pub anisotropy: f32,
    /// Peak sheen lobe strength in `[0.0, 1.0]`.
    pub sheen_strength: f32,
    /// Knot skin-bulge normal perturbation magnitude (`>= 0.0`).
    pub normal_offset_strength: f32,
}

/// Complete PSR and ray-routing rule for one material descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PsrRoutingRule {
    /// Semantic material class.
    pub material_class: PsrMaterialClass,
    /// Selected traversal action.
    pub action: RayRoutingAction,
    /// Whether primary surface replacement may follow the specular lobe.
    pub allow_specular_psr: bool,
    /// Whether an any-hit shader is required for alpha mask or open-lattice holes.
    pub requires_any_hit_shader: bool,
    /// Priority weight forwarded to the VRPT ray budgeter.
    pub vrpt_priority_weight: f32,
    /// Validated guide-buffer channel contract.
    pub guide_buffer: GuideBufferContract,
    /// Optional source preset from `ef-cloth-hair-sim` for hosiery weaves.
    pub source_hosiery_preset: Option<HosieryPreset>,
}

/// Validate a [`GuideBufferContract`] against finiteness and range invariants.
pub fn validate_guide_buffer(contract: &GuideBufferContract) -> Result<(), SolariError> {
    if !contract.has_depth {
        return Err(SolariError::InvalidGuideBuffer(
            "guide buffer requires depth channel",
        ));
    }
    if !contract.regular_non_specular_motion_vectors {
        return Err(SolariError::InvalidGuideBuffer(
            "guide buffer must provide regular non-specular motion vectors",
        ));
    }
    for (name, value) in [
        ("roughness", contract.roughness),
        ("metallic", contract.metallic),
        ("transmission", contract.transmission),
        ("alpha_coverage", contract.alpha_coverage),
        ("anisotropy", contract.anisotropy),
        ("sheen_strength", contract.sheen_strength),
    ] {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err(SolariError::NonFiniteOrOutOfRange(name));
        }
    }
    if !contract.thin_film_ior.is_finite() || contract.thin_film_ior < 1.0 {
        return Err(SolariError::InvalidGuideBuffer(
            "thin_film_ior must be finite and >= 1.0",
        ));
    }
    if !contract.thin_film_thickness_nm.is_finite() || contract.thin_film_thickness_nm < 0.0 {
        return Err(SolariError::InvalidGuideBuffer(
            "thin_film_thickness_nm must be finite and >= 0.0",
        ));
    }
    if !contract.normal_offset_strength.is_finite() || contract.normal_offset_strength < 0.0 {
        return Err(SolariError::InvalidGuideBuffer(
            "normal_offset_strength must be finite and >= 0.0",
        ));
    }
    Ok(())
}

/// Build the PSR routing rule for a metallic conductor surface.
pub fn route_metal_material(roughness: f32) -> Result<PsrRoutingRule, SolariError> {
    let allow_specular_psr = roughness <= 0.35;
    let guide_buffer = GuideBufferContract {
        has_depth: true,
        regular_non_specular_motion_vectors: true,
        roughness,
        metallic: 1.0,
        transmission: 0.0,
        alpha_coverage: 1.0,
        thin_film_ior: 1.0,
        thin_film_thickness_nm: 0.0,
        anisotropy: 0.0,
        sheen_strength: 0.0,
        normal_offset_strength: 0.0,
    };
    validate_guide_buffer(&guide_buffer)?;
    Ok(PsrRoutingRule {
        material_class: PsrMaterialClass::Metal,
        action: if allow_specular_psr {
            RayRoutingAction::PrimarySurfaceReplace
        } else {
            RayRoutingAction::DirectShadeNoPsr
        },
        allow_specular_psr,
        requires_any_hit_shader: false,
        vrpt_priority_weight: PsrMaterialClass::Metal.vrpt_priority_weight(),
        guide_buffer,
        source_hosiery_preset: None,
    })
}

/// Build the PSR routing rule for an opaque dielectric surface.
pub fn route_dielectric_material(roughness: f32, ior: f32) -> Result<PsrRoutingRule, SolariError> {
    let allow_specular_psr = roughness <= 0.25;
    let guide_buffer = GuideBufferContract {
        has_depth: true,
        regular_non_specular_motion_vectors: true,
        roughness,
        metallic: 0.0,
        transmission: 0.0,
        alpha_coverage: 1.0,
        thin_film_ior: ior,
        thin_film_thickness_nm: 0.0,
        anisotropy: 0.0,
        sheen_strength: 0.0,
        normal_offset_strength: 0.0,
    };
    validate_guide_buffer(&guide_buffer)?;
    Ok(PsrRoutingRule {
        material_class: PsrMaterialClass::Dielectric,
        action: if allow_specular_psr {
            RayRoutingAction::DualLobeSplitPsr
        } else {
            RayRoutingAction::DirectShadeNoPsr
        },
        allow_specular_psr,
        requires_any_hit_shader: false,
        vrpt_priority_weight: PsrMaterialClass::Dielectric.vrpt_priority_weight(),
        guide_buffer,
        source_hosiery_preset: None,
    })
}

/// Build the PSR routing rule for an iridescent holographic card foil layer.
pub fn route_holographic_card_foil(
    roughness: f32,
    thin_film_ior: f32,
    thin_film_thickness_nm: f32,
) -> Result<PsrRoutingRule, SolariError> {
    let guide_buffer = GuideBufferContract {
        has_depth: true,
        regular_non_specular_motion_vectors: true,
        roughness,
        metallic: 0.85,
        transmission: 0.0,
        alpha_coverage: 1.0,
        thin_film_ior,
        thin_film_thickness_nm,
        anisotropy: 0.65,
        sheen_strength: 0.35,
        normal_offset_strength: 0.0,
    };
    validate_guide_buffer(&guide_buffer)?;
    Ok(PsrRoutingRule {
        material_class: PsrMaterialClass::HolographicCardFoil,
        action: RayRoutingAction::DualLobeSplitPsr,
        allow_specular_psr: true,
        requires_any_hit_shader: false,
        vrpt_priority_weight: PsrMaterialClass::HolographicCardFoil.vrpt_priority_weight(),
        guide_buffer,
        source_hosiery_preset: None,
    })
}

/// Build a PSR routing rule directly from an [`ef_cloth_hair_sim::HosieryPreset`].
pub fn route_hosiery_material(
    preset: HosieryPreset,
    cos_theta_v: f32,
    area_stretch: f32,
) -> Result<PsrRoutingRule, SolariError> {
    if !cos_theta_v.is_finite() || !(0.0..=1.0).contains(&cos_theta_v) {
        return Err(SolariError::NonFiniteOrOutOfRange("cos_theta_v"));
    }
    if !area_stretch.is_finite() || area_stretch <= 0.0 {
        return Err(SolariError::NonFiniteOrOutOfRange("area_stretch"));
    }
    let params = preset.optical_params();
    let sample = evaluate_hosiery_transmittance(cos_theta_v, area_stretch, &params);
    let is_open_lattice = matches!(
        params.pattern,
        PatternKind::FishnetDiamond | PatternKind::FishnetHex | PatternKind::LaceTrim
    );

    let (material_class, action, requires_any_hit_shader, thin_film_ior) = if is_open_lattice {
        (
            PsrMaterialClass::RefractiveFishnetHosiery,
            RayRoutingAction::RefractiveContinue,
            true,
            1.53,
        )
    } else if sample.transmittance >= 0.35 {
        (
            PsrMaterialClass::AlphaMaskedSheerHosiery,
            RayRoutingAction::DualLobeSplitPsr,
            true,
            1.48,
        )
    } else {
        (
            PsrMaterialClass::AlphaMaskedSheerHosiery,
            RayRoutingAction::AlphaCutoutAnyHit,
            true,
            1.46,
        )
    };

    let guide_buffer = GuideBufferContract {
        has_depth: true,
        regular_non_specular_motion_vectors: true,
        roughness: (0.28 + (1.0 - params.anisotropy) * 0.45).clamp(0.0, 1.0),
        metallic: 0.0,
        transmission: sample.transmittance,
        alpha_coverage: sample.opacity,
        thin_film_ior,
        thin_film_thickness_nm: (params.rest_thickness * 1_000.0).max(0.0),
        anisotropy: params.anisotropy.clamp(0.0, 1.0),
        sheen_strength: params.sheen_strength.clamp(0.0, 1.0),
        normal_offset_strength: params.knot_bulge_strength.max(0.0),
    };
    validate_guide_buffer(&guide_buffer)?;

    Ok(PsrRoutingRule {
        material_class,
        action,
        allow_specular_psr: is_open_lattice || params.sheen_strength >= 0.30,
        requires_any_hit_shader,
        vrpt_priority_weight: material_class.vrpt_priority_weight(),
        guide_buffer,
        source_hosiery_preset: Some(preset),
    })
}

/// Build the canonical PSR rule catalog covering metals, dielectrics, holographic foils,
/// and all seven built-in [`HosieryPreset`] weaves.
pub fn canonical_psr_catalog() -> Result<Vec<PsrRoutingRule>, SolariError> {
    let mut rules = Vec::with_capacity(3 + HosieryPreset::ALL.len());
    rules.push(route_metal_material(0.18)?);
    rules.push(route_dielectric_material(0.22, 1.5)?);
    rules.push(route_holographic_card_foil(0.12, 1.62, 380.0)?);
    for preset in HosieryPreset::ALL {
        rules.push(route_hosiery_material(preset, 0.72, 1.15)?);
    }
    Ok(rules)
}
