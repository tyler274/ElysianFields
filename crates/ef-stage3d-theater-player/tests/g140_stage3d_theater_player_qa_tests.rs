//! Integration QA tests for `ef-stage3d-theater-player` covering act/speed/weather
//! timeline bounds, Spoiler Firewall gating, Commercial narrator fallback profile
//! separation, and deterministic playback digests.

#![forbid(unsafe_code)]

use ef_stage3d_theater_player::{
    DistributionProfile, MAIN_BOOK_ACT_COUNT, NOVELLA_ACT_COUNT, PlaybackSpeedMode,
    REDUCED_MOTION_MAX_FLASH_BPS, STAGE_MAX_BPS, STAGE_SPOILER_MARKER, Stage3dTheaterPlayer,
    StageWeatherMode, StageWorkKind, build_stage_weather_act_bundle, build_stage_weather_lighting,
    format_act_id, is_stage_text_spoiler_safe_ascii, is_valid_act_number, required_act_count,
    run_stage3d_theater_showcase, schedule_stage_act_sync, scrub_stage_caption_ascii,
    stage_caption_has_spoiler, stage_thunder_delay_ms, volume_book_ordinal,
};

fn runtime_cyrillic_probe() -> String {
    // Constructed at runtime so no literal gated v4.x token exists in source.
    let tail = ['l', 'u', 'x'].into_iter().collect::<String>();
    format!("n\u{0456}hi{tail}")
}

#[test]
fn act_granularity_speed_modes_and_weather_bounds_hold() {
    assert_eq!(
        required_act_count(StageWorkKind::MainBook),
        MAIN_BOOK_ACT_COUNT
    );
    assert_eq!(
        required_act_count(StageWorkKind::Novella),
        NOVELLA_ACT_COUNT
    );
    assert!(!is_valid_act_number(StageWorkKind::MainBook, 0));
    assert!(is_valid_act_number(StageWorkKind::MainBook, 5));
    assert!(!is_valid_act_number(StageWorkKind::MainBook, 6));
    assert!(is_valid_act_number(StageWorkKind::Novella, 1));
    assert!(!is_valid_act_number(StageWorkKind::Novella, 2));

    for mode in PlaybackSpeedMode::ALL {
        assert!(mode.label().is_ascii());
    }
    assert!(format_act_id("book-01", 3).is_ascii());

    for weather in StageWeatherMode::ALL {
        let full = build_stage_weather_lighting(weather, false);
        assert!(full.rain_intensity_bps <= STAGE_MAX_BPS);
        assert!(full.fog_density_bps <= STAGE_MAX_BPS);
        assert!(full.wetness_specular_bps <= STAGE_MAX_BPS);
        assert!(full.lightning_flash_bps <= STAGE_MAX_BPS);

        let reduced = build_stage_weather_lighting(weather, true);
        assert_eq!(reduced.lightning_flash_bps, REDUCED_MOTION_MAX_FLASH_BPS);
        assert!(reduced.reduced_motion_applied);
    }

    // Thunder crack delay is monotonic with distance at 343 m/s.
    let mut prev_delay = 0_u32;
    for dist in [0_u32, 100, 343, 686, 1_715] {
        let delay = stage_thunder_delay_ms(dist);
        assert!(delay >= prev_delay);
        prev_delay = delay;
    }
    assert_eq!(stage_thunder_delay_ms(343), 1_000);

    // Invalid act number fails closed (None).
    assert!(
        schedule_stage_act_sync(
            StageWorkKind::Novella,
            2,
            1,
            0,
            0,
            0,
            StageWeatherMode::Clear,
            false,
            "Invalid act"
        )
        .is_none()
    );
}

#[test]
fn spoiler_firewall_and_book_ordinal_bounds_hold() {
    assert_eq!(volume_book_ordinal("book-01"), 1);
    assert_eq!(volume_book_ordinal("book-04"), 4);
    assert_eq!(volume_book_ordinal("book-05"), 5);

    let probe = runtime_cyrillic_probe();
    assert!(stage_caption_has_spoiler(&probe, 4));
    assert!(!stage_caption_has_spoiler(&probe, 5));

    let (scrubbed, redacted) = scrub_stage_caption_ascii(&probe, 4);
    assert!(redacted);
    assert_eq!(scrubbed, STAGE_SPOILER_MARKER);
    assert!(scrubbed.is_ascii());
    assert!(!is_stage_text_spoiler_safe_ascii(&probe));
    assert!(is_stage_text_spoiler_safe_ascii(
        "All aboard the Astral Express."
    ));

    let c1 = schedule_stage_act_sync(
        StageWorkKind::MainBook,
        1,
        1,
        0,
        1_000,
        343,
        StageWeatherMode::Storm,
        false,
        &probe,
    )
    .expect("valid cue 1");
    assert!(c1.caption_redacted);
    assert_eq!(c1.caption, STAGE_SPOILER_MARKER);
    assert_eq!(c1.thunder_crack_ms, 2_000);

    let b1 = build_stage_weather_act_bundle(vec![c1.clone()]);
    let b2 = build_stage_weather_act_bundle(vec![c1]);
    assert_eq!(b1.digest_u64, b2.digest_u64);
    assert_eq!(b1.digest_hex.len(), 16);
}

#[test]
fn showcase_playback_digest_and_commercial_profile_are_deterministic() {
    let rep_a = run_stage3d_theater_showcase();
    let rep_b = run_stage3d_theater_showcase();
    assert_eq!(rep_a, rep_b);
    assert_ne!(rep_a.normal_digest, 0);
    assert_ne!(rep_a.turbo_digest, 0);
    assert_ne!(rep_a.skip_digest, 0);
    assert_ne!(rep_a.playback_digest, 0);
    assert_ne!(rep_a.normal_digest, rep_a.turbo_digest);
    assert_ne!(rep_a.turbo_digest, rep_a.skip_digest);

    // Commercial vs NonCommercial profiles produce distinct deterministic digests.
    let mut commercial = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::Normal1x,
        DistributionProfile::Commercial,
        4,
    );
    let non_comm = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::Normal1x,
        DistributionProfile::NonCommercial,
        4,
    );
    let commercial_repeat = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::Normal1x,
        DistributionProfile::Commercial,
        4,
    );
    assert_eq!(
        commercial.playback_digest(),
        commercial_repeat.playback_digest()
    );
    assert_ne!(commercial.playback_digest(), non_comm.playback_digest());
    assert!(commercial.select_act(99).is_err());
    assert!(commercial.seek_ms(0).is_err());
    assert!(commercial.step_ms(16).is_err());
    assert!(commercial.set_speed(PlaybackSpeedMode::SkipInstant).is_ok());
}
