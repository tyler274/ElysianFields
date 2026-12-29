//! Stockings, tights, fishnets, and lace optical specification, energy-conservation
//! checks, anti-moire filter floors, and cross-platform fallback planning.

use ef_cloth_hair_sim::{
    FishnetSample, HosieryOpticalParams, HosieryPreset, HosierySample, PatternKind,
    evaluate_fishnet_coverage, evaluate_hosiery_transmittance,
};
use serde::{Deserialize, Serialize};

use crate::ViewportPlanError;
use crate::frame_graph::PlatformRenderTarget;

/// Maximum physically plausible dielectric Fresnel F0/sheen budget for woven nylon
/// and microfiber hosiery before diffuse/transmitted energy budgets are constrained.
pub const MAX_DIELECTRIC_FRESNEL: f32 = 0.45;

/// Minimum distant-camera screen coverage (pixels per lattice period) where
/// Nyquist moire aliasing starts to demand aggressive band-limiting.
pub const NYQUIST_CRITICAL_COVERAGE_PX: f32 = 4.0;

/// Maximum mip-bias (in EV stops) applied by the anti-moire sampler plan.
pub const MAX_ANTI_MOIRE_MIP_BIAS_EV: f32 = 2.5;

/// Supported hosiery and open-lattice weave families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HosieryWeaveKind {
    /// 20-denier sheer nylon knit with grazing-angle Beer-Lambert darkening.
    SheerNylonDenier20,
    /// Dense opaque microfiber tights with low grazing sheen.
    OpaqueMicrofiber,
    /// Open rotated 45-degree diamond fishnet lattice with skin-bulge knots.
    DiamondFishnet,
    /// Scalloped floral lace trim requiring elevated band-limiting at distance.
    LaceTrim,
}

impl HosieryWeaveKind {
    /// Ordered list of every supported weave family.
    pub const ALL: [Self; 4] = [
        Self::SheerNylonDenier20,
        Self::OpaqueMicrofiber,
        Self::DiamondFishnet,
        Self::LaceTrim,
    ];

    /// Stable lowercase identifier for serialization summaries and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SheerNylonDenier20 => "sheer_nylon_denier_20",
            Self::OpaqueMicrofiber => "opaque_microfiber",
            Self::DiamondFishnet => "diamond_fishnet",
            Self::LaceTrim => "lace_trim",
        }
    }

    /// Whether this weave forms an open high-frequency lattice prone to moire aliasing.
    #[must_use]
    pub const fn is_open_lattice(self) -> bool {
        matches!(self, Self::DiamondFishnet | Self::LaceTrim)
    }

    /// Map to the closest calibrated preset in `ef-cloth-hair-sim`.
    #[must_use]
    pub const fn to_sim_preset(self) -> HosieryPreset {
        match self {
            Self::SheerNylonDenier20 => HosieryPreset::Denier15SheerSilk,
            Self::OpaqueMicrofiber => HosieryPreset::Denier80MatteTights,
            Self::DiamondFishnet => HosieryPreset::FishnetFine,
            Self::LaceTrim => HosieryPreset::LaceGarterTrim,
        }
    }

    /// Map to the underlying microstructure pattern family.
    #[must_use]
    pub const fn to_pattern_kind(self) -> PatternKind {
        match self {
            Self::SheerNylonDenier20 | Self::OpaqueMicrofiber => PatternKind::SolidWeave,
            Self::DiamondFishnet => PatternKind::FishnetDiamond,
            Self::LaceTrim => PatternKind::LaceTrim,
        }
    }

    /// Construct calibrated simulation optical parameters aligned with `denier`.
    #[must_use]
    pub fn to_optical_params(self, denier: f32) -> HosieryOpticalParams {
        let mut params = self.to_sim_preset().optical_params();
        if denier.is_finite() && denier > 0.0 {
            let scale = (denier / params.denier.max(1.0)).clamp(0.35, 3.0);
            params.denier = denier;
            if !self.is_open_lattice() {
                params.extinction_sigma = (params.extinction_sigma * scale.sqrt()).clamp(4.0, 64.0);
            }
        }
        params
    }

    /// Default validated optical pass specification for close-to-mid camera framing.
    #[must_use]
    pub const fn default_spec(self) -> HosieryPassSpec {
        match self {
            Self::SheerNylonDenier20 => HosieryPassSpec {
                weave_kind: self,
                denier: 20.0,
                anisotropic_ratio: 0.78,
                moire_filter_strength: 0.35,
                energy_conserving_fresnel: 0.08,
                skin_transmission_tint: [0.94, 0.80, 0.72],
                max_screen_coverage_px: 10.0,
            },
            Self::OpaqueMicrofiber => HosieryPassSpec {
                weave_kind: self,
                denier: 80.0,
                anisotropic_ratio: 0.25,
                moire_filter_strength: 0.25,
                energy_conserving_fresnel: 0.05,
                skin_transmission_tint: [0.85, 0.74, 0.68],
                max_screen_coverage_px: 12.0,
            },
            Self::DiamondFishnet => HosieryPassSpec {
                weave_kind: self,
                denier: 30.0,
                anisotropic_ratio: 0.62,
                moire_filter_strength: 0.45,
                energy_conserving_fresnel: 0.09,
                skin_transmission_tint: [0.96, 0.82, 0.74],
                max_screen_coverage_px: 8.0,
            },
            Self::LaceTrim => HosieryPassSpec {
                weave_kind: self,
                denier: 20.0,
                anisotropic_ratio: 0.70,
                moire_filter_strength: 0.50,
                energy_conserving_fresnel: 0.10,
                skin_transmission_tint: [0.92, 0.78, 0.72],
                max_screen_coverage_px: 6.0,
            },
        }
    }
}

/// Shading fidelity path selected for hosiery and open-lattice weaves on a platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HosieryFallbackMode {
    /// Dedicated anisotropic micro-normal pass with analytical SDF anti-aliasing.
    FullAnisotropicMicroNormal,
    /// Half-resolution filtered anisotropic sheen folded into tile-friendly PBR.
    HalfResFilteredSheen,
    /// Simplified screen-space sheen with pre-filtered analytical mean lattice density.
    SimplifiedScreenSpaceSheen,
}

/// Authoring and runtime optical specification for the stockings & fishnets pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryPassSpec {
    /// Weave or open-lattice pattern family.
    pub weave_kind: HosieryWeaveKind,
    /// Fiber linear mass density (denier), strictly within `(0.0, 200.0]`.
    pub denier: f32,
    /// Anisotropic highlight elongation ratio in `[0.0, 1.0]`.
    pub anisotropic_ratio: f32,
    /// Anti-moire band-limiting strength in `[0.0, 1.0]`.
    pub moire_filter_strength: f32,
    /// Dielectric Fresnel F0 reflectance budget in `[0.0, 0.45]`.
    pub energy_conserving_fresnel: f32,
    /// Linear RGB transmission tint applied to attenuated skin radiance behind the knit.
    pub skin_transmission_tint: [f32; 3],
    /// Expected maximum projected lattice/weave period in pixels.
    pub max_screen_coverage_px: f32,
}

/// Evaluated optical samples and conservation proof returned by [`validate_hosiery_spec`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryPassEvaluation {
    /// Validated weave family.
    pub weave_kind: HosieryWeaveKind,
    /// Target rendering platform checked.
    pub target: PlatformRenderTarget,
    /// Required anti-moire filter floor at the configured screen coverage.
    pub required_moire_floor: f32,
    /// Recommended sampler mip-bias (in EV stops) to avoid Nyquist aliasing.
    pub recommended_mip_bias_ev: f32,
    /// Maximum energy sum across specular Fresnel, anisotropic sheen, and transmitted lobe.
    pub peak_energy_sum: f32,
    /// Beer-Lambert optical sample at normal incidence (`cos_theta = 1.0`).
    pub normal_sample: HosierySample,
    /// Beer-Lambert optical sample at grazing incidence (`cos_theta = 0.25`).
    pub grazing_sample: HosierySample,
    /// Lattice coverage sample near the Nyquist threshold.
    pub lattice_sample: FishnetSample,
}

/// Platform-adapted hosiery specification describing clean degradation on mobile/browser tiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryFallbackPlan {
    /// Target platform for which the fallback was generated.
    pub target: PlatformRenderTarget,
    /// Selected hosiery shading mode.
    pub fallback_mode: HosieryFallbackMode,
    /// Effective optical specification after platform clamping and filter boosting.
    pub effective_spec: HosieryPassSpec,
    /// Anti-moire mip-bias applied to weave/lattice texture fetches.
    pub mip_bias_ev: f32,
    /// Whether the dedicated `StockingsFishnetsMicroNormal` pass runs.
    pub uses_micro_normal_pass: bool,
    /// Whether full per-pixel analytical derivative SDF AA runs.
    pub analytical_sdf_aa: bool,
    /// Human-readable rationale for the chosen fallback path.
    pub rationale: String,
}

/// Compute the required anti-moire filter floor for `weave_kind` at `max_screen_coverage_px`.
#[must_use]
pub fn required_moire_filter_floor(
    weave_kind: HosieryWeaveKind,
    max_screen_coverage_px: f32,
) -> f32 {
    let px = if max_screen_coverage_px.is_finite() {
        max_screen_coverage_px.max(0.0)
    } else {
        0.0
    };
    if weave_kind.is_open_lattice() {
        if px <= 2.0 {
            0.85
        } else if px <= NYQUIST_CRITICAL_COVERAGE_PX {
            0.65
        } else if px <= 8.0 {
            0.35
        } else {
            0.15
        }
    } else if px <= 2.0 {
        0.65
    } else if px <= NYQUIST_CRITICAL_COVERAGE_PX {
        0.45
    } else if px <= 8.0 {
        0.25
    } else {
        0.10
    }
}

/// Compute the positive texture mip-bias (EV stops) suppressing Nyquist moire aliasing.
#[must_use]
pub fn compute_anti_moire_mip_bias_ev(
    weave_kind: HosieryWeaveKind,
    max_screen_coverage_px: f32,
    hero_3d_count: usize,
) -> f32 {
    let px = if max_screen_coverage_px.is_finite() {
        max_screen_coverage_px.max(0.5)
    } else {
        0.5
    };
    let lattice_offset = if weave_kind.is_open_lattice() {
        0.45
    } else {
        0.10
    };
    let coverage_bias = if px < 16.0 {
        (16.0 / px).log2() * 0.35
    } else {
        0.0
    };
    let crowd_bias = ((hero_3d_count.saturating_sub(1)) as f32) * 0.12;
    (lattice_offset + coverage_bias + crowd_bias).clamp(0.0, MAX_ANTI_MOIRE_MIP_BIAS_EV)
}

/// Sample the underlying `ef-cloth-hair-sim` transmittance and lattice coverage kernels.
#[must_use]
pub fn evaluate_hosiery_optical_sample(
    spec: &HosieryPassSpec,
    cos_theta_v: f32,
    area_stretch: f32,
    filter_width_mm: f32,
) -> (HosierySample, FishnetSample) {
    let mut params = spec.weave_kind.to_optical_params(spec.denier);
    params.anisotropy = if spec.anisotropic_ratio.is_finite() {
        spec.anisotropic_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let transmittance = evaluate_hosiery_transmittance(cos_theta_v, area_stretch, &params);
    let lattice = evaluate_fishnet_coverage([1.2, 0.9], [1.0, 1.0], filter_width_mm, &params);
    (transmittance, lattice)
}

/// Validate physical bounds, dielectric energy conservation, and anti-moire filter floors
/// for `spec` on `target`.
pub fn validate_hosiery_spec(
    spec: &HosieryPassSpec,
    target: PlatformRenderTarget,
) -> Result<HosieryPassEvaluation, ViewportPlanError> {
    if !spec.denier.is_finite() || spec.denier <= 0.0 || spec.denier > 200.0 {
        return Err(ViewportPlanError::InvalidHosierySpec(
            "denier must be finite and within (0.0, 200.0]",
        ));
    }
    if !spec.anisotropic_ratio.is_finite() || !(0.0..=1.0).contains(&spec.anisotropic_ratio) {
        return Err(ViewportPlanError::InvalidHosierySpec(
            "anisotropic_ratio must be finite and within [0.0, 1.0]",
        ));
    }
    if !spec.moire_filter_strength.is_finite() || !(0.0..=1.0).contains(&spec.moire_filter_strength)
    {
        return Err(ViewportPlanError::InvalidHosierySpec(
            "moire_filter_strength must be finite and within [0.0, 1.0]",
        ));
    }
    if !spec.energy_conserving_fresnel.is_finite()
        || !(0.0..=MAX_DIELECTRIC_FRESNEL).contains(&spec.energy_conserving_fresnel)
    {
        return Err(ViewportPlanError::EnergyConservationViolated {
            observed: spec.energy_conserving_fresnel,
            limit: MAX_DIELECTRIC_FRESNEL,
        });
    }
    for channel in spec.skin_transmission_tint {
        if !channel.is_finite() || !(0.0..=1.0).contains(&channel) {
            return Err(ViewportPlanError::InvalidHosierySpec(
                "skin_transmission_tint channels must be finite and within [0.0, 1.0]",
            ));
        }
    }
    if !spec.max_screen_coverage_px.is_finite() || spec.max_screen_coverage_px <= 0.0 {
        return Err(ViewportPlanError::InvalidHosierySpec(
            "max_screen_coverage_px must be finite and > 0.0",
        ));
    }

    let required_floor = required_moire_filter_floor(spec.weave_kind, spec.max_screen_coverage_px);
    if spec.moire_filter_strength + 1.0e-5 < required_floor {
        return Err(ViewportPlanError::InsufficientMoireFiltering {
            weave: spec.weave_kind.label(),
            coverage_px: spec.max_screen_coverage_px,
            observed: spec.moire_filter_strength,
            required: required_floor,
        });
    }

    let (normal_sample, _) = evaluate_hosiery_optical_sample(spec, 1.0, 1.0, 0.25);
    let (grazing_sample, lattice_sample) = evaluate_hosiery_optical_sample(spec, 0.25, 1.0, 0.5);

    // Energy conservation: specular Fresnel + remaining (1 - F) weighted transmission + sheen <= 1.0.
    let tint_max = spec
        .skin_transmission_tint
        .into_iter()
        .fold(0.0_f32, f32::max);
    let fresnel = spec.energy_conserving_fresnel;
    let max_transmitted = normal_sample
        .transmittance
        .max(grazing_sample.transmittance)
        * tint_max;
    let peak_energy_sum =
        fresnel + (1.0 - fresnel) * (max_transmitted.max(grazing_sample.anisotropic_sheen));
    if !peak_energy_sum.is_finite() || peak_energy_sum > 1.0 + 1.0e-4 {
        return Err(ViewportPlanError::EnergyConservationViolated {
            observed: peak_energy_sum,
            limit: 1.0,
        });
    }
    if fresnel + grazing_sample.anisotropic_sheen > 1.0 + 1.0e-4 {
        return Err(ViewportPlanError::EnergyConservationViolated {
            observed: fresnel + grazing_sample.anisotropic_sheen,
            limit: 1.0,
        });
    }

    let recommended_mip_bias_ev =
        compute_anti_moire_mip_bias_ev(spec.weave_kind, spec.max_screen_coverage_px, 1);

    Ok(HosieryPassEvaluation {
        weave_kind: spec.weave_kind,
        target,
        required_moire_floor: required_floor,
        recommended_mip_bias_ev,
        peak_energy_sum,
        normal_sample,
        grazing_sample,
        lattice_sample,
    })
}

/// Produce a clean platform-adapted hosiery optical fallback plan without violating
/// energy conservation or anti-moire safety floors.
#[must_use]
pub fn adapt_hosiery_spec_for_target(
    spec: &HosieryPassSpec,
    target: PlatformRenderTarget,
    hero_3d_count: usize,
) -> HosieryFallbackPlan {
    let mut effective = spec.clone();
    effective.denier = if effective.denier.is_finite() {
        effective.denier.clamp(5.0, 200.0)
    } else {
        20.0
    };
    effective.anisotropic_ratio = if effective.anisotropic_ratio.is_finite() {
        effective.anisotropic_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    effective.moire_filter_strength = if effective.moire_filter_strength.is_finite() {
        effective.moire_filter_strength.clamp(0.0, 1.0)
    } else {
        1.0
    };
    for channel in &mut effective.skin_transmission_tint {
        *channel = if channel.is_finite() {
            channel.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    effective.energy_conserving_fresnel = if effective.energy_conserving_fresnel.is_finite() {
        effective
            .energy_conserving_fresnel
            .clamp(0.0, MAX_DIELECTRIC_FRESNEL)
    } else {
        0.08
    };
    effective.max_screen_coverage_px = if effective.max_screen_coverage_px.is_finite() {
        effective.max_screen_coverage_px.max(0.5)
    } else {
        4.0
    };

    let base_floor =
        required_moire_filter_floor(effective.weave_kind, effective.max_screen_coverage_px);

    let (fallback_mode, uses_micro_normal_pass, analytical_sdf_aa, extra_bias, rationale) =
        match target {
            PlatformRenderTarget::DesktopHardwareRt => {
                effective.anisotropic_ratio = effective.anisotropic_ratio.clamp(0.0, 1.0);
                effective.moire_filter_strength = effective
                    .moire_filter_strength
                    .max(base_floor)
                    .clamp(0.0, 1.0);
                (
                    HosieryFallbackMode::FullAnisotropicMicroNormal,
                    true,
                    true,
                    0.0,
                    "Desktop RT executes the dedicated anisotropic micro-normal pass with analytical SDF AA.",
                )
            }
            PlatformRenderTarget::MobileHybridRt => {
                effective.anisotropic_ratio = effective.anisotropic_ratio.clamp(0.0, 0.65);
                effective.moire_filter_strength = (effective.moire_filter_strength + 0.10)
                    .max(base_floor)
                    .clamp(0.0, 1.0);
                (
                    HosieryFallbackMode::HalfResFilteredSheen,
                    false,
                    true,
                    0.25,
                    "Mobile hybrid RT folds half-res filtered sheen into tile-friendly PBR passes.",
                )
            }
            PlatformRenderTarget::BrowserWebGpuPbr => {
                let web_floor = if effective.weave_kind.is_open_lattice() {
                    0.70_f32.max(base_floor)
                } else {
                    0.50_f32.max(base_floor)
                };
                effective.anisotropic_ratio = effective.anisotropic_ratio.clamp(0.0, 0.35);
                effective.moire_filter_strength = effective
                    .moire_filter_strength
                    .max(web_floor)
                    .clamp(0.0, 1.0);
                (
                    HosieryFallbackMode::SimplifiedScreenSpaceSheen,
                    false,
                    false,
                    0.55,
                    "Browser WebGPU PBR downgrades to simplified screen-space sheen and pre-filtered mean lattice density.",
                )
            }
        };

    let mip_bias_ev = (compute_anti_moire_mip_bias_ev(
        effective.weave_kind,
        effective.max_screen_coverage_px,
        hero_3d_count,
    ) + extra_bias)
        .clamp(0.0, MAX_ANTI_MOIRE_MIP_BIAS_EV);

    HosieryFallbackPlan {
        target,
        fallback_mode,
        effective_spec: effective,
        mip_bias_ev,
        uses_micro_normal_pass,
        analytical_sdf_aa,
        rationale: rationale.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_default_weave_specs_validate_on_desktop() {
        for weave in HosieryWeaveKind::ALL {
            let spec = weave.default_spec();
            let eval = validate_hosiery_spec(&spec, PlatformRenderTarget::DesktopHardwareRt)
                .expect("default spec should validate");
            assert_eq!(eval.weave_kind, weave);
            assert!(eval.peak_energy_sum <= 1.0 + 1.0e-4);
            assert!(eval.grazing_sample.opacity >= eval.normal_sample.opacity);
        }
    }

    #[test]
    fn energy_conservation_rejects_excessive_fresnel() {
        let mut spec = HosieryWeaveKind::SheerNylonDenier20.default_spec();
        spec.energy_conserving_fresnel = 0.72;
        let err = validate_hosiery_spec(&spec, PlatformRenderTarget::DesktopHardwareRt)
            .expect_err("excessive Fresnel must fail");
        assert!(matches!(
            err,
            ViewportPlanError::EnergyConservationViolated { .. }
        ));
    }

    #[test]
    fn invalid_non_finite_and_out_of_range_fields_rejected() {
        let mut spec = HosieryWeaveKind::DiamondFishnet.default_spec();
        spec.denier = f32::NAN;
        assert!(validate_hosiery_spec(&spec, PlatformRenderTarget::DesktopHardwareRt).is_err());

        let mut tint_spec = HosieryWeaveKind::OpaqueMicrofiber.default_spec();
        tint_spec.skin_transmission_tint = [1.2, 0.8, 0.7];
        assert!(
            validate_hosiery_spec(&tint_spec, PlatformRenderTarget::DesktopHardwareRt).is_err()
        );
    }

    #[test]
    fn anti_moire_floor_rejects_weak_filtering_for_distant_lattices() {
        for weave in [HosieryWeaveKind::DiamondFishnet, HosieryWeaveKind::LaceTrim] {
            let mut spec = weave.default_spec();
            spec.max_screen_coverage_px = 1.8;
            spec.moire_filter_strength = 0.40;
            let err = validate_hosiery_spec(&spec, PlatformRenderTarget::DesktopHardwareRt)
                .expect_err("distant open lattice must require strong anti-moire floor");
            assert!(matches!(
                err,
                ViewportPlanError::InsufficientMoireFiltering { .. }
            ));
        }
    }

    #[test]
    fn anti_moire_floor_is_monotonic_with_camera_distance() {
        for weave in HosieryWeaveKind::ALL {
            let f_very_far = required_moire_filter_floor(weave, 1.5);
            let f_far = required_moire_filter_floor(weave, 3.5);
            let f_mid = required_moire_filter_floor(weave, 6.5);
            let f_close = required_moire_filter_floor(weave, 14.0);
            assert!(f_very_far >= f_far);
            assert!(f_far >= f_mid);
            assert!(f_mid >= f_close);
        }
    }

    #[test]
    fn webgpu_fallback_clamps_anisotropy_and_disables_micro_normal_pass() {
        let spec = HosieryWeaveKind::DiamondFishnet.default_spec();
        let fallback =
            adapt_hosiery_spec_for_target(&spec, PlatformRenderTarget::BrowserWebGpuPbr, 1);
        assert_eq!(
            fallback.fallback_mode,
            HosieryFallbackMode::SimplifiedScreenSpaceSheen
        );
        assert!(!fallback.uses_micro_normal_pass);
        assert!(!fallback.analytical_sdf_aa);
        assert!(fallback.effective_spec.anisotropic_ratio <= 0.35);
        assert!(fallback.effective_spec.moire_filter_strength >= 0.70);
        assert!(
            validate_hosiery_spec(
                &fallback.effective_spec,
                PlatformRenderTarget::BrowserWebGpuPbr
            )
            .is_ok()
        );
    }

    #[test]
    fn mobile_fallback_selects_half_res_filtered_sheen() {
        let spec = HosieryWeaveKind::LaceTrim.default_spec();
        let fallback =
            adapt_hosiery_spec_for_target(&spec, PlatformRenderTarget::MobileHybridRt, 2);
        assert_eq!(
            fallback.fallback_mode,
            HosieryFallbackMode::HalfResFilteredSheen
        );
        assert!(!fallback.uses_micro_normal_pass);
        assert!(fallback.analytical_sdf_aa);
        assert!(fallback.effective_spec.anisotropic_ratio <= 0.65);
        assert!(fallback.effective_spec.moire_filter_strength >= spec.moire_filter_strength);
    }

    #[test]
    fn optical_sample_converges_cleanly_at_large_filter_widths() {
        let spec = HosieryWeaveKind::DiamondFishnet.default_spec();
        let (h_near, f_near) = evaluate_hosiery_optical_sample(&spec, 0.8, 1.0, 0.25);
        let (h_far, f_far) = evaluate_hosiery_optical_sample(&spec, 0.8, 1.0, 20.0);
        assert!((0.0..=1.0).contains(&h_near.transmittance));
        assert!((0.0..=1.0).contains(&h_far.transmittance));
        assert!((0.0..=1.0).contains(&f_near.coverage));
        assert!((0.0..=1.0).contains(&f_far.coverage));
        // Far above Nyquist, lattice knot bulge attenuates cleanly toward zero.
        assert!(f_far.knot_bulge_normal_offset <= f_near.knot_bulge_normal_offset);
        assert_eq!(f_far.knot_bulge_normal_offset, 0.0);
    }
}
