#![forbid(unsafe_code)]
//! Audit QA tests for `ef-arena-board-presets` VRAM tier caps, palette ID
//! parsing, reduced-motion zeroing, and deterministic preset digests.

use ef_arena_board_presets::{
    BoardPresetBudgetSpec, KineticThemePaletteId, MAX_BPS, PresetBudgetError, RuntimeVramTier,
    apply_reduced_motion_pure, is_tier_compatible_pure, parse_palette_id_strict,
};

#[test]
fn vram_tier_caps_palette_ids_and_reduced_motion_policy_hold() {
    assert!(RuntimeVramTier::Mobile.max_vram_mib() < RuntimeVramTier::WasmWeb.max_vram_mib());
    assert!(RuntimeVramTier::WasmWeb.max_vram_mib() < RuntimeVramTier::Desktop.max_vram_mib());
    assert_eq!(
        parse_palette_id_strict(0),
        Err(PresetBudgetError::UnknownPaletteId { raw_id: 0 })
    );
    assert_eq!(
        parse_palette_id_strict(4),
        Err(PresetBudgetError::UnknownPaletteId { raw_id: 4 })
    );
    assert_eq!(
        parse_palette_id_strict(1),
        Ok(KineticThemePaletteId::Persona5Crimson)
    );

    let over = BoardPresetBudgetSpec {
        preset_id: 7,
        target_tier: RuntimeVramTier::Mobile,
        entity_count: u32::MAX,
        prop_count: u32::MAX,
        estimated_vram_mib: u32::MAX,
        palette_id: KineticThemePaletteId::MetaphorFiligree,
        reduced_motion: true,
    };
    assert!(over.validate().is_err());

    let clamped = over.clamped();
    assert!(clamped.validate().is_ok());
    assert!(is_tier_compatible_pure(
        clamped.target_tier,
        clamped.entity_count,
        clamped.prop_count,
        clamped.estimated_vram_mib
    ));
    assert_eq!(clamped.digest(), clamped.digest());

    let reduced = clamped.motion_policy();
    assert_eq!(reduced.parallax_bps, 0);
    assert_eq!(reduced.shake_bps, 0);
    assert_eq!(reduced.flash_opacity_bps, 0);
    assert_eq!(reduced.slash_wipe_duration_ms, 0);

    let active = apply_reduced_motion_pure(false, u16::MAX, u16::MAX, u16::MAX);
    assert_eq!(active.parallax_bps, MAX_BPS);
    assert_eq!(active.shake_bps, MAX_BPS);
    assert_eq!(active.flash_opacity_bps, MAX_BPS);
}
