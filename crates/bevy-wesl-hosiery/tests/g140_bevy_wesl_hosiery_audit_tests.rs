//! Focused audit regression tests for `bevy-wesl-hosiery`.
//!
//! Covers RGB/HDR and `snag_u_center` validation checks plus non-finite input
//! sanitization across all CPU reference evaluators and formal proof helpers.

#![forbid(unsafe_code)]

use bevy_wesl_hosiery::formal_proofs::{beer_lambert_optical_depth, beer_lambert_optical_path};
use bevy_wesl_hosiery::{
    AbyssalVoidParams, HosieryOpticalProfile, MaterialParamError, SkindentationParams,
    evaluate_abyssal_layer_sample, evaluate_compression_bunching, evaluate_dual_lobe_sheen,
    evaluate_opacity, evaluate_parallax_uv_offset, evaluate_rift_border_glow,
    evaluate_skindentation_profile, evaluate_transmittance, evaluate_wetness_albedo,
};

#[test]
fn validate_rejects_non_finite_and_out_of_range_color_and_snag_fields() {
    let bad_fabric = HosieryOpticalProfile {
        fabric_color: [f32::NAN, 0.1, 0.1],
        ..Default::default()
    };
    assert!(matches!(
        bad_fabric.validate(),
        Err(MaterialParamError::NonFinite {
            field: "fabric_color"
        })
    ));

    let bad_skin = HosieryOpticalProfile {
        skin_color: [-0.01, 0.5, 0.5],
        ..Default::default()
    };
    assert!(matches!(
        bad_skin.validate(),
        Err(MaterialParamError::OutOfRange {
            field: "skin_color",
            ..
        })
    ));

    let bad_snag_u = HosieryOpticalProfile {
        snag_u_center: f32::INFINITY,
        ..Default::default()
    };
    assert!(matches!(
        bad_snag_u.validate(),
        Err(MaterialParamError::NonFinite {
            field: "snag_u_center"
        })
    ));

    let bad_hdr = AbyssalVoidParams {
        cyan_star_hdr: [0.5, f32::INFINITY, 1.0],
        ..Default::default()
    };
    assert!(matches!(
        bad_hdr.validate(),
        Err(MaterialParamError::NonFinite {
            field: "cyan_star_hdr"
        })
    ));

    let neg_hdr = AbyssalVoidParams {
        violet_nebula_hdr: [0.1, -0.2, 0.3],
        ..Default::default()
    };
    assert!(matches!(
        neg_hdr.validate(),
        Err(MaterialParamError::OutOfRange {
            field: "violet_nebula_hdr",
            ..
        })
    ));
}

#[test]
fn hosiery_evaluators_and_formal_models_sanitize_non_finite_inputs() {
    let bunch = evaluate_compression_bunching(f32::NAN, f32::INFINITY);
    assert!(bunch.wrinkle_slope.is_finite() && bunch.opacity_boost.is_finite());

    let t = evaluate_transmittance(f32::NAN, f32::INFINITY, f32::NAN, f32::NAN, f32::NAN);
    let o = evaluate_opacity(0.0, f32::INFINITY, 80.0, 0.05, 0.05);
    assert!(t.is_finite() && (0.0..=1.0).contains(&t));
    assert!(o.is_finite() && (0.0..=1.0).contains(&o));
    assert_eq!(
        evaluate_transmittance(0.0, f32::INFINITY, 40.0, 0.05, 0.05),
        1.0
    );

    let path = beer_lambert_optical_path(f32::NAN, f32::NAN, f32::NAN, f32::NAN);
    let depth = beer_lambert_optical_depth(f32::INFINITY, 1.0, 40.0, 1.0, 1.0);
    assert!(path.is_finite() && path >= 0.0);
    assert!(depth.is_finite() && depth >= 0.0);

    let bad_strap = SkindentationParams {
        strap_center_v: f32::NAN,
        strap_half_width: f32::NAN,
        contact_pressure: f32::NAN,
        bulge_ratio: f32::INFINITY,
        displace_scale_m: f32::NAN,
    };
    let s = evaluate_skindentation_profile(f32::NAN, &bad_strap, [0.8, 0.6, 0.5], [0.9, 0.3, 0.2]);
    assert!(
        s.displacement.is_finite()
            && s.contact_ao.is_finite()
            && s.sss_warmth.is_finite()
            && s.thickness_scale.is_finite()
            && s.sss_tint.iter().all(|c| c.is_finite())
    );

    let sheen = evaluate_dual_lobe_sheen(
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        f32::INFINITY,
        f32::NAN,
    );
    assert!(sheen.is_finite());

    let wet = evaluate_wetness_albedo([f32::NAN, 0.5, f32::INFINITY], f32::NAN, true);
    assert!(
        wet.diffuse_albedo.iter().all(|c| c.is_finite())
            && wet.sheen_multiplier.is_finite()
            && wet.transmittance_multiplier.is_finite()
    );
}

#[test]
fn abyssal_evaluators_sanitize_non_finite_inputs() {
    let off = evaluate_parallax_uv_offset(
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        f32::NAN,
        f32::INFINITY,
    );
    assert!(off[0].is_finite() && off[1].is_finite());

    let params = AbyssalVoidParams {
        parallax_depth: f32::NAN,
        star_density: f32::NAN,
        dissolve_threshold: f32::NAN,
        rift_border_width: f32::NAN,
        rift_fresnel_power: f32::INFINITY,
        drift_speed: f32::INFINITY,
        ..AbyssalVoidParams::default()
    };

    let sample = evaluate_abyssal_layer_sample(
        [f32::NAN, f32::INFINITY],
        [f32::INFINITY, f32::NAN, 0.0],
        0,
        f32::INFINITY,
        &params,
        true,
    );
    assert!(
        sample.uv_offset.iter().all(|c| c.is_finite())
            && sample.effective_time.is_finite()
            && sample.nebula_density.is_finite()
            && sample.star_intensity.is_finite()
    );

    let glow = evaluate_rift_border_glow(f32::NAN, f32::NAN, &params, true);
    assert!(glow.is_finite());
}
