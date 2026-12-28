//! G146.51 E2E tests for `ef-hsr-story-campaign-complete`.
//!
//! Covers Book 1-4B Spoiler Firewall across leetspeak/combining/homoglyph/
//! invisible/bidi obfuscations, Commercial narrator fallback UUID, and full
//! deterministic campaign completion/replay/reset invariants.

#![forbid(unsafe_code)]

use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile};
use ef_hsr_story_campaign_complete::{
    CampaignProgressionState, LATE_V4_FORBIDDEN_ALIAS_HASH, build_campaign_catalog,
    contains_forbidden_token_hash, resolve_stage_narrator_voice_id,
    sanitize_stage_caption_for_book, text_passes_stage_spoiler_firewall,
};

#[test]
fn campaign_firewall_blocks_obfuscations_and_enforces_commercial_narrator_uuid() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::Commercial, "wiki-clone-1", true),
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::Commercial, "   ", false),
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::NonCommercial, "wiki-clone-1", true),
        "wiki-clone-1"
    );

    let plain = concat!("ni", "hi", "lux");
    let reversed: String = plain.chars().rev().collect();
    for sample in [
        plain.to_owned(),
        "n1h!lux".to_owned(),
        "n\u{0301}i\u{200B}h\u{00AD}i\u{180E}l\u{2060}u\u{FEFF}x".to_owned(),
        format!("\u{202E}{reversed}\u{202C}"),
        "\u{1D40D}\u{1D422}\u{1D421}\u{1D422}\u{1D425}\u{1D42E}\u{1D431}".to_owned(),
        "\u{24DD}\u{24D8}\u{24D7}\u{24D8}\u{24DB}\u{24E4}\u{24E7}".to_owned(),
    ] {
        assert!(contains_forbidden_token_hash(
            &sample,
            &[LATE_V4_FORBIDDEN_ALIAS_HASH]
        ));
        for book in 1..=4 {
            assert!(!text_passes_stage_spoiler_firewall(book, &sample));
            assert_eq!(
                sanitize_stage_caption_for_book(book, &sample),
                "[redacted: future-arc alias gated]"
            );
        }
        assert!(text_passes_stage_spoiler_firewall(5, &sample));
    }

    let catalog = build_campaign_catalog().expect("campaign catalog");
    let state_a =
        CampaignProgressionState::complete_all_acts_deterministically(&catalog).expect("run a");
    let state_b =
        CampaignProgressionState::complete_all_acts_deterministically(&catalog).expect("run b");
    assert_eq!(state_a, state_b);
    assert_eq!(state_a.completed_volumes.len(), catalog.volumes.len());
    assert_eq!(state_a.unlocked_card_ids.len(), catalog.cards.len());
}
