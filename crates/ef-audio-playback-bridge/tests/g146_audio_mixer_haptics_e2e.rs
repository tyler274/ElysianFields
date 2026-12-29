#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-audio-playback-bridge`:
//! control-char rejection in `is_spoiler_safe_ascii`, kinetic SFX NaN/Inf and
//! reduced-motion attenuation, Commercial narrator UUID fallback, fail-closed
//! cloned voice gate, and 343 m/s thunder timing validation.

use ef_audio_playback_bridge::{
    CANONICAL_NARRATOR_FALLBACK_ID, CastManifestEntry, DistributionProfile, DynamicIntensityTier,
    KineticSfxCue, KineticUiSfxKind, MIN_GAIN_DB, PlanetarySoundtrackProfile, ThunderAudioEvent,
    enforce_voice_gate, is_spoiler_safe_ascii, resolve_aha_narrator_cue,
};

#[test]
fn spoiler_safe_ascii_rejects_controls_non_ascii_and_forbidden_name() {
    assert!(is_spoiler_safe_ascii("aha.hss.skirmish"));
    assert!(!is_spoiler_safe_ascii("aha\x00.hss"));
    assert!(!is_spoiler_safe_ascii("aha\n.hss"));
    assert!(!is_spoiler_safe_ascii("aha\r.hss"));
    assert!(!is_spoiler_safe_ascii("aha\x1b[31m"));
    assert!(!is_spoiler_safe_ascii("aha\x7f"));
    assert!(!is_spoiler_safe_ascii("aha\u{0085}"));
    assert!(!is_spoiler_safe_ascii(concat!("ni", "hilux")));

    let cue = resolve_aha_narrator_cue(
        PlanetarySoundtrackProfile::HertaSpaceStation,
        DynamicIntensityTier::BossPhase2,
        DistributionProfile::Commercial,
        Some("cloned-voice-999"),
    )
    .expect("commercial cue resolves with fallback");
    assert_eq!(cue.voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(cue.fallback_applied);
}

#[test]
fn kinetic_sfx_sanitizes_extremes_and_commercial_gate_fails_closed() {
    let normal = KineticSfxCue::from_event(
        KineticUiSfxKind::FlashInvert,
        f32::NAN,
        f32::INFINITY,
        false,
    );
    assert!(normal.is_valid());
    assert_eq!(normal.pan, 0.0);
    assert_eq!(normal.intensity, 0.0);

    let loud = KineticSfxCue::from_event(KineticUiSfxKind::FlashInvert, 99.0, 99.0, false);
    let calm = KineticSfxCue::from_event(KineticUiSfxKind::FlashInvert, -99.0, 99.0, true);
    assert!(loud.is_valid() && calm.is_valid());
    assert!(calm.gain_db < loud.gain_db);
    assert!(calm.gain_db >= MIN_GAIN_DB && loud.gain_db <= 0.0);

    let missing_fb = CastManifestEntry {
        id: "hero_clone".to_owned(),
        canonical_name: "Hero Clone".to_owned(),
        voice_id: "ogg-clone-uuid".to_owned(),
        voice_type: "cloned".to_owned(),
        non_commercial_only: true,
        design_prompt: String::new(),
        fallback_voice_id: String::new(),
        fallback_voice_name: String::new(),
        style: String::new(),
        avatar_path: None,
    };
    assert!(enforce_voice_gate(&[missing_fb], DistributionProfile::Commercial).is_err());

    let thunder = ThunderAudioEvent::from_distance(343.0, 0.8, 0.0);
    assert!((thunder.delay_s - 1.0).abs() <= 1.0e-3);
    assert!(thunder.validate().is_ok());
}
