//! Integration tests for `ef-audio-playback-bridge` (100% self-contained, zero network).

use std::path::{Path, PathBuf};

use ef_audio_playback_bridge::{
    AudioPlaybackError, BossTransitionMode, CANONICAL_NARRATOR_FALLBACK_ID, CastManifestEntry,
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, DEFAULT_DUCK_ATTENUATION_DB, DEFAULT_SAMPLE_RATE_HZ,
    DistributionProfile, HsrAudioManifestBundle, MixerRenderConfig, MusicCueEvent, MusicState,
    WAV_HEADER_BYTES, WorldAlbum, build_audio_playback_report, db_to_linear, encode_wav_pcm_s16le,
    enforce_voice_gate, equal_power_crossfade_gains, fnv1a_bytes, load_from_hsr_manifest_dir,
    parse_act_json, parse_and_verify_wav_header, parse_boss_transitions_manifest,
    parse_cast_manifest, parse_pronunciation_manifest, parse_soundscapes_manifest,
    render_boss_phase_mix, run_audio_playback_bridge_showcase,
    run_audio_playback_bridge_showcase_json, soft_knee_limit,
};
use ef_voice_cast_bridge::VoiceResolutionMode;

fn sample_cloned_entry(
    id: &str,
    voice_id: &str,
    design_prompt: &str,
    fallback_id: &str,
) -> CastManifestEntry {
    CastManifestEntry {
        id: id.to_owned(),
        canonical_name: id.to_owned(),
        voice_id: voice_id.to_owned(),
        voice_type: "cloned".to_owned(),
        non_commercial_only: true,
        design_prompt: design_prompt.to_owned(),
        fallback_voice_id: fallback_id.to_owned(),
        fallback_voice_name: "Aha \u{00B7} Calibre narrator".to_owned(),
        style: "deadpan".to_owned(),
        avatar_path: None,
    }
}

#[test]
fn embedded_default_manifest_bundle_loads_all_sections() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    assert_eq!(bundle.master_format.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);
    assert_eq!(bundle.master_format.channels, DEFAULT_CHANNELS);
    assert_eq!(bundle.master_format.bit_depth, DEFAULT_BITS_PER_SAMPLE);
    assert!(bundle.soundscapes.contains_key("crisis"));
    assert!(bundle.soundscapes.contains_key("dawn-of-disaster"));
    assert!(bundle.boss_transitions.contains_key("doomsday_beast"));
    assert!(bundle.pronunciations.len() >= 6);
    assert!(bundle.cast.contains_key("narrator"));
    assert!(bundle.cast.contains_key("stelle"));
    assert!(bundle.cast.contains_key("dan_heng"));
    assert!(bundle.cast.contains_key("march_7th"));
    assert_eq!(bundle.default_act.volume_id, "book-01");
}

#[test]
fn soundscapes_manifest_parses_json_format() {
    let json = r#"{
        "master_format": {
            "sample_rate_hz": 24000,
            "channels": 2,
            "bit_depth": 16,
            "encoding": "pcm_s16le",
            "limiter": "soft_knee",
            "panning": "equal_power"
        },
        "music_cues": {
            "wildfire": {
                "cue_id": "wildfire",
                "ost_ref": "ost:wildfire",
                "title": "Wildfire",
                "album": "Of Snow and Ember",
                "bpm": 138,
                "key": "D minor",
                "fade_in_ms": 800,
                "fade_out_ms": 2500,
                "gain_db": -11.0,
                "duck_db": -6.0,
                "default_pan": 0.0,
                "distribution": "NonCommercial",
                "commercial_replacement": "original_bed:heroic_drive_d_min"
            }
        }
    }"#;
    let (fmt, cues) = parse_soundscapes_manifest(json).expect("json soundscapes");
    assert_eq!(fmt.sample_rate_hz, 24_000);
    let wildfire = cues.get("wildfire").expect("wildfire cue");
    assert_eq!(wildfire.bpm, 138);
    assert_eq!(wildfire.ost_ref, "ost:wildfire");
    assert_eq!(
        wildfire.commercial_replacement.as_deref(),
        Some("original_bed:heroic_drive_d_min")
    );
}

#[test]
fn boss_transitions_manifest_parses_yaml_and_json() {
    let yaml = r#"
bosses:
  - boss_id: svarog
    display_name: Svarog
    book_id: book-01
    is_multi_phase: true
    non_commercial_only: true
    phases:
      - phase: 1
        track_id: ost:godfather
        title: Godfather
        album: Of Snow and Ember
        transition_mode: crossfade
        fade_in_ms: 400
        fade_out_ms: 1200
        beat_drop_silence_ms: 0
        duck_db: -6.0
        narrative_trigger: Automaton shields engage.
      - phase: 2
        track_id: ost:wildfire
        title: Wildfire
        album: Of Snow and Ember
        transition_mode: stinger_drop
        fade_in_ms: 250
        fade_out_ms: 1600
        beat_drop_silence_ms: 300
        duck_db: -6.0
        narrative_trigger: Preservation resonance erupts.
"#;
    let parsed = parse_boss_transitions_manifest(yaml).expect("yaml boss");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].boss_id, "svarog");
    assert_eq!(parsed[0].phases.len(), 2);
    assert_eq!(
        parsed[0].phases[1].transition_mode,
        BossTransitionMode::StingerDrop
    );
    assert_eq!(parsed[0].phases[1].beat_drop_silence_ms, 300);

    let json = serde_json::to_string(&parsed).expect("serialize bosses");
    let reparsed = parse_boss_transitions_manifest(&json).expect("json bosses");
    assert_eq!(reparsed, parsed);
}

#[test]
fn pronunciation_manifest_lookup_is_case_insensitive() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let stellaron = bundle
        .lookup_pronunciation("STELLARON")
        .expect("Stellaron pronunciation");
    assert_eq!(stellaron.respelling, "Stel-uh-ron");
    assert_eq!(stellaron.omnivoice_phoneme, "[S T EH1 L AH0 R AA0 N]");

    let qlipoth = bundle
        .lookup_pronunciation("  qlipoth ")
        .expect("Qlipoth pronunciation");
    assert_eq!(qlipoth.respelling, "Klee-poth");
    assert!(
        bundle
            .lookup_pronunciation("nonexistent_term_xyz")
            .is_none()
    );
}

#[test]
fn pronunciation_manifest_parses_json_array() {
    let json = r#"[
        {
            "term": "Amphoreus",
            "respelling": "Am-for-ee-us",
            "ipa": "/\u00e6m\u02c8f\u0254\u02d0r.i.\u0259s/",
            "omnivoice_phoneme": "[AE0 M F AO1 R IY0 AH0 S]"
        }
    ]"#;
    let entries = parse_pronunciation_manifest(json).expect("json pronunciation");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].term, "Amphoreus");
}

#[test]
fn cast_manifest_parses_json_object() {
    let json = r#"{
        "cast": {
            "narrator": {
                "id": "narrator",
                "canonical_name": "Aha \u00b7 Calibre narrator",
                "voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
                "voice_type": "preset",
                "non_commercial_only": false,
                "design_prompt": "Warm baritone-tenor cosmic storyteller.",
                "fallback_voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
                "fallback_voice_name": "Aha \u00b7 Calibre narrator",
                "style": "wry",
                "avatar_path": null
            }
        }
    }"#;
    let entries = parse_cast_manifest(json).expect("json cast");
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].is_cloned_voice());
}

#[test]
fn act_json_rejects_malformed_input() {
    let err = parse_act_json("{not valid json").expect_err("must reject invalid JSON");
    assert!(matches!(err, AudioPlaybackError::ManifestParse { .. }));
}

#[test]
fn missing_hsr_manifest_dir_fails_gracefully() {
    let missing = Path::new("/nonexistent/hsr_by_brando/audio_missing_dir");
    let err = load_from_hsr_manifest_dir(missing).expect_err("missing dir must error");
    assert!(matches!(
        err,
        AudioPlaybackError::Io { .. } | AudioPlaybackError::UnsupportedTarget { .. }
    ));
}

#[test]
fn optional_local_hsr_manifest_dir_loads_if_present() {
    let Some(dir) = std::env::var_os("HSR_REPO").map(|p| PathBuf::from(p).join("audio")) else {
        return; // 100% self-contained in CI when external repo is absent.
    };
    if !dir.is_dir() {
        return; // 100% self-contained in CI when external repo is absent.
    }
    let bundle = load_from_hsr_manifest_dir(&dir).expect("load real local HSR audio manifests");
    assert!(bundle.soundscapes.len() >= 3);
    assert!(bundle.boss_transitions.contains_key("doomsday_beast"));
    assert!(bundle.pronunciations.len() >= 6);
    assert!(bundle.cast.contains_key("narrator"));
    assert!(bundle.cast.contains_key("stelle"));
}

#[test]
fn equal_power_crossfade_maintains_unit_power_sum() {
    for step in 0..=100 {
        let t = step as f32 / 100.0;
        let (g1, g2) = equal_power_crossfade_gains(t);
        let power = g1 * g1 + g2 * g2;
        assert!(
            (power - 1.0).abs() < 1e-5,
            "t={t} produced power={power} (g1={g1}, g2={g2})"
        );
    }
    let (start_1, start_2) = equal_power_crossfade_gains(0.0);
    assert!((start_1 - 1.0).abs() < 1e-5);
    assert!(start_2.abs() < 1e-5);
    let (end_1, end_2) = equal_power_crossfade_gains(1.0);
    assert!(end_1.abs() < 1e-5);
    assert!((end_2 - 1.0).abs() < 1e-5);
}

#[test]
fn boss_phase_one_to_two_crossfade_emits_stinger_and_smooth_power() {
    let config = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    let mix = render_boss_phase_mix(&config).expect("render mix");

    assert!(mix.metrics.crossfade_power_min >= 0.999);
    assert!(mix.metrics.crossfade_power_max <= 1.001);
    assert!(
        mix.music_events.iter().any(|ev| matches!(
            ev,
            MusicCueEvent::StartTrack {
                state: MusicState::BossPhaseOne,
                ..
            }
        )),
        "expected BossPhaseOne StartTrack event"
    );
    assert!(
        mix.music_events
            .iter()
            .any(|ev| matches!(ev, MusicCueEvent::FireStinger { .. })),
        "expected mandatory FireStinger on BossPhaseTwoTransition"
    );
    assert!(
        mix.music_events.iter().any(|ev| matches!(
            ev,
            MusicCueEvent::BeatSyncedCrossfade {
                from: MusicState::BossPhaseOne,
                to: MusicState::BossPhaseTwoTransition,
                ..
            }
        )),
        "expected BossPhaseOne -> BossPhaseTwoTransition BeatSyncedCrossfade"
    );
}

#[test]
fn dialogue_ducking_envelope_hits_minus_6db_and_recovers() {
    let config = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    let mix = render_boss_phase_mix(&config).expect("render mix");
    let expected = db_to_linear(DEFAULT_DUCK_ATTENUATION_DB); // ~ 0.5012

    assert!(
        (mix.metrics.ducking_gain_min - expected).abs() < 0.015,
        "expected ~{expected:.4}, got {:.4}",
        mix.metrics.ducking_gain_min
    );
    assert!(
        (mix.metrics.ducking_gain_max - 1.0).abs() < 0.005,
        "expected recovery to 1.0, got {:.4}",
        mix.metrics.ducking_gain_max
    );
    assert!(
        (mix.metrics.ducking_db_min - (-6.0)).abs() < 0.1,
        "expected -6.0 dB min, got {:.2}",
        mix.metrics.ducking_db_min
    );
}

#[test]
fn commercial_gate_substitutes_all_cloned_voices_with_aha_narrator() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let cast: Vec<_> = bundle.cast.values().cloned().collect();
    let outcome = enforce_voice_gate(&cast, DistributionProfile::Commercial)
        .expect("commercial gate must pass with valid fallbacks");

    assert!(outcome.audit_report.passed);
    assert_eq!(outcome.fallback_count, 3); // stelle, dan_heng, march_7th

    for res in &outcome.resolutions {
        if res.non_commercial_only {
            assert!(res.fallback_applied);
            assert_eq!(res.resolved_profile_id, CANONICAL_NARRATOR_FALLBACK_ID);
            assert_eq!(res.mode, VoiceResolutionMode::OmniVoiceDesignFallback);
            assert!(res.offline_asset_path.is_none());
            assert!(res.omnivoice_design_prompt.is_some());
            // Never leak the original cloned UUID!
            let orig = bundle.cast.get(&res.speaker_id).expect("original cast");
            assert_ne!(res.resolved_profile_id, orig.voice_id);
        } else {
            assert_eq!(res.speaker_id, "narrator");
            assert!(!res.fallback_applied);
            assert_eq!(res.resolved_profile_id, CANONICAL_NARRATOR_FALLBACK_ID);
        }
    }
}

#[test]
fn commercial_gate_fails_closed_when_design_prompt_missing() {
    let unbacked = sample_cloned_entry(
        "kafka",
        "cloned-kafka-uuid-0001",
        "   ",
        CANONICAL_NARRATOR_FALLBACK_ID,
    );
    let err = enforce_voice_gate(&[unbacked], DistributionProfile::Commercial)
        .expect_err("must fail closed without design prompt");
    assert!(matches!(
        err,
        AudioPlaybackError::CommercialGateBlocked { .. }
    ));
}

#[test]
fn commercial_gate_fails_closed_when_narrator_fallback_wrong() {
    let wrong_fb = sample_cloned_entry(
        "silver_wolf",
        "cloned-sw-uuid-0002",
        "playful cool young woman hacker voice",
        "not-the-canonical-narrator-id",
    );
    let err = enforce_voice_gate(&[wrong_fb], DistributionProfile::Commercial)
        .expect_err("must fail closed with non-canonical fallback");
    assert!(matches!(
        err,
        AudioPlaybackError::CommercialGateBlocked { .. }
    ));
}

#[test]
fn non_commercial_gate_allows_cloned_voices_with_attribution() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let cast: Vec<_> = bundle.cast.values().cloned().collect();
    let outcome = enforce_voice_gate(&cast, DistributionProfile::NonCommercial)
        .expect("non-commercial gate allows cloned voices");

    assert!(outcome.audit_report.passed);
    assert_eq!(outcome.fallback_count, 0);
    assert_eq!(outcome.audit_report.attribution_required_count, 3);
    let stelle = outcome
        .resolutions
        .iter()
        .find(|r| r.speaker_id == "stelle")
        .expect("stelle resolution");
    assert_eq!(stelle.mode, VoiceResolutionMode::ClonedOfflineProfile);
    assert_eq!(
        stelle.resolved_profile_id,
        "b2f15805-b1e9-5309-ad54-420fc275cb15"
    );
}

#[test]
fn wav_header_and_payload_are_valid_pcm_s16le() {
    let config = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    let mix = render_boss_phase_mix(&config).expect("render mix");
    let header = parse_and_verify_wav_header(&mix.wav_bytes).expect("valid WAV header");

    assert_eq!(header.audio_format, 1);
    assert_eq!(header.channels, 2);
    assert_eq!(header.sample_rate_hz, 24_000);
    assert_eq!(header.bits_per_sample, 16);
    assert_eq!(header.block_align, 4);
    assert_eq!(header.byte_rate, 96_000);
    let expected_data_bytes = (mix.pcm_i16.len() * 2) as u32;
    assert_eq!(header.data_bytes, expected_data_bytes);
    assert_eq!(
        mix.wav_bytes.len(),
        WAV_HEADER_BYTES + expected_data_bytes as usize
    );
}

#[test]
fn zero_clipping_and_zero_nan_under_hot_limiter_input() {
    assert_eq!(soft_knee_limit(f32::NAN), 0.0);
    assert_eq!(soft_knee_limit(f32::INFINITY), 0.0);
    assert_eq!(soft_knee_limit(f32::NEG_INFINITY), 0.0);
    assert!(soft_knee_limit(5.0) <= 0.98);
    assert!(soft_knee_limit(-5.0) >= -0.98);

    let config = MixerRenderConfig::showcase_default(WorldAlbum::Pnc);
    let mix = render_boss_phase_mix(&config).expect("render mix");
    assert_eq!(mix.metrics.clipped_samples, 0);
    assert_eq!(mix.metrics.nan_or_inf_samples, 0);
    assert!(mix.metrics.peak_amplitude > 0.0 && mix.metrics.peak_amplitude <= 0.98);
    assert!(mix.pcm_f32.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
}

#[test]
fn invalid_wav_and_mixer_configs_are_rejected() {
    assert!(parse_and_verify_wav_header(b"SHORT").is_err());
    assert!(encode_wav_pcm_s16le(&[0, 1, 2], 24_000, 2).is_err());

    let mut bad = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    bad.sample_rate_hz = 100;
    assert!(render_boss_phase_mix(&bad).is_err());

    let mut bad_transition = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    bad_transition.phase_transition_ms = bad_transition.total_duration_ms;
    assert!(render_boss_phase_mix(&bad_transition).is_err());
}

#[test]
fn deterministic_wav_checksum_and_report_digest_parity() {
    let report_a = run_audio_playback_bridge_showcase();
    let report_b = run_audio_playback_bridge_showcase();

    assert_eq!(report_a, report_b);
    assert!(report_a.all_invariants_passed);
    assert_eq!(report_a.wav_fnv1a_checksum, report_b.wav_fnv1a_checksum);
    assert_eq!(report_a.timeline_digest, report_b.timeline_digest);
    assert_eq!(report_a.fallback_count, 3);
    assert_eq!(report_a.stem_timeline.len(), 2);
    assert_eq!(report_a.stem_timeline[0].stem_id, "ost:crises");
    assert_eq!(report_a.stem_timeline[1].stem_id, "ost:dawn_of_disaster");

    let json = run_audio_playback_bridge_showcase_json();
    assert!(!json.is_empty());
    let round_trip: ef_audio_playback_bridge::AudioPlaybackReport =
        serde_json::from_str(&json).expect("showcase JSON round-trip");
    assert_eq!(round_trip, report_a);
    assert_ne!(fnv1a_bytes(b"a"), fnv1a_bytes(b"b"));
}

#[test]
fn unknown_boss_id_returns_typed_error() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let config = MixerRenderConfig::showcase_default(bundle.world_album);
    let err = build_audio_playback_report(
        &bundle,
        "unknown_aeon_boss",
        DistributionProfile::Commercial,
        &config,
    )
    .expect_err("unknown boss must error");
    assert!(matches!(err, AudioPlaybackError::UnknownBoss { .. }));
}
