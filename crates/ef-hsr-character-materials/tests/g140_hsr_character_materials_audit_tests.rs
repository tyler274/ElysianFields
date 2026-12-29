//! Regression tests for the `ef-hsr-character-materials` hardening audit.

#![forbid(unsafe_code)]

use bevy::math::Vec3;
use ef_hsr_character_materials::binding::MAX_JIGGLE_NODE_COUNT;
use ef_hsr_character_materials::{
    GarterAccentKind, GarterRigPreset, HsrMaterialError, JigglePreset, all_presets,
    build_garter_strap_rig, build_jiggle_chain, default_thigh_capsule,
};

#[test]
fn all_benchmark_presets_pass_extended_finite_validation() {
    let presets = all_presets();
    assert_eq!(presets.len(), 15);
    for preset in presets {
        preset
            .validate()
            .expect("all canonical benchmark presets must pass validation");
    }
}

#[test]
fn preset_validation_rejects_non_finite_garter_jiggle_and_contrast_fields() {
    let mut bad_garter = all_presets()
        .into_iter()
        .next()
        .expect("at least one preset");
    bad_garter.garter_rigs.push(GarterRigPreset {
        label: "bad_garter".to_owned(),
        axial_t: 0.4,
        half_width_m: 0.01,
        clasp_tension_n: 8.0,
        diagonal_pitch_amplitude: f32::NAN,
        thigh_radius_m: 0.08,
        skin_compliance_m: 0.003,
        bulge_ratio: 1.0,
        clasp_anchor_count: 4,
        taut_bridge_concave_gap_m: 0.0,
        accent: GarterAccentKind::PlainClasp,
    });
    assert!(matches!(
        bad_garter.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_jiggle = all_presets()
        .into_iter()
        .next()
        .expect("at least one preset");
    bad_jiggle.jiggle_presets.push(JigglePreset {
        label: "bad_jiggle".to_owned(),
        node_count: 3,
        step_offset: [0.0, f32::INFINITY, 0.0],
        node_mass_kg: 0.16,
        linear_stiffness: 170.0,
        linear_damping: 3.5,
        angular_stiffness: 115.0,
        angular_damping: 2.4,
    });
    assert!(matches!(
        bad_jiggle.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_layer = all_presets()
        .into_iter()
        .next()
        .expect("at least one preset");
    bad_layer.contrast_layers[0].roughness = f32::NAN;
    assert!(matches!(
        bad_layer.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));
}

#[test]
fn build_garter_and_jiggle_sanitize_non_finite_inputs_and_cap_nodes() {
    let capsule = default_thigh_capsule(1, 0.082, 0.0034, 1.0);
    let spec = GarterRigPreset {
        label: "audit_strap".to_owned(),
        axial_t: 0.35,
        half_width_m: 0.011,
        clasp_tension_n: 8.0,
        diagonal_pitch_amplitude: f32::NAN,
        thigh_radius_m: 0.082,
        skin_compliance_m: 0.0034,
        bulge_ratio: 1.0,
        clasp_anchor_count: 4,
        taut_bridge_concave_gap_m: f32::INFINITY,
        accent: GarterAccentKind::PlainClasp,
    };
    let rig = build_garter_strap_rig(&spec, &capsule).expect("sanitized garter rig must build");
    for cp in &rig.control_points {
        assert!(cp.axial_t.is_finite());
        assert!(cp.angle_rad.is_finite());
        assert!(cp.radial_offset.is_finite());
    }

    let jiggle_spec = JigglePreset {
        label: "audit_jiggle".to_owned(),
        node_count: 999,
        step_offset: [f32::NAN, 0.0, f32::INFINITY],
        node_mass_kg: -1.0,
        linear_stiffness: f32::NAN,
        linear_damping: -5.0,
        angular_stiffness: f32::INFINITY,
        angular_damping: f32::NAN,
    };
    let chain = build_jiggle_chain(&jiggle_spec, Vec3::new(f32::NAN, 1.0, 0.0));
    assert_eq!(chain.nodes.len(), MAX_JIGGLE_NODE_COUNT);
    assert!(chain.linear_stiffness.is_finite() && chain.linear_stiffness >= 0.0);
    assert!(chain.linear_damping.is_finite() && chain.linear_damping >= 0.0);
    assert!(chain.angular_stiffness.is_finite() && chain.angular_stiffness >= 0.0);
    assert!(chain.angular_damping.is_finite() && chain.angular_damping >= 0.0);
}
