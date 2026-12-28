//! G145.8 QA suite for `ef-crossplatform-perf-hud`:
//! - Reduced-motion 0 ms summon skip gating
//! - 7-tier `2G..24G` VRAM band monotonic scaling and saturation
//! - WCAG AAA contrast and pure-ASCII glyph guarantees across all colorblind palettes

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{
    AccessibilitySettings, CANONICAL_PERF_HUD_VRAM_TIERS, ColorblindPalette, ManaColor,
    PlatformTarget, VramHeadroomTier, VramSettingEstimateInput, WCAG_AAA_MIN_CONTRAST_X100,
    build_mana_palette, estimate_vram_budget_pure, summarize_vram_bands_across_tiers,
};

#[test]
fn reduced_motion_zero_ms_skip_and_seven_tier_vram_bands_hold() {
    let mut a11y = AccessibilitySettings::default();
    assert_eq!(a11y.effective_summon_duration_ms(1_500), 1_500);
    a11y.reduced_motion = true;
    assert_eq!(a11y.effective_summon_duration_ms(1_500), 0);
    assert_eq!(a11y.effective_summon_duration_ms(u32::MAX), 0);

    let expected_totals = [2_048, 4_096, 6_144, 8_192, 12_288, 16_384, 24_576];
    let expected_usable = [1_844, 3_687, 5_530, 7_373, 11_060, 14_746, 22_119];
    assert_eq!(CANONICAL_PERF_HUD_VRAM_TIERS.len(), 7);
    for (idx, row) in CANONICAL_PERF_HUD_VRAM_TIERS.iter().enumerate() {
        assert!(row.0.is_ascii());
        assert_eq!(row.1, expected_totals[idx]);
        assert_eq!(row.2, expected_usable[idx]);
    }

    let bands = summarize_vram_bands_across_tiers(4_096);
    assert_eq!(bands.len(), 7);
    for pair in bands.windows(2) {
        assert!(pair[1].usable_budget_mib > pair[0].usable_budget_mib);
        assert!(pair[1].usage_pct <= pair[0].usage_pct);
        assert!(pair[1].headroom_mb >= pair[0].headroom_mb);
    }
    assert_eq!(bands[0].tier, VramHeadroomTier::OverBudget);
    assert_eq!(bands[6].tier, VramHeadroomTier::Safe);

    let sat = estimate_vram_budget_pure(
        PlatformTarget::Mobile,
        VramSettingEstimateInput {
            textures_mb: u32::MAX,
            solari_tlas_mb: u32::MAX,
            hosiery_hair_mb: u32::MAX,
            weather_rt_mb: u32::MAX,
        },
    );
    assert_eq!(sat.usage_pct, 100);
    assert_eq!(sat.headroom_mb, 0);
    assert_eq!(sat.tier, VramHeadroomTier::OverBudget);
}

#[test]
fn mana_palettes_are_pure_ascii_and_aaa_high_contrast() {
    for palette in ColorblindPalette::ALL {
        assert!(palette.as_str().is_ascii());
        assert!(palette.badge_background_hex().is_ascii());
        let glyphs = build_mana_palette(palette);
        assert_eq!(glyphs.len(), ManaColor::ALL.len());
        for glyph in glyphs {
            assert!(glyph.letter_badge.is_ascii());
            assert!(glyph.shape_name.is_ascii());
            assert!(glyph.ascii_symbol.is_ascii());
            assert!(glyph.foreground_hex.is_ascii());
            assert!(glyph.background_hex.is_ascii());
            assert!(glyph.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100);
        }
    }
}
