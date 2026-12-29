//! Integration tests for strict `Commercial` UUID fallback, `343 m/s` thunder
//! delay monotonicity, zero-restart spatial hot-swap parity, and Book 1-4B
//! spoiler-safe audio cue checks.

use ef_audio_director::{
    AUDIO_SPOILER_BOOK_5A_INDEX, AUDIO_SPOILER_REDACTED_LABEL, CANONICAL_NARRATOR_FALLBACK_ID,
    DistributionProfile, MAX_THUNDER_DISTANCE_M, SpatialOutputMode, VoiceSourceKind,
    audio_cue_contains_spoiler, checked_thunder_delay_ms, enforce_commercial_voice_uuid,
    hot_swap_spatial_mode, is_valid_uuid_8_4_4_4_12, scrub_audio_cue_label,
};

#[test]
fn commercial_uuid_gate_replaces_restricted_empty_and_malformed_ids() {
    assert!(is_valid_uuid_8_4_4_4_12(CANONICAL_NARRATOR_FALLBACK_ID));
    assert!(!is_valid_uuid_8_4_4_4_12(""));
    assert!(!is_valid_uuid_8_4_4_4_12("not-a-uuid"));
    assert!(!is_valid_uuid_8_4_4_4_12(
        "00613a3b-6460-4b4c-81df-13b06418310z"
    ));

    let valid_custom = "11111111-2222-3333-4444-555555555555";
    let ok = enforce_commercial_voice_uuid(
        valid_custom,
        VoiceSourceKind::OmniVoiceDesignPrompt,
        false,
        DistributionProfile::Commercial,
    );
    assert!(!ok.replaced_with_fallback);
    assert!(ok.commercial_cleared);
    assert_eq!(ok.active_voice_uuid, valid_custom);

    for (cand, kind, non_comm) in [
        ("", VoiceSourceKind::OmniVoiceDesignPrompt, false),
        (
            "bad-voice-id",
            VoiceSourceKind::OmniVoiceDesignPrompt,
            false,
        ),
        (valid_custom, VoiceSourceKind::WikiClonedVoice, false),
        (valid_custom, VoiceSourceKind::OmniVoiceDesignPrompt, true),
    ] {
        let res =
            enforce_commercial_voice_uuid(cand, kind, non_comm, DistributionProfile::Commercial);
        assert!(res.replaced_with_fallback);
        assert!(res.commercial_cleared);
        assert_eq!(res.active_voice_uuid, CANONICAL_NARRATOR_FALLBACK_ID);
    }

    let dev = enforce_commercial_voice_uuid(
        valid_custom,
        VoiceSourceKind::WikiClonedVoice,
        true,
        DistributionProfile::NonCommercial,
    );
    assert!(!dev.replaced_with_fallback);
    assert!(!dev.commercial_cleared);
    assert_eq!(dev.active_voice_uuid, valid_custom);
}

#[test]
fn thunder_delay_and_zero_restart_spatial_hot_swap_hold() {
    let at_0 = checked_thunder_delay_ms(0);
    let at_343 = checked_thunder_delay_ms(343);
    let at_1029 = checked_thunder_delay_ms(1_029);
    let over = checked_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 5_000);

    assert_eq!(at_0.delay_ms, 0);
    assert!(!at_0.clamped_to_ceiling);
    assert_eq!(at_343.delay_ms, 1_000);
    assert_eq!(at_1029.delay_ms, 3_000);
    assert!(at_0.delay_ms <= at_343.delay_ms && at_343.delay_ms <= at_1029.delay_ms);
    assert!(over.clamped_to_ceiling);
    assert_eq!(
        over.delay_ms,
        checked_thunder_delay_ms(MAX_THUNDER_DISTANCE_M).delay_ms
    );

    let p1 = hot_swap_spatial_mode(
        SpatialOutputMode::HeadphonesBinauralHrtf,
        SpatialOutputMode::StereoSpeakers,
    );
    let p2 = hot_swap_spatial_mode(
        SpatialOutputMode::StereoSpeakers,
        SpatialOutputMode::HeadphonesBinauralHrtf,
    );
    assert_eq!(p1.restarts_required, 0);
    assert!(p1.parity_ok && !p1.active_policy.hrtf_enabled);
    assert_eq!(p2.restarts_required, 0);
    assert!(p2.parity_ok && p2.active_policy.hrtf_enabled);
}

#[test]
fn audio_cue_spoiler_gate_blocks_unicode_and_bidi_before_book_5a() {
    let token = concat!("ni", "hilux");
    let cyr = format!("{}\u{0456}{}", &token[..1], &token[2..]);
    let fw = format!("\u{FF4E}{}", &token[1..]);
    let math = format!("\u{1D427}{}", &token[1..]);
    let bang = token.replace('i', "!");
    let rev: String = token.chars().rev().collect();
    let bidi = format!("\u{202E}{rev}\u{202C}");

    for variant in [token.to_owned(), cyr, fw, math, bang, bidi] {
        assert!(audio_cue_contains_spoiler(
            &variant,
            AUDIO_SPOILER_BOOK_5A_INDEX - 1
        ));
        let (scrubbed, did_scrub) = scrub_audio_cue_label(&variant, 0);
        assert!(did_scrub);
        assert_eq!(scrubbed, AUDIO_SPOILER_REDACTED_LABEL);
        assert!(!audio_cue_contains_spoiler(
            &variant,
            AUDIO_SPOILER_BOOK_5A_INDEX
        ));
    }

    assert!(!audio_cue_contains_spoiler("vo.belobog.storm_intro", 0));
}
