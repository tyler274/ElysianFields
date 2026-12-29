#![forbid(unsafe_code)]

//! Integration QA covering headless Bevy 3D table staging bounds, camera rig
//! presets and damping, lighting/emissive clamping presets, clarity transitions,
//! and deterministic runtime state invariants.

use ef_arena_table_ux::{CameraFocusTarget, TableViewportMode, TacticalClarityMode};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, ClarityTransitionState, CommanderCameraRig,
    DEFAULT_CLARITY_TRANSITION_SECS, GEM_STELLARON_ALPHA_MAX, GEM_STELLARON_ALPHA_MIN,
    GEM_STELLARON_LDR_MAX_BASE_EMISSIVE, GEM_STELLARON_MAX_HDR_EMISSIVE, MAX_CARD_ELEVATION_MM,
    MAX_ORBIT_PITCH_DDEG, MAX_TABLE_GRID_COLS, MAX_TABLE_GRID_ROWS, MIN_ORBIT_PITCH_DDEG,
    StellaronGemVariant, Table3dBoundsError, TableOrbitPoseBounded, TabletopSyncEvent,
    VfxTriggerQueue, YAW_FULL_CIRCLE_DDEG, build_headless_tabletop_3d_app,
    clamp_card_elevation_mm_pure, clamp_emissive_preserving_hue, clamp_orbit_pitch_ddeg_pure,
    clamp_slot_grid_coord_pure, compute_camera_pose, default_seat_anchor, distance_3d,
    ease_out_cubic, lerp_3d, validate_slot_grid_coord_pure, wrap_orbit_yaw_ddeg_pure,
};
use ef_mtg_rules::{ObjectId, PlayerId};

#[test]
fn table_slot_grid_and_orbit_bounds_fail_closed() {
    // Slot grid validation boundaries.
    assert_eq!(
        validate_slot_grid_coord_pure(0, 0, 0, 4),
        Err(Table3dBoundsError::EmptyGrid)
    );
    assert_eq!(
        validate_slot_grid_coord_pure(0, 0, 4, 0),
        Err(Table3dBoundsError::EmptyGrid)
    );
    assert_eq!(
        validate_slot_grid_coord_pure(0, 0, MAX_TABLE_GRID_ROWS + 1, 4),
        Err(Table3dBoundsError::GridDimensionExceeded {
            rows: MAX_TABLE_GRID_ROWS + 1,
            cols: 4,
        })
    );
    assert_eq!(
        validate_slot_grid_coord_pure(4, 0, 4, 4),
        Err(Table3dBoundsError::SlotOutOfBounds {
            row: 4,
            col: 0,
            rows: 4,
            cols: 4,
        })
    );
    assert_eq!(validate_slot_grid_coord_pure(2, 3, 4, 5), Ok(13));
    assert_eq!(clamp_slot_grid_coord_pure(99, 99, 0, 4), None);
    let clamped_coord = clamp_slot_grid_coord_pure(99, 99, 4, 6).expect("clamped coord");
    assert_eq!((clamped_coord.row, clamped_coord.col), (3, 5));

    // Orbit pitch, yaw wrapping, and elevation clamping.
    assert_eq!(clamp_orbit_pitch_ddeg_pure(i32::MIN), MIN_ORBIT_PITCH_DDEG);
    assert_eq!(clamp_orbit_pitch_ddeg_pure(i32::MAX), MAX_ORBIT_PITCH_DDEG);
    assert_eq!(wrap_orbit_yaw_ddeg_pure(-90), YAW_FULL_CIRCLE_DDEG - 90);
    assert_eq!(wrap_orbit_yaw_ddeg_pure(YAW_FULL_CIRCLE_DDEG + 450), 450);
    assert_eq!(
        clamp_card_elevation_mm_pure(u32::MAX),
        MAX_CARD_ELEVATION_MM
    );

    let pose = TableOrbitPoseBounded::from_raw_clamped(-1_500, -450, 9_999);
    assert!(pose.is_within_bounds());
    assert_eq!(pose.pitch_ddeg, MIN_ORBIT_PITCH_DDEG);
    assert_eq!(pose.yaw_ddeg, YAW_FULL_CIRCLE_DDEG - 450);
    assert_eq!(pose.elevation_mm, MAX_CARD_ELEVATION_MM);
    assert!(
        clamp_slot_grid_coord_pure(99, 99, MAX_TABLE_GRID_ROWS + 10, MAX_TABLE_GRID_COLS + 10)
            .is_some_and(|c| c.row < MAX_TABLE_GRID_ROWS && c.col < MAX_TABLE_GRID_COLS)
    );
}

#[test]
fn camera_rig_presets_damping_and_seat_anchors_are_finite_and_deterministic() {
    let modes = [
        TableViewportMode::Duel1v1Vertical,
        TableViewportMode::CommanderAdaptiveSeats,
    ];
    let targets = [
        CameraFocusTarget::Overview,
        CameraFocusTarget::ActiveSeat(PlayerId(0)),
        CameraFocusTarget::CombatLane,
        CameraFocusTarget::StackCenter,
        CameraFocusTarget::InspectCard(ObjectId(42)),
    ];

    let mut rig = CommanderCameraRig::default();
    for mode in modes {
        for target in targets {
            let (eye, look_at) = compute_camera_pose(mode, target, None);
            assert!(
                eye.iter()
                    .chain(look_at.iter())
                    .all(|coord| coord.is_finite()),
                "camera pose must stay finite for {mode:?} {target:?}"
            );
            assert!(
                eye[1] > look_at[1],
                "camera eye must sit above look_at plane for {mode:?} {target:?}"
            );
            let _ = rig.retarget(mode, target, None);
            assert_eq!(rig.target_eye, eye);
            assert_eq!(rig.target_look_at, look_at);
            assert!(rig.eye_distance_to_target().is_finite());
            assert!(rig.look_at_distance_to_target().is_finite());
        }
    }

    // Commander mode keeps all four seat anchors distinct.
    let anchors: Vec<[f32; 3]> = (0..4)
        .map(|seat| default_seat_anchor(PlayerId(seat), true))
        .collect();
    for i in 0..anchors.len() {
        for j in (i + 1)..anchors.len() {
            assert!(
                distance_3d(anchors[i], anchors[j]) > 1.0,
                "commander seat anchors {i} and {j} must be separated"
            );
        }
    }

    assert!((ease_out_cubic(-1.0) - 0.0).abs() <= f32::EPSILON);
    assert!((ease_out_cubic(2.0) - 1.0).abs() <= f32::EPSILON);
    let mid = lerp_3d([0.0, 0.0, 0.0], [2.0, 4.0, 6.0], 0.5);
    assert_eq!(mid, [1.0, 2.0, 3.0]);
}

#[test]
fn lighting_emissive_clamping_clarity_and_headless_runtime_invariants() {
    // Stellaron lighting/crystal variants keep bounded PBR constants and pure-ASCII keys.
    for variant in StellaronGemVariant::ALL {
        assert!(variant.color_family().is_ascii() && !variant.color_family().is_empty());
        let alpha = variant.base_rgba()[3];
        assert!((GEM_STELLARON_ALPHA_MIN..=GEM_STELLARON_ALPHA_MAX).contains(&alpha));
        let rough = variant.perceptual_roughness();
        assert!((0.0..=1.0).contains(&rough));
        let refl = variant.reflectance();
        assert!((0.0..=1.0).contains(&refl));

        let hdr = variant.effective_emissive_rgb(false);
        let ldr = variant.effective_emissive_rgb(true);
        assert!(
            hdr.iter()
                .all(|c| (0.0..=GEM_STELLARON_MAX_HDR_EMISSIVE).contains(c))
        );
        assert!(
            ldr.iter()
                .all(|c| (0.0..=GEM_STELLARON_LDR_MAX_BASE_EMISSIVE + 1e-6).contains(c))
        );
    }

    // Hue-preserving LDR clamp keeps channel ratios exact while capping peak.
    let hot = clamp_emissive_preserving_hue([4.0, 2.0, 1.0], true);
    let peak = hot[0].max(hot[1]).max(hot[2]);
    assert!(peak <= GEM_STELLARON_LDR_MAX_BASE_EMISSIVE + 1e-6);
    assert!(hot[0] > hot[1] && hot[1] > hot[2]);

    // Clarity transition resets progress cleanly when switching modes.
    let mut clarity = ClarityTransitionState::default();
    assert!((clarity.transition_duration_secs - DEFAULT_CLARITY_TRANSITION_SECS).abs() < 1e-6);
    clarity.begin_transition(TacticalClarityMode::TacticalFlatOverlay);
    assert_eq!(
        clarity.active_mode,
        TacticalClarityMode::TacticalFlatOverlay
    );
    assert!((clarity.progress - 0.0).abs() <= f32::EPSILON);
    assert!((clarity.eased_progress() - 0.0).abs() <= f32::EPSILON);

    // VFX trigger queue enforces bounded retention deterministically.
    let mut queue = VfxTriggerQueue {
        events: Vec::new(),
        max_retained: 2,
    };
    for step in 0..4u32 {
        queue.push(TabletopSyncEvent::CameraTargetChanged {
            viewport_mode: TableViewportMode::CommanderAdaptiveSeats,
            focus_target: CameraFocusTarget::ActiveSeat(PlayerId(step)),
        });
    }
    assert_eq!(queue.len(), 2);
    let drained = queue.drain_all();
    assert_eq!(drained.len(), 2);
    assert!(queue.is_empty());

    // Headless Bevy app ticks cleanly with budget invariants intact.
    let mut app = build_headless_tabletop_3d_app();
    app.update();
    app.update();
    let telemetry = app.world().resource::<BudgetTelemetryResource>();
    assert!(telemetry.budget_ok);
    assert_eq!(telemetry.active_entities, 0);
    assert_eq!(telemetry.total_tokens_represented, 0);
}
