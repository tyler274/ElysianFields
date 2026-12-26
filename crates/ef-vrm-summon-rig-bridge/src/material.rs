//! Sheer/fishnet hosiery denier and tabletop card-foil material parameter table
//! with alpha-masked/transmissive ray rules, anisotropic roughness clamps, and NaN checks.

use ef_cloth_hair_sim::{
    FishnetSample, HosieryOpticalParams, HosieryPreset, HosierySample, PatternKind,
    evaluate_fishnet_coverage, evaluate_hosiery_transmittance,
};
use serde::{Deserialize, Serialize};

use crate::error::{Result, VrmSummonError};

/// Minimum allowed anisotropic roughness along either tangent axis.
pub const MIN_ANISO_ROUGHNESS: f32 = 0.04;
/// Maximum allowed anisotropic roughness along either tangent axis.
pub const MAX_ANISO_ROUGHNESS: f32 = 0.96;
/// Minimum permitted hosiery yarn denier.
pub const MIN_DENIER: f32 = 3.0;
/// Maximum permitted hosiery yarn denier.
pub const MAX_DENIER: f32 = 200.0;
/// Minimum permitted dielectric IOR for transmissive ray paths.
pub const MIN_IOR: f32 = 1.0;
/// Maximum permitted dielectric IOR for transmissive ray paths.
pub const MAX_IOR: f32 = 2.5;
/// Minimum permitted alpha-mask cutoff threshold.
pub const MIN_ALPHA_CUTOFF: f32 = 0.05;
/// Maximum permitted alpha-mask cutoff threshold.
pub const MAX_ALPHA_CUTOFF: f32 = 0.95;

/// Path-tracing ray evaluation rule assigned to a summon or card material.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum RayRule {
    /// Standard opaque BRDF evaluation with full shadow occlusion.
    Opaque,
    /// Cutout alpha-masked shadow/specular rule (fishnet, lace, etched foil filigree).
    AlphaMasked {
        /// Cutout threshold strictly within `[MIN_ALPHA_CUTOFF, MAX_ALPHA_CUTOFF]`.
        cutoff: f32,
        /// Whether specular sheen retains analytical coverage above Nyquist.
        preserve_specular_sheen: bool,
    },
    /// Physically bounded Beer-Lambert/Fresnel transmission rule (sheer hosiery, clearcoat).
    Transmissive {
        /// Index of refraction strictly within `[MIN_IOR, MAX_IOR]`.
        ior: f32,
        /// Maximum permitted secondary transmission bounces.
        max_bounces: u8,
    },
}

/// Foil finish tier for Bevy 0.20 tabletop cards paired with summoned VRM actors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoilFinish {
    /// Uncoated matte cardstock base layer.
    MatteCardstock,
    /// Selective satin spot-foil border and emblem overlay.
    SatinSpotFoil,
    /// Micro-grooved prismatic etched foil with directional diffraction.
    PrismaticEtchedFoil,
    /// Full starlight holographic clearcoat foil.
    StarlightHolographic,
}

impl FoilFinish {
    /// All four canonical tabletop card-foil finishes in order.
    pub const ALL: [Self; 4] = [
        Self::MatteCardstock,
        Self::SatinSpotFoil,
        Self::PrismaticEtchedFoil,
        Self::StarlightHolographic,
    ];

    /// Machine-readable identifier for manifests and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MatteCardstock => "matte_cardstock",
            Self::SatinSpotFoil => "satin_spot_foil",
            Self::PrismaticEtchedFoil => "prismatic_etched_foil",
            Self::StarlightHolographic => "starlight_holographic",
        }
    }
}

/// Material descriptor coupling an `ef-cloth-hair-sim` hosiery preset with ray rules
/// and clamped anisotropic roughness parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryMaterialEntry {
    /// Stable material identifier key.
    pub material_id: String,
    /// Source preset from `ef-cloth-hair-sim`.
    pub preset: HosieryPreset,
    /// Calibrated optical and lattice parameters.
    pub optics: HosieryOpticalParams,
    /// Clamped tangent-U roughness in `[MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS]`.
    pub roughness_u: f32,
    /// Clamped tangent-V roughness in `[MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS]`.
    pub roughness_v: f32,
    /// Path-tracing ray rule (transmissive for solid weave, alpha-masked for open lattice).
    pub ray_rule: RayRule,
    /// Reactive mask flag instructing upscalers (DLSS/FSR/XeSS) to protect fine weave edges.
    pub reactive_mask_protected: bool,
}

/// Tabletop card-foil material descriptor paired with Scene 9 path-traced bevel/foil shading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardFoilMaterialEntry {
    /// Stable material identifier key.
    pub material_id: String,
    /// Card foil finish tier.
    pub finish: FoilFinish,
    /// Metallic reflectance weight in `[0.0, 1.0]`.
    pub metallic: f32,
    /// Clearcoat glaze weight in `[0.0, 1.0]`.
    pub clearcoat: f32,
    /// Iridescence diffraction intensity in `[0.0, 1.0]`.
    pub iridescence: f32,
    /// Clamped tangent-U roughness in `[MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS]`.
    pub roughness_u: f32,
    /// Clamped tangent-V roughness in `[MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS]`.
    pub roughness_v: f32,
    /// Path-tracing ray rule.
    pub ray_rule: RayRule,
}

/// Complete validated table of hosiery and card-foil materials for G43 rendering bridges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonMaterialTable {
    /// Hosiery presets spanning sheer solid weaves, diamond fishnets, and lace trim.
    pub hosiery_entries: Vec<HosieryMaterialEntry>,
    /// Tabletop card-foil finishes spanning matte cardstock through starlight holographic.
    pub card_foil_entries: Vec<CardFoilMaterialEntry>,
}

/// Combined optical sample returned when evaluating a [`HosieryMaterialEntry`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryMaterialEvaluation {
    /// Material identifier evaluated.
    pub material_id: String,
    /// Transmittance, opacity, and anisotropic sheen sample.
    pub optics_sample: HosierySample,
    /// Anti-aliased lattice coverage and knot-bulge sample.
    pub fishnet_sample: FishnetSample,
    /// True if the entry uses an alpha-masked ray rule.
    pub alpha_masked: bool,
    /// True if all output values are finite and within physical bounds.
    pub all_finite: bool,
}

/// Clamps anisotropic `(roughness_u, roughness_v)` safely into `[MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS]`.
///
/// Non-finite inputs fall back to the safe midpoint `0.35`.
#[must_use]
pub fn clamp_anisotropic_roughness(roughness_u: f32, roughness_v: f32) -> (f32, f32) {
    let ru = if roughness_u.is_finite() {
        roughness_u.clamp(MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS)
    } else {
        0.35
    };
    let rv = if roughness_v.is_finite() {
        roughness_v.clamp(MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS)
    } else {
        0.35
    };
    (ru, rv)
}

/// Builds the default canonical [`SummonMaterialTable`] covering all 7 `HosieryPreset`s
/// and all 4 `FoilFinish` tiers.
#[must_use]
pub fn default_summon_material_table() -> SummonMaterialTable {
    let hosiery_entries = HosieryPreset::ALL
        .into_iter()
        .map(hosiery_entry_for_preset)
        .collect();

    let card_foil_entries = vec![
        CardFoilMaterialEntry {
            material_id: "card_matte_cardstock".to_owned(),
            finish: FoilFinish::MatteCardstock,
            metallic: 0.0,
            clearcoat: 0.05,
            iridescence: 0.0,
            roughness_u: 0.72,
            roughness_v: 0.74,
            ray_rule: RayRule::Opaque,
        },
        CardFoilMaterialEntry {
            material_id: "card_satin_spot_foil".to_owned(),
            finish: FoilFinish::SatinSpotFoil,
            metallic: 0.65,
            clearcoat: 0.45,
            iridescence: 0.28,
            roughness_u: 0.28,
            roughness_v: 0.42,
            ray_rule: RayRule::Transmissive {
                ior: 1.50,
                max_bounces: 2,
            },
        },
        CardFoilMaterialEntry {
            material_id: "card_prismatic_etched_foil".to_owned(),
            finish: FoilFinish::PrismaticEtchedFoil,
            metallic: 0.88,
            clearcoat: 0.72,
            iridescence: 0.78,
            roughness_u: 0.14,
            roughness_v: 0.36,
            ray_rule: RayRule::AlphaMasked {
                cutoff: 0.38,
                preserve_specular_sheen: true,
            },
        },
        CardFoilMaterialEntry {
            material_id: "card_starlight_holographic".to_owned(),
            finish: FoilFinish::StarlightHolographic,
            metallic: 0.96,
            clearcoat: 0.95,
            iridescence: 1.0,
            roughness_u: 0.08,
            roughness_v: 0.24,
            ray_rule: RayRule::Transmissive {
                ior: 1.58,
                max_bounces: 3,
            },
        },
    ];

    SummonMaterialTable {
        hosiery_entries,
        card_foil_entries,
    }
}

/// Validates a single [`HosieryMaterialEntry`].
pub fn validate_hosiery_entry(entry: &HosieryMaterialEntry) -> Result<()> {
    if entry.material_id.trim().is_empty() {
        return Err(VrmSummonError::EmptyIdentifier {
            field: "hosiery.material_id",
        });
    }
    let o = &entry.optics;
    check_bounded(
        &entry.material_id,
        "denier",
        o.denier,
        MIN_DENIER,
        MAX_DENIER,
    )?;
    check_bounded(
        &entry.material_id,
        "extinction_sigma",
        o.extinction_sigma,
        0.0,
        200.0,
    )?;
    check_bounded(
        &entry.material_id,
        "rest_thickness",
        o.rest_thickness,
        0.001,
        2.0,
    )?;
    check_bounded(
        &entry.material_id,
        "sheen_strength",
        o.sheen_strength,
        0.0,
        1.0,
    )?;
    check_bounded(&entry.material_id, "anisotropy", o.anisotropy, 0.0, 1.0)?;
    check_bounded(
        &entry.material_id,
        "lattice_pitch_mm",
        o.lattice_pitch_mm,
        0.05,
        50.0,
    )?;
    check_bounded(
        &entry.material_id,
        "cord_radius_mm",
        o.cord_radius_mm,
        0.0,
        25.0,
    )?;
    check_bounded(
        &entry.material_id,
        "knot_bulge_strength",
        o.knot_bulge_strength,
        0.0,
        1.0,
    )?;
    check_bounded(
        &entry.material_id,
        "roughness_u",
        entry.roughness_u,
        MIN_ANISO_ROUGHNESS,
        MAX_ANISO_ROUGHNESS,
    )?;
    check_bounded(
        &entry.material_id,
        "roughness_v",
        entry.roughness_v,
        MIN_ANISO_ROUGHNESS,
        MAX_ANISO_ROUGHNESS,
    )?;
    validate_ray_rule(&entry.material_id, entry.ray_rule)?;

    match o.pattern {
        PatternKind::SolidWeave => {
            if !matches!(entry.ray_rule, RayRule::Transmissive { .. }) {
                return Err(VrmSummonError::InvalidMaterial {
                    material_id: entry.material_id.clone(),
                    reason: "solid weave hosiery must use a transmissive ray rule".to_owned(),
                });
            }
        }
        PatternKind::FishnetDiamond | PatternKind::FishnetHex | PatternKind::LaceTrim => {
            if !matches!(entry.ray_rule, RayRule::AlphaMasked { .. }) {
                return Err(VrmSummonError::InvalidMaterial {
                    material_id: entry.material_id.clone(),
                    reason: "open-lattice fishnet/lace hosiery must use an alpha_masked ray rule"
                        .to_owned(),
                });
            }
        }
    }
    Ok(())
}

/// Validates a single [`CardFoilMaterialEntry`].
pub fn validate_card_foil_entry(entry: &CardFoilMaterialEntry) -> Result<()> {
    if entry.material_id.trim().is_empty() {
        return Err(VrmSummonError::EmptyIdentifier {
            field: "card_foil.material_id",
        });
    }
    check_bounded(&entry.material_id, "metallic", entry.metallic, 0.0, 1.0)?;
    check_bounded(&entry.material_id, "clearcoat", entry.clearcoat, 0.0, 1.0)?;
    check_bounded(
        &entry.material_id,
        "iridescence",
        entry.iridescence,
        0.0,
        1.0,
    )?;
    check_bounded(
        &entry.material_id,
        "roughness_u",
        entry.roughness_u,
        MIN_ANISO_ROUGHNESS,
        MAX_ANISO_ROUGHNESS,
    )?;
    check_bounded(
        &entry.material_id,
        "roughness_v",
        entry.roughness_v,
        MIN_ANISO_ROUGHNESS,
        MAX_ANISO_ROUGHNESS,
    )?;
    validate_ray_rule(&entry.material_id, entry.ray_rule)?;
    Ok(())
}

/// Validates all hosiery and card-foil entries in `table`.
pub fn validate_material_table(table: &SummonMaterialTable) -> Result<()> {
    if table.hosiery_entries.is_empty() {
        return Err(VrmSummonError::InvalidMaterial {
            material_id: "<table.hosiery_entries>".to_owned(),
            reason: "hosiery material table must not be empty".to_owned(),
        });
    }
    if table.card_foil_entries.is_empty() {
        return Err(VrmSummonError::InvalidMaterial {
            material_id: "<table.card_foil_entries>".to_owned(),
            reason: "card foil material table must not be empty".to_owned(),
        });
    }
    for entry in &table.hosiery_entries {
        validate_hosiery_entry(entry)?;
    }
    for entry in &table.card_foil_entries {
        validate_card_foil_entry(entry)?;
    }
    Ok(())
}

/// Evaluates optical transmittance, sheen, and lattice coverage for a hosiery entry.
pub fn evaluate_hosiery_material(
    entry: &HosieryMaterialEntry,
    cos_theta_v: f32,
    area_stretch: f32,
    uv_mm: [f32; 2],
    filter_width_mm: f32,
) -> Result<HosieryMaterialEvaluation> {
    validate_hosiery_entry(entry)?;
    let optics_sample = evaluate_hosiery_transmittance(cos_theta_v, area_stretch, &entry.optics);
    let sqrt_stretch = if area_stretch.is_finite() && area_stretch > 0.0 {
        area_stretch.sqrt()
    } else {
        1.0
    };
    let fishnet_sample = evaluate_fishnet_coverage(
        uv_mm,
        [sqrt_stretch, sqrt_stretch],
        filter_width_mm,
        &entry.optics,
    );
    let all_finite = optics_sample.optical_path_length.is_finite()
        && optics_sample.transmittance.is_finite()
        && optics_sample.opacity.is_finite()
        && optics_sample.anisotropic_sheen.is_finite()
        && fishnet_sample.coverage.is_finite()
        && fishnet_sample.knot_bulge_normal_offset.is_finite()
        && fishnet_sample.ambient_occlusion.is_finite();

    Ok(HosieryMaterialEvaluation {
        material_id: entry.material_id.clone(),
        optics_sample,
        fishnet_sample,
        alpha_masked: matches!(entry.ray_rule, RayRule::AlphaMasked { .. }),
        all_finite,
    })
}

fn hosiery_entry_for_preset(preset: HosieryPreset) -> HosieryMaterialEntry {
    let optics = preset.optical_params();
    let (material_id, raw_ru, raw_rv, ray_rule) = match preset {
        HosieryPreset::Denier5UltraSheer => (
            "hosiery_5d_ultra_sheer",
            0.14,
            0.52,
            RayRule::Transmissive {
                ior: 1.48,
                max_bounces: 2,
            },
        ),
        HosieryPreset::Denier15SheerSilk => (
            "hosiery_15d_sheer_silk",
            0.18,
            0.48,
            RayRule::Transmissive {
                ior: 1.52,
                max_bounces: 2,
            },
        ),
        HosieryPreset::Denier40SemiOpaque => (
            "hosiery_40d_semi_opaque",
            0.34,
            0.58,
            RayRule::Transmissive {
                ior: 1.54,
                max_bounces: 1,
            },
        ),
        HosieryPreset::Denier80MatteTights => (
            "hosiery_80d_matte_tights",
            0.66,
            0.78,
            RayRule::Transmissive {
                ior: 1.50,
                max_bounces: 1,
            },
        ),
        HosieryPreset::FishnetFine => (
            "hosiery_fishnet_fine",
            0.22,
            0.44,
            RayRule::AlphaMasked {
                cutoff: 0.42,
                preserve_specular_sheen: true,
            },
        ),
        HosieryPreset::FishnetWide => (
            "hosiery_fishnet_wide",
            0.26,
            0.46,
            RayRule::AlphaMasked {
                cutoff: 0.45,
                preserve_specular_sheen: true,
            },
        ),
        HosieryPreset::LaceGarterTrim => (
            "hosiery_lace_garter_trim",
            0.28,
            0.56,
            RayRule::AlphaMasked {
                cutoff: 0.35,
                preserve_specular_sheen: true,
            },
        ),
    };
    let (roughness_u, roughness_v) = clamp_anisotropic_roughness(raw_ru, raw_rv);
    HosieryMaterialEntry {
        material_id: material_id.to_owned(),
        preset,
        optics,
        roughness_u,
        roughness_v,
        ray_rule,
        reactive_mask_protected: true,
    }
}

fn validate_ray_rule(material_id: &str, rule: RayRule) -> Result<()> {
    match rule {
        RayRule::Opaque => Ok(()),
        RayRule::AlphaMasked { cutoff, .. } => check_bounded(
            material_id,
            "ray_rule.cutoff",
            cutoff,
            MIN_ALPHA_CUTOFF,
            MAX_ALPHA_CUTOFF,
        ),
        RayRule::Transmissive { ior, max_bounces } => {
            check_bounded(material_id, "ray_rule.ior", ior, MIN_IOR, MAX_IOR)?;
            if max_bounces == 0 || max_bounces > 8 {
                return Err(VrmSummonError::InvalidMaterial {
                    material_id: material_id.to_owned(),
                    reason: format!("transmissive max_bounces {max_bounces} must be in 1..=8"),
                });
            }
            Ok(())
        }
    }
}

fn check_bounded(
    material_id: &str,
    field: &'static str,
    val: f32,
    min: f32,
    max: f32,
) -> Result<()> {
    if !val.is_finite() {
        return Err(VrmSummonError::NonFiniteValue { field });
    }
    if val < min || val > max {
        return Err(VrmSummonError::InvalidMaterial {
            material_id: material_id.to_owned(),
            reason: format!("{field}={val} outside [{min}, {max}]"),
        });
    }
    Ok(())
}
