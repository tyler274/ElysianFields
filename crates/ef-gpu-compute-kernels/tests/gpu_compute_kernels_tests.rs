use std::collections::BTreeSet;
use std::mem::offset_of;

use ef_gpu_compute_kernels::{
    ACOUSTIC_FLAG_AIR_ABSORPTION, ACOUSTIC_FLAG_DOUBLE_SIDED, ACOUSTIC_PRIM_AABB,
    ACOUSTIC_PRIM_NONE, ACOUSTIC_PRIM_TRI, AcousticAabbGpu, AcousticBatchUniforms, AcousticRayGpu,
    AcousticRayResultGpu, AcousticTriGpu, ComputeKernelId, ComputeKernelSuiteReport,
    DEFAULT_ACOUSTIC_RAY_COUNT, DEFAULT_RAIN_PARTICLE_COUNT, DEFAULT_TOKEN_SWARM_COUNT,
    DEFAULT_WETNESS_ELEMENT_COUNT, INVALID_PRIM_INDEX, RainParticleGpu, RainSimUniforms,
    TOKEN_FLAG_BOX_CLIP, TOKEN_FLAG_CONE_CLIP, TOKEN_FLAG_MIN_STACK, TokenCompactUniforms,
    TokenSwarmRecordGpu, WORKGROUP_SIZE_X, WetnessElementGpu, WetnessStepUniforms, ceil_div,
    compact_token_swarm_cpu, dispatch_groups_for, step_rain_splash_cpu, step_wetness_rivulet_cpu,
    trace_acoustic_ray_batch_cpu, validate_all_kernels,
};
use ef_shader_lab::{
    CompiledShaderArtifact, ReflectedStructLayout, ShaderTargetBackend, WeslFeatureFlags,
    validate_and_reflect_wgsl,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

fn assert_layout_matches(
    layout: &ReflectedStructLayout,
    expected_size: u32,
    expected_members: &[(&str, usize)],
) {
    assert_eq!(
        layout.byte_size, expected_size,
        "struct {} byte size mismatch",
        layout.name
    );
    assert_eq!(
        layout.members.len(),
        expected_members.len(),
        "struct {} member count mismatch",
        layout.name
    );
    for (member, (name, offset)) in layout.members.iter().zip(expected_members.iter()) {
        assert_eq!(
            member.name, *name,
            "struct {} member name mismatch",
            layout.name
        );
        assert_eq!(
            member.offset as usize, *offset,
            "struct {}.{} byte offset mismatch",
            layout.name, name
        );
    }
}

#[test]
fn workgroup_dispatch_counts_match_spec() {
    assert_eq!(WORKGROUP_SIZE_X, 64);
    assert_eq!(dispatch_groups_for(DEFAULT_RAIN_PARTICLE_COUNT), 1024);
    assert_eq!(dispatch_groups_for(DEFAULT_ACOUSTIC_RAY_COUNT), 256);
    assert_eq!(dispatch_groups_for(DEFAULT_WETNESS_ELEMENT_COUNT), 256);
    assert_eq!(dispatch_groups_for(DEFAULT_TOKEN_SWARM_COUNT), 157);
    assert_eq!(ceil_div(0, 64), 0);
    assert_eq!(ceil_div(1, 64), 1);
    assert_eq!(ceil_div(64, 64), 1);
    assert_eq!(ceil_div(65, 64), 2);
    assert_eq!(ceil_div(100, 0), 0);
}

#[test]
fn all_four_wesl_kernels_validate_and_cross_compile_across_backends() {
    let suite = validate_all_kernels().expect("all 4 compute kernels must validate");
    assert_eq!(suite.total_kernels, 4);
    assert!(suite.all_valid);
    assert_ne!(suite.suite_digest, 0);

    let mut digests = BTreeSet::new();
    for entry in &suite.entries {
        let id = entry.kernel;
        let report = &entry.validation;
        assert!(report.validation_ok, "kernel {} failed", id.name());
        assert_eq!(report.entry_points, vec![id.entry_point().to_owned()]);
        assert_eq!(
            report.bindings.len(),
            id.expected_binding_count(),
            "binding count mismatch for {}",
            id.name()
        );
        assert!(report.wgsl_out_bytes > 0);
        assert!(report.spirv_words > 0);
        assert!(report.msl_out_bytes > 0);
        assert_ne!(report.digest, 0);
        assert!(
            digests.insert(report.digest),
            "duplicate digest for {}",
            id.name()
        );

        let wgsl = id
            .cross_compile(ShaderTargetBackend::Wgsl)
            .expect("WGSL output");
        match wgsl {
            CompiledShaderArtifact::Wgsl(text) => {
                assert_eq!(text.len(), report.wgsl_out_bytes);
                let reparsed = validate_and_reflect_wgsl(id.name(), &text)
                    .expect("emitted WGSL must re-parse cleanly");
                assert_eq!(reparsed.entry_points, report.entry_points);
                assert_eq!(reparsed.bindings, report.bindings);
            }
            other => panic!("expected WGSL artifact, got {other:?}"),
        }

        let spv = id
            .cross_compile(ShaderTargetBackend::Spirv)
            .expect("SPIR-V output");
        match spv {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.len(), report.spirv_words);
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V artifact, got {other:?}"),
        }

        let msl = id
            .cross_compile(ShaderTargetBackend::Msl)
            .expect("MSL output");
        match msl {
            CompiledShaderArtifact::Msl(text) => {
                assert_eq!(text.len(), report.msl_out_bytes);
                assert!(text.contains("metal_stdlib"));
            }
            other => panic!("expected MSL artifact, got {other:?}"),
        }

        println!(
            "KERNEL={} entry={} elements={} groups={} bindings={} wgsl={}B spv={}w msl={}B digest={:#018x}",
            id.name(),
            id.entry_point(),
            entry.default_elements,
            entry.default_dispatch_groups,
            report.bindings.len(),
            report.wgsl_out_bytes,
            report.spirv_words,
            report.msl_out_bytes,
            report.digest
        );
    }

    let encoded = serde_json::to_string(&suite).expect("serialize suite report");
    let decoded: ComputeKernelSuiteReport =
        serde_json::from_str(&encoded).expect("deserialize suite report");
    assert_eq!(suite, decoded);
}

#[test]
fn reduced_motion_variants_compile_cleanly_via_naga() {
    let reduced = WeslFeatureFlags {
        reduced_motion: true,
        ..WeslFeatureFlags::default()
    };
    for id in [
        ComputeKernelId::RainSplashSim,
        ComputeKernelId::WetnessRivuletStep,
    ] {
        let entry = id
            .validate_with_features(reduced)
            .expect("reduced motion variant must validate");
        assert!(entry.validation.validation_ok);
        let default_entry = id.validate().expect("default variant must validate");
        assert_ne!(
            entry.validation.digest,
            default_entry.validation.digest,
            "reduced_motion permutation should alter emitted shader for {}",
            id.name()
        );
    }
}

#[test]
fn all_pod_abi_structs_match_naga_reflection_byte_for_byte() {
    // 1. Rain splash sim
    let rain_u = ComputeKernelId::RainSplashSim
        .reflect_struct("RainSimUniforms")
        .expect("reflect RainSimUniforms");
    assert_layout_matches(
        &rain_u,
        RainSimUniforms::BYTE_SIZE as u32,
        &[
            ("cam_center_dt", offset_of!(RainSimUniforms, cam_center_dt)),
            (
                "box_half_extents_ground",
                offset_of!(RainSimUniforms, box_half_extents_ground),
            ),
            ("wind_fall", offset_of!(RainSimUniforms, wind_fall)),
            ("rain_params", offset_of!(RainSimUniforms, rain_params)),
            (
                "particle_count",
                offset_of!(RainSimUniforms, particle_count),
            ),
            ("frame_index", offset_of!(RainSimUniforms, frame_index)),
            ("seed", offset_of!(RainSimUniforms, seed)),
            ("flags", offset_of!(RainSimUniforms, flags)),
        ],
    );
    let rain_p = ComputeKernelId::RainSplashSim
        .reflect_struct("RainParticleGpu")
        .expect("reflect RainParticleGpu");
    assert_layout_matches(
        &rain_p,
        RainParticleGpu::BYTE_SIZE as u32,
        &[
            ("pos_age", offset_of!(RainParticleGpu, pos_age)),
            ("vel_life", offset_of!(RainParticleGpu, vel_life)),
            (
                "splash_pos_strength",
                offset_of!(RainParticleGpu, splash_pos_strength),
            ),
        ],
    );

    // 2. Acoustic ray batch
    let ac_u = ComputeKernelId::AcousticRayBatch
        .reflect_struct("AcousticBatchUniforms")
        .expect("reflect AcousticBatchUniforms");
    assert_layout_matches(
        &ac_u,
        AcousticBatchUniforms::BYTE_SIZE as u32,
        &[
            ("ray_count", offset_of!(AcousticBatchUniforms, ray_count)),
            ("aabb_count", offset_of!(AcousticBatchUniforms, aabb_count)),
            ("tri_count", offset_of!(AcousticBatchUniforms, tri_count)),
            ("flags", offset_of!(AcousticBatchUniforms, flags)),
            ("t_min", offset_of!(AcousticBatchUniforms, t_min)),
            (
                "air_coeff_low",
                offset_of!(AcousticBatchUniforms, air_coeff_low),
            ),
            (
                "air_coeff_mid",
                offset_of!(AcousticBatchUniforms, air_coeff_mid),
            ),
            (
                "air_coeff_high",
                offset_of!(AcousticBatchUniforms, air_coeff_high),
            ),
        ],
    );
    let ac_r = ComputeKernelId::AcousticRayBatch
        .reflect_struct("AcousticRayGpu")
        .expect("reflect AcousticRayGpu");
    assert_layout_matches(
        &ac_r,
        AcousticRayGpu::BYTE_SIZE as u32,
        &[
            ("origin_tmin", offset_of!(AcousticRayGpu, origin_tmin)),
            ("target_tmax", offset_of!(AcousticRayGpu, target_tmax)),
        ],
    );
    let ac_b = ComputeKernelId::AcousticRayBatch
        .reflect_struct("AcousticAabbGpu")
        .expect("reflect AcousticAabbGpu");
    assert_layout_matches(
        &ac_b,
        AcousticAabbGpu::BYTE_SIZE as u32,
        &[
            ("min_abs_low", offset_of!(AcousticAabbGpu, min_abs_low)),
            ("max_abs_mid", offset_of!(AcousticAabbGpu, max_abs_mid)),
            ("band_params", offset_of!(AcousticAabbGpu, band_params)),
        ],
    );
    let ac_t = ComputeKernelId::AcousticRayBatch
        .reflect_struct("AcousticTriGpu")
        .expect("reflect AcousticTriGpu");
    assert_layout_matches(
        &ac_t,
        AcousticTriGpu::BYTE_SIZE as u32,
        &[
            ("v0_abs_low", offset_of!(AcousticTriGpu, v0_abs_low)),
            ("v1_abs_mid", offset_of!(AcousticTriGpu, v1_abs_mid)),
            ("v2_abs_high", offset_of!(AcousticTriGpu, v2_abs_high)),
            ("tri_params", offset_of!(AcousticTriGpu, tri_params)),
        ],
    );
    let ac_out = ComputeKernelId::AcousticRayBatch
        .reflect_struct("AcousticRayResultGpu")
        .expect("reflect AcousticRayResultGpu");
    assert_layout_matches(
        &ac_out,
        AcousticRayResultGpu::BYTE_SIZE as u32,
        &[
            (
                "attenuation_avg",
                offset_of!(AcousticRayResultGpu, attenuation_avg),
            ),
            ("hit_dist", offset_of!(AcousticRayResultGpu, hit_dist)),
            ("hit_count", offset_of!(AcousticRayResultGpu, hit_count)),
            (
                "closest_prim_index",
                offset_of!(AcousticRayResultGpu, closest_prim_index),
            ),
            (
                "closest_prim_kind",
                offset_of!(AcousticRayResultGpu, closest_prim_kind),
            ),
        ],
    );

    // 3. Wetness rivulet step
    let wet_u = ComputeKernelId::WetnessRivuletStep
        .reflect_struct("WetnessStepUniforms")
        .expect("reflect WetnessStepUniforms");
    assert_layout_matches(
        &wet_u,
        WetnessStepUniforms::BYTE_SIZE as u32,
        &[
            ("step_params", offset_of!(WetnessStepUniforms, step_params)),
            (
                "intake_rates",
                offset_of!(WetnessStepUniforms, intake_rates),
            ),
            (
                "flow_rates_a",
                offset_of!(WetnessStepUniforms, flow_rates_a),
            ),
            (
                "flow_rates_b",
                offset_of!(WetnessStepUniforms, flow_rates_b),
            ),
            (
                "puddle_drain_rate",
                offset_of!(WetnessStepUniforms, puddle_drain_rate),
            ),
            (
                "element_count",
                offset_of!(WetnessStepUniforms, element_count),
            ),
            (
                "max_substeps",
                offset_of!(WetnessStepUniforms, max_substeps),
            ),
            ("flags", offset_of!(WetnessStepUniforms, flags)),
        ],
    );
    let wet_e = ComputeKernelId::WetnessRivuletStep
        .reflect_struct("WetnessElementGpu")
        .expect("reflect WetnessElementGpu");
    assert_layout_matches(
        &wet_e,
        WetnessElementGpu::BYTE_SIZE as u32,
        &[
            (
                "control_upper",
                offset_of!(WetnessElementGpu, control_upper),
            ),
            (
                "torso_channel",
                offset_of!(WetnessElementGpu, torso_channel),
            ),
            ("lower_meta", offset_of!(WetnessElementGpu, lower_meta)),
        ],
    );

    // 4. Token swarm compact
    let tok_u = ComputeKernelId::TokenSwarmCompact
        .reflect_struct("TokenCompactUniforms")
        .expect("reflect TokenCompactUniforms");
    assert_layout_matches(
        &tok_u,
        TokenCompactUniforms::BYTE_SIZE as u32,
        &[
            (
                "camera_pos_max_dist",
                offset_of!(TokenCompactUniforms, camera_pos_max_dist),
            ),
            (
                "camera_fwd_min_cos",
                offset_of!(TokenCompactUniforms, camera_fwd_min_cos),
            ),
            (
                "box_half_extents",
                offset_of!(TokenCompactUniforms, box_half_extents),
            ),
            ("token_count", offset_of!(TokenCompactUniforms, token_count)),
            (
                "vertex_count",
                offset_of!(TokenCompactUniforms, vertex_count),
            ),
            (
                "min_stack_count",
                offset_of!(TokenCompactUniforms, min_stack_count),
            ),
            ("flags", offset_of!(TokenCompactUniforms, flags)),
        ],
    );
    let tok_r = ComputeKernelId::TokenSwarmCompact
        .reflect_struct("TokenSwarmRecordGpu")
        .expect("reflect TokenSwarmRecordGpu");
    assert_layout_matches(
        &tok_r,
        TokenSwarmRecordGpu::BYTE_SIZE as u32,
        &[
            ("pos_radius", offset_of!(TokenSwarmRecordGpu, pos_radius)),
            ("stats_tint", offset_of!(TokenSwarmRecordGpu, stats_tint)),
            ("entity_id", offset_of!(TokenSwarmRecordGpu, entity_id)),
            ("bucket_id", offset_of!(TokenSwarmRecordGpu, bucket_id)),
            ("stack_count", offset_of!(TokenSwarmRecordGpu, stack_count)),
            ("alive_flag", offset_of!(TokenSwarmRecordGpu, alive_flag)),
        ],
    );
}

#[test]
fn rain_splash_cpu_parity_preserves_box_bounds_and_determinism() {
    let uniforms = RainSimUniforms {
        cam_center_dt: [5.0, 14.0, -3.0, 0.05],
        box_half_extents_ground: [20.0, 14.0, 20.0, 0.0],
        wind_fall: [3.0, 0.0, -1.5, -18.0],
        rain_params: [0.9, 0.35, 0.5, 30.0],
        particle_count: DEFAULT_RAIN_PARTICLE_COUNT,
        frame_index: 7,
        seed: 42,
        flags: 0,
    };

    let mut initial = Vec::with_capacity(DEFAULT_RAIN_PARTICLE_COUNT as usize);
    for i in 0..DEFAULT_RAIN_PARTICLE_COUNT {
        let f = i as f32;
        let y = if i % 16 == 0 {
            0.1
        } else {
            1.0 + (f * 0.13) % 25.0
        };
        let x = -30.0 + (f * 0.71) % 70.0;
        let z = -30.0 + (f * 0.37) % 60.0;
        initial.push(RainParticleGpu {
            pos_age: [x, y, z, (i % 5) as f32 * 0.4],
            vel_life: [0.0, -14.0, 0.0, 1.5],
            splash_pos_strength: [0.0, 0.0, 0.0, 0.0],
        });
    }

    let mut run_a = initial.clone();
    let mut run_b = initial;
    let c_a = step_rain_splash_cpu(&uniforms, &mut run_a, false);
    let c_b = step_rain_splash_cpu(&uniforms, &mut run_b, false);
    assert_eq!(c_a, c_b);
    assert_eq!(run_a, run_b);
    assert_eq!(c_a.active_count, DEFAULT_RAIN_PARTICLE_COUNT);
    assert!(c_a.splash_triggers > 0);
    assert!(c_a.respawn_count > 0);
    assert!(c_a.wrap_count > 0);

    let cam = uniforms.cam_center_dt;
    let half = uniforms.box_half_extents_ground;
    for p in &run_a {
        assert!(p.pos_age.iter().all(|v| v.is_finite()));
        assert!(p.vel_life.iter().all(|v| v.is_finite()));
        assert!(p.splash_pos_strength.iter().all(|v| v.is_finite()));
        assert!(p.pos_age[0] >= cam[0] - half[0] - 1.0e-3);
        assert!(p.pos_age[0] <= cam[0] + half[0] + 1.0e-3);
        assert!(p.pos_age[1] >= half[3] - 1.0e-3);
        assert!(p.pos_age[1] <= cam[1] + half[1] + 1.0e-3);
        assert!(p.pos_age[2] >= cam[2] - half[2] - 1.0e-3);
        assert!(p.pos_age[2] <= cam[2] + half[2] + 1.0e-3);
    }

    // Reduced motion moves particles less vertically than full motion.
    let mut full_one = [RainParticleGpu {
        pos_age: [5.0, 20.0, -3.0, 0.0],
        vel_life: [0.0, -14.0, 0.0, 4.0],
        splash_pos_strength: [0.0, 0.0, 0.0, 0.0],
    }];
    let mut reduced_one = full_one;
    let _ = step_rain_splash_cpu(&uniforms, &mut full_one, false);
    let _ = step_rain_splash_cpu(&uniforms, &mut reduced_one, true);
    assert!(reduced_one[0].pos_age[1] > full_one[0].pos_age[1]);
}

#[test]
fn acoustic_ray_batch_cpu_parity_bounds_and_intersections() {
    let aabbs = [AcousticAabbGpu {
        min_abs_low: [-1.0, -1.0, 4.0, 0.25],
        max_abs_mid: [1.0, 1.0, 5.0, 0.50],
        band_params: [0.75, 0.05, 1.0, 1.0],
    }];
    let tris = [AcousticTriGpu {
        v0_abs_low: [-2.0, -2.0, 8.0, 0.10],
        v1_abs_mid: [2.0, -2.0, 8.0, 0.40],
        v2_abs_high: [0.0, 2.0, 8.0, 0.70],
        tri_params: [0.02, 0.1, 1.0, 1.0],
    }];
    let rays = [
        // 0: unobstructed ray
        AcousticRayGpu {
            origin_tmin: [10.0, 0.0, 0.0, 0.001],
            target_tmax: [10.0, 0.0, 10.0, 0.0],
        },
        // 1: hits AABB only
        AcousticRayGpu {
            origin_tmin: [0.0, 0.0, 0.0, 0.001],
            target_tmax: [0.0, 0.0, 6.0, 0.0],
        },
        // 2: hits AABB and triangle
        AcousticRayGpu {
            origin_tmin: [0.0, 0.0, 0.0, 0.001],
            target_tmax: [0.0, 0.0, 12.0, 0.0],
        },
    ];
    let uniforms = AcousticBatchUniforms {
        ray_count: rays.len() as u32,
        aabb_count: aabbs.len() as u32,
        tri_count: tris.len() as u32,
        flags: ACOUSTIC_FLAG_DOUBLE_SIDED | ACOUSTIC_FLAG_AIR_ABSORPTION,
        ..AcousticBatchUniforms::default()
    };

    let mut results = [AcousticRayResultGpu::default(); 3];
    trace_acoustic_ray_batch_cpu(&uniforms, &rays, &aabbs, &tris, &mut results);

    for res in &results {
        assert!(res.attenuation_avg.iter().all(|v| v.is_finite()));
        assert!(res.attenuation_avg.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(res.hit_dist.is_finite() && res.hit_dist >= 0.0);
    }

    assert_eq!(results[0].hit_count, 0);
    assert_eq!(results[0].closest_prim_kind, ACOUSTIC_PRIM_NONE);
    assert_eq!(results[0].closest_prim_index, INVALID_PRIM_INDEX);

    assert_eq!(results[1].hit_count, 1);
    assert_eq!(results[1].closest_prim_kind, ACOUSTIC_PRIM_AABB);
    assert_eq!(results[1].closest_prim_index, 0);
    assert!((results[1].hit_dist - 4.0).abs() < 1.0e-4);
    assert!(results[1].attenuation_avg[0] > results[1].attenuation_avg[2]);

    assert_eq!(results[2].hit_count, 2);
    assert_eq!(results[2].closest_prim_kind, ACOUSTIC_PRIM_AABB);
    assert!(results[2].attenuation_avg[3] < results[1].attenuation_avg[3]);

    // Single-triangle reverse-facing hit check with double-sided flag.
    let back_ray = [AcousticRayGpu {
        origin_tmin: [0.0, 0.0, 10.0, 0.001],
        target_tmax: [0.0, 0.0, 6.0, 0.0],
    }];
    let tri_only_u = AcousticBatchUniforms {
        ray_count: 1,
        aabb_count: 0,
        tri_count: 1,
        flags: ACOUSTIC_FLAG_DOUBLE_SIDED,
        ..AcousticBatchUniforms::default()
    };
    let mut tri_res = [AcousticRayResultGpu::default(); 1];
    trace_acoustic_ray_batch_cpu(&tri_only_u, &back_ray, &[], &tris, &mut tri_res);
    assert_eq!(tri_res[0].hit_count, 1);
    assert_eq!(tri_res[0].closest_prim_kind, ACOUSTIC_PRIM_TRI);
    assert!((tri_res[0].hit_dist - 2.0).abs() < 1.0e-4);
}

#[test]
fn wetness_rivulet_cpu_parity_bounds_shelter_and_flow_continuity() {
    let uniforms = WetnessStepUniforms {
        step_params: [0.5, 1.0, 1.0, 0.05],
        element_count: DEFAULT_WETNESS_ELEMENT_COUNT,
        ..WetnessStepUniforms::default()
    };
    let mut states =
        vec![WetnessElementGpu::dry(0.0, 0.25); DEFAULT_WETNESS_ELEMENT_COUNT as usize];
    // Element 1: fully sheltered and wet -> upper skin drains/dries, total moisture decreases.
    states[1] = WetnessElementGpu {
        control_upper: [1.0, 0.25, 0.5, 0.6],
        torso_channel: [0.6, 0.5, 0.4, 0.7],
        lower_meta: [0.7, 0.5, 0.0, 0.0],
    };
    let sh_initial_total = 0.5 + 0.6 + 0.6 + 0.5 + 0.4 + 0.7 + 0.7;
    // Element 2: sheltered fabric-only check to compare skin vs fabric evaporation rates.
    states[2] = WetnessElementGpu {
        control_upper: [1.0, 0.0, 0.7, 0.0],
        torso_channel: [0.0, 0.0, 0.0, 0.0],
        lower_meta: [0.7, 0.0, 0.0, 0.0],
    };
    // Element 3: adversarial non-finite inputs must sanitize into [0, 1].
    states[3] = WetnessElementGpu {
        control_upper: [f32::NAN, f32::INFINITY, -2.0, 5.0],
        torso_channel: [f32::NEG_INFINITY, f32::NAN, 3.0, -0.5],
        lower_meta: [f32::NAN, 2.0, 0.0, 0.0],
    };

    let c = step_wetness_rivulet_cpu(&uniforms, &mut states, false);
    let _ = step_wetness_rivulet_cpu(&uniforms, &mut states, false);
    let _ = step_wetness_rivulet_cpu(&uniforms, &mut states, false);
    let c2 = step_wetness_rivulet_cpu(&uniforms, &mut states, false);
    assert_eq!(c.processed_count, DEFAULT_WETNESS_ELEMENT_COUNT);
    assert!(c2.active_rivulet_count > 0);
    assert!(c2.sheltered_drying_count >= 1);

    for elem in &states {
        assert!(elem.is_finite_and_bounded());
    }

    // Exposed element accumulates upper wetness and drives downstream clavicle -> cleavage -> bodice/skirt flow.
    let exp = states[0];
    assert!(exp.control_upper[3] > 0.0); // shoulder
    assert!(exp.torso_channel[0] > 0.0); // upper chest
    assert!(exp.torso_channel[1] > 0.0); // clavicle pool
    assert!(exp.torso_channel[2] > 0.0); // cleavage channel flux
    assert!(exp.torso_channel[3] > 0.0); // bodice wicking
    assert!(exp.lower_meta[0] > 0.0); // skirt hem

    // Sheltered element dries despite sky_occlusion == 1.0, losing total moisture.
    let sh = states[1];
    assert!(sh.control_upper[2] < 0.5); // face dried
    assert!(sh.control_upper[3] < 0.6); // shoulder dried
    let sh_final_total = sh.control_upper[2]
        + sh.control_upper[3]
        + sh.torso_channel[0]
        + sh.torso_channel[1]
        + sh.torso_channel[2]
        + sh.torso_channel[3]
        + sh.lower_meta[0];
    assert!(sh_final_total < sh_initial_total);

    // Without upper-body runoff, sheltered skin evaporates faster than porous fabric.
    let cmp = states[2];
    assert!(cmp.control_upper[2] < 0.7);
    assert!(cmp.lower_meta[0] < 0.7);
    let skin_ratio = cmp.control_upper[2] / 0.7;
    let fabric_ratio = cmp.lower_meta[0] / 0.7;
    assert!(skin_ratio < fabric_ratio);
}

#[test]
fn token_swarm_compact_cpu_parity_exact_counts_and_indirect_args() {
    let uniforms = TokenCompactUniforms {
        camera_pos_max_dist: [0.0, 0.0, 10.0, 25.0],
        camera_fwd_min_cos: [0.0, 0.0, -1.0, 0.5],
        box_half_extents: [15.0, 10.0, 15.0, 0.0],
        token_count: DEFAULT_TOKEN_SWARM_COUNT,
        vertex_count: 6,
        min_stack_count: 1,
        flags: TOKEN_FLAG_CONE_CLIP | TOKEN_FLAG_BOX_CLIP | TOKEN_FLAG_MIN_STACK,
    };

    let mut tokens = Vec::with_capacity(DEFAULT_TOKEN_SWARM_COUNT as usize);
    let mut expected_visible = Vec::new();
    for i in 0..DEFAULT_TOKEN_SWARM_COUNT {
        let entity_id = 1000 + i;
        let record = match i % 5 {
            // Visible alive token straight in front of camera inside box & distance.
            0 => {
                expected_visible.push(entity_id);
                TokenSwarmRecordGpu {
                    pos_radius: [(i % 3) as f32 * 0.5, 0.0, 0.0, 0.5],
                    stats_tint: [1.0, 1.0, 1.0, 0.0],
                    entity_id,
                    bucket_id: i / 10,
                    stack_count: 2,
                    alive_flag: 1,
                }
            }
            // Dead token.
            1 => TokenSwarmRecordGpu {
                pos_radius: [0.0, 0.0, 0.0, 0.5],
                stats_tint: [1.0, 1.0, 1.0, 0.0],
                entity_id,
                bucket_id: i / 10,
                stack_count: 1,
                alive_flag: 0,
            },
            // Zero-stack alive flag (treated as dead).
            2 => TokenSwarmRecordGpu {
                pos_radius: [0.0, 0.0, 0.0, 0.5],
                stats_tint: [1.0, 1.0, 1.0, 0.0],
                entity_id,
                bucket_id: i / 10,
                stack_count: 0,
                alive_flag: 1,
            },
            // Alive but behind camera (cone culled).
            3 => TokenSwarmRecordGpu {
                pos_radius: [0.0, 0.0, 20.0, 0.5],
                stats_tint: [1.0, 1.0, 1.0, 0.0],
                entity_id,
                bucket_id: i / 10,
                stack_count: 3,
                alive_flag: 1,
            },
            // Alive but outside world box & draw distance.
            _ => TokenSwarmRecordGpu {
                pos_radius: [80.0, 0.0, 0.0, 0.5],
                stats_tint: [1.0, 1.0, 1.0, 0.0],
                entity_id,
                bucket_id: i / 10,
                stack_count: 1,
                alive_flag: 1,
            },
        };
        tokens.push(record);
    }

    let mut visible_indices = vec![0u32; DEFAULT_TOKEN_SWARM_COUNT as usize];
    let res = compact_token_swarm_cpu(&uniforms, &tokens, &mut visible_indices);

    assert_eq!(res.dispatch_args[0], 6);
    assert_eq!(res.dispatch_args[1], expected_visible.len() as u32);
    assert_eq!(res.dispatch_args[2], 0);
    assert_eq!(res.dispatch_args[3], 0);
    assert_eq!(res.total_visible, expected_visible.len() as u32);
    assert_eq!(res.total_alive, 6000);
    assert_eq!(res.culled_dead, 4000);
    assert_eq!(res.culled_frustum, 4000);
    assert_eq!(res.total_alive, res.total_visible + res.culled_frustum);
    assert_eq!(res.total_alive + res.culled_dead, DEFAULT_TOKEN_SWARM_COUNT);
    assert_eq!(
        &visible_indices[..res.total_visible as usize],
        expected_visible.as_slice()
    );
}
