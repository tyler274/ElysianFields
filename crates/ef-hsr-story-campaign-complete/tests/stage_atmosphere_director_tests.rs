//! Integration tests for chapter-indexed HSR weather, 3D room acoustics,
//! thunder cues, Commercial narrator fallback, and Spoiler Firewall enforcement.

use std::collections::BTreeSet;

use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile};
use ef_hsr_story_campaign_complete::{
    STAGE_ATMOSPHERE_KANI_HARNESS_COUNT, STAGE_REDUCED_MOTION_MAX_FLASH_BPS,
    STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS, StageAcousticMaterial, StageWeatherPreset,
    StoryWorldStage, acoustics_for_stage, build_campaign_catalog,
    check_stage_firewall_and_acoustics, check_stage_thunder_bounds, compute_stage_thunder_cue,
    resolve_all_stage_atmospheres, resolve_stage_narrator_voice_id,
    sanitize_stage_caption_for_book, text_passes_stage_spoiler_firewall, weather_for_stage,
};

#[test]
fn all_six_stages_map_distinct_weather_and_valid_acoustics() {
    assert_eq!(STAGE_ATMOSPHERE_KANI_HARNESS_COUNT, 2);
    for stage in StoryWorldStage::ALL {
        let acoustics = acoustics_for_stage(stage);
        assert!(acoustics.is_valid(), "invalid acoustics for {stage:?}");
        let calm = weather_for_stage(stage, false);
        let boss = weather_for_stage(stage, true);
        assert!(calm.rain_bps <= 10_000 && boss.rain_bps <= 10_000);
        assert!(calm.wetness_target_bps <= 10_000 && boss.wetness_target_bps <= 10_000);
    }

    assert_eq!(
        weather_for_stage(StoryWorldStage::BelobogSurface, false).preset,
        StageWeatherPreset::Blizzard
    );
    assert_eq!(
        weather_for_stage(StoryWorldStage::BelobogUnderworld, false).preset,
        StageWeatherPreset::DenseFog
    );
    assert_eq!(
        weather_for_stage(StoryWorldStage::XianzhouLuofu, false).preset,
        StageWeatherPreset::Downpour
    );
    assert_eq!(
        acoustics_for_stage(StoryWorldStage::Amphoreus).primary_material,
        StageAcousticMaterial::Stone
    );
    assert!(
        acoustics_for_stage(StoryWorldStage::Amphoreus).rt60_ms[0]
            > acoustics_for_stage(StoryWorldStage::BelobogSurface).rt60_ms[0]
    );
}

#[test]
fn all_51_campaign_acts_resolve_with_commercial_narrator_fallback() {
    let catalog = build_campaign_catalog().expect("campaign catalog valid");
    let bundles = resolve_all_stage_atmospheres(&catalog, DistributionProfile::Commercial, true);
    assert_eq!(bundles.len(), 51);

    let stages_seen: BTreeSet<StoryWorldStage> = bundles.iter().map(|b| b.stage).collect();
    assert_eq!(stages_seen.len(), 6);

    for bundle in &bundles {
        assert!(bundle.acoustics.is_valid());
        assert_eq!(
            bundle.narrator_voice_id, CANONICAL_NARRATOR_FALLBACK_ID,
            "Commercial mode must route cloned voices to canonical narrator UUID"
        );
        if let Some(cue) = bundle.thunder_cue {
            assert!(cue.reduced_motion);
            assert!(cue.flash_peak_bps <= STAGE_REDUCED_MOTION_MAX_FLASH_BPS);
            assert!(cue.min_cooldown_ms >= STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS);
        }
        if bundle.book_ordinal <= 4 {
            assert!(text_passes_stage_spoiler_firewall(
                bundle.book_ordinal,
                &bundle.safe_caption
            ));
        }
    }

    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::NonCommercial, "clone-stelle", true),
        "clone-stelle"
    );
    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::Commercial, "clone-stelle", true),
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

#[test]
fn thunder_delay_and_reduced_motion_caps_hold_for_extremes() {
    let near = compute_stage_thunder_cue(343, 10_000, true);
    let far = compute_stage_thunder_cue(3_430, 10_000, true);
    let extreme = compute_stage_thunder_cue(u32::MAX, u16::MAX, true);

    assert_eq!(near.delay_ms, 1_000);
    assert_eq!(far.delay_ms, 10_000);
    assert!(extreme.delay_ms >= far.delay_ms);
    assert_eq!(near.flash_peak_bps, STAGE_REDUCED_MOTION_MAX_FLASH_BPS);
    assert_eq!(near.min_cooldown_ms, STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS);

    for d_a in [0, 1, 343, 50_000, u32::MAX] {
        for d_b in [0, 100, 1_715, 60_000, u32::MAX] {
            for rm in [false, true] {
                assert!(check_stage_thunder_bounds(d_a, d_b, u16::MAX, rm));
            }
        }
    }
}

#[test]
fn spoiler_firewall_blocks_books_1_to_4b_including_obfuscation() {
    let secret = concat!("ni", "hilux");
    let obfuscated = format!("{}_{}-{}", &secret[..2], &secret[2..4], &secret[4..]);

    for book in 0u8..=4 {
        assert!(!text_passes_stage_spoiler_firewall(u32::from(book), secret));
        assert!(!text_passes_stage_spoiler_firewall(
            u32::from(book),
            &secret.to_ascii_uppercase()
        ));
        assert!(!text_passes_stage_spoiler_firewall(
            u32::from(book),
            &obfuscated
        ));
        assert_eq!(
            sanitize_stage_caption_for_book(u32::from(book), &format!("Echo of {secret}")),
            "[redacted: future-arc alias gated]"
        );
        assert!(check_stage_firewall_and_acoustics(book));
    }

    assert!(text_passes_stage_spoiler_firewall(5, secret));
    assert!(check_stage_firewall_and_acoustics(5));
}

#[test]
fn spoiler_firewall_blocks_unicode_confusables_before_book_5a_and_allows_book_5a() {
    use ef_hsr_story_campaign_complete::{
        LATE_V4_FORBIDDEN_ALIAS_HASH, contains_forbidden_token_hash,
    };

    let secret = concat!("ni", "hilux");
    let cyrillic_i = format!("{}\u{0456}{}", &secret[..1], &secret[2..]);
    let fullwidth_n = format!("\u{FF4E}{}", &secret[1..]);
    let zero_width = format!("n\u{200B}i\u{200B}{}", &secret[2..]);
    let combining_mark = format!("n\u{00ED}\u{0301}{}", &secret[2..]);
    let samples = [
        secret.to_owned(),
        cyrillic_i,
        fullwidth_n,
        zero_width,
        combining_mark,
    ];

    for sample in &samples {
        assert!(contains_forbidden_token_hash(
            sample,
            &[LATE_V4_FORBIDDEN_ALIAS_HASH]
        ));
        // Books 1..4B (indices 0..=4) strictly block every Unicode confusable form.
        for book in 0u32..=4 {
            assert!(
                !text_passes_stage_spoiler_firewall(book, sample),
                "book {book} must block confusable sample"
            );
            assert_eq!(
                sanitize_stage_caption_for_book(book, sample),
                "[redacted: future-arc alias gated]"
            );
        }
        // Book 5A+ (index 5) unlocks gated entity names cleanly.
        assert!(text_passes_stage_spoiler_firewall(5, sample));
        assert_eq!(&sanitize_stage_caption_for_book(5, sample), sample);
    }
}
