//! Unit and headless-ECS integration tests for refined targeting arc clearance,
//! combat lunge/recoil easing, commander halo & crystal animation bounds,
//! shockwave ring decay curves, reduced-motion `0 ms` snapping, and extreme finite invariants.

use std::f32::consts::TAU;

use ef_arena_table_ux::{AnimClipState, ModelLodTier, TacticalClarityMode};
use ef_bevy_table_3d::fx_math::{
    COMMANDER_HALO_EMISSIVE_MAX, COMMANDER_HALO_EMISSIVE_MIN, COMMANDER_HALO_PULSE_AMPLITUDE,
    COMMANDER_HALO_SPIN_RATE_RAD, CombatLungeKind, CombatLungeState, HOLO_CRYSTAL_BOB_AMPLITUDE,
    HOLO_CRYSTAL_SPIN_X_RATE_RAD, HOLO_CRYSTAL_SPIN_Y_RATE_RAD, MIN_TARGETING_ARC_CLEARANCE,
    SHOCKWAVE_MAX_ALPHA, ShockwaveRingSpec, TARGETING_ARC_ENDPOINT_SNAP_LIFT,
    TARGETING_ARC_MAX_APEX, TargetingArcStyle, advance_bounded_angle, combat_lunge_punch_curve,
    compute_targeting_arc_controls, ease_in_out_cubic, ease_in_quad, ease_out_expo,
    evaluate_cubic_bezier_3d, evaluate_cubic_bezier_tangent_3d, motion_scale_factor,
    sample_commander_halo, sample_holo_crystal, sample_targeting_arc, sanitize_dt_secs,
    sanitize_world_coord, shockwave_inner_ring_sample, shockwave_ring_alpha,
    shockwave_ring_progress, shockwave_ring_radius, targeting_arc_apex,
    targeting_arc_endpoint_chevron, targeting_arc_min_interior_clearance, wrap_phase_radians,
};
use ef_bevy_table_3d::{
    Card3dEntity, ClarityTransitionState, CommanderCameraRig, HeroRigController, RuntimeTimeStep,
    SwarmClusterTransform, build_headless_tabletop_3d_app,
};
use ef_mtg_rules::ObjectId;

fn assert_vec3_finite(v: [f32; 3], label: &str) {
    assert!(
        v[0].is_finite() && v[1].is_finite() && v[2].is_finite(),
        "{label} must be finite, got {v:?}"
    );
}

#[test]
fn targeting_arcs_clear_adjacent_card_faces_and_keep_steep_endpoint_tangents() {
    let styles = [
        TargetingArcStyle::Attack,
        TargetingArcStyle::Block,
        TargetingArcStyle::Target,
        TargetingArcStyle::Spell,
    ];
    let chords = [
        ([0.0, 0.12, 0.0], [1.0, 0.12, 0.0]),   // adjacent card slab
        ([0.0, 0.12, 3.0], [0.0, 0.12, -3.5]),  // cross-table combat lane
        ([-4.8, 0.12, -2.6], [4.8, 0.45, 2.0]), // uphill diagonal Commander chord
        ([2.0, 0.85, 1.0], [-2.0, 0.12, -1.0]), // downhill stack-to-board chord
    ];

    for style in styles {
        for (start, end) in chords {
            let apex = targeting_arc_apex(style, start, end);
            assert!(apex.is_finite());
            assert!(apex <= TARGETING_ARC_MAX_APEX);
            assert!(apex >= MIN_TARGETING_ARC_CLEARANCE + 0.50);

            let (c0, c1) = compute_targeting_arc_controls(start, end, apex);
            assert_vec3_finite(c0, "c0");
            assert_vec3_finite(c1, "c1");
            assert!(
                c0[1] >= start[1] + TARGETING_ARC_ENDPOINT_SNAP_LIFT - 1.0e-5,
                "start tangent must snap upward for {style:?}: c0={c0:?}, start={start:?}"
            );
            assert!(
                c1[1] >= end[1] + TARGETING_ARC_ENDPOINT_SNAP_LIFT - 1.0e-5,
                "end tangent must snap upward for {style:?}: c1={c1:?}, end={end:?}"
            );

            let pts = sample_targeting_arc(style, start, end, 24);
            assert_eq!(pts.len(), 25);
            for (i, &pt) in pts.iter().enumerate() {
                assert_vec3_finite(pt, &format!("{style:?} sample {i}"));
            }
            let first = pts[0];
            let last = pts[pts.len() - 1];
            for axis in 0..3 {
                assert!((first[axis] - start[axis]).abs() < 1.0e-5);
                assert!((last[axis] - end[axis]).abs() < 1.0e-5);
            }

            let base_y = start[1].min(end[1]);
            let min_clear = targeting_arc_min_interior_clearance(&pts, base_y);
            assert!(
                min_clear > 0.08,
                "{style:?} chord {start:?}->{end:?} clipped plane: min_clear={min_clear}"
            );
            let mid_y = pts[pts.len() / 2][1];
            assert!(
                mid_y >= start[1].max(end[1]) + MIN_TARGETING_ARC_CLEARANCE,
                "{style:?} midpoint too flat: mid_y={mid_y}, max_end={}",
                start[1].max(end[1])
            );

            let (left, right) = targeting_arc_endpoint_chevron(start, end, c0, c1, 0.32, 0.16);
            assert_vec3_finite(left, "chevron left");
            assert_vec3_finite(right, "chevron right");
            let lr_dist_sq = (left[0] - right[0]).powi(2)
                + (left[1] - right[1]).powi(2)
                + (left[2] - right[2]).powi(2);
            assert!(lr_dist_sq > 0.05, "arrowhead chevron must have width");
        }
    }
}

#[test]
fn self_targeting_zero_length_arc_forms_non_degenerate_lateral_loop() {
    let origin = [1.5, 0.2, -0.5];
    let pts = sample_targeting_arc(TargetingArcStyle::Target, origin, origin, 16);
    let max_lateral_dx = pts
        .iter()
        .map(|p| (p[0] - origin[0]).abs())
        .fold(0.0_f32, f32::max);
    let max_lift = pts.iter().map(|p| p[1] - origin[1]).fold(0.0_f32, f32::max);
    assert!(
        max_lateral_dx > 0.25,
        "self-target arc must bow laterally instead of collapsing: {max_lateral_dx}"
    );
    assert!(
        max_lift > MIN_TARGETING_ARC_CLEARANCE,
        "self-target arc must lift clearly above card: {max_lift}"
    );
}

#[test]
fn combat_lunge_punch_curve_and_reduced_motion_snap_behave_cleanly() {
    for kind in [CombatLungeKind::Attack, CombatLungeKind::Block] {
        assert_eq!(combat_lunge_punch_curve(0.0, kind), 0.0);
        assert_eq!(combat_lunge_punch_curve(1.0, kind), 0.0);
        assert!((combat_lunge_punch_curve(0.5, kind) - 1.0).abs() < 1.0e-5);
        for step in 0..=100 {
            let t = (step as f32) / 100.0;
            let v = combat_lunge_punch_curve(t, kind);
            assert!(v.is_finite() && (0.0..=1.0).contains(&v));
        }
    }

    // Attack curve accelerates snappily into contact (at t=0.25, punch < 0.5) and rebounds crisply.
    let atk_approach = combat_lunge_punch_curve(0.25, CombatLungeKind::Attack);
    let atk_recoil = combat_lunge_punch_curve(0.75, CombatLungeKind::Attack);
    assert!(atk_approach < 0.40, "expected crisp windup: {atk_approach}");
    assert!(
        atk_recoil < atk_approach,
        "expected faster initial rebound off impact than approach"
    );

    // Recoil scale stays strictly bounded and returns to exact 1.0 at rest.
    let mut lunge =
        CombatLungeState::new(CombatLungeKind::Attack, [0.0, 0.0, 2.0], [0.0, 0.0, -2.0]);
    assert_eq!(lunge.sample_recoil_scale(), 1.0);
    assert_eq!(lunge.sample_pitch_radians(), 0.0);
    for _ in 0..25 {
        let _ = lunge.tick(0.02);
        let scale = lunge.sample_recoil_scale();
        assert!(scale.is_finite() && (0.94..=1.08).contains(&scale));
        assert_vec3_finite(lunge.sample_offset(), "lunge offset");
        assert!(lunge.sample_pitch_radians().is_finite());
    }
    assert!(lunge.is_finished());
    assert_eq!(lunge.sample_offset(), [0.0, 0.0, 0.0]);
    assert_eq!(lunge.sample_pitch_radians(), 0.0);
    assert_eq!(lunge.sample_recoil_scale(), 1.0);

    // Reduced-motion 0 ms snap finishes immediately and emits impact burst exactly once.
    let mut rm_lunge =
        CombatLungeState::new(CombatLungeKind::Attack, [0.0, 0.0, 2.0], [0.0, 0.0, -2.0]);
    assert!(rm_lunge.tick_with_reduced_motion(0.0, true));
    assert!(rm_lunge.is_finished());
    assert_eq!(rm_lunge.progress, 1.0);
    assert!(!rm_lunge.tick_with_reduced_motion(0.0, true));
    assert_eq!(rm_lunge.sample_offset(), [0.0, 0.0, 0.0]);
    assert_eq!(motion_scale_factor(true), 0.0);
    assert_eq!(motion_scale_factor(false), 1.0);
}

#[test]
fn commander_halo_and_holo_crystal_are_bounded_deterministic_and_honor_reduced_motion() {
    let mut halo_angle = 0.0;
    let mut crystal_yaw = 0.0;
    let mut crystal_pitch = 0.0;
    let dt = 1.0 / 60.0;

    for tick in 0..600 {
        let t = (tick as f32) * dt;
        let h1 = sample_commander_halo(t, 1.0, false, false);
        let h2 = sample_commander_halo(t, 1.0, false, false);
        assert_eq!(h1, h2, "deterministic halo sample");
        assert!(h1.visible);
        assert!(
            h1.scale_xz >= 1.0 - COMMANDER_HALO_PULSE_AMPLITUDE - 1.0e-6
                && h1.scale_xz <= 1.0 + COMMANDER_HALO_PULSE_AMPLITUDE + 1.0e-6
        );
        assert!(
            h1.emissive_intensity >= COMMANDER_HALO_EMISSIVE_MIN
                && h1.emissive_intensity <= COMMANDER_HALO_EMISSIVE_MAX
        );
        assert!((0.0..TAU).contains(&h1.yaw_radians));

        let c1 = sample_holo_crystal(t, 0.75, 1.4, 1.0, false, false);
        let c2 = sample_holo_crystal(t, 0.75, 1.4, 1.0, false, false);
        assert_eq!(c1, c2, "deterministic crystal sample");
        assert!(c1.visible);
        assert!(
            c1.height_offset >= 1.4 - HOLO_CRYSTAL_BOB_AMPLITUDE - 1.0e-6
                && c1.height_offset <= 1.4 + HOLO_CRYSTAL_BOB_AMPLITUDE + 1.0e-6
        );
        assert!((0.0..TAU).contains(&c1.yaw_radians));
        assert!((0.0..TAU).contains(&c1.pitch_radians));

        halo_angle = advance_bounded_angle(halo_angle, COMMANDER_HALO_SPIN_RATE_RAD, dt, false);
        crystal_yaw = advance_bounded_angle(crystal_yaw, HOLO_CRYSTAL_SPIN_Y_RATE_RAD, dt, false);
        crystal_pitch =
            advance_bounded_angle(crystal_pitch, HOLO_CRYSTAL_SPIN_X_RATE_RAD, dt, false);
        assert!((0.0..TAU).contains(&halo_angle));
        assert!((0.0..TAU).contains(&crystal_yaw));
        assert!((0.0..TAU).contains(&crystal_pitch));
    }

    // Flat overlay hides both indicators when flattened to zero elevation.
    assert!(!sample_commander_halo(1.2, 0.0, true, false).visible);
    assert!(!sample_holo_crystal(1.2, 0.5, 1.4, 0.0, true, false).visible);

    // Reduced motion yields static calm poses with zero oscillation or spin.
    let h_rm_a = sample_commander_halo(0.0, 1.0, false, true);
    let h_rm_b = sample_commander_halo(12.5, 1.0, false, true);
    assert_eq!(h_rm_a, h_rm_b);
    assert_eq!(h_rm_a.scale_xz, 1.0);
    assert_eq!(h_rm_a.yaw_radians, 0.0);
    assert_eq!(h_rm_a.emissive_intensity, 1.0);

    let c_rm_a = sample_holo_crystal(0.0, 2.0, 1.4, 0.8, false, true);
    let c_rm_b = sample_holo_crystal(9.0, 2.0, 1.4, 0.8, false, true);
    assert_eq!(c_rm_a, c_rm_b);
    assert!((c_rm_a.height_offset - 1.4 * 0.8).abs() < 1.0e-6);
    assert_eq!(c_rm_a.yaw_radians, 0.0);
    assert_eq!(c_rm_a.pitch_radians, 0.0);
    assert_eq!(
        advance_bounded_angle(2.5, COMMANDER_HALO_SPIN_RATE_RAD, 0.1, true),
        0.0
    );
}

#[test]
fn shockwave_ring_decay_expands_monotonically_fades_to_zero_and_snaps_under_reduced_motion() {
    let spec = ShockwaveRingSpec {
        start_radius: 0.25,
        end_radius: 1.85,
        duration_secs: 0.45,
    };

    let mut prev_r = -1.0_f32;
    let mut prev_a = 1.0_f32;
    for step in 0..=45 {
        let age = (step as f32) * 0.01;
        let (r, a) = spec.sample_outer(age, false);
        let (ir, ia) = spec.sample_inner(age, false);
        assert!(r.is_finite() && a.is_finite() && ir.is_finite() && ia.is_finite());
        assert!(r >= prev_r - 1.0e-6, "radius must grow monotonically");
        assert!(a <= prev_a + 1.0e-6, "alpha must decay monotonically");
        assert!((0.0..=SHOCKWAVE_MAX_ALPHA).contains(&a));
        assert!(ir >= 0.08 && ir <= r + 1.0e-5);
        assert!(ia <= a + 1.0e-6);
        prev_r = r;
        prev_a = a;
    }

    assert!((spec.sample_outer(0.0, false).1 - SHOCKWAVE_MAX_ALPHA).abs() < 1.0e-6);
    assert!((spec.sample_outer(0.45, false).0 - 1.85).abs() < 1.0e-5);
    assert_eq!(spec.sample_outer(0.45, false).1, 0.0);
    assert_eq!(spec.sample_outer(10.0, false).1, 0.0);

    // Reduced motion resolves instantly to resting invisible ring.
    assert_eq!(spec.sample_outer(0.0, true), (1.85, 0.0));
    assert_eq!(
        spec.sample_inner(0.0, true),
        ((1.85 * 0.72_f32).max(0.08), 0.0)
    );
}

#[test]
fn extreme_dt_and_coordinates_produce_zero_nan_or_inf_across_all_samplers() {
    let extremes = [
        0.0_f32,
        -0.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        1.0e20,
        -1.0e20,
    ];

    for &x in &extremes {
        assert!(sanitize_dt_secs(x).is_finite() && sanitize_dt_secs(x) >= 0.0);
        assert!(wrap_phase_radians(x).is_finite() && (0.0..TAU).contains(&wrap_phase_radians(x)));
        assert!(ease_in_quad(x).is_finite() && (0.0..=1.0).contains(&ease_in_quad(x)));
        assert!(ease_out_expo(x).is_finite() && (0.0..=1.0).contains(&ease_out_expo(x)));
        assert!(ease_in_out_cubic(x).is_finite() && (0.0..=1.0).contains(&ease_in_out_cubic(x)));
        assert!(combat_lunge_punch_curve(x, CombatLungeKind::Attack).is_finite());
        assert!(combat_lunge_punch_curve(x, CombatLungeKind::Block).is_finite());
        assert!(shockwave_ring_progress(x, x).is_finite());
        assert!(shockwave_ring_radius(x, x, x, x).is_finite());
        assert!(shockwave_ring_alpha(x, x).is_finite());
        let (ir, ia) = shockwave_inner_ring_sample(x, x, x, x);
        assert!(ir.is_finite() && ia.is_finite());

        let v = [x, x, x];
        let sv = sanitize_world_coord(v);
        assert_vec3_finite(sv, "sanitize_world_coord");

        let apex = targeting_arc_apex(TargetingArcStyle::Spell, v, [-x, x, -x]);
        assert!(apex.is_finite());
        let (c0, c1) = compute_targeting_arc_controls(v, [-x, x, -x], apex);
        assert_vec3_finite(c0, "extreme c0");
        assert_vec3_finite(c1, "extreme c1");
        assert_vec3_finite(
            evaluate_cubic_bezier_3d(v, c0, c1, [-x, x, -x], x),
            "extreme bezier",
        );
        assert_vec3_finite(
            evaluate_cubic_bezier_tangent_3d(v, c0, c1, [-x, x, -x], x),
            "extreme bezier tangent",
        );
        let (cl, cr) = targeting_arc_endpoint_chevron(v, [-x, x, -x], c0, c1, x, x);
        assert_vec3_finite(cl, "extreme chevron left");
        assert_vec3_finite(cr, "extreme chevron right");

        let halo = sample_commander_halo(x, x, false, false);
        assert!(
            halo.scale_xz.is_finite()
                && halo.yaw_radians.is_finite()
                && halo.emissive_intensity.is_finite()
        );
        let crystal = sample_holo_crystal(x, x, x, x, false, false);
        assert!(
            crystal.height_offset.is_finite()
                && crystal.yaw_radians.is_finite()
                && crystal.pitch_radians.is_finite()
        );

        let mut lunge = CombatLungeState {
            kind: CombatLungeKind::Attack,
            origin: v,
            target: [-x, x, -x],
            progress: x,
            duration_secs: x,
            peak_height: x,
            impact_emitted: false,
        };
        let _ = lunge.tick(x);
        assert_vec3_finite(lunge.impact_point(), "extreme lunge impact_point");
        assert_vec3_finite(lunge.sample_offset(), "extreme lunge offset");
        assert!(lunge.sample_pitch_radians().is_finite());
        assert!(lunge.sample_recoil_scale().is_finite());
    }
}

#[test]
fn ecs_systems_snap_in_zero_ms_under_reduced_motion_and_stay_finite_on_extreme_dt() {
    let mut app = build_headless_tabletop_3d_app();
    let entity = app
        .world_mut()
        .spawn((
            Card3dEntity {
                object_id: ObjectId(42),
                cluster_id: 1,
                lod_tier: ModelLodTier::Hero3dFull,
                path_aura_id: Some("preservation".to_owned()),
            },
            HeroRigController {
                anim_clip: AnimClipState::SummonEntry,
                clip_time_secs: 0.0,
                cloth_hair_lod_active: true,
                vfx_aura_active: true,
                rig_priority_score: 100,
            },
            SwarmClusterTransform {
                cluster_id: 1,
                count: 1,
                badge_label: "x1".to_owned(),
                current_pos: [-3.0, 0.0, 2.0],
                target_pos: [2.5, 0.0, -1.5],
                current_elevation: 1.0,
                target_elevation: 0.0,
                current_opacity: 1.0,
                target_opacity: 0.2,
                split_anim_progress: 0.0,
            },
        ))
        .id();

    {
        let mut clarity = app.world_mut().resource_mut::<ClarityTransitionState>();
        clarity.active_mode = TacticalClarityMode::TacticalFlatOverlay;
        clarity.progress = 0.0;
        clarity.transition_duration_secs = 0.0; // reduced motion (0 ms)

        let mut cam = app.world_mut().resource_mut::<CommanderCameraRig>();
        cam.current_eye = [0.0, 9.5, 11.0];
        cam.target_eye = [4.0, 6.0, 8.0];
        cam.current_look_at = [0.0, 0.0, 0.0];
        cam.target_look_at = [2.0, 0.5, -1.0];

        app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.0;
    }

    app.update();

    let clarity = app.world().resource::<ClarityTransitionState>();
    assert_eq!(clarity.progress, 1.0);
    let tf = app.world().get::<SwarmClusterTransform>(entity).unwrap();
    assert_eq!(tf.current_pos, [2.5, 0.0, -1.5]);
    assert_eq!(tf.current_elevation, 0.0);
    assert_eq!(tf.current_opacity, 0.2);
    assert_eq!(tf.split_anim_progress, 1.0);

    let cam = app.world().resource::<CommanderCameraRig>();
    assert_eq!(cam.current_eye, [4.0, 6.0, 8.0]);
    assert_eq!(cam.current_look_at, [2.0, 0.5, -1.0]);

    let rig = app.world().get::<HeroRigController>(entity).unwrap();
    assert!(rig.clip_time_secs > 0.0, "non-looping clip snaps to end");

    // Now inject NaN / Inf / negative / huge dt with normal transition duration and corrupted fields.
    {
        let mut clarity = app.world_mut().resource_mut::<ClarityTransitionState>();
        clarity.transition_duration_secs = 0.15;
        clarity.progress = f32::NAN;

        let mut cam = app.world_mut().resource_mut::<CommanderCameraRig>();
        cam.current_eye = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        cam.damping = f32::NAN;

        let mut tf = app
            .world_mut()
            .get_mut::<SwarmClusterTransform>(entity)
            .unwrap();
        tf.current_pos = [f32::NAN, 0.0, f32::INFINITY];
        tf.current_elevation = f32::NAN;
        tf.current_opacity = f32::INFINITY;
        tf.split_anim_progress = f32::NAN;

        let mut rig = app
            .world_mut()
            .get_mut::<HeroRigController>(entity)
            .unwrap();
        rig.clip_time_secs = f32::NAN;
    }

    for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, f32::MAX] {
        app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = dt;
        app.update();

        let clarity = app.world().resource::<ClarityTransitionState>();
        assert!(clarity.progress.is_finite());

        let tf = app.world().get::<SwarmClusterTransform>(entity).unwrap();
        assert_vec3_finite(tf.current_pos, "ecs tf current_pos");
        assert!(tf.current_elevation.is_finite());
        assert!(tf.current_opacity.is_finite());
        assert!(tf.split_anim_progress.is_finite());

        let cam = app.world().resource::<CommanderCameraRig>();
        assert_vec3_finite(cam.current_eye, "ecs cam current_eye");
        assert_vec3_finite(cam.current_look_at, "ecs cam current_look_at");

        let rig = app.world().get::<HeroRigController>(entity).unwrap();
        assert!(rig.clip_time_secs.is_finite());
    }
}
