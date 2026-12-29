#![forbid(unsafe_code)]

use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, STEM_VOLUME_BPS_SCALE, StemChannel,
    StemLicenseDisposition, StemMixerError, VoiceStemBinding, clamp_stem_volume_bps_pure,
    evaluate_licensing,
};

#[test]
fn stem_mixer_enforces_commercial_fallback_uuid_and_sanitization() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(clamp_stem_volume_bps_pure(u16::MAX), STEM_VOLUME_BPS_SCALE);

    let cloned = VoiceStemBinding::ogg_cloned(
        "voice.march",
        StemChannel::Voice,
        "March 7th",
        "cloned-march-id",
        "march.ogg",
        "Bright expressive mezzo-soprano",
    );
    let report = evaluate_licensing(
        DistributionProfile::Commercial,
        std::slice::from_ref(&cloned),
    );
    assert!(report.compliant);
    assert_eq!(report.commercial_leak_count, 0);
    assert_eq!(
        report.entries[0].resolved_voice_id,
        CANONICAL_NARRATOR_FALLBACK_ID
    );
    assert!(matches!(
        report.entries[0].disposition,
        StemLicenseDisposition::FallbackSubstituted { .. }
    ));

    let mut bad = cloned;
    bad.stem_id = "bad\u{202e}stem".to_owned();
    assert!(matches!(
        bad.validate(),
        Err(StemMixerError::InvalidState { .. })
    ));
}
