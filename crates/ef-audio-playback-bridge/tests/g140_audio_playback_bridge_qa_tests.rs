//! HOYO-MiX Stem Ducking, Spatial Mix Bounds & Commercial Narrator Fallback QA (G140.27).
//!
//! Verifies:
//! - Sidechain ducking applies strictly to `Music`/`Ambience`, respects floor and mute
//!   precedence, and stays bounded in `0..=PLAYBACK_GAIN_BPS_SCALE`.
//! - Constant-power panning, equal-power crossfading, sanitizer guards, and soft-knee
//!   limiting stay finite, bounded, and energy-conserving on edge inputs (`NaN`, `Inf`).
//! - `enforce_voice_gate` fails closed under `DistributionProfile::Commercial` whenever
//!   a cloned voice lacks an OmniVoice `design_prompt` or canonical fallback ID, and
//!   substitutes valid cloned voices strictly with `00613a3b-6460-4b4c-81df-13b06418310e`
//!   with zero cloned ID or local asset path leakage.
//! - `resolve_aha_narrator_cue` enforces canonical narrator fallback and spoiler-safe
//!   ASCII labels across all 6 planetary soundtrack profiles.
//! - `PlaybackBusPoolState` preserves channel cap and exact conservation invariants.

use ef_audio_playback_bridge::{
    AudioBusKind, AudioPlaybackError, CANONICAL_NARRATOR_FALLBACK_ID, CastManifestEntry,
    DEFAULT_DUCK_FLOOR_BPS, DistributionProfile, DynamicIntensityTier, MAX_PITCH_SCALE,
    MAX_PLAYBACK_CHANNELS, MIN_GAIN_DB, MIN_PITCH_SCALE, PLAYBACK_GAIN_BPS_SCALE,
    PlanetarySoundtrackProfile, PlaybackBusPoolState, PlaybackChannelBoundsError,
    apply_ducking_and_mute_pure, clamp_bus_gain_bps_pure, compute_bus_effective_gain_bps,
    constant_power_pan_gains, enforce_voice_gate, equal_power_crossfade_gains,
    is_aha_narrator_hook_valid, is_spoiler_safe_ascii, pan_from_yaw_delta_deg,
    resolve_aha_narrator_cue, sanitize_gain_db, sanitize_intensity, sanitize_pan,
    sanitize_pitch_scale, soft_knee_limit,
};

const EXPECTED_CANONICAL_NARRATOR_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn cloned_cast_entry(
    id: &str,
    voice_id: &str,
    voice_type: &str,
    non_commercial_only: bool,
    design_prompt: &str,
    fallback_voice_id: &str,
) -> CastManifestEntry {
    CastManifestEntry {
        id: id.to_owned(),
        canonical_name: id.to_owned(),
        voice_id: voice_id.to_owned(),
        voice_type: voice_type.to_owned(),
        non_commercial_only,
        design_prompt: design_prompt.to_owned(),
        fallback_voice_id: fallback_voice_id.to_owned(),
        fallback_voice_name: "Aha Calibre Narrator".to_owned(),
        style: "deadpan".to_owned(),
        avatar_path: Some("local/avatar.png".to_owned()),
    }
}

#[test]
fn stem_ducking_spatial_pan_and_crossfade_mix_bounds() {
    let buses = [
        AudioBusKind::Master,
        AudioBusKind::Music,
        AudioBusKind::Dialogue,
        AudioBusKind::Sfx,
        AudioBusKind::Ambience,
    ];

    for bus in buses {
        // Mute strictly overrides every bus regardless of base gain or ducking state.
        assert_eq!(
            compute_bus_effective_gain_bps(bus, 12_000, true, true, 5_000),
            0
        );
        assert_eq!(
            compute_bus_effective_gain_bps(bus, 8_000, true, false, 0),
            0
        );

        let unducked = compute_bus_effective_gain_bps(bus, 12_000, false, false, 5_000);
        assert_eq!(unducked, PLAYBACK_GAIN_BPS_SCALE);

        let ducked = compute_bus_effective_gain_bps(bus, 8_000, false, true, 6_000);
        if matches!(bus, AudioBusKind::Music | AudioBusKind::Ambience) {
            assert_eq!(ducked, 3_200);
        } else {
            assert_eq!(ducked, 8_000);
        }
        assert!(ducked <= clamp_bus_gain_bps_pure(8_000));
    }

    // Extreme attenuation clamps to floor; quiet bus is never amplified by floor.
    assert_eq!(
        apply_ducking_and_mute_pure(9_000, 10_000, DEFAULT_DUCK_FLOOR_BPS, false),
        DEFAULT_DUCK_FLOOR_BPS
    );
    assert_eq!(
        apply_ducking_and_mute_pure(500, 9_500, DEFAULT_DUCK_FLOOR_BPS, false),
        500
    );

    // Constant-power stereo pan preserves unity power across valid range.
    for pan in [-1.0_f32, -0.5, 0.0, 0.5, 1.0] {
        let (left, right) = constant_power_pan_gains(pan);
        assert!(left.is_finite() && right.is_finite());
        assert!((0.0..=1.0).contains(&left));
        assert!((0.0..=1.0).contains(&right));
        let power = left * left + right * right;
        assert!(
            (power - 1.0).abs() < 1e-4,
            "pan={pan} broke constant-power law: power={power}"
        );
    }

    // Equal-power crossfade preserves unity power and survives non-finite inputs.
    for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0, -5.0, 5.0, f32::NAN] {
        let (a, b) = equal_power_crossfade_gains(t);
        assert!(a.is_finite() && b.is_finite());
        assert!((-1e-6..=1.0 + 1e-6).contains(&a), "t={t} a={a}");
        assert!((-1e-6..=1.0 + 1e-6).contains(&b), "t={t} b={b}");
        let power = a * a + b * b;
        assert!((power - 1.0).abs() < 1e-4, "t={t} power={power}");
    }

    // Sanitizers guard NaN/Inf/out-of-range parameters safely.
    assert_eq!(sanitize_pan(f32::NAN), 0.0);
    assert_eq!(sanitize_pan(-9.0), -1.0);
    assert_eq!(sanitize_pan(9.0), 1.0);
    assert_eq!(sanitize_intensity(f32::NAN), 0.0);
    assert_eq!(sanitize_intensity(4.0), 1.0);
    assert_eq!(sanitize_pitch_scale(0.01), MIN_PITCH_SCALE);
    assert_eq!(sanitize_pitch_scale(99.0), MAX_PITCH_SCALE);
    assert_eq!(sanitize_gain_db(-200.0), MIN_GAIN_DB);
    assert_eq!(sanitize_gain_db(20.0), 0.0);
    assert!(pan_from_yaw_delta_deg(0.0).abs() < 1e-5);
    assert!((-1.0..=1.0).contains(&pan_from_yaw_delta_deg(90.0)));
    assert!((-1.0..=1.0).contains(&pan_from_yaw_delta_deg(-90.0)));

    // Soft-knee limiter clamps extreme samples strictly inside [-1.0, 1.0].
    for raw in [-10.0_f32, -1.5, -0.5, 0.0, 0.5, 1.5, 10.0] {
        let limited = soft_knee_limit(raw);
        assert!(limited.is_finite());
        assert!((-1.0..=1.0).contains(&limited));
    }
}

#[test]
fn commercial_voice_gate_substitutes_cloned_voices_with_canonical_narrator_fallback() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        EXPECTED_CANONICAL_NARRATOR_ID
    );

    let cloned_id = "cloned-stelle-voice-9999";
    let roster = vec![
        cloned_cast_entry(
            "stelle",
            cloned_id,
            "cloned",
            true,
            "Calm grounded dry mezzo-soprano trailblazer voice",
            CANONICAL_NARRATOR_FALLBACK_ID,
        ),
        cloned_cast_entry(
            "narrator",
            CANONICAL_NARRATOR_FALLBACK_ID,
            "preset",
            false,
            "Wry cosmic storyteller narrator voice",
            CANONICAL_NARRATOR_FALLBACK_ID,
        ),
    ];

    let non_comm = enforce_voice_gate(&roster, DistributionProfile::NonCommercial)
        .expect("non-commercial profile permits valid cloned voice");
    assert!(non_comm.audit_report.passed);
    assert_eq!(non_comm.fallback_count, 0);
    assert_eq!(non_comm.resolutions[0].resolved_profile_id, cloned_id);

    let comm = enforce_voice_gate(&roster, DistributionProfile::Commercial)
        .expect("commercial profile substitutes cloned voice with canonical fallback");
    assert!(comm.audit_report.passed);
    assert_eq!(comm.fallback_count, 1);

    let stelle = &comm.resolutions[0];
    assert!(stelle.fallback_applied);
    assert_eq!(stelle.resolved_profile_id, EXPECTED_CANONICAL_NARRATOR_ID);
    assert_ne!(stelle.resolved_profile_id, cloned_id);
    assert!(
        stelle.offline_asset_path.is_none(),
        "commercial fallback must never leak offline cloned asset path"
    );
    assert!(
        stelle
            .omnivoice_design_prompt
            .as_deref()
            .is_some_and(|p| !p.is_empty())
    );

    let narrator = &comm.resolutions[1];
    assert!(!narrator.fallback_applied);
    assert_eq!(narrator.resolved_profile_id, EXPECTED_CANONICAL_NARRATOR_ID);
}

#[test]
fn commercial_voice_gate_fails_closed_when_cloned_voice_lacks_prompt_or_fallback() {
    // Missing OmniVoice design_prompt fails closed under Commercial.
    let missing_prompt = vec![cloned_cast_entry(
        "march7",
        "cloned-march-1",
        "cloned",
        true,
        "   ",
        CANONICAL_NARRATOR_FALLBACK_ID,
    )];
    let err_prompt = enforce_voice_gate(&missing_prompt, DistributionProfile::Commercial)
        .expect_err("cloned voice with blank design_prompt must fail closed");
    assert!(matches!(
        err_prompt,
        AudioPlaybackError::CommercialGateBlocked {
            blocked_count: 1,
            ..
        }
    ));

    // Wrong fallback voice UUID fails closed under Commercial.
    let bad_fallback = vec![cloned_cast_entry(
        "danheng",
        "cloned-danheng-2",
        "cloned",
        true,
        "Measured stoic archival baritone",
        "00000000-0000-0000-0000-000000000000",
    )];
    let err_fallback = enforce_voice_gate(&bad_fallback, DistributionProfile::Commercial)
        .expect_err("cloned voice with non-canonical fallback UUID must fail closed");
    assert!(matches!(
        err_fallback,
        AudioPlaybackError::CommercialGateBlocked {
            blocked_count: 1,
            ..
        }
    ));

    // voice_type == "cloned" triggers commercial gate even if non_commercial_only is false.
    let flagged_by_type = vec![cloned_cast_entry(
        "himeko",
        "cloned-himeko-3",
        "cloned",
        false,
        "",
        "",
    )];
    assert!(matches!(
        enforce_voice_gate(&flagged_by_type, DistributionProfile::Commercial),
        Err(AudioPlaybackError::CommercialGateBlocked { .. })
    ));
}

#[test]
fn narrator_cue_hook_and_playback_pool_enforce_commercial_fallback_and_caps() {
    let planets = [
        PlanetarySoundtrackProfile::HertaSpaceStation,
        PlanetarySoundtrackProfile::BelobogEternalFreeze,
        PlanetarySoundtrackProfile::XianzhouLuofu,
        PlanetarySoundtrackProfile::PenaconyDreamscape,
        PlanetarySoundtrackProfile::AmphoreusDawn,
        PlanetarySoundtrackProfile::AstralExpressCosmos,
    ];

    for planet in planets {
        let hook = resolve_aha_narrator_cue(
            planet,
            DynamicIntensityTier::BossPhase2,
            DistributionProfile::Commercial,
            Some("cloned-unauthorized-voice-id"),
        )
        .expect("commercial narrator cue resolves with canonical fallback");

        assert!(is_aha_narrator_hook_valid(
            &hook,
            DistributionProfile::Commercial
        ));
        assert!(hook.fallback_applied);
        assert_eq!(hook.voice_id, EXPECTED_CANONICAL_NARRATOR_ID);
        assert!(is_spoiler_safe_ascii(&hook.persona_label));
        assert!(is_spoiler_safe_ascii(&hook.callout_line));
    }

    // Channel pool enforces 1..=MAX_PLAYBACK_CHANNELS and exact conservation across bursts.
    assert_eq!(
        PlaybackBusPoolState::new(0),
        Err(PlaybackChannelBoundsError::ZeroChannelCap)
    );
    assert_eq!(
        PlaybackBusPoolState::new(MAX_PLAYBACK_CHANNELS + 1),
        Err(PlaybackChannelBoundsError::ChannelCapTooLarge {
            cap: MAX_PLAYBACK_CHANNELS + 1,
            max: MAX_PLAYBACK_CHANNELS,
        })
    );

    let mut pool = PlaybackBusPoolState::new(24).expect("valid channel pool");
    for (req, rel) in [(10, 2), (20, 5), (u32::MAX, 100), (8, 0)] {
        let (granted, rejected) = pool.acquire(req);
        assert_eq!(u64::from(granted) + u64::from(rejected), u64::from(req));
        assert!(pool.active_channels <= pool.max_channels);
        assert!(pool.invariants_hold());

        let released = pool.release(rel);
        assert!(released <= rel);
        assert!(pool.invariants_hold());
    }
    let _drained = pool.release(pool.active_channels);
    assert_eq!(pool.active_channels, 0);
    assert!(pool.invariants_hold());
}
