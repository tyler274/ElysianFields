#![forbid(unsafe_code)]
//! WGSL shader validation, resource reflection, ABI checking, and multi-backend
//! cross-compilation (`WGSL`, `SPIR-V`, `MSL`) powered by `naga 30.0.2`.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod catalog;
pub mod dlss5_neural_pt;
pub mod reflector;
pub mod wesl_pipeline;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    RegisterCustomWgslCommand, ShaderLabBevyPlugin, ShaderLabCatalogResource, ShaderLabSystemSet,
    build_bevy_shader,
};

pub use catalog::{
    BVH_PATHTRACE_INLINE_WGSL, CARD_FOIL_TABLETOP_WGSL, CLOTH_HAIR_COMPUTE_SHADERS,
    HOSIERY_FISHNET_OPTICS_II_WGSL, HOSIERY_FISHNET_PBR_WGSL, LSS_HAIR_STRAND_STEP_WGSL,
    NRC_ONLINE_CACHE_WGSL, PATHTRACE_TABLETOP_SHADERS, RESTIR_DI_GI_WGSL, ShaderId, ShaderOrigin,
    ShaderSuiteReport, TABLETOP_CARD_PATHTRACE_WGSL, UNIFIED_PATH_RESERVOIR_BYTES,
    XPBD_CLOTH_SOLVE_WGSL, run_shader_lab_showcase, validate_all_shaders,
    validate_cloth_hair_compute_shaders, verify_hosiery_uniform_layout,
    verify_unified_path_reservoir_layout,
};
pub use dlss5_neural_pt::{
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_NEURAL_RADIANCE_WGSL, DLSS5_NEURAL_RAY_RECON_WGSL,
    DLSS5_SEMANTIC_CLASS_COUNT, DLSS5_SHADER_KANI_HARNESS_COUNT, DLSS5_UNIFORM_BYTES,
    Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms, Dlss5ShaderError, Dlss5ShaderSuiteReport,
    SEMANTIC_CLASS_CLEAR_VINYL, SEMANTIC_CLASS_DEFAULT, SEMANTIC_CLASS_FOIL,
    SEMANTIC_CLASS_GEMSTONE, SEMANTIC_CLASS_HOSIERY, SEMANTIC_CLASS_SATIN, SEMANTIC_CLASS_SKIN,
    SEMANTIC_CLASS_VELVET, clamp_energy_bps, is_valid_semantic_class, spatial_halving_policy_valid,
    style_lock_blend_bps_valid, validate_dlss5_radiance_uniforms,
    validate_dlss5_ray_recon_uniforms, validate_dlss5_shaders, verify_uniform_16_byte_alignment,
};
pub use reflector::{
    CompiledShaderArtifact, ReflectedBinding, ReflectedStructLayout, ReflectedStructMember,
    ShaderLabError, ShaderTargetBackend, ShaderValidationReport, cross_compile_wgsl,
    reflect_struct_layout, validate_and_reflect_wgsl,
};
pub use wesl_pipeline::{
    WESL_CARD_FOIL_TABLETOP, WESL_COMMON_MATH, WESL_GPU_ECS_SWARM_STEP, WESL_HOLOGRAM_AVATAR,
    WESL_HOSIERY_ANISOTROPIC, WESL_PBR_SHEEN, WeslCompileOptions, WeslCompiledShader, WeslError,
    WeslFeatureFlags, WeslModuleId, WeslPermutationReport, WeslSuiteReport, compile_wesl_module,
    compile_wesl_source, validate_all_wesl_permutations, verify_wesl_syntax_hygiene,
};

#[cfg(test)]
mod tests {
    use ef_viewport_wgpu_bridge::{HOSIERY_UNIFORM_BLOCK_SIZE, HosieryUniformBlock};

    use super::*;

    const SPIRV_MAGIC: u32 = 0x0723_0203;

    fn assert_shader_roundtrip(id: ShaderId, expected_entries: &[&str]) {
        let report = id
            .validate()
            .unwrap_or_else(|err| panic!("shader {} failed validation: {err}", id.name()));
        assert!(report.validation_ok);
        assert_eq!(report.shader_name, id.name());
        assert!(report.wgsl_out_bytes > 0);
        assert!(report.spirv_words > 0);
        assert!(report.msl_out_bytes > 0);
        assert_ne!(report.digest, 0);

        for entry in expected_entries {
            assert!(
                report.entry_points.iter().any(|ep| ep == entry),
                "shader {} missing entry point '{entry}' in {:?}",
                id.name(),
                report.entry_points
            );
        }

        let spv = cross_compile_wgsl(id.name(), id.source(), ShaderTargetBackend::Spirv)
            .expect("SPIR-V compile should succeed");
        match spv {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.len(), report.spirv_words);
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V artifact, got {other:?}"),
        }

        let msl = cross_compile_wgsl(id.name(), id.source(), ShaderTargetBackend::Msl)
            .expect("MSL compile should succeed");
        match msl {
            CompiledShaderArtifact::Msl(text) => {
                assert_eq!(text.len(), report.msl_out_bytes);
                assert!(text.contains("metal_stdlib"));
            }
            other => panic!("expected MSL artifact, got {other:?}"),
        }

        let wgsl = cross_compile_wgsl(id.name(), id.source(), ShaderTargetBackend::Wgsl)
            .expect("WGSL compile should succeed");
        match wgsl {
            CompiledShaderArtifact::Wgsl(text) => {
                assert_eq!(text.len(), report.wgsl_out_bytes);
                let reparsed = validate_and_reflect_wgsl(id.name(), &text)
                    .expect("emitted WGSL must re-parse and re-validate cleanly");
                assert_eq!(reparsed.entry_points, report.entry_points);
                assert_eq!(reparsed.bindings, report.bindings);
            }
            other => panic!("expected WGSL artifact, got {other:?}"),
        }
    }

    #[test]
    fn existing_hosiery_anisotropic_validates_and_compiles() {
        assert_shader_roundtrip(ShaderId::HosieryAnisotropic, &["vs_main", "fs_main"]);
    }

    #[test]
    fn existing_hologram_avatar_validates_and_compiles() {
        assert_shader_roundtrip(ShaderId::HologramAvatar, &["vs_main", "fs_main"]);
    }

    #[test]
    fn existing_summon_circle_validates_and_compiles() {
        assert_shader_roundtrip(ShaderId::SummonCircle, &["vs_main", "fs_main"]);
    }

    #[test]
    fn existing_weakness_break_flash_validates_and_compiles() {
        assert_shader_roundtrip(ShaderId::WeaknessBreakFlash, &["vs_main", "fs_main"]);
    }

    #[test]
    fn new_restir_di_gi_validates_and_reflects_bindings() {
        assert_shader_roundtrip(ShaderId::RestirDiGi, &["cs_restir_di_gi"]);
        let report = ShaderId::RestirDiGi.validate().expect("restir valid");
        assert_eq!(report.bindings.len(), 5);
        assert_eq!(report.bindings[0].resource_kind, "uniform");
        assert_eq!(report.bindings[0].struct_byte_size, Some(64));
        assert_eq!(report.bindings[1].resource_kind, "storage_read");
        assert_eq!(report.bindings[2].resource_kind, "storage_read");
        assert_eq!(report.bindings[3].resource_kind, "storage_read_write");
        assert_eq!(report.bindings[4].name, "duplication_map");
        assert_eq!(report.bindings[4].resource_kind, "storage_read_write");
    }

    #[test]
    fn restir_unified_path_reservoir_is_64_bytes_and_contains_enhanced_features() {
        let size =
            verify_unified_path_reservoir_layout().expect("UnifiedPathReservoir must be 64 bytes");
        assert_eq!(size, UNIFIED_PATH_RESERVOIR_BYTES);
        assert_eq!(size, 64);
        assert!(RESTIR_DI_GI_WGSL.contains("should_reconnect_footprint"));
        assert!(RESTIR_DI_GI_WGSL.contains("min_connection_footprint_sigma"));
        assert!(RESTIR_DI_GI_WGSL.contains("min_pdf_roughness_sigma"));
        assert!(RESTIR_DI_GI_WGSL.contains("checked_jacobian"));
        assert!(RESTIR_DI_GI_WGSL.contains("reciprocal_partner"));
        assert!(RESTIR_DI_GI_WGSL.contains("decorrelation_factor"));
        assert!(RESTIR_DI_GI_WGSL.contains("duplication_map"));
    }

    #[test]
    fn new_nrc_online_cache_validates_and_reflects_bindings() {
        assert_shader_roundtrip(ShaderId::NrcOnlineCache, &["cs_nrc_query", "cs_nrc_update"]);
        let report = ShaderId::NrcOnlineCache.validate().expect("nrc valid");
        assert_eq!(report.bindings.len(), 5);
        assert_eq!(report.bindings[0].resource_kind, "uniform");
        assert_eq!(report.bindings[0].struct_byte_size, Some(32));
        assert_eq!(report.bindings[1].resource_kind, "storage_read_write");
        assert_eq!(report.bindings[2].resource_kind, "storage_read_write");
        assert_eq!(report.bindings[3].resource_kind, "storage_read");
        assert_eq!(report.bindings[4].resource_kind, "storage_read_write");
        assert_eq!(report.bindings[4].struct_byte_size, Some(8));
    }

    #[test]
    fn new_bvh_pathtrace_inline_validates_and_is_extension_free() {
        assert_shader_roundtrip(ShaderId::BvhPathtraceInline, &["cs_bvh_pathtrace"]);
        assert!(!BVH_PATHTRACE_INLINE_WGSL.contains("enable "));
        let report = ShaderId::BvhPathtraceInline.validate().expect("bvh valid");
        assert_eq!(report.bindings.len(), 4);
        assert_eq!(report.bindings[0].resource_kind, "uniform");
        assert_eq!(report.bindings[0].struct_byte_size, Some(64));
    }

    #[test]
    fn new_hosiery_fishnet_pbr_validates_and_matches_host_uniform_size() {
        assert_shader_roundtrip(ShaderId::HosieryFishnetPbr, &["vs_main", "fs_main"]);
        let report = ShaderId::HosieryFishnetPbr
            .validate()
            .expect("hosiery_fishnet_pbr valid");
        assert_eq!(report.bindings.len(), 2);
        assert_eq!(report.bindings[0].name, "material");
        assert_eq!(report.bindings[0].resource_kind, "uniform");
        assert_eq!(
            report.bindings[0].struct_byte_size,
            Some(HOSIERY_UNIFORM_BLOCK_SIZE as u32)
        );
        assert_eq!(report.bindings[1].name, "frame");
        assert_eq!(report.bindings[1].resource_kind, "uniform");
    }

    #[test]
    fn new_card_foil_tabletop_validates_and_reflects_uniform() {
        assert_shader_roundtrip(ShaderId::CardFoilTabletop, &["vs_main", "fs_main"]);
        let report = ShaderId::CardFoilTabletop
            .validate()
            .expect("card_foil valid");
        assert_eq!(report.bindings.len(), 1);
        assert_eq!(report.bindings[0].resource_kind, "uniform");
        assert_eq!(report.bindings[0].struct_byte_size, Some(144));
    }

    #[test]
    fn hosiery_uniform_block_matches_bridge_offsets_byte_for_byte() {
        let byte_size = verify_hosiery_uniform_layout().expect("ABI must match exactly");
        assert_eq!(byte_size, 48);
        assert_eq!(byte_size as usize, HOSIERY_UNIFORM_BLOCK_SIZE);

        let block = HosieryUniformBlock {
            denier: 20.0,
            anisotropic_ratio: 0.75,
            moire_filter_strength: 0.5,
            mip_bias_ev: 1.25,
            fresnel_f0: 0.04,
            weave_mode_u32: 2,
            transmission_rgb: [0.91, 0.74, 0.66],
            pad: 0,
            pad_align: [0, 0],
        };
        let bytes = block.as_bytes();
        let layout = reflect_struct_layout(
            ShaderId::HosieryFishnetPbr.name(),
            ShaderId::HosieryFishnetPbr.source(),
            "HosieryUniformBlock",
        )
        .expect("reflect struct layout");

        let read_f32 = |offset: u32| -> f32 {
            let start = offset as usize;
            f32::from_le_bytes(bytes[start..start + 4].try_into().expect("4 bytes"))
        };
        let read_u32 = |offset: u32| -> u32 {
            let start = offset as usize;
            u32::from_le_bytes(bytes[start..start + 4].try_into().expect("4 bytes"))
        };

        assert_eq!(read_f32(layout.members[0].offset), block.denier);
        assert_eq!(read_f32(layout.members[1].offset), block.anisotropic_ratio);
        assert_eq!(
            read_f32(layout.members[2].offset),
            block.moire_filter_strength
        );
        assert_eq!(read_f32(layout.members[3].offset), block.mip_bias_ev);
        assert_eq!(read_f32(layout.members[4].offset), block.fresnel_f0);
        assert_eq!(read_u32(layout.members[5].offset), block.weave_mode_u32);
        assert_eq!(
            read_f32(layout.members[6].offset),
            block.transmission_rgb[0]
        );
        assert_eq!(
            read_f32(layout.members[7].offset),
            block.transmission_rgb[1]
        );
        assert_eq!(
            read_f32(layout.members[8].offset),
            block.transmission_rgb[2]
        );
        assert_eq!(read_u32(layout.members[9].offset), block.pad);
        assert_eq!(read_u32(layout.members[10].offset), block.pad_align[0]);
        assert_eq!(read_u32(layout.members[11].offset), block.pad_align[1]);
    }

    #[test]
    fn validate_all_shaders_covers_all_nine_shaders() {
        let suite = validate_all_shaders().expect("all 9 shaders must validate");
        assert_eq!(suite.total_shaders, 9);
        assert_eq!(suite.existing_count, 4);
        assert_eq!(suite.lab_count, 5);
        assert!(suite.all_valid);
        assert_eq!(suite.hosiery_uniform_bytes, Some(48));
        assert!(suite.hosiery_layout_matches_bridge);
        assert_ne!(suite.suite_digest, 0);
        assert_eq!(suite.reports.len(), ShaderId::ALL.len());
    }

    #[test]
    fn showcase_report_is_deterministic_across_invocations() {
        let first = run_shader_lab_showcase();
        let second = run_shader_lab_showcase();
        assert!(first.all_valid);
        assert_eq!(first, second);
        assert_eq!(first.suite_digest, second.suite_digest);
    }

    #[test]
    fn suite_report_and_enums_roundtrip_through_serde_json() {
        let suite = validate_all_shaders().expect("suite valid");
        let encoded = serde_json::to_string(&suite).expect("serialize suite");
        let decoded: ShaderSuiteReport = serde_json::from_str(&encoded).expect("deserialize suite");
        assert_eq!(suite, decoded);

        let backends = [
            ShaderTargetBackend::Wgsl,
            ShaderTargetBackend::Spirv,
            ShaderTargetBackend::Msl,
        ];
        for backend in backends {
            let b_json = serde_json::to_string(&backend).expect("serialize backend");
            let b_dec: ShaderTargetBackend =
                serde_json::from_str(&b_json).expect("deserialize backend");
            assert_eq!(backend, b_dec);
        }
    }

    #[test]
    fn invalid_wgsl_syntax_fails_closed() {
        let bad = "fn broken( -> vec4<f32> { return 123; }";
        let err = validate_and_reflect_wgsl("broken.wgsl", bad).expect_err("must fail parse");
        assert!(matches!(err, ShaderLabError::Parse { .. }));
    }

    #[test]
    fn invalid_wgsl_type_or_binding_fails_closed() {
        let bad = r#"
@group(0) @binding(0) var<uniform> u: f32;
@group(0) @binding(0) var<uniform> dup: f32;
@compute @workgroup_size(1)
fn main() {
    let x = u + dup;
}
"#;
        let err =
            validate_and_reflect_wgsl("dup_binding.wgsl", bad).expect_err("must fail validation");
        assert!(
            matches!(
                err,
                ShaderLabError::Validation { .. } | ShaderLabError::Parse { .. }
            ),
            "unexpected error variant: {err:?}"
        );
    }

    #[test]
    fn invalid_wgsl_hardware_extension_fails_portable_validation() {
        let bad = r#"
enable wgpu_ray_query;
@compute @workgroup_size(1)
fn main() {
    var rq: ray_query;
}
"#;
        let err = validate_and_reflect_wgsl("ray_query_ext.wgsl", bad)
            .expect_err("hardware extension must be rejected");
        assert!(
            matches!(
                err,
                ShaderLabError::Validation { .. } | ShaderLabError::Parse { .. }
            ),
            "unexpected error variant: {err:?}"
        );
    }

    #[test]
    fn suite_report_prints_metrics_for_all_nine_shaders() {
        let suite = validate_all_shaders().expect("all 9 shaders must validate");
        assert_eq!(suite.reports.len(), 9);
        for r in &suite.reports {
            assert!(r.validation_ok);
            println!(
                "SHADER={} entries={:?} bindings={} wgsl={}B spv={}w msl={}B digest={:#018x}",
                r.shader_name,
                r.entry_points,
                r.bindings.len(),
                r.wgsl_out_bytes,
                r.spirv_words,
                r.msl_out_bytes,
                r.digest
            );
        }
    }

    #[test]
    fn reflect_struct_layout_missing_struct_returns_error() {
        let err = reflect_struct_layout(
            ShaderId::CardFoilTabletop.name(),
            ShaderId::CardFoilTabletop.source(),
            "NonExistentUniforms",
        )
        .expect_err("missing struct must return StructNotFound");
        assert!(matches!(err, ShaderLabError::StructNotFound { .. }));
    }

    #[test]
    fn existing_repo_uniform_sizes_are_aligned_and_positive() {
        for id in [
            ShaderId::HosieryAnisotropic,
            ShaderId::HologramAvatar,
            ShaderId::SummonCircle,
            ShaderId::WeaknessBreakFlash,
        ] {
            let report = id.validate().expect("existing shader valid");
            assert_eq!(report.bindings.len(), 1, "{}", id.name());
            let size = report.bindings[0]
                .struct_byte_size
                .expect("uniform struct size present");
            assert!(size > 0 && size.is_multiple_of(16), "{}: {size}", id.name());
        }
    }
}
