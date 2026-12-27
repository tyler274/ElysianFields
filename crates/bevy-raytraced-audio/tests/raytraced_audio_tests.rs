//! Integration tests for `bevy-raytraced-audio`.

use bevy_raytraced_audio::{
    AcousticConfig, AcousticMesh, AcousticRaytracer, AcousticScene, EmitterPose, HallwayAxis,
    ListenerPose, MAX_EARLY_REFLECTION_TAPS, MAX_MUFFLE_CUTOFF_HZ, MIN_MUFFLE_CUTOFF_HZ,
    MaterialPreset, PortalWallSpec, RAYTRACED_AUDIO_KANI_HARNESS_COUNT, SPEED_OF_SOUND_MPS, Vec3,
    build_box_room, build_ground_plane, build_hallway, build_slab_wall, build_wall_with_portal,
    compute_air_absorption, compute_distance_gain, compute_doppler_ratio,
    compute_propagation_delay_s, kani_proofs,
};

#[test]
fn open_sky_has_high_outdoor_factor_and_short_rt60() {
    let scene = AcousticScene::empty();
    let tracer = AcousticRaytracer::with_defaults();
    let listener = ListenerPose::new(
        Vec3::new(0.0, 1.7, 0.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let room = tracer.probe_room(&scene, listener.position);

    assert!(
        (room.outdoor_factor - 1.0).abs() < 1.0e-4,
        "expected open sky outdoor_factor ~ 1.0, got {}",
        room.outdoor_factor
    );
    assert!(
        room.rt60_s.low <= 0.06 && room.rt60_s.mid <= 0.06 && room.rt60_s.high <= 0.06,
        "expected very short open sky RT60, got {:?}",
        room.rt60_s
    );

    // Ground plane alone should still show substantial outdoor sky miss ratio (~0.5).
    let outdoor_ground = AcousticScene::from_mesh(build_ground_plane(
        Vec3::ZERO,
        200.0,
        200.0,
        MaterialPreset::Stone.id(),
        1,
    ));
    let ground_room = tracer.probe_room(&outdoor_ground, listener.position);
    assert!(
        ground_room.outdoor_factor > 0.4 && ground_room.outdoor_factor < 0.65,
        "expected half-sky outdoor factor on ground plane, got {}",
        ground_room.outdoor_factor
    );
}

#[test]
fn small_stone_room_vs_large_cathedral_volume_and_rt60() {
    let tracer = AcousticRaytracer::with_defaults();
    let listener = ListenerPose::new(Vec3::ZERO, Vec3::FORWARD, Vec3::UP, Vec3::ZERO);

    let small = AcousticScene::from_mesh(build_box_room(
        Vec3::ZERO,
        Vec3::new(4.0, 3.0, 4.0),
        MaterialPreset::Stone.id(),
        1,
    ));
    let cathedral = AcousticScene::from_mesh(build_box_room(
        Vec3::ZERO,
        Vec3::new(20.0, 12.0, 16.0),
        MaterialPreset::Stone.id(),
        1,
    ));

    let r_small = tracer.probe_room(&small, listener.position);
    let r_cath = tracer.probe_room(&cathedral, listener.position);

    assert!(
        r_small.outdoor_factor < 1.0e-3 && r_cath.outdoor_factor < 1.0e-3,
        "closed rooms must have outdoor_factor 0"
    );
    assert!(
        r_cath.room_volume_m3 > r_small.room_volume_m3 * 10.0,
        "cathedral volume ({}) should dwarf small room ({})",
        r_cath.room_volume_m3,
        r_small.room_volume_m3
    );
    assert!(
        r_cath.rt60_s.high > r_small.rt60_s.high,
        "cathedral high-band RT60 ({}) should exceed small stone room ({})",
        r_cath.rt60_s.high,
        r_small.rt60_s.high
    );
    println!(
        "small_stone: vol={:.1}m3 mfp={:.2}m rt60=({:.2},{:.2},{:.2})s outdoor={:.2}",
        r_small.room_volume_m3,
        r_small.mean_free_path_m,
        r_small.rt60_s.low,
        r_small.rt60_s.mid,
        r_small.rt60_s.high,
        r_small.outdoor_factor
    );
    println!(
        "cathedral:   vol={:.1}m3 mfp={:.2}m rt60=({:.2},{:.2},{:.2})s outdoor={:.2}",
        r_cath.room_volume_m3,
        r_cath.mean_free_path_m,
        r_cath.rt60_s.low,
        r_cath.rt60_s.mid,
        r_cath.rt60_s.high,
        r_cath.outdoor_factor
    );
}

#[test]
fn carpet_room_has_shorter_high_band_rt60_than_stone_room() {
    let tracer = AcousticRaytracer::with_defaults();
    let pos = Vec3::ZERO;
    let size = Vec3::new(6.0, 4.0, 6.0);

    let stone = AcousticScene::from_mesh(build_box_room(pos, size, MaterialPreset::Stone.id(), 1));
    let carpet =
        AcousticScene::from_mesh(build_box_room(pos, size, MaterialPreset::Carpet.id(), 1));

    let r_stone = tracer.probe_room(&stone, pos);
    let r_carpet = tracer.probe_room(&carpet, pos);

    assert!(
        r_carpet.rt60_s.high < r_stone.rt60_s.high * 0.25,
        "carpet high-band RT60 ({}) should be dramatically shorter than stone ({})",
        r_carpet.rt60_s.high,
        r_stone.rt60_s.high
    );
    assert!(
        r_carpet.rt60_s.high < r_carpet.rt60_s.low,
        "carpet should damp high frequencies more strongly than low frequencies"
    );
    println!(
        "carpet_room: rt60=({:.2},{:.2},{:.2})s vs stone_room: ({:.2},{:.2},{:.2})s",
        r_carpet.rt60_s.low,
        r_carpet.rt60_s.mid,
        r_carpet.rt60_s.high,
        r_stone.rt60_s.low,
        r_stone.rt60_s.mid,
        r_stone.rt60_s.high
    );
}

#[test]
fn concrete_wall_occlusion_vs_open_los_and_portal_diffraction() {
    let tracer = AcousticRaytracer::with_defaults();
    let listener = ListenerPose::new(
        Vec3::new(0.0, 1.5, 4.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let emitter = EmitterPose::new(7, Vec3::new(0.0, 1.5, -4.0));

    // Open LOS
    let open_scene = AcousticScene::empty();
    let open_res = tracer.trace_emitter(&open_scene, listener, emitter);

    // Wide solid concrete wall resting on a floor blocking direct path and probes
    let mut solid_mesh = build_slab_wall(
        Vec3::new(0.0, 8.0, 0.0),
        Vec3::new(24.0, 16.0, 0.4),
        MaterialPreset::Concrete.id(),
        10,
    );
    solid_mesh.append(build_ground_plane(
        Vec3::ZERO,
        30.0,
        30.0,
        MaterialPreset::Concrete.id(),
        11,
    ));
    let solid_scene = AcousticScene::from_mesh(solid_mesh);
    let solid_res = tracer.trace_emitter(&solid_scene, listener, emitter);

    // Same wall on a floor with an open doorway portal offset 1.8m from direct LOS
    let mut portal_mesh = build_wall_with_portal(PortalWallSpec {
        center: Vec3::new(0.0, 8.0, 0.0),
        wall_width: 24.0,
        wall_height: 16.0,
        wall_thickness: 0.4,
        portal_offset_x: 1.8,
        portal_width: 1.6,
        portal_height: 3.5,
        wall_material: MaterialPreset::Concrete.id(),
        wall_group_id: 10,
        door_material: None,
        door_group_id: 20,
    });
    portal_mesh.append(build_ground_plane(
        Vec3::ZERO,
        30.0,
        30.0,
        MaterialPreset::Concrete.id(),
        11,
    ));
    let portal_scene = AcousticScene::from_mesh(portal_mesh);
    let portal_res = tracer.trace_emitter(&portal_scene, listener, emitter);

    assert!(open_res.occlusion_factor < 0.01);
    assert!(open_res.muffle_cutoff_hz >= MAX_MUFFLE_CUTOFF_HZ - 1.0);

    assert!(
        solid_res.direct_transmission.high < 0.01,
        "concrete should block HF transmission, got {}",
        solid_res.direct_transmission.high
    );
    assert!(
        solid_res.muffle_cutoff_hz < open_res.muffle_cutoff_hz * 0.1,
        "solid concrete cutoff ({}) should be far below open LOS ({})",
        solid_res.muffle_cutoff_hz,
        open_res.muffle_cutoff_hz
    );
    assert!(
        solid_res.muffle_cutoff_hz >= MIN_MUFFLE_CUTOFF_HZ,
        "cutoff must stay above floor"
    );

    assert!(
        portal_res.diffraction_gain.low > solid_res.diffraction_gain.low + 0.2,
        "portal doorway diffraction ({:?}) should greatly exceed solid wall ({:?})",
        portal_res.diffraction_gain,
        solid_res.diffraction_gain
    );
    assert!(
        portal_res.muffle_cutoff_hz > solid_res.muffle_cutoff_hz,
        "portal diffraction cutoff ({}) should be brighter than solid concrete ({})",
        portal_res.muffle_cutoff_hz,
        solid_res.muffle_cutoff_hz
    );
    println!(
        "occlusion: open_hz={:.0} portal_hz={:.0} (diff_low={:.3}) solid_hz={:.0} (trans_high={:.5})",
        open_res.muffle_cutoff_hz,
        portal_res.muffle_cutoff_hz,
        portal_res.diffraction_gain.low,
        solid_res.muffle_cutoff_hz,
        solid_res.direct_transmission.high
    );
}

#[test]
fn dynamic_door_toggle_updates_occlusion_immediately() {
    let tracer = AcousticRaytracer::with_defaults();
    let listener = ListenerPose::new(
        Vec3::new(0.0, 1.5, 4.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let emitter = EmitterPose::new(1, Vec3::new(0.0, 1.5, -4.0));
    let door_group = 42;

    let mut scene = AcousticScene::from_mesh(build_wall_with_portal(PortalWallSpec {
        center: Vec3::new(0.0, 4.0, 0.0),
        wall_width: 16.0,
        wall_height: 8.0,
        wall_thickness: 0.3,
        portal_offset_x: 0.0,
        portal_width: 1.8,
        portal_height: 3.0,
        wall_material: MaterialPreset::Concrete.id(),
        wall_group_id: 1,
        door_material: Some(MaterialPreset::Wood.id()),
        door_group_id: door_group,
    }));

    let closed = tracer.trace_emitter(&scene, listener, emitter);
    assert!(closed.occlusion_factor > 0.7);

    let toggled = scene.set_group_enabled(door_group, false);
    assert!(toggled > 0);
    let open = tracer.trace_emitter(&scene, listener, emitter);
    assert!(
        open.occlusion_factor < 0.05,
        "opening door must immediately clear LOS, got occlusion={}",
        open.occlusion_factor
    );
    assert!(open.muffle_cutoff_hz > closed.muffle_cutoff_hz);

    // Close again by re-enabling the group
    let _ = scene.set_group_enabled(door_group, true);
    let reclosed = tracer.trace_emitter(&scene, listener, emitter);
    assert!(reclosed.occlusion_factor > 0.7);

    // Sliding door translation + BVH refit also clears LOS
    let _ = scene.translate_group(door_group, Vec3::new(5.0, 0.0, 0.0));
    let slid_open = tracer.trace_emitter(&scene, listener, emitter);
    assert!(slid_open.occlusion_factor < 0.05);
}

#[test]
fn early_reflection_taps_sorted_capped_and_surface_hits_populated() {
    let mut mesh = AcousticMesh::new();
    mesh.append(build_box_room(
        Vec3::ZERO,
        Vec3::new(10.0, 5.0, 10.0),
        MaterialPreset::Stone.id(),
        1,
    ));
    mesh.append(build_hallway(
        Vec3::new(0.0, 0.0, -8.0),
        3.0,
        3.5,
        6.0,
        HallwayAxis::Z,
        MaterialPreset::Wood.id(),
        2,
    ));
    let scene = AcousticScene::from_mesh(mesh);
    let config = AcousticConfig {
        reflection_rays: 96,
        max_bounces: 4,
        max_early_taps: MAX_EARLY_REFLECTION_TAPS,
        ..AcousticConfig::default()
    };
    let tracer = AcousticRaytracer::new(config).expect("valid config");
    let listener = ListenerPose::new(
        Vec3::new(-1.5, 1.5, 2.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let emitter = EmitterPose::new(99, Vec3::new(2.0, 1.5, -2.0));

    let frame = tracer.trace_frame(&scene, listener, &[emitter]);
    let res = &frame.emitters[0];

    assert!(
        !res.early_reflections.is_empty(),
        "enclosed stone room must produce early reflections"
    );
    assert!(res.early_reflections.len() <= MAX_EARLY_REFLECTION_TAPS);
    for pair in res.early_reflections.windows(2) {
        assert!(
            pair[0].delay_s <= pair[1].delay_s,
            "early reflections must be sorted by ascending delay_s"
        );
    }
    for tap in &res.early_reflections {
        assert!(tap.bounce_count >= 1 && tap.bounce_count <= 4);
        assert!(tap.gain.is_unit_finite());
        assert!(tap.arrival_dir_local.is_finite());
    }
    assert!(
        !res.surface_hits.is_empty() && !frame.surface_hits.is_empty(),
        "Deaf/HoH surface hits must be populated"
    );
    for hit in &frame.surface_hits {
        assert!(hit.position.is_finite() && hit.normal.is_finite());
        assert!((0.0..=1.0).contains(&hit.intensity));
        assert_eq!(hit.source_id, 99);
    }
}

#[test]
fn propagation_physics_air_absorption_and_doppler() {
    let near = 1.0;
    let far = 50.0;
    assert!((compute_propagation_delay_s(SPEED_OF_SOUND_MPS) - 1.0).abs() < 1.0e-5);
    assert!(compute_propagation_delay_s(far) > compute_propagation_delay_s(near));
    assert!(compute_distance_gain(far, 1.0) < compute_distance_gain(near, 1.0));

    let air_far = compute_air_absorption(far);
    assert!(
        air_far.high < air_far.mid && air_far.mid < air_far.low,
        "high frequencies must roll off faster over distance: {:?}",
        air_far
    );

    let l_pos = Vec3::ZERO;
    let e_pos = Vec3::new(20.0, 0.0, 0.0);
    let approaching = compute_doppler_ratio(e_pos, Vec3::new(-25.0, 0.0, 0.0), l_pos, Vec3::ZERO);
    let receding = compute_doppler_ratio(e_pos, Vec3::new(25.0, 0.0, 0.0), l_pos, Vec3::ZERO);
    let stationary = compute_doppler_ratio(e_pos, Vec3::ZERO, l_pos, Vec3::ZERO);

    assert!(approaching > 1.05, "approaching doppler={approaching}");
    assert!(receding < 0.95, "receding doppler={receding}");
    assert!((stationary - 1.0).abs() < 1.0e-6);
}

#[test]
fn all_nine_presets_conserve_energy_and_kani_helpers_hold() {
    assert_eq!(RAYTRACED_AUDIO_KANI_HARNESS_COUNT, 5);
    assert_eq!(MaterialPreset::ALL.len(), 9);
    for preset in MaterialPreset::ALL {
        let mat = preset.material();
        assert!(
            mat.is_energy_conserving(),
            "preset {} must conserve energy",
            preset.name()
        );
    }

    // Exercise all 5 pure-Rust Kani invariant helpers across extreme edge cases.
    let (_a, _r, _t, ok_e1) = kani_proofs::check_energy_conservation_3band(
        [0.8, 1.5, f32::NAN],
        [0.9, 0.7, f32::INFINITY],
    );
    assert!(ok_e1);

    let (_rt_a, ok_rt_a) = kani_proofs::check_rt60_bounds(0.0, 0.0, 0.5);
    let (_rt_b, ok_rt_b) = kani_proofs::check_rt60_bounds(50_000.0, 500.0, 0.0);
    let (_rt_c, ok_rt_c) = kani_proofs::check_rt60_bounds(64.0, 96.0, 1.0);
    assert!(ok_rt_a && ok_rt_b && ok_rt_c);

    assert!(kani_proofs::check_outdoor_factor_bounds(0, 0).1);
    assert!(kani_proofs::check_outdoor_factor_bounds(120, 96).1);
    assert!(kani_proofs::check_outdoor_factor_bounds(48, 96).1);

    assert!(kani_proofs::check_propagation_monotonicity(0.0, 100.0, 1.0));
    assert!(kani_proofs::check_propagation_monotonicity(
        f32::NAN,
        f32::INFINITY,
        0.0
    ));

    assert!(kani_proofs::check_muffle_cutoff_monotonicity(0.0, 1.0));
    assert!(kani_proofs::check_muffle_cutoff_monotonicity(0.25, 0.75));
}
