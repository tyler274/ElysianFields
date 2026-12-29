//! Integration tests for weather-reactive playmats, Reverse-Intaglio / Essex Crystal sleeves,
//! and Commercial vs NonCommercial compliance gating.

use ef_cosmetics_playmats::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, DistributionProfile, LicenseGateDecision, MAX_WEATHER_BPS,
    PlaymatWeatherInput, PlaymatWeatherKind, REDUCED_MOTION_FLASH_CAP_BPS, SleeveOpticalTier,
    build_weather_intaglio_showcase, compute_weather_playmat_spec, default_intaglio_sleeve_presets,
    evaluate_sleeve_license_gate,
};

#[test]
fn weather_playmat_clamps_intensities_and_caps_reduced_motion_flash() {
    let storm = compute_weather_playmat_spec(PlaymatWeatherInput {
        kind: PlaymatWeatherKind::ThunderstormPeak,
        rain_intensity_bps: 25_000,
        fog_density_bps: 15_000,
        flash_intensity_bps: 99_999,
        reduced_motion: false,
    });
    assert_eq!(storm.rain_ripple_bps, MAX_WEATHER_BPS);
    assert_eq!(storm.fog_veil_density_bps, MAX_WEATHER_BPS);
    assert_eq!(storm.lightning_flash_tint_bps, MAX_WEATHER_BPS);
    assert_eq!(storm.wet_gloss_bps, MAX_WEATHER_BPS);

    let safe = compute_weather_playmat_spec(PlaymatWeatherInput {
        kind: PlaymatWeatherKind::ThunderstormPeak,
        rain_intensity_bps: 7_500,
        fog_density_bps: 4_000,
        flash_intensity_bps: 9_800,
        reduced_motion: true,
    });
    assert_eq!(safe.lightning_flash_tint_bps, REDUCED_MOTION_FLASH_CAP_BPS);
    assert_eq!(safe.lightning_flash_hex, "#D8E2F0FF");

    let dry = compute_weather_playmat_spec(PlaymatWeatherInput::default());
    assert_eq!(dry.rain_ripple_bps, 0);
    assert_eq!(dry.wet_gloss_bps, 0);
}

#[test]
fn commercial_profile_fails_closed_on_non_commercial_intaglio_sleeve() {
    let presets = default_intaglio_sleeve_presets();
    assert_eq!(presets.len(), 4);
    assert!(
        presets
            .iter()
            .any(|p| p.optical_tier == SleeveOpticalTier::ReversePavilionIntaglio)
    );
    let nc = presets.iter().find(|p| p.non_commercial_only).unwrap();

    let blocked = evaluate_sleeve_license_gate(DistributionProfile::Commercial, nc);
    assert_eq!(
        blocked,
        LicenseGateDecision::BlockedFallbackApplied {
            requested_id: nc.sleeve_id.clone(),
            fallback_id: "sleeve.standard_matte".to_owned(),
            narrator_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
        }
    );

    let allowed = evaluate_sleeve_license_gate(DistributionProfile::NonCommercial, nc);
    assert_eq!(
        allowed,
        LicenseGateDecision::Approved {
            asset_id: nc.sleeve_id.clone(),
            narrator_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
        }
    );
}

#[test]
fn showcase_report_is_deterministic_and_tracks_fallback_counts() {
    let input = PlaymatWeatherInput {
        kind: PlaymatWeatherKind::DownpourStorm,
        rain_intensity_bps: 6_400,
        fog_density_bps: 3_200,
        flash_intensity_bps: 5_000,
        reduced_motion: true,
    };
    let commercial = build_weather_intaglio_showcase(DistributionProfile::Commercial, input);
    let repeat = build_weather_intaglio_showcase(DistributionProfile::Commercial, input);
    let non_comm = build_weather_intaglio_showcase(DistributionProfile::NonCommercial, input);

    assert_eq!(commercial.digest_hex, repeat.digest_hex);
    assert_ne!(commercial.digest_hex, non_comm.digest_hex);
    assert_eq!(commercial.blocked_fallback_count, 1);
    assert_eq!(non_comm.blocked_fallback_count, 0);
    assert_eq!(
        commercial.fallback_narrator_uuid,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}
