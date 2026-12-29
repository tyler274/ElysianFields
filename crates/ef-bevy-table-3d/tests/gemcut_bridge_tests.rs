//! Tests for the pure-Rust `bevy-gemcut-core` -> `ef-bevy-table-3d` crystal bridge.

use bevy_gemcut_core::optics::MineralKind;
use bevy_gemcut_core::presets::PresetCut;
use ef_bevy_table_3d::{
    GEM_STELLARON_ALPHA_MAX, GEM_STELLARON_ALPHA_MIN, GEM_STELLARON_LDR_MAX_BASE_EMISSIVE,
    GEM_STELLARON_MAX_HDR_EMISSIVE, StellaronGemVariant, build_gemcut_crystal_asset,
    build_gemstone_crystal_descriptor, build_preset_crystal_buffers, clamp_emissive_preserving_hue,
};

#[test]
fn all_12_presets_convert_to_valid_sharp_normal_buffers() {
    for cut in PresetCut::ALL {
        let buffers = build_preset_crystal_buffers(cut, 0.25).expect("build preset buffers");
        assert!(buffers.validate().is_ok());
        assert!(!buffers.positions.is_empty());
        assert_eq!(buffers.positions.len(), buffers.normals.len());
        assert!(!buffers.indices.is_empty());
        assert_eq!(buffers.indices.len() % 3, 0);
        assert!(buffers.is_bounded);
        assert!(buffers.face_count >= 4);
    }
}

#[test]
fn stellaron_variants_preserve_distinct_hues_under_ldr_clamping() {
    let variants = [
        StellaronGemVariant::Cyan,
        StellaronGemVariant::EmeraldGreen,
        StellaronGemVariant::AmberGold,
        StellaronGemVariant::Magenta,
        StellaronGemVariant::Sapphire,
    ];

    let mut ldr_colors = Vec::new();
    for variant in variants {
        let hdr = variant.emissive_rgb_hdr();
        let ldr = variant.effective_emissive_rgb(true);
        let peak_hdr = hdr[0].max(hdr[1]).max(hdr[2]);
        let peak_ldr = ldr[0].max(ldr[1]).max(ldr[2]);

        assert!(peak_hdr <= GEM_STELLARON_MAX_HDR_EMISSIVE);
        assert!(peak_ldr <= GEM_STELLARON_LDR_MAX_BASE_EMISSIVE + 1.0e-6);
        assert!(peak_ldr * 1.22 <= 1.0);

        // Exact proportional RGB hue preservation.
        let scale = peak_ldr / peak_hdr;
        for c in 0..3 {
            assert!((ldr[c] - hdr[c] * scale).abs() <= 1.0e-5);
        }

        // Alpha strictly inside translucent bounds.
        let a = variant.base_rgba()[3];
        assert!((GEM_STELLARON_ALPHA_MIN..=GEM_STELLARON_ALPHA_MAX).contains(&a));

        ldr_colors.push(ldr);
    }

    // All 5 variants must remain pairwise distinct after LDR clamping.
    for i in 0..ldr_colors.len() {
        for j in (i + 1)..ldr_colors.len() {
            let dist_sq = (0..3)
                .map(|c| {
                    let d = ldr_colors[i][c] - ldr_colors[j][c];
                    d * d
                })
                .sum::<f32>();
            assert!(
                dist_sq > 0.04,
                "variants {i} and {j} collapsed too close under LDR clamping"
            );
        }
    }

    // Non-finite inputs sanitize safely.
    let safe = clamp_emissive_preserving_hue([f32::NAN, 5.0, -1.0], true);
    for c in safe {
        assert!(c.is_finite());
        assert!((0.0..=GEM_STELLARON_LDR_MAX_BASE_EMISSIVE).contains(&c));
    }
}

#[test]
fn descriptor_combines_mineral_optics_and_variant_palette() {
    let (buffers, desc) = build_gemcut_crystal_asset(
        PresetCut::Octagon,
        MineralKind::Emerald,
        StellaronGemVariant::EmeraldGreen,
        0.18,
    )
    .expect("build asset");
    assert_eq!(buffers.source_cut_id, "octagon");
    assert_eq!(desc.cut_id, "octagon");
    assert_eq!(desc.mineral_name, "Emerald");
    assert_eq!(desc.color_family, "emerald_green");
    assert!((desc.refractive_index - 1.577).abs() < 1.0e-6);
    assert!(desc.critical_angle_deg > 30.0 && desc.critical_angle_deg < 45.0);
    assert!(desc.emissive_rgb_ldr[1] > desc.emissive_rgb_ldr[0]);
    assert!(desc.emissive_rgb_ldr[1] > desc.emissive_rgb_ldr[2]);

    assert!(
        build_gemstone_crystal_descriptor(
            PresetCut::Asscher,
            MineralKind::Diamond,
            StellaronGemVariant::Cyan,
            0.0,
        )
        .is_err()
    );
}

#[cfg(feature = "3d-pbr")]
#[test]
fn pbr_bridge_matches_scene_3d_constants_and_builds_bevy_mesh_and_material() {
    use ef_bevy_table_3d::scene_3d::{
        STELLARON_ALPHA_MAX, STELLARON_ALPHA_MIN, STELLARON_LDR_MAX_BASE_EMISSIVE,
        STELLARON_MAX_HDR_EMISSIVE, StellaronCrystalVariant,
    };
    use ef_bevy_table_3d::{build_bevy_gem_material, build_bevy_gem_mesh};

    assert_eq!(GEM_STELLARON_ALPHA_MIN, STELLARON_ALPHA_MIN);
    assert_eq!(GEM_STELLARON_ALPHA_MAX, STELLARON_ALPHA_MAX);
    assert_eq!(GEM_STELLARON_MAX_HDR_EMISSIVE, STELLARON_MAX_HDR_EMISSIVE);
    assert_eq!(
        GEM_STELLARON_LDR_MAX_BASE_EMISSIVE,
        STELLARON_LDR_MAX_BASE_EMISSIVE
    );

    for v in StellaronGemVariant::ALL {
        let scene_v: StellaronCrystalVariant = v.into();
        let back: StellaronGemVariant = scene_v.into();
        assert_eq!(v, back);
        assert_eq!(
            v.effective_emissive_rgb(true),
            scene_v.pbr_spec().effective_emissive_rgb(true)
        );
        assert_eq!(
            v.effective_emissive_rgb(false),
            scene_v.pbr_spec().effective_emissive_rgb(false)
        );
    }

    let (buffers, desc) = build_gemcut_crystal_asset(
        PresetCut::RoundBrilliant,
        MineralKind::Diamond,
        StellaronGemVariant::Magenta,
        0.20,
    )
    .expect("build asset");
    let mesh = build_bevy_gem_mesh(&buffers);
    assert_eq!(mesh.count_vertices(), buffers.positions.len());

    let mat = build_bevy_gem_material(&desc, true);
    let e = mat.emissive;
    let peak = e.red.max(e.green).max(e.blue);
    assert!(peak <= STELLARON_LDR_MAX_BASE_EMISSIVE + 1.0e-5);
}
