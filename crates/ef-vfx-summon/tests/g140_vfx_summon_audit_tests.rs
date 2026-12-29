#![forbid(unsafe_code)]
//! Regression tests from the G140 audit of `ef-vfx-summon`.

use ef_hsr_sets::PathIdentity;
use ef_vfx_summon::{
    ShaderAssetCatalog, SummonBurstEntity, SummonBurstEvent, SummonPhase, SummonSequence,
    build_headless_vfx_app, path_palette,
};

#[test]
fn summon_burst_progress_and_spawn_sanitize_non_finite_values() {
    let nan_burst = SummonBurstEntity {
        burst_id: "nan".to_owned(),
        accent_color: path_palette(PathIdentity::Harmony),
        position: [0.0, 0.0, 0.0],
        radius: 1.0,
        elapsed_secs: f32::NAN,
        duration_secs: 2.0,
        intensity: 1.0,
        is_boss_phase_transition: false,
    };
    assert_eq!(nan_burst.progress(), 0.0);

    let inf_burst = SummonBurstEntity {
        elapsed_secs: f32::INFINITY,
        ..nan_burst
    };
    assert_eq!(inf_burst.progress(), 1.0);

    let mut app = build_headless_vfx_app();
    app.world_mut().write_message(SummonBurstEvent {
        burst_id: "poisoned-pos".to_owned(),
        path: PathIdentity::Preservation,
        element: None,
        position: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        radius: f32::NAN,
        duration_secs: f32::INFINITY,
        intensity: f32::NAN,
        is_boss_phase_transition: false,
    });
    app.update();

    let mut q = app.world_mut().query::<&SummonBurstEntity>();
    let spawned = q
        .iter(app.world())
        .next()
        .expect("sanitized burst must spawn");
    assert_eq!(spawned.position, [0.0, 0.0, 0.0]);
    assert!(spawned.radius.is_finite() && spawned.radius > 0.0);
    assert!(spawned.duration_secs.is_finite() && spawned.duration_secs > 0.0);
    assert!(spawned.intensity.is_finite() && spawned.intensity >= 0.0);
}

#[test]
fn summon_sequence_advance_recovers_from_tampered_nan_elapsed() {
    let mut seq = SummonSequence::new("tampered", "Test", PathIdentity::Erudition, None, 2.0);
    seq.elapsed_secs = f32::NAN;
    let phase = seq.advance(0.5);
    assert!(seq.elapsed_secs.is_finite());
    assert!((seq.elapsed_secs - 0.5).abs() < f32::EPSILON);
    assert_eq!(phase, SummonPhase::CircleIgnite);
}

#[test]
fn shader_catalog_validates_with_checked_brace_depth() {
    ShaderAssetCatalog::embedded()
        .validate_catalog()
        .expect("embedded shaders remain valid");
}
