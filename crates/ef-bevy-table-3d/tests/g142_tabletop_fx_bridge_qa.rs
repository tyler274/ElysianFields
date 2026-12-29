//! G142 integration QA tests for `ef-bevy-table-3d` atmosphere and intaglio
//! gem-foil tabletop FX descriptor bridge.

#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    GEM_STELLARON_LDR_MAX_BASE_EMISSIVE, StellaronGemVariant, TABLETOP_DRY_ROUGHNESS_BASELINE,
    TABLETOP_INTAGLIO_SCORE_MAX_BPS, TABLETOP_REDUCED_MOTION_FLASH_CAP,
    TABLETOP_WET_ROUGHNESS_FLOOR, TabletopAtmosphereFxInput, build_tabletop_atmosphere_fx,
};

#[test]
fn non_finite_inputs_sanitize_cleanly_across_all_variants() {
    let input = TabletopAtmosphereFxInput {
        storm_wetness: f32::NAN,
        thunder_delay_ms: f32::INFINITY,
        lightning_flash: f32::NEG_INFINITY,
        intaglio_optical_score_bps: u16::MAX,
        intaglio_tier_rank: u8::MAX,
        is_reverse_intaglio: true,
        ldr_safe: true,
        reduced_motion: false,
    };
    for variant in StellaronGemVariant::ALL {
        let a = build_tabletop_atmosphere_fx(&input, variant);
        let b = build_tabletop_atmosphere_fx(&input, variant);
        assert_eq!(a, b);
        assert_eq!(a.card_wet_coat_weight, 0.0);
        assert_eq!(a.card_wet_roughness_floor, TABLETOP_DRY_ROUGHNESS_BASELINE);
        assert_eq!(a.arena_puddle_ripple_amp, 0.0);
        assert_eq!(a.thunder_camera_shake_amp, 0.0);
        assert_eq!(a.arena_flash_emissive_rgb, [0.0, 0.0, 0.0]);
        assert!(a.gem_foil_emissive_scale <= 1.0);
        assert_eq!(a.intaglio_depth_offset, 1.0);
    }
}

#[test]
fn wetness_lowers_roughness_and_ldr_safe_preserves_hue_ceiling() {
    let dry = build_tabletop_atmosphere_fx(
        &TabletopAtmosphereFxInput {
            storm_wetness: 0.0,
            lightning_flash: 1.0,
            thunder_delay_ms: 0.0,
            ldr_safe: false,
            ..TabletopAtmosphereFxInput::default()
        },
        StellaronGemVariant::AmberGold,
    );
    let wet_ldr = build_tabletop_atmosphere_fx(
        &TabletopAtmosphereFxInput {
            storm_wetness: 1.0,
            lightning_flash: 1.0,
            thunder_delay_ms: 0.0,
            intaglio_optical_score_bps: TABLETOP_INTAGLIO_SCORE_MAX_BPS,
            intaglio_tier_rank: 4,
            is_reverse_intaglio: true,
            ldr_safe: true,
            reduced_motion: false,
        },
        StellaronGemVariant::AmberGold,
    );
    assert!(wet_ldr.card_wet_roughness_floor < dry.card_wet_roughness_floor);
    assert_eq!(
        wet_ldr.card_wet_roughness_floor,
        TABLETOP_WET_ROUGHNESS_FLOOR
    );
    assert!(wet_ldr.arena_puddle_ripple_amp > dry.arena_puddle_ripple_amp);
    assert!(wet_ldr.gem_foil_emissive_scale <= 1.0);
    for ch in wet_ldr.arena_flash_emissive_rgb {
        assert!(ch.is_finite() && ch <= GEM_STELLARON_LDR_MAX_BASE_EMISSIVE + 1.0e-5);
    }
}

#[test]
fn reduced_motion_zeroes_shake_and_ripples_and_caps_flash() {
    let fx = build_tabletop_atmosphere_fx(
        &TabletopAtmosphereFxInput {
            storm_wetness: 0.95,
            thunder_delay_ms: 0.0,
            lightning_flash: 1.0,
            intaglio_optical_score_bps: TABLETOP_INTAGLIO_SCORE_MAX_BPS,
            intaglio_tier_rank: 4,
            is_reverse_intaglio: true,
            ldr_safe: false,
            reduced_motion: true,
        },
        StellaronGemVariant::Cyan,
    );
    assert_eq!(fx.arena_puddle_ripple_amp, 0.0);
    assert_eq!(fx.thunder_camera_shake_amp, 0.0);
    assert!(fx.gem_foil_emissive_scale <= 1.1);
    let max_hdr = StellaronGemVariant::Cyan
        .emissive_rgb_hdr()
        .into_iter()
        .fold(0.0_f32, f32::max);
    let max_out = fx
        .arena_flash_emissive_rgb
        .into_iter()
        .fold(0.0_f32, f32::max);
    assert!(max_out <= max_hdr * TABLETOP_REDUCED_MOTION_FLASH_CAP + 1.0e-5);
}
