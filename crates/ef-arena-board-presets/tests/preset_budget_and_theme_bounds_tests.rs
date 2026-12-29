//! Integration tests for
//! `ef_arena_board_presets::preset_budget_and_theme_bounds`.

use ef_arena_board_presets::{
    BoardPresetBudgetSpec, DEFAULT_SLASH_WIPE_MS, KineticThemePaletteId,
    PRESET_BUDGET_THEME_KANI_HARNESS_COUNT, PresetBudgetError, RuntimeVramTier,
    apply_reduced_motion_pure, is_tier_compatible_pure, parse_palette_id_strict,
};

#[test]
fn vram_tier_caps_validate_and_clamp_monotonically() {
    assert_eq!(PRESET_BUDGET_THEME_KANI_HARNESS_COUNT, 2);
    assert!(RuntimeVramTier::Mobile.max_vram_mib() < RuntimeVramTier::WasmWeb.max_vram_mib());
    assert!(RuntimeVramTier::WasmWeb.max_vram_mib() < RuntimeVramTier::Desktop.max_vram_mib());

    let mobile_ok = BoardPresetBudgetSpec {
        preset_id: 10,
        target_tier: RuntimeVramTier::Mobile,
        entity_count: 200,
        prop_count: 48,
        estimated_vram_mib: 400,
        palette_id: KineticThemePaletteId::Persona5Crimson,
        reduced_motion: false,
    };
    assert!(mobile_ok.validate().is_ok());
    assert!(is_tier_compatible_pure(
        RuntimeVramTier::WasmWeb,
        mobile_ok.entity_count,
        mobile_ok.prop_count,
        mobile_ok.estimated_vram_mib
    ));
    assert!(is_tier_compatible_pure(
        RuntimeVramTier::Desktop,
        mobile_ok.entity_count,
        mobile_ok.prop_count,
        mobile_ok.estimated_vram_mib
    ));

    let too_heavy = BoardPresetBudgetSpec {
        entity_count: 9_000,
        prop_count: 900,
        estimated_vram_mib: 8_192,
        ..mobile_ok
    };
    assert!(matches!(
        too_heavy.validate(),
        Err(PresetBudgetError::EntityCapExceeded { .. })
    ));
    let clamped = too_heavy.clamped();
    assert!(clamped.validate().is_ok());
    assert_eq!(clamped.entity_count, RuntimeVramTier::Mobile.max_entities());
    assert_eq!(clamped.prop_count, RuntimeVramTier::Mobile.max_props());
    assert_eq!(
        clamped.estimated_vram_mib,
        RuntimeVramTier::Mobile.max_vram_mib()
    );

    let prop_err = BoardPresetBudgetSpec {
        prop_count: 100,
        ..mobile_ok
    };
    assert!(matches!(
        prop_err.validate(),
        Err(PresetBudgetError::PropCapExceeded { .. })
    ));
    let vram_err = BoardPresetBudgetSpec {
        estimated_vram_mib: 600,
        ..mobile_ok
    };
    assert!(matches!(
        vram_err.validate(),
        Err(PresetBudgetError::VramBudgetExceeded { .. })
    ));

    assert_eq!(mobile_ok.digest(), mobile_ok.digest());
    assert_ne!(mobile_ok.digest(), clamped.digest());
}

#[test]
fn palette_ids_and_reduced_motion_accessibility_override() {
    assert_eq!(
        parse_palette_id_strict(1),
        Ok(KineticThemePaletteId::Persona5Crimson)
    );
    assert_eq!(
        parse_palette_id_strict(2),
        Ok(KineticThemePaletteId::MetaphorFiligree)
    );
    assert_eq!(
        parse_palette_id_strict(3),
        Ok(KineticThemePaletteId::ZzzStickerBurst)
    );
    assert_eq!(
        parse_palette_id_strict(0),
        Err(PresetBudgetError::UnknownPaletteId { raw_id: 0 })
    );
    assert_eq!(
        parse_palette_id_strict(4),
        Err(PresetBudgetError::UnknownPaletteId { raw_id: 4 })
    );

    for p in [
        KineticThemePaletteId::Persona5Crimson,
        KineticThemePaletteId::MetaphorFiligree,
        KineticThemePaletteId::ZzzStickerBurst,
    ] {
        assert!(!p.canonical_slug().is_empty());
        assert!(p.accent_rgb_hex().starts_with('#'));
        assert_eq!(p.accent_rgb_hex().len(), 7);
    }

    let off = apply_reduced_motion_pure(false, 25_000, 1_500, 900);
    assert!(!off.reduced_motion);
    assert_eq!(off.parallax_bps, 10_000);
    assert_eq!(off.shake_bps, 1_500);
    assert_eq!(off.flash_opacity_bps, 900);
    assert_eq!(off.slash_wipe_duration_ms, DEFAULT_SLASH_WIPE_MS);

    let on = apply_reduced_motion_pure(true, 9_000, 8_000, 7_000);
    assert!(on.reduced_motion);
    assert_eq!(on.parallax_bps, 0);
    assert_eq!(on.shake_bps, 0);
    assert_eq!(on.flash_opacity_bps, 0);
    assert_eq!(on.slash_wipe_duration_ms, 0);
}
