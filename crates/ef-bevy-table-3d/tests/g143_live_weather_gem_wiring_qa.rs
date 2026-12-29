//! G143 live Bevy ECS integration QA tests wiring `TabletopAtmosphereFxDescriptor`
//! and `ef_vfx_summon::WeatherGemVfxDescriptor` into `Tabletop3dRuntimePlugin`.

#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    ClarityTransitionState, GEM_STELLARON_LDR_MAX_BASE_EMISSIVE, RuntimeTimeStep,
    StellaronGemVariant, TABLETOP_DRY_ROUGHNESS_BASELINE, TABLETOP_INTAGLIO_SCORE_MAX_BPS,
    TABLETOP_REDUCED_MOTION_FLASH_CAP, TABLETOP_WET_ROUGHNESS_FLOOR, TabletopWeatherGemOutputs,
    TabletopWeatherGemState, build_headless_tabletop_3d_app, build_tabletop_atmosphere_fx,
};
use ef_vfx_summon::{
    MAX_REDUCED_MOTION_FLASH, MAX_REDUCED_MOTION_RAIN_DENSITY, build_weather_gem_vfx_descriptor,
};

#[test]
fn runtime_plugin_initializes_and_syncs_weather_gem_resources() {
    let mut app = build_headless_tabletop_3d_app();
    assert!(app.world().contains_resource::<TabletopWeatherGemState>());
    assert!(app.world().contains_resource::<TabletopWeatherGemOutputs>());
    assert_eq!(
        app.world()
            .resource::<TabletopWeatherGemOutputs>()
            .tick_count,
        0
    );

    let state = TabletopWeatherGemState {
        rain_intensity: 0.85,
        storm_wetness: 1.0,
        thunder_delay_ms: 1_500.0,
        lightning_flash: 0.9,
        intaglio_optical_score_bps: TABLETOP_INTAGLIO_SCORE_MAX_BPS,
        intaglio_tier_rank: 4,
        is_reverse_intaglio: true,
        base_variant: StellaronGemVariant::Cyan,
        ldr_safe: true,
        reduced_motion: false,
    };
    *app.world_mut().resource_mut::<TabletopWeatherGemState>() = state;
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.25;

    app.update();

    let first = *app.world().resource::<TabletopWeatherGemOutputs>();
    let expected_atmo =
        build_tabletop_atmosphere_fx(&state.atmosphere_input(false), state.base_variant);
    let expected_vfx = build_weather_gem_vfx_descriptor(&state.vfx_input(false));

    assert_eq!(first.tick_count, 1);
    assert!(!first.reduced_motion_effective);
    assert_eq!(first.atmosphere, expected_atmo);
    assert_eq!(first.vfx, expected_vfx);
    assert_eq!(
        first.atmosphere.card_wet_roughness_floor,
        TABLETOP_WET_ROUGHNESS_FLOOR
    );
    for ch in first.atmosphere.arena_flash_emissive_rgb {
        assert!(ch.is_finite() && ch <= GEM_STELLARON_LDR_MAX_BASE_EMISSIVE + 1.0e-5);
    }
    assert!(first.rivulet_phase > 0.0 && first.rivulet_phase < 1.0);
    assert!(first.puddle_ripple_phase > 0.0 && first.puddle_ripple_phase < 1.0);

    // Tick again to verify deterministic phase wrap within [0.0, 1.0).
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.9;
    app.update();
    let second = *app.world().resource::<TabletopWeatherGemOutputs>();
    assert_eq!(second.tick_count, 2);
    assert!(second.rivulet_phase >= 0.0 && second.rivulet_phase < 1.0);
    assert!(second.puddle_ripple_phase >= 0.0 && second.puddle_ripple_phase < 1.0);
    assert_ne!(second.rivulet_phase, first.rivulet_phase);
    assert_ne!(second.puddle_ripple_phase, first.puddle_ripple_phase);
}

#[test]
fn reduced_motion_from_state_or_clarity_freezes_phases_and_caps_flash() {
    let storm = TabletopWeatherGemState {
        rain_intensity: 0.95,
        storm_wetness: 0.95,
        thunder_delay_ms: 0.0,
        lightning_flash: 1.0,
        intaglio_optical_score_bps: TABLETOP_INTAGLIO_SCORE_MAX_BPS,
        intaglio_tier_rank: 4,
        is_reverse_intaglio: true,
        base_variant: StellaronGemVariant::AmberGold,
        ldr_safe: false,
        reduced_motion: false,
    };

    let mut app = build_headless_tabletop_3d_app();
    *app.world_mut().resource_mut::<TabletopWeatherGemState>() = storm;
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.1;
    app.update();

    let baseline = *app.world().resource::<TabletopWeatherGemOutputs>();
    assert!(baseline.rivulet_phase > 0.0);
    assert!(baseline.puddle_ripple_phase > 0.0);

    // Case 1: explicit state.reduced_motion = true.
    app.world_mut()
        .resource_mut::<TabletopWeatherGemState>()
        .reduced_motion = true;
    app.update();
    let rm_state = *app.world().resource::<TabletopWeatherGemOutputs>();
    assert!(rm_state.reduced_motion_effective);
    assert_eq!(rm_state.rivulet_phase, baseline.rivulet_phase);
    assert_eq!(rm_state.puddle_ripple_phase, baseline.puddle_ripple_phase);
    assert_eq!(rm_state.atmosphere.arena_puddle_ripple_amp, 0.0);
    assert_eq!(rm_state.atmosphere.thunder_camera_shake_amp, 0.0);
    assert_eq!(rm_state.vfx.rivulet_scroll_speed, 0.0);
    assert!(rm_state.vfx.flash_intensity <= MAX_REDUCED_MOTION_FLASH);
    assert!(rm_state.vfx.rain_streak_density <= MAX_REDUCED_MOTION_RAIN_DENSITY);

    let max_hdr = StellaronGemVariant::AmberGold
        .emissive_rgb_hdr()
        .into_iter()
        .fold(0.0_f32, f32::max);
    let max_flash_out = rm_state
        .atmosphere
        .arena_flash_emissive_rgb
        .into_iter()
        .fold(0.0_f32, f32::max);
    assert!(max_flash_out <= max_hdr * TABLETOP_REDUCED_MOTION_FLASH_CAP + 1.0e-5);

    // Case 2: clarity transition_duration_secs <= 0.0 (or NaN) also engages reduced motion.
    app.world_mut()
        .resource_mut::<TabletopWeatherGemState>()
        .reduced_motion = false;
    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .transition_duration_secs = 0.0;
    app.update();
    let rm_clarity_zero = *app.world().resource::<TabletopWeatherGemOutputs>();
    assert!(rm_clarity_zero.reduced_motion_effective);
    assert_eq!(rm_clarity_zero.rivulet_phase, baseline.rivulet_phase);
    assert_eq!(
        rm_clarity_zero.puddle_ripple_phase,
        baseline.puddle_ripple_phase
    );
    assert_eq!(rm_clarity_zero.vfx.rivulet_scroll_speed, 0.0);

    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .transition_duration_secs = f32::NAN;
    app.update();
    let rm_clarity_nan = *app.world().resource::<TabletopWeatherGemOutputs>();
    assert!(rm_clarity_nan.reduced_motion_effective);
    assert_eq!(rm_clarity_nan.rivulet_phase, baseline.rivulet_phase);
    assert_eq!(
        rm_clarity_nan.puddle_ripple_phase,
        baseline.puddle_ripple_phase
    );
    assert_eq!(rm_clarity_nan.atmosphere.thunder_camera_shake_amp, 0.0);
}

#[test]
fn non_finite_state_dt_and_phases_sanitize_without_poisoning_outputs() {
    let mut app = build_headless_tabletop_3d_app();

    for variant in StellaronGemVariant::ALL {
        {
            let mut outputs = app.world_mut().resource_mut::<TabletopWeatherGemOutputs>();
            outputs.rivulet_phase = f32::NAN;
            outputs.puddle_ripple_phase = f32::INFINITY;
        }
        app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = f32::NAN;
        *app.world_mut().resource_mut::<TabletopWeatherGemState>() = TabletopWeatherGemState {
            rain_intensity: f32::NAN,
            storm_wetness: f32::NEG_INFINITY,
            thunder_delay_ms: f32::INFINITY,
            lightning_flash: f32::NAN,
            intaglio_optical_score_bps: u16::MAX,
            intaglio_tier_rank: u8::MAX,
            is_reverse_intaglio: true,
            base_variant: variant,
            ldr_safe: true,
            reduced_motion: false,
        };

        app.update();

        let out = *app.world().resource::<TabletopWeatherGemOutputs>();
        assert_eq!(out.rivulet_phase, 0.0);
        assert_eq!(out.puddle_ripple_phase, 0.0);
        assert_eq!(out.atmosphere.card_wet_coat_weight, 0.0);
        assert_eq!(
            out.atmosphere.card_wet_roughness_floor,
            TABLETOP_DRY_ROUGHNESS_BASELINE
        );
        assert_eq!(out.atmosphere.arena_puddle_ripple_amp, 0.0);
        assert_eq!(out.atmosphere.thunder_camera_shake_amp, 0.0);
        assert_eq!(out.atmosphere.arena_flash_emissive_rgb, [0.0, 0.0, 0.0]);
        assert!(out.atmosphere.gem_foil_emissive_scale.is_finite());
        assert!(out.atmosphere.gem_foil_emissive_scale <= 1.0);
        assert_eq!(out.vfx.rain_streak_density, 0.0);
        assert_eq!(out.vfx.wet_sheen_boost, 0.0);
        assert_eq!(out.vfx.rivulet_scroll_speed, 0.0);
        assert_eq!(out.vfx.flash_intensity, 0.0);
        assert!(out.vfx.thunder_attenuation.is_finite());
        assert!(out.vfx.gem_foil_shimmer.is_finite());
        assert!(out.vfx.particle_scale_factor.is_finite());
    }

    // Subsequent finite tick recovers cleanly with zero poisoned state.
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.1;
    *app.world_mut().resource_mut::<TabletopWeatherGemState>() = TabletopWeatherGemState {
        rain_intensity: 0.5,
        storm_wetness: 0.5,
        thunder_delay_ms: 0.0,
        lightning_flash: 0.5,
        ldr_safe: false,
        reduced_motion: false,
        ..TabletopWeatherGemState::default()
    };
    app.update();
    let recovered = *app.world().resource::<TabletopWeatherGemOutputs>();
    assert!(recovered.rivulet_phase > 0.0 && recovered.rivulet_phase < 1.0);
    assert!(recovered.puddle_ripple_phase > 0.0 && recovered.puddle_ripple_phase < 1.0);
    assert!(recovered.atmosphere.arena_puddle_ripple_amp > 0.0);
    assert!(recovered.vfx.flash_intensity > 0.0);
}
