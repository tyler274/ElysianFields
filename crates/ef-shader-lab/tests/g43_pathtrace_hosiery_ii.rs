//! Integration validation suite for the two portable G43 path-traced tabletop
//! and sheer/fishnet hosiery optics II compute shaders.
//! Runs strict `naga 30.0.2` validation (`ValidationFlags::all()`, `Capabilities::empty()`),
//! multi-backend cross-compilation (WGSL, SPIR-V 1.0, MSL 2.1), deterministic digest checks,
//! Option A catalog registration checks, and reflected bind-group/struct ABI verification.

use ef_shader_lab::{
    CompiledShaderArtifact, HOSIERY_FISHNET_OPTICS_II_WGSL, PATHTRACE_TABLETOP_SHADERS, ShaderId,
    ShaderTargetBackend, TABLETOP_CARD_PATHTRACE_WGSL, cross_compile_wgsl, reflect_struct_layout,
    validate_and_reflect_wgsl,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

fn assert_portable_roundtrip(name: &str, source: &str, expected_entry: &str) {
    assert!(
        !source.contains("enable "),
        "shader {name} must not declare non-portable WGSL enable extensions"
    );
    assert!(
        source.contains("@workgroup_size(8, 8, 1)"),
        "shader {name} must use @workgroup_size(8, 8, 1)"
    );

    let report = validate_and_reflect_wgsl(name, source)
        .unwrap_or_else(|err| panic!("shader {name} failed strict validation: {err}"));
    assert!(report.validation_ok);
    assert_eq!(report.shader_name, name);
    assert_eq!(report.entry_points, vec![expected_entry.to_string()]);
    assert!(report.wgsl_out_bytes > 0);
    assert!(report.spirv_words > 0);
    assert!(report.msl_out_bytes > 0);
    assert_ne!(report.digest, 0);

    let repeat = validate_and_reflect_wgsl(name, source)
        .unwrap_or_else(|err| panic!("repeat validation failed for {name}: {err}"));
    assert_eq!(report, repeat);

    let spv = cross_compile_wgsl(name, source, ShaderTargetBackend::Spirv)
        .unwrap_or_else(|err| panic!("SPIR-V emission failed for {name}: {err}"));
    match spv {
        CompiledShaderArtifact::Spirv(words) => {
            assert_eq!(words.len(), report.spirv_words);
            assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
        }
        other => panic!("expected SPIR-V artifact for {name}, got {other:?}"),
    }

    let msl = cross_compile_wgsl(name, source, ShaderTargetBackend::Msl)
        .unwrap_or_else(|err| panic!("MSL emission failed for {name}: {err}"));
    match msl {
        CompiledShaderArtifact::Msl(text) => {
            assert_eq!(text.len(), report.msl_out_bytes);
            assert!(text.contains("metal_stdlib"));
            assert!(text.contains(expected_entry));
        }
        other => panic!("expected MSL artifact for {name}, got {other:?}"),
    }

    let wgsl = cross_compile_wgsl(name, source, ShaderTargetBackend::Wgsl)
        .unwrap_or_else(|err| panic!("WGSL emission failed for {name}: {err}"));
    match wgsl {
        CompiledShaderArtifact::Wgsl(text) => {
            assert_eq!(text.len(), report.wgsl_out_bytes);
            let reparsed = validate_and_reflect_wgsl(name, &text)
                .unwrap_or_else(|err| panic!("emitted WGSL re-parse failed for {name}: {err}"));
            assert_eq!(reparsed.entry_points, report.entry_points);
            assert_eq!(reparsed.bindings, report.bindings);
        }
        other => panic!("expected WGSL artifact for {name}, got {other:?}"),
    }

    println!(
        "SHADER={name} entry={expected_entry} bindings={} wgsl={}B spv={}w msl={}B digest={:#018x}",
        report.bindings.len(),
        report.wgsl_out_bytes,
        report.spirv_words,
        report.msl_out_bytes,
        report.digest
    );
}

#[test]
fn option_a_keeps_shader_id_all_at_nine_and_registers_g43_pair() {
    assert_eq!(ShaderId::ALL.len(), 9);
    assert_eq!(PATHTRACE_TABLETOP_SHADERS.len(), 2);
    assert_eq!(
        PATHTRACE_TABLETOP_SHADERS[0].0,
        "tabletop_card_pathtrace.wgsl"
    );
    assert_eq!(
        PATHTRACE_TABLETOP_SHADERS[0].1,
        TABLETOP_CARD_PATHTRACE_WGSL
    );
    assert_eq!(
        PATHTRACE_TABLETOP_SHADERS[1].0,
        "hosiery_fishnet_optics_ii.wgsl"
    );
    assert_eq!(
        PATHTRACE_TABLETOP_SHADERS[1].1,
        HOSIERY_FISHNET_OPTICS_II_WGSL
    );
}

#[test]
fn tabletop_card_pathtrace_validates_and_reflects_abi() {
    let name = "tabletop_card_pathtrace.wgsl";
    assert_portable_roundtrip(
        name,
        TABLETOP_CARD_PATHTRACE_WGSL,
        "cs_tabletop_card_pathtrace",
    );

    let report = validate_and_reflect_wgsl(name, TABLETOP_CARD_PATHTRACE_WGSL)
        .expect("tabletop_card_pathtrace valid");
    assert_eq!(report.bindings.len(), 3);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "out_rgba");
    assert_eq!(report.bindings[1].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "out_hdr");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");

    let layout = reflect_struct_layout(
        name,
        TABLETOP_CARD_PATHTRACE_WGSL,
        "TabletopPathtraceUniforms",
    )
    .expect("reflect TabletopPathtraceUniforms");
    assert_eq!(layout.byte_size, 64);
    assert_eq!(layout.members.len(), 16);
    for (idx, member) in layout.members.iter().enumerate() {
        assert_eq!(member.offset, (idx as u32) * 4, "field {}", member.name);
    }
    assert!(TABLETOP_CARD_PATHTRACE_WGSL.contains("safe_finite"));
    assert!(TABLETOP_CARD_PATHTRACE_WGSL.contains("coat_bounce"));
}

#[test]
fn hosiery_fishnet_optics_ii_validates_and_reflects_abi() {
    let name = "hosiery_fishnet_optics_ii.wgsl";
    assert_portable_roundtrip(
        name,
        HOSIERY_FISHNET_OPTICS_II_WGSL,
        "cs_hosiery_fishnet_optics_ii",
    );

    let report = validate_and_reflect_wgsl(name, HOSIERY_FISHNET_OPTICS_II_WGSL)
        .expect("hosiery_fishnet_optics_ii valid");
    assert_eq!(report.bindings.len(), 3);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "out_rgba");
    assert_eq!(report.bindings[1].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "out_hdr");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");

    let layout = reflect_struct_layout(
        name,
        HOSIERY_FISHNET_OPTICS_II_WGSL,
        "HosieryOpticsIIUniforms",
    )
    .expect("reflect HosieryOpticsIIUniforms");
    assert_eq!(layout.byte_size, 64);
    assert_eq!(layout.members.len(), 16);
    for (idx, member) in layout.members.iter().enumerate() {
        assert_eq!(member.offset, (idx as u32) * 4, "field {}", member.name);
    }
    assert!(HOSIERY_FISHNET_OPTICS_II_WGSL.contains("safe_finite"));
    assert!(HOSIERY_FISHNET_OPTICS_II_WGSL.contains("spec_mask"));
    assert!(HOSIERY_FISHNET_OPTICS_II_WGSL.contains("diffraction_rgb"));
}

#[test]
fn g43_shaders_have_distinct_digests_and_entry_points() {
    let r_tabletop =
        validate_and_reflect_wgsl("tabletop_card_pathtrace.wgsl", TABLETOP_CARD_PATHTRACE_WGSL)
            .expect("tabletop valid");
    let r_hosiery = validate_and_reflect_wgsl(
        "hosiery_fishnet_optics_ii.wgsl",
        HOSIERY_FISHNET_OPTICS_II_WGSL,
    )
    .expect("hosiery valid");
    assert_ne!(r_tabletop.digest, r_hosiery.digest);
    assert_ne!(r_tabletop.entry_points, r_hosiery.entry_points);
}
