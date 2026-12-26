//! Integration tests for live RTX 4090 Scene 11 volumetric holographic summon,
//! dual-layer sheer silk/fishnet hosiery anisotropy, and iridescent foil pedestal
//! compute pipeline (`wgpu 30.0.2`) plus graceful `skipped_no_adapter` fallback.

use ef_gpu_holo_summon_render::{
    FLAG_FOIL_CARD, FLAG_HOLO_SILHOUETTE, FLAG_HOSIERY_SPEC_ACTIVE, FLAG_HOSIERY_SPEC_MASKED,
    GpuHoloSummonRenderReport, GpuInitMode, HOLO_SUMMON_SCENE11_WGSL, HOLO_SUMMON_UNIFORM_BYTES,
    HoloRenderBackendKind, HoloSummonRenderError, HoloSummonUniforms, SCENE11_DEFAULT_SIZE,
    SCENE11_ENTRY_POINT, SCENE11_MIN_PSNR_DB, SCENE11_SHADER_NAME, SCENE11_UNIFORM_STRUCT_NAME,
    init_gpu_context, render_scene11_cpu_reference, run_gpu_holo_summon_showcase,
    run_gpu_holo_summon_showcase_json, run_gpu_holo_summon_showcase_with_mode,
    run_scene11_holo_summon, validate_capture_dims, validate_scene11_shader, workgroup_dispatch_2d,
};
use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
    validate_and_reflect_wgsl,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

#[test]
fn scene11_wgsl_validates_reflects_and_cross_compiles_cleanly() {
    let report = validate_scene11_shader().expect("scene11 WGSL must validate");
    assert!(report.validation_ok);
    assert_eq!(report.shader_name, SCENE11_SHADER_NAME);
    assert!(
        report
            .entry_points
            .contains(&SCENE11_ENTRY_POINT.to_owned())
    );
    assert_eq!(report.bindings.len(), 3);
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(
        report.bindings[0].struct_byte_size,
        Some(HOLO_SUMMON_UNIFORM_BYTES as u32)
    );
    assert_eq!(report.bindings[1].resource_kind, "storage_read_write");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");
    assert!(!HOLO_SUMMON_SCENE11_WGSL.contains("enable "));

    let spv = cross_compile_wgsl(
        SCENE11_SHADER_NAME,
        HOLO_SUMMON_SCENE11_WGSL,
        ShaderTargetBackend::Spirv,
    )
    .expect("SPIR-V compile");
    match spv {
        CompiledShaderArtifact::Spirv(words) => {
            assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            assert_eq!(words.len(), report.spirv_words);
        }
        other => panic!("expected SPIR-V artifact, got {other:?}"),
    }

    let msl = cross_compile_wgsl(
        SCENE11_SHADER_NAME,
        HOLO_SUMMON_SCENE11_WGSL,
        ShaderTargetBackend::Msl,
    )
    .expect("MSL compile");
    match msl {
        CompiledShaderArtifact::Msl(text) => {
            assert!(text.contains("metal_stdlib"));
            assert_eq!(text.len(), report.msl_out_bytes);
        }
        other => panic!("expected MSL artifact, got {other:?}"),
    }

    let wgsl = cross_compile_wgsl(
        SCENE11_SHADER_NAME,
        HOLO_SUMMON_SCENE11_WGSL,
        ShaderTargetBackend::Wgsl,
    )
    .expect("WGSL emit");
    match wgsl {
        CompiledShaderArtifact::Wgsl(text) => {
            let reparsed =
                validate_and_reflect_wgsl(SCENE11_SHADER_NAME, &text).expect("reparse WGSL");
            assert_eq!(reparsed.bindings, report.bindings);
            assert_eq!(reparsed.entry_points, report.entry_points);
        }
        other => panic!("expected WGSL artifact, got {other:?}"),
    }
}

#[test]
fn uniform_struct_offsets_and_alignment_match_wgsl_reflection_byte_for_byte() {
    let layout = reflect_struct_layout(
        SCENE11_SHADER_NAME,
        HOLO_SUMMON_SCENE11_WGSL,
        SCENE11_UNIFORM_STRUCT_NAME,
    )
    .expect("reflect HoloSummonUniforms");
    assert_eq!(layout.byte_size as usize, HOLO_SUMMON_UNIFORM_BYTES);
    assert_eq!(layout.byte_size % 16, 0);
    assert_eq!(layout.members.len(), 16);

    let uniforms = HoloSummonUniforms::canonical(256, 256);
    let bytes = uniforms.to_le_bytes();
    assert_eq!(bytes.len(), HOLO_SUMMON_UNIFORM_BYTES);

    for (idx, member) in layout.members.iter().enumerate() {
        assert_eq!(member.offset as usize, idx * 4, "member {}", member.name);
    }
    let read_u32 = |offset: u32| -> u32 {
        let s = offset as usize;
        u32::from_le_bytes(bytes[s..s + 4].try_into().expect("4 bytes"))
    };
    let read_f32 = |offset: u32| -> f32 {
        let s = offset as usize;
        f32::from_le_bytes(bytes[s..s + 4].try_into().expect("4 bytes"))
    };
    assert_eq!(read_u32(layout.members[0].offset), uniforms.width);
    assert_eq!(read_u32(layout.members[1].offset), uniforms.height);
    assert_eq!(read_u32(layout.members[2].offset), uniforms.march_steps);
    assert_eq!(read_u32(layout.members[3].offset), uniforms.seed);
    assert_eq!(read_f32(layout.members[4].offset), uniforms.holo_intensity);
    assert_eq!(read_f32(layout.members[5].offset), uniforms.scanline_freq);
    assert_eq!(
        read_f32(layout.members[6].offset),
        uniforms.scanline_strength
    );
    assert_eq!(read_f32(layout.members[7].offset), uniforms.phase_time);
    assert_eq!(read_f32(layout.members[8].offset), uniforms.denier_sheer);
    assert_eq!(
        read_f32(layout.members[9].offset),
        uniforms.anisotropic_ratio
    );
    assert_eq!(read_f32(layout.members[10].offset), uniforms.alpha_cutoff);
    assert_eq!(read_f32(layout.members[11].offset), uniforms.moire_filter);
    assert_eq!(read_f32(layout.members[12].offset), uniforms.foil_intensity);
    assert_eq!(read_f32(layout.members[13].offset), uniforms.coat_roughness);
    assert_eq!(read_f32(layout.members[14].offset), uniforms.hue_shift);
    assert_eq!(read_f32(layout.members[15].offset), uniforms.exposure);
}

#[test]
fn invalid_wgsl_is_rejected_fail_closed_by_shader_lab() {
    let err = validate_and_reflect_wgsl("broken_scene11.wgsl", "fn oops( -> f32 { return; }")
        .expect_err("invalid WGSL must fail validation");
    let wrapped: HoloSummonRenderError = err.into();
    assert!(matches!(wrapped, HoloSummonRenderError::ShaderLab(_)));
}

#[test]
fn validates_dimensions_and_workgroup_dispatch() {
    assert_eq!(validate_capture_dims(256, 256).expect("valid"), 65_536);
    assert!(matches!(
        validate_capture_dims(0, 64),
        Err(HoloSummonRenderError::InvalidDimensions { .. })
    ));
    assert!(matches!(
        validate_capture_dims(64, 4096),
        Err(HoloSummonRenderError::InvalidDimensions { .. })
    ));
    assert_eq!(workgroup_dispatch_2d(256, 256), (32, 32, 1));
    assert_eq!(workgroup_dispatch_2d(65, 63), (9, 8, 1));
}

#[test]
fn rejects_invalid_and_non_finite_uniforms() {
    let mut bad_steps = HoloSummonUniforms::canonical(64, 64);
    bad_steps.march_steps = 2;
    assert!(matches!(
        bad_steps.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "march_steps",
            ..
        })
    ));

    let mut bad_nan = HoloSummonUniforms::canonical(64, 64);
    bad_nan.holo_intensity = f32::NAN;
    assert!(matches!(
        bad_nan.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "holo_intensity",
            ..
        })
    ));

    let mut bad_denier = HoloSummonUniforms::canonical(64, 64);
    bad_denier.denier_sheer = 1.0;
    assert!(matches!(
        bad_denier.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "denier_sheer",
            ..
        })
    ));

    let mut bad_cutoff = HoloSummonUniforms::canonical(64, 64);
    bad_cutoff.alpha_cutoff = 0.99;
    assert!(matches!(
        bad_cutoff.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "alpha_cutoff",
            ..
        })
    ));

    let mut bad_exp = HoloSummonUniforms::canonical(64, 64);
    bad_exp.exposure = 0.0;
    assert!(matches!(
        bad_exp.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "exposure",
            ..
        })
    ));
}

#[test]
fn graceful_cpu_fallback_reports_skipped_no_adapter_and_zero_leaks() {
    let report = run_gpu_holo_summon_showcase_with_mode(GpuInitMode::ForceCpuFallback, 64, 64);
    assert!(
        report.all_passed,
        "fallback report failed: {:?}",
        report.error_message
    );
    assert!(report.adapter.skipped_no_adapter);
    assert_eq!(
        report.adapter.backend_kind,
        HoloRenderBackendKind::SkippedNoAdapterCpuFallback
    );
    assert_eq!(report.total_nan_pixels, 0);
    assert_eq!(report.total_leaked_bytes, 0);
    assert_ne!(report.report_digest, 0);

    let s11 = report.scene11_holo_summon.as_ref().expect("scene11 result");
    assert!(s11.passed);
    assert!(s11.skipped_no_adapter);
    assert!(s11.psnr_db >= SCENE11_MIN_PSNR_DB);
    assert_eq!(s11.nan_pixel_count, 0);
    assert_eq!(s11.leaked_bytes, 0);
    assert_eq!(s11.uniform_byte_size as usize, HOLO_SUMMON_UNIFORM_BYTES);
    assert!(s11.holo_silhouette_pixel_count > 0);
    assert!(s11.hosiery_spec_active_pixel_count > 0);
    assert!(s11.hosiery_spec_masked_pixel_count > 0);
    assert!(s11.foil_card_pixel_count > 0);
    assert_eq!(s11.hosiery_layer_presets.len(), 2);
}

#[test]
fn cpu_reference_is_deterministic_finite_and_covers_all_three_optical_layers() {
    let uniforms = HoloSummonUniforms::canonical(96, 96);
    let (frame_a, hdr_a) = render_scene11_cpu_reference(&uniforms).expect("cpu ref a");
    let (frame_b, hdr_b) = render_scene11_cpu_reference(&uniforms).expect("cpu ref b");
    assert_eq!(frame_a.pixels, frame_b.pixels);
    assert_eq!(hdr_a, hdr_b);
    assert!(hdr_a.iter().all(|px| px.iter().all(|c| c.is_finite())));

    let mut holo_px = 0_u64;
    let mut spec_on = 0_u64;
    let mut spec_off = 0_u64;
    let mut foil_px = 0_u64;
    for px in &hdr_a {
        let flags = px[3].round() as u32;
        if flags & FLAG_HOLO_SILHOUETTE != 0 {
            holo_px += 1;
        }
        if flags & FLAG_HOSIERY_SPEC_ACTIVE != 0 {
            spec_on += 1;
        }
        if flags & FLAG_HOSIERY_SPEC_MASKED != 0 {
            spec_off += 1;
        }
        if flags & FLAG_FOIL_CARD != 0 {
            foil_px += 1;
        }
    }
    assert!(
        holo_px > 50,
        "expected substantial hologram coverage: {holo_px}"
    );
    assert!(
        spec_on > 10,
        "expected active fishnet specular pixels: {spec_on}"
    );
    assert!(
        spec_off > 10,
        "expected masked fishnet pore pixels: {spec_off}"
    );
    assert!(
        foil_px > 50,
        "expected substantial foil card coverage: {foil_px}"
    );
}

#[test]
fn physical_uniform_modulation_changes_rendered_luminance_predictably() {
    let base = HoloSummonUniforms::canonical(64, 64);
    let mut bright_holo = base;
    bright_holo.holo_intensity = 2.0;
    bright_holo.scanline_strength = 0.0;

    let mut high_denier = base;
    high_denier.denier_sheer = 80.0;

    let (_, hdr_base) = render_scene11_cpu_reference(&base).expect("base");
    let (_, hdr_holo) = render_scene11_cpu_reference(&bright_holo).expect("bright holo");
    let (_, hdr_denier) = render_scene11_cpu_reference(&high_denier).expect("high denier");

    let mean_lum = |hdr: &[[f32; 4]]| -> f64 {
        hdr.iter()
            .map(|p| (p[0] * 0.2126 + p[1] * 0.7152 + p[2] * 0.0722) as f64)
            .sum::<f64>()
            / hdr.len() as f64
    };
    assert!(mean_lum(&hdr_holo) > mean_lum(&hdr_base));
    assert!((mean_lum(&hdr_denier) - mean_lum(&hdr_base)).abs() > 1.0e-4);
}

#[test]
fn live_showcase_runs_scene11_at_256x256_and_prints_metrics() {
    let report = run_gpu_holo_summon_showcase();
    assert!(
        report.all_passed,
        "scene11 showcase failed: {:?}",
        report.error_message
    );
    assert_eq!(report.total_nan_pixels, 0);
    assert_eq!(report.total_leaked_bytes, 0);
    assert_ne!(report.report_digest, 0);

    let s11 = report
        .scene11_holo_summon
        .as_ref()
        .expect("scene11 present");
    assert_eq!(s11.width, SCENE11_DEFAULT_SIZE);
    assert_eq!(s11.height, SCENE11_DEFAULT_SIZE);
    assert!(s11.psnr_db >= SCENE11_MIN_PSNR_DB);
    assert!(s11.ssim >= 0.98);
    assert_eq!(s11.nan_pixel_count, 0);
    assert_eq!(s11.leaked_bytes, 0);
    assert!(s11.holo_silhouette_pixel_count > 0);
    assert!(s11.hosiery_spec_active_pixel_count > 0);
    assert!(s11.hosiery_spec_masked_pixel_count > 0);
    assert!(s11.foil_card_pixel_count > 0);

    println!(
        "ADAPTER='{}' backend={} api={} driver='{}' skipped_no_adapter={}",
        report.adapter.adapter_name,
        report.adapter.backend_kind.label(),
        report.adapter.api_backend,
        report.adapter.driver_info,
        report.adapter.skipped_no_adapter
    );
    println!(
        "SCENE11={}x{} steps={} psnr={:.2}dB ssim={:.5} max_delta={} holo_px={} hosiery_on={} hosiery_off={} foil_px={} mean_lum={:.4} nan={} leak={} digest={:#018x}",
        s11.width,
        s11.height,
        s11.march_steps,
        s11.psnr_db,
        s11.ssim,
        s11.max_channel_delta,
        s11.holo_silhouette_pixel_count,
        s11.hosiery_spec_active_pixel_count,
        s11.hosiery_spec_masked_pixel_count,
        s11.foil_card_pixel_count,
        s11.mean_hdr_luminance,
        s11.nan_pixel_count,
        s11.leaked_bytes,
        s11.digest
    );
}

#[test]
fn scene11_direct_runs_are_deterministic_and_match_digest() {
    let ctx = init_gpu_context(GpuInitMode::Auto);
    let u11 = HoloSummonUniforms::canonical(256, 256);

    let (r_a, f_a) = run_scene11_holo_summon(&ctx, &u11).expect("scene11 a");
    let (r_b, f_b) = run_scene11_holo_summon(&ctx, &u11).expect("scene11 b");
    assert_eq!(r_a.digest, r_b.digest);
    assert_eq!(r_a.shader_digest, r_b.shader_digest);
    assert_eq!(f_a.pixels, f_b.pixels);
    assert!(r_a.passed && r_a.nan_pixel_count == 0 && r_a.leaked_bytes == 0);
}

#[test]
fn scene11_handles_non_multiple_workgroup_dimensions_cleanly() {
    let ctx = init_gpu_context(GpuInitMode::Auto);
    let u11 = HoloSummonUniforms::canonical(65, 63);
    let (res, frame) = run_scene11_holo_summon(&ctx, &u11).expect("odd dims scene11");
    assert!(res.passed);
    assert_eq!(res.width, 65);
    assert_eq!(res.height, 63);
    assert_eq!(frame.pixels.len(), 65 * 63);
    assert!(res.psnr_db >= SCENE11_MIN_PSNR_DB);
    assert_eq!(res.nan_pixel_count, 0);
    assert_eq!(res.leaked_bytes, 0);
}

#[test]
fn showcase_json_roundtrips_cleanly() {
    let json = run_gpu_holo_summon_showcase_json().expect("showcase json");
    let decoded: GpuHoloSummonRenderReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert!(decoded.all_passed);
    assert_eq!(decoded.total_nan_pixels, 0);
    assert_eq!(decoded.total_leaked_bytes, 0);
    let s11 = decoded.scene11_holo_summon.expect("scene11 present");
    assert!(s11.passed);
    assert_eq!(s11.uniform_byte_size, 64);
}
