// Microcylinder anisotropic sheen and Solari bounce module for fabric/hosiery shading.
// Pure arithmetic across all pipeline stages with compile-time WESL feature gates.

import package::common_math::{schlick_fresnel_scalar, ggx_distribution};

@if(SOLARI_LIVE)
fn solari_sheen_gain() -> f32 {
    return constants::SOLARI_BOUNCE_GAIN;
}

@else
fn solari_sheen_gain() -> f32 {
    return 1.0;
}

@if(HOSIERY_ANISO)
fn eval_microcylinder_sheen(
    t: vec3<f32>,
    h_dir: vec3<f32>,
    cos_theta_v: f32,
    sheen_strength: f32,
    anisotropy: f32,
) -> f32 {
    let t_dot_h = clamp(dot(t, h_dir), -1.0, 1.0);
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let sin_theta_v = sqrt(max(1.0 - cos_theta_v * cos_theta_v, 0.0));
    let sheen_exp = 1.0 + constants::SHEEN_EXPONENT_SCALE * clamp(anisotropy, 0.0, 1.0);
    return sheen_strength * pow(sin_th, sheen_exp) * (0.35 + 0.65 * sin_theta_v);
}

@else
fn eval_microcylinder_sheen(
    t: vec3<f32>,
    h_dir: vec3<f32>,
    cos_theta_v: f32,
    sheen_strength: f32,
    anisotropy: f32,
) -> f32 {
    let _unused_t = dot(t, h_dir);
    let _unused_aniso = anisotropy;
    let grazing = clamp(1.0 - cos_theta_v, 0.0, 1.0);
    return sheen_strength * grazing * grazing * 0.65;
}

fn eval_sheen_radiance(
    n: vec3<f32>,
    t: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    sheen_strength: f32,
    anisotropy: f32,
    fresnel_f0: f32,
) -> vec3<f32> {
    let h_dir = normalize(l_dir + v_dir);
    let cos_theta_v = clamp(abs(dot(n, v_dir)), 0.05, 1.0);
    let ndoth = max(dot(n, h_dir), 0.0);
    let base_sheen = eval_microcylinder_sheen(t, h_dir, cos_theta_v, sheen_strength, anisotropy);
    let fresnel = schlick_fresnel_scalar(cos_theta_v, fresnel_f0);
    let spec_lobe = ggx_distribution(ndoth, 0.35);
    let energy = (base_sheen + fresnel * spec_lobe * 0.05) * solari_sheen_gain();
    return vec3<f32>(energy);
}
