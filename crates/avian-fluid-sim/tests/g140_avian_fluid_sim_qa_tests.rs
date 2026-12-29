#![forbid(unsafe_code)]

use avian_fluid_sim::{
    CharacterRunoffConfig, CharacterRunoffState, DfsphConfig, DfsphSolver, FLUID_BPS_SCALE,
    FLUID_WETNESS_BOUNDS_KANI_HARNESS_COUNT, FluidParticlePoolState, FluidPoolBoundsError,
    FluidSimError, MAX_FLUID_PARTICLE_POOL_CAP, SpatialHashConfig, cubic_spline_grad,
    cubic_spline_w, step_character_runoff, step_wetness_rain_and_evap_pure,
};
use bevy_weather_core::CharacterWetnessState;

#[test]
fn dfsph_config_nan_inf_rejection_and_dt_clamping() {
    let base = DfsphConfig::default();
    assert!(base.validate().is_ok());

    for bad_val in [0.0_f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut c = base;
        c.smoothing_length = bad_val;
        assert!(matches!(
            c.validate(),
            Err(FluidSimError::InvalidConfig {
                name: "smoothing_length",
                ..
            })
        ));

        let mut c = base;
        c.cfl_factor = bad_val;
        assert!(matches!(
            c.validate(),
            Err(FluidSimError::InvalidConfig {
                name: "cfl_factor",
                ..
            })
        ));

        let mut c = base;
        c.max_speed = bad_val;
        assert!(matches!(
            c.validate(),
            Err(FluidSimError::InvalidConfig {
                name: "max_speed",
                ..
            })
        ));

        let mut c = base;
        c.min_dt = bad_val;
        assert!(matches!(
            c.validate(),
            Err(FluidSimError::InvalidConfig { name: "min_dt", .. })
        ));

        let mut c = base;
        c.max_dt = bad_val;
        assert!(matches!(
            c.validate(),
            Err(FluidSimError::InvalidConfig { name: "max_dt", .. })
        ));
    }

    for bad_non_neg in [-0.01_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut c = base;
        c.dynamic_viscosity = bad_non_neg;
        assert!(matches!(
            c.validate(),
            Err(FluidSimError::InvalidConfig {
                name: "dynamic_viscosity",
                ..
            })
        ));

        let mut c = base;
        c.boundary_restitution = bad_non_neg;
        assert!(matches!(
            c.validate(),
            Err(FluidSimError::InvalidConfig {
                name: "boundary_restitution",
                ..
            })
        ));
    }

    for bad_table in [0usize, 3, 100] {
        let mut c = base;
        c.hash_table_size = bad_table;
        assert_eq!(
            c.validate(),
            Err(FluidSimError::InvalidTableSize(bad_table))
        );
    }

    // Empty solver steps cleanly on all dt inputs.
    let mut empty = DfsphSolver::new(base).expect("empty dfsph");
    for dt in [
        0.0_f32,
        -0.5,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.016,
    ] {
        assert!(empty.step(dt, &[]).is_empty());
    }

    // Non-empty solver ignores invalid dt and keeps positions identical.
    let mut solver = DfsphSolver::new(base).expect("dfsph");
    solver.push_particle([0.0, 1.0, 0.0], [0.5, 0.0, -0.25], 0.02);
    solver.push_particle([0.06, 1.0, 0.0], [-0.5, 0.0, 0.25], 0.02);
    let pos_before = solver.positions().to_vec();
    for bad_dt in [0.0_f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(solver.step(bad_dt, &[]).is_empty());
        assert_eq!(solver.positions(), pos_before.as_slice());
    }

    // Extreme finite dt clamps to max_dt; velocities remain finite and <= max_speed.
    for _ in 0..8 {
        let _ = solver.step(10.0, &[]);
    }
    let dom_min = base.domain_min.expect("domain min");
    let dom_max = base.domain_max.expect("domain max");
    for (p, v) in solver.positions().iter().zip(solver.velocities().iter()) {
        assert!(p.iter().all(|x| x.is_finite()));
        assert!(v.iter().all(|x| x.is_finite()));
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        assert!(speed <= base.max_speed + 1.0e-3);
        for axis in 0..3 {
            assert!(p[axis] >= dom_min[axis] - 1.0e-3);
            assert!(p[axis] <= dom_max[axis] + 1.0e-3);
        }
    }

    // Cubic-spline kernel support vanishes outside h.
    assert_eq!(cubic_spline_w(0.12, 0.12), 0.0);
    assert_eq!(cubic_spline_w(0.5, 0.12), 0.0);
    assert_eq!(cubic_spline_grad([0.5, 0.0, 0.0], 0.12), [0.0, 0.0, 0.0]);
}

#[test]
fn particle_pool_and_wetness_conservation_at_u32_and_u16_max() {
    assert_eq!(FLUID_WETNESS_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        FluidParticlePoolState::new(0),
        Err(FluidPoolBoundsError::ZeroPoolCap)
    );
    assert_eq!(
        FluidParticlePoolState::new(MAX_FLUID_PARTICLE_POOL_CAP + 1),
        Err(FluidPoolBoundsError::PoolCapTooLarge {
            cap: MAX_FLUID_PARTICLE_POOL_CAP + 1,
            max: MAX_FLUID_PARTICLE_POOL_CAP,
        })
    );

    let mut pool = FluidParticlePoolState::new(MAX_FLUID_PARTICLE_POOL_CAP).expect("max pool");
    let (granted, rejected) = pool.spawn(u32::MAX);
    assert_eq!(granted, MAX_FLUID_PARTICLE_POOL_CAP);
    assert_eq!(rejected, u32::MAX - MAX_FLUID_PARTICLE_POOL_CAP);
    assert!(pool.invariants_hold());

    let retired = pool.retire(u32::MAX);
    assert_eq!(retired, MAX_FLUID_PARTICLE_POOL_CAP);
    assert_eq!(pool.active_count, 0);
    assert!(pool.invariants_hold());

    // Tampered active_count > max_cap fails invariants_hold().
    pool.active_count = MAX_FLUID_PARTICLE_POOL_CAP + 1;
    assert!(!pool.invariants_hold());

    // Extreme u16::MAX wetness/porosity/rain/evap inputs conserve exact totals.
    for (w, p, r, e) in [
        (u16::MAX, u16::MAX, u16::MAX, 0),
        (u16::MAX, u16::MAX, u16::MAX, u16::MAX),
        (0, u16::MAX, u16::MAX, 5_000),
        (5_000, 0, u16::MAX, 1_000),
    ] {
        let out = step_wetness_rain_and_evap_pure(w, p, r, e);
        assert!(out.conservation_verified);
        assert!(out.next_wetness_bps <= FLUID_BPS_SCALE);
        assert_eq!(
            out.retained_bps + out.runoff_bps,
            out.clamped_rain_input_bps
        );
    }
}

#[test]
fn runoff_and_spatial_hash_reject_nan_inf_inputs() {
    let sh_bad = SpatialHashConfig {
        cell_size: f32::NAN,
        table_size: 16,
        ..SpatialHashConfig::default()
    };
    assert!(matches!(
        sh_bad.validate(),
        Err(FluidSimError::InvalidConfig { .. })
    ));
    let sh_pow2 = SpatialHashConfig {
        cell_size: 0.12,
        table_size: 12,
        ..SpatialHashConfig::default()
    };
    assert_eq!(sh_pow2.validate(), Err(FluidSimError::InvalidTableSize(12)));

    let cfg = CharacterRunoffConfig::default();
    let mut state = CharacterRunoffState::dry();
    let wet = CharacterWetnessState {
        upper_chest_wetness: 0.9,
        shoulder_wetness: 0.8,
        cleavage_channel_flux: 0.7,
        clavicle_pool: 0.6,
        bodice_wicking_level: 0.5,
        skirt_hem_wetness: 0.4,
        ground_puddle_wetness: 0.3,
        ..CharacterWetnessState::default()
    };

    // Zero, negative, NaN, +Inf, and -Inf dt are strict no-ops matching DfsphSolver::step.
    let before_invalid = state.clone();
    for bad_dt in [0.0_f32, -0.05, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let droplets = step_character_runoff(&mut state, &wet, [20.0, 0.0, 0.0], bad_dt, &cfg);
        assert!(droplets.is_empty());
        assert_eq!(state, before_invalid);
        assert!(state.is_finite_and_non_negative());
    }

    // Extreme NaN/Inf acceleration does not corrupt film mass or droplet telemetry.
    for accel in [
        [f32::NAN, 0.0, 0.0],
        [f32::INFINITY, f32::NEG_INFINITY, 0.0],
        [1_000.0, -1_000.0, 1_000.0],
    ] {
        let droplets = step_character_runoff(&mut state, &wet, accel, 0.016, &cfg);
        assert!(state.is_finite_and_non_negative());
        for d in droplets {
            assert!(d.mass_kg.is_finite() && d.mass_kg > 0.0);
            assert!(d.position.iter().all(|x| x.is_finite()));
            assert!(d.velocity.iter().all(|x| x.is_finite()));
        }
    }
}
