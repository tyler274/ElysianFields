//! Regression QA suite for `ef-cosmetics-playmats` covering weather playmat
//! clamping and reduced-motion flash caps, intaglio sleeve commercial licensing
//! with narrator fallback UUID, and board-pet cooldown/SVG safety.

#![forbid(unsafe_code)]

use ef_cosmetics_playmats::{
    BoardPetStateMachine, COMMERCIAL_FALLBACK_NARRATOR_UUID, CosmeticsError, DistributionProfile,
    LicenseGateDecision, MAX_WEATHER_BPS, PlaymatWeatherInput, PlaymatWeatherKind,
    REDUCED_MOTION_FLASH_CAP_BPS, build_weather_intaglio_showcase, clamp_weather_bps,
    compute_weather_playmat_spec, default_board_pets, default_intaglio_sleeve_presets,
    default_playmats, evaluate_sleeve_license_gate, render_playmat_svg,
};

#[test]
fn weather_playmat_reduced_motion_and_clamping_bounds() {
    assert_eq!(clamp_weather_bps(0), 0);
    assert_eq!(clamp_weather_bps(u32::MAX), MAX_WEATHER_BPS);

    let kinds = [
        PlaymatWeatherKind::ClearDay,
        PlaymatWeatherKind::MistyRain,
        PlaymatWeatherKind::DownpourStorm,
        PlaymatWeatherKind::ThunderstormPeak,
        PlaymatWeatherKind::SnowWhiteout,
    ];

    for kind in kinds {
        assert!(kind.label().is_ascii());
        let dry = compute_weather_playmat_spec(PlaymatWeatherInput {
            kind,
            rain_intensity_bps: 0,
            fog_density_bps: u32::MAX,
            flash_intensity_bps: u32::MAX,
            reduced_motion: true,
        });
        assert_eq!(dry.rain_ripple_bps, 0);
        assert_eq!(dry.wet_gloss_bps, 0);
        assert_eq!(dry.fog_veil_density_bps, MAX_WEATHER_BPS);
        assert!(dry.lightning_flash_tint_bps <= REDUCED_MOTION_FLASH_CAP_BPS);
        assert_eq!(dry.lightning_flash_hex, "#D8E2F0FF");

        let storm = compute_weather_playmat_spec(PlaymatWeatherInput {
            kind,
            rain_intensity_bps: u32::MAX,
            fog_density_bps: 5_000,
            flash_intensity_bps: 9_000,
            reduced_motion: false,
        });
        assert_eq!(storm.rain_ripple_bps, MAX_WEATHER_BPS);
        assert_eq!(storm.wet_gloss_bps, MAX_WEATHER_BPS);
        assert_eq!(storm.lightning_flash_tint_bps, 9_000);
        assert!(storm.lightning_flash_hex.is_ascii());
    }
}

#[test]
fn intaglio_sleeve_license_gate_and_narrator_fallback_uuid() {
    assert_eq!(
        COMMERCIAL_FALLBACK_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let presets = default_intaglio_sleeve_presets();
    assert_eq!(presets.len(), 4);
    for preset in &presets {
        assert!(preset.sleeve_id.is_ascii());
        assert!(preset.display_name.is_ascii());
        assert!(preset.optical_tier.label().is_ascii());
        let comm = evaluate_sleeve_license_gate(DistributionProfile::Commercial, preset);
        if preset.non_commercial_only {
            assert!(matches!(
                comm,
                LicenseGateDecision::BlockedFallbackApplied { .. }
            ));
        } else {
            assert!(matches!(comm, LicenseGateDecision::Approved { .. }));
        }
        let non_comm = evaluate_sleeve_license_gate(DistributionProfile::NonCommercial, preset);
        assert!(matches!(non_comm, LicenseGateDecision::Approved { .. }));
    }

    let weather = PlaymatWeatherInput {
        kind: PlaymatWeatherKind::ThunderstormPeak,
        rain_intensity_bps: 8_200,
        fog_density_bps: 3_400,
        flash_intensity_bps: 9_500,
        reduced_motion: true,
    };
    let report_comm_a = build_weather_intaglio_showcase(DistributionProfile::Commercial, weather);
    let report_comm_b = build_weather_intaglio_showcase(DistributionProfile::Commercial, weather);
    assert_eq!(report_comm_a.digest_hex, report_comm_b.digest_hex);
    assert_eq!(report_comm_a.blocked_fallback_count, 1);
    assert_eq!(
        report_comm_a.fallback_narrator_uuid,
        COMMERCIAL_FALLBACK_NARRATOR_UUID
    );

    let report_nc = build_weather_intaglio_showcase(DistributionProfile::NonCommercial, weather);
    assert_eq!(report_nc.blocked_fallback_count, 0);
}

#[test]
fn board_pet_fidget_overflow_regression_and_playmat_svg_motion() {
    let pet = default_board_pets()
        .into_iter()
        .next()
        .expect("default board pet exists");
    let trigger = &pet.fidget_triggers[0];
    let mut sm = BoardPetStateMachine::new(&pet.id);

    let first = sm
        .trigger_fidget(&pet, &trigger.id, u64::MAX - 10, true)
        .expect("fidget near u64::MAX succeeds without overflow");
    assert_eq!(first.active_until_ms, u64::MAX);
    assert_eq!(first.cooldown_until_ms, u64::MAX);
    assert!(first.motion_suppressed);
    assert_eq!(first.effective_animation_tag, trigger.reduced_motion_tag);

    assert!(matches!(
        sm.trigger_fidget(&pet, &trigger.id, u64::MAX - 20, false),
        Err(CosmeticsError::TimestampRegression { .. })
    ));
    assert!(matches!(
        sm.trigger_fidget(&pet, &trigger.id, u64::MAX - 5, false),
        Err(CosmeticsError::FidgetOnCooldown { .. })
    ));

    let playmat = default_playmats()
        .into_iter()
        .next()
        .expect("default playmat exists");
    let svg_reduced = render_playmat_svg(&playmat, 640, 360, true);
    let svg_full = render_playmat_svg(&playmat, 640, 360, false);
    assert!(!svg_reduced.contains("<animateTransform"));
    assert!(svg_full.contains("<animateTransform"));
    assert!(svg_reduced.is_ascii() && svg_full.is_ascii());
    assert!(!ef_cosmetics_playmats::contains_external_url(&svg_reduced));
    assert!(!ef_cosmetics_playmats::contains_external_url(&svg_full));
}
