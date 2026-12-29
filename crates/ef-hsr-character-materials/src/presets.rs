//! Calibrated material, rigging, skindentation, jiggle, and abyssal-void
//! presets for the 15 HoYoverse benchmark characters.

use avian_fluid_sim::WetClothConfig;
use bevy_wesl_hosiery::{
    AbyssalVoidParams, HosieryOpticalProfile, HosieryPatternKind, SkindentationParams,
};
use ef_hoyo_model_catalog::{GameId, normalize_viewer_slug};
use serde::{Deserialize, Serialize};

use crate::HsrMaterialError;

/// Canonical identifier for each calibrated HoYoverse benchmark character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BenchmarkCharacterId {
    Kafka,
    Firefly,
    Herta,
    TheHerta,
    Bronya,
    BlackSwan,
    Aglaea,
    Phainon,
    Escoffier,
    Sandrone,
    Anastasya,
    Skirk,
    Yixuan,
    KafkaZzz,
    Remielle,
}

impl BenchmarkCharacterId {
    /// Exhaustive list of all 15 benchmark characters.
    pub const ALL: [Self; 15] = [
        Self::Kafka,
        Self::Firefly,
        Self::Herta,
        Self::TheHerta,
        Self::Bronya,
        Self::BlackSwan,
        Self::Aglaea,
        Self::Phainon,
        Self::Escoffier,
        Self::Sandrone,
        Self::Anastasya,
        Self::Skirk,
        Self::Yixuan,
        Self::KafkaZzz,
        Self::Remielle,
    ];
}

/// Non-hosiery contrast surface (velvet, matte leather, porcelain, armor plate, veil).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialContrastLayer {
    pub label: String,
    pub base_color_linear: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub sheen_weight: f32,
    pub description: String,
}

/// Secondary hosiery or sheer-mesh zone (lace cuffs, over-layers, tulle sleeves).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryCalibrationZone {
    pub zone_name: String,
    pub profile: HosieryOpticalProfile,
    pub skindentation: Option<SkindentationParams>,
    pub compression_area_stretch: Option<f32>,
    pub notes: String,
}

/// Accent trim style attached to a garter-strap loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GarterAccentKind {
    PlainClasp,
    SatinBow,
    AnkleRibbonTie,
    SatinBowAndAnkleRibbon,
    TacticalBuckle,
    HighStiffnessHarness,
}

/// Parametric specification for a thigh/waist garter-strap loop rig.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarterRigPreset {
    pub label: String,
    /// Normalized axial coordinate along the thigh capsule (`0.0` hip -> `1.0` knee).
    pub axial_t: f32,
    /// Strap half-width in meters.
    pub half_width_m: f32,
    /// Clasp tension force in Newtons.
    pub clasp_tension_n: f32,
    /// Sinusoidal axial pitch amplitude for diagonal garter wrap (normalized capsule units).
    pub diagonal_pitch_amplitude: f32,
    /// Reference limb capsule radius in meters.
    pub thigh_radius_m: f32,
    /// Skin compliance factor controlling maximum trough depth (meters).
    pub skin_compliance_m: f32,
    /// Volume-preserving Poisson bulge multiplier (`1.0` preserves exact displaced area).
    pub bulge_ratio: f32,
    /// Number of evenly spaced clasp anchor cloth vertices.
    pub clasp_anchor_count: usize,
    /// Outward radial bridge offset (meters) where the strap spans tautly over concave hip creases.
    pub taut_bridge_concave_gap_m: f32,
    /// Decorative/structural hardware accent kind.
    pub accent: GarterAccentKind,
}

/// Parametric specification for an energy-decaying 120 Hz secondary-motion jiggle chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JigglePreset {
    pub label: String,
    pub node_count: usize,
    pub step_offset: [f32; 3],
    pub node_mass_kg: f32,
    pub linear_stiffness: f32,
    pub linear_damping: f32,
    pub angular_stiffness: f32,
    pub angular_damping: f32,
}

/// Complete game-side calibration preset for a single HoYoverse benchmark character.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterMaterialPreset {
    pub id: BenchmarkCharacterId,
    pub display_name: String,
    pub game: GameId,
    pub viewer_slug: String,
    pub alt_slugs: Vec<String>,
    /// Target denier calibration band (`[min_d, max_d]`), if legwear is present.
    pub denier_range: Option<[f32; 2]>,
    pub primary_hosiery: Option<HosieryOpticalProfile>,
    pub secondary_hosiery_layers: Vec<HosieryCalibrationZone>,
    pub skindentation: Option<SkindentationParams>,
    /// Inner-knee / bent-joint area stretch ratio (`< 1.0`) driving compression bunching.
    pub compression_bunching_stretch: Option<f32>,
    pub garter_rigs: Vec<GarterRigPreset>,
    pub jiggle_presets: Vec<JigglePreset>,
    pub abyssal_void: Option<AbyssalVoidParams>,
    pub wet_cloth: WetClothConfig,
    pub contrast_layers: Vec<MaterialContrastLayer>,
    pub notes: String,
}

impl CharacterMaterialPreset {
    /// Returns `true` when `query` matches this preset's slug or relaxed alias.
    #[must_use]
    pub fn matches_slug(&self, query: &str) -> bool {
        let needle = normalize_viewer_slug(query);
        if needle.is_empty() {
            return false;
        }
        if self.viewer_slug == needle || self.alt_slugs.iter().any(|s| s == &needle) {
            return true;
        }
        self.viewer_slug.contains(&needle)
            || needle.contains(&self.viewer_slug)
            || self.alt_slugs.iter().any(|s| s.contains(&needle))
    }

    /// Validates all nested optical, skindentation, abyssal, and wet-cloth parameters.
    pub fn validate(&self) -> Result<(), HsrMaterialError> {
        if let Some(ref profile) = self.primary_hosiery {
            profile
                .validate()
                .map_err(|source| HsrMaterialError::MaterialParam {
                    preset: format!("{}:primary_hosiery", self.viewer_slug),
                    source,
                })?;
        }
        for zone in &self.secondary_hosiery_layers {
            zone.profile
                .validate()
                .map_err(|source| HsrMaterialError::MaterialParam {
                    preset: format!("{}:{}", self.viewer_slug, zone.zone_name),
                    source,
                })?;
            if let Some(ref skin) = zone.skindentation {
                skin.validate()
                    .map_err(|source| HsrMaterialError::MaterialParam {
                        preset: format!("{}:{}:skindent", self.viewer_slug, zone.zone_name),
                        source,
                    })?;
            }
            if let Some(stretch) = zone.compression_area_stretch
                && (!stretch.is_finite() || stretch <= 0.0)
            {
                return Err(HsrMaterialError::InvalidPresetParam {
                    preset: format!("{}:{}", self.viewer_slug, zone.zone_name),
                    reason: "compression_area_stretch must be finite and > 0.0",
                });
            }
        }
        if let Some(ref skin) = self.skindentation {
            skin.validate()
                .map_err(|source| HsrMaterialError::MaterialParam {
                    preset: format!("{}:skindentation", self.viewer_slug),
                    source,
                })?;
        }
        if let Some(ref abyssal) = self.abyssal_void {
            abyssal
                .validate()
                .map_err(|source| HsrMaterialError::MaterialParam {
                    preset: format!("{}:abyssal_void", self.viewer_slug),
                    source,
                })?;
        }
        self.wet_cloth
            .validate()
            .map_err(|source| HsrMaterialError::Fluid {
                preset: self.viewer_slug.clone(),
                source,
            })?;
        if let Some([min_d, max_d]) = self.denier_range
            && (!min_d.is_finite() || !max_d.is_finite() || min_d < 0.0 || min_d > max_d)
        {
            return Err(HsrMaterialError::InvalidPresetParam {
                preset: self.viewer_slug.clone(),
                reason: "denier_range must be finite with 0.0 <= min <= max",
            });
        }
        if let Some(stretch) = self.compression_bunching_stretch
            && (!stretch.is_finite() || stretch <= 0.0)
        {
            return Err(HsrMaterialError::InvalidPresetParam {
                preset: self.viewer_slug.clone(),
                reason: "compression_bunching_stretch must be finite and > 0.0",
            });
        }
        for rig in &self.garter_rigs {
            if !rig.axial_t.is_finite()
                || !(0.0..=1.0).contains(&rig.axial_t)
                || !rig.half_width_m.is_finite()
                || rig.half_width_m <= 0.0
                || !rig.clasp_tension_n.is_finite()
                || rig.clasp_tension_n < 0.0
                || !rig.diagonal_pitch_amplitude.is_finite()
                || !rig.thigh_radius_m.is_finite()
                || rig.thigh_radius_m <= 0.0
                || !rig.skin_compliance_m.is_finite()
                || rig.skin_compliance_m < 0.0
                || !rig.bulge_ratio.is_finite()
                || rig.bulge_ratio < 0.0
                || !rig.taut_bridge_concave_gap_m.is_finite()
                || rig.taut_bridge_concave_gap_m < 0.0
            {
                return Err(HsrMaterialError::InvalidPresetParam {
                    preset: format!("{}:{}", self.viewer_slug, rig.label),
                    reason: "garter rig contains non-finite or out-of-range float value",
                });
            }
        }
        for jiggle in &self.jiggle_presets {
            if jiggle.node_count == 0
                || jiggle.node_count > 64
                || !jiggle.node_mass_kg.is_finite()
                || jiggle.node_mass_kg <= 0.0
                || !jiggle.linear_stiffness.is_finite()
                || jiggle.linear_stiffness < 0.0
                || !jiggle.linear_damping.is_finite()
                || jiggle.linear_damping < 0.0
                || !jiggle.angular_stiffness.is_finite()
                || jiggle.angular_stiffness < 0.0
                || !jiggle.angular_damping.is_finite()
                || jiggle.angular_damping < 0.0
                || !jiggle.step_offset.iter().all(|v| v.is_finite())
            {
                return Err(HsrMaterialError::InvalidPresetParam {
                    preset: format!("{}:{}", self.viewer_slug, jiggle.label),
                    reason: "jiggle preset contains non-finite or negative value",
                });
            }
        }
        validate_contrast_layers(&self.viewer_slug, &self.contrast_layers)?;
        Ok(())
    }
}

fn validate_contrast_layers(
    preset_slug: &str,
    layers: &[MaterialContrastLayer],
) -> Result<(), HsrMaterialError> {
    for layer in layers {
        if !layer
            .base_color_linear
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
            || !layer.metallic.is_finite()
            || !(0.0..=1.0).contains(&layer.metallic)
            || !layer.roughness.is_finite()
            || !(0.0..=1.0).contains(&layer.roughness)
            || !layer.sheen_weight.is_finite()
            || !(0.0..=1.0).contains(&layer.sheen_weight)
        {
            return Err(HsrMaterialError::InvalidPresetParam {
                preset: format!("{preset_slug}:{}", layer.label),
                reason: "contrast layer contains non-finite or out-of-range value outside [0.0, 1.0]",
            });
        }
    }
    Ok(())
}

/// Returns all 15 calibrated HoYoverse benchmark presets in canonical order.
#[must_use]
pub fn all_presets() -> Vec<CharacterMaterialPreset> {
    BenchmarkCharacterId::ALL
        .into_iter()
        .map(preset_for)
        .collect()
}

/// Looks up a calibrated preset by exact or relaxed viewer slug.
#[must_use]
pub fn find_preset_by_slug(query: &str) -> Option<CharacterMaterialPreset> {
    let needle = normalize_viewer_slug(query);
    if needle.is_empty() {
        return None;
    }
    let all = all_presets();
    if let Some(exact) = all
        .iter()
        .find(|p| p.viewer_slug == needle || p.alt_slugs.iter().any(|s| s == &needle))
    {
        return Some(exact.clone());
    }
    all.into_iter().find(|p| p.matches_slug(&needle))
}

/// Returns the calibrated material/rigging preset for `id`.
#[must_use]
pub fn preset_for(id: BenchmarkCharacterId) -> CharacterMaterialPreset {
    match id {
        BenchmarkCharacterId::Kafka => kafka_preset(),
        BenchmarkCharacterId::Firefly => firefly_preset(),
        BenchmarkCharacterId::Herta => herta_preset(),
        BenchmarkCharacterId::TheHerta => the_herta_preset(),
        BenchmarkCharacterId::Bronya => bronya_preset(),
        BenchmarkCharacterId::BlackSwan => black_swan_preset(),
        BenchmarkCharacterId::Aglaea => aglaea_preset(),
        BenchmarkCharacterId::Phainon => phainon_preset(),
        BenchmarkCharacterId::Escoffier => escoffier_preset(),
        BenchmarkCharacterId::Sandrone => sandrone_preset(),
        BenchmarkCharacterId::Anastasya => anastasya_preset(),
        BenchmarkCharacterId::Skirk => skirk_preset(),
        BenchmarkCharacterId::Yixuan => yixuan_preset(),
        BenchmarkCharacterId::KafkaZzz => kafka_zzz_preset(),
        BenchmarkCharacterId::Remielle => remielle_preset(),
    }
}

fn default_wet_cloth() -> WetClothConfig {
    WetClothConfig::default()
}

fn kafka_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Kafka,
        display_name: "Kafka".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "kafka".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 20.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 17.5,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.065, 0.042, 0.082],
            skin_color: [0.89, 0.71, 0.63],
            silk_sheen_strength: 0.50,
            velvet_sheen_strength: 0.22,
            anisotropy: 0.80,
            iridescence_tint: [0.78, 0.64, 0.96],
            iridescence_strength: 0.24,
            sss_blood_tint: [0.95, 0.34, 0.30],
            seam_width_mm: 0.55,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: Vec::new(),
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.36,
            strap_half_width: 0.055,
            contact_pressure: 0.72,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0055,
        }),
        compression_bunching_stretch: Some(0.82),
        garter_rigs: vec![
            GarterRigPreset {
                label: "kafka_left_diagonal_garter".to_owned(),
                axial_t: 0.34,
                half_width_m: 0.011,
                clasp_tension_n: 8.8,
                diagonal_pitch_amplitude: 0.08,
                thigh_radius_m: 0.082,
                skin_compliance_m: 0.0036,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.012,
                accent: GarterAccentKind::PlainClasp,
            },
            GarterRigPreset {
                label: "kafka_right_diagonal_garter".to_owned(),
                axial_t: 0.38,
                half_width_m: 0.011,
                clasp_tension_n: 9.2,
                diagonal_pitch_amplitude: -0.07,
                thigh_radius_m: 0.082,
                skin_compliance_m: 0.0036,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.012,
                accent: GarterAccentKind::PlainClasp,
            },
        ],
        jiggle_presets: vec![JigglePreset {
            label: "kafka_bust_soft".to_owned(),
            node_count: 2,
            step_offset: [0.0, -0.025, 0.018],
            node_mass_kg: 0.18,
            linear_stiffness: 165.0,
            linear_damping: 3.4,
            angular_stiffness: 110.0,
            angular_damping: 2.3,
        }],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![
            MaterialContrastLayer {
                label: "kafka_burgundy_coat_drape".to_owned(),
                base_color_linear: [0.16, 0.04, 0.08],
                metallic: 0.0,
                roughness: 0.62,
                sheen_weight: 0.35,
                description: "Structured coat velvet framing sheer violet-black silk.".to_owned(),
            },
            MaterialContrastLayer {
                label: "kafka_matte_faux_leather_shorts".to_owned(),
                base_color_linear: [0.045, 0.042, 0.050],
                metallic: 0.03,
                roughness: 0.56,
                sheen_weight: 0.10,
                description: "Matte faux-leather shorts contrasting dark sheer tights.".to_owned(),
            },
            MaterialContrastLayer {
                label: "kafka_glossy_crimson_pvc_straps".to_owned(),
                base_color_linear: [0.42, 0.035, 0.065],
                metallic: 0.06,
                roughness: 0.14,
                sheen_weight: 0.08,
                description: "Glossy clearcoat crimson PVC/vinyl thigh straps over sheer nylon.".to_owned(),
            },
            MaterialContrastLayer {
                label: "kafka_faceted_rose_gold_studs".to_owned(),
                base_color_linear: [0.92, 0.64, 0.54],
                metallic: 0.96,
                roughness: 0.18,
                sheen_weight: 0.0,
                description: "Faceted metallic rose-gold studs anchored along thigh strap clasps.".to_owned(),
            },
        ],
        notes: "15-20D smoky black/violet sheer silk with multi-layer faux-leather shorts, glossy crimson PVC straps, rose-gold studs, and taut-bridge diagonal garter straps.".to_owned(),
    }
}

fn firefly_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Firefly,
        display_name: "Firefly".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "firefly".to_owned(),
        alt_slugs: vec!["fireflyafterflare".to_owned()],
        denier_range: Some([20.0, 30.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 25.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.09, 0.095, 0.11],
            skin_color: [0.90, 0.72, 0.64],
            silk_sheen_strength: 0.36,
            velvet_sheen_strength: 0.32,
            anisotropy: 0.62,
            iridescence_tint: [0.70, 0.90, 0.94],
            iridescence_strength: 0.14,
            sss_blood_tint: [0.94, 0.38, 0.34],
            seam_width_mm: 0.85,
            pattern_kind: HosieryPatternKind::SolidSheer,
            stretch_uv: [1.05, 1.02],
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: Vec::new(),
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.42,
            strap_half_width: 0.045,
            contact_pressure: 0.42,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0032,
        }),
        compression_bunching_stretch: Some(0.86),
        garter_rigs: Vec::new(),
        jiggle_presets: vec![JigglePreset {
            label: "firefly_ribbon_tail".to_owned(),
            node_count: 3,
            step_offset: [0.0, -0.055, -0.025],
            node_mass_kg: 0.04,
            linear_stiffness: 140.0,
            linear_damping: 3.1,
            angular_stiffness: 95.0,
            angular_damping: 2.0,
        }],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "firefly_tech_seam_accent".to_owned(),
            base_color_linear: [0.18, 0.24, 0.28],
            metallic: 0.15,
            roughness: 0.48,
            sheen_weight: 0.20,
            description: "UV-strain tech-line seam mask over dark charcoal matte-silk knit."
                .to_owned(),
        }],
        notes: "20-30D smooth matte-silk dark charcoal with UV-strain tech-line seam mask."
            .to_owned(),
    }
}

fn herta_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Herta,
        display_name: "Herta".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "herta".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([10.0, 20.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 12.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.08, 0.06, 0.12],
            skin_color: [0.92, 0.78, 0.72],
            silk_sheen_strength: 0.46,
            velvet_sheen_strength: 0.20,
            anisotropy: 0.74,
            iridescence_tint: [0.85, 0.78, 1.0],
            iridescence_strength: 0.22,
            lattice_pitch_mm: 6.2,
            cord_radius_mm: 0.48,
            lace_scallop_freq: 4.0,
            seam_width_mm: 0.42,
            pattern_kind: HosieryPatternKind::ScallopedLace,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: vec![HosieryCalibrationZone {
            zone_name: "herta_star_lace_accent".to_owned(),
            profile: HosieryOpticalProfile {
                denier: 18.0,
                pattern_kind: HosieryPatternKind::DiamondFishnet,
                lattice_pitch_mm: 5.0,
                cord_radius_mm: 0.42,
                fabric_color: [0.16, 0.12, 0.24],
                ..HosieryOpticalProfile::sheer_15d()
            },
            skindentation: None,
            compression_area_stretch: None,
            notes: "Fine vertical seam density with star/lace cuff accents.".to_owned(),
        }],
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.30,
            strap_half_width: 0.04,
            contact_pressure: 0.35,
            bulge_ratio: 0.92,
            displace_scale_m: 0.0025,
        }),
        compression_bunching_stretch: Some(0.88),
        garter_rigs: Vec::new(),
        jiggle_presets: vec![JigglePreset {
            label: "herta_doll_skirt_ribbon".to_owned(),
            node_count: 3,
            step_offset: [0.0, -0.05, -0.015],
            node_mass_kg: 0.035,
            linear_stiffness: 195.0,
            linear_damping: 3.8,
            angular_stiffness: 130.0,
            angular_damping: 2.8,
        }],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "herta_balljoint_porcelain".to_owned(),
            base_color_linear: [0.88, 0.78, 0.74],
            metallic: 0.0,
            roughness: 0.32,
            sheen_weight: 0.08,
            description: "Doll-joint porcelain sheen contrasting ultra-sheer patterned tights."
                .to_owned(),
        }],
        notes: "10-20D patterned doll tights with vertical seam density and star/lace accents."
            .to_owned(),
    }
}

fn the_herta_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::TheHerta,
        display_name: "The Herta".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "theherta".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 20.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 18.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.07, 0.045, 0.11],
            skin_color: [0.91, 0.76, 0.70],
            silk_sheen_strength: 0.50,
            velvet_sheen_strength: 0.24,
            anisotropy: 0.76,
            iridescence_tint: [0.82, 0.74, 1.0],
            iridescence_strength: 0.26,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: vec![HosieryCalibrationZone {
            zone_name: "the_herta_cosmic_lace_cuff".to_owned(),
            profile: HosieryOpticalProfile {
                denier: 35.0,
                pattern_kind: HosieryPatternKind::ScallopedLace,
                lattice_pitch_mm: 7.4,
                cord_radius_mm: 0.58,
                lace_scallop_freq: 3.8,
                fabric_color: [0.10, 0.06, 0.18],
                iridescence_tint: [0.88, 0.80, 1.0],
                iridescence_strength: 0.30,
                ..HosieryOpticalProfile::scalloped_lace()
            },
            skindentation: Some(SkindentationParams {
                strap_center_v: 0.22,
                strap_half_width: 0.055,
                contact_pressure: 0.52,
                bulge_ratio: 1.0,
                displace_scale_m: 0.0040,
            }),
            compression_area_stretch: None,
            notes: "Ornate floral/cosmic scalloped lace cuff transitioning into 18D sheer knit."
                .to_owned(),
        }],
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.22,
            strap_half_width: 0.055,
            contact_pressure: 0.52,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0040,
        }),
        compression_bunching_stretch: Some(0.84),
        garter_rigs: vec![GarterRigPreset {
            label: "the_herta_cuff_band".to_owned(),
            axial_t: 0.28,
            half_width_m: 0.012,
            clasp_tension_n: 6.4,
            diagonal_pitch_amplitude: 0.0,
            thigh_radius_m: 0.080,
            skin_compliance_m: 0.0032,
            bulge_ratio: 1.0,
            clasp_anchor_count: 4,
            taut_bridge_concave_gap_m: 0.0,
            accent: GarterAccentKind::SatinBow,
        }],
        jiggle_presets: vec![JigglePreset {
            label: "the_herta_hat_ribbon".to_owned(),
            node_count: 4,
            step_offset: [0.0, -0.06, -0.02],
            node_mass_kg: 0.045,
            linear_stiffness: 150.0,
            linear_damping: 3.0,
            angular_stiffness: 100.0,
            angular_damping: 2.2,
        }],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "the_herta_velvet_cape".to_owned(),
            base_color_linear: [0.08, 0.04, 0.14],
            metallic: 0.0,
            roughness: 0.78,
            sheen_weight: 0.48,
            description: "Matte cosmic velvet cape framing ornate scalloped lace tights."
                .to_owned(),
        }],
        notes: "15-20D sheer patterned tights with ornate floral/cosmic scalloped lace cuff."
            .to_owned(),
    }
}

fn bronya_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Bronya,
        display_name: "Bronya".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "bronya".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([60.0, 80.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 70.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.065, 0.072, 0.095],
            skin_color: [0.90, 0.74, 0.67],
            silk_sheen_strength: 0.20,
            velvet_sheen_strength: 0.52,
            anisotropy: 0.35,
            iridescence_tint: [0.76, 0.84, 0.96],
            iridescence_strength: 0.08,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::matte_80d()
        }),
        secondary_hosiery_layers: Vec::new(),
        skindentation: None,
        compression_bunching_stretch: Some(0.90),
        garter_rigs: Vec::new(),
        jiggle_presets: vec![JigglePreset {
            label: "bronya_drill_hair".to_owned(),
            node_count: 4,
            step_offset: [0.0, -0.065, 0.01],
            node_mass_kg: 0.06,
            linear_stiffness: 175.0,
            linear_damping: 3.6,
            angular_stiffness: 115.0,
            angular_damping: 2.4,
        }],
        abyssal_void: None,
        wet_cloth: WetClothConfig {
            snow_melt_rate: 1.45,
            drainage_rate: 0.20,
            evaporation_rate: 0.025,
            darkening_strength: 0.46,
            ..WetClothConfig::default()
        },
        contrast_layers: vec![MaterialContrastLayer {
            label: "bronya_belobog_wool_uniform".to_owned(),
            base_color_linear: [0.10, 0.12, 0.20],
            metallic: 0.0,
            roughness: 0.84,
            sheen_weight: 0.32,
            description: "Heavy cold-weather Belobog wool paired with cool broad velvet tights."
                .to_owned(),
        }],
        notes: "60-80D opaque cold-weather Belobog matte microfiber with cool broad velvet sheen."
            .to_owned(),
    }
}

fn black_swan_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::BlackSwan,
        display_name: "Black Swan".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "blackswan".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 20.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 16.0,
            extinction_sigma: 2.1,
            rest_thickness_mm: 0.44,
            fabric_color: [0.11, 0.055, 0.18],
            skin_color: [0.90, 0.73, 0.66],
            silk_sheen_strength: 0.44,
            velvet_sheen_strength: 0.38,
            anisotropy: 0.68,
            iridescence_tint: [0.76, 0.56, 0.98],
            iridescence_strength: 0.32,
            lattice_pitch_mm: 5.5,
            cord_radius_mm: 0.50,
            pattern_kind: HosieryPatternKind::HexFishnet,
            ..HosieryOpticalProfile::hex_fishnet()
        }),
        secondary_hosiery_layers: vec![HosieryCalibrationZone {
            zone_name: "black_swan_veil_skirt_drape".to_owned(),
            profile: HosieryOpticalProfile {
                denier: 15.0,
                fabric_color: [0.14, 0.06, 0.24],
                velvet_sheen_strength: 0.42,
                pattern_kind: HosieryPatternKind::SolidSheer,
                ..HosieryOpticalProfile::sheer_tulle_sleeve()
            },
            skindentation: None,
            compression_area_stretch: None,
            notes: "Translucent veil skirt drape reusing sheer mesh optics.".to_owned(),
        }],
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.35,
            strap_half_width: 0.05,
            contact_pressure: 0.48,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0038,
        }),
        compression_bunching_stretch: Some(0.84),
        garter_rigs: Vec::new(),
        jiggle_presets: vec![
            JigglePreset {
                label: "black_swan_bust_soft".to_owned(),
                node_count: 2,
                step_offset: [0.0, -0.025, 0.018],
                node_mass_kg: 0.17,
                linear_stiffness: 160.0,
                linear_damping: 3.3,
                angular_stiffness: 105.0,
                angular_damping: 2.2,
            },
            JigglePreset {
                label: "black_swan_veil_panel".to_owned(),
                node_count: 4,
                step_offset: [0.0, -0.08, -0.02],
                node_mass_kg: 0.03,
                linear_stiffness: 110.0,
                linear_damping: 2.6,
                angular_stiffness: 80.0,
                angular_damping: 1.9,
            },
        ],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "black_swan_head_veil".to_owned(),
            base_color_linear: [0.16, 0.07, 0.28],
            metallic: 0.0,
            roughness: 0.56,
            sheen_weight: 0.52,
            description: "Velvet-violet translucent veil drape.".to_owned(),
        }],
        notes: "15-20D velvet-violet translucent hex mesh paired with flowing veil skirt drape."
            .to_owned(),
    }
}

fn aglaea_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Aglaea,
        display_name: "Aglaea".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "aglaea".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([12.0, 18.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 15.0,
            extinction_sigma: 1.8,
            rest_thickness_mm: 0.40,
            fabric_color: [0.84, 0.72, 0.48],
            skin_color: [0.91, 0.73, 0.63],
            silk_sheen_strength: 0.64,
            velvet_sheen_strength: 0.22,
            anisotropy: 0.86,
            iridescence_tint: [1.0, 0.86, 0.56],
            iridescence_strength: 0.34,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: vec![HosieryCalibrationZone {
            zone_name: "aglaea_gilded_diaphanous_drape".to_owned(),
            profile: HosieryOpticalProfile {
                denier: 16.0,
                fabric_color: [0.92, 0.78, 0.50],
                silk_sheen_strength: 0.68,
                iridescence_tint: [1.0, 0.88, 0.58],
                iridescence_strength: 0.36,
                ..HosieryOpticalProfile::sheer_tulle_sleeve()
            },
            skindentation: None,
            compression_area_stretch: None,
            notes: "Diaphanous warm-gold silk drape reusing sheer-mesh anisotropy.".to_owned(),
        }],
        skindentation: None,
        compression_bunching_stretch: Some(0.88),
        garter_rigs: Vec::new(),
        jiggle_presets: vec![
            JigglePreset {
                label: "aglaea_gold_ribbon_left".to_owned(),
                node_count: 5,
                step_offset: [-0.01, -0.07, -0.02],
                node_mass_kg: 0.032,
                linear_stiffness: 120.0,
                linear_damping: 2.8,
                angular_stiffness: 85.0,
                angular_damping: 2.0,
            },
            JigglePreset {
                label: "aglaea_gold_ribbon_right".to_owned(),
                node_count: 5,
                step_offset: [0.01, -0.07, -0.02],
                node_mass_kg: 0.032,
                linear_stiffness: 120.0,
                linear_damping: 2.8,
                angular_stiffness: 85.0,
                angular_damping: 2.0,
            },
            JigglePreset {
                label: "aglaea_hair_chain".to_owned(),
                node_count: 4,
                step_offset: [0.0, -0.06, -0.015],
                node_mass_kg: 0.045,
                linear_stiffness: 155.0,
                linear_damping: 3.4,
                angular_stiffness: 100.0,
                angular_damping: 2.2,
            },
        ],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "aglaea_spun_gold_brocade".to_owned(),
            base_color_linear: [0.82, 0.62, 0.24],
            metallic: 0.85,
            roughness: 0.28,
            sheen_weight: 0.30,
            description: "Metallic gilded accents contrasting warm-gold anisotropic silk drape."
                .to_owned(),
        }],
        notes:
            "Gilded diaphanous drape with warm gold anisotropic sheen and multi-chain hair/ribbons."
                .to_owned(),
    }
}

fn phainon_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Phainon,
        display_name: "Phainon".to_owned(),
        game: GameId::Hsr,
        viewer_slug: "phainon".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: None,
        primary_hosiery: None,
        secondary_hosiery_layers: Vec::new(),
        skindentation: None,
        compression_bunching_stretch: None,
        garter_rigs: vec![GarterRigPreset {
            label: "phainon_armor_harness_anchor".to_owned(),
            axial_t: 0.25,
            half_width_m: 0.018,
            clasp_tension_n: 14.5,
            diagonal_pitch_amplitude: 0.05,
            thigh_radius_m: 0.095,
            skin_compliance_m: 0.0012,
            bulge_ratio: 0.4,
            clasp_anchor_count: 6,
            taut_bridge_concave_gap_m: 0.0,
            accent: GarterAccentKind::HighStiffnessHarness,
        }],
        jiggle_presets: vec![JigglePreset {
            label: "phainon_heavy_cape".to_owned(),
            node_count: 4,
            step_offset: [0.0, -0.10, -0.04],
            node_mass_kg: 0.26,
            linear_stiffness: 240.0,
            linear_damping: 5.2,
            angular_stiffness: 180.0,
            angular_damping: 3.8,
        }],
        abyssal_void: None,
        wet_cloth: WetClothConfig {
            absorption_rate: 2.6,
            max_water_mass_per_vertex: 0.06,
            drag_coefficient: 1.15,
            ..WetClothConfig::default()
        },
        contrast_layers: vec![
            MaterialContrastLayer {
                label: "phainon_pauldrons_armor".to_owned(),
                base_color_linear: [0.76, 0.78, 0.84],
                metallic: 0.92,
                roughness: 0.22,
                sheen_weight: 0.0,
                description: "Rigid structured plate armor contrasting heavy matte cape cloth."
                    .to_owned(),
            },
            MaterialContrastLayer {
                label: "phainon_heavy_cape_wool".to_owned(),
                base_color_linear: [0.08, 0.11, 0.20],
                metallic: 0.0,
                roughness: 0.88,
                sheen_weight: 0.36,
                description: "Heavy high-inertia cape cloth anchored to stiff harness clasps."
                    .to_owned(),
            },
        ],
        notes:
            "Structured armor-plate + heavy cape cloth contrast with high-stiffness strap anchors."
                .to_owned(),
    }
}

fn escoffier_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Escoffier,
        display_name: "Escoffier".to_owned(),
        game: GameId::Genshin,
        viewer_slug: "escoffier".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 22.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 17.5,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.065, 0.058, 0.072],
            skin_color: [0.91, 0.73, 0.65],
            silk_sheen_strength: 0.50,
            velvet_sheen_strength: 0.24,
            anisotropy: 0.78,
            iridescence_tint: [0.84, 0.88, 1.0],
            iridescence_strength: 0.20,
            sss_blood_tint: [0.96, 0.34, 0.29],
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: vec![HosieryCalibrationZone {
            zone_name: "escoffier_thigh_high_lace_cuff".to_owned(),
            profile: HosieryOpticalProfile {
                denier: 38.0,
                pattern_kind: HosieryPatternKind::ScallopedLace,
                lattice_pitch_mm: 7.2,
                cord_radius_mm: 0.56,
                lace_scallop_freq: 3.4,
                fabric_color: [0.08, 0.07, 0.09],
                ..HosieryOpticalProfile::scalloped_lace()
            },
            skindentation: Some(SkindentationParams {
                strap_center_v: 0.24,
                strap_half_width: 0.065,
                contact_pressure: 0.76,
                bulge_ratio: 1.0,
                displace_scale_m: 0.0062,
            }),
            compression_area_stretch: None,
            notes: "Thigh-high scalloped lace cuff with firm volume-preserving skindentation.".to_owned(),
        }],
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.24,
            strap_half_width: 0.065,
            contact_pressure: 0.76,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0062,
        }),
        compression_bunching_stretch: Some(0.76),
        garter_rigs: vec![
            GarterRigPreset {
                label: "escoffier_garter_belt_waist".to_owned(),
                axial_t: 0.12,
                half_width_m: 0.014,
                clasp_tension_n: 10.2,
                diagonal_pitch_amplitude: 0.02,
                thigh_radius_m: 0.088,
                skin_compliance_m: 0.0034,
                bulge_ratio: 1.0,
                clasp_anchor_count: 6,
                taut_bridge_concave_gap_m: 0.0,
                accent: GarterAccentKind::PlainClasp,
            },
            GarterRigPreset {
                label: "escoffier_garter_strap_left".to_owned(),
                axial_t: 0.36,
                half_width_m: 0.010,
                clasp_tension_n: 9.8,
                diagonal_pitch_amplitude: 0.10,
                thigh_radius_m: 0.081,
                skin_compliance_m: 0.0038,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.008,
                accent: GarterAccentKind::PlainClasp,
            },
            GarterRigPreset {
                label: "escoffier_garter_strap_right".to_owned(),
                axial_t: 0.36,
                half_width_m: 0.010,
                clasp_tension_n: 9.8,
                diagonal_pitch_amplitude: -0.10,
                thigh_radius_m: 0.081,
                skin_compliance_m: 0.0038,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.008,
                accent: GarterAccentKind::PlainClasp,
            },
        ],
        jiggle_presets: vec![
            JigglePreset {
                label: "escoffier_bust_soft".to_owned(),
                node_count: 2,
                step_offset: [0.0, -0.022, 0.016],
                node_mass_kg: 0.15,
                linear_stiffness: 170.0,
                linear_damping: 3.5,
                angular_stiffness: 115.0,
                angular_damping: 2.4,
            },
            JigglePreset {
                label: "escoffier_thigh_soft".to_owned(),
                node_count: 2,
                step_offset: [0.0, -0.03, 0.012],
                node_mass_kg: 0.22,
                linear_stiffness: 205.0,
                linear_damping: 4.2,
                angular_stiffness: 140.0,
                angular_damping: 2.9,
            },
        ],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "escoffier_brass_garter_clasp".to_owned(),
            base_color_linear: [0.80, 0.64, 0.32],
            metallic: 0.90,
            roughness: 0.24,
            sheen_weight: 0.0,
            description: "Articulated metallic garter clasp anchors coupling waist belt to lace cuffs.".to_owned(),
        }],
        notes: "Articulated garter-belt strap rigging, clasp anchors, thigh-high lace cuff skindentation, and jiggle chains.".to_owned(),
    }
}

fn sandrone_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Sandrone,
        display_name: "Sandrone".to_owned(),
        game: GameId::Genshin,
        viewer_slug: "sandrone".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 22.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 18.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.072, 0.068, 0.088],
            skin_color: [0.92, 0.80, 0.75],
            silk_sheen_strength: 0.48,
            velvet_sheen_strength: 0.28,
            anisotropy: 0.75,
            iridescence_tint: [0.86, 0.88, 0.98],
            iridescence_strength: 0.18,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: vec![HosieryCalibrationZone {
            zone_name: "sandrone_scalloped_garter_cuff".to_owned(),
            profile: HosieryOpticalProfile {
                denier: 40.0,
                pattern_kind: HosieryPatternKind::ScallopedLace,
                lattice_pitch_mm: 7.8,
                cord_radius_mm: 0.54,
                lace_scallop_freq: 3.5,
                fabric_color: [0.09, 0.08, 0.11],
                ..HosieryOpticalProfile::scalloped_lace()
            },
            skindentation: Some(SkindentationParams {
                strap_center_v: 0.28,
                strap_half_width: 0.06,
                contact_pressure: 0.68,
                bulge_ratio: 1.0,
                displace_scale_m: 0.0052,
            }),
            compression_area_stretch: None,
            notes: "Tailored lace cuff paired with satin ribbon bows over porcelain-contrast skin.".to_owned(),
        }],
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.28,
            strap_half_width: 0.06,
            contact_pressure: 0.68,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0052,
        }),
        compression_bunching_stretch: Some(0.80),
        garter_rigs: vec![
            GarterRigPreset {
                label: "sandrone_garter_belt_front".to_owned(),
                axial_t: 0.30,
                half_width_m: 0.011,
                clasp_tension_n: 8.6,
                diagonal_pitch_amplitude: 0.06,
                thigh_radius_m: 0.079,
                skin_compliance_m: 0.0033,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.006,
                accent: GarterAccentKind::SatinBow,
            },
            GarterRigPreset {
                label: "sandrone_garter_belt_rear".to_owned(),
                axial_t: 0.32,
                half_width_m: 0.011,
                clasp_tension_n: 8.4,
                diagonal_pitch_amplitude: -0.05,
                thigh_radius_m: 0.079,
                skin_compliance_m: 0.0033,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.006,
                accent: GarterAccentKind::SatinBow,
            },
        ],
        jiggle_presets: vec![JigglePreset {
            label: "sandrone_satin_bow_tails".to_owned(),
            node_count: 3,
            step_offset: [0.0, -0.045, 0.015],
            node_mass_kg: 0.028,
            linear_stiffness: 145.0,
            linear_damping: 3.1,
            angular_stiffness: 98.0,
            angular_damping: 2.1,
        }],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![
            MaterialContrastLayer {
                label: "sandrone_porcelain_skin".to_owned(),
                base_color_linear: [0.92, 0.80, 0.75],
                metallic: 0.0,
                roughness: 0.30,
                sheen_weight: 0.06,
                description: "High-key porcelain contrast against matte/sheen tailoring.".to_owned(),
            },
            MaterialContrastLayer {
                label: "sandrone_satin_ribbon_bow".to_owned(),
                base_color_linear: [0.16, 0.14, 0.22],
                metallic: 0.0,
                roughness: 0.26,
                sheen_weight: 0.60,
                description: "Crisp satin ribbon bow sheen anchored at garter clasps.".to_owned(),
            },
        ],
        notes: "Articulated garter-belt strap rigging with satin ribbon bows and porcelain-contrast tailoring.".to_owned(),
    }
}

fn anastasya_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Anastasya,
        display_name: "Anastasya".to_owned(),
        game: GameId::Genshin,
        viewer_slug: "anastasya".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 25.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 18.0,
            extinction_sigma: 2.15,
            rest_thickness_mm: 0.45,
            fabric_color: [0.09, 0.095, 0.135],
            skin_color: [0.91, 0.76, 0.70],
            silk_sheen_strength: 0.46,
            velvet_sheen_strength: 0.34,
            anisotropy: 0.72,
            iridescence_tint: [0.80, 0.88, 1.0],
            iridescence_strength: 0.22,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: vec![
            HosieryCalibrationZone {
                zone_name: "anastasya_aristocratic_overlayer".to_owned(),
                profile: HosieryOpticalProfile {
                    denier: 24.0,
                    fabric_color: [0.12, 0.13, 0.18],
                    velvet_sheen_strength: 0.36,
                    pattern_kind: HosieryPatternKind::HexFishnet,
                    lattice_pitch_mm: 5.8,
                    cord_radius_mm: 0.42,
                    ..HosieryOpticalProfile::hex_fishnet()
                },
                skindentation: None,
                compression_area_stretch: None,
                notes: "Multi-layered aristocratic sheer-over-mesh legwear stack.".to_owned(),
            },
            HosieryCalibrationZone {
                zone_name: "anastasya_scalloped_lace_cuff".to_owned(),
                profile: HosieryOpticalProfile {
                    denier: 42.0,
                    pattern_kind: HosieryPatternKind::ScallopedLace,
                    lattice_pitch_mm: 8.2,
                    cord_radius_mm: 0.58,
                    lace_scallop_freq: 3.4,
                    fabric_color: [0.10, 0.10, 0.15],
                    ..HosieryOpticalProfile::scalloped_lace()
                },
                skindentation: Some(SkindentationParams {
                    strap_center_v: 0.26,
                    strap_half_width: 0.055,
                    contact_pressure: 0.56,
                    bulge_ratio: 1.0,
                    displace_scale_m: 0.0044,
                }),
                compression_area_stretch: None,
                notes: "Scalloped aristocratic lace cuff over cool sheer stockings.".to_owned(),
            },
        ],
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.26,
            strap_half_width: 0.055,
            contact_pressure: 0.56,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0044,
        }),
        compression_bunching_stretch: Some(0.84),
        garter_rigs: Vec::new(),
        jiggle_presets: vec![JigglePreset {
            label: "anastasya_velvet_mantle".to_owned(),
            node_count: 4,
            step_offset: [0.0, -0.075, -0.03],
            node_mass_kg: 0.14,
            linear_stiffness: 185.0,
            linear_damping: 4.0,
            angular_stiffness: 125.0,
            angular_damping: 2.8,
        }],
        abyssal_void: None,
        wet_cloth: WetClothConfig {
            snow_melt_rate: 1.60,
            evaporation_rate: 0.02,
            ..WetClothConfig::default()
        },
        contrast_layers: vec![MaterialContrastLayer {
            label: "anastasya_cold_velvet_trim".to_owned(),
            base_color_linear: [0.12, 0.14, 0.24],
            metallic: 0.0,
            roughness: 0.80,
            sheen_weight: 0.55,
            description: "Cold-climate velvet trim framing layered sheer stockings.".to_owned(),
        }],
        notes: "Multi-layered aristocratic sheer stockings, scalloped lace cuffs, and cold-climate velvet trim.".to_owned(),
    }
}

fn skirk_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Skirk,
        display_name: "Skirk".to_owned(),
        game: GameId::Genshin,
        viewer_slug: "skirk".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: None,
        primary_hosiery: None,
        secondary_hosiery_layers: Vec::new(),
        skindentation: None,
        compression_bunching_stretch: None,
        garter_rigs: Vec::new(),
        jiggle_presets: vec![
            JigglePreset {
                label: "skirk_void_scarf".to_owned(),
                node_count: 4,
                step_offset: [0.0, -0.065, -0.025],
                node_mass_kg: 0.04,
                linear_stiffness: 115.0,
                linear_damping: 2.7,
                angular_stiffness: 82.0,
                angular_damping: 2.0,
            },
            JigglePreset {
                label: "skirk_hair_tail".to_owned(),
                node_count: 5,
                step_offset: [0.0, -0.07, -0.02],
                node_mass_kg: 0.055,
                linear_stiffness: 135.0,
                linear_damping: 3.1,
                angular_stiffness: 92.0,
                angular_damping: 2.2,
            },
        ],
        abyssal_void: Some(AbyssalVoidParams {
            deep_indigo_hdr: [0.05, 0.03, 0.28],
            violet_nebula_hdr: [0.56, 0.16, 1.05],
            cyan_star_hdr: [0.36, 1.08, 1.65],
            layer_count: 7,
            parallax_depth: 0.18,
            star_density: 15.0,
            dissolve_threshold: 0.24,
            rift_border_width: 0.11,
            rift_fresnel_power: 2.9,
            drift_speed: 0.38,
        }),
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "skirk_rift_border_trim".to_owned(),
            base_color_linear: [0.06, 0.05, 0.14],
            metallic: 0.35,
            roughness: 0.25,
            sheen_weight: 0.18,
            description: "Dark metallic cuff border framing multi-layer parallax starry-void limbs.".to_owned(),
        }],
        notes: "Multi-layer parallax starry-void abyssal limbs with rift-edge dissolve and HDR indigo/violet/cyan emission.".to_owned(),
    }
}

fn yixuan_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Yixuan,
        display_name: "Yixuan".to_owned(),
        game: GameId::Zzz,
        viewer_slug: "yixuan".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 25.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 20.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.055, 0.058, 0.065],
            skin_color: [0.89, 0.71, 0.62],
            silk_sheen_strength: 0.45,
            velvet_sheen_strength: 0.30,
            anisotropy: 0.74,
            iridescence_tint: [0.86, 0.84, 0.76],
            iridescence_strength: 0.15,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: Vec::new(),
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.40,
            strap_half_width: 0.052,
            contact_pressure: 0.58,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0046,
        }),
        compression_bunching_stretch: Some(0.80),
        garter_rigs: vec![GarterRigPreset {
            label: "yixuan_kinetic_strap_anchor".to_owned(),
            axial_t: 0.38,
            half_width_m: 0.013,
            clasp_tension_n: 8.2,
            diagonal_pitch_amplitude: 0.07,
            thigh_radius_m: 0.084,
            skin_compliance_m: 0.0034,
            bulge_ratio: 1.0,
            clasp_anchor_count: 4,
            taut_bridge_concave_gap_m: 0.0,
            accent: GarterAccentKind::TacticalBuckle,
        }],
        jiggle_presets: vec![
            JigglePreset {
                label: "yixuan_bust_soft".to_owned(),
                node_count: 2,
                step_offset: [0.0, -0.025, 0.019],
                node_mass_kg: 0.19,
                linear_stiffness: 158.0,
                linear_damping: 3.3,
                angular_stiffness: 105.0,
                angular_damping: 2.2,
            },
            JigglePreset {
                label: "yixuan_hip_soft".to_owned(),
                node_count: 2,
                step_offset: [0.0, -0.03, -0.014],
                node_mass_kg: 0.24,
                linear_stiffness: 195.0,
                linear_damping: 4.0,
                angular_stiffness: 132.0,
                angular_damping: 2.7,
            },
        ],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "yixuan_urban_matte_shell".to_owned(),
            base_color_linear: [0.10, 0.10, 0.11],
            metallic: 0.05,
            roughness: 0.72,
            sheen_weight: 0.24,
            description: "Urban-tactile matte outerwear contrasting sheer nylon panels.".to_owned(),
        }],
        notes: "Urban-tactile sheer/matte contrast, kinetic strap anchors, and soft-tissue jiggle."
            .to_owned(),
    }
}

fn kafka_zzz_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::KafkaZzz,
        display_name: "Kafka (ZZZ)".to_owned(),
        game: GameId::Zzz,
        viewer_slug: "kafkazzz".to_owned(),
        alt_slugs: Vec::new(),
        denier_range: Some([15.0, 20.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 16.5,
            extinction_sigma: 2.25,
            rest_thickness_mm: 0.45,
            fabric_color: [0.048, 0.036, 0.062],
            skin_color: [0.89, 0.71, 0.63],
            silk_sheen_strength: 0.54,
            velvet_sheen_strength: 0.18,
            anisotropy: 0.84,
            iridescence_tint: [0.76, 0.66, 0.94],
            iridescence_strength: 0.22,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: Vec::new(),
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.34,
            strap_half_width: 0.058,
            contact_pressure: 0.74,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0058,
        }),
        compression_bunching_stretch: Some(0.78),
        garter_rigs: vec![GarterRigPreset {
            label: "kafkazzz_tactical_thigh_strap".to_owned(),
            axial_t: 0.35,
            half_width_m: 0.014,
            clasp_tension_n: 10.4,
            diagonal_pitch_amplitude: 0.09,
            thigh_radius_m: 0.083,
            skin_compliance_m: 0.0036,
            bulge_ratio: 1.0,
            clasp_anchor_count: 4,
            taut_bridge_concave_gap_m: 0.008,
            accent: GarterAccentKind::TacticalBuckle,
        }],
        jiggle_presets: vec![JigglePreset {
            label: "kafkazzz_bust_soft".to_owned(),
            node_count: 2,
            step_offset: [0.0, -0.024, 0.018],
            node_mass_kg: 0.18,
            linear_stiffness: 168.0,
            linear_damping: 3.5,
            angular_stiffness: 112.0,
            angular_damping: 2.3,
        }],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![MaterialContrastLayer {
            label: "kafkazzz_matte_leather_harness".to_owned(),
            base_color_linear: [0.045, 0.042, 0.048],
            metallic: 0.04,
            roughness: 0.44,
            sheen_weight: 0.12,
            description: "Tactical matte-leather harness contrasting high-anisotropy sheer nylon."
                .to_owned(),
        }],
        notes: "Tactical high-contrast matte-leather vs sheer nylon variant.".to_owned(),
    }
}

fn remielle_preset() -> CharacterMaterialPreset {
    CharacterMaterialPreset {
        id: BenchmarkCharacterId::Remielle,
        display_name: "Remielle".to_owned(),
        game: GameId::Zzz,
        viewer_slug: "remielle".to_owned(),
        alt_slugs: vec!["remielledan".to_owned()],
        denier_range: Some([15.0, 20.0]),
        primary_hosiery: Some(HosieryOpticalProfile {
            denier: 17.5,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.055, 0.056, 0.068],
            skin_color: [0.91, 0.72, 0.63],
            silk_sheen_strength: 0.56,
            velvet_sheen_strength: 0.24,
            anisotropy: 0.84,
            iridescence_tint: [0.84, 0.89, 1.0],
            iridescence_strength: 0.26,
            sss_blood_tint: [0.97, 0.34, 0.28],
            seam_width_mm: 0.50,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        }),
        secondary_hosiery_layers: vec![
            HosieryCalibrationZone {
                zone_name: "remielle_two_zone_scalloped_floral_lace_cuff".to_owned(),
                profile: HosieryOpticalProfile {
                    denier: 40.0,
                    pattern_kind: HosieryPatternKind::ScallopedLace,
                    lattice_pitch_mm: 7.6,
                    cord_radius_mm: 0.56,
                    lace_scallop_freq: 3.6,
                    fabric_color: [0.06, 0.058, 0.072],
                    iridescence_tint: [0.84, 0.89, 1.0],
                    iridescence_strength: 0.20,
                    sss_blood_tint: [0.97, 0.34, 0.28],
                    ..HosieryOpticalProfile::scalloped_lace()
                },
                skindentation: Some(SkindentationParams {
                    strap_center_v: 0.22,
                    strap_half_width: 0.062,
                    contact_pressure: 0.78,
                    bulge_ratio: 1.0,
                    displace_scale_m: 0.0064,
                }),
                compression_area_stretch: None,
                notes: "Two-zone scalloped floral lace cuff transitioning cleanly into 17.5D sheer knit.".to_owned(),
            },
            HosieryCalibrationZone {
                zone_name: "remielle_sheer_tulle_sleeve".to_owned(),
                profile: HosieryOpticalProfile::sheer_tulle_sleeve(),
                skindentation: None,
                compression_area_stretch: None,
                notes: "Reuses bevy_wesl_hosiery::HosieryOpticalProfile::sheer_tulle_sleeve() (18D) for translucent arm panels.".to_owned(),
            },
        ],
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.22,
            strap_half_width: 0.062,
            contact_pressure: 0.78,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0064,
        }),
        compression_bunching_stretch: Some(0.68),
        garter_rigs: vec![
            GarterRigPreset {
                label: "remielle_elastic_band_cuff".to_owned(),
                axial_t: 0.24,
                half_width_m: 0.014,
                clasp_tension_n: 9.6,
                diagonal_pitch_amplitude: 0.0,
                thigh_radius_m: 0.080,
                skin_compliance_m: 0.0038,
                bulge_ratio: 1.0,
                clasp_anchor_count: 6,
                taut_bridge_concave_gap_m: 0.0,
                accent: GarterAccentKind::SatinBowAndAnkleRibbon,
            },
            GarterRigPreset {
                label: "remielle_diagonal_garter_left".to_owned(),
                axial_t: 0.34,
                half_width_m: 0.010,
                clasp_tension_n: 9.4,
                diagonal_pitch_amplitude: 0.09,
                thigh_radius_m: 0.080,
                skin_compliance_m: 0.0038,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.008,
                accent: GarterAccentKind::SatinBow,
            },
            GarterRigPreset {
                label: "remielle_ankle_ribbon_tie".to_owned(),
                axial_t: 0.90,
                half_width_m: 0.008,
                clasp_tension_n: 6.2,
                diagonal_pitch_amplitude: 0.03,
                thigh_radius_m: 0.042,
                skin_compliance_m: 0.0022,
                bulge_ratio: 1.0,
                clasp_anchor_count: 2,
                taut_bridge_concave_gap_m: 0.0,
                accent: GarterAccentKind::AnkleRibbonTie,
            },
        ],
        jiggle_presets: vec![
            JigglePreset {
                label: "remielle_bust_soft".to_owned(),
                node_count: 2,
                step_offset: [0.0, -0.024, 0.017],
                node_mass_kg: 0.16,
                linear_stiffness: 166.0,
                linear_damping: 3.4,
                angular_stiffness: 112.0,
                angular_damping: 2.3,
            },
            JigglePreset {
                label: "remielle_ribbon_tails".to_owned(),
                node_count: 3,
                step_offset: [0.0, -0.048, 0.014],
                node_mass_kg: 0.026,
                linear_stiffness: 140.0,
                linear_damping: 3.0,
                angular_stiffness: 94.0,
                angular_damping: 2.0,
            },
        ],
        abyssal_void: None,
        wet_cloth: default_wet_cloth(),
        contrast_layers: vec![
            MaterialContrastLayer {
                label: "remielle_matte_black_velvet".to_owned(),
                base_color_linear: [0.028, 0.026, 0.032],
                metallic: 0.0,
                roughness: 0.90,
                sheen_weight: 0.42,
                description: "Matte black velvet bodice contrasting cool-silver sheer 15-20D nylon.".to_owned(),
            },
            MaterialContrastLayer {
                label: "remielle_satin_bow_accent".to_owned(),
                base_color_linear: [0.075, 0.072, 0.088],
                metallic: 0.0,
                roughness: 0.24,
                sheen_weight: 0.62,
                description: "Satin bows on floral lace cuff and ankle ribbon ties.".to_owned(),
            },
        ],
        notes: "Real-vs-3D cosplay calibration benchmark: 15-20D sheer knit, cool-silver lengthwise anisotropic sheen, inner-knee compression bunching, two-zone scalloped floral lace cuff, satin bows, ankle ribbon ties, volume-preserving elastic + diagonal garter skindentation with warm SSS tint, sheer_tulle_sleeve reuse, and matte black velvet contrast.".to_owned(),
    }
}

/// Additional optical and rigging calibration variant anchored outside the
/// 15 canonical character roster (used for inverse-contrast, compression-cuff,
/// and tinted-nylon Beer-Lambert verification).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibrationVariantPreset {
    pub key: String,
    pub label: String,
    pub denier_target: f32,
    pub profile: HosieryOpticalProfile,
    pub skindentation: Option<SkindentationParams>,
    pub contrast_layers: Vec<MaterialContrastLayer>,
    pub notes: String,
}

impl CalibrationVariantPreset {
    /// Validates optical and skindentation parameters for this calibration variant.
    pub fn validate(&self) -> Result<(), HsrMaterialError> {
        if !self.denier_target.is_finite() || self.denier_target <= 0.0 {
            return Err(HsrMaterialError::InvalidPresetParam {
                preset: self.key.clone(),
                reason: "denier_target must be finite and > 0.0",
            });
        }
        self.profile
            .validate()
            .map_err(|source| HsrMaterialError::MaterialParam {
                preset: self.key.clone(),
                source,
            })?;
        if let Some(ref skin) = self.skindentation {
            skin.validate()
                .map_err(|source| HsrMaterialError::MaterialParam {
                    preset: format!("{}:skindentation", self.key),
                    source,
                })?;
        }
        validate_contrast_layers(&self.key, &self.contrast_layers)?;
        Ok(())
    }
}

/// Returns the three supplemental multi-photo/video calibration variants:
/// white semi-opaque `45D` inverse contrast, dark semi-opaque `50D`
/// high-compression cuff, and colored sheer `25D` tinted nylon + satin ribbon.
#[must_use]
pub fn calibration_variants() -> Vec<CalibrationVariantPreset> {
    vec![
        white_semi_opaque_45d_variant(),
        dark_semi_opaque_50d_high_compression_variant(),
        colored_sheer_25d_tinted_nylon_variant(),
    ]
}

/// White semi-opaque `45D` inverse-contrast variant (Remielle white outfit):
/// grazing rims brighten toward cool chalky white while stretched center zones
/// warm subtly with skin bleed.
#[must_use]
pub fn white_semi_opaque_45d_variant() -> CalibrationVariantPreset {
    CalibrationVariantPreset {
        key: "remielle_white_45d_inverse_contrast".to_owned(),
        label: "White Semi-Opaque 45D Inverse-Contrast (Remielle White)".to_owned(),
        denier_target: 45.0,
        profile: HosieryOpticalProfile {
            denier: 45.0,
            extinction_sigma: 2.0,
            rest_thickness_mm: 0.45,
            fabric_color: [0.91, 0.92, 0.95],
            skin_color: [0.92, 0.72, 0.62],
            silk_sheen_strength: 0.34,
            velvet_sheen_strength: 0.38,
            anisotropy: 0.56,
            iridescence_tint: [0.92, 0.95, 1.0],
            iridescence_strength: 0.14,
            sss_blood_tint: [0.96, 0.38, 0.32],
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::semi_opaque_40d()
        },
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.24,
            strap_half_width: 0.058,
            contact_pressure: 0.64,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0048,
        }),
        contrast_layers: vec![MaterialContrastLayer {
            label: "white_outfit_chalk_velvet".to_owned(),
            base_color_linear: [0.88, 0.89, 0.92],
            metallic: 0.0,
            roughness: 0.84,
            sheen_weight: 0.40,
            description: "Cool chalky-white rim contrast paired with warm center-thigh skin bleed.".to_owned(),
        }],
        notes: "Beer-Lambert inverse contrast: grazing rims brighten to cool chalky white while stretched center zones warm with skin bleed.".to_owned(),
    }
}

/// Dark semi-opaque `50D` high-compression cuff benchmark:
/// faint center-thigh skin bleed (`T ~ 0.08-0.15`), deep matte calves, and
/// strong upper-cuff elastic skindentation.
#[must_use]
pub fn dark_semi_opaque_50d_high_compression_variant() -> CalibrationVariantPreset {
    CalibrationVariantPreset {
        key: "dark_50d_high_compression_cuff".to_owned(),
        label: "Dark Semi-Opaque 50D High-Compression Cuff".to_owned(),
        denier_target: 50.0,
        profile: HosieryOpticalProfile {
            denier: 50.0,
            extinction_sigma: 1.9,
            rest_thickness_mm: 0.45,
            fabric_color: [0.045, 0.045, 0.052],
            skin_color: [0.90, 0.72, 0.63],
            silk_sheen_strength: 0.24,
            velvet_sheen_strength: 0.46,
            anisotropy: 0.42,
            iridescence_tint: [0.78, 0.82, 0.90],
            iridescence_strength: 0.08,
            sss_blood_tint: [0.96, 0.34, 0.28],
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::semi_opaque_40d()
        },
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.20,
            strap_half_width: 0.068,
            contact_pressure: 0.84,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0068,
        }),
        contrast_layers: vec![MaterialContrastLayer {
            label: "matte_compression_elastic_cuff".to_owned(),
            base_color_linear: [0.032, 0.032, 0.038],
            metallic: 0.0,
            roughness: 0.92,
            sheen_weight: 0.36,
            description: "High-compression upper elastic band driving deep skindentation trough and warm bulge crests.".to_owned(),
        }],
        notes: "Thick microfiber thigh-high with faint center-thigh skin bleed (T ~ 0.08-0.15), deep matte calves, and strong upper-cuff elastic skindentation.".to_owned(),
    }
}

/// Colored sheer `25D` tinted nylon + satin ribbon variant:
/// magenta/rose sheer tights where Beer-Lambert hue saturation deepens at
/// grazing angles and seams, paired with high-sheen satin ribbon bows.
#[must_use]
pub fn colored_sheer_25d_tinted_nylon_variant() -> CalibrationVariantPreset {
    CalibrationVariantPreset {
        key: "magenta_rose_25d_tinted_nylon".to_owned(),
        label: "Colored Sheer 25D Tinted Nylon + Satin Ribbon".to_owned(),
        denier_target: 25.0,
        profile: HosieryOpticalProfile {
            denier: 25.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.68, 0.16, 0.42],
            skin_color: [0.91, 0.74, 0.66],
            silk_sheen_strength: 0.52,
            velvet_sheen_strength: 0.26,
            anisotropy: 0.78,
            iridescence_tint: [0.96, 0.48, 0.72],
            iridescence_strength: 0.28,
            sss_blood_tint: [0.97, 0.32, 0.36],
            seam_width_mm: 0.60,
            pattern_kind: HosieryPatternKind::SolidSheer,
            ..HosieryOpticalProfile::sheer_15d()
        },
        skindentation: Some(SkindentationParams {
            strap_center_v: 0.28,
            strap_half_width: 0.052,
            contact_pressure: 0.62,
            bulge_ratio: 1.0,
            displace_scale_m: 0.0046,
        }),
        contrast_layers: vec![MaterialContrastLayer {
            label: "tinted_nylon_satin_ribbon_bow".to_owned(),
            base_color_linear: [0.82, 0.18, 0.48],
            metallic: 0.0,
            roughness: 0.22,
            sheen_weight: 0.65,
            description: "High-sheen satin ribbon bows contrasting tinted sheer nylon.".to_owned(),
        }],
        notes: "Magenta/rose sheer 25D nylon with Beer-Lambert hue-saturation deepening at grazing angles and seams, paired with high-sheen satin ribbon bows.".to_owned(),
    }
}
