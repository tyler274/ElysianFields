//! Offline validation tests for the Bevy 0.20.1 native `.wesl` shader suite
//! and the dependency-free `wesl_pipeline` resolver + `naga 30.0.2` validator.

use std::collections::BTreeMap;

use ef_shader_lab::{
    CARD_FOIL_TABLETOP_WGSL, ShaderId, WeslCompileOptions, WeslError, WeslFeatureFlags,
    WeslModuleId, compile_wesl_module, compile_wesl_source, reflect_struct_layout,
    validate_all_wesl_permutations, validate_and_reflect_wgsl, verify_wesl_syntax_hygiene,
};

#[test]
fn all_six_wesl_modules_pass_syntax_hygiene_and_pure_ascii() {
    for id in WeslModuleId::ALL {
        let src = id.source();
        assert!(
            src.is_ascii(),
            "WESL module {} must be pure ASCII",
            id.file_path()
        );
        verify_wesl_syntax_hygiene(id.module_path(), src).unwrap_or_else(|err| {
            panic!("WESL hygiene failed for {}: {err}", id.file_path());
        });
    }
}

#[test]
fn all_four_entry_shaders_validate_across_all_eight_feature_permutations() {
    let suite = validate_all_wesl_permutations()
        .expect("all 4 WESL entry shaders x 8 feature permutations must pass naga");
    assert_eq!(suite.total_modules, 6);
    assert_eq!(suite.entry_modules, 4);
    assert_eq!(suite.permutations_checked, 32);
    assert!(suite.all_valid);
    assert_eq!(suite.reports.len(), 32);
    assert_ne!(suite.suite_digest, 0);

    for r in &suite.reports {
        assert!(r.wgsl_out_bytes > 0, "{}", r.label);
        assert!(r.spirv_words > 0, "{}", r.label);
        assert!(r.msl_out_bytes > 0, "{}", r.label);
        assert!(!r.entry_points.is_empty(), "{}", r.label);
        assert!(!r.bindings.is_empty(), "{}", r.label);
    }

    let repeat = validate_all_wesl_permutations().expect("repeat run must succeed");
    assert_eq!(suite, repeat);
}

#[test]
fn hosiery_anisotropic_deduplicates_common_math_in_topological_order() {
    let compiled = compile_wesl_module(
        WeslModuleId::HosieryAnisotropic,
        &WeslCompileOptions::default(),
    )
    .expect("compile hosiery_anisotropic");

    assert_eq!(
        compiled.resolved_modules,
        vec![
            "package::common_math".to_owned(),
            "package::pbr_sheen".to_owned(),
            "package::hosiery_anisotropic".to_owned(),
        ]
    );
    let common_markers = compiled
        .wgsl_source
        .matches("// --- wesl module: package::common_math ---")
        .count();
    assert_eq!(common_markers, 1);
}

#[test]
fn feature_flags_produce_distinct_wgsl_outputs_and_digests() {
    let base = WeslFeatureFlags {
        solari_live: false,
        hosiery_aniso: false,
        reduced_motion: false,
    };

    let foil_base = compile_wesl_module(
        WeslModuleId::CardFoilTabletop,
        &WeslCompileOptions::with_features(base),
    )
    .expect("foil base");
    let foil_reduced = compile_wesl_module(
        WeslModuleId::CardFoilTabletop,
        &WeslCompileOptions::with_features(WeslFeatureFlags {
            reduced_motion: true,
            ..base
        }),
    )
    .expect("foil reduced");
    let foil_solari = compile_wesl_module(
        WeslModuleId::CardFoilTabletop,
        &WeslCompileOptions::with_features(WeslFeatureFlags {
            solari_live: true,
            ..base
        }),
    )
    .expect("foil solari");

    assert_ne!(foil_base.wgsl_source, foil_reduced.wgsl_source);
    assert_ne!(foil_base.wgsl_source, foil_solari.wgsl_source);
    assert_ne!(
        foil_base.validation_report.digest,
        foil_reduced.validation_report.digest
    );
    assert_ne!(
        foil_base.validation_report.digest,
        foil_solari.validation_report.digest
    );

    let hosiery_iso = compile_wesl_module(
        WeslModuleId::HosieryAnisotropic,
        &WeslCompileOptions::with_features(base),
    )
    .expect("hosiery iso");
    let hosiery_aniso = compile_wesl_module(
        WeslModuleId::HosieryAnisotropic,
        &WeslCompileOptions::with_features(WeslFeatureFlags {
            hosiery_aniso: true,
            ..base
        }),
    )
    .expect("hosiery aniso");
    assert_ne!(hosiery_iso.wgsl_source, hosiery_aniso.wgsl_source);
    assert_ne!(
        hosiery_iso.validation_report.digest,
        hosiery_aniso.validation_report.digest
    );

    let swarm_base = compile_wesl_module(
        WeslModuleId::GpuEcsSwarmStep,
        &WeslCompileOptions::with_features(base),
    )
    .expect("swarm base");
    let swarm_solari_reduced = compile_wesl_module(
        WeslModuleId::GpuEcsSwarmStep,
        &WeslCompileOptions::with_features(WeslFeatureFlags {
            solari_live: true,
            reduced_motion: true,
            ..base
        }),
    )
    .expect("swarm solari+reduced");
    assert_ne!(swarm_base.wgsl_source, swarm_solari_reduced.wgsl_source);

    let holo_base = compile_wesl_module(
        WeslModuleId::HologramAvatar,
        &WeslCompileOptions::with_features(base),
    )
    .expect("holo base");
    let holo_all = compile_wesl_module(
        WeslModuleId::HologramAvatar,
        &WeslCompileOptions::with_features(WeslFeatureFlags {
            solari_live: true,
            hosiery_aniso: true,
            reduced_motion: true,
        }),
    )
    .expect("holo all");
    assert_ne!(holo_base.wgsl_source, holo_all.wgsl_source);
}

#[test]
fn wesl_entry_shaders_preserve_wgsl_bindings_and_struct_abis() {
    let opts = WeslCompileOptions::with_features(WeslFeatureFlags {
        solari_live: true,
        hosiery_aniso: true,
        reduced_motion: false,
    });

    let foil_wesl = compile_wesl_module(WeslModuleId::CardFoilTabletop, &opts).expect("foil wesl");
    let foil_wgsl = validate_and_reflect_wgsl("card_foil_tabletop.wgsl", CARD_FOIL_TABLETOP_WGSL)
        .expect("foil wgsl");
    assert_eq!(
        foil_wesl.validation_report.entry_points,
        foil_wgsl.entry_points
    );
    assert_eq!(foil_wesl.validation_report.bindings, foil_wgsl.bindings);
    assert_eq!(
        foil_wesl.validation_report.bindings[0].struct_byte_size,
        Some(144)
    );

    let swarm_wesl = compile_wesl_module(WeslModuleId::GpuEcsSwarmStep, &opts).expect("swarm wesl");
    let swarm_wgsl_src = include_str!("../assets/shaders/gpu_ecs_swarm_step.wgsl");
    let swarm_wgsl =
        validate_and_reflect_wgsl("gpu_ecs_swarm_step.wgsl", swarm_wgsl_src).expect("swarm wgsl");
    assert_eq!(
        swarm_wesl.validation_report.entry_points,
        swarm_wgsl.entry_points
    );
    assert_eq!(swarm_wesl.validation_report.bindings, swarm_wgsl.bindings);
    let step_u = reflect_struct_layout("swarm", &swarm_wesl.wgsl_source, "SwarmStepUniforms")
        .expect("SwarmStepUniforms layout");
    let particle = reflect_struct_layout("swarm", &swarm_wesl.wgsl_source, "SwarmParticleGpu")
        .expect("SwarmParticleGpu layout");
    assert_eq!(step_u.byte_size, 64);
    assert_eq!(particle.byte_size, 48);

    let hosiery_wesl =
        compile_wesl_module(WeslModuleId::HosieryAnisotropic, &opts).expect("hosiery wesl");
    let hosiery_wgsl = ShaderId::HosieryAnisotropic
        .validate()
        .expect("hosiery wgsl");
    assert_eq!(
        hosiery_wesl.validation_report.entry_points,
        hosiery_wgsl.entry_points
    );
    assert_eq!(
        hosiery_wesl.validation_report.bindings,
        hosiery_wgsl.bindings
    );

    let holo_wesl = compile_wesl_module(WeslModuleId::HologramAvatar, &opts).expect("holo wesl");
    let holo_wgsl = ShaderId::HologramAvatar.validate().expect("holo wgsl");
    assert_eq!(
        holo_wesl.validation_report.entry_points,
        holo_wgsl.entry_points
    );
    assert_eq!(holo_wesl.validation_report.bindings, holo_wgsl.bindings);
}

#[test]
fn hygiene_and_resolver_fail_closed_on_invalid_inputs() {
    let opts = WeslCompileOptions::default();
    let empty = BTreeMap::new();

    for bad in [
        "#import bevy_pbr::forward_io\nfn f() {}\n",
        "#ifdef SOLARI_LIVE\nfn f() {}\n#endif\n",
        "#define_import_path package::foo\nfn f() {}\n",
        "const X: f32 = #{MY_CONST};\n",
    ] {
        let err = verify_wesl_syntax_hygiene("bad.wesl", bad).expect_err("must reject legacy");
        assert!(matches!(err, WeslError::LegacyDirective { .. }), "{err:?}");
    }

    let late_import = "fn helper() {}\nimport package::common_math::{grid_line_dist};\n";
    assert!(matches!(
        verify_wesl_syntax_hygiene("late.wesl", late_import),
        Err(WeslError::ImportOrdering { .. })
    ));

    let missing_semi = "import package::common_math::{grid_line_dist}\nfn helper() {}\n";
    assert!(matches!(
        verify_wesl_syntax_hygiene("semi.wesl", missing_semi),
        Err(WeslError::Syntax { .. })
    ));

    let unknown_mod = "import package::does_not_exist::{foo};\nfn helper() {}\n";
    assert!(matches!(
        compile_wesl_source("package::root", unknown_mod, &empty, &opts),
        Err(WeslError::UnknownModule { .. })
    ));

    let missing_sym = "import package::common_math::{nonexistent_fn};\nfn helper() {}\n";
    assert!(matches!(
        compile_wesl_source("package::root", missing_sym, &empty, &opts),
        Err(WeslError::MissingSymbol { .. })
    ));

    let mut cyclic = BTreeMap::new();
    cyclic.insert(
        "package::a".to_owned(),
        "import package::b::{fb};\nfn fa() {}\n".to_owned(),
    );
    cyclic.insert(
        "package::b".to_owned(),
        "import package::a::{fa};\nfn fb() {}\n".to_owned(),
    );
    assert!(matches!(
        compile_wesl_source(
            "package::a",
            "import package::b::{fb};\nfn fa() {}\n",
            &cyclic,
            &opts
        ),
        Err(WeslError::CyclicImport { .. })
    ));

    let unknown_flag = "@if(NO_SUCH_FLAG)\nfn f() -> f32 { return 1.0; }\n";
    assert!(matches!(
        compile_wesl_source("package::root", unknown_flag, &empty, &opts),
        Err(WeslError::UnknownFeatureFlag { .. })
    ));

    let unknown_const = "fn f() -> f32 { return constants::NO_SUCH_CONST; }\n";
    assert!(matches!(
        compile_wesl_source("package::root", unknown_const, &empty, &opts),
        Err(WeslError::UnknownConstant { .. })
    ));
}

#[test]
fn boolean_if_elif_else_expressions_evaluate_correctly() {
    let empty = BTreeMap::new();
    let src = r#"
@if(SOLARI_LIVE && !REDUCED_MOTION)
fn mode() -> u32 { return 3u; }
@elif(SOLARI_LIVE || HOSIERY_ANISO)
fn mode() -> u32 { return 2u; }
@else
fn mode() -> u32 { return 1u; }
"#;

    let (wgsl_3, _) = compile_wesl_source(
        "package::expr",
        src,
        &empty,
        &WeslCompileOptions::with_features(WeslFeatureFlags {
            solari_live: true,
            hosiery_aniso: false,
            reduced_motion: false,
        }),
    )
    .expect("case 3");
    assert!(wgsl_3.contains("return 3u;"));

    let (wgsl_2, _) = compile_wesl_source(
        "package::expr",
        src,
        &empty,
        &WeslCompileOptions::with_features(WeslFeatureFlags {
            solari_live: false,
            hosiery_aniso: true,
            reduced_motion: true,
        }),
    )
    .expect("case 2");
    assert!(wgsl_2.contains("return 2u;"));

    let (wgsl_1, _) = compile_wesl_source(
        "package::expr",
        src,
        &empty,
        &WeslCompileOptions::with_features(WeslFeatureFlags::default()),
    )
    .expect("case 1");
    assert!(wgsl_1.contains("return 1u;"));
}
