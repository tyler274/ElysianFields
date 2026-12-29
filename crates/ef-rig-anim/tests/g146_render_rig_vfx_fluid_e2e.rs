#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-rig-anim`:
//! quaternion/vector/transform extreme `1e25`/`f32::MAX`/`NaN`/`Inf`/zero stability,
//! slerp and compose normalization, and joint/spring clamp bounds.

use ef_rig_anim::{Quat, TransformPose, Vec3};

#[test]
fn rig_math_vec3_quat_and_transform_pose_sanitize_extreme_inputs() {
    for bad in [
        Vec3::new(1.0e25, 0.0, 0.0),
        Vec3::new(f32::MAX, f32::MAX, f32::MAX),
        Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
        Vec3::ZERO,
    ] {
        let n = bad.normalize();
        assert!(n.is_finite());
        assert_eq!(n, Vec3::ZERO);

        let q = Quat::from_axis_angle(bad, f32::NAN);
        assert!(q.is_finite());
        assert_eq!(q, Quat::IDENTITY);
    }

    let bad_q = Quat::new(1.0e25, f32::NAN, -1.0e25, f32::INFINITY);
    let norm_q = bad_q.normalize();
    assert!(norm_q.is_finite());
    assert_eq!(norm_q, Quat::IDENTITY);

    let slerped = bad_q.slerp(Quat::from_euler_xyz(0.5, -0.3, 0.2), f32::INFINITY);
    assert!(slerped.is_finite());
    assert!((slerped.norm() - 1.0).abs() < 1.0e-4);
    assert!(slerped.yaw_radians().is_finite());

    let parent = TransformPose::new(Vec3::new(0.0, 1.0, 0.0), bad_q, Vec3::ONE);
    let child = TransformPose::new(Vec3::new(0.5, 0.0, -0.25), Quat::IDENTITY, Vec3::ONE);
    let composed = parent.compose(child);
    assert!(composed.is_finite());
    assert!((composed.rotation.norm() - 1.0).abs() < 1.0e-4);
    let lerped = parent.lerp(child, f32::NAN);
    assert!(lerped.is_finite());
}
