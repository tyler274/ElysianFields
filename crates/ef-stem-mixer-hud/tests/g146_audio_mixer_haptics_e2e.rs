#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-stem-mixer-hud`: gain/mute/solo
//! bounds, control/invisible/BiDi metadata rejection, and Commercial voice
//! licensing fallback gating.

use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, MAX_STEM_CHANNELS, STEM_VOLUME_BPS_SCALE,
    StemChannel, StemLicenseDisposition, StemMixerError, VoiceStemBinding,
    apply_stem_mute_solo_matrix_pure, clamp_stem_volume_bps_pure, evaluate_licensing,
};

#[test]
fn stem_volume_clamping_and_mute_solo_matrix_conserve_priority() {
    assert_eq!(clamp_stem_volume_bps_pure(u16::MAX), STEM_VOLUME_BPS_SCALE);
    assert_eq!(clamp_stem_volume_bps_pure(0), 0);

    // Solo overrides non-soloed channels; mute overrides solo.
    let vols = [8_000_u16; MAX_STEM_CHANNELS];
    let solo_only = apply_stem_mute_solo_matrix_pure(&vols, 4, 0, 0b0010);
    assert_eq!(&solo_only[..4], &[0, 8_000, 0, 0]);
    let mute_wins = apply_stem_mute_solo_matrix_pure(&vols, 4, 0b0010, 0b0010);
    assert_eq!(&mute_wins[..4], &[0, 0, 0, 0]);
}

#[test]
fn voice_stem_validate_rejects_control_c1_and_bidi_chars() {
    let ok = VoiceStemBinding::native(
        "narrator.main",
        StemChannel::Narrator,
        "Aha Narrator",
        CANONICAL_NARRATOR_FALLBACK_ID,
    );
    assert!(ok.validate().is_ok());

    for bad in [
        "bad\x00id",
        "bad\nid",
        "bad\u{0085}id",
        "bad\u{00AD}id",
        "bad\u{200B}id",
        "bad\u{202E}id",
        "bad\u{2066}id",
        "bad\u{FEFF}id",
    ] {
        let mut s = ok.clone();
        s.stem_id = bad.to_owned();
        assert!(matches!(
            s.validate(),
            Err(StemMixerError::InvalidState { .. })
        ));

        let mut v = ok.clone();
        v.voice_id = bad.to_owned();
        assert!(matches!(
            v.validate(),
            Err(StemMixerError::InvalidState { .. })
        ));
    }
}

#[test]
fn commercial_licensing_gate_blocks_missing_fallback_and_substitutes_canonical_narrator() {
    let valid_cloned = VoiceStemBinding::ogg_cloned(
        "voice.hero",
        StemChannel::Voice,
        "Hero Voice",
        "cloned-ogg-uuid-1234",
        "hero_ref.ogg",
        "Warm resolute alto narrator",
    );
    let report = evaluate_licensing(
        DistributionProfile::Commercial,
        std::slice::from_ref(&valid_cloned),
    );
    assert!(report.compliant);
    assert_eq!(report.commercial_leak_count, 0);
    assert_eq!(report.fallback_substituted_count, 1);
    assert_eq!(
        report.entries[0].resolved_voice_id,
        CANONICAL_NARRATOR_FALLBACK_ID
    );
    assert!(matches!(
        report.entries[0].disposition,
        StemLicenseDisposition::FallbackSubstituted { .. }
    ));

    let mut missing_fb = valid_cloned;
    missing_fb.fallback_voice_id = "not-the-canonical-uuid".to_owned();
    let blocked = evaluate_licensing(DistributionProfile::Commercial, &[missing_fb]);
    assert!(!blocked.compliant);
    assert_eq!(blocked.blocked_count, 1);
    assert!(blocked.commercial_leak_count >= 1);
    assert!(matches!(
        blocked.entries[0].disposition,
        StemLicenseDisposition::BlockedMissingFallback { .. }
    ));
}
