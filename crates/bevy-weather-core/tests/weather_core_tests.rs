//! Integration tests for `bevy-weather-core`.

#[cfg(feature = "bevy-plugin")]
use std::time::Duration;

#[cfg(feature = "bevy-plugin")]
use bevy::MinimalPlugins;
#[cfg(feature = "bevy-plugin")]
use bevy::app::App;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::message::Messages;
#[cfg(feature = "bevy-plugin")]
use bevy::light::{DirectionalLight, FogVolume, VolumetricFog, VolumetricLight};
#[cfg(feature = "bevy-plugin")]
use bevy::pbr::{DistanceFog, FogFalloff};
#[cfg(feature = "bevy-plugin")]
use bevy::time::TimeUpdateStrategy;
use bevy_weather_core::kani_proofs::{
    WEATHER_CORE_KANI_HARNESS_COUNT, model_anatomical_flux_conservation,
    model_reduced_motion_flash_respects_caps, model_shelter_occlusion_monotone,
    model_thunder_delay_monotone, model_wetness_ode_step_bounded,
};
#[cfg(feature = "bevy-plugin")]
use bevy_weather_core::{
    AtmosphereSnapshot, WeatherCorePlugin, WeatherFogCamera, WeatherFogVolumeTag, WeatherSunLight,
};
use bevy_weather_core::{
    BoltConfig, CINEMATIC_BURST_MIN_COOLDOWN_S, CharacterWetnessState, LightningBoltGeometry,
    LightningMotionMode, LightningPhase, LightningSystemState, MAX_BOLT_SEGMENTS,
    NORMAL_SAFE_MIN_COOLDOWN_S, REDUCED_MOTION_MAX_FLASH_DELTA, REDUCED_MOTION_MAX_FLASH_LEVEL,
    REDUCED_MOTION_MIN_COOLDOWN_S, SPEED_OF_SOUND_MPS, ThunderEvent, WeatherDirector,
    WeatherPreset, WetnessOdeParams, evaluate_flash_envelope, thunder_delay_seconds,
};

#[test]
fn weather_director_smoothly_transitions_across_all_eight_presets() {
    assert_eq!(WeatherPreset::ALL.len(), 8);
    let mut director = WeatherDirector::new(WeatherPreset::Clear);

    for window in WeatherPreset::ALL.windows(2) {
        let from = window[0];
        let to = window[1];
        director.snap_to_preset(from);
        assert_eq!(director.active_preset, from);
        assert!(director.current.is_finite_and_valid());

        director.set_preset_with_duration(to, 1.5);
        let initial_dist = director
            .current
            .max_normalized_delta(to.target_parameters());
        assert!(
            initial_dist > 0.0,
            "expected distinct presets {from:?} -> {to:?}"
        );

        let mut prev_dist = initial_dist;
        for _ in 0..20 {
            director.step(0.1);
            assert!(director.current.is_finite_and_valid());
            let next_dist = director
                .current
                .max_normalized_delta(to.target_parameters());
            assert!(
                next_dist <= prev_dist + 1.0e-5,
                "transition {from:?} -> {to:?} must converge monotonically"
            );
            prev_dist = next_dist;
        }

        // Continue stepping until settled.
        for _ in 0..60 {
            director.step(0.1);
        }
        assert!(
            director.is_settled(1.0e-2),
            "transition {from:?} -> {to:?} did not settle (delta={})",
            director
                .current
                .max_normalized_delta(to.target_parameters())
        );
        assert_eq!(director.active_preset, to);
    }

    // Close the loop back to Clear.
    director.set_preset(WeatherPreset::Clear);
    for _ in 0..100 {
        director.step(0.1);
    }
    assert!(director.is_settled(1.0e-2));
    assert_eq!(director.active_preset, WeatherPreset::Clear);

    // Non-finite and negative dt must never poison state.
    director.step(f32::NAN);
    director.step(f32::INFINITY);
    director.step(-5.0);
    assert!(director.current.is_finite_and_valid());
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn minimal_plugins_runs_empty_world_without_panics() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        WeatherCorePlugin::new(WeatherPreset::Drizzle),
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        50,
    )));

    for _ in 0..10 {
        app.update();
    }

    let snapshot = app.world().resource::<AtmosphereSnapshot>();
    assert!(snapshot.directional_illuminance_lux.is_finite());
    assert!(snapshot.fog_density > 0.0);
    assert!(!snapshot.volumetric_light_attached);
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn minimal_plugins_syncs_native_bevy_fog_light_and_emits_thunder() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        WeatherCorePlugin::new(WeatherPreset::Thunderstorm)
            .with_motion_mode(LightningMotionMode::Normal)
            .with_lightning_seed(42),
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));

    let sun_entity = app
        .world_mut()
        .spawn((
            WeatherSunLight,
            DirectionalLight::default(),
            VolumetricLight,
        ))
        .id();
    let cam_entity = app
        .world_mut()
        .spawn((
            WeatherFogCamera,
            DistanceFog {
                color: bevy::color::Color::BLACK,
                directional_light_color: bevy::color::Color::NONE,
                directional_light_exponent: 10.0,
                falloff: FogFalloff::Exponential { density: 0.001 },
            },
            VolumetricFog::default(),
        ))
        .id();
    let vol_entity = app
        .world_mut()
        .spawn((WeatherFogVolumeTag, FogVolume::default()))
        .id();
    let actor_entity = app.world_mut().spawn(CharacterWetnessState::dry()).id();
    let sheltered_entity = app
        .world_mut()
        .spawn(CharacterWetnessState::dry().with_shelter(1.0))
        .id();

    let mut saw_thunder = false;
    let mut saw_flash_boost = false;
    for _ in 0..80 {
        app.update();
        let thunder_msgs = app.world().resource::<Messages<ThunderEvent>>();
        if !thunder_msgs.is_empty() {
            saw_thunder = true;
            for event in thunder_msgs.iter_current_update_messages() {
                assert!(event.delay_s >= 0.0);
                assert!((event.delay_s - event.distance_m / SPEED_OF_SOUND_MPS).abs() < 1.0e-4);
                assert!((-1.0..=1.0).contains(&event.pan));
            }
        }
        let snapshot = app.world().resource::<AtmosphereSnapshot>();
        if snapshot.flash_lux > 100.0 {
            saw_flash_boost = true;
        }
    }

    assert!(
        saw_thunder,
        "expected thunderstorm to emit at least one ThunderEvent"
    );
    assert!(
        saw_flash_boost,
        "expected lightning flash boost in AtmosphereSnapshot"
    );

    let snapshot = app.world().resource::<AtmosphereSnapshot>();
    assert!(snapshot.volumetric_light_attached);

    let sun = app.world().get::<DirectionalLight>(sun_entity).unwrap();
    assert!(sun.illuminance >= WeatherPreset::Thunderstorm.target_parameters().ambient_lux * 0.99);

    let dist_fog = app.world().get::<DistanceFog>(cam_entity).unwrap();
    match &dist_fog.falloff {
        FogFalloff::Exponential { density } => {
            assert!(*density > 0.01, "expected storm fog density, got {density}");
        }
        other => panic!("expected exponential falloff, got {other:?}"),
    }

    let vol_fog = app.world().get::<VolumetricFog>(cam_entity).unwrap();
    assert!(vol_fog.ambient_intensity > 0.0);

    let fog_vol = app.world().get::<FogVolume>(vol_entity).unwrap();
    assert!(fog_vol.density_factor > 0.05);

    let exposed = app
        .world()
        .get::<CharacterWetnessState>(actor_entity)
        .unwrap();
    let sheltered = app
        .world()
        .get::<CharacterWetnessState>(sheltered_entity)
        .unwrap();
    assert!(exposed.total_moisture() > 0.5);
    assert!(sheltered.total_moisture() < 1.0e-6);
}

#[test]
fn branching_bolt_geometry_is_deterministic_bounded_and_reuses_capacity() {
    let config = BoltConfig {
        subdivisions: 5,
        max_forks: 8,
        lateral_jitter_m: 16.0,
        fork_length_ratio: 0.4,
        trunk_thickness: 1.2,
    };
    let origin = [10.0, 200.0, -5.0];
    let target = [12.0, 0.0, -2.0];

    let bolt_a = LightningBoltGeometry::generate(0xDEAD_BEEF, origin, target, &config);
    let bolt_b = LightningBoltGeometry::generate(0xDEAD_BEEF, origin, target, &config);
    let bolt_c = LightningBoltGeometry::generate(0xCAFE_BABE, origin, target, &config);

    assert_eq!(
        bolt_a, bolt_b,
        "identical seeds must produce identical bolts"
    );
    assert_ne!(
        bolt_a.segments, bolt_c.segments,
        "different seeds must diverge"
    );
    assert!(bolt_a.segments.len() <= MAX_BOLT_SEGMENTS);
    assert_eq!(bolt_a.trunk_segment_count(), 32);
    assert!(bolt_a.fork_segment_count() > 0);
    assert!(bolt_a.segments.iter().any(|s| s.generation == 1));
    assert!(bolt_a.segments.iter().any(|s| s.generation == 2));

    // Verify in-place regeneration keeps allocation capacity untouched.
    let mut reusable = LightningBoltGeometry::new_preallocated();
    let initial_cap = reusable.segments.capacity();
    assert_eq!(initial_cap, MAX_BOLT_SEGMENTS);
    let initial_ptr = reusable.segments.as_ptr();
    for seed in 0..16u64 {
        reusable.generate_into(seed, origin, target, &config);
        assert!(reusable.segments.len() <= MAX_BOLT_SEGMENTS);
        assert_eq!(reusable.segments.capacity(), initial_cap);
        assert_eq!(reusable.segments.as_ptr(), initial_ptr);
    }
}

#[test]
fn reduced_motion_caps_flash_luminance_delta_and_cooldown() {
    // Normal mode reaches full return-stroke peak and emits restrike.
    let normal_peak = evaluate_flash_envelope(0.07, 0.0, LightningMotionMode::Normal, 1.0);
    let normal_restrike = evaluate_flash_envelope(0.29, 0.2, LightningMotionMode::Normal, 1.0);
    assert!(normal_peak.normalized_intensity > 0.85);
    assert_eq!(normal_peak.phase, LightningPhase::ReturnStroke);
    assert_eq!(normal_restrike.phase, LightningPhase::Restrike);
    assert!(normal_restrike.normalized_intensity > 0.5);

    // Reduced-motion mode caps level, delta, and suppresses restrike spike.
    let mut prev = 0.0_f32;
    for step in 0..120 {
        let age = step as f32 * 0.005;
        let sample = evaluate_flash_envelope(age, prev, LightningMotionMode::ReducedMotion, 1.0);
        assert!(
            sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-6,
            "age={age} exceeded ceiling: {}",
            sample.normalized_intensity
        );
        assert!(
            sample.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6,
            "age={age} exceeded delta cap: {}",
            sample.delta_from_prev
        );
        assert_ne!(sample.phase, LightningPhase::Restrike);
        prev = sample.normalized_intensity;
    }

    // Cooldown >= 0.6s strictly blocks rapid back-to-back strikes.
    let mut system = LightningSystemState::new(LightningMotionMode::ReducedMotion, 99);
    let first = system.trigger_strike([0.0, 180.0, 100.0], [0.0, 0.0, 100.0], 1.0);
    assert!(first.is_some());
    assert!(system.cooldown_remaining_s >= REDUCED_MOTION_MIN_COOLDOWN_S);

    let blocked = system.trigger_strike([0.0, 180.0, 100.0], [0.0, 0.0, 100.0], 1.0);
    assert!(blocked.is_none());

    let (_s, _) = system.step(0.50, 0.0);
    let still_blocked = system.trigger_strike([0.0, 180.0, 100.0], [0.0, 0.0, 100.0], 1.0);
    assert!(still_blocked.is_none());

    let (_s, _) = system.step(0.15, 0.0);
    let allowed = system.trigger_strike([0.0, 180.0, 100.0], [0.0, 0.0, 100.0], 1.0);
    assert!(allowed.is_some());
}

#[test]
fn thunder_timing_matches_speed_of_sound_and_stereo_pan() {
    assert!((SPEED_OF_SOUND_MPS - 343.0).abs() < 1.0e-6);
    assert!((thunder_delay_seconds(343.0) - 1.0).abs() < 1.0e-5);
    assert!((thunder_delay_seconds(686.0) - 2.0).abs() < 1.0e-5);
    assert_eq!(thunder_delay_seconds(0.0), 0.0);
    assert_eq!(thunder_delay_seconds(-100.0), 0.0);
    assert_eq!(thunder_delay_seconds(f32::NAN), 0.0);

    let left = ThunderEvent::from_strike_positions(1, [0.0, 0.0, 0.0], [-343.0, 0.0, 0.0], 1.0);
    let right = ThunderEvent::from_strike_positions(2, [0.0, 0.0, 0.0], [686.0, 0.0, 0.0], 1.0);
    assert!((left.delay_s - 1.0).abs() < 1.0e-5);
    assert!((right.delay_s - 2.0).abs() < 1.0e-5);
    assert!((left.pan - (-1.0)).abs() < 1.0e-5);
    assert!((right.pan - 1.0).abs() < 1.0e-5);
    assert!(left.peak_intensity > right.peak_intensity);
}

#[test]
fn shelter_stays_dry_while_still_allowing_wet_character_to_dry() {
    let params = WetnessOdeParams::default();
    let mut exposed = CharacterWetnessState::dry().with_shelter(0.0);
    let mut sheltered = CharacterWetnessState::dry().with_shelter(1.0);

    for _ in 0..80 {
        exposed.step(0.05, 1.0, 0.15, &params);
        sheltered.step(0.05, 1.0, 0.15, &params);
    }

    assert!(exposed.shoulder_wetness > 0.35);
    assert!(exposed.bodice_wicking_level > 0.15);
    assert!(exposed.ground_puddle_wetness > 0.35);
    assert!(sheltered.total_moisture() < 1.0e-6);
    assert!(sheltered.ground_puddle_wetness < 1.0e-6);

    // Move the soaked character under a roof during ongoing rain: they must still dry!
    let mut drying_under_roof = exposed.with_shelter(1.0);
    let before = drying_under_roof.total_moisture();
    for _ in 0..80 {
        drying_under_roof.step(0.05, 1.0, 1.2, &params);
    }
    assert!(
        drying_under_roof.total_moisture() < before * 0.65,
        "shelter must not freeze evaporation (before={before}, after={})",
        drying_under_roof.total_moisture()
    );
}

#[test]
fn anatomical_flow_shows_temporal_lag_and_slower_fabric_drying() {
    let params = WetnessOdeParams::default();
    let mut state = CharacterWetnessState::dry().with_face_exposure_mask(0.25);

    // Step 1: initial rain impact wets shoulders & upper chest before cleavage & bodice.
    state.step_single_dt(0.05, 1.0, 0.15, &params);
    let chest_t1 = state.upper_chest_wetness;
    let cleavage_t1 = state.cleavage_channel_flux;
    let bodice_t1 = state.bodice_wicking_level;
    assert!(chest_t1 > 0.0);
    assert!(chest_t1 > cleavage_t1 * 5.0);
    assert!(state.face_wetness < state.shoulder_wetness * 0.35);

    let mut chest_reach_tick: Option<usize> = None;
    let mut cleavage_reach_tick: Option<usize> = None;
    let mut bodice_reach_tick: Option<usize> = None;
    let mut peak_cleavage = cleavage_t1;

    for tick in 1..200 {
        state.step(0.05, 1.0, 0.15, &params);
        peak_cleavage = peak_cleavage.max(state.cleavage_channel_flux);
        if chest_reach_tick.is_none() && state.upper_chest_wetness >= 0.08 {
            chest_reach_tick = Some(tick);
        }
        if cleavage_reach_tick.is_none() && state.cleavage_channel_flux >= 0.04 {
            cleavage_reach_tick = Some(tick);
        }
        if bodice_reach_tick.is_none() && state.bodice_wicking_level >= 0.08 {
            bodice_reach_tick = Some(tick);
        }
    }

    assert!(bodice_t1 < chest_t1);
    let t_chest = chest_reach_tick.expect("upper chest should wet");
    let t_cleavage = cleavage_reach_tick.expect("cleavage channel flux should activate");
    let t_bodice = bodice_reach_tick.expect("bodice should wick moisture");
    assert!(
        t_chest <= t_cleavage && t_cleavage <= t_bodice,
        "expected cascade order chest({t_chest}) <= cleavage({t_cleavage}) <= bodice({t_bodice})"
    );
    assert!(peak_cleavage > 0.05);
    assert!(state.skirt_hem_wetness > 0.02);

    // Stop the rain and compare skin vs porous fabric drying ratios.
    let chest_wet = state.upper_chest_wetness;
    let bodice_wet = state.bodice_wicking_level;
    assert!(chest_wet > 0.1 && bodice_wet > 0.1);

    for _ in 0..80 {
        state.step(0.05, 0.0, 1.2, &params);
    }
    let chest_retained = state.upper_chest_wetness / chest_wet;
    let bodice_retained = state.bodice_wicking_level / bodice_wet;
    assert!(
        bodice_retained > chest_retained,
        "porous bodice must dry slower than surface skin (bodice={bodice_retained}, skin={chest_retained})"
    );
}

#[test]
fn face_exposure_mask_preserves_face_from_rain() {
    let params = WetnessOdeParams::default();
    let mut masked = CharacterWetnessState::dry().with_face_exposure_mask(0.0);
    let mut unmasked = CharacterWetnessState::dry().with_face_exposure_mask(1.0);
    for _ in 0..40 {
        masked.step(0.05, 1.0, 0.2, &params);
        unmasked.step(0.05, 1.0, 0.2, &params);
    }
    assert_eq!(masked.face_wetness, 0.0);
    assert!(unmasked.face_wetness > 0.25);
}

#[test]
fn pt_w02_inf_and_nan_guards_hold() {
    // +Inf on X must clamp to +100_000 (right pan = +1.0), never flipping to -1.0.
    let right_strike =
        ThunderEvent::from_strike_positions(1, [0.0, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0], 1.0);
    assert!(right_strike.pan > 0.99, "got pan={}", right_strike.pan);
    assert!(right_strike.distance_m.is_finite());

    let left_strike =
        ThunderEvent::from_strike_positions(2, [0.0, 0.0, 0.0], [f32::NEG_INFINITY, 0.0, 0.0], 1.0);
    assert!(left_strike.pan < -0.99, "got pan={}", left_strike.pan);

    // NaN duration must keep safe default crossfade rate rather than snapping to 60 Hz.
    let mut director = WeatherDirector::new(WeatherPreset::Clear);
    director.set_preset_with_duration(WeatherPreset::Downpour, f32::NAN);
    assert!(
        (director.crossfade_rate_hz - WeatherDirector::DEFAULT_CROSSFADE_RATE_HZ).abs() < 1.0e-5,
        "unexpected crossfade rate on NaN duration: {}",
        director.crossfade_rate_hz
    );

    // NaN cooldown must NEVER bypass trigger_strike guard.
    let mut lightning = LightningSystemState::new(LightningMotionMode::ReducedMotion, 42);
    lightning.cooldown_remaining_s = f32::NAN;
    assert!(
        lightning
            .trigger_strike([0.0, 120.0, 0.0], [0.0, 0.0, 200.0], 0.9)
            .is_none()
    );
    assert!(lightning.cooldown_remaining_s.is_finite());
    assert!(lightning.cooldown_remaining_s >= REDUCED_MOTION_MIN_COOLDOWN_S);
}

#[test]
fn pt_w03_normal_lightning_defaults_to_safe_cooldown_with_opt_in_bursts() {
    let mut safe_normal = LightningSystemState::new(LightningMotionMode::Normal, 7);
    assert!(!safe_normal.allow_high_rate_bursts);
    assert!(safe_normal.effective_min_cooldown_s() >= NORMAL_SAFE_MIN_COOLDOWN_S);
    assert!(
        safe_normal
            .trigger_strike([0.0, 100.0, 0.0], [10.0, 0.0, 300.0], 0.8)
            .is_some()
    );
    assert!(safe_normal.cooldown_remaining_s >= 0.34);
    assert!((1.0 / safe_normal.cooldown_remaining_s) <= 3.0);

    let mut burst_normal =
        LightningSystemState::new(LightningMotionMode::Normal, 7).with_high_rate_bursts(true);
    assert!(
        (burst_normal.effective_min_cooldown_s() - CINEMATIC_BURST_MIN_COOLDOWN_S).abs() < 1.0e-6
    );
    assert!(
        burst_normal
            .trigger_strike([0.0, 100.0, 0.0], [10.0, 0.0, 300.0], 0.8)
            .is_some()
    );
    assert!((burst_normal.cooldown_remaining_s - CINEMATIC_BURST_MIN_COOLDOWN_S).abs() < 1.0e-6);
}

#[test]
fn all_five_kani_model_helpers_hold_across_edge_and_grid_inputs() {
    assert_eq!(WEATHER_CORE_KANI_HARNESS_COUNT, 5);

    // 1. Wetness ODE boundedness including extreme & non-finite inputs.
    for dt in [-1.0, 0.0, 0.016, 0.25, 99.0, f32::NAN, f32::INFINITY] {
        for rain in [-0.5, 0.0, 0.5, 1.0, 5.0, f32::NAN] {
            for occ in [-0.2, 0.0, 0.5, 1.0, 2.0, f32::INFINITY] {
                let init = CharacterWetnessState {
                    sky_occlusion: occ,
                    face_exposure_mask: 0.5,
                    face_wetness: f32::NAN,
                    shoulder_wetness: 0.9,
                    upper_chest_wetness: 1.5,
                    clavicle_pool: 0.8,
                    cleavage_channel_flux: -0.3,
                    bodice_wicking_level: 0.7,
                    skirt_hem_wetness: 0.95,
                    ground_puddle_wetness: f32::INFINITY,
                };
                assert!(model_wetness_ode_step_bounded(init, dt, rain, occ, 1.5));
            }
        }
    }

    // 2. Anatomical flux non-negativity & conservation.
    for u in [0.0, 0.2, 0.6, 1.0, f32::NAN] {
        for c in [0.0, 0.3, 0.8, 1.0] {
            for b in [0.0, 0.4, 0.95, 1.0] {
                for rate in [0.0, 0.5, 2.0, 8.0] {
                    for dt in [0.0, 0.016, 0.1, 0.5] {
                        assert!(model_anatomical_flux_conservation(u, c, b, rate, dt));
                    }
                }
            }
        }
    }

    // 3. Shelter occlusion monotonicity.
    for rain in [-1.0, 0.0, 0.3, 1.0, f32::NAN] {
        for a in [0.0, 0.25, 0.5, 0.9, 1.0, f32::INFINITY] {
            for b in [0.0, 0.1, 0.6, 1.0, f32::NAN] {
                assert!(model_shelter_occlusion_monotone(rain, a, b));
            }
        }
    }

    // 4. Reduced-motion flash caps.
    for age in [-1.0, 0.0, 0.05, 0.12, 0.30, 0.59, 1.0, f32::NAN] {
        for prev in [0.0, 0.1, 0.35, 0.9, f32::NAN] {
            for strength in [0.0, 0.5, 1.0, 2.0] {
                let (_sample, ok) = model_reduced_motion_flash_respects_caps(age, prev, strength);
                assert!(ok);
            }
        }
    }
    // Switching into ReducedMotion mid-flash (prev > cap) immediately clamps to <= ceiling.
    let switched = evaluate_flash_envelope(0.10, 0.95, LightningMotionMode::ReducedMotion, 1.0);
    assert!(switched.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-6);
    assert!(switched.clamped_by_reduced_motion);

    // 5. Thunder delay monotonicity & finite bounds.
    for a in [-50.0, 0.0, 100.0, 343.0, 10_000.0, 100_000.0, f32::NAN] {
        for b in [0.0, 50.0, 343.0, 5_000.0, f32::INFINITY] {
            assert!(model_thunder_delay_monotone(a, b));
        }
    }
}
