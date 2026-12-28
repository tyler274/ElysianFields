#![forbid(unsafe_code)]

//! G141.24 QA suite for `bevy-raytraced-audio`:
//! portal occlusion and dynamic door toggling, energy conservation and RT60 bounds,
//! non-finite and extreme coordinate guards, determinism, and binaural bounds.

use bevy_raytraced_audio::{
    AcousticBvh, AcousticConfig, AcousticMaterial, AcousticRaytracer, AcousticScene, EmitterPose,
    ListenerPose, MAX_AZIMUTH_MDEG, MAX_EARLY_REFLECTION_TAPS, MAX_HEADPHONE_ITD_US,
    MAX_MUFFLE_CUTOFF_HZ, MAX_REFLECTION_BOUNCES, MAX_RT60_S, MAX_SURFACE_HITS,
    MIN_MUFFLE_CUTOFF_HZ, MIN_RT60_S, MaterialId, MaterialLibrary, MaterialPreset, PortalWallSpec,
    SPEED_OF_SOUND_MPS, Vec3, build_box_room, build_wall_with_portal,
    compute_acoustic_energy_split_pure, compute_air_absorption, compute_clamped_itd_us_pure,
    compute_distance_gain, compute_doppler_ratio, compute_eyring_rt60_band,
    compute_muffle_cutoff_from_loss, compute_propagation_delay_s, conserve_energy_band,
};

#[test]
fn portal_occlusion_muffle_cutoff_and_dynamic_door_toggle() {
    let wall_group = 10;
    let door_group = 20;
    let mesh = build_wall_with_portal(PortalWallSpec {
        center: Vec3::new(0.0, 1.5, 0.0),
        wall_width: 10.0,
        wall_height: 4.0,
        wall_thickness: 0.3,
        portal_offset_x: 0.0,
        portal_width: 2.0,
        portal_height: 2.5,
        wall_material: MaterialPreset::Concrete.id(),
        wall_group_id: wall_group,
        door_material: Some(MaterialPreset::Stone.id()),
        door_group_id: door_group,
    });
    let mut scene = AcousticScene::from_mesh(mesh);
    let tracer = AcousticRaytracer::with_defaults();
    let listener = ListenerPose::new(
        Vec3::new(0.0, 1.2, 3.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let emitter = EmitterPose::new(1, Vec3::new(0.0, 1.2, -3.0));

    let closed = tracer.trace_emitter(&scene, listener, emitter);
    assert!(closed.occlusion_factor > 0.5, "closed door must occlude");
    assert!(closed.direct_transmission.average() < 0.5);
    assert!(closed.muffle_cutoff_hz >= MIN_MUFFLE_CUTOFF_HZ);
    assert!(closed.muffle_cutoff_hz < MAX_MUFFLE_CUTOFF_HZ);

    let toggled_off = scene.set_group_enabled(door_group, false);
    assert!(toggled_off > 0, "door triangles must be toggled");
    let open = tracer.trace_emitter(&scene, listener, emitter);
    assert!(
        open.occlusion_factor < closed.occlusion_factor,
        "opening door must reduce occlusion"
    );
    assert!(
        open.direct_transmission.average() > closed.direct_transmission.average(),
        "opening door must increase transmission"
    );
    assert!(
        open.muffle_cutoff_hz > closed.muffle_cutoff_hz,
        "opening door must raise low-pass cutoff"
    );

    // Re-enabling and translating the door out of the portal must also keep LOS open.
    assert_eq!(scene.set_group_enabled(door_group, true), toggled_off);
    assert!(scene.translate_group(door_group, Vec3::new(15.0, 0.0, 0.0)) > 0);
    let slid = tracer.trace_emitter(&scene, listener, emitter);
    assert!(slid.direct_transmission.average() > closed.direct_transmission.average());

    // Low-pass cutoff from transmission loss is strictly monotone non-increasing.
    let mut prev = f32::INFINITY;
    for loss in [0.0_f32, 0.2, 0.5, 0.8, 1.0] {
        let hz = compute_muffle_cutoff_from_loss(loss);
        assert!(hz.is_finite());
        assert!((MIN_MUFFLE_CUTOFF_HZ..=MAX_MUFFLE_CUTOFF_HZ).contains(&hz));
        assert!(hz <= prev);
        prev = hz;
    }
}

#[test]
fn early_reflections_energy_conservation_and_rt60_bounds() {
    for preset in MaterialPreset::ALL {
        let mat = preset.material();
        assert!(
            mat.is_energy_conserving(),
            "preset {} must conserve energy",
            preset.name()
        );
    }

    for (a, t) in [
        (0.8_f32, 0.8),
        (f32::NAN, 0.5),
        (f32::INFINITY, f32::NEG_INFINITY),
        (-1.0, 2.0),
    ] {
        let (ca, cr, ct) = conserve_energy_band(a, t);
        assert!(ca.is_finite() && cr.is_finite() && ct.is_finite());
        assert!((0.0..=1.0).contains(&ca));
        assert!((0.0..=1.0).contains(&cr));
        assert!((0.0..=1.0).contains(&ct));
        assert!(ca + cr + ct <= 1.0 + 1.0e-5);
    }

    let custom = AcousticMaterial::new(
        MaterialId(99),
        "Extreme",
        bevy_raytraced_audio::AcousticBands::new(f32::NAN, 0.9, 5.0),
        bevy_raytraced_audio::AcousticBands::new(2.0, -1.0, f32::INFINITY),
        bevy_raytraced_audio::AcousticBands::new(0.7, 0.7, 0.7),
        f32::NAN,
    );
    assert!(custom.is_energy_conserving());
    assert!(custom.thickness_m.is_finite() && custom.thickness_m > 0.0);

    let mut lib = MaterialLibrary::with_presets();
    lib.insert(custom);
    assert_eq!(lib.len(), MaterialPreset::ALL.len() + 1);

    let room_mesh = build_box_room(
        Vec3::ZERO,
        Vec3::new(10.0, 6.0, 10.0),
        MaterialPreset::Stone.id(),
        1,
    );
    let scene = AcousticScene::from_mesh(room_mesh);
    let cfg = AcousticConfig {
        reflection_rays: 128,
        max_bounces: MAX_REFLECTION_BOUNCES,
        max_early_taps: MAX_EARLY_REFLECTION_TAPS,
        max_surface_hits: 12,
        ..AcousticConfig::default()
    };
    let tracer = AcousticRaytracer::new(cfg).expect("valid config");
    let listener = ListenerPose::new(Vec3::new(-2.0, 1.5, 0.0), Vec3::RIGHT, Vec3::UP, Vec3::ZERO);
    let emitter = EmitterPose::new(42, Vec3::new(2.0, 1.5, 0.0));
    let frame = tracer.trace_frame(&scene, listener, &[emitter]);

    assert!(frame.surface_hits.len() <= 12);
    assert!(frame.surface_hits.len() <= MAX_SURFACE_HITS);
    let res = &frame.emitters[0];
    assert!(!res.early_reflections.is_empty());
    assert!(res.early_reflections.len() <= MAX_EARLY_REFLECTION_TAPS);
    for pair in res.early_reflections.windows(2) {
        assert!(pair[0].delay_s <= pair[1].delay_s);
    }
    for tap in &res.early_reflections {
        assert!((1..=MAX_REFLECTION_BOUNCES as u8).contains(&tap.bounce_count));
        assert!(tap.delay_s.is_finite() && tap.delay_s >= 0.0);
        assert!(tap.arrival_dir_local.is_finite());
        assert!(tap.gain.is_unit_finite());
    }

    for (vol, area, abs) in [
        (0.0_f32, 0.0, 0.0),
        (100.0, 100.0, 0.0),
        (100.0, 100.0, 1.0),
        (f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
        (1.0e12, 1.0, 1.0e-6),
    ] {
        let rt60 = compute_eyring_rt60_band(vol, area, abs);
        assert!(rt60.is_finite());
        assert!((MIN_RT60_S..=MAX_RT60_S).contains(&rt60));
    }
}

#[test]
fn non_finite_and_huge_inputs_stay_finite_across_raytracer_physics() {
    for d in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -50.0,
        0.0,
        1.0e20,
    ] {
        let delay = compute_propagation_delay_s(d);
        assert!(delay.is_finite() && delay >= 0.0);
        let gain = compute_distance_gain(d, f32::NAN);
        assert!(gain.is_finite() && (0.0..=1.0).contains(&gain));
        let air = compute_air_absorption(d);
        assert!(air.is_unit_finite());
        let cutoff = compute_muffle_cutoff_from_loss(d);
        assert!(
            cutoff.is_finite() && (MIN_MUFFLE_CUTOFF_HZ..=MAX_MUFFLE_CUTOFF_HZ).contains(&cutoff)
        );
    }

    // Supersonic Doppler shifts clamp safely to [0.5, 2.0].
    let fast_approach = compute_doppler_ratio(
        Vec3::new(10.0, 0.0, 0.0),
        Vec3::new(-SPEED_OF_SOUND_MPS * 3.0, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(SPEED_OF_SOUND_MPS * 3.0, 0.0, 0.0),
    );
    let fast_recede = compute_doppler_ratio(
        Vec3::new(10.0, 0.0, 0.0),
        Vec3::new(SPEED_OF_SOUND_MPS * 3.0, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(-SPEED_OF_SOUND_MPS * 3.0, 0.0, 0.0),
    );
    let nan_doppler = compute_doppler_ratio(
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(f32::NEG_INFINITY, 0.0, 0.0),
        Vec3::new(f32::NAN, 0.0, 0.0),
    );
    assert!(fast_approach.is_finite() && (0.5..=2.0).contains(&fast_approach));
    assert!(fast_recede.is_finite() && (0.5..=2.0).contains(&fast_recede));
    assert!(fast_approach > fast_recede);
    assert_eq!(nan_doppler, 1.0);

    let tracer = AcousticRaytracer::with_defaults();
    let scene = AcousticScene::from_mesh(build_box_room(
        Vec3::ZERO,
        Vec3::new(8.0, 4.0, 8.0),
        MaterialPreset::Wood.id(),
        1,
    ));
    let bad_listener = ListenerPose::new(
        Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(f32::INFINITY, 0.0, 0.0),
    );
    let bad_emitter = EmitterPose {
        id: 7,
        position: Vec3::new(1.0e20, f32::NAN, -1.0e20),
        velocity: Vec3::new(f32::NEG_INFINITY, 0.0, f32::NAN),
        source_gain: f32::NAN,
        is_outdoor_weather: true,
    };
    let frame = tracer.trace_frame(&scene, bad_listener, &[bad_emitter]);
    assert!(frame.room.room_volume_m3.is_finite());
    assert!(frame.room.mean_free_path_m.is_finite());
    assert!(frame.room.rt60_s.low.is_finite());
    assert!(frame.room.avg_absorption.is_unit_finite());
    assert!(frame.room.outdoor_factor.is_finite());
    let em = &frame.emitters[0];
    assert!(em.distance_m.is_finite());
    assert!(em.propagation_delay_s.is_finite());
    assert!(em.distance_gain.is_finite());
    assert!(em.air_absorption.is_unit_finite());
    assert!(em.direct_transmission.is_unit_finite());
    assert!(em.direct_gain.is_unit_finite());
    assert!(em.occlusion_factor.is_finite());
    assert!(em.muffle_cutoff_hz.is_finite());
    assert!(em.doppler_ratio.is_finite());
    assert!(em.arrival_dir_local.is_finite());
}

#[test]
fn trace_frame_is_bit_deterministic_and_binaural_bounds_hold() {
    let mut mesh = build_box_room(
        Vec3::ZERO,
        Vec3::new(12.0, 5.0, 10.0),
        MaterialPreset::Stone.id(),
        1,
    );
    mesh.append(build_wall_with_portal(PortalWallSpec {
        center: Vec3::ZERO,
        wall_width: 10.0,
        wall_height: 5.0,
        wall_thickness: 0.25,
        portal_offset_x: 1.0,
        portal_width: 1.8,
        portal_height: 2.4,
        wall_material: MaterialPreset::Concrete.id(),
        wall_group_id: 2,
        door_material: None,
        door_group_id: 3,
    }));
    let scene = AcousticScene {
        bvh: AcousticBvh::from_mesh(mesh),
        materials: MaterialLibrary::with_presets(),
    };
    let tracer = AcousticRaytracer::with_defaults();
    let listener = ListenerPose::new(
        Vec3::new(-1.0, 1.6, 3.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let emitters = [
        EmitterPose::new(1, Vec3::new(1.0, 1.6, -3.0)),
        EmitterPose::new(2, Vec3::new(-3.0, 1.6, 1.5)),
    ];

    let run_a = tracer.trace_frame(&scene, listener, &emitters);
    let run_b = tracer.trace_frame(&scene, listener, &emitters);
    assert_eq!(run_a, run_b);

    // Pure-integer ITD curve is monotone non-decreasing and bounded by MAX_HEADPHONE_ITD_US.
    let mut prev_itd = 0u16;
    for step in 0..=90 {
        let mdeg = step * 1_000;
        let itd = compute_clamped_itd_us_pure(mdeg);
        assert!(itd >= prev_itd);
        assert!(itd <= MAX_HEADPHONE_ITD_US);
        prev_itd = itd;
    }
    assert_eq!(
        compute_clamped_itd_us_pure(MAX_AZIMUTH_MDEG),
        MAX_HEADPHONE_ITD_US
    );
    assert_eq!(
        compute_clamped_itd_us_pure(MAX_AZIMUTH_MDEG + 50_000),
        MAX_HEADPHONE_ITD_US
    );

    // Pure-integer energy split handles u64::MAX without overflow.
    let split = compute_acoustic_energy_split_pure(u64::MAX, 3_333, 3_333)
        .expect("conserved split on u64::MAX");
    assert_eq!(
        u128::from(split.reflected_units)
            + u128::from(split.absorbed_units)
            + u128::from(split.transmitted_units),
        u128::from(u64::MAX)
    );
}
