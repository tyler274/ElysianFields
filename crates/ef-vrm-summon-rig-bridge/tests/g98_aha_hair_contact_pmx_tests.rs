//! G98.6 QA harness for the 120 Hz shoulder-drape hair-contact solver,
//! deterministic silhouette gap auditor, PMX-to-Stage3D summon rig bridge,
//! real offline mirror conversions, Bevy FixedUpdate scheduling, and
//! pure-ASCII / spoiler-firewall hygiene.

use std::collections::BTreeSet;
use std::path::Path;

use ef_hoyo_model_catalog::{
    BlueprintOptions, CoordinateSpace, SemanticTag, build_rig_blueprint,
    build_rig_blueprint_with_options, parse_pmx,
};
use ef_vrm_summon_rig_bridge::{
    GAP_AUDIT_MAX_CONSECUTIVE_ROWS, GAP_AUDIT_THRESHOLD_PX, GarmentDepthGrid, HAIR_GAP_RESET_MS,
    HAIR_GRID_CELL_M, HAIR_GRID_HEIGHT, HAIR_GRID_WIDTH, HairContactSolver, HairSkinSample,
    HairStrandSpec, HairSupportZoneKind, HelperStripReason, LOWER_CASCADE_COLLAR_HEIGHT_M,
    MAT4_IDENTITY, Mat4Cols, PmxSummonRigOptions, REAR_TIP_MAX_FRAME_SPEED_60HZ_M,
    SETTLE_STATIC_TOLERANCE_M, SHOULDER_EDGE_SLOPE_MM_PER_MM, SilhouetteGapAuditConfig, StageSlot,
    audit_silhouette_gap, is_helper_submesh_slot, mat4_from_quat_translation, mat4_transform_point,
    mat4_transform_vector, pmx_blueprint_to_summon_rig, quat_from_euler_yxz, validate_binding,
};

const HEAD_JOINT: usize = 0;
const CHEST_JOINT: usize = 1;
const HEAD_PIVOT: [f32; 3] = [0.0, 1.443, 0.0];

fn vec3_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec3_scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn quad_tris(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> [[[f32; 3]; 3]; 2] {
    [[a, b, c], [a, c, d]]
}

fn make_synthetic_aha_solver() -> (HairContactSolver, Vec<[[f32; 3]; 3]>, usize) {
    // Stationary torso shell spanning x in [-0.14, 0.14], y in [1.12, 1.40], z in [-0.07, 0.08].
    let mut body_tris = Vec::new();
    body_tris.extend_from_slice(&quad_tris(
        [-0.14, 1.12, 0.08],
        [0.14, 1.12, 0.08],
        [0.14, 1.40, 0.06],
        [-0.14, 1.40, 0.06],
    ));
    body_tris.extend_from_slice(&quad_tris(
        [-0.14, 1.12, -0.07],
        [-0.14, 1.40, -0.05],
        [0.14, 1.40, -0.05],
        [0.14, 1.12, -0.07],
    ));

    // Articulated rig:
    // joint 0 = Head, joint 1 = Chest
    // strand 0 (joint 2): Left temple root -> Chest
    // strand 1 (joint 3): Left shared fork pivot above split
    // strand 2 (joint 4): Left long front lock child of fork
    // strand 3 (joint 5): Left split front lock child of fork
    // strand 4 (joint 6): Rear upper link (above 1.32 m)
    // strand 5 (joint 7): Rear mid link (below 1.32 m)
    // strand 6 (joint 8): Rear tip link (below 1.32 m)
    let strands = vec![
        HairStrandSpec {
            joint: 2,
            parent: None,
            root: [0.075, 1.47, 0.06],
            axis: [0.08, -0.99, 0.08],
            length: 0.075,
            frequency: 23.0,
            inertia: 0.40,
            max_swing: 0.26,
            support: HairSupportZoneKind::Temple,
        },
        HairStrandSpec {
            joint: 3,
            parent: Some(0),
            root: [0.081, 1.396, 0.066],
            axis: [0.0, -0.99, 0.14],
            length: 0.070,
            frequency: 23.0,
            inertia: 0.40,
            max_swing: 0.26,
            support: HairSupportZoneKind::Chest,
        },
        HairStrandSpec {
            joint: 4,
            parent: Some(1),
            root: [0.081, 1.326, 0.076],
            axis: [0.0, -0.99, 0.12],
            length: 0.095,
            frequency: 23.0,
            inertia: 0.40,
            max_swing: 0.26,
            support: HairSupportZoneKind::Chest,
        },
        HairStrandSpec {
            joint: 5,
            parent: Some(1),
            root: [0.095, 1.326, 0.078],
            axis: [0.05, -0.99, 0.10],
            length: 0.070,
            frequency: 23.0,
            inertia: 0.40,
            max_swing: 0.26,
            support: HairSupportZoneKind::Chest,
        },
        HairStrandSpec {
            joint: 6,
            parent: None,
            root: [0.0, 1.44, -0.075],
            axis: [0.0, -0.99, -0.10],
            length: 0.14,
            frequency: 18.7,
            inertia: 0.32,
            max_swing: 0.36,
            support: HairSupportZoneKind::Back,
        },
        HairStrandSpec {
            joint: 7,
            parent: Some(4),
            root: [0.0, 1.30, -0.089],
            axis: [0.0, -0.995, -0.06],
            length: 0.18,
            frequency: 17.6,
            inertia: 0.32,
            max_swing: 0.36,
            support: HairSupportZoneKind::Back,
        },
        HairStrandSpec {
            joint: 8,
            parent: Some(5),
            root: [0.0, 1.12, -0.10],
            axis: [0.0, -1.0, -0.02],
            length: 0.18,
            frequency: 16.1,
            inertia: 0.32,
            max_swing: 0.36,
            support: HairSupportZoneKind::Back,
        },
    ];

    let front_samples = vec![
        HairSkinSample {
            pos: [0.081, 1.36, 0.082],
            joints: [3, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            levers: vec![(1, [0.0, -0.036, 0.016])],
        },
        HairSkinSample {
            pos: [0.081, 1.29, 0.088],
            joints: [3, 4, 0, 0],
            weights: [0.4, 0.6, 0.0, 0.0],
            levers: vec![(1, [0.0, -0.070, 0.010]), (2, [0.0, -0.0216, 0.0072])],
        },
        HairSkinSample {
            pos: [0.081, 1.235, 0.090],
            joints: [4, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            levers: vec![(1, [0.0, -0.070, 0.010]), (2, [0.0, -0.091, 0.014])],
        },
        HairSkinSample {
            pos: [0.097, 1.28, 0.087],
            joints: [5, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            levers: vec![(1, [0.0, -0.070, 0.010]), (3, [0.002, -0.046, 0.009])],
        },
    ];

    let rear_samples = vec![
        HairSkinSample {
            pos: [0.0, 1.36, -0.082],
            joints: [6, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            levers: vec![(4, [0.0, -0.08, -0.007])],
        },
        HairSkinSample {
            pos: [0.0, 1.22, -0.095],
            joints: [7, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            levers: vec![(4, [0.0, -0.14, -0.014]), (5, [0.0, -0.08, -0.006])],
        },
    ];

    let solver = HairContactSolver::from_geometry(
        strands,
        Some(CHEST_JOINT),
        &body_tris,
        &front_samples,
        &rear_samples,
    );
    (solver, body_tris, 9)
}

fn step_head_palette(
    solver: &mut HairContactSolver,
    palette_len: usize,
    time_ms: f64,
    head_xyzw: [f32; 4],
) -> (Vec<Mat4Cols>, bool) {
    let rotated = mat4_transform_point(
        &mat4_from_quat_translation(head_xyzw, [0.0, 0.0, 0.0]),
        HEAD_PIVOT,
    );
    let head_mat = mat4_from_quat_translation(head_xyzw, vec3_sub(HEAD_PIVOT, rotated));
    let mut palette = vec![MAT4_IDENTITY; palette_len];
    palette[HEAD_JOINT] = head_mat;
    palette[CHEST_JOINT] = MAT4_IDENTITY;
    for slot in &mut palette[2..] {
        *slot = head_mat;
    }
    let reset = solver.apply_with_head_pose(time_ms, head_xyzw, &mut palette);
    (palette, reset)
}

#[test]
fn depth_grid_flood_fill_and_shoulder_taper_bounds() {
    // Two front shoulder patches with a deliberate 12 mm collar/seam hole between them.
    let mut front = GarmentDepthGrid::new();
    for tri in quad_tris(
        [-0.12, 1.18, 0.06],
        [-0.006, 1.18, 0.06],
        [-0.006, 1.38, 0.06],
        [-0.12, 1.38, 0.06],
    ) {
        front.add_triangle(tri);
    }
    for tri in quad_tris(
        [0.006, 1.18, 0.06],
        [0.12, 1.18, 0.06],
        [0.12, 1.38, 0.06],
        [0.006, 1.38, 0.06],
    ) {
        front.add_triangle(tri);
    }
    let hole_before = front.cell_depth(HAIR_GRID_WIDTH / 2, 180);
    assert!(hole_before < 0.0, "expected unauthored hole at seam");
    front.finish_front_flood_fill();
    assert!(front.authored_cell_count() > 1000);
    assert_eq!(
        front.filled_cell_count(),
        HAIR_GRID_WIDTH * HAIR_GRID_HEIGHT
    );
    let hole_after = front.depth([0.0, 1.28, 0.0]);
    assert!(
        (hole_after - 0.06).abs() < 1.0e-3,
        "flood fill should extend valid front depth across seam, got {hole_after}"
    );

    // Rear grid edge taper must stay <= 1.5 mm/mm along both X and Y axes.
    let mut rear = GarmentDepthGrid::new();
    for tri in quad_tris(
        [-0.08, 1.20, 0.09],
        [0.08, 1.20, 0.09],
        [0.08, 1.38, 0.09],
        [-0.08, 1.38, 0.09],
    ) {
        rear.add_triangle(tri);
    }
    rear.soften_edges();
    let max_slope = rear.max_taper_slope_mm_per_mm();
    assert!(
        max_slope <= SHOULDER_EDGE_SLOPE_MM_PER_MM + 1.0e-3,
        "rear slope {max_slope} exceeded {SHOULDER_EDGE_SLOPE_MM_PER_MM} mm/mm"
    );
    const { assert!(HAIR_GRID_CELL_M == 0.001) };
}

#[test]
fn hair_contact_pose_sweep_attachment_penetration_and_settle() {
    let (mut solver, body_tris, palette_len) = make_synthetic_aha_solver();
    let poses = [
        (0.0_f32, 0.0_f32, 0.0_f32),
        (30.0, -18.0, 23.0),
        (-30.0, -18.0, -23.0),
        (30.0, -18.0, 0.0),
        (-30.0, -18.0, 0.0),
        (0.0, 0.0, 27.0),
        (0.0, 0.0, -27.0),
    ];

    let mut time_ms = 0.0_f64;
    for &(yaw_deg, pitch_deg, roll_deg) in &poses {
        let head = quat_from_euler_yxz(
            yaw_deg.to_radians(),
            pitch_deg.to_radians(),
            roll_deg.to_radians(),
        );
        solver.reset();
        let (palette, _) = step_head_palette(&mut solver, palette_len, time_ms, head);
        let metrics = solver.check_attachment_and_lengths(&palette, palette[HEAD_JOINT]);
        assert!(
            metrics.all_finite,
            "non-finite matrix at {yaw_deg}/{pitch_deg}/{roll_deg}"
        );
        assert!(
            metrics.max_pivot_error_m < 1.0e-5,
            "pivot error {} at {yaw_deg}/{pitch_deg}/{roll_deg}",
            metrics.max_pivot_error_m
        );
        assert!(
            metrics.max_length_error_m < 1.0e-5,
            "length error {} at {yaw_deg}/{pitch_deg}/{roll_deg}",
            metrics.max_length_error_m
        );

        // Verify lower rear cascade below 1.32 m preserves gravity drape (<= 4% skull turn).
        for s in solver.strands() {
            if s.support == HairSupportZoneKind::Back && s.root[1] < LOWER_CASCADE_COLLAR_HEIGHT_M {
                let axis = mat4_transform_vector(&palette[s.joint], s.axis);
                assert!(
                    axis[1] < -0.9,
                    "lower cascade link {} drifted away from gravity: {axis:?}",
                    s.joint
                );
            }
        }

        // Check exact torso clearance on posed front chest lock tip sample.
        let lock_tip = mat4_transform_point(&palette[4], [0.081, 1.235, 0.090]);
        if let Some(gap) = solver.exact_torso_gap(lock_tip) {
            assert!(
                gap >= -1.0e-4,
                "torso penetration {gap} m at {yaw_deg}/{pitch_deg}/{roll_deg}"
            );
        }

        // Silhouette gap audit against a posed side lock ribbon attached to strand 2.
        let base_top_l = [0.112, 1.39, 0.068];
        let base_top_r = [0.132, 1.39, 0.068];
        let base_bot_l = [0.112, 1.22, 0.072];
        let base_bot_r = [0.132, 1.22, 0.072];
        let lock_tris = quad_tris(
            mat4_transform_point(&palette[3], base_top_l),
            mat4_transform_point(&palette[3], base_top_r),
            mat4_transform_point(&palette[4], base_bot_r),
            mat4_transform_point(&palette[4], base_bot_l),
        );
        let audit_cfg = SilhouetteGapAuditConfig {
            yaw_camera_rad: 0.0,
            ..SilhouetteGapAuditConfig::default()
        };
        let audit = audit_silhouette_gap(&body_tris, &lock_tris, &audit_cfg);
        assert!(
            audit.passed,
            "silhouette audit failed at {yaw_deg}/{pitch_deg}/{roll_deg}: max={} run={}",
            audit.max_gap_px, audit.longest_consecutive_over_threshold
        );
        time_ms += 16.666_7;
    }

    // Slow shoulder roll at 60 Hz must move rear tips < 10 mm/frame.
    solver.reset();
    let mut prev_tips: Option<Vec<[f32; 3]>> = None;
    let mut max_frame_jump = 0.0_f32;
    for i in 0..=240 {
        let roll = 27.0_f32.to_radians() * (std::f32::consts::TAU * i as f32 / 240.0).sin();
        let head = quat_from_euler_yxz(0.0, 0.0, roll);
        let (palette, _) =
            step_head_palette(&mut solver, palette_len, i as f64 * (1000.0 / 60.0), head);
        let tips: Vec<[f32; 3]> = solver
            .strands()
            .into_iter()
            .filter(|s| s.support == HairSupportZoneKind::Back)
            .map(|s| {
                let tip_local = vec3_add(s.root, vec3_scale(s.axis, s.length));
                mat4_transform_point(&palette[s.joint], tip_local)
            })
            .collect();
        if let Some(prev) = &prev_tips {
            for (p, q) in prev.iter().zip(&tips) {
                max_frame_jump = max_frame_jump.max(vec3_dist(*p, *q));
            }
        }
        prev_tips = Some(tips);
    }
    assert!(
        max_frame_jump < REAR_TIP_MAX_FRAME_SPEED_60HZ_M,
        "rear tip moved {max_frame_jump} m in one 60 Hz frame"
    );

    // Dynamic turn must settle within < 1 mm of static pose after 150 frames at 60 Hz.
    let target_head = quat_from_euler_yxz(25.0_f32.to_radians(), 0.0, 20.0_f32.to_radians());
    solver.reset();
    let (settled, _) = step_head_palette(&mut solver, palette_len, 0.0, target_head);
    let rear_tip_spec = solver
        .strands()
        .into_iter()
        .find(|s| s.support == HairSupportZoneKind::Back && s.root[1] < 1.2)
        .expect("rear tip strand")
        .clone();
    let tip_local = vec3_add(
        rear_tip_spec.root,
        vec3_scale(rear_tip_spec.axis, rear_tip_spec.length),
    );
    let static_tip = mat4_transform_point(&settled[rear_tip_spec.joint], tip_local);

    solver.reset();
    let neutral = [0.0, 0.0, 0.0, 1.0];
    let mut final_tip = static_tip;
    for i in 0..=150 {
        let t = (i as f32 / 12.0).min(1.0);
        let head = quat_from_euler_yxz((25.0 * t).to_radians(), 0.0, (20.0 * t).to_radians());
        let _ = neutral;
        let (palette, _) =
            step_head_palette(&mut solver, palette_len, i as f64 * (1000.0 / 60.0), head);
        if i == 150 {
            final_tip = mat4_transform_point(&palette[rear_tip_spec.joint], tip_local);
        }
    }
    let settle_err = vec3_dist(final_tip, static_tip);
    assert!(
        settle_err < SETTLE_STATIC_TOLERANCE_M,
        "rear tip settle error {settle_err} m >= {SETTLE_STATIC_TOLERANCE_M} m"
    );
}

#[test]
fn hair_contact_hitch_reset_above_100ms() {
    let (mut solver, _, palette_len) = make_synthetic_aha_solver();
    let head_a = quat_from_euler_yxz(0.1, 0.0, 0.0);
    let head_b = quat_from_euler_yxz(0.15, 0.0, 0.05);

    let (_, r0) = step_head_palette(&mut solver, palette_len, 0.0, head_a);
    assert!(r0, "initial frame seeds state with reset flag");
    let (_, r1) = step_head_palette(&mut solver, palette_len, 16.666_7, head_b);
    assert!(!r1, "normal 60 Hz frame must not hitch-reset");
    assert!(solver.substep_count() >= 1);

    let resets_before = solver.hitch_reset_count();
    let (palette, r2) = step_head_palette(
        &mut solver,
        palette_len,
        16.666_7 + HAIR_GAP_RESET_MS + 50.0,
        head_a,
    );
    assert!(r2, "timestamp gap > 100 ms must reset springs");
    assert_eq!(solver.hitch_reset_count(), resets_before + 1);
    let metrics = solver.check_attachment_and_lengths(&palette, palette[HEAD_JOINT]);
    assert!(metrics.all_finite);
    assert!(metrics.max_pivot_error_m < 1.0e-5);
}

#[test]
fn silhouette_gap_auditor_pass_and_fail_cases() {
    let cfg = SilhouetteGapAuditConfig {
        yaw_camera_rad: 0.0,
        ..SilhouetteGapAuditConfig::default()
    };
    let torso = quad_tris(
        [-0.10, 1.20, 0.0],
        [0.0, 1.20, 0.0],
        [0.0, 1.40, 0.0],
        [-0.10, 1.40, 0.0],
    );

    // 2 px gap across full band -> passes.
    let dx_pass = 2.0 / cfg.scale_px_per_m;
    let tight_lock = quad_tris(
        [dx_pass, 1.20, 0.0],
        [dx_pass + 0.03, 1.20, 0.0],
        [dx_pass + 0.03, 1.40, 0.0],
        [dx_pass, 1.40, 0.0],
    );
    let pass_report = audit_silhouette_gap(&torso, &tight_lock, &cfg);
    assert!(pass_report.passed);
    assert_eq!(pass_report.longest_consecutive_over_threshold, 0);
    assert!(pass_report.max_gap_px <= GAP_AUDIT_THRESHOLD_PX);

    // 8 px gap across full band -> fails (>= 10 consecutive rows > 3 px).
    let dx_fail = 8.0 / cfg.scale_px_per_m;
    let floating_lock = quad_tris(
        [dx_fail, 1.20, 0.0],
        [dx_fail + 0.03, 1.20, 0.0],
        [dx_fail + 0.03, 1.40, 0.0],
        [dx_fail, 1.40, 0.0],
    );
    let fail_report = audit_silhouette_gap(&torso, &floating_lock, &cfg);
    assert!(!fail_report.passed);
    assert!(fail_report.max_gap_px >= 7);
    assert!(fail_report.longest_consecutive_over_threshold >= GAP_AUDIT_MAX_CONSECUTIVE_ROWS);
}

#[derive(Default)]
struct PmxWriter {
    buf: Vec<u8>,
}

impl PmxWriter {
    fn new_v21(name: &str, name_en: &str) -> Self {
        let mut w = Self { buf: Vec::new() };
        w.buf.extend_from_slice(b"PMX ");
        w.f32(2.1);
        w.u8(8);
        w.u8(1); // UTF-8
        w.u8(0); // extra vec4 UVs
        w.u8(2); // vertex idx size
        w.u8(1); // texture idx size
        w.u8(1); // material idx size
        w.u8(1); // bone idx size
        w.u8(1); // morph idx size
        w.u8(1); // rigid body idx size
        w.text(name);
        w.text(name_en);
        w.text("synthetic test");
        w.text("synthetic test");
        w
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn vec3(&mut self, v: [f32; 3]) {
        for c in v {
            self.f32(c);
        }
    }

    fn vec4(&mut self, v: [f32; 4]) {
        for c in v {
            self.f32(c);
        }
    }

    fn text(&mut self, s: &str) {
        self.i32(s.len() as i32);
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn vertex(&mut self, pos: [f32; 3], bone: u8) {
        self.vec3(pos);
        self.vec3([0.0, 0.0, 1.0]);
        self.f32(0.0);
        self.f32(0.0);
        self.u8(0); // BDEF1
        self.u8(bone);
        self.f32(1.0);
    }

    fn material(&mut self, name: &str, name_en: &str, surface_count: i32) {
        self.text(name);
        self.text(name_en);
        self.vec4([1.0, 1.0, 1.0, 1.0]); // diffuse
        self.vec3([0.5, 0.5, 0.5]); // specular
        self.f32(5.0);
        self.vec3([0.2, 0.2, 0.2]); // ambient
        self.u8(0); // draw flags
        self.vec4([0.0, 0.0, 0.0, 1.0]); // edge color
        self.f32(1.0); // edge size
        self.u8(255); // texture idx none
        self.u8(255); // sphere idx none
        self.u8(0); // sphere mode
        self.u8(1); // internal toon
        self.u8(0); // toon id
        self.text(""); // memo
        self.i32(surface_count);
    }

    fn bone(&mut self, name: &str, name_en: &str, pos: [f32; 3], parent: u8) {
        self.text(name);
        self.text(name_en);
        self.vec3(pos);
        self.u8(parent);
        self.i32(0); // layer
        self.u16(0); // flags
        self.vec3([0.0, -0.5, 0.0]); // tail offset
    }

    fn rigid_body(&mut self, name: &str, name_en: &str, bone: u8, pos: [f32; 3], mode: u8) {
        self.text(name);
        self.text(name_en);
        self.u8(bone);
        self.u8(0); // group
        self.u16(0); // non-collision mask
        self.u8(0); // sphere
        self.vec3([0.2, 0.2, 0.2]);
        self.vec3(pos);
        self.vec3([0.0, 0.0, 0.0]);
        self.f32(1.0);
        self.f32(0.1);
        self.f32(0.1);
        self.f32(0.0);
        self.f32(0.5);
        self.u8(mode);
    }

    fn spring_joint(&mut self, name: &str, rb_a: u8, rb_b: u8, pos: [f32; 3]) {
        self.text(name);
        self.text(name);
        self.u8(0); // Spring6Dof
        self.u8(rb_a);
        self.u8(rb_b);
        self.vec3(pos);
        self.vec3([0.0, 0.0, 0.0]);
        self.vec3([0.0, 0.0, 0.0]);
        self.vec3([0.0, 0.0, 0.0]);
        self.vec3([-0.2, -0.2, -0.2]);
        self.vec3([0.2, 0.2, 0.2]);
        self.vec3([10.0, 10.0, 10.0]);
        self.vec3([10.0, 10.0, 10.0]);
    }
}

fn build_full_binding_synthetic_pmx() -> Vec<u8> {
    let mut w = PmxWriter::new_v21("SynthAha", "SynthAha");
    // 6 vertices -> 6 triangles (2 per group? We'll reuse indices across 9 material slots).
    w.i32(4);
    w.vertex([0.0, 0.0, 0.0], 0);
    w.vertex([1.0, 0.0, 0.0], 0);
    w.vertex([0.0, 16.5, 0.0], 1);
    w.vertex([1.0, 14.0, 0.5], 2);

    // 9 materials * 3 indices = 27 indices.
    w.i32(27);
    for _ in 0..9 {
        w.u16(0);
        w.u16(1);
        w.u16(2);
    }

    // 0 textures.
    w.i32(0);

    // 9 materials covering every stripped helper and retained semantic binding.
    w.i32(9);
    w.material("Coat_Body", "Coat_Body", 3);
    w.material("Face_Mask", "Face_Mask", 3);
    w.material("Eye_Highlight", "Eye_Highlight", 3);
    w.material("Effect_01", "Effect_01", 3);
    w.material("Effect_05", "Effect_05", 3);
    w.material("Hair_Long", "Hair_Long", 3);
    w.material("Pleated_Skirt", "Pleated_Skirt", 3);
    w.material("Silk_Stockings_Garter", "Silk_Stockings_Garter", 3);
    w.material("Abyssal_Void_Rift", "Abyssal_Void_Rift", 3);

    // 6 bones.
    w.i32(6);
    w.bone("Chest_M", "Chest_M", [0.0, 12.0, 0.0], 255);
    w.bone("HairB_01", "HairB_01", [0.0, 14.5, -0.5], 0);
    w.bone("Skirt_01", "Skirt_01", [0.0, 8.0, 0.0], 0);
    w.bone("Garter_Strap_L", "Garter_Strap_L", [0.8, 6.0, 0.2], 0);
    w.bone("Bust_Jiggle_L", "Bust_Jiggle_L", [0.6, 12.5, 0.7], 0);
    w.bone("HairB_02", "HairB_02", [0.0, 12.5, -0.6], 1);

    // 0 morphs, 0 display frames.
    w.i32(0);
    w.i32(0);

    // 5 rigid bodies: static chest, 2 hair chain, 2 skirt chain.
    w.i32(5);
    w.rigid_body("Chest_Proxy", "Chest_Proxy", 0, [0.0, 12.0, 0.0], 0);
    w.rigid_body("Hair_RB_01", "Hair_RB_01", 1, [0.0, 14.5, -0.5], 1);
    w.rigid_body("Hair_RB_02", "Hair_RB_02", 5, [0.0, 12.5, -0.6], 1);
    w.rigid_body("Skirt_RB_01", "Skirt_RB_01", 2, [0.0, 8.0, 0.0], 1);
    w.rigid_body("Skirt_RB_02", "Skirt_RB_02", 2, [0.0, 6.0, 0.0], 1);

    // 2 spring joints forming HairChain and SkirtCloth chains.
    w.i32(2);
    w.spring_joint("Hair_J_01", 1, 2, [0.0, 13.5, -0.55]);
    w.spring_joint("Skirt_J_01", 3, 4, [0.0, 7.0, 0.0]);

    // 0 soft bodies (PMX 2.1).
    w.i32(0);
    w.buf
}

#[test]
fn pmx_blueprint_strips_helpers_and_extracts_all_bindings() {
    let bytes = build_full_binding_synthetic_pmx();
    let model = parse_pmx(&bytes).expect("synthetic pmx parse");
    let blueprint = build_rig_blueprint_with_options(
        &model,
        BlueprintOptions {
            coordinate_space: CoordinateSpace::BevyRightHanded,
        },
    )
    .expect("blueprint build");

    let opts = PmxSummonRigOptions {
        actor_id: "synth_aha".to_owned(),
        display_name: "Synth Aha".to_owned(),
        object_id: 42,
        stage_slot: StageSlot::Center,
        requested_scale: 1.0,
        unit_scale_to_meters: None,
    };
    let desc = pmx_blueprint_to_summon_rig(&blueprint, &opts).expect("pmx summon rig");
    validate_binding(&desc.summon_binding).expect("valid summon binding");
    assert!(
        (desc.scaled_height_m - 1.65).abs() < 1.0e-3,
        "expected auto-normalization to ~1.65 m, got {}",
        desc.scaled_height_m
    );

    // Helper slots must all be stripped.
    assert_eq!(desc.stripped_helper_slots.len(), 4);
    assert!(
        desc.stripped_helper_slots
            .iter()
            .any(|s| s.name == "Face_Mask")
    );
    assert!(
        desc.stripped_helper_slots
            .iter()
            .any(|s| s.name == "Eye_Highlight")
    );
    assert!(
        desc.stripped_helper_slots
            .iter()
            .any(|s| s.name == "Effect_01" && s.reason == HelperStripReason::EffectSlot)
    );
    assert!(
        desc.stripped_helper_slots
            .iter()
            .any(|s| s.name == "Effect_05" && s.reason == HelperStripReason::EffectSlot)
    );
    assert!(desc.retained_submeshes.iter().all(|s| !matches!(
        s.name.as_str(),
        "Face_Mask" | "Eye_Highlight" | "Effect_01" | "Effect_05"
    )));

    // All six required semantic bindings extracted cleanly.
    assert!(!desc.hair_chains.is_empty(), "missing HairChain");
    assert!(!desc.skirt_cloth.is_empty(), "missing SkirtCloth");
    assert!(!desc.garter_straps.is_empty(), "missing GarterStrap");
    assert!(
        !desc.soft_tissue_jiggle.is_empty(),
        "missing SoftTissueJiggle"
    );
    assert!(
        !desc.hosiery_stockings.is_empty(),
        "missing HosieryStockings"
    );
    assert!(
        !desc.abyssal_void_materials.is_empty(),
        "missing AbyssalVoid"
    );
    assert!(desc.has_hair_contact_rig);
    assert_eq!(desc.collider_proxy_count, 1);

    // Verify helper predicate directly.
    let face_set = BTreeSet::new();
    let eye_set = BTreeSet::new();
    let mask_slot = blueprint
        .mesh
        .submeshes
        .iter()
        .find(|s| s.name == "Face_Mask")
        .unwrap();
    assert!(is_helper_submesh_slot(mask_slot, &face_set, &eye_set).is_some());
}

#[test]
fn real_mirror_pmx_conversion_aha_kafka_escoffier_skirk() {
    let Some(mirror_root) = std::env::var_os("HOYOVERSE_MODEL_MIRROR") else {
        return;
    };
    let mirror = Path::new(&mirror_root);
    if !mirror.exists() {
        return;
    }

    let targets = [
        (
            "aeon_aha",
            "Aeon Aha",
            "hsr/chars/Aeon \u{2605} Aha/Aeon \u{2605} Aha/Aha.pmx",
        ),
        (
            "kafka",
            "Kafka",
            "hsr/chars/Kafka/\u{5361}\u{8299}\u{5361}.pmx",
        ),
        ("escoffier", "Escoffier", "gi/chars/Escoffier/Escoffier.pmx"),
        (
            "skirk",
            "Skirk",
            "gi/chars/Skirk/Skirk/\u{4e1d}\u{67ef}\u{514b}.pmx",
        ),
    ];

    let mut converted = 0usize;
    for (idx, (actor_id, display_name, rel_path)) in targets.iter().enumerate() {
        let full_path = mirror.join(rel_path);
        if !full_path.exists() {
            continue;
        }
        let bytes = std::fs::read(&full_path).expect("read mirror pmx");
        let model = parse_pmx(&bytes).expect("parse mirror pmx");
        let blueprint = build_rig_blueprint(&model).expect("build blueprint");
        let opts = PmxSummonRigOptions {
            actor_id: (*actor_id).to_owned(),
            display_name: (*display_name).to_owned(),
            object_id: 900 + idx as u64,
            stage_slot: StageSlot::Center,
            requested_scale: 1.0,
            unit_scale_to_meters: None,
        };
        let desc = pmx_blueprint_to_summon_rig(&blueprint, &opts).expect("convert to summon rig");
        validate_binding(&desc.summon_binding).expect("valid converted binding");
        assert!(
            (0.5..=3.5).contains(&desc.scaled_height_m),
            "{actor_id} scaled height {} out of humanoid range",
            desc.scaled_height_m
        );
        assert!(
            desc.retained_submeshes.iter().all(|s| {
                !s.tags.contains(&SemanticTag::FaceStencil)
                    && !s.tags.contains(&SemanticTag::EyeHighlight)
                    && !s.name_en.to_ascii_lowercase().contains("face_mask")
                    && !s.name_en.to_ascii_lowercase().contains("effect_01")
                    && !s.name_en.to_ascii_lowercase().contains("effect_05")
            }),
            "{actor_id} leaked helper submesh into retained slots"
        );

        let mut solver =
            HairContactSolver::from_rig_blueprint(&blueprint, desc.unit_scale_to_meters);
        let mut palette = vec![MAT4_IDENTITY; blueprint.skeleton.bones.len().max(1)];
        let head = quat_from_euler_yxz(0.2, -0.1, 0.15);
        let _ = solver.apply_with_head_pose(0.0, head, &mut palette);
        assert!(
            palette.iter().flatten().flatten().all(|v| v.is_finite()),
            "{actor_id} solver emitted non-finite matrix"
        );
        converted += 1;
    }

    assert_eq!(converted, 4, "expected all 4 mirrored PMX rigs to convert");
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn bevy_fixed_update_120hz_hair_contact_plugin() {
    use bevy::app::{App, FixedUpdate};
    use ef_vrm_summon_rig_bridge::{
        HAIR_SOLVER_HZ, PmxHairContactComponent, PmxHairContactMetricsResource,
        VrmSummonRigBevyPlugin,
    };

    let (solver, _, palette_len) = make_synthetic_aha_solver();
    let mut app = App::new();
    app.add_plugins(VrmSummonRigBevyPlugin);

    let mut comp = PmxHairContactComponent::from_solver(solver, palette_len);
    comp.head_rotation_xyzw = quat_from_euler_yxz(0.25, -0.15, 0.18);
    let entity = app.world_mut().spawn(comp).id();

    for _ in 0..6 {
        app.world_mut().run_schedule(FixedUpdate);
    }

    let metrics = app.world().resource::<PmxHairContactMetricsResource>();
    assert_eq!(metrics.fixed_hz, HAIR_SOLVER_HZ);
    assert_eq!(metrics.active_solver_entities, 1);
    assert_eq!(metrics.total_fixed_steps, 6);

    let entity_comp = app
        .world()
        .entity(entity)
        .get::<PmxHairContactComponent>()
        .expect("hair contact component");
    assert_eq!(entity_comp.step_count, 6);
    assert!(
        entity_comp
            .palette
            .iter()
            .flatten()
            .flatten()
            .all(|v| v.is_finite())
    );
    let attach = entity_comp
        .solver
        .check_attachment_and_lengths(&entity_comp.palette, entity_comp.palette[HEAD_JOINT]);
    assert!(attach.all_finite);
    assert!(attach.max_pivot_error_m < 1.0e-5);
    assert!(attach.max_length_error_m < 1.0e-5);
}

#[test]
fn pure_ascii_and_zero_spoiler_leak_check() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let files = [
        manifest_dir.join("src/pmx_hair_contact.rs"),
        manifest_dir.join("src/bevy_plugin.rs"),
        manifest_dir.join("src/lib.rs"),
        manifest_dir.join("tests/g98_aha_hair_contact_pmx_tests.rs"),
        repo_root.join("docs/game/AHA_HAIR_CONTACT_AND_PMX_BEVY_BRIDGE.md"),
    ];
    let forbidden = ["nihi", "lux"].concat();
    for path in &files {
        let bytes = std::fs::read(path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        for (idx, &b) in bytes.iter().enumerate() {
            assert!(
                b < 0x80,
                "non-ASCII byte {b:#x} at offset {idx} in {}",
                path.display()
            );
        }
        let text = std::str::from_utf8(&bytes)
            .expect("utf-8")
            .to_ascii_lowercase();
        assert!(
            !text.contains(&forbidden),
            "forbidden spoiler token detected in {}",
            path.display()
        );
    }
}
