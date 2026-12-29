// Shared pure-math helpers for Bevy 0.20 modular WESL shaders.
// Safe across vertex, fragment, and compute stages (zero derivative/discard ops).

fn safe_normalize_or_up(v: vec3<f32>) -> vec3<f32> {
    let len_sq = dot(v, v);
    if (len_sq <= constants::EPSILON_DENOM) {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    return v * inverseSqrt(len_sq);
}

fn clamp_velocity(v: vec3<f32>, max_speed: f32) -> vec3<f32> {
    let speed_sq = dot(v, v);
    let safe_max = max(max_speed, 0.001);
    if (speed_sq > safe_max * safe_max) {
        return v * (safe_max * inverseSqrt(speed_sq));
    }
    return v;
}

fn schlick_fresnel_vec3(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    let one_minus_cos = clamp(1.0 - cos_theta, 0.0, 1.0);
    return f0 + (vec3<f32>(1.0) - f0) * pow(one_minus_cos, 5.0);
}

fn schlick_fresnel_scalar(cos_theta: f32, f0: f32) -> f32 {
    let one_minus_cos = clamp(1.0 - cos_theta, 0.0, 1.0);
    let safe_f0 = clamp(f0, 0.0, 1.0);
    return safe_f0 + (1.0 - safe_f0) * pow(one_minus_cos, 5.0);
}

fn ggx_distribution(ndoth: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(constants::MATH_PI * denom * denom, constants::EPSILON_DENOM);
}

fn spectral_iridescence(phase: f32) -> vec3<f32> {
    let rgb = 0.5 + 0.5 * cos(constants::MATH_TAU * (phase + vec3<f32>(0.0, 0.3333, 0.6667)));
    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn grid_line_dist(coord: f32, period: f32) -> f32 {
    let cell = fract(coord / period);
    return min(cell, 1.0 - cell) * period;
}
