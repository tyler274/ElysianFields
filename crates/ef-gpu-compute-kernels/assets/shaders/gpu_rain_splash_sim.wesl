// Portable 65,536-particle wind-slanted raindrop advection, ground-plane bounce/splash
// trigger, deterministic hash respawn, and camera-box wraparound compute kernel.
// Authored in native Bevy 0.20 WESL module syntax.

import package::common_math::{clamp_velocity};

struct RainSimUniforms {
    cam_center_dt: vec4<f32>,
    box_half_extents_ground: vec4<f32>,
    wind_fall: vec4<f32>,
    rain_params: vec4<f32>,
    particle_count: u32,
    frame_index: u32,
    seed: u32,
    flags: u32,
};

struct RainParticleGpu {
    pos_age: vec4<f32>,
    vel_life: vec4<f32>,
    splash_pos_strength: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: RainSimUniforms;

@group(0) @binding(1)
var<storage, read_write> particles: array<RainParticleGpu>;

// Device-side counter layout:
//   [0] = active_count (input upper bound guarding active threads)
//   [1] = splash_triggers (atomic ground-plane bounce/splash count)
//   [2] = respawn_count (atomic deterministic hash respawn count)
//   [3] = wrap_count (atomic camera-box axis wraparound count)
@group(0) @binding(2)
var<storage, read_write> counters: array<atomic<u32>>;

fn pcg_hash(input: u32) -> u32 {
    let state = input * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash_unit_f32(state: u32) -> f32 {
    return f32(pcg_hash(state) & 0x00ffffffu) * (1.0 / 16777216.0);
}

fn wrap_coord(val: f32, center: f32, half_extent: f32) -> f32 {
    let span = max(half_extent * 2.0, 0.002);
    let shifted = val - (center - half_extent);
    let wrapped = shifted - floor(shifted / span) * span;
    return (center - half_extent) + wrapped;
}

@if(REDUCED_MOTION)
fn rain_motion_scale() -> f32 {
    return constants::REDUCED_MOTION_SPEED_SCALE;
}

@else
fn rain_motion_scale() -> f32 {
    return 1.0;
}

@compute @workgroup_size(constants::SWARM_WORKGROUP_X, 1, 1)
fn cs_rain_splash_sim(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (arrayLength(&counters) < 4u) {
        return;
    }

    let limit = min(uniforms.particle_count, arrayLength(&particles));
    if (idx >= limit) {
        return;
    }

    var p = particles[idx];
    let dt = clamp(uniforms.cam_center_dt.w, 0.0, 0.25) * rain_motion_scale();
    let cam_center = uniforms.cam_center_dt.xyz;
    let half_ext = max(uniforms.box_half_extents_ground.xyz, vec3<f32>(0.5, 0.5, 0.5));
    let ground_y = uniforms.box_half_extents_ground.w;
    let wind = uniforms.wind_fall.xyz * rain_motion_scale();
    let fall_speed = min(uniforms.wind_fall.w, -0.05) * rain_motion_scale();
    let intensity = clamp(uniforms.rain_params.x, 0.0, 1.0);
    let bounce_damping = clamp(uniforms.rain_params.y, 0.0, 1.0);
    let splash_dur = max(uniforms.rain_params.z, 0.05);
    let max_speed = max(uniforms.rain_params.w, 0.1);

    // Advect raindrop along wind-slanted velocity.
    var vel = vec3<f32>(wind.x, wind.y + fall_speed, wind.z);
    vel = clamp_velocity(vel, max_speed);
    var pos = p.pos_age.xyz + vel * dt;
    var age = p.pos_age.w + dt;
    let max_life = max(p.vel_life.w, 0.1);

    // Decay active splash ripple lifetime.
    var splash_xz = p.splash_pos_strength.xy;
    var splash_life = max(p.splash_pos_strength.z - dt, 0.0);
    var splash_strength = p.splash_pos_strength.w;
    if (splash_life <= 0.0) {
        splash_strength = 0.0;
    }

    var did_respawn = false;

    // Ground-plane bounce and splash trigger.
    if (pos.y <= ground_y) {
        let bounce_y = ground_y + (ground_y - pos.y) * bounce_damping;
        splash_xz = vec2<f32>(pos.x, pos.z);
        splash_life = splash_dur;
        splash_strength = intensity;
        atomicAdd(&counters[1], 1u);

        pos.y = bounce_y;
        did_respawn = true;
    }

    // Deterministic hash respawn on ground hit or lifetime expiry.
    if (did_respawn || age >= max_life) {
        let h_base = idx ^ uniforms.seed ^ (uniforms.frame_index * 0x9e3779b9u);
        let rx = hash_unit_f32(h_base + 11u) * 2.0 - 1.0;
        let ry = hash_unit_f32(h_base + 23u);
        let rz = hash_unit_f32(h_base + 37u) * 2.0 - 1.0;
        pos = vec3<f32>(
            cam_center.x + rx * half_ext.x,
            cam_center.y + half_ext.y * (0.2 + 0.8 * ry),
            cam_center.z + rz * half_ext.z,
        );
        age = 0.0;
        atomicAdd(&counters[2], 1u);
    }

    // Camera-box wraparound preserves uniform precipitation around a moving camera.
    let wx = wrap_coord(pos.x, cam_center.x, half_ext.x);
    let wy = wrap_coord(pos.y, cam_center.y, half_ext.y);
    let wz = wrap_coord(pos.z, cam_center.z, half_ext.z);
    if (wx != pos.x || wy != pos.y || wz != pos.z) {
        atomicAdd(&counters[3], 1u);
    }
    pos = vec3<f32>(wx, wy, wz);

    // Ensure final particle height does not sit below ground after wrap.
    if (pos.y < ground_y) {
        pos.y = ground_y;
    }

    p.pos_age = vec4<f32>(pos, age);
    p.vel_life = vec4<f32>(vel, max_life);
    p.splash_pos_strength = vec4<f32>(splash_xz.x, splash_xz.y, splash_life, splash_strength);
    particles[idx] = p;
}
