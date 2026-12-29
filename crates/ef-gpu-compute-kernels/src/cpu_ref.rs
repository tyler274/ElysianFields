//! Deterministic CPU parity reference steppers mirroring each WESL compute kernel.

use crate::abi::{
    ACOUSTIC_FLAG_AIR_ABSORPTION, ACOUSTIC_FLAG_DOUBLE_SIDED, ACOUSTIC_PRIM_AABB,
    ACOUSTIC_PRIM_NONE, ACOUSTIC_PRIM_TRI, AcousticAabbGpu, AcousticBatchUniforms, AcousticRayGpu,
    AcousticRayResultGpu, AcousticTriGpu, INVALID_PRIM_INDEX, RainParticleGpu, RainSimUniforms,
    TOKEN_FLAG_BOX_CLIP, TOKEN_FLAG_CONE_CLIP, TOKEN_FLAG_MIN_STACK, TokenCompactUniforms,
    TokenSwarmRecordGpu, WetnessElementGpu, WetnessStepUniforms,
};

const EPSILON_DENOM: f32 = 0.0001;
const DET_EPS: f32 = 1.0e-7;

/// Counters emitted by [`step_rain_splash_cpu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RainSimCounters {
    /// Active particle upper bound.
    pub active_count: u32,
    /// Number of ground impacts / splash spawns this step.
    pub splash_triggers: u32,
    /// Number of deterministic hash respawns this step.
    pub respawn_count: u32,
    /// Number of camera-box axis wraparounds this step.
    pub wrap_count: u32,
}

/// Counters emitted by [`step_wetness_rivulet_cpu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WetnessCounters {
    /// Total elements processed.
    pub processed_count: u32,
    /// Elements with `cleavage_channel_flux > 0.001`.
    pub active_rivulet_count: u32,
    /// Elements with saturated bodice or skirt hem (`>= 0.99`).
    pub saturated_garment_count: u32,
    /// Sheltered elements (`sky_occlusion >= 0.9`) actively drying.
    pub sheltered_drying_count: u32,
}

/// Indirect draw arguments and telemetry counters emitted by [`compact_token_swarm_cpu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TokenCompactResult {
    /// `[vertex_count, instance_count, first_vertex, first_instance]`.
    pub dispatch_args: [u32; 4],
    /// Alive records passing the alive predicate.
    pub total_alive: u32,
    /// Alive records passing visibility clipping (matches `dispatch_args[1]`).
    pub total_visible: u32,
    /// Dead records culled.
    pub culled_dead: u32,
    /// Alive records culled by distance, cone, or box clipping.
    pub culled_frustum: u32,
}

#[inline]
fn clamp_finite(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { lo }
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    clamp_finite(v, 0.0, 1.0)
}

#[inline]
fn clamp_rate(v: f32) -> f32 {
    clamp_finite(v, 0.0, 4.0)
}

#[inline]
fn pcg_hash(input: u32) -> u32 {
    let state = input.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let shift = (state >> 28).wrapping_add(4);
    let word = ((state >> shift) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

#[inline]
fn hash_unit_f32(state: u32) -> f32 {
    ((pcg_hash(state) & 0x00ff_ffff) as f32) * (1.0 / 16_777_216.0)
}

#[inline]
fn wrap_coord(val: f32, center: f32, half_extent: f32) -> f32 {
    if !val.is_finite() || !center.is_finite() || !half_extent.is_finite() {
        return if center.is_finite() { center } else { 0.0 };
    }
    let span = (half_extent * 2.0).max(0.002);
    let shifted = val - (center - half_extent);
    let wrapped = shifted - (shifted / span).floor() * span;
    let out = (center - half_extent) + wrapped;
    if out.is_finite() { out } else { center }
}

#[inline]
fn clamp_velocity(v: [f32; 3], max_speed: f32) -> [f32; 3] {
    let speed_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let safe_max = max_speed.max(0.001);
    if speed_sq > safe_max * safe_max && speed_sq.is_finite() {
        let scale = safe_max / speed_sq.sqrt();
        [v[0] * scale, v[1] * scale, v[2] * scale]
    } else if speed_sq.is_finite() {
        v
    } else {
        [0.0, 0.0, 0.0]
    }
}

#[inline]
fn safe_normalize_or_up(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !len_sq.is_finite() || len_sq <= EPSILON_DENOM {
        return [0.0, 1.0, 0.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn vec3_prefix(v: [f32; 4]) -> [f32; 3] {
    [v[0], v[1], v[2]]
}

/// CPU parity stepper matching `gpu_rain_splash_sim.wesl`.
pub fn step_rain_splash_cpu(
    uniforms: &RainSimUniforms,
    particles: &mut [RainParticleGpu],
    reduced_motion: bool,
) -> RainSimCounters {
    let motion_scale = if reduced_motion { 0.35 } else { 1.0 };
    let limit = (uniforms.particle_count as usize).min(particles.len());
    let mut counters = RainSimCounters {
        active_count: limit as u32,
        ..RainSimCounters::default()
    };

    let dt = clamp_finite(uniforms.cam_center_dt[3], 0.0, 0.25) * motion_scale;
    let cam = [
        clamp_finite(uniforms.cam_center_dt[0], -1.0e5, 1.0e5),
        clamp_finite(uniforms.cam_center_dt[1], -1.0e5, 1.0e5),
        clamp_finite(uniforms.cam_center_dt[2], -1.0e5, 1.0e5),
    ];
    let half = [
        clamp_finite(uniforms.box_half_extents_ground[0], 0.5, 1.0e5),
        clamp_finite(uniforms.box_half_extents_ground[1], 0.5, 1.0e5),
        clamp_finite(uniforms.box_half_extents_ground[2], 0.5, 1.0e5),
    ];
    let ground_y = clamp_finite(uniforms.box_half_extents_ground[3], -1.0e5, 1.0e5);
    let wind = [
        clamp_finite(uniforms.wind_fall[0], -1.0e3, 1.0e3) * motion_scale,
        clamp_finite(uniforms.wind_fall[1], -1.0e3, 1.0e3) * motion_scale,
        clamp_finite(uniforms.wind_fall[2], -1.0e3, 1.0e3) * motion_scale,
    ];
    let fall_speed = clamp_finite(uniforms.wind_fall[3], -1.0e3, -0.05) * motion_scale;
    let intensity = clamp_unit(uniforms.rain_params[0]);
    let bounce_damping = clamp_unit(uniforms.rain_params[1]);
    let splash_dur = clamp_finite(uniforms.rain_params[2], 0.05, 100.0);
    let max_speed = clamp_finite(uniforms.rain_params[3], 0.1, 1.0e3);

    for (idx, p) in particles.iter_mut().take(limit).enumerate() {
        let mut vel = clamp_velocity([wind[0], wind[1] + fall_speed, wind[2]], max_speed);
        let mut pos = [
            clamp_finite(p.pos_age[0], -1.0e6, 1.0e6) + vel[0] * dt,
            clamp_finite(p.pos_age[1], -1.0e6, 1.0e6) + vel[1] * dt,
            clamp_finite(p.pos_age[2], -1.0e6, 1.0e6) + vel[2] * dt,
        ];
        let mut age = clamp_finite(p.pos_age[3], 0.0, 1.0e5) + dt;
        let max_life = clamp_finite(p.vel_life[3], 0.1, 1.0e5);

        let mut splash_x = clamp_finite(p.splash_pos_strength[0], -1.0e6, 1.0e6);
        let mut splash_z = clamp_finite(p.splash_pos_strength[1], -1.0e6, 1.0e6);
        let mut splash_life = (clamp_finite(p.splash_pos_strength[2], 0.0, 100.0) - dt).max(0.0);
        let mut splash_strength = clamp_unit(p.splash_pos_strength[3]);
        if splash_life <= 0.0 {
            splash_strength = 0.0;
        }

        let mut did_respawn = false;
        if pos[1] <= ground_y {
            let bounce_y = ground_y + (ground_y - pos[1]) * bounce_damping;
            splash_x = pos[0];
            splash_z = pos[2];
            splash_life = splash_dur;
            splash_strength = intensity;
            counters.splash_triggers = counters.splash_triggers.saturating_add(1);
            pos[1] = bounce_y;
            did_respawn = true;
        }

        if did_respawn || age >= max_life {
            let h_base =
                (idx as u32) ^ uniforms.seed ^ uniforms.frame_index.wrapping_mul(0x9e37_79b9);
            let rx = hash_unit_f32(h_base.wrapping_add(11)) * 2.0 - 1.0;
            let ry = hash_unit_f32(h_base.wrapping_add(23));
            let rz = hash_unit_f32(h_base.wrapping_add(37)) * 2.0 - 1.0;
            pos = [
                cam[0] + rx * half[0],
                cam[1] + half[1] * (0.2 + 0.8 * ry),
                cam[2] + rz * half[2],
            ];
            age = 0.0;
            counters.respawn_count = counters.respawn_count.saturating_add(1);
        }

        let wx = wrap_coord(pos[0], cam[0], half[0]);
        let wy = wrap_coord(pos[1], cam[1], half[1]);
        let wz = wrap_coord(pos[2], cam[2], half[2]);
        if wx != pos[0] || wy != pos[1] || wz != pos[2] {
            counters.wrap_count = counters.wrap_count.saturating_add(1);
        }
        pos = [wx, wy.max(ground_y), wz];
        vel = clamp_velocity(vel, max_speed);

        p.pos_age = [pos[0], pos[1], pos[2], age];
        p.vel_life = [vel[0], vel[1], vel[2], max_life];
        p.splash_pos_strength = [splash_x, splash_z, splash_life, splash_strength];
    }

    counters
}

fn intersect_slab_aabb(
    origin: [f32; 3],
    dir: [f32; 3],
    t_min_in: f32,
    t_max_in: f32,
    bmin: [f32; 3],
    bmax: [f32; 3],
) -> Option<f32> {
    if !t_min_in.is_finite()
        || !t_max_in.is_finite()
        || !origin.iter().all(|v| v.is_finite())
        || !dir.iter().all(|v| v.is_finite())
        || !bmin.iter().all(|v| v.is_finite())
        || !bmax.iter().all(|v| v.is_finite())
    {
        return None;
    }
    let mut tmin = t_min_in.max(0.0);
    let mut tmax = t_max_in;
    for axis in 0..3 {
        if dir[axis].abs() <= 1.0e-8 {
            if origin[axis] < bmin[axis] || origin[axis] > bmax[axis] {
                return None;
            }
        } else {
            let inv_d = 1.0 / dir[axis];
            let mut t0 = (bmin[axis] - origin[axis]) * inv_d;
            let mut t1 = (bmax[axis] - origin[axis]) * inv_d;
            if t0 > t1 {
                core::mem::swap(&mut t0, &mut t1);
            }
            tmin = tmin.max(t0);
            tmax = tmax.min(t1);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmin.is_finite() && tmax.is_finite() && tmax >= t_min_in.max(0.0) {
        Some(tmin.max(t_min_in))
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct TriVerts {
    v0: [f32; 3],
    v1: [f32; 3],
    v2: [f32; 3],
}

fn intersect_moller_trumbore(
    origin: [f32; 3],
    dir: [f32; 3],
    tri: TriVerts,
    t_min_in: f32,
    t_max_in: f32,
    double_sided: bool,
) -> Option<f32> {
    let e1 = sub3(tri.v1, tri.v0);
    let e2 = sub3(tri.v2, tri.v0);
    let h = cross3(dir, e2);
    let det = dot3(e1, h);
    if !det.is_finite() {
        return None;
    }
    if double_sided {
        if det.abs() < DET_EPS {
            return None;
        }
    } else if det < DET_EPS {
        return None;
    }

    let inv_det = 1.0 / det;
    let s = sub3(origin, tri.v0);
    let u = inv_det * dot3(s, h);
    if !u.is_finite() || !(0.0..=1.0).contains(&u) {
        return None;
    }

    let q = cross3(s, e1);
    let v = inv_det * dot3(dir, q);
    if !v.is_finite() || v < 0.0 || u + v > 1.0 {
        return None;
    }

    let t = inv_det * dot3(e2, q);
    if !t.is_finite() || t < t_min_in || t > t_max_in {
        return None;
    }
    Some(t)
}

#[inline]
fn band_transmission(absorption: f32, floor_val: f32) -> f32 {
    let a = clamp_unit(absorption);
    let f = clamp_unit(floor_val);
    clamp_unit((1.0 - a).max(f))
}

/// CPU parity runner matching `gpu_acoustic_ray_batch.wesl`.
pub fn trace_acoustic_ray_batch_cpu(
    uniforms: &AcousticBatchUniforms,
    rays: &[AcousticRayGpu],
    aabbs: &[AcousticAabbGpu],
    tris: &[AcousticTriGpu],
    results: &mut [AcousticRayResultGpu],
) {
    let limit = (uniforms.ray_count as usize)
        .min(rays.len())
        .min(results.len());
    let aabb_lim = (uniforms.aabb_count as usize).min(aabbs.len());
    let tri_lim = (uniforms.tri_count as usize).min(tris.len());
    let global_double_sided = (uniforms.flags & ACOUSTIC_FLAG_DOUBLE_SIDED) != 0;
    let use_air = (uniforms.flags & ACOUSTIC_FLAG_AIR_ABSORPTION) != 0;

    for idx in 0..limit {
        let ray = rays[idx];
        let origin = vec3_prefix(ray.origin_tmin);
        let target = vec3_prefix(ray.target_tmax);
        if !origin.iter().all(|v| v.is_finite()) || !target.iter().all(|v| v.is_finite()) {
            results[idx] = AcousticRayResultGpu {
                attenuation_avg: [1.0, 1.0, 1.0, 1.0],
                hit_dist: 0.0,
                hit_count: 0,
                closest_prim_index: INVALID_PRIM_INDEX,
                closest_prim_kind: ACOUSTIC_PRIM_NONE,
            };
            continue;
        }
        let delta = sub3(target, origin);
        let seg_len = dot3(delta, delta).max(0.0).sqrt();
        let seg_len = if seg_len.is_finite() { seg_len } else { 0.0 };
        let max_dist = if ray.target_tmax[3].is_finite() && ray.target_tmax[3] > 0.0 {
            seg_len.min(ray.target_tmax[3])
        } else {
            seg_len
        };
        let uniform_t_min = clamp_finite(uniforms.t_min, 0.0, 1.0e6);
        let ray_t_min = clamp_finite(ray.origin_tmin[3], 0.0, 1.0e6);
        let t_min = uniform_t_min.max(ray_t_min);
        let dir = safe_normalize_or_up(delta);

        let mut gain = [1.0f32; 3];
        let mut closest_t = max_dist;
        let mut hit_count = 0u32;
        let mut closest_prim = INVALID_PRIM_INDEX;
        let mut closest_kind = ACOUSTIC_PRIM_NONE;

        if max_dist > t_min {
            for (i, box_item) in aabbs.iter().take(aabb_lim).enumerate() {
                if box_item.band_params[3] <= 0.0 {
                    continue;
                }
                if let Some(hit_t) = intersect_slab_aabb(
                    origin,
                    dir,
                    t_min,
                    max_dist,
                    vec3_prefix(box_item.min_abs_low),
                    vec3_prefix(box_item.max_abs_mid),
                ) {
                    let floor_v = box_item.band_params[1];
                    gain[0] *= band_transmission(box_item.min_abs_low[3], floor_v);
                    gain[1] *= band_transmission(box_item.max_abs_mid[3], floor_v);
                    gain[2] *= band_transmission(box_item.band_params[0], floor_v);
                    hit_count = hit_count.saturating_add(1);
                    if hit_t < closest_t {
                        closest_t = hit_t;
                        closest_prim = i as u32;
                        closest_kind = ACOUSTIC_PRIM_AABB;
                    }
                }
            }

            for (j, tri) in tris.iter().take(tri_lim).enumerate() {
                if tri.tri_params[3] <= 0.0 {
                    continue;
                }
                let ds = global_double_sided || tri.tri_params[2] > 0.5;
                let verts = TriVerts {
                    v0: vec3_prefix(tri.v0_abs_low),
                    v1: vec3_prefix(tri.v1_abs_mid),
                    v2: vec3_prefix(tri.v2_abs_high),
                };
                if let Some(hit_t) =
                    intersect_moller_trumbore(origin, dir, verts, t_min, max_dist, ds)
                {
                    let floor_v = tri.tri_params[0];
                    gain[0] *= band_transmission(tri.v0_abs_low[3], floor_v);
                    gain[1] *= band_transmission(tri.v1_abs_mid[3], floor_v);
                    gain[2] *= band_transmission(tri.v2_abs_high[3], floor_v);
                    hit_count = hit_count.saturating_add(1);
                    if hit_t < closest_t {
                        closest_t = hit_t;
                        closest_prim = j as u32;
                        closest_kind = ACOUSTIC_PRIM_TRI;
                    }
                }
            }
        }

        if use_air && max_dist > 0.0 {
            let air_low = clamp_finite(uniforms.air_coeff_low, 0.0, 100.0);
            let air_mid = clamp_finite(uniforms.air_coeff_mid, 0.0, 100.0);
            let air_high = clamp_finite(uniforms.air_coeff_high, 0.0, 100.0);
            gain[0] *= (-air_low * max_dist).exp();
            gain[1] *= (-air_mid * max_dist).exp();
            gain[2] *= (-air_high * max_dist).exp();
        }

        let g0 = clamp_unit(gain[0]);
        let g1 = clamp_unit(gain[1]);
        let g2 = clamp_unit(gain[2]);
        let avg = clamp_unit(0.2 * g0 + 0.35 * g1 + 0.45 * g2);

        results[idx] = AcousticRayResultGpu {
            attenuation_avg: [g0, g1, g2, avg],
            hit_dist: clamp_finite(closest_t, 0.0, max_dist.max(0.0)),
            hit_count,
            closest_prim_index: closest_prim,
            closest_prim_kind: closest_kind,
        };
    }
}

#[inline]
fn conservative_transfer(src: f32, dst: f32, rate: f32, dt: f32) -> (f32, f32) {
    let s = clamp_unit(src);
    let d = clamp_unit(dst);
    let r = clamp_rate(rate);
    let safe_dt = clamp_finite(dt, 0.0, 0.25);
    let capacity = (1.0 - d).max(0.0);
    let desired = (s * r * safe_dt).max(0.0);
    let transferred = desired.min(s).min(capacity).max(0.0);
    (clamp_unit(s - transferred), clamp_unit(d + transferred))
}

/// CPU parity stepper matching `gpu_wetness_rivulet_step.wesl`.
pub fn step_wetness_rivulet_cpu(
    uniforms: &WetnessStepUniforms,
    states: &mut [WetnessElementGpu],
    reduced_motion: bool,
) -> WetnessCounters {
    let motion_scale = if reduced_motion { 0.35 } else { 1.0 };
    let limit = (uniforms.element_count as usize).min(states.len());
    let mut counters = WetnessCounters::default();

    let total_dt = clamp_finite(uniforms.step_params[0], 0.0, 1.0) * motion_scale;
    let rain_intensity = clamp_unit(uniforms.step_params[1]);
    let base_dry = clamp_rate(uniforms.step_params[2]);
    let max_sub_dt = clamp_finite(uniforms.step_params[3], 0.005, 0.25);

    let intake_shoulder = clamp_rate(uniforms.intake_rates[0]);
    let intake_chest = clamp_rate(uniforms.intake_rates[1]);
    let puddle_gain = clamp_rate(uniforms.intake_rates[2]);
    let clav_threshold = clamp_finite(uniforms.intake_rates[3], 0.0, 0.95);

    let sh_to_clav = clamp_rate(uniforms.flow_rates_a[0]);
    let ch_to_clav = clamp_rate(uniforms.flow_rates_a[1]);
    let clav_to_clv = clamp_rate(uniforms.flow_rates_a[2]);
    let clv_to_bodice = clamp_rate(uniforms.flow_rates_a[3]);

    let clv_to_skirt = clamp_rate(uniforms.flow_rates_b[0]);
    let bodice_to_skirt = clamp_rate(uniforms.flow_rates_b[1]);
    let skin_evap = clamp_rate(uniforms.flow_rates_b[2]);
    let fabric_evap = clamp_rate(uniforms.flow_rates_b[3]);
    let puddle_drain = clamp_rate(uniforms.puddle_drain_rate);
    let max_steps = uniforms.max_substeps.clamp(1, 32);

    for elem in states.iter_mut().take(limit) {
        let sky_occ = clamp_unit(elem.control_upper[0]);
        let face_mask = clamp_unit(elem.control_upper[1]);
        let mut face_w = clamp_unit(elem.control_upper[2]);
        let mut shoulder_w = clamp_unit(elem.control_upper[3]);
        let mut upper_chest_w = clamp_unit(elem.torso_channel[0]);
        let mut clavicle_pool = clamp_unit(elem.torso_channel[1]);
        let mut cleavage_flux = clamp_unit(elem.torso_channel[2]);
        let mut bodice_wick = clamp_unit(elem.torso_channel[3]);
        let mut skirt_hem_w = clamp_unit(elem.lower_meta[0]);
        let mut puddle_w = clamp_unit(elem.lower_meta[1]);

        if total_dt > 0.0 {
            let steps = ((total_dt / max_sub_dt).ceil().clamp(1.0, max_steps as f32)) as u32;
            let sub_dt = total_dt / (steps as f32);
            let intake_factor = clamp_unit(rain_intensity * (1.0 - sky_occ));

            for _ in 0..steps {
                face_w = clamp_unit(face_w + intake_factor * face_mask * intake_shoulder * sub_dt);
                shoulder_w = clamp_unit(shoulder_w + intake_factor * intake_shoulder * sub_dt);
                upper_chest_w = clamp_unit(upper_chest_w + intake_factor * intake_chest * sub_dt);
                puddle_w = clamp_unit(puddle_w + intake_factor * puddle_gain * sub_dt);

                (shoulder_w, clavicle_pool) =
                    conservative_transfer(shoulder_w, clavicle_pool, sh_to_clav, sub_dt);
                (upper_chest_w, clavicle_pool) =
                    conservative_transfer(upper_chest_w, clavicle_pool, ch_to_clav, sub_dt);

                let clav_excess = (clavicle_pool - clav_threshold).max(0.0);
                if clav_excess > 0.0 {
                    let raw_flow = clav_excess * clav_to_clv * sub_dt;
                    let capacity = (1.0 - cleavage_flux).max(0.0);
                    let flow = raw_flow.min(clav_excess).min(capacity).max(0.0);
                    clavicle_pool = clamp_unit(clavicle_pool - flow);
                    cleavage_flux = clamp_unit(cleavage_flux + flow);
                }

                (cleavage_flux, bodice_wick) =
                    conservative_transfer(cleavage_flux, bodice_wick, clv_to_bodice, sub_dt);
                (cleavage_flux, skirt_hem_w) =
                    conservative_transfer(cleavage_flux, skirt_hem_w, clv_to_skirt, sub_dt);
                (bodice_wick, skirt_hem_w) =
                    conservative_transfer(bodice_wick, skirt_hem_w, bodice_to_skirt, sub_dt);

                let skin_keep = (-skin_evap * base_dry * sub_dt).exp();
                let fabric_keep = (-fabric_evap * base_dry * sub_dt).exp();
                let puddle_keep = (-puddle_drain * base_dry * sub_dt).exp();

                face_w = clamp_unit(face_w * skin_keep);
                shoulder_w = clamp_unit(shoulder_w * skin_keep);
                upper_chest_w = clamp_unit(upper_chest_w * skin_keep);
                clavicle_pool = clamp_unit(clavicle_pool * skin_keep);
                cleavage_flux = clamp_unit(cleavage_flux * skin_keep);
                bodice_wick = clamp_unit(bodice_wick * fabric_keep);
                skirt_hem_w = clamp_unit(skirt_hem_w * fabric_keep);
                puddle_w = clamp_unit(puddle_w * puddle_keep);
            }
        }

        let mean_wetness = clamp_unit(
            (face_w
                + shoulder_w
                + upper_chest_w
                + clavicle_pool
                + cleavage_flux
                + bodice_wick
                + skirt_hem_w)
                * (1.0 / 7.0),
        );
        let rivulet_active = if cleavage_flux > 0.001 { 1.0 } else { 0.0 };

        elem.control_upper = [sky_occ, face_mask, face_w, shoulder_w];
        elem.torso_channel = [upper_chest_w, clavicle_pool, cleavage_flux, bodice_wick];
        elem.lower_meta = [skirt_hem_w, puddle_w, mean_wetness, rivulet_active];

        counters.processed_count = counters.processed_count.saturating_add(1);
        if cleavage_flux > 0.001 {
            counters.active_rivulet_count = counters.active_rivulet_count.saturating_add(1);
        }
        if bodice_wick >= 0.99 || skirt_hem_w >= 0.99 {
            counters.saturated_garment_count = counters.saturated_garment_count.saturating_add(1);
        }
        if sky_occ >= 0.9 && base_dry > 0.0 {
            counters.sheltered_drying_count = counters.sheltered_drying_count.saturating_add(1);
        }
    }

    counters
}

/// CPU parity compactor matching `gpu_token_swarm_compact.wesl`.
pub fn compact_token_swarm_cpu(
    uniforms: &TokenCompactUniforms,
    tokens: &[TokenSwarmRecordGpu],
    visible_indices: &mut [u32],
) -> TokenCompactResult {
    let limit = (uniforms.token_count as usize).min(tokens.len());
    let mut out = TokenCompactResult {
        dispatch_args: [uniforms.vertex_count, 0, 0, 0],
        ..TokenCompactResult::default()
    };

    let require_min_stack = (uniforms.flags & TOKEN_FLAG_MIN_STACK) != 0;
    let min_stack = if require_min_stack {
        uniforms.min_stack_count.max(1)
    } else {
        1
    };
    let use_cone = (uniforms.flags & TOKEN_FLAG_CONE_CLIP) != 0;
    let use_box = (uniforms.flags & TOKEN_FLAG_BOX_CLIP) != 0;

    let cam_pos = vec3_prefix(uniforms.camera_pos_max_dist);
    let max_dist = clamp_finite(uniforms.camera_pos_max_dist[3], 0.001, f32::MAX);
    let cam_fwd = safe_normalize_or_up(vec3_prefix(uniforms.camera_fwd_min_cos));
    let min_cos = clamp_finite(uniforms.camera_fwd_min_cos[3], -1.0, 1.0);
    let box_half = [
        clamp_finite(uniforms.box_half_extents[0], 0.0, f32::MAX),
        clamp_finite(uniforms.box_half_extents[1], 0.0, f32::MAX),
        clamp_finite(uniforms.box_half_extents[2], 0.0, f32::MAX),
    ];

    for tok in tokens.iter().take(limit) {
        let is_alive = tok.alive_flag != 0 && tok.stack_count >= min_stack;
        if !is_alive {
            out.culled_dead = out.culled_dead.saturating_add(1);
            continue;
        }
        out.total_alive = out.total_alive.saturating_add(1);

        let pos = vec3_prefix(tok.pos_radius);
        let radius = tok.pos_radius[3].max(0.0);
        let offset = sub3(pos, cam_pos);
        let dist = dot3(offset, offset).max(0.0).sqrt();

        let mut visible = pos.iter().all(|v| v.is_finite())
            && tok.pos_radius[3].is_finite()
            && dist.is_finite()
            && dist <= max_dist + radius;

        if visible && use_cone && dist > radius + 1.0e-5 {
            let dir = [offset[0] / dist, offset[1] / dist, offset[2] / dist];
            let forward_proj = dot3(offset, cam_fwd);
            if forward_proj < -radius || dot3(dir, cam_fwd) < min_cos {
                visible = false;
            }
        }

        if visible
            && use_box
            && (pos[0].abs() > box_half[0] + radius
                || pos[1].abs() > box_half[1] + radius
                || pos[2].abs() > box_half[2] + radius)
        {
            visible = false;
        }

        if !visible {
            out.culled_frustum = out.culled_frustum.saturating_add(1);
            continue;
        }

        let slot = out.dispatch_args[1] as usize;
        out.dispatch_args[1] = out.dispatch_args[1].saturating_add(1);
        out.total_visible = out.total_visible.saturating_add(1);
        if slot < visible_indices.len() {
            visible_indices[slot] = tok.entity_id;
        }
    }

    out
}
