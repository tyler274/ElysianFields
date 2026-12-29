//! Binding layer mapping `ef_hoyo_model_catalog::RigPhysicsExtraction` and
//! `SemanticTag` classifications onto concrete `bevy-wesl-hosiery`,
//! `avian-avbd-cloth`, and `avian-fluid-sim` configurations.

use std::f32::consts::TAU;

use avian_avbd_cloth::{
    GarterStrapRig, SoftTissueJiggleChain, StrapControlPoint, ThighCapsuleProxy,
};
use avian_fluid_sim::WetClothConfig;
use bevy::math::Vec3;
use bevy_wesl_hosiery::{AbyssalVoidParams, HosieryOpticalProfile, SkindentationParams};
use ef_hoyo_model_catalog::{RigPhysicsExtraction, SemanticTag};
use serde::{Deserialize, Serialize};

use crate::HsrMaterialError;
use crate::presets::{
    BenchmarkCharacterId, CharacterMaterialPreset, GarterRigPreset, JigglePreset,
    find_preset_by_slug,
};

/// Concrete shader and wet-cloth binding assigned to a classified PMX material slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundMaterialSlot {
    pub material_index: usize,
    pub material_name: String,
    pub semantic_tags: Vec<SemanticTag>,
    pub hosiery_profile: Option<HosieryOpticalProfile>,
    pub skindentation: Option<SkindentationParams>,
    pub abyssal_void: Option<AbyssalVoidParams>,
    pub wet_cloth: WetClothConfig,
}

/// Complete downstream physics and shader binding bundle produced for a rigged character.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundRigBundle {
    pub preset_id: Option<BenchmarkCharacterId>,
    pub character_name: String,
    pub material_slots: Vec<BoundMaterialSlot>,
    pub garter_strap_rigs: Vec<GarterStrapRig>,
    pub thigh_capsules: Vec<ThighCapsuleProxy>,
    pub jiggle_chains: Vec<SoftTissueJiggleChain>,
    pub abyssal_material_indices: Vec<usize>,
    pub face_stencil_material_indices: Vec<usize>,
    pub eye_highlight_material_indices: Vec<usize>,
    pub wet_cloth_config: WetClothConfig,
}

/// Builds a default anatomical thigh capsule proxy aligned along `-Y`.
#[must_use]
pub const fn default_thigh_capsule(
    entity_id: u64,
    radius: f32,
    skin_compliance: f32,
    bulge_ratio: f32,
) -> ThighCapsuleProxy {
    ThighCapsuleProxy {
        entity_id,
        a: Vec3::new(0.0, 0.86, 0.0),
        b: Vec3::new(0.0, 0.44, 0.0),
        radius,
        skin_compliance,
        bulge_ratio,
    }
}

/// Instantiates an articulated [`GarterStrapRig`] (supporting diagonal pitch wraps)
/// attached to `capsule`.
pub fn build_garter_strap_rig(
    spec: &GarterRigPreset,
    capsule: &ThighCapsuleProxy,
) -> Result<GarterStrapRig, HsrMaterialError> {
    let mut rig = GarterStrapRig::circular_loop(
        spec.label.clone(),
        capsule,
        spec.axial_t,
        spec.half_width_m,
        spec.clasp_tension_n,
    )
    .map_err(|source| HsrMaterialError::Avbd {
        preset: spec.label.clone(),
        source,
    })?;

    if (spec.diagonal_pitch_amplitude.abs() > 1.0e-5 || spec.taut_bridge_concave_gap_m > 0.0)
        && !rig.control_points.is_empty()
    {
        let count = rig.control_points.len();
        let base_axial = if spec.axial_t.is_finite() {
            spec.axial_t
        } else {
            0.5
        };
        let pitch_amp = if spec.diagonal_pitch_amplitude.is_finite() {
            spec.diagonal_pitch_amplitude
        } else {
            0.0
        };
        let bridge_gap = if spec.taut_bridge_concave_gap_m.is_finite() {
            spec.taut_bridge_concave_gap_m.max(0.0)
        } else {
            0.0
        };
        rig.control_points = (0..count)
            .map(|i| {
                let angle_rad = (i as f32 / count as f32) * TAU;
                let axial = (base_axial + pitch_amp * angle_rad.sin()).clamp(0.02, 0.98);
                // Model taut-bridge liftoff across the anterior/inner concave hip crease
                // while pressing flush (radial_offset = 0.0) along convex thigh flanks.
                let concave_lobe = angle_rad.cos().max(0.0).powi(2);
                let radial_offset = bridge_gap * concave_lobe;
                StrapControlPoint {
                    axial_t: axial,
                    angle_rad,
                    radial_offset,
                }
            })
            .collect();
    }

    rig.anchor_cloth_vertices = (0..spec.clasp_anchor_count).collect();
    rig.cached_centerline =
        rig.evaluate_centerline(capsule)
            .map_err(|source| HsrMaterialError::Avbd {
                preset: spec.label.clone(),
                source,
            })?;
    Ok(rig)
}

/// Maximum node count accepted for a single secondary-motion jiggle chain.
pub const MAX_JIGGLE_NODE_COUNT: usize = 64;

fn sanitize_finite_vec3(v: Vec3, fallback: Vec3) -> Vec3 {
    if v.is_finite() { v } else { fallback }
}

fn sanitize_non_neg_finite(v: f32, fallback: f32) -> f32 {
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        fallback
    }
}

/// Instantiates an energy-decaying 120 Hz [`SoftTissueJiggleChain`] from `spec`.
#[must_use]
pub fn build_jiggle_chain(spec: &JigglePreset, root_position: Vec3) -> SoftTissueJiggleChain {
    let safe_root = sanitize_finite_vec3(root_position, Vec3::ZERO);
    let safe_step = sanitize_finite_vec3(
        Vec3::from_array(spec.step_offset),
        Vec3::new(0.0, -0.025, 0.015),
    );
    let safe_mass = if spec.node_mass_kg.is_finite() && spec.node_mass_kg > 0.0 {
        spec.node_mass_kg
    } else {
        0.16
    };
    let mut chain = SoftTissueJiggleChain::linear_chain(
        spec.label.clone(),
        safe_root,
        safe_step,
        spec.node_count.clamp(1, MAX_JIGGLE_NODE_COUNT),
        safe_mass,
    );
    chain.linear_stiffness = sanitize_non_neg_finite(spec.linear_stiffness, 170.0);
    chain.linear_damping = sanitize_non_neg_finite(spec.linear_damping, 3.5);
    chain.angular_stiffness = sanitize_non_neg_finite(spec.angular_stiffness, 115.0);
    chain.angular_damping = sanitize_non_neg_finite(spec.angular_damping, 2.4);
    chain
}

/// Maps a material's [`SemanticTag`] set and optional benchmark preset onto concrete
/// hosiery, skindentation, abyssal-void, and wet-cloth descriptors.
#[must_use]
pub fn bind_material_tags(
    tags: &[SemanticTag],
    preset: Option<&CharacterMaterialPreset>,
) -> (
    Option<HosieryOpticalProfile>,
    Option<SkindentationParams>,
    Option<AbyssalVoidParams>,
    WetClothConfig,
) {
    let has_tag = |target: SemanticTag| tags.contains(&target);
    let wet_cloth = preset.map_or_else(WetClothConfig::default, |p| p.wet_cloth);

    let abyssal_void = if has_tag(SemanticTag::AbyssalVoid) {
        Some(preset.and_then(|p| p.abyssal_void).unwrap_or_default())
    } else {
        None
    };

    let hosiery_profile = if has_tag(SemanticTag::LaceTrim) {
        preset
            .and_then(|p| {
                p.secondary_hosiery_layers
                    .iter()
                    .find(|z| {
                        z.zone_name.contains("lace")
                            || z.zone_name.contains("cuff")
                            || z.zone_name.contains("scallop")
                    })
                    .map(|z| z.profile)
            })
            .or_else(|| Some(HosieryOpticalProfile::scalloped_lace()))
    } else if has_tag(SemanticTag::HosieryStockings) {
        preset
            .and_then(|p| p.primary_hosiery)
            .or_else(|| Some(HosieryOpticalProfile::sheer_15d()))
    } else if has_tag(SemanticTag::SkirtCloth) {
        preset.and_then(|p| {
            p.secondary_hosiery_layers
                .iter()
                .find(|z| z.zone_name.contains("veil") || z.zone_name.contains("tulle"))
                .map(|z| z.profile)
        })
    } else {
        None
    };

    let skindentation = if has_tag(SemanticTag::SkindentationZone)
        || has_tag(SemanticTag::GarterStrap)
        || (has_tag(SemanticTag::HosieryStockings) && has_tag(SemanticTag::LaceTrim))
    {
        preset
            .and_then(|p| p.skindentation)
            .or_else(|| Some(SkindentationParams::default()))
    } else {
        None
    };

    (hosiery_profile, skindentation, abyssal_void, wet_cloth)
}

/// Binds a parsed [`RigPhysicsExtraction`] against a specific [`CharacterMaterialPreset`].
pub fn bind_extraction_to_preset(
    extraction: &RigPhysicsExtraction,
    preset: &CharacterMaterialPreset,
) -> Result<BoundRigBundle, HsrMaterialError> {
    preset.validate()?;

    let material_slots = extraction
        .materials
        .iter()
        .map(|mat| {
            let (hosiery_profile, skindentation, abyssal_void, wet_cloth) =
                bind_material_tags(&mat.tags, Some(preset));
            let display = if mat.name_en.is_empty() {
                mat.name.clone()
            } else {
                mat.name_en.clone()
            };
            BoundMaterialSlot {
                material_index: mat.index,
                material_name: display,
                semantic_tags: mat.tags.clone(),
                hosiery_profile,
                skindentation,
                abyssal_void,
                wet_cloth,
            }
        })
        .collect();

    let mut thigh_capsules = Vec::with_capacity(preset.garter_rigs.len());
    let mut garter_strap_rigs = Vec::with_capacity(preset.garter_rigs.len());
    for (i, spec) in preset.garter_rigs.iter().enumerate() {
        let capsule = default_thigh_capsule(
            (i + 1) as u64,
            spec.thigh_radius_m,
            spec.skin_compliance_m,
            spec.bulge_ratio,
        );
        let rig = build_garter_strap_rig(spec, &capsule)?;
        thigh_capsules.push(capsule);
        garter_strap_rigs.push(rig);
    }

    // Also attach fallback circular loops for extracted PMX garter bones when a preset
    // defines no explicit strap overrides.
    if garter_strap_rigs.is_empty() && !extraction.garter_straps.is_empty() {
        for (i, strap) in extraction.garter_straps.iter().enumerate() {
            let capsule = default_thigh_capsule(100 + i as u64, 0.082, 0.0034, 1.0);
            let spec = GarterRigPreset {
                label: strap.name.clone(),
                axial_t: 0.35,
                half_width_m: 0.011,
                clasp_tension_n: 8.0,
                diagonal_pitch_amplitude: 0.0,
                thigh_radius_m: 0.082,
                skin_compliance_m: 0.0034,
                bulge_ratio: 1.0,
                clasp_anchor_count: 4,
                taut_bridge_concave_gap_m: 0.0,
                accent: crate::presets::GarterAccentKind::PlainClasp,
            };
            let rig = build_garter_strap_rig(&spec, &capsule)?;
            thigh_capsules.push(capsule);
            garter_strap_rigs.push(rig);
        }
    }

    let mut jiggle_chains: Vec<SoftTissueJiggleChain> = preset
        .jiggle_presets
        .iter()
        .enumerate()
        .map(|(i, spec)| build_jiggle_chain(spec, Vec3::new(0.0, 1.05 - i as f32 * 0.05, 0.0)))
        .collect();

    if jiggle_chains.is_empty() && !extraction.jiggle_groups.is_empty() {
        for (i, group) in extraction.jiggle_groups.iter().enumerate() {
            let spec = JigglePreset {
                label: group.name.clone(),
                node_count: group.bone_indices.len().clamp(1, 4),
                step_offset: [0.0, -0.025, 0.015],
                node_mass_kg: 0.16,
                linear_stiffness: 170.0,
                linear_damping: 3.5,
                angular_stiffness: 115.0,
                angular_damping: 2.4,
            };
            jiggle_chains.push(build_jiggle_chain(
                &spec,
                Vec3::new(0.0, 1.05 - i as f32 * 0.05, 0.0),
            ));
        }
    }

    Ok(BoundRigBundle {
        preset_id: Some(preset.id),
        character_name: preset.display_name.clone(),
        material_slots,
        garter_strap_rigs,
        thigh_capsules,
        jiggle_chains,
        abyssal_material_indices: extraction.abyssal_void_materials.clone(),
        face_stencil_material_indices: extraction.face_stencil_materials.clone(),
        eye_highlight_material_indices: extraction.eye_highlight_materials.clone(),
        wet_cloth_config: preset.wet_cloth,
    })
}

/// Looks up a benchmark preset by `character_name` (if registered) and binds
/// `extraction`; falls back to generic tag-driven binding when no preset exists.
pub fn bind_extraction_auto(
    character_name: &str,
    extraction: &RigPhysicsExtraction,
) -> Result<BoundRigBundle, HsrMaterialError> {
    if let Some(preset) = find_preset_by_slug(character_name) {
        return bind_extraction_to_preset(extraction, &preset);
    }

    let wet_cloth_config = WetClothConfig::default();
    let material_slots = extraction
        .materials
        .iter()
        .map(|mat| {
            let (hosiery_profile, skindentation, abyssal_void, wet_cloth) =
                bind_material_tags(&mat.tags, None);
            let display = if mat.name_en.is_empty() {
                mat.name.clone()
            } else {
                mat.name_en.clone()
            };
            BoundMaterialSlot {
                material_index: mat.index,
                material_name: display,
                semantic_tags: mat.tags.clone(),
                hosiery_profile,
                skindentation,
                abyssal_void,
                wet_cloth,
            }
        })
        .collect();

    Ok(BoundRigBundle {
        preset_id: None,
        character_name: character_name.to_owned(),
        material_slots,
        garter_strap_rigs: Vec::new(),
        thigh_capsules: Vec::new(),
        jiggle_chains: Vec::new(),
        abyssal_material_indices: extraction.abyssal_void_materials.clone(),
        face_stencil_material_indices: extraction.face_stencil_materials.clone(),
        eye_highlight_material_indices: extraction.eye_highlight_materials.clone(),
        wet_cloth_config,
    })
}
