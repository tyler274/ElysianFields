#![forbid(unsafe_code)]
//! Regression tests for the G140 audit of `ef-gpu-compute-kernels`.

use ef_gpu_compute_kernels::{
    RainParticleGpu, RainSimUniforms, TokenCompactUniforms, TokenSwarmRecordGpu,
    compact_token_swarm_cpu, step_rain_splash_cpu,
};

#[test]
fn rain_splash_cpu_sanitizes_non_finite_uniforms_without_nan_output() {
    let uniforms = RainSimUniforms {
        cam_center_dt: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY],
        box_half_extents_ground: [f32::INFINITY, f32::NAN, f32::INFINITY, f32::NAN],
        wind_fall: [
            f32::INFINITY,
            f32::NAN,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ],
        rain_params: [f32::NAN, f32::INFINITY, f32::INFINITY, f32::INFINITY],
        particle_count: 2,
        frame_index: 1,
        seed: 7,
        flags: 0,
    };
    let mut particles = [RainParticleGpu::default(); 2];
    let counters = step_rain_splash_cpu(&uniforms, &mut particles, false);
    assert_eq!(counters.active_count, 2);
    for p in &particles {
        assert!(p.pos_age.iter().all(|v| v.is_finite()));
        assert!(p.vel_life.iter().all(|v| v.is_finite()));
        assert!(p.splash_pos_strength.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn token_swarm_compact_culls_infinite_position_and_radius() {
    let uniforms = TokenCompactUniforms {
        token_count: 3,
        ..TokenCompactUniforms::default()
    };
    let tokens = [
        TokenSwarmRecordGpu {
            pos_radius: [f32::INFINITY, 0.0, 0.0, f32::INFINITY],
            stats_tint: [1.0, 1.0, 1.0, 0.0],
            entity_id: 1,
            bucket_id: 1,
            stack_count: 1,
            alive_flag: 1,
        },
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 0.0, 0.0, f32::INFINITY],
            stats_tint: [1.0, 1.0, 1.0, 0.0],
            entity_id: 2,
            bucket_id: 2,
            stack_count: 1,
            alive_flag: 1,
        },
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 2.0, 0.0, 1.0],
            stats_tint: [1.0, 1.0, 1.0, 0.0],
            entity_id: 3,
            bucket_id: 3,
            stack_count: 1,
            alive_flag: 1,
        },
    ];
    let mut visible_indices = [0_u32; 3];
    let res = compact_token_swarm_cpu(&uniforms, &tokens, &mut visible_indices);
    assert_eq!(res.total_alive, 3);
    assert_eq!(res.total_visible, 1);
    assert_eq!(res.culled_frustum, 2);
    assert_eq!(res.dispatch_args[1], 1);
    assert_eq!(visible_indices[0], 3);
}
