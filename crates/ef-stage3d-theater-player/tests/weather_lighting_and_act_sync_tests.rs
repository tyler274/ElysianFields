//! Integration tests for Stage3D weather lighting cues, 5-Act / 1-Act play sync,
//! `343 m/s` flash-to-crack thunder offsets, and Book 1-4B Spoiler Firewall guarding.

use ef_stage3d_theater_player::{
    MAIN_BOOK_ACT_COUNT, NOVELLA_ACT_COUNT, REDUCED_MOTION_MAX_FLASH_BPS, STAGE_MAX_BPS,
    STAGE_SPOILER_MARKER, StageWeatherMode, StageWorkKind, build_stage_weather_act_bundle,
    build_stage_weather_lighting, is_valid_act_number, required_act_count, schedule_stage_act_sync,
    stage_caption_has_spoiler, stage_thunder_delay_ms,
};

#[test]
fn act_granularity_locks_five_for_main_book_and_one_for_novella() {
    assert_eq!(
        required_act_count(StageWorkKind::MainBook),
        MAIN_BOOK_ACT_COUNT
    );
    assert_eq!(MAIN_BOOK_ACT_COUNT, 5);
    assert_eq!(
        required_act_count(StageWorkKind::Novella),
        NOVELLA_ACT_COUNT
    );
    assert_eq!(NOVELLA_ACT_COUNT, 1);

    assert!(!is_valid_act_number(StageWorkKind::MainBook, 0));
    assert!(is_valid_act_number(StageWorkKind::MainBook, 5));
    assert!(!is_valid_act_number(StageWorkKind::MainBook, 6));

    assert!(is_valid_act_number(StageWorkKind::Novella, 1));
    assert!(!is_valid_act_number(StageWorkKind::Novella, 2));
}

#[test]
fn weather_lighting_honors_reduced_motion_and_thunder_sync() {
    for mode in StageWeatherMode::ALL {
        let full = build_stage_weather_lighting(mode, false);
        assert!(full.rain_intensity_bps <= STAGE_MAX_BPS);
        assert!(full.fog_density_bps <= STAGE_MAX_BPS);
        assert!(full.wetness_specular_bps <= STAGE_MAX_BPS);
        assert!(full.lightning_flash_bps <= STAGE_MAX_BPS);

        let reduced = build_stage_weather_lighting(mode, true);
        assert_eq!(reduced.lightning_flash_bps, REDUCED_MOTION_MAX_FLASH_BPS);
        assert!(reduced.reduced_motion_applied);
    }

    assert_eq!(stage_thunder_delay_ms(0), 0);
    assert_eq!(stage_thunder_delay_ms(343), 1_000);
    assert_eq!(stage_thunder_delay_ms(1_715), 5_000);
    assert!(
        schedule_stage_act_sync(
            StageWorkKind::Novella,
            2,
            1,
            0,
            0,
            343,
            StageWeatherMode::Storm,
            false,
            "Invalid act"
        )
        .is_none()
    );
}

#[test]
fn spoiler_guard_blocks_unicode_obfuscations_before_book_5a_and_digests() {
    let leaked_cyrillic = concat!("n\u{0456}hi", "lux");
    let leaked_bidi = format!("\u{202E}{}\u{202C}", concat!("xul", "ihin"));
    assert!(stage_caption_has_spoiler(leaked_cyrillic, 4));
    assert!(stage_caption_has_spoiler(&leaked_bidi, 4));
    assert!(!stage_caption_has_spoiler(leaked_cyrillic, 5));

    let c1 = schedule_stage_act_sync(
        StageWorkKind::MainBook,
        3,
        4,
        10_000,
        2_000,
        1_029,
        StageWeatherMode::ThunderSquall,
        true,
        leaked_cyrillic,
    )
    .expect("valid main book act 3");
    assert_eq!(c1.thunder_crack_ms, 15_000);
    assert_eq!(c1.lighting.lightning_flash_bps, 0);
    assert!(c1.caption_redacted);
    assert_eq!(c1.caption, STAGE_SPOILER_MARKER);
    assert!(c1.caption.is_ascii());

    let c2 = schedule_stage_act_sync(
        StageWorkKind::MainBook,
        5,
        5,
        20_000,
        500,
        0,
        StageWeatherMode::Clear,
        false,
        "Curtain call over the Astral Express.",
    )
    .expect("valid main book act 5");
    assert!(!c2.caption_redacted);
    assert_eq!(c2.thunder_crack_ms, 20_500);

    let b1 = build_stage_weather_act_bundle(vec![c1.clone(), c2.clone()]);
    let b2 = build_stage_weather_act_bundle(vec![c1, c2]);
    assert_eq!(b1.digest_u64, b2.digest_u64);
    assert_eq!(b1.digest_hex, b2.digest_hex);
    assert_eq!(b1.digest_hex.len(), 16);
}
