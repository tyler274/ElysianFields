// Portable GPU-resident sub-ECS simulation step compute shader
// authored in native Bevy 0.20 WESL module syntax.

import package::common_math::{clamp_velocity};

struct SwarmStepUniforms {
    dt_secs: f32,
    gravity_y: f32,
    bounds_radius: f32,
    table_capacity: u32,
    archetype_id: u32,
    frame_index: u32,
    drag_factor: f32,
    pad0: u32,
    wind_x: f32,
    wind_y: f32,
    wind_z: f32,
    pad1: f32,
    min_life_epsilon: f32,
    max_speed: f32,
    bounce_damping: f32,
    pad2: f32,
};

struct SwarmParticleGpu {
    pos_life: vec4<f32>,
    vel_scale: vec4<f32>,
    entity_id: u32,
    alive_flag: u32,
    payload: u32,
    archetype_id: u32,
};

@group(0) @binding(0)
var<uniform> uniforms: SwarmStepUniforms;

@group(0) @binding(1)
var<storage, read_write> particles: array<SwarmParticleGpu>;

// Device-side counter layout:
//   [0] = live_count (input upper bound guarding active threads)
//   [1] = staged_deletions (atomic count of rows flagged dead during this step)
//   [2] = boundary_clamps (atomic count of rows bounced inside bounds_radius)
//   [3] = step_flags (bit 0 marks Solari live coupling active)
@group(0) @binding(2)
var<storage, read_write> step_counters: array<atomic<u32>>;

@if(REDUCED_MOTION)
fn swarm_motion_scale() -> f32 {
    return constants::REDUCED_MOTION_SPEED_SCALE;
}

@else
fn swarm_motion_scale() -> f32 {
    return 1.0;
}

@if(SOLARI_LIVE)
fn record_solari_flag() {
    let _prev = atomicOr(&step_counters[3], 1u);
}

@else
fn record_solari_flag() {
}

@compute @workgroup_size(constants::SWARM_WORKGROUP_X, 1, 1)
fn cs_gpu_ecs_swarm_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (arrayLength(&step_counters) < 4u) {
        return;
    }

    if (idx == 0u) {
        record_solari_flag();
    }

    let device_live_count = atomicLoad(&step_counters[0]);
    let upper_bound = min(device_live_count, min(uniforms.table_capacity, arrayLength(&particles)));
    if (idx >= upper_bound) {
        return;
    }

    var p = particles[idx];
    if (p.alive_flag == 0u) {
        return;
    }

    let dt = max(uniforms.dt_secs, 0.0);
    let motion_scale = swarm_motion_scale();
    let drag = clamp(uniforms.drag_factor, 0.0, 1.0);
    let wind = vec3<f32>(uniforms.wind_x, uniforms.wind_y, uniforms.wind_z) * motion_scale;
    let gravity = vec3<f32>(0.0, uniforms.gravity_y, 0.0) * motion_scale;

    var vel = p.vel_scale.xyz + (gravity + wind) * dt;
    vel = vel * drag;
    vel = clamp_velocity(vel, uniforms.max_speed * motion_scale);

    var pos = p.pos_life.xyz + vel * dt;
    let radius = max(uniforms.bounds_radius, 0.001);
    let dist_sq = dot(pos, pos);
    if (dist_sq > radius * radius) {
        let damping = clamp(uniforms.bounce_damping, 0.0, 1.0);
        pos = pos * (radius * inverseSqrt(dist_sq));
        vel = -vel * damping;
        atomicAdd(&step_counters[2], 1u);
    }

    let next_life = p.pos_life.w - dt;
    p.pos_life = vec4<f32>(pos, next_life);
    p.vel_scale = vec4<f32>(vel, p.vel_scale.w);

    if (next_life <= uniforms.min_life_epsilon) {
        p.alive_flag = 0u;
        atomicAdd(&step_counters[1], 1u);
    }

    particles[idx] = p;
}
