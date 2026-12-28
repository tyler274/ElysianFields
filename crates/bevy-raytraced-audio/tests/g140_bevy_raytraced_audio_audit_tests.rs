#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use bevy_raytraced_audio::{
    Aabb, AcousticBvh, AcousticConfig, AcousticRaytracer, AcousticScene, AcousticTriangle,
    EmitterPose, ListenerPose, MAX_OCCLUSION_CONE_RAYS, MAX_OCCLUSION_HITS_PER_RAY,
    MAX_REFLECTION_RAYS, MAX_ROOM_PROBE_RAYS, MAX_SURFACE_HITS, MAX_TRACE_DISTANCE_M,
    MaterialPreset, Ray, Vec3,
};

#[test]
fn aabb_intersect_ray_rejects_non_finite_rays() {
    let box_unit = Aabb {
        min: Vec3::new(-1.0, -1.0, -1.0),
        max: Vec3::new(1.0, 1.0, 1.0),
    };
    let nan_dir_ray = Ray {
        origin: Vec3::ZERO,
        dir: Vec3::new(f32::NAN, 0.0, 0.0),
    };
    let inf_origin_ray = Ray {
        origin: Vec3::new(f32::INFINITY, 0.0, 0.0),
        dir: Vec3::RIGHT,
    };
    assert_eq!(box_unit.intersect_ray(nan_dir_ray, 100.0), None);
    assert_eq!(box_unit.intersect_ray(inf_origin_ray, 100.0), None);
    assert_eq!(
        box_unit.intersect_ray(Ray::new(Vec3::ZERO, Vec3::RIGHT), f32::NAN),
        None
    );
}

#[test]
fn bvh_all_hits_sorted_caps_output_and_keeps_ascending_order() {
    let mut tris = Vec::new();
    for i in 0..24 {
        let z = 1.0 + i as f32 * 0.5;
        tris.push(AcousticTriangle::new(
            Vec3::new(-2.0, -2.0, z),
            Vec3::new(2.0, -2.0, z),
            Vec3::new(0.0, 2.0, z),
            MaterialPreset::Wood.id(),
            i,
        ));
    }
    let bvh = AcousticBvh::build(tris);
    let ray = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0));
    let hits = bvh.all_hits_sorted(ray, 0.01, 50.0, 5);
    assert_eq!(hits.len(), 5);
    for pair in hits.windows(2) {
        assert!(pair[0].t <= pair[1].t);
    }
    assert!((hits[0].t - 1.0).abs() < 1e-4);
    assert!((hits[4].t - 3.0).abs() < 1e-4);

    let nan_ray = Ray {
        origin: Vec3::new(f32::NAN, 0.0, 0.0),
        dir: Vec3::new(0.0, 0.0, 1.0),
    };
    assert!(bvh.all_hits_sorted(nan_ray, 0.01, 50.0, 5).is_empty());
}

#[test]
fn triangle_translate_sanitizes_overflowing_coordinates() {
    let mut tri = AcousticTriangle::new(
        Vec3::new(f32::MAX * 0.75, 0.0, 0.0),
        Vec3::new(f32::MAX * 0.75, 1.0, 0.0),
        Vec3::new(f32::MAX * 0.75, 0.0, 1.0),
        MaterialPreset::Stone.id(),
        1,
    );
    tri.translate(Vec3::new(f32::MAX * 0.75, 0.0, 0.0));
    assert!(tri.v0.is_finite());
    assert!(tri.v1.is_finite());
    assert!(tri.v2.is_finite());
}

#[test]
fn acoustic_config_validate_enforces_ray_hit_and_distance_caps() {
    let base = AcousticConfig::default();
    assert!(base.validate().is_ok());

    let bad_configs = [
        AcousticConfig {
            occlusion_cone_rays: MAX_OCCLUSION_CONE_RAYS + 1,
            ..base
        },
        AcousticConfig {
            occlusion_cone_radius_m: f32::NAN,
            ..base
        },
        AcousticConfig {
            max_occlusion_hits_per_ray: MAX_OCCLUSION_HITS_PER_RAY + 1,
            ..base
        },
        AcousticConfig {
            reflection_rays: MAX_REFLECTION_RAYS + 1,
            ..base
        },
        AcousticConfig {
            room_probe_rays: MAX_ROOM_PROBE_RAYS + 1,
            ..base
        },
        AcousticConfig {
            surface_hit_threshold: -0.1,
            ..base
        },
        AcousticConfig {
            max_surface_hits: MAX_SURFACE_HITS + 1,
            ..base
        },
        AcousticConfig {
            max_distance_m: MAX_TRACE_DISTANCE_M + 1.0,
            ..base
        },
        AcousticConfig {
            room_probe_max_dist_m: f32::INFINITY,
            ..base
        },
    ];

    for cfg in bad_configs {
        assert!(AcousticRaytracer::new(cfg).is_err());
    }
}

#[test]
fn trace_emitter_keeps_finite_outputs_on_extreme_coordinates() {
    let tracer = AcousticRaytracer::with_defaults();
    let scene = AcousticScene::empty();
    let listener = ListenerPose::new(
        Vec3::new(-f32::MAX * 0.75, 0.0, 0.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let emitter = EmitterPose::new(7, Vec3::new(f32::MAX * 0.75, 0.0, 0.0));
    let res = tracer.trace_emitter(&scene, listener, emitter);
    assert!(res.distance_m.is_finite());
    assert!(res.propagation_delay_s.is_finite());
    assert!(res.doppler_ratio.is_finite());
    assert_eq!(res.distance_gain, 0.0);
    assert!(res.early_reflections.is_empty());
}

#[test]
fn raytraced_audio_source_files_are_strictly_pure_ascii() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = fs::read_dir(&src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs source");
            assert!(
                content.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}
